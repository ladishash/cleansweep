//! Finds what a program left behind. Only looks, never changes anything.
use crate::apps::{self, App, Kind as AppKind};
use crate::env::Env;
use crate::guard::{self, Guard};
use crate::names::{self, Hit, TermInput, Terms};
use crate::reg;
use rayon::prelude::*;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind { Folder, File, RegKey, RegValue, Firewall, Service, Task }

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    pub id: usize,
    pub kind: Kind,
    pub path: String,
    pub value: Option<String>,
    /// Readable form of a name that Windows stores encoded.
    pub label: Option<String>,
    pub reason: String,
    pub size: u64,
    /// Ticked by default.
    pub sure: bool,
    /// Set when saves or personal files inside this folder are listed on their own: only these parts go, not the folder.
    #[serde(skip)] pub parts: Option<Vec<PathBuf>>,
    pub saves: bool,
    /// A folder without a single file in it, so nothing gets lost with it.
    pub empty: bool,
    /// Parent folders or keys up to this one may go too once they are empty.
    #[serde(skip)] pub tidy_to: Option<String>,
}

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Scan {
    /// Number of this scan. The window sends it back, so ids can't be mixed up between scans.
    pub token: u64,
    pub items: Vec<Item>,
    pub notes: Vec<String>,
    pub still_installed: bool,
    /// Only for several programs at once: which of them each item belongs to.
    pub owners: Vec<usize>,
    /// Only for old leftovers: items the user chose not to see again.
    pub kept: Vec<usize>,
}

const SAVE_DIRS: &[&str] = &["save", "saves", "savegame", "savegames", "savedgame", "savedgames", "savedata", "saveddata", "savefiles", "saveslots"];
/// Folders where programs keep what the user made: projects, browser profiles, unsaved work.
const PERSONAL_DIRS: &[&str] = &[
    "backup", "backups", "btbackup", "captures", "databases", "documents", "draft", "drafts", "exports", "fxchains", "modssource", "mods", "mybuild", "mydocuments",
    "myprojects", "mysource", "mywork", "notes", "presets", "profiles", "project", "projectlibrary", "projects", "projecttemplates", "recordings", "replay",
    "replays", "resolveprojectlibrary", "resolveprojects", "scenes", "screenshot", "screenshots", "sessions", "sketches", "tracktemplates", "userdata",
    "usermissions", "userpresets", "userscripts", "usersights", "userskins", "vault", "vaults", "workspace", "workspaces", "worlds",
];
/// Files that only lie in a folder with personal data, such as a browser profile.
const PERSONAL_FILES: &[&str] = &["login data", "bookmarks", "places.sqlite", "logins.json", "key4.db", "project.db"];
const SAVE_EXTS: &[&str] = &["sav", "save", "savegame", "sl2", "es3", "ess"];
const SKIP_PARENTS: &[&str] = &[
    "packages", "temp", "windows", "application data", "package cache", "programs", "connecteddevicesplatform", "crashdumps", "common files",
    "windowsapps", "my games", "cleansweep", "history", "temporary internet files",
];
const SKIP_KEYS: &[&str] = &["classes", "policies", "wow6432node", "clients", "registeredapplications", "odbc", "khronos"];

pub fn folder_size(p: &Path) -> u64 {
    crate::diskmap::measure(p).0
}

/// Only folders inside, if anything. What can't be read counts as full.
pub fn is_empty(dir: &Path) -> bool {
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        let mut full = false;
        let read = crate::diskmap::list(&d, |e| if e.dir && !e.link { stack.push((d.join(e.name), depth + 1)) } else { full = true });
        if full || !read || depth > 32 { return false }
    }
    true
}

/// "48C4687D-9760-4F5B-BAB3-60351B0841E4": a name that tells nothing.
pub fn is_bare_guid(s: &str) -> bool {
    s.len() == 36 && s.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && s.chars().all(|c| c == '-' || c.is_ascii_hexdigit())
}

pub fn holds_personal(dir: &Path) -> bool {
    !matches!(sort_out(dir, 0, &[], true), Tree::Plain(_))
}

enum Tree {
    /// Nothing personal inside: the folder can go as a whole.
    Plain(u64),
    Keep(&'static str, u64),
    Mixed { parts: Vec<PathBuf>, size: u64, keep: Vec<(PathBuf, &'static str, u64)> },
}

/// Separates saves and personal files from the rest of a folder, in a single walk.
/// `personal` off: only `apart` is separated.
fn sort_out(dir: &Path, depth: usize, apart: &[String], personal: bool) -> Tree {
    const SAVES: &str = "Looks like save games";
    const PERSONAL: &str = "May hold your own files, such as projects or a profile";
    let name = dir.file_name().map(|n| names::norm(&n.to_string_lossy())).unwrap_or_default();
    // An empty "Saves" holds nothing to keep.
    let personal = personal && !((SAVE_DIRS.contains(&name.as_str()) || PERSONAL_DIRS.contains(&name.as_str())) && is_empty(dir));
    if personal && SAVE_DIRS.contains(&name.as_str()) { return Tree::Keep(SAVES, folder_size(dir)) }
    if personal && PERSONAL_DIRS.contains(&name.as_str()) { return Tree::Keep(PERSONAL, folder_size(dir)) }
    if depth > 64 && apart.is_empty() { return Tree::Plain(folder_size(dir)) }
    let mut subdirs = Vec::new();
    let (mut parts, mut size) = (Vec::new(), 0);
    let mut listed = false;
    let mut entries = Vec::new();
    crate::diskmap::list(dir, |e| if !e.link { entries.push(e) });
    for e in entries {
        let p = dir.join(&e.name);
        if e.dir { subdirs.push(p); continue }
        let own = |p: &Path| !apart.is_empty() && guard::key(p).is_some_and(|k| apart.contains(&k));
        if own(&p) { listed = true; continue }
        if personal && p.extension().is_some_and(|x| SAVE_EXTS.contains(&x.to_string_lossy().to_lowercase().as_str())) { return Tree::Keep(SAVES, folder_size(dir)) }
        if personal && PERSONAL_FILES.contains(&e.name.to_lowercase().as_str()) { return Tree::Keep(PERSONAL, folder_size(dir)) }
        size += e.size;
        parts.push(p);
    }
    let mut keep = Vec::new();
    let before = subdirs.len();
    subdirs.retain(|d| apart.is_empty() || !guard::key(d).is_some_and(|k| apart.contains(&k)));
    listed |= subdirs.len() < before;
    let trees: Vec<Tree> = crate::diskmap::POOL.install(|| subdirs.par_iter().map(|d| sort_out(d, depth + 1, apart, personal)).collect());
    for (d, tree) in subdirs.into_iter().zip(trees) {
        match tree {
            Tree::Plain(n) => { size += n; parts.push(d) }
            Tree::Keep(why, n) => keep.push((d, why, n)),
            Tree::Mixed { parts: p, size: n, keep: k } => { listed = true; size += n; parts.extend(p); keep.extend(k) }
        }
    }
    if keep.is_empty() && !listed { Tree::Plain(size) } else { Tree::Mixed { parts, size, keep } }
}

/// For guesses about unknown programs: anything that could be progress or the user's own work.
pub fn may_hold_saves(dir: &Path) -> bool {
    let mut seen = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 5_000 { return true }
            let n = e.file_name().to_string_lossy().to_lowercase();
            if n.contains("save") || n.contains("backup") || ["persistent", "players", "revert", "profile", "scripts", "script.txt"].contains(&n.as_str()) { return true }
            if e.file_type().is_ok_and(|t| t.is_dir()) { stack.push(e.path()) }
        }
    }
    false
}

/// Does this text name something inside `dir`? "C:\Foo" must not match "C:\Foo Bar".
pub fn mentions(text: &str, dir: &str) -> bool {
    let low = text.to_lowercase().replace('/', "\\");
    low.match_indices(dir).any(|(i, m)| {
        let end = low[i + m.len()..].chars().next();
        let start = low[..i].chars().next_back();
        end.is_none_or(|c| matches!(c, '\\' | '"' | '\'' | ',' | '|' | '<') || (c == ' ' && dir.ends_with(".exe"))) && start.is_none_or(|c| !c.is_alphanumeric())
    })
}

pub fn dirs_in(p: &Path) -> Vec<(PathBuf, String)> {
    std::fs::read_dir(p).into_iter().flatten().flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()) && !guard::is_link(&e.path()))
        .map(|e| (e.path(), e.file_name().to_string_lossy().into_owned()))
        .collect()
}

pub struct Scanner<'a> {
    pub env: &'a Env,
    pub app: &'a App,
    pub terms: Terms,
    guard: Guard,
    /// The program's own folder, lower case. Only set when it clearly is this program's, so paths can be matched against it.
    pub dir: Option<String>,
    /// False when an equal name proves too little: a folder of files, or a Store app called "Photos".
    trust_names: bool,
    apart: Vec<String>,
    pub out: Scan,
}

/// Is a program with a name or maker like this folder's still installed? "Epic Games" and "Epic Games Launcher".
/// Then things with the folder's name may well be that program's.
fn related(folder: &App, all: &[App]) -> bool {
    let n = names::norm(&names::clean(&folder.name));
    all.iter().filter(|a| a.id != folder.id).any(|a| {
        let (name, maker) = (names::norm(&a.name), names::norm(&a.publisher));
        name.contains(&n) || maker.contains(&n) || (maker.chars().count() >= 4 && n.contains(&maker))
            || a.dir.as_ref().is_some_and(|d| d.components().any(|c| names::norm(&c.as_os_str().to_string_lossy()) == n))
    })
}

pub fn guard_for(env: &Env, app: &App, all: &[App]) -> Guard {
    // A picked folder has no rights inside a program that is still installed, even if it is the only thing there.
    let own = app.dir.as_deref().filter(|_| app.kind != AppKind::Folder);
    let others: Vec<(String, PathBuf)> = all.iter().filter(|a| !same(a, app)).filter_map(|a| Some((a.name.clone(), a.dir.clone()?))).collect();
    Guard::new(env, own, &others)
}

fn same(a: &App, b: &App) -> bool {
    a.id == b.id || (a.steam_id.is_some() && a.steam_id == b.steam_id)
}

pub fn scan(env: &Env, app: &App, all: &[App]) -> Scan {
    scan_beside(env, app, all, &[])
}

fn scanner<'a>(env: &'a Env, app: &'a App, all: &[App], apart: Vec<String>) -> Scanner<'a> {
    let leaf = app.dir.as_deref().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned());
    let key_name = app.reg_key.as_deref().and_then(|k| k.rsplit('\\').next()).filter(|k| !k.contains('{') && !k.starts_with("Steam App "));
    let other_makers: Vec<String> = all.iter().filter(|a| !same(a, app)).map(|a| a.publisher.clone()).collect();
    let mut other_names = Vec::new();
    for a in all.iter().filter(|a| !same(a, app)) {
        other_names.push(a.name.clone());
        if let Some(l) = a.dir.as_deref().and_then(|d| d.file_name()) { other_names.push(l.to_string_lossy().into_owned()) }
    }
    let terms = Terms::new(TermInput {
        name: &app.name, publisher: &app.publisher,
        // A guessed folder proves nothing about the name.
        dir_leaf: leaf.as_deref().filter(|_| !app.dir_is_guess && app.dir.as_deref().is_some_and(|d| owns(app, d))),
        key_name, products: &app.facts.products, exe_stems: &app.facts.exes, weak_names: &app.facts.projects, other_names: &other_names, other_makers: &other_makers, is_game: matches!(app.kind, AppKind::Steam | AppKind::Epic | AppKind::Folder),
    });
    let guard = guard_for(env, app, all);
    let dir_ok = app.dir.as_deref().filter(|d| guard.check(d).is_ok() && owns(app, d));
    let trust_names = match app.kind { AppKind::Desktop | AppKind::Steam | AppKind::Epic => true, AppKind::Folder => !app.facts.exes.is_empty() && !related(app, all), AppKind::Store => false };
    Scanner { env, app, trust_names, apart, dir: dir_ok.and_then(guard::key), terms, guard, out: Scan { still_installed: apps::is_installed(app), ..Default::default() } }
}

/// Folders with the program's name in places where the scan itself doesn't look, taken from the maps of the drives.
pub fn elsewhere(env: &Env, app: &App, all: &[App], maps: &[std::sync::Arc<crate::diskmap::Map>]) -> Vec<PathBuf> {
    const MOST: usize = 12;
    let s = scanner(env, app, all, vec![]);
    if !s.trust_names || app.kind == AppKind::Folder { return vec![] }
    let words: Vec<String> = s.terms.strong.iter().filter(|t| t.chars().count() >= 4).cloned().collect();
    if words.is_empty() { return vec![] }
    // The scan knows these places and has its own rules for them.
    let known: Vec<String> = [&env.local, &env.roaming, &env.local_low, &env.program_data, &env.windows].into_iter().chain(&env.program_files).chain(&env.start_menus).filter_map(|p| guard::key(p)).collect();
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    for m in maps {
        let quick = |n: &str| { let n = names::norm(n); words.iter().any(|w| n.contains(w.as_str())) && s.terms.hit(&n) == Hit::Strong };
        for p in m.folders(quick) {
            let Some(k) = guard::key(&p) else { continue };
            // Parts of other projects, and hidden folders of tools.
            if k.split('\\').any(|c| c == "node_modules" || c.starts_with(['.', '$'])) || known.iter().any(|d| guard::within(&k, d)) { continue }
            if s.dir.as_ref().is_some_and(|d| guard::within(&k, d)) || out.iter().any(|(o, _)| guard::within(&k, o)) || !p.is_dir() || s.guard.check(&p).is_err() { continue }
            out.push((k, p));
            if out.len() >= MOST { break }
        }
    }
    out.into_iter().map(|(_, p)| p).collect()
}

/// `listed`: items another scan already shows. They stay on their own there, so this scan leaves them out of its folders.
fn scan_beside(env: &Env, app: &App, all: &[App], listed: &[Item]) -> Scan {
    let apart = listed.iter().filter(|i| matches!(i.kind, Kind::Folder | Kind::File)).filter_map(|i| guard::key(Path::new(&i.path))).collect();
    let mut s = scanner(env, app, all, apart);
    s.install_dir();
    s.steam();
    s.epic();
    s.package();
    s.folders();
    s.crash_dumps();
    s.shortcuts();
    s.registry_keys();
    s.registry_values();
    if env.system {
        s.firewall();
        s.services();
        s.tasks();
    }
    s.deep();
    s.before();
    s.listed();
    s.elsewhere();
    if app.kind == AppKind::Folder && s.out.items.iter().any(|i| i.kind == Kind::Service) {
        s.out.notes.push("A Windows service runs from this folder, so its program is probably still installed. Look for it in the list of programs first. Nothing is ticked.".into());
        for i in &mut s.out.items { i.sure = false }
    }
    settle(&mut s.out);
    s.out
}

/// Is the registered folder really this program's? Some register the folder their folder is in, such as "D:\\Games".
pub fn owns(app: &App, dir: &Path) -> bool {
    if app.kind != AppKind::Desktop { return true }
    let name = names::norm(&names::clean(&app.name));
    let vendor = names::vendor_word(&app.publisher);
    let words: Vec<String> = app.name.split(|c: char| !c.is_alphanumeric()).map(names::norm)
        .filter(|w| w.chars().count() >= 3 && !names::is_generic(w) && *w != vendor).collect();
    // The name can also be one or two levels up, as in "Google\\Chrome\\Application".
    dir.components().rev().filter_map(|c| match c { std::path::Component::Normal(c) => Some(names::norm(&c.to_string_lossy())), _ => None }).take(3).enumerate().any(|(up, part)| {
        if part == name { return true }
        // A guessed folder needs the whole name. A folder named after the maker may hold its other programs.
        if app.dir_is_guess || names::is_generic(&part) || part == vendor || part == names::norm(&app.publisher) { return false }
        name.contains(&part) || part.contains(&name) || words.iter().any(|w| part.contains(w.as_str()))
            || (up == 0 && app.facts.exes.iter().any(|e| names::exe_name(e) == part))
    })
}

impl Scanner<'_> {
    /// Makes room for a new path. False when it is already listed.
    fn make_room(&mut self, k: &str, sure: bool) -> bool {
        let of = |i: &Item| (i.kind == Kind::Folder || i.kind == Kind::File).then(|| guard::key(Path::new(&i.path))).flatten();
        let have: Vec<(String, bool)> = self.out.items.iter().filter_map(|i| Some((of(i)?, i.sure))).collect();
        if have.iter().any(|(h, _)| guard::within(k, h)) { return false }
        // The new folder holds folders found earlier. It takes their place, unless they are more certain than it is.
        if !sure && have.iter().any(|(h, s)| *s && guard::within(h, k)) { return false }
        self.out.items.retain(|i| !of(i).is_some_and(|h| guard::within(&h, k)));
        true
    }

    pub fn path(&mut self, p: &Path, sure: bool, personal: bool, reason: &str, tidy_to: Option<&Path>) {
        if !p.exists() || self.guard.check(p).is_err() { return }
        let Some(k) = guard::key(p) else { return };
        if !self.make_room(&k, sure) { return }
        let text = |p: &Path| p.to_string_lossy().into_owned();
        let top = tidy_to.map(text);
        let mut add = |path: &Path, reason: String, size: u64, sure: bool, saves: bool, parts: Option<Vec<PathBuf>>, tidy_to: Option<String>| {
            let kind = if path.is_dir() { Kind::Folder } else { Kind::File };
            self.out.items.push(Item { id: 0, kind, path: text(path), value: None, label: None, reason, size, sure: sure && !saves, saves, empty: false, parts, tidy_to });
        };
        // Also among the user's own documents: without a file in it there is nothing to lose.
        if p.is_dir() && is_empty(p) {
            add(p, format!("{reason}. It is empty"), 0, sure, false, None, top);
            if let Some(i) = self.out.items.last_mut() { i.empty = true }
            return;
        }
        if !p.is_dir() {
            return add(p, reason.into(), p.metadata().map(|m| m.len()).unwrap_or(0), sure, personal, None, top);
        }
        if personal { return add(p, reason.into(), folder_size(p), false, true, None, top) }
        match sort_out(p, 0, &self.apart, true) {
            Tree::Plain(size) => add(p, reason.into(), size, sure, false, None, top),
            Tree::Keep(why, size) => add(p, why.into(), size, false, true, None, top),
            Tree::Mixed { parts, size, keep } => {
                let top = top.or_else(|| Some(text(p)));
                let rest = if keep.is_empty() { "The rest of it is listed separately" } else { "Its saves or personal files are listed separately" };
                if !parts.is_empty() { add(p, format!("{reason}. {rest}"), size, sure, false, Some(parts), top.clone()) }
                for (path, why, size) in keep { add(&path, why.into(), size, false, true, None, top.clone()) }
            }
        }
    }

    fn install_dir(&mut self) {
        let Some(d) = self.app.dir.clone().filter(|d| d.exists()) else { return };
        if self.app.kind == AppKind::Folder && self.app.facts.exes.is_empty() && self.guard.check(&d).is_ok() {
            // No program in it that anyone can see, but it can still hold saves, such as what is left of an old game.
            let save = !d.is_dir() && d.extension().is_some_and(|x| SAVE_EXTS.contains(&x.to_string_lossy().to_lowercase().as_str()));
            self.path(&d, true, save, if d.is_dir() { "The folder you picked" } else { "The file you picked" }, None);
            return;
        }
        match self.guard.check(&d) {
            Ok(()) if self.dir.is_some() => self.path(&d, true, false, "The program's own folder", None),
            Ok(()) => self.path(&d, false, false, "Probably its folder, but it may hold other programs too", None),
            Err(why) => self.out.notes.push(format!("Left {} alone because {why}.", d.display())),
        }
    }

    fn steam(&mut self) {
        let (Some(id), Some(steam)) = (self.app.steam_id.clone(), self.env.steam.clone()) else { return };
        for lib in apps::steam_libraries(self.env) {
            for sub in ["shadercache", "compatdata", "workshop\\content", "downloading", "temp"] {
                self.path(&lib.join("steamapps").join(sub).join(&id), true, false, "Steam data for this game", None);
            }
            self.path(&lib.join(format!("steamapps\\workshop\\appworkshop_{id}.acf")), true, false, "Steam Workshop list for this game", None);
        }
        for (user, _) in dirs_in(&steam.join("userdata")) {
            let d = user.join(&id);
            let has_saves = std::fs::read_dir(d.join("remote")).is_ok_and(|mut r| r.next().is_some());
            self.path(&d, true, has_saves, if has_saves { "Steam Cloud saves" } else { "Steam data for this game" }, None);
        }
        self.path(&steam.join(format!("appcache\\stats\\UserGameStatsSchema_{id}.bin")), true, false, "Steam achievements cache", None);
        self.path(&steam.join(format!("config\\stplug-in\\{id}.lua")), false, false, "Steam plug-in file for this game, may be needed to reinstall it", None);
    }

    /// The launcher deletes this file itself. It is only left when the launcher went first.
    fn epic(&mut self) {
        if self.app.kind != AppKind::Epic { return }
        if let Some(f) = self.app.manifest.clone() { self.path(&f, true, false, "Epic's note that this game is installed", None) }
    }

    /// What Windows keeps for a Store app. Normally it goes along with the app.
    fn package(&mut self) {
        let Some(f) = self.app.family.clone() else { return };
        self.path(&self.env.local.join("Packages").join(f), true, false, "Data folder of this app", None);
    }

    /// How a name match counts for this program.
    fn weigh(&self, h: Hit) -> Hit {
        match h { Hit::Strong if !self.trust_names => Hit::Weak, Hit::Weak if !self.trust_names => Hit::No, h => h }
    }

    fn folders(&mut self) {
        let e = self.env;
        let game = matches!(self.app.kind, AppKind::Steam | AppKind::Epic | AppKind::Folder);
        // (folder, may hold personal files, look one level deeper)
        let mut roots: Vec<(PathBuf, bool, bool)> = vec![
            (e.local.clone(), false, true), (e.local.join("Programs"), false, true), (e.roaming.clone(), false, true),
            // Unity games keep their saves here under any name they like.
            (e.local_low.clone(), game, true),
            (e.program_data.clone(), false, true),
            (e.documents.clone(), true, true), (e.documents.join("My Games"), true, true), (e.saved_games.clone(), true, true), (e.public_documents.clone(), true, false),
        ];
        roots.extend(e.program_files.iter().chain(&e.common_files).map(|p| (p.clone(), false, true)));
        for (root, personal, deeper) in roots {
            if root.as_os_str().is_empty() { continue }
            for (p, name) in dirs_in(&root) {
                match self.weigh(self.terms.hit(&name)) {
                    _ if self.terms.is_other_maker(&name) => {}
                    Hit::No => {}
                    h => { self.named_folder(&p, h, personal, None); continue }
                }
                let low = name.to_lowercase();
                if !deeper || SKIP_PARENTS.contains(&low.as_str()) || (low == "microsoft" && self.terms.vendor != "microsoft") { continue }
                for (q, sub) in dirs_in(&p) {
                    let h = self.weigh(self.terms.pair_hit(&name, &sub));
                    if h != Hit::No { self.named_folder(&q, h, personal, Some(&p)) }
                }
            }
        }
    }

    /// A folder that goes by its name. When its programs come from someone else, the name says too little.
    fn named_folder(&mut self, p: &Path, h: Hit, personal: bool, tidy_to: Option<&Path>) {
        let ours = &self.app.facts.signers;
        let theirs = if h == Hit::Strong && !ours.is_empty() { crate::sign::signers_in(p, 2) } else { vec![] };
        match theirs.first().filter(|_| !theirs.iter().any(|s| ours.contains(s))) {
            Some(other) => { let why = format!("Same name, but its files were signed by {other}"); self.path(p, false, personal, &why, tidy_to) }
            None => self.path(p, h == Hit::Strong, personal, why(h), tidy_to),
        }
    }

    fn is_listed(&self, k: &str) -> bool {
        self.out.items.iter().filter(|i| matches!(i.kind, Kind::Folder | Kind::File)).filter_map(|i| guard::key(Path::new(&i.path))).any(|h| guard::within(k, &h))
    }

    /// What was found before uninstalling and is still there. The same rules decide again whether it may go.
    fn before(&mut self) {
        for i in self.app.facts.before.clone() {
            match i.kind {
                Kind::Folder | Kind::File => {
                    if guard::key(Path::new(&i.path)).is_some_and(|k| self.is_listed(&k)) { continue }
                    // Its saves are sorted out again, so nothing personal gets ticked.
                    self.path(Path::new(&i.path), i.sure, i.saves, &i.reason, i.tidy_to.as_deref().map(Path::new))
                }
                Kind::RegKey if !reg::exists(&i.path) => {}
                Kind::Service if !reg::exists(&i.path) => {}
                Kind::Task if !Path::new(&i.path).exists() => {}
                Kind::RegValue | Kind::Firewall if reg::value(&i.path, i.value.as_deref().unwrap_or_default()).is_err() => {}
                _ => self.reg_item(i.kind, i.path, i.value, i.sure, &i.reason, i.tidy_to),
            }
        }
    }

    /// What Windows Installer noted for this program alone.
    fn listed(&mut self) {
        let key = |p: &PathBuf| guard::key(p);
        let shared: Vec<String> = self.env.common_files.iter().filter_map(key).collect();
        let own: Vec<String> = [&self.env.documents, &self.env.saved_games, &self.env.public_documents].into_iter().chain(&self.env.desktops).filter_map(key).collect();
        let mut files: Vec<(String, PathBuf)> = Vec::new();
        for l in self.app.facts.listed.clone() {
            let b = l.as_bytes();
            // "02:\\Software\\Foo\\name": the hive, then a key, then a value. Hives of 64-bit programs start with a 2.
            if b.len() > 4 && b[..2].iter().all(u8::is_ascii_digit) && &b[2..4] == b":\\" {
                let hive = match &l[..2] { "01" | "21" => "HKCU", "02" | "22" => "HKLM", _ => continue };
                let Some((k, _)) = l[4..].rsplit_once('\\') else { continue };
                let k = match k.split_once('\\') {
                    Some((soft, rest)) if &l[..2] == "02" && soft.eq_ignore_ascii_case("software") && !rest.to_lowercase().starts_with("wow6432node") => format!("{hive}\\{soft}\\WOW6432Node\\{rest}"),
                    _ => format!("{hive}\\{k}"),
                };
                // The key can hold more than this one value, so that is for the user to decide.
                if reg::exists(&k) { self.reg_item(Kind::RegKey, k, None, false, LISTED, None) }
                continue;
            }
            let p = PathBuf::from(&l);
            let Some(k) = guard::key(&p) else { continue };
            if self.dir.as_ref().is_some_and(|d| guard::within(&k, d)) || !p.is_file() || self.is_listed(&k) { continue }
            files.push((k, p));
        }
        let mut apart: Vec<(String, PathBuf)> = Vec::new();
        // The outermost folder that may go at all, for each file.
        let mut tops: std::collections::BTreeMap<String, Vec<(String, PathBuf)>> = Default::default();
        let mut may: std::collections::HashMap<String, bool> = Default::default();
        for f in files {
            let mut up: Vec<&str> = f.0.match_indices('\\').map(|(i, _)| &f.0[..i]).skip(1).collect();
            up.retain(|d| !own.iter().chain(&shared).any(|o| guard::within(d, o)));
            let top = up.into_iter().find(|d| *may.entry(d.to_string()).or_insert_with(|| self.guard.check(Path::new(d)).is_ok())).map(String::from);
            match top { Some(d) => tops.entry(d).or_default().push(f), None => apart.push(f) }
        }
        for (d, f) in tops { self.gather(&d, f, &mut apart) }
        const MOST: usize = 40;
        if apart.len() > MOST { self.out.notes.push(format!("Windows lists {} more single files of this program. They lie in folders that hold other things too, so they aren't shown.", apart.len() - MOST)) }
        for (k, p) in apart.into_iter().take(MOST) {
            self.path(&p, !shared.iter().any(|s| guard::within(&k, s)), own.iter().any(|o| guard::within(&k, o)), LISTED, None)
        }
    }

    /// Hundreds of single files help nobody. A folder stands for them when they are nearly all that is in it, and is only
    /// ticked when they are everything. Otherwise the same goes for each folder inside.
    fn gather(&mut self, dir: &str, files: Vec<(String, PathBuf)>, apart: &mut Vec<(String, PathBuf)>) {
        let n = files.len();
        if n <= 3 { return apart.extend(files) }
        let real = files[0].1.ancestors().find(|a| guard::key(a).as_deref() == Some(dir)).map_or_else(|| PathBuf::from(dir), Path::to_path_buf);
        let all = count_files(&real, n * 2);
        if n * 5 >= all * 4 {
            let why = if n >= all { LISTED.to_string() } else { format!("{LISTED}: {n} of the {all} files in it") };
            return self.path(&real, n >= all, false, &why, None);
        }
        let mut inside: std::collections::BTreeMap<String, Vec<(String, PathBuf)>> = Default::default();
        for f in files {
            match f.0[dir.len() + 1..].find('\\') { Some(i) => inside.entry(f.0[..dir.len() + 1 + i].to_string()).or_default().push(f), None => apart.push(f) }
        }
        for (d, f) in inside { self.gather(&d, f, apart) }
    }

    /// The name alone proves little there, so none of these starts ticked.
    fn elsewhere(&mut self) {
        for p in self.app.facts.elsewhere.clone() {
            if guard::key(&p).is_some_and(|k| self.is_listed(&k)) { continue }
            // Among someone's videos or documents it is most likely something they made themselves.
            let e = self.env;
            let own = [&e.documents, &e.saved_games, &e.public_documents].into_iter().chain(&e.desktops).chain(&e.keep).filter_map(|o| guard::key(o));
            let personal = guard::key(&p).is_some_and(|k| own.into_iter().any(|o| guard::within(&k, &o)));
            self.path(&p, false, personal, "Has its name, but lies in an unusual place", None);
        }
    }

    fn crash_dumps(&mut self) {
        let files: Vec<PathBuf> = std::fs::read_dir(self.env.local.join("CrashDumps")).into_iter().flatten().flatten().map(|e| e.path()).collect();
        for f in files {
            let n = f.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            let ours = n.ends_with(".dmp") && self.app.facts.exes.iter().any(|x| {
                n.strip_prefix(&format!("{}.exe.", x.to_lowercase())).is_some_and(|r| r.starts_with(|c: char| c.is_ascii_digit()))
            });
            if ours && names::exe_name(n.split(".exe").next().unwrap_or("")).len() > 3 { self.path(&f, true, false, "Crash dump", None) }
        }
    }

    fn shortcuts(&mut self) {
        let pins = self.env.pins();
        let roots: Vec<PathBuf> = self.env.desktops.iter().chain(&self.env.start_menus).cloned().chain([pins, self.env.recent()]).collect();
        for root in roots {
            let mut stack = vec![(root.clone(), 0)];
            while let Some((d, depth)) = stack.pop() {
                for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        // Desktop folders are the user's own, so only look at what lies on the desktop itself.
                        if depth < 3 && !guard::is_link(&p) && !self.env.desktops.contains(&root) { stack.push((p, depth + 1)) }
                    } else if self.is_our_shortcut(&p) {
                        // The program's outermost folder in the Start menu.
                        let top = d.strip_prefix(&root).ok().and_then(|r| r.components().next()).map(|c| root.join(c)).unwrap_or_default();
                        let why = if root == self.env.recent() { "In the list of recent files" } else if self.app.kind == AppKind::Folder { "Shortcut to this folder" } else { "Shortcut to this program" };
                        // A script in Startup that runs with this program, such as python.exe, is something of its own.
                        let stem = p.file_stem().unwrap_or_default().to_string_lossy().into_owned();
                        let startup = p.parent().and_then(|d| d.file_name()).is_some_and(|n| n.eq_ignore_ascii_case("Startup"));
                        self.path(&p, !startup || self.named(&stem), false, why, (d != root).then_some(top.as_path()));
                    }
                }
            }
        }
    }

    fn is_our_shortcut(&self, p: &Path) -> bool {
        let ext = p.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        if p.metadata().map_or(0, |m| m.len()) > 1_000_000 { return false }
        match ext.as_str() {
            "url" => {
                let text = String::from_utf8_lossy(&std::fs::read(p).unwrap_or_default()).to_lowercase();
                self.app.steam_id.as_ref().is_some_and(|id| {
                    text.lines().any(|l| l.trim().strip_prefix("url=steam://rungameid/").is_some_and(|r| r.trim() == id))
                })
            }
            // Shortcuts store their target as plain text, in one of two encodings.
            "lnk" => self.dir.as_ref().is_some_and(|dir| {
                let bytes = std::fs::read(p).unwrap_or_default();
                let wide = |skip: usize| {
                    let u: Vec<u16> = bytes[skip.min(bytes.len())..].chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                    String::from_utf16_lossy(&u)
                };
                let ends = [format!("{dir}\\"), format!("{dir}\0")];
                [String::from_utf8_lossy(&bytes).into_owned(), wide(0), wide(1)].iter().map(|t| t.to_lowercase()).any(|t| ends.iter().any(|e| t.contains(e)))
            }),
            _ => false,
        }
    }

    pub fn reg_item(&mut self, kind: Kind, path: String, value: Option<String>, sure: bool, reason: &str, tidy_to: Option<String>) {
        if kind == Kind::RegKey {
            if self.guard.check_reg_key(&path).is_err() { return }
            let low = path.to_lowercase();
            if self.out.items.iter().any(|i| i.kind == Kind::RegKey && guard::within(&low, &i.path.to_lowercase())) { return }
        }
        if self.out.items.iter().any(|i| i.kind == kind && i.path == path && i.value == value) { return }
        self.out.items.push(Item { id: 0, kind, path, value, label: None, reason: reason.into(), size: 0, sure, parts: None, saves: false, empty: false, tidy_to });
    }

    fn registry_keys(&mut self) {
        if let Some(k) = self.app.reg_key.clone().filter(|k| reg::exists(k)) {
            self.reg_item(Kind::RegKey, k, None, true, "Entry in the list of installed programs", None);
        }
        for root in self.env.software.clone() {
            if let Some(id) = &self.app.steam_id {
                let k = format!("{root}\\Valve\\Steam\\Apps\\{id}");
                if reg::exists(&k) { self.reg_item(Kind::RegKey, k, None, true, "Steam entry for this game", None) }
            }
            for name in reg::subkeys(&root) {
                let low = name.to_lowercase();
                if SKIP_KEYS.contains(&low.as_str()) || (low == "microsoft" && self.terms.vendor != "microsoft") { continue }
                let k = format!("{root}\\{name}");
                match self.weigh(self.terms.hit(&name)) {
                    _ if self.terms.is_other_maker(&name) => {}
                    Hit::No => {}
                    h => { self.reg_item(Kind::RegKey, k, None, h == Hit::Strong, why(h), None); continue }
                }
                for sub in reg::subkeys(&k) {
                    let h = self.weigh(self.terms.pair_hit(&name, &sub));
                    if h != Hit::No { self.reg_item(Kind::RegKey, format!("{k}\\{sub}"), None, h == Hit::Strong, why(h), Some(k.clone())) }
                }
            }
            // Windows shows the same App Paths under WOW6432Node.
            if let Some(dir) = self.dir.clone().filter(|_| !root.ends_with("WOW6432Node")) {
                let paths = format!("{root}\\Microsoft\\Windows\\CurrentVersion\\App Paths");
                for sub in reg::subkeys(&paths) {
                    let k = format!("{paths}\\{sub}");
                    if reg::read_string(&k, "").is_some_and(|v| mentions(&v, &dir)) { self.reg_item(Kind::RegKey, k, None, true, "Lets Windows find the program by name", None) }
                }
            }
        }
    }

    fn registry_values(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        const CV: &str = "Microsoft\\Windows\\CurrentVersion";
        const NT: &str = "Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags";
        // (key, the path is in the value's name, why)
        let lists = [
            (format!("{CV}\\Run"), false, "Starts with Windows"),
            (format!("{CV}\\RunOnce"), false, "Starts with Windows"),
            (format!("{NT}\\Layers"), true, "Compatibility setting"),
            (format!("{NT}\\Compatibility Assistant\\Store"), true, "Compatibility history"),
            ("Microsoft\\DirectX\\UserGpuPreferences".to_string(), true, "Graphics card preference"),
            ("Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\MuiCache".to_string(), true, "Name remembered by Windows"),
            (format!("{CV}\\Explorer\\FeatureUsage\\AppSwitched"), true, "Usage history"),
            (format!("{CV}\\Explorer\\FeatureUsage\\ShowJumpView"), true, "Usage history"),
            (format!("{CV}\\Explorer\\TypedPaths"), false, "Address typed in Explorer"),
        ];
        for root in self.env.software.clone() {
            for (sub, in_name, reason) in &lists {
                let k = format!("{root}\\{sub}");
                for (name, v) in reg::values(&k) {
                    let text = if *in_name { name.clone() } else { apps::expand(&reg::text(&v)) };
                    if mentions(&text, &dir) { self.reg_item(Kind::RegValue, k.clone(), Some(name), true, reason, None) }
                }
            }
        }
    }

    fn firewall(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        for (name, v) in reg::values(FIREWALL) {
            let text = reg::text(&v);
            let app = text.split('|').find_map(|p| p.strip_prefix("App=")).map(apps::expand);
            if app.is_some_and(|a| mentions(&a, &dir)) { self.reg_item(Kind::Firewall, FIREWALL.into(), Some(name), true, "Firewall rule for this program", None) }
        }
    }

    fn services(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        for name in reg::subkeys(SERVICES) {
            let k = format!("{SERVICES}\\{name}");
            if reg::read_string(&k, "ImagePath").is_some_and(|p| mentions(&apps::expand(&p), &dir)) {
                let shown = reg::read_string(&k, "DisplayName").filter(|d| !d.starts_with('@')).unwrap_or_else(|| name.clone());
                self.reg_item(Kind::Service, k, Some(name), true, &format!("Background service: {shown}"), None);
            }
        }
    }

    fn tasks(&mut self) {
        let Some(dir) = self.dir.clone() else { return };
        let root = self.env.windows.join("System32\\Tasks");
        let mut stack = vec![root.clone()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { stack.push(p); continue }
                let xml = decode(&std::fs::read(&p).unwrap_or_default());
                let ours = xml.split("<Command>").skip(1).any(|c| mentions(&apps::expand(c.split("</Command>").next().unwrap_or("")), &dir));
                if let (true, Ok(rel)) = (ours, p.strip_prefix(&root)) {
                    let name = format!("\\{}", rel.display());
                    self.reg_item(Kind::Task, p.to_string_lossy().into_owned(), Some(name), true, "Scheduled task", None);
                }
            }
        }
    }
}

const LISTED: &str = "In Windows' list of what this program installed";

/// Files in a folder and everything below. Stops counting soon after `enough`.
fn count_files(dir: &Path, enough: usize) -> usize {
    let (mut n, mut stack) = (0, vec![dir.to_path_buf()]);
    while let Some(d) = stack.pop() {
        crate::diskmap::list(&d, |e| if e.link { n += 1 } else if e.dir { stack.push(d.join(e.name)) } else { n += 1 });
        if n > enough { break }
    }
    n
}

pub const FIREWALL: &str = "HKLM\\SYSTEM\\CurrentControlSet\\Services\\SharedAccess\\Parameters\\FirewallPolicy\\FirewallRules";
pub const SERVICES: &str = "HKLM\\SYSTEM\\CurrentControlSet\\Services";

fn why(h: Hit) -> &'static str {
    if h == Hit::Strong { "Named after the program" } else { "Similar name, check it first" }
}

fn decode(b: &[u8]) -> String {
    if b.starts_with(&[0xFF, 0xFE]) {
        let u: Vec<u16> = b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        String::from_utf16_lossy(&u)
    } else {
        String::from_utf8_lossy(b).into_owned()
    }
}

/// The leftovers of a program, plus what belongs to a picked folder that goes with it.
pub fn scan_both(env: &Env, app: &App, folder: &App, all: &[App]) -> Scan {
    let mut a = scan(env, app, all);
    let b = scan_beside(env, folder, all, &a.items);
    merge(&mut a, b, folder);
    a
}

/// The leftovers of several programs in one list. `owners` tells which program each item belongs to.
/// Each program is scanned under its own rules, so nothing is ticked here that wouldn't be when it's scanned alone.
pub fn scan_programs(env: &Env, apps: &[App], all: &[App]) -> Scan {
    let found: Vec<Scan> = crate::diskmap::POOL.install(|| apps.par_iter().map(|a| scan(env, a, all)).collect());
    let place = |i: &Item| matches!(i.kind, Kind::Folder | Kind::File).then(|| guard::key(Path::new(&i.path))).flatten();
    let mut out = Scan::default();
    for (n, (app, mut b)) in apps.iter().zip(found).enumerate() {
        // Something listed before lies in one of these folders, so that folder has to leave it out.
        let mine: Vec<String> = b.items.iter().filter_map(place).collect();
        if out.items.iter().filter_map(place).any(|k| mine.iter().any(|m| *m != k && guard::within(&k, m))) { b = scan_beside(env, app, all, &out.items) }
        // A maybe of an earlier program that clearly is this one's.
        for i in b.items.iter().filter(|i| i.sure) {
            let same = out.items.iter().position(|o| !o.sure && !o.saves && o.kind == i.kind && o.path.eq_ignore_ascii_case(&i.path) && o.value == i.value);
            if let Some(at) = same { (out.items[at], out.owners[at]) = (i.clone(), n) }
        }
        merge(&mut out, b, app);
        out.owners.resize(out.items.len(), n);
    }
    out
}

/// What goes together with several picked files and folders. They are looked at side by side, which saves most of the time.
pub fn scan_all(env: &Env, folders: &[App], all: &[App]) -> Scan {
    let found: Vec<Scan> = crate::diskmap::POOL.install(|| folders.par_iter().map(|f| if plain_file(f) { scan_file(env, f, all) } else { scan(env, f, all) }).collect());
    let place = |i: &Item| matches!(i.kind, Kind::Folder | Kind::File).then(|| guard::key(Path::new(&i.path))).flatten();
    let mut out = Scan::default();
    for (folder, mut b) in folders.iter().zip(found) {
        // Something listed before lies in one of these folders, so that folder has to leave it out.
        let mine: Vec<String> = b.items.iter().filter_map(place).collect();
        if out.items.iter().filter_map(place).any(|k| mine.iter().any(|m| *m != k && guard::within(&k, m))) { b = scan_beside(env, folder, all, &out.items) }
        merge(&mut out, b, folder);
    }
    out
}

/// A picture, a video, a disk image: nothing in Windows is set up around such a file.
fn plain_file(app: &App) -> bool {
    const RUNS: &[&str] = &["exe", "dll", "sys", "com", "scr", "bat", "cmd", "ps1", "vbs", "js", "msi", "ocx", "cpl"];
    app.dir.as_deref().is_some_and(|d| d.is_file() && !d.extension().is_some_and(|x| RUNS.contains(&x.to_string_lossy().to_lowercase().as_str())))
}

/// Only the file and its shortcuts, so that a long selection doesn't take minutes.
fn scan_file(env: &Env, app: &App, all: &[App]) -> Scan {
    let mut s = scanner(env, app, all, vec![]);
    s.install_dir();
    s.shortcuts();
    settle(&mut s.out);
    s.out
}

/// Adds the scan of a picked folder to another scan.
fn merge(a: &mut Scan, b: Scan, folder: &App) {
    let own = folder.dir.as_deref().and_then(guard::key);
    let place = |i: &Item| matches!(i.kind, Kind::Folder | Kind::File).then(|| guard::key(Path::new(&i.path))).flatten();
    for i in b.items {
        let listed = match place(&i) {
            // Inside something that goes anyway. Inside something unticked it stays on the list: the user picked it.
            Some(k) => a.items.iter().any(|o| place(o).is_some_and(|h| h == k || (o.sure && match &o.parts {
                None => guard::within(&k, &h),
                Some(p) => guard::within(&k, &h) && p.iter().filter_map(|p| guard::key(p)).any(|p| guard::within(&k, &p)),
            }))),
            None => a.items.iter().any(|o| o.kind == i.kind && o.path.eq_ignore_ascii_case(&i.path) && o.value == i.value),
        };
        if !listed { a.items.push(i) } else if i.sure && place(&i).is_some_and(|k| Some(k) == own) && let Some(o) = a.items.iter_mut().find(|o| !o.saves && o.path.eq_ignore_ascii_case(&i.path)) { o.sure = true }
    }
    a.notes.extend(b.notes);
    settle(a);
}

/// Numbers the items, and unticks a key when one of the keys inside it is only a maybe.
fn settle(s: &mut Scan) {
    let maybe: Vec<String> = s.items.iter().filter(|i| i.kind == Kind::RegKey && !i.sure).map(|i| i.path.to_lowercase()).collect();
    for (n, i) in s.items.iter_mut().enumerate() {
        i.id = n;
        if i.kind == Kind::RegKey && i.sure && maybe.iter().any(|m| guard::within(m, &i.path.to_lowercase())) { i.sure = false }
    }
}
