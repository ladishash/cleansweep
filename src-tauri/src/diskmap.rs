//! Reading folders fast, and the map of where a drive's space goes.
//! The method (batched listings on a few low-priority threads, children as one run of ids) follows
//! rustyfiles by Özer Güzel, MIT License, see THIRD_PARTY.md.
use crate::mft;
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_BELOW_NORMAL};
use windows::core::HSTRING;

pub struct Entry { pub name: String, pub dir: bool, /** Leads somewhere else. Files of OneDrive and compressed files don't count as links. */ pub link: bool, pub size: u64, /** Seconds since 1601. */ pub modified: u64 }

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

struct Node { name: Box<str>, parent: u32, size: u64, /** Room it takes on the disk. */ disk: u64, files: u32, folders: u32, first: u32, count: u32, /** Place of its file type in `types`. */ kind: u8, dir: bool, gone: bool, /** What is special about it, see below. */ note: u8 }

/// Another name of a file that is already counted elsewhere.
const AGAIN: u8 = 1;
/// The drive's own bookkeeping. There is nothing to open or remove.
const FIXED: u8 = 2;

/// Files that are too small or too rare to get a colour of their own.
const OTHER: u8 = 255;

/// Entry 0 is the drive. The children of a folder are one run of ids, all bigger than its own.
pub struct Map { root: PathBuf, nodes: Vec<Node>, types: Vec<FileType>, pub unreadable: u32 }

#[derive(Clone, Serialize)]
pub struct FileType { pub name: String, pub size: u64, pub disk: u64, pub files: u32 }

struct Raw { name: Box<str>, dir: bool, size: u64, disk: u64, note: u8 }

struct Listing { base: u32, parent: u32, entries: Vec<Raw> }

struct Walk<'a> { cluster: u64, next: AtomicU32, unreadable: AtomicU32, done: Mutex<Vec<Listing>>, progress: &'a Progress }

fn walk<'s>(s: &rayon::Scope<'s>, w: &'s Walk<'s>, dir: PathBuf, id: u32) {
    if w.progress.cancel.load(Ordering::Relaxed) { return }
    let (mut entries, mut bytes) = (Vec::new(), 0);
    if !list(&dir, |e| if !e.link {
        let size = if e.dir { 0 } else { e.size };
        bytes += size;
        entries.push(Raw { name: e.name.into_boxed_str(), dir: e.dir, size, disk: size.next_multiple_of(w.cluster), note: 0 });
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
        let w = Walk { cluster: cluster(root), next: AtomicU32::new(1), unreadable: AtomicU32::new(0), done: Mutex::new(Vec::new()), progress };
        POOL.scope(|s| walk(s, &w, root.to_path_buf(), 0));
        if progress.cancel.load(Ordering::Relaxed) { return None }
        Some(Map::assemble(root, w.done.into_inner().unwrap(), w.unreadable.into_inner()))
    }

    /// The drive's own file table holds everything in one place. Reading it takes seconds, but needs admin rights and NTFS.
    pub fn read_table(root: &Path, progress: &Progress) -> Option<Map> {
        let drive = root.to_string_lossy();
        if drive.len() != 3 { return None }
        Map::from_table(root, &mft::read_volume(&drive[..2], &progress.cancel).ok()?, progress)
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
                entries.push(Raw { name: name.into(), dir: e.dir(), size, disk: if again { 0 } else { e.alloc }, note: if again { AGAIN } else { 0 } });
            }
            if record == TOP && own > 0 { entries.push(Raw { name: "NTFS tables and logs".into(), dir: false, size: own, disk: own, note: FIXED }) }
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
        let blank = |r: Raw, parent| Node { name: r.name, parent, size: r.size, disk: r.disk, note: r.note, files: !r.dir as u32, folders: 0, first: 0, count: 0, kind: OTHER, dir: r.dir, gone: false };
        done.sort_unstable_by_key(|l| l.base);
        let mut nodes = Vec::with_capacity(1 + done.iter().map(|l| l.entries.len()).sum::<usize>());
        nodes.push(blank(Raw { name: root.to_string_lossy().into(), dir: true, size: 0, disk: 0, note: 0 }, 0));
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
        Map { root: root.to_path_buf(), nodes, types, unreadable }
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

    /// Every file below `id` as a block, down to what can still be seen.
    /// Files and folders by a part of their name, or by "*.mp4". Without a text: the biggest files.
    pub fn find(&self, text: &str, kind: Option<u8>, disk: bool) -> Found {
        const MOST: usize = 300;
        let text = text.trim().to_lowercase();
        let text = if matches!(text.as_str(), "*" | "*.*") { String::new() } else { text };
        let ending = text.strip_prefix('*').filter(|t| t.starts_with('.') && !t.contains('*'));
        let fits = |n: &Node| {
            // A file with several names is listed once, unless someone looks for one of the names.
            if n.note == FIXED || (n.note != 0 && text.is_empty()) || n.gone || kind.is_some_and(|k| n.dir || n.kind != k) { return false }
            if text.is_empty() { return !n.dir }
            let name = n.name.to_lowercase();
            match ending { Some(e) => !n.dir && name.ends_with(e), None => name.contains(&text) }
        };
        let mut all: Vec<u32> = POOL.install(|| (1..self.nodes.len() as u32).into_par_iter().filter(|i| fits(&self.nodes[*i as usize])).collect());
        // Something in a deleted folder isn't marked itself.
        if self.nodes.iter().any(|n| n.gone) { all.retain(|i| self.path(*i).is_some()) }
        let files = all.iter().map(|i| &self.nodes[*i as usize]).filter(|n| !n.dir);
        let (size, on_disk) = files.fold((0, 0), |s, n| (s.0 + n.size, s.1 + n.disk));
        let count = all.len();
        if count > MOST { all.select_nth_unstable_by_key(MOST, |i| std::cmp::Reverse(self.weight(*i, disk))); all.truncate(MOST) }
        all.sort_unstable_by_key(|i| (std::cmp::Reverse(self.weight(*i, disk)), *i));
        let hits = all.into_iter().filter_map(|id| {
            let n = &self.nodes[id as usize];
            Some(Hit { id, name: n.name.to_string(), folder: self.path(n.parent)?.to_string_lossy().into_owned(), size: n.size, disk: n.disk, dir: n.dir, kind: n.kind })
        }).collect();
        Found { hits, count, size, disk: on_disk }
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
const FORMAT: &[u8; 8] = b"CSMAP\x02\0\0";

impl Map {
    /// Everything as plain bytes, so the map is there right away the next time.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut o = Vec::with_capacity(self.nodes.len() * 48);
        let text = |o: &mut Vec<u8>, s: &str| { o.extend((s.len() as u32).to_le_bytes()); o.extend(s.as_bytes()) };
        o.extend(FORMAT);
        text(&mut o, &self.root.to_string_lossy());
        o.extend((self.nodes.len() as u32).to_le_bytes());
        for n in &self.nodes {
            for v in [n.parent, n.files, n.folders, n.first, n.count] { o.extend(v.to_le_bytes()) }
            o.extend(n.size.to_le_bytes());
            o.extend(n.disk.to_le_bytes());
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
        let count = i.u32()? as usize;
        if count == 0 || count > b.len() / 42 { return None }
        let mut nodes = Vec::with_capacity(count);
        for n in 0..count {
            let [parent, files, folders, first, kids] = [i.u32()?, i.u32()?, i.u32()?, i.u32()?, i.u32()?];
            let (size, disk) = (i.u64()?, i.u64()?);
            let [kind, flags] = i.take()?;
            // Children always come after their folder. Anything else could send a later walk in circles.
            if (n > 0 && parent as usize >= n) || first as usize + kids as usize > count || (kids > 0 && first as usize <= n) { return None }
            nodes.push(Node { name: i.text()?, parent, size, disk, note: flags >> 2 & 3, files, folders, first, count: kids, kind, dir: flags & 1 != 0, gone: flags & 2 != 0 });
        }
        let mut types = Vec::new();
        for _ in 0..i.u32()?.min(64) { types.push(FileType { name: i.text()?.into(), size: i.u64()?, disk: i.u64()?, files: i.u32()? }) }
        i.0.is_empty().then_some(Map { root, nodes, types, unreadable: 0 })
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
            for (n, f) in [("list", Box::new(|| { m.view(0, true); }) as Box<dyn Fn()>), ("blocks", Box::new(|| { m.chart(0, 1070.0, 266.0, true); })), ("find", Box::new(|| { m.find("dll", None, true); })), ("save", Box::new(|| { m.to_bytes(); }))] {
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
        let names: Vec<(&str, u64, u64)> = v.parts.iter().map(|p| (p.name.as_str(), p.size, p.disk)).collect();
        assert_eq!(names, [("Games", 9150, 12288), ("NTFS tables and logs", 12288, 12288), ("OneDrive", 10, 4096)]);
        assert!(m.is_fixed(v.parts[1].id) && !m.is_fixed(v.parts[0].id));
        let games = m.view(v.parts[0].id, true).unwrap();
        let deep = m.view(games.parts[0].id, true).unwrap();
        assert!(deep.parts.iter().any(|p| p.name == "one.bin" && p.size == 0 && p.note == AGAIN));
        assert_eq!(m.find("*.BIN", None, false).hits.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["packed.bin", "one.bin", "two.bin", "one.bin"], "both names of one file");
        assert_eq!(m.find("*.*", None, true).count, m.find("", None, true).count);
        assert_eq!((m.find("", None, true).count, m.find("deep", None, true).hits.len(), m.find("nothing", None, true).count), (5, 1, 0));
        assert_eq!(m.path(games.parts[0].id).unwrap(), Path::new("X:\\Games\\deep"));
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
            if let Some(m) = Map::from_bytes(&b) { m.chart(0, 300.0, 200.0, true); m.find("a", None, true); m.view(1, true); }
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
