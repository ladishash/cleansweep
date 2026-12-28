//! Reading folders fast, and the map of where a drive's space goes.
//! The method (batched listings on a few low-priority threads, children as one run of ids) follows
//! rustyfiles by Özer Güzel, MIT License, see THIRD_PARTY.md.
use crate::journal;
use crate::mft;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::core::HSTRING;

pub struct Entry { pub name: String, pub dir: bool, /** Leads somewhere else. Files of OneDrive and compressed files don't count as links. */ pub link: bool, pub size: u64, /** Seconds since 1601. */ pub modified: u64, /** Only online, such as in OneDrive. */ pub cloud: bool }

struct Search(HANDLE);
impl Drop for Search {
    fn drop(&mut self) { unsafe { let _ = FindClose(self.0); } }
}

/// Everything in a folder with sizes and dates, in one go. False when it can't be read.
pub fn list(dir: &Path, mut each: impl FnMut(Entry)) -> bool {
    let text = dir.to_string_lossy().replace('/', "\\");
    let long = if text.starts_with("\\\\") { text } else { format!("\\\\?\\{text}") };
    let mut d = WIN32_FIND_DATAW::default();
    unsafe {
        let pattern = HSTRING::from(format!("{}\\*", long.trim_end_matches('\\')));
        let Ok(h) = FindFirstFileExW(&pattern, FindExInfoBasic, &mut d as *mut _ as _, FindExSearchNameMatch, None, FIND_FIRST_EX_LARGE_FETCH) else { return false };
        let h = Search(h);
        loop {
            let len = d.cFileName.iter().position(|c| *c == 0).unwrap_or(d.cFileName.len());
            let name = String::from_utf16_lossy(&d.cFileName[..len]);
            if name != "." && name != ".." {
                let (a, t) = (d.dwFileAttributes, d.ftLastWriteTime);
                each(Entry {
                    name, dir: a & FILE_ATTRIBUTE_DIRECTORY.0 != 0, link: a & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && d.dwReserved0 & 0x2000_0000 != 0,
                    size: ((d.nFileSizeHigh as u64) << 32) | d.nFileSizeLow as u64,
                    modified: (((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64) / 10_000_000,
                    cloud: a & (FILE_ATTRIBUTE_OFFLINE.0 | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS.0) != 0,
                });
            }
            if FindNextFileW(h.0, &mut d).is_err() { return true }
        }
    }
}

/// A few threads that give way to everything else on the PC.
pub static POOL: LazyLock<rayon::ThreadPool> = LazyLock::new(|| {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(4, 8);
    rayon::ThreadPoolBuilder::new().num_threads(n)
        .start_handler(|_| unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_BELOW_NORMAL); })
        .build().expect("could not start the reading threads")
});

/// Size of everything inside and the latest change, in seconds since 1601 (0 when empty). Links are not followed.
pub fn measure(dir: &Path) -> (u64, u64) {
    fn go(dir: &Path) -> (u64, u64) {
        let (mut size, mut last, mut subs) = (0, 0, Vec::new());
        list(dir, |e| if e.link {} else if e.dir { subs.push(dir.join(e.name)) } else { size += e.size; last = last.max(e.modified) });
        subs.par_iter().map(|d| go(d)).reduce(|| (0, 0), |a, b| (a.0 + b.0, a.1.max(b.1))).pipe(|(s, l)| (size + s, last.max(l)))
    }
    POOL.install(|| go(dir))
}

trait Pipe: Sized { fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T { f(self) } }
impl Pipe for (u64, u64) {}

#[derive(Default)]
pub struct Progress { pub files: AtomicU64, pub bytes: AtomicU64, pub cancel: AtomicBool }

#[derive(Clone)]
struct Node { name: Box<str>, parent: u32, size: u64, /** Room it takes on the disk. */ disk: u64, /** The same without what lies in it. */ own: u64, files: u32, folders: u32, first: u32, count: u32, /** Place of its file type in `types`. */ kind: u8, dir: bool, gone: bool, /** What is special about it, see below. */ note: u8, /** Last changed, in minutes since 1601. */ modified: u32 }

/// Another name of a file that is already counted elsewhere.
const AGAIN: u8 = 1;
/// The drive's own bookkeeping. There is nothing to open or remove.
const FIXED: u8 = 2;

/// Files that are too small or too rare to get a colour of their own.
const OTHER: u8 = 255;

/// Entry 0 is the drive. The children of a folder are one run of ids, all bigger than its own.
#[derive(Clone)]
pub struct Map { root: PathBuf, nodes: Vec<Node>, types: Vec<FileType>, pub unreadable: u32, /** Up to where it holds everything from Windows' log of changes. */ log: journal::Mark }

#[derive(Clone, Serialize)]
pub struct FileType { pub name: String, pub size: u64, pub disk: u64, pub files: u32 }

struct Raw { name: Box<str>, dir: bool, size: u64, disk: u64, note: u8, modified: u32 }

struct Listing { base: u32, parent: u32, entries: Vec<Raw> }

struct Walk<'a> { cluster: u64, next: AtomicU32, unreadable: AtomicU32, done: Mutex<Vec<Listing>>, progress: &'a Progress }

fn walk<'s>(s: &rayon::Scope<'s>, w: &'s Walk<'s>, dir: PathBuf, id: u32) {
    if w.progress.cancel.load(Ordering::Relaxed) { return }
    let (mut entries, mut bytes) = (Vec::new(), 0);
    if !list(&dir, |e| if !e.link {
        let size = if e.dir { 0 } else { e.size };
        bytes += size;
        entries.push(Raw { name: e.name.into_boxed_str(), dir: e.dir, size, disk: size.next_multiple_of(w.cluster), note: 0, modified: (e.modified / 60) as u32 });
    }) {
        w.unreadable.fetch_add(1, Ordering::Relaxed);
    }
    if entries.is_empty() { return }
    w.progress.files.fetch_add(entries.len() as u64, Ordering::Relaxed);
    w.progress.bytes.fetch_add(bytes, Ordering::Relaxed);
    let base = w.next.fetch_add(entries.len() as u32, Ordering::Relaxed);
    for (i, e) in entries.iter().enumerate().filter(|(_, e)| e.dir) {
        let (sub, child) = (dir.join(&*e.name), base + i as u32);
        s.spawn(move |s| walk(s, w, sub, child));
    }
    w.done.lock().unwrap().push(Listing { base, parent: id, entries });
}

#[derive(Serialize)]
pub struct Part { pub id: u32, pub name: String, pub size: u64, pub disk: u64, pub files: u32, pub folders: u32, pub dir: bool, pub note: u8 }

#[derive(Serialize)]
pub struct Hit { pub id: u32, pub name: String, pub folder: String, pub size: u64, pub disk: u64, pub dir: bool, pub kind: u8 }

/// The biggest matches, and how many there are in all.
#[derive(Serialize)]
pub struct Found { pub hits: Vec<Hit>, pub count: usize, pub size: u64, pub disk: u64 }

/// Blocks as [id, x, y, width, height, type]. Type 255 is anything without a colour of its own.
#[derive(Serialize, Default)]
pub struct Chart { pub files: Vec<[f64; 6]>, pub folders: Vec<[f64; 5]>, pub types: Vec<FileType> }

type Rect = [f64; 4];

/// Splits a rectangle by weight (biggest first) into blocks that are as square as possible.
fn squarify(weights: &[f64], [mut x, mut y, mut w, mut h]: Rect) -> Vec<Rect> {
    let total: f64 = weights.iter().sum();
    let scale = if total > 0.0 { w * h / total } else { 0.0 };
    let worst = |max: f64, min: f64, sum: f64, side: f64| (side * side * max / (sum * sum)).max(sum * sum / (side * side * min));
    let (mut out, mut i) = (Vec::with_capacity(weights.len()), 0);
    while i < weights.len() {
        let side = w.min(h).max(1e-9);
        let (mut j, mut sum) = (i + 1, weights[i] * scale);
        while j < weights.len() {
            let next = weights[j] * scale;
            if worst(weights[i] * scale, next, sum + next, side) > worst(weights[i] * scale, weights[j - 1] * scale, sum, side) { break }
            sum += next;
            j += 1;
        }
        let thick = (sum / side).min(w.max(h));
        let mut at = 0.0;
        for v in &weights[i..j] {
            let long = if thick > 0.0 { v * scale / thick } else { 0.0 };
            out.push(if w >= h { [x, y + at, thick, long] } else { [x + at, y, long, thick] });
            at += long;
        }
        if w >= h { x += thick; w -= thick } else { y += thick; h -= thick }
        i = j;
    }
    out
}

/// What a search is narrowed to, besides the name.
#[derive(Deserialize, Default)]
#[serde(default)]
pub struct Filter {
    /// Place in the list of file types.
    pub kind: Option<u8>,
    pub min: u64,
    pub max: Option<u64>,
    /// Not changed for this many days.
    pub older: Option<u32>,
    pub newer: Option<u32>,
    /// Only what lies in this one.
    pub folder: Option<u32>,
}

/// The words of a search, ready to be compared with a million names.
struct Wanted { words: Vec<String>, ending: Option<String> }

impl Wanted {
    fn new(text: &str) -> Wanted {
        let (mut words, mut ending) = (Vec::new(), None);
        for w in text.trim().to_lowercase().split_whitespace() {
            match w.strip_prefix('*') {
                Some("" | ".*") => {}
                Some(e) if e.starts_with('.') && !e.contains('*') => ending = Some(e.to_string()),
                _ => words.push(w.to_string()),
            }
        }
        Wanted { words, ending }
    }

    fn empty(&self) -> bool { self.words.is_empty() && self.ending.is_none() }

    fn fits(&self, name: &str, dir: bool) -> bool {
        self.ending.as_ref().is_none_or(|e| !dir && name.len() >= e.len() && has(name.get(name.len() - e.len()..).unwrap_or(""), e)) && self.words.iter().all(|w| has(name, w))
    }
}

/// Is `word` (lower case) in this name? Plain letters are compared in place, which saves making a copy of every name.
fn has(name: &str, word: &str) -> bool {
    if !word.is_ascii() { return name.to_lowercase().contains(word) }
    let (n, w) = (name.as_bytes(), word.as_bytes());
    n.len() >= w.len() && !w.is_empty() && n.windows(w.len()).any(|p| p[0].eq_ignore_ascii_case(&w[0]) && p.eq_ignore_ascii_case(w))
}

#[derive(Serialize)]
pub struct View {
    pub id: u32,
    pub path: String,
    pub size: u64,
    pub disk: u64,
    pub files: u32,
    pub folders: u32,
    pub note: u8,
    /// Folders from the drive down to this entry, itself included.
    pub way: Vec<u32>,
    pub parts: Vec<Part>,
    /// Smaller entries that are left out of `parts`.
    pub hidden: usize,
}

impl Map {
    /// None when cancelled.
    pub fn build(root: &Path, progress: &Progress) -> Option<Map> {
        if let Some(m) = Map::read_table(root, progress) { return Some(m) }
        let log = journal::mark(root).unwrap_or_default();
        let w = Walk { cluster: cluster(root), next: AtomicU32::new(1), unreadable: AtomicU32::new(0), done: Mutex::new(Vec::new()), progress };
        POOL.scope(|s| walk(s, &w, root.to_path_buf(), 0));
        if progress.cancel.load(Ordering::Relaxed) { return None }
        Some(Map { log, ..Map::assemble(root, w.done.into_inner().unwrap(), w.unreadable.into_inner()) })
    }

    /// The drive's own file table holds everything in one place. Reading it takes seconds, but needs admin rights and NTFS.
    pub fn read_table(root: &Path, progress: &Progress) -> Option<Map> {
        let drive = root.to_string_lossy();
        if drive.len() != 3 { return None }
        let log = journal::mark(root).unwrap_or_default();
        Some(Map { log, ..Map::from_table(root, &mft::read_volume(&drive[..2], &progress.cancel).ok()?, progress)? })
    }

    /// The same drive as it is now, by reading only the folders in which something changed. None when that isn't possible.
    pub fn refresh(&self) -> Option<Map> {
        let (folders, log) = journal::changed(&self.root, self.log)?;
        Some(Map { log, ..self.renew(&folders) })
    }

    /// Reads these folders again and takes everything else over.
    fn renew(&self, folders: &[PathBuf]) -> Map {
        let stale: std::collections::HashSet<u32> = folders.iter().filter_map(|p| self.locate(p)).collect();
        let cluster = cluster(&self.root);
        // What is new goes by its path, the rest by its place in the old map.
        let mut queue = std::collections::VecDeque::from([(Some(0u32), None::<PathBuf>, 0u32)]);
        let (mut done, mut next) = (Vec::new(), 1u32);
        while let Some((old, new, id)) = queue.pop_front() {
            let (mut entries, mut kids) = (Vec::new(), Vec::new());
            let known: Vec<u32> = old.map_or(vec![], |o| { let n = &self.nodes[o as usize]; (n.first..n.first + n.count).filter(|c| !self.nodes[*c as usize].gone).collect() });
            let copy = |c: u32| { let n = &self.nodes[c as usize]; Raw { name: n.name.clone(), dir: n.dir, size: if n.dir { 0 } else { n.size }, disk: n.own, note: n.note, modified: n.modified } };
            let dir = match (old, new) { (_, Some(p)) => Some(p), (Some(o), None) if stale.contains(&o) => self.path(o), _ => None };
            let mut fresh = Vec::new();
            if dir.as_deref().is_some_and(|d| list(d, |e| if !e.link { fresh.push(e) })) {
                let dir = dir.unwrap();
                let before: std::collections::HashMap<&str, u32> = known.iter().map(|c| (&*self.nodes[*c as usize].name, *c)).collect();
                for e in fresh {
                    let was = before.get(e.name.as_str()).copied().filter(|c| self.nodes[*c as usize].dir == e.dir);
                    if e.dir { kids.push((was, was.is_none().then(|| dir.join(&e.name)), entries.len() as u32)) }
                    let size = if e.dir || e.cloud { 0 } else { e.size };
                    entries.push(match was {
                        Some(c) if e.dir || self.nodes[c as usize].size == size || self.nodes[c as usize].note == AGAIN => Raw { modified: (e.modified / 60) as u32, ..copy(c) },
                        _ => Raw { name: e.name.into_boxed_str(), dir: e.dir, size, disk: size.next_multiple_of(cluster), note: 0, modified: (e.modified / 60) as u32 },
                    });
                }
                entries.extend(known.iter().filter(|c| self.nodes[**c as usize].note == FIXED).map(|c| copy(*c)));
            } else {
                for c in known {
                    if self.nodes[c as usize].dir { kids.push((Some(c), None, entries.len() as u32)) }
                    entries.push(copy(c));
                }
            }
            if entries.is_empty() { continue }
            let base = next;
            next += entries.len() as u32;
            queue.extend(kids.into_iter().map(|(o, p, at)| (o, p, base + at)));
            done.push(Listing { base, parent: id, entries });
        }
        Map::assemble(&self.root, done, self.unreadable)
    }

    /// Folders whose name fits.
    pub fn folders(&self, fits: impl Fn(&str) -> bool + Sync) -> Vec<PathBuf> {
        let ids: Vec<u32> = POOL.install(|| (1..self.nodes.len() as u32).into_par_iter().filter(|i| { let n = &self.nodes[*i as usize]; n.dir && !n.gone && fits(&n.name) }).collect());
        ids.into_iter().filter_map(|i| self.path(i)).collect()
    }

    fn from_table(root: &Path, table: &mft::Table, progress: &Progress) -> Option<Map> {
        // Records below 24 are NTFS' own, number 5 is the top folder.
        const TOP: u32 = 5;
        if table.entries.len() <= TOP as usize { return None }
        let (starts, order) = table.children();
        let mut seen = vec![false; table.entries.len()];
        // Number 8 only marks bad spots and claims to be as big as the drive.
        // The drive's own tables and logs: the records below 24, and what lies in its hidden folder $Extend (number 11).
        let kids_of = |r: u32| -> &[u32] { match (starts.get(r as usize), starts.get(r as usize + 1)) { (Some(a), Some(b)) => &order[*a as usize..*b as usize], _ => &[] } };
        let mut own: u64 = table.entries.iter().take(24).enumerate().filter(|(i, _)| *i != 8).map(|(_, e)| e.alloc).sum();
        let mut inner: Vec<u32> = kids_of(11).to_vec();
        while let Some(k) = inner.pop() {
            let r = table.links[k as usize].record;
            if r < 24 || r as usize >= seen.len() || std::mem::replace(&mut seen[r as usize], true) { continue }
            own += table.entries[r as usize].alloc;
            inner.extend(kids_of(r));
        }
        let mut queue = std::collections::VecDeque::from([(TOP, 0u32)]);
        let (mut done, mut next) = (Vec::new(), 1u32);
        while let Some((record, id)) = queue.pop_front() {
            if progress.cancel.load(Ordering::Relaxed) { return None }
            let kids = &order[*starts.get(record as usize)? as usize..*starts.get(record as usize + 1)? as usize];
            let (mut entries, mut bytes) = (Vec::new(), 0);
            for link in kids.iter().map(|k| &table.links[*k as usize]) {
                let Some(e) = table.entries.get(link.record as usize) else { continue };
                let name = table.name(link);
                if !e.used() || link.record < 24 || name.is_empty() { continue }
                let special = e.attrs & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0;
                let again = std::mem::replace(&mut seen[link.record as usize], true);
                if e.dir() {
                    // A link to another folder has nothing in it here. OneDrive's folders do, and look the same otherwise.
                    if again || special && kids_of(link.record).is_empty() { continue }
                    queue.push_back((link.record, next + entries.len() as u32));
                }
                // Of a file with several names only the first one counts, and of a file in the cloud only what is here.
                let size = if e.dir() || again || special && e.alloc == 0 { 0 } else { e.size };
                bytes += size;
                entries.push(Raw { name: name.into(), dir: e.dir(), size, disk: if again { 0 } else { e.alloc }, note: if again { AGAIN } else { 0 }, modified: (e.modified / 600_000_000) as u32 });
            }
            if record == TOP && own > 0 { entries.push(Raw { name: "NTFS tables and logs".into(), dir: false, size: own, disk: own, note: FIXED, modified: 0 }) }
            if entries.is_empty() { continue }
            progress.files.fetch_add(entries.len() as u64, Ordering::Relaxed);
            progress.bytes.fetch_add(bytes, Ordering::Relaxed);
            let base = next;
            next = next.checked_add(entries.len() as u32)?;
            done.push(Listing { base, parent: id, entries });
        }
        Some(Map::assemble(root, done, 0))
    }

    fn assemble(root: &Path, mut done: Vec<Listing>, unreadable: u32) -> Map {
        let blank = |r: Raw, parent| Node { name: r.name, parent, size: r.size, disk: r.disk, own: r.disk, modified: r.modified, note: r.note, files: !r.dir as u32, folders: 0, first: 0, count: 0, kind: OTHER, dir: r.dir, gone: false };
        done.sort_unstable_by_key(|l| l.base);
        let mut nodes = Vec::with_capacity(1 + done.iter().map(|l| l.entries.len()).sum::<usize>());
        nodes.push(blank(Raw { name: root.to_string_lossy().into(), dir: true, size: 0, disk: 0, note: 0, modified: 0 }, 0));
        for l in done {
            nodes[l.parent as usize].first = l.base;
            nodes[l.parent as usize].count = l.entries.len() as u32;
            nodes.extend(l.entries.into_iter().map(|r| blank(r, l.parent)));
        }
        for i in (1..nodes.len()).rev() {
            let (p, size, files) = (nodes[i].parent as usize, nodes[i].size, nodes[i].files);
            nodes[p].size += size;
            nodes[p].disk += nodes[i].disk;
            nodes[p].files += files;
            nodes[p].folders += nodes[i].folders + nodes[i].dir as u32;
        }
        let types = sort_types(&mut nodes);
        Map { root: root.to_path_buf(), nodes, types, unreadable, log: Default::default() }
    }

    pub fn path(&self, id: u32) -> Option<PathBuf> {
        let mut names = Vec::new();
        let mut i = id;
        while i != 0 {
            let n = self.nodes.get(i as usize).filter(|n| !n.gone)?;
            names.push(&*n.name);
            i = n.parent;
        }
        Some(names.iter().rev().fold(self.root.clone(), |p, n| p.join(n)))
    }

    fn weight(&self, id: u32, disk: bool) -> u64 {
        let n = &self.nodes[id as usize];
        if disk { n.disk } else { n.size }
    }

    /// Biggest first.
    fn children(&self, id: u32, disk: bool) -> Vec<u32> {
        let n = &self.nodes[id as usize];
        let mut v: Vec<u32> = (n.first..n.first + n.count).filter(|c| !self.nodes[*c as usize].gone).collect();
        v.sort_unstable_by_key(|c| (std::cmp::Reverse(self.weight(*c, disk)), *c));
        v
    }

    /// An entry and what lies right in it.
    pub fn view(&self, id: u32, disk: bool) -> Option<View> {
        const MOST: usize = 500;
        let path = self.path(id)?;
        let n = self.nodes.get(id as usize)?;
        let all = self.children(id, disk);
        let mut way = vec![id];
        while way[0] != 0 { way.insert(0, self.nodes[way[0] as usize].parent) }
        Some(View {
            id, path: path.to_string_lossy().into_owned(), size: n.size, disk: n.disk, files: n.files, folders: n.folders, note: n.note, way, hidden: all.len().saturating_sub(MOST),
            parts: all.into_iter().take(MOST).map(|c| {
                let n = &self.nodes[c as usize];
                Part { id: c, name: n.name.to_string(), size: n.size, disk: n.disk, files: n.files, folders: n.folders, dir: n.dir, note: n.note }
            }).collect(),
        })
    }

    /// Files and folders by a part of their name, or by "*.mp4". Several words may come in any order. Without a text: the biggest files.
    pub fn find(&self, text: &str, f: &Filter, disk: bool) -> Found {
        const MOST: usize = 300;
        let wanted = Wanted::new(text);
        let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |t| t.as_secs()) + 11_644_473_600) / 60;
        let day = |days: u32| now.saturating_sub(days as u64 * 1440) as u32;
        let (older, newer) = (f.older.map(day), f.newer.map(day));
        // Folders have no size or date of their own.
        let files_only = f.min > 0 || f.max.is_some() || f.older.is_some() || f.newer.is_some() || f.kind.is_some() || wanted.empty();
        let within = f.folder.filter(|i| *i != 0).map(|i| self.inside(i));
        let fits = |i: u32| {
            let n = &self.nodes[i as usize];
            // A file with several names is listed once, unless someone looks for one of the names.
            if n.note == FIXED || n.gone || (files_only && n.dir) || (n.note != 0 && wanted.empty()) || f.kind.is_some_and(|k| n.kind != k) { return false }
            let size = self.weight(i, disk);
            if size < f.min || f.max.is_some_and(|m| size > m) { return false }
            // Nobody knows when the ones with 0 were changed.
            if older.is_some_and(|t| n.modified == 0 || n.modified > t) || newer.is_some_and(|t| n.modified < t) { return false }
            within.as_ref().is_none_or(|w| w[i as usize]) && wanted.fits(&n.name, n.dir)
        };
        let mut all: Vec<u32> = POOL.install(|| (1..self.nodes.len() as u32).into_par_iter().filter(|i| fits(*i)).collect());
        // Something in a deleted folder isn't marked itself.
        if self.nodes.iter().any(|n| n.gone) { all.retain(|i| self.path(*i).is_some()) }
        let files = all.iter().map(|i| &self.nodes[*i as usize]).filter(|n| !n.dir);
        let (size, on_disk) = files.fold((0, 0), |s, n| (s.0 + n.size, s.1 + n.disk));
        let count = all.len();
        if count > MOST { all.select_nth_unstable_by_key(MOST, |i| std::cmp::Reverse(self.weight(*i, disk))); all.truncate(MOST) }
        all.sort_unstable_by_key(|i| (std::cmp::Reverse(self.weight(*i, disk)), *i));
        Found { hits: all.into_iter().filter_map(|id| self.hit(id)).collect(), count, size, disk: on_disk }
    }

    fn hit(&self, id: u32) -> Option<Hit> {
        let n = &self.nodes[id as usize];
        Some(Hit { id, name: n.name.to_string(), folder: self.path(n.parent)?.to_string_lossy().into_owned(), size: n.size, disk: n.disk, dir: n.dir, kind: n.kind })
    }

    /// For each entry whether it lies in this folder. Parents come first, so one pass is enough.
    fn inside(&self, folder: u32) -> Vec<bool> {
        let mut v = vec![false; self.nodes.len()];
        for i in folder as usize + 1..self.nodes.len() { let p = self.nodes[i].parent; v[i] = p == folder || v[p as usize] }
        v
    }

    /// The names that fit best, for a search over everything: the whole name first, then its beginning, then the beginning of a
    /// word in it. The number says how well, 0 is best. Bigger ones come first among equals.
    pub fn best(&self, text: &str, most: usize) -> Vec<(u8, Hit)> {
        let wanted = Wanted::new(text);
        if wanted.empty() { return vec![] }
        let whole = text.trim().to_lowercase();
        let rank = |name: &str| {
            let n = name.to_lowercase();
            if n == whole || n.rsplit_once('.').is_some_and(|(stem, _)| stem == whole) { return 0 }
            if n.starts_with(&whole) { return 1 }
            if n.match_indices(&whole).any(|(i, _)| n[..i].chars().next_back().is_some_and(|c| !c.is_alphanumeric())) { 2 } else { 3 }
        };
        let mut all: Vec<(u8, u32)> = POOL.install(|| (1..self.nodes.len() as u32).into_par_iter().filter_map(|i| {
            let n = &self.nodes[i as usize];
            (n.note == 0 && !n.gone && wanted.fits(&n.name, n.dir)).then(|| (rank(&n.name), i))
        }).collect());
        let key = |(r, i): &(u8, u32)| (*r, std::cmp::Reverse(self.nodes[*i as usize].size), *i);
        // Some can lie in a deleted folder, so a few more than asked for.
        let many = most * 4;
        if all.len() > many { all.select_nth_unstable_by_key(many, key); all.truncate(many) }
        all.sort_unstable_by_key(key);
        all.into_iter().filter_map(|(r, i)| Some((r, self.hit(i)?))).take(most).collect()
    }

    pub fn is_fixed(&self, id: u32) -> bool {
        self.nodes.get(id as usize).is_some_and(|n| n.note == FIXED)
    }

    pub fn chart(&self, id: u32, w: f64, h: f64, disk: bool) -> Chart {
        let mut c = Chart { types: self.types.clone(), ..Default::default() };
        if self.path(id).is_some() && w >= 1.0 && h >= 1.0 { self.lay(id, [0.0, 0.0, w, h], disk, &mut c) }
        c
    }

    fn lay(&self, id: u32, r: Rect, disk: bool, out: &mut Chart) {
        let n = &self.nodes[id as usize];
        let whole = self.weight(id, disk) as f64;
        let [x, y, w, h] = r;
        let round = |v: f64| (v * 10.0).round() / 10.0;
        if !n.dir || w < 3.0 || h < 3.0 {
            out.files.push([id as f64, round(x), round(y), round(w), round(h), n.kind as f64]);
            return;
        }
        out.folders.push([id as f64, round(x), round(y), round(w), round(h)]);
        // What is smaller than a pixel or two goes together in one block.
        let least = whole / (w * h) * 2.0;
        let shown: Vec<u32> = self.children(id, disk).into_iter().take_while(|c| self.weight(*c, disk) as f64 >= least && self.weight(*c, disk) > 0).collect();
        let mut weights: Vec<f64> = shown.iter().map(|c| self.weight(*c, disk) as f64).collect();
        let rest = whole - weights.iter().sum::<f64>();
        if rest > 0.0 { weights.push(rest) }
        for (i, r) in squarify(&weights, r).into_iter().enumerate() {
            match shown.get(i) { Some(c) => self.lay(*c, r, disk, out), None => out.files.push([id as f64, round(r[0]), round(r[1]), round(r[2]), round(r[3]), OTHER as f64]) }
        }
    }

    /// The entry for this path. None when the map doesn't have it.
    pub fn locate(&self, path: &Path) -> Option<u32> {
        let mut i = 0;
        for c in path.strip_prefix(&self.root).ok()?.components() {
            let want = c.as_os_str().to_string_lossy().to_lowercase();
            i = self.children(i, false).into_iter().find(|k| self.nodes[*k as usize].name.to_lowercase() == want)?;
        }
        Some(i)
    }

    /// Takes a deleted file or folder out, so the sizes above it are right again.
    pub fn forget(&mut self, paths: &[&Path]) {
        for p in paths { self.take_out(p) }
        // Sorting looks at every file, so only once.
        if paths.iter().any(|p| p.starts_with(&self.root)) { self.types = sort_types(&mut self.nodes) }
    }

    fn take_out(&mut self, path: &Path) {
        let Some(mut i) = self.locate(path).filter(|i| *i != 0) else { return };
        let n = &self.nodes[i as usize];
        let (size, disk, files, folders) = (n.size, n.disk, n.files, n.folders + n.dir as u32);
        self.nodes[i as usize].gone = true;
        while i != 0 {
            i = self.nodes[i as usize].parent;
            self.nodes[i as usize].size -= size;
            self.nodes[i as usize].disk -= disk;
            self.nodes[i as usize].files -= files;
            self.nodes[i as usize].folders -= folders;
        }
    }
}

/// The file types that take up the most space. Each gets a colour, the rest share one.
fn sort_types(nodes: &mut [Node]) -> Vec<FileType> {
    const COLOURS: usize = 12;
    // Up to 16 letters fit in one number, which is much faster than a text for each of a million files.
    let ext = |n: &Node| -> u128 {
        let b = n.name.as_bytes();
        let Some(dot) = b.iter().rev().take(13).position(|c| *c == b'.').filter(|l| *l > 0 && l + 1 < b.len()) else { return 0 };
        b[b.len() - dot..].iter().fold(0, |k, c| k << 8 | c.to_ascii_lowercase() as u128)
    };
    let text = |k: u128| String::from_utf8_lossy(&k.to_be_bytes()).trim_start_matches('\0').to_string();
    // Something in a deleted folder isn't marked itself. Parents come first, so one pass is enough.
    let mut out: Vec<bool> = nodes.iter().map(|n| n.gone).collect();
    for i in 1..nodes.len() { out[i] |= out[nodes[i].parent as usize] }
    let mut sum: std::collections::HashMap<u128, (u64, u32, u64)> = std::collections::HashMap::new();
    for (n, _) in nodes.iter().zip(&out).filter(|(n, out)| !n.dir && !**out) {
        let s = sum.entry(ext(n)).or_default();
        s.0 += n.size;
        s.1 += 1;
        s.2 += n.disk;
    }
    sum.remove(&0);
    let mut all: Vec<FileType> = sum.iter().map(|(k, (size, files, disk))| FileType { name: text(*k), size: *size, disk: *disk, files: *files }).collect();
    all.sort_unstable_by(|a, b| b.size.cmp(&a.size).then(a.name.cmp(&b.name)));
    all.truncate(COLOURS);
    let keys: Vec<u128> = all.iter().map(|t| t.name.bytes().fold(0, |k, c| k << 8 | c as u128)).collect();
    nodes.par_iter_mut().filter(|n| !n.dir).for_each(|n| {
        let e = ext(n);
        n.kind = keys.iter().position(|k| *k == e).map_or(OTHER, |i| i as u8);
    });
    all
}

/// Saved maps start with this. Change it when the format changes, then old ones are ignored.
const FORMAT: &[u8; 8] = b"CSMAP\x03\0\0";

impl Map {
    /// Everything as plain bytes, so the map is there right away the next time.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(self.nodes.len() * 60);
        let text = |o: &mut Vec<u8>, s: &str| { o.extend((s.len() as u32).to_le_bytes()); o.extend(s.as_bytes()) };
        o.extend(FORMAT);
        text(&mut o, &self.root.to_string_lossy());
        o.extend(self.log.id.to_le_bytes());
        o.extend(self.log.next.to_le_bytes());
        o.extend((self.nodes.len() as u32).to_le_bytes());
        for n in &self.nodes {
            for v in [n.parent, n.files, n.folders, n.first, n.count, n.modified] { o.extend(v.to_le_bytes()) }
            o.extend(n.size.to_le_bytes());
            o.extend(n.disk.to_le_bytes());
            o.extend(n.own.to_le_bytes());
            o.extend([n.kind, n.dir as u8 | (n.gone as u8) << 1 | n.note << 2]);
            text(&mut o, &n.name);
        }
        o.extend((self.types.len() as u32).to_le_bytes());
        for t in &self.types { text(&mut o, &t.name); o.extend(t.size.to_le_bytes()); o.extend(t.disk.to_le_bytes()); o.extend(t.files.to_le_bytes()) }
        o
    }

    /// None for anything that isn't exactly a saved map.
    pub fn from_bytes(b: &[u8]) -> Option<Map> {
        struct In<'a>(&'a [u8]);
        impl In<'_> {
            fn take<const N: usize>(&mut self) -> Option<[u8; N]> { let (a, rest) = self.0.split_first_chunk::<N>()?; self.0 = rest; Some(*a) }
            fn u32(&mut self) -> Option<u32> { self.take().map(u32::from_le_bytes) }
            fn u64(&mut self) -> Option<u64> { self.take().map(u64::from_le_bytes) }
            fn text(&mut self) -> Option<Box<str>> {
                let n = self.u32()? as usize;
                let (a, rest) = self.0.split_at_checked(n)?;
                self.0 = rest;
                std::str::from_utf8(a).ok().map(Into::into)
            }
        }
        let mut i = In(b);
        if &i.take::<8>()? != FORMAT { return None }
        let root = PathBuf::from(&*i.text()?);
        let log = journal::Mark { id: i.u64()?, next: i.u64()? as i64 };
        let count = i.u32()? as usize;
        if count == 0 || count > b.len() / 54 { return None }
        let mut nodes = Vec::with_capacity(count);
        for n in 0..count {
            let [parent, files, folders, first, kids, modified] = [i.u32()?, i.u32()?, i.u32()?, i.u32()?, i.u32()?, i.u32()?];
            let (size, disk, own) = (i.u64()?, i.u64()?, i.u64()?);
            let [kind, flags] = i.take()?;
            // Children always come after their folder. Anything else could send a later walk in circles.
            if (n > 0 && parent as usize >= n) || first as usize + kids as usize > count || (kids > 0 && first as usize <= n) { return None }
            nodes.push(Node { name: i.text()?, parent, size, disk, own, modified, note: flags >> 2 & 3, files, folders, first, count: kids, kind, dir: flags & 1 != 0, gone: flags & 2 != 0 });
        }
        let mut types = Vec::new();
        for _ in 0..i.u32()?.min(64) { types.push(FileType { name: i.text()?.into(), size: i.u64()?, disk: i.u64()?, files: i.u32()? }) }
        i.0.is_empty().then_some(Map { root, nodes, types, unreadable: 0, log })
    }
}

/// The smallest piece of room a file can take on this drive.
fn cluster(root: &Path) -> u64 {
    let (mut sectors, mut bytes) = (0, 0);
    let ok = unsafe { GetDiskFreeSpaceW(&HSTRING::from(root.as_os_str()), Some(&mut sectors), Some(&mut bytes), None, None) }.is_ok();
    if ok && sectors > 0 && bytes > 0 { sectors as u64 * bytes as u64 } else { 4096 }
}

#[derive(Serialize)]
pub struct Drive {
    pub path: String,
    pub label: String,
    pub total: u64,
    pub free: u64,
    /// Seconds since it was read, when its map is still there.
    pub read: Option<u64>,
}

pub fn drives() -> Vec<Drive> {
    let bits = unsafe { GetLogicalDrives() };
    (0..26).filter(|i| bits & (1 << i) != 0).filter_map(|i| {
        let path = format!("{}:\\", (b'A' + i) as char);
        let h = HSTRING::from(&path);
        // 2 is a USB stick, 3 a built-in disk.
        if !matches!(unsafe { GetDriveTypeW(&h) }, 2 | 3) { return None }
        let (mut total, mut free, mut label) = (0, 0, [0u16; 64]);
        unsafe {
            GetDiskFreeSpaceExW(&h, None, Some(&mut total), Some(&mut free)).ok()?;
            let _ = GetVolumeInformationW(&h, Some(&mut label), None, None, None, None);
        }
        let end = label.iter().position(|c| *c == 0).unwrap_or(0);
        Some(Drive { path, label: String::from_utf16_lossy(&label[..end]), total, free, read: None })
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Needs admin rights: how long the real drives take, and whether the sizes fit. Only reads.
    #[test]
    #[ignore]
    fn real_speed() {
        for d in drives() {
            let t = std::time::Instant::now();
            let Some(m) = Map::read_table(Path::new(&d.path), &Progress::default()) else { println!("SPEED {} not readable", d.path); continue };
            let v = m.view(0, true).unwrap();
            println!("SPEED {} {} ms, {} files, {:.1} GB, on disk {:.1} GB, Windows says {:.1} GB used", d.path, t.elapsed().as_millis(), v.files, v.size as f64 / 1e9, v.disk as f64 / 1e9, (d.total - d.free) as f64 / 1e9);
            for (n, f) in [("list", Box::new(|| { m.view(0, true); }) as Box<dyn Fn()>), ("blocks", Box::new(|| { m.chart(0, 1070.0, 266.0, true); })), ("find", Box::new(|| { m.find("dll", &Filter::default(), true); })), ("save", Box::new(|| { m.to_bytes(); }))] {
                let t = std::time::Instant::now();
                f();
                println!("SPEED    {n} {} ms", t.elapsed().as_millis());
            }
        }
    }

    #[test]
    fn builds_from_the_file_table() {
        let mut t = mft::Table::default();
        let mut add = |number, dir, parent, name: &str, size: u64, attrs| t.add(mft::Record { number, dir, size, attrs, alloc: if dir { 0 } else { size.next_multiple_of(4096) }, has_size: !dir, names: vec![mft::Name { parent, name: name.into() }], ..Default::default() });
        add(5, true, 5, ".", 0, 0);
        add(0, false, 5, "$MFT", 999, 0);
        add(31, false, 30, "one.bin", 100, 0);
        add(30, true, 5, "Games", 0, 0);
        add(32, true, 30, "deep", 0, 0);
        add(33, false, 32, "two.bin", 50, 0);
        add(34, true, 5, "Link", 0, 0x400);
        // a second name of one.bin, a compressed file, a OneDrive folder, and the change journal in $Extend
        let mut other = t.links[2];
        other.parent = 32;
        t.links.push(other);
        let mut add = |number, dir, parent, name: &str, size: u64, alloc, attrs| t.add(mft::Record { number, dir, size, attrs, alloc, has_size: !dir, names: vec![mft::Name { parent, name: name.into() }], ..Default::default() });
        add(36, false, 32, "packed.bin", 9000, 4096, 0x400);
        add(37, true, 5, "OneDrive", 0, 0, 0x400);
        add(38, false, 37, "here.txt", 10, 4096, 0x400);
        add(39, false, 37, "cloud.txt", 5000, 0, 0x400);
        add(11, true, 5, "$Extend", 0, 0, 0);
        add(40, false, 11, "$UsnJrnl", 0, 8192, 0);
        let m = Map::from_table(Path::new("X:\\"), &t, &Progress::default()).unwrap();
        let v = m.view(0, true).unwrap();
        let all = Filter::default();
        let names: Vec<(&str, u64, u64)> = v.parts.iter().map(|p| (p.name.as_str(), p.size, p.disk)).collect();
        assert_eq!(names, [("Games", 9150, 12288), ("NTFS tables and logs", 12288, 12288), ("OneDrive", 10, 4096)]);
        assert!(m.is_fixed(v.parts[1].id) && !m.is_fixed(v.parts[0].id));
        let games = m.view(v.parts[0].id, true).unwrap();
        let deep = m.view(games.parts[0].id, true).unwrap();
        assert!(deep.parts.iter().any(|p| p.name == "one.bin" && p.size == 0 && p.note == AGAIN));
        assert_eq!(m.find("*.BIN", &all, false).hits.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["packed.bin", "one.bin", "two.bin", "one.bin"], "both names of one file");
        assert_eq!(m.find("*.*", &all, true).count, m.find("", &all, true).count);
        assert_eq!((m.find("", &all, true).count, m.find("deep", &all, true).hits.len(), m.find("nothing", &all, true).count), (5, 1, 0));
        assert_eq!(m.path(games.parts[0].id).unwrap(), Path::new("X:\\Games\\deep"));
    }

    #[test]
    fn searches_can_be_narrowed() {
        let root = std::env::temp_dir().join(format!("cleansweep-test-find-{}", std::process::id()));
        for (p, n) in [("Trips\\Big Holiday Video.mp4", 5000), ("Trips\\holiday.txt", 10), ("Other\\video of a holiday.mp4", 900), ("Other\\Vidéo ÉTÉ.mp4", 20)] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), vec![0; n]).unwrap();
        }
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(400 * 86400);
        std::fs::File::options().write(true).open(root.join("Trips\\holiday.txt")).unwrap().set_modified(old).unwrap();
        let m = Map::build(&root, &Progress::default()).unwrap();
        let m = Map::from_bytes(&m.to_bytes()).unwrap();
        let names = |t: &str, f: Filter| m.find(t, &f, false).hits.into_iter().map(|h| h.name).collect::<Vec<_>>();
        assert_eq!(names("video HOLIDAY", Filter::default()), ["Big Holiday Video.mp4", "video of a holiday.mp4"], "words in any order");
        assert_eq!(names("holiday *.txt", Filter::default()), ["holiday.txt"]);
        assert_eq!(names("été", Filter::default()), ["Vidéo ÉTÉ.mp4"]);
        assert_eq!(names("", Filter { min: 800, max: Some(1000), ..Default::default() }), ["video of a holiday.mp4"]);
        assert_eq!(names("", Filter { older: Some(365), ..Default::default() }), ["holiday.txt"]);
        assert_eq!(names("", Filter { newer: Some(30), ..Default::default() }).len(), 3);
        assert_eq!(names("holiday", Filter { folder: m.locate(&root.join("Trips")), ..Default::default() }).len(), 2);
        assert_eq!(names("trips", Filter::default()), ["Trips"]);
        assert_eq!(m.best("holiday", 9).iter().map(|(r, h)| (*r, h.name.as_str())).collect::<Vec<_>>(), [(0, "holiday.txt"), (2, "Big Holiday Video.mp4"), (2, "video of a holiday.mp4")]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_renewed_map_equals_a_new_one() {
        let root = std::env::temp_dir().join(format!("cleansweep-test-renew-{}", std::process::id()));
        let put = |p: &str, n: usize| { std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap(); std::fs::write(root.join(p), vec![0; n]).unwrap() };
        for (p, n) in [("a\\one.bin", 100), ("a\\deep\\two.bin", 50), ("b\\three.bin", 30), ("c\\gone\\x.bin", 9), ("four.bin", 7)] { put(p, n) }
        let old = Map::build(&root, &Progress::default()).unwrap();
        // Grown, new, a new folder in a new folder, deleted, and a folder moved with all that is in it.
        put("a\\one.bin", 5000);
        put("b\\new.bin", 3);
        put("b\\fresh\\inner\\y.bin", 40);
        std::fs::remove_dir_all(root.join("c\\gone")).unwrap();
        std::fs::rename(root.join("a\\deep"), root.join("b\\moved")).unwrap();
        let all = |m: &Map| {
            let mut v: Vec<_> = (0..m.nodes.len() as u32).filter_map(|i| { let n = &m.nodes[i as usize]; Some((m.path(i)?, n.size, n.disk, n.files, n.folders)) }).collect();
            v.sort();
            v
        };
        let new = old.renew(&["a", "b", "c", "c\\gone"].map(|p| root.join(p)));
        assert_eq!(all(&new), all(&Map::build(&root, &Progress::default()).unwrap()));
        assert!(Map::from_bytes(&new.to_bytes()).is_some(), "still in the right order");
        assert_eq!(all(&old.renew(&[])), all(&old), "nothing changed, nothing read");
        std::fs::remove_dir_all(root).unwrap();
    }

    /// How long a real drive takes to catch up. Only reads.
    #[test]
    #[ignore]
    fn real_refresh() {
        for d in drives() {
            let root = Path::new(&d.path);
            println!("{} log {:?}", d.path, journal::mark(root));
            let t = std::time::Instant::now();
            let Some(m) = Map::build(root, &Progress::default()) else { continue };
            let read = t.elapsed();
            let t = std::time::Instant::now();
            let new = m.refresh();
            println!("{} {} files read in {} ms, refreshed: {:?} in {} ms", d.path, m.nodes.len(), read.as_millis(), new.as_ref().map(|n| n.nodes.len()), t.elapsed().as_millis());
            for q in ["dll", "holiday video", "*.mp4"] { let t = std::time::Instant::now(); let n = m.find(q, &Filter::default(), true).count; let a = t.elapsed(); m.best(q, 20); println!("   {q}: {n} in {} ms, best in {} ms", a.as_millis(), (t.elapsed() - a).as_millis()) }
        }
    }

    #[test]
    fn sizes_add_up_and_shrink_after_deleting() {
        let root = std::env::temp_dir().join(format!("cleansweep-test-map-{}", std::process::id()));
        for (p, n) in [("a\\one.bin", 100), ("a\\deep\\two.bin", 50), ("b\\three.bin", 30), ("four.bin", 7)] {
            std::fs::create_dir_all(root.join(p).parent().unwrap()).unwrap();
            std::fs::write(root.join(p), vec![0; n]).unwrap();
        }
        let mut m = Map::build(&root, &Progress::default()).unwrap();
        let bytes = m.to_bytes();
        let saved = Map::from_bytes(&bytes).unwrap();
        assert_eq!((saved.view(0, false).unwrap().size, saved.nodes.len(), saved.types[0].files), (187, m.nodes.len(), 4));
        for cut in 0..bytes.len() { assert!(Map::from_bytes(&bytes[..cut]).is_none()) }
        for i in 0..bytes.len() {
            let mut b = bytes.clone();
            b[i] ^= 0xff;
            if let Some(m) = Map::from_bytes(&b) { m.chart(0, 300.0, 200.0, true); m.find("a", &Filter::default(), true); m.best("a", 5); m.view(1, true); }
        }
        let v = m.view(0, false).unwrap();
        assert_eq!((v.size, v.files, v.parts.len()), (187, 4, 3));
        assert_eq!((v.parts[0].name.as_str(), v.parts[0].size, v.parts[0].files, v.parts[0].folders, v.folders), ("a", 150, 2, 1, 3));
        let c = m.chart(0, 400.0, 300.0, false);
        let area: f64 = c.files.iter().map(|f| f[3] * f[4]).sum();
        assert!((area - 120_000.0).abs() < 600.0 && c.files.len() == 4 && c.folders.len() == 4, "{area}");
        assert!(c.types[0].name == "bin" && c.types[0].files == 4 && c.files[0][5] == 0.0);
        let deep = m.view(m.view(v.parts[0].id, false).unwrap().parts[1].id, false).unwrap();
        assert_eq!((deep.way.len(), deep.way[1]), (3, v.parts[0].id));
        assert_eq!(m.path(v.parts[0].id).unwrap(), root.join("a"));
        assert_eq!(measure(&root).0, 187);
        let deep = m.locate(&root.join("a\\DEEP")).unwrap();
        assert!(m.path(deep).unwrap().to_string_lossy().to_lowercase().ends_with("\\a\\deep"));
        assert!(m.locate(&root.join("A\\nothing")).is_none() && m.locate(Path::new("Q:\\A")).is_none());
        m.forget(&[&root.join("A\\deep")]);
        assert!(m.locate(&root.join("A\\deep")).is_none());
        assert_eq!((m.view(0, false).unwrap().size, m.view(v.parts[0].id, false).unwrap().size), (137, 100));
        assert_eq!((m.view(0, false).unwrap().folders, m.chart(0, 400.0, 300.0, false).types[0].files), (2, 3));
        let stop = Progress::default();
        stop.cancel.store(true, Ordering::Relaxed);
        assert!(Map::build(&root, &stop).is_none());
        std::fs::remove_dir_all(root).unwrap();
    }
}
