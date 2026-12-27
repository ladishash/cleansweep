//! Finds which programs a folder is connected to, so the program itself can go too and not just its folder.
use crate::apps::{self, App, Kind};
use crate::env::Env;
use crate::guard;
use crate::names;
use crate::reg;
use crate::scan;
use rayon::prelude::*;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "camelCase")]
pub enum Relation {
    /// The folder is this program's own folder.
    Here,
    /// The folder is a part of the program's folder.
    Part,
    /// A bigger folder around it that looks like one portable program.
    Main,
    /// The program is installed somewhere inside the folder.
    Inside,
    /// Its files or its name come from this program.
    Made,
    /// The program only opens these files and could do without them.
    Opens,
}

#[derive(Clone, Debug, Serialize)]
pub struct Link { pub app: App, pub why: String, pub relation: Relation }

#[derive(Clone, Debug, Serialize)]
pub struct Trace {
    /// The folder as something that can be removed. None when it must stay.
    pub app: Option<App>,
    pub blocked: Option<String>,
    pub path: String,
    pub links: Vec<Link>,
    /// Names of the folders inside that each hold a program of their own.
    pub programs: Vec<String>,
}

const NAMED_AFTER: &str = "The folder is named after it";

/// File types that say nothing about which program made them.
const COMMON: &[&str] = &[
    "txt", "md", "log", "ini", "cfg", "conf", "json", "xml", "yml", "yaml", "csv", "tsv", "html", "htm", "css", "js", "ts", "url", "lnk", "bat", "cmd", "ps1", "vbs", "sh",
    "exe", "dll", "sys", "msi", "bin", "dat", "db", "tmp", "bak", "old", "zip", "rar", "7z", "gz", "tar", "iso", "cab", "pdf", "doc", "docx", "xls", "xlsx", "ppt", "pptx", "rtf",
    "png", "jpg", "jpeg", "gif", "bmp", "webp", "svg", "ico", "tif", "tiff", "heic", "mp3", "wav", "flac", "ogg", "m4a", "aac", "mp4", "mkv", "avi", "mov", "webm", "ttf", "otf",
];

struct Contents { exts: Vec<String> }

fn contents(dir: &Path) -> Contents {
    let mut count: HashMap<String, usize> = HashMap::new();
    let mut seen = 0;
    let mut stack = vec![(dir.to_path_buf(), 0)];
    'walk: while let Some((d, depth)) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 10_000 { break 'walk }
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() { if depth < 4 && !guard::is_link(&e.path()) { stack.push((e.path(), depth + 1)) } continue }
            let Some(x) = e.path().extension().map(|x| x.to_string_lossy().to_lowercase()) else { continue };
            if !COMMON.contains(&x.as_str()) { *count.entry(x).or_default() += 1 }
        }
    }
    let mut exts: Vec<(String, usize)> = count.into_iter().collect();
    exts.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    Contents { exts: exts.into_iter().take(60).map(|e| e.0).collect() }
}

/// The program Windows opens this kind of file with.
fn opener(env: &Env, ext: &str) -> Option<String> {
    let user = env.software.first()?;
    let choice = reg::read_string(&format!("{user}\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.{ext}\\UserChoice"), "ProgId");
    let class = |sub: &str| env.software.iter().find_map(|r| reg::read_string(&format!("{r}\\Classes\\{sub}"), ""));
    let prog = choice.or_else(|| class(&format!(".{ext}")))?;
    let command = class(&format!("{prog}\\shell\\open\\command"))?;
    guard::key(Path::new(&apps::split_command(&command).0))
}

pub fn trace(env: &Env, dir: &Path, all: &[App]) -> Option<Trace> {
    let k = guard::key(dir)?;
    // Several programs can share one folder, such as the parts of Office. Then none of them is "the" program of it.
    let mut here = all.iter().filter(|a| a.kind != Kind::Folder && !a.hidden && a.dir.as_deref().and_then(guard::key).is_some_and(|d| d == k));
    let known = here.next().filter(|_| here.next().is_none());
    let app = known.cloned().or_else(|| apps::from_folder(dir))?;
    let blocked = scan::guard_for(env, &app, all).check(dir).err();
    let dirs: Vec<(&App, String)> = all.iter().filter(|a| a.kind != Kind::Folder && !a.hidden && a.id != app.id).filter_map(|a| Some((a, a.dir.as_deref().and_then(guard::key)?))).collect();
    let mut found: Vec<(&App, Relation, Vec<String>)> = Vec::new();
    let mut add = |a: &str, rank: Relation, why: String| match found.iter_mut().find(|f: &&mut (&App, Relation, Vec<String>)| f.0.id == a) {
        Some(f) => { f.1 = f.1.min(rank); if !f.2.contains(&why) { f.2.push(why) } }
        None => if let Some(a) = all.iter().find(|x| x.id == a) { found.push((a, rank, vec![why])) },
    };

    // The closest program around it. A game in Steam's folder belongs to the game, not to Steam.
    let shared: Vec<String> = env.protected().iter().filter_map(|p| guard::key(p)).collect();
    if let Some((a, _)) = dirs.iter().filter(|(_, d)| guard::within(&k, d) && *d != k && !shared.iter().any(|s| guard::within(s, d) && !d.ends_with("\\steam"))).max_by_key(|(_, d)| d.len()) {
        if !(a.name.eq_ignore_ascii_case("steam") && known.is_some()) { add(&a.id, Relation::Part, "This folder is part of it".into()) }
    }
    for (a, _) in dirs.iter().filter(|(_, d)| guard::within(d, &k) && *d != k) { add(&a.id, Relation::Inside, "Installed inside this folder".into()) }

    for (a, _) in dirs.iter().filter(|(_, d)| *d == k) { add(&a.id, Relation::Here, "Installed in this folder".into()) }

    // A folder that stays needs no closer look, and shared ones can be huge.
    let inside = if blocked.is_none() { contents(dir) } else { Contents { exts: vec![] } };
    let children: Vec<String> = if blocked.is_none() { scan::dirs_in(dir).into_iter().map(|d| names::norm(&names::clean(&d.1))).collect() } else { vec![] };
    for a in all.iter().filter(|a| a.kind != Kind::Folder && !a.hidden && a.id != app.id) {
        let name = names::norm(&names::clean(&a.name));
        if names::is_generic(&name) || name.chars().count() < 4 { continue }
        // Most project files carry the program's name: .kicad_pro, .blend, .capcut
        for e in &inside.exts { if names::norm(e).starts_with(&name) { add(&a.id, Relation::Made, format!("Its .{e} files belong to it")) } }
        if known.is_none() && children.contains(&name) { add(&a.id, Relation::Made, "It holds a folder named after it".into()) }
        if known.is_none() && blocked.is_none() && named_after(&app.name, &name) { add(&a.id, Relation::Made, NAMED_AFTER.into()) }
    }
    for e in &inside.exts {
        let Some(exe) = opener(env, e) else { continue };
        if let Some((a, _)) = dirs.iter().filter(|(_, d)| guard::within(&exe, d)).max_by_key(|(_, d)| d.len()) { add(&a.id, Relation::Opens, format!("Opens its .{e} files")) }
    }
    found.sort_by_key(|f| f.1);
    let mut links: Vec<Link> = found.into_iter().map(|(a, rank, why)| Link { app: a.clone(), relation: rank, why: why.join(". ") }).collect();

    // A portable program: the picked folder is only a part, its main folder is higher up.
    if known.is_none() && blocked.is_none() && !links.iter().any(|l| l.relation == Relation::Part) {
        if let Some(main) = main_folder(env, dir, all) { links.insert(0, Link { app: main, relation: Relation::Main, why: "The main folder this one is in".into() }) }
    }
    if blocked.is_some() {
        // The folder stays, so only the programs in or around it matter, not whose files lie in it.
        links.retain(|l| matches!(l.relation, Relation::Here | Relation::Part | Relation::Inside));
        if let Some(a) = known { links.insert(0, Link { app: a.clone(), relation: Relation::Here, why: "Installed in this folder".into() }) }
    }
    let mut programs: Vec<String> = Some(dir).filter(|_| blocked.is_none()).map(scan::dirs_in).unwrap_or_default().into_iter().filter(|(p, n)| !names::is_generic(&names::norm(n)) && !apps::read_facts(p).exes.is_empty()).map(|(_, n)| n).collect();
    // A program's own folder has such parts too, but then its .exe lies right in it.
    if programs.len() < 2 || known.is_some() || has_exe(dir) { programs.clear() }
    let app = blocked.is_none().then(|| App { programs_inside: programs.len(), ..app });
    Some(Trace { programs, app, blocked, path: dir.to_string_lossy().into_owned(), links })
}

/// Several files and folders picked at once. Each is checked like a single one. What needs a closer look stays out, with the reason.
pub fn several(env: &Env, picked: &[PathBuf], all: &[App]) -> scan::Scan {
    let mut out = scan::Scan::default();
    let mut seen: Vec<String> = Vec::new();
    let mut todo: Vec<(String, &PathBuf)> = picked.iter().filter_map(|p| Some((guard::key(p)?, p))).collect();
    for p in picked.iter().filter(|p| guard::key(p).is_none()) { out.notes.push(format!("Left {} alone because it is not a normal path.", p.display())) }
    // Shorter first, so a folder comes before what lies in it.
    todo.sort_by_key(|(k, _)| k.len());
    let traces: Vec<Option<Trace>> = crate::diskmap::POOL.install(|| todo.par_iter().map(|(_, dir)| trace(env, dir, all)).collect());
    let mut go = Vec::new();
    for ((k, dir), t) in todo.into_iter().zip(traces) {
        if seen.iter().any(|s| guard::within(&k, s)) { continue }
        let path = dir.display();
        let Some(t) = t else { out.notes.push(format!("Left {path} alone because it is gone or can't be read.")); continue };
        let Some(mut app) = t.app else { out.notes.push(format!("Left {path} alone because {}.", t.blocked.unwrap_or_default())); continue };
        if app.kind != Kind::Folder {
            out.notes.push(format!("Left {path} alone because {} is installed there. Uninstall it from the list of programs.", app.name));
            continue;
        }
        if app.has_uninstaller {
            out.notes.push(format!("Left {path} alone because it has its own uninstaller. Remove it by itself, then CleanSweep can start that."));
            continue;
        }
        // Many installers don't write down where the program is, so its name is all there is to go by.
        if let Some(l) = t.links.iter().find(|l| l.relation == Relation::Made && l.why.contains(NAMED_AFTER)) {
            out.notes.push(format!("Left {path} alone because it may belong to {}, which is installed. Remove it by itself to choose.", l.app.name));
            continue;
        }
        seen.push(k);
        for l in t.links.iter().filter(|l| l.relation != Relation::Opens) { out.notes.push(format!("{} is connected to {}: {}.", app.name, l.app.name, l.why)) }
        if !t.programs.is_empty() { out.notes.push(format!("{} holds {} programs: {}.", app.name, t.programs.len(), t.programs.join(", "))) }
        app.facts = apps::read_facts(dir);
        go.push(app);
    }
    let mut found = scan::scan_all(env, &go, all);
    out.notes.append(&mut found.notes);
    found.notes = out.notes;
    found
}

/// "obs-studio" and "KiCadFiles" are named after OBS Studio and KiCad, "claudes" is not named after Claude.
fn named_after(folder: &str, program: &str) -> bool {
    let mut so_far = String::new();
    let mut chars = folder.chars();
    while so_far.len() < program.len() {
        let Some(c) = chars.next() else { return false };
        so_far.push_str(&names::norm(&c.to_string()));
    }
    so_far == program && chars.next().is_none_or(|c| !c.is_lowercase() && !c.is_numeric())
}

fn has_exe(d: &Path) -> bool {
    std::fs::read_dir(d).into_iter().flatten().flatten().any(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("exe")))
}

fn main_folder(env: &Env, dir: &Path, all: &[App]) -> Option<App> {
    let mut best: Option<PathBuf> = None;
    for up in dir.ancestors().skip(1).take(3) {
        let Some(app) = apps::from_folder(up) else { break };
        if names::is_generic(&names::norm(&app.name)) && !has_exe(up) { continue }
        if scan::guard_for(env, &app, all).check(up).is_err() { break }
        if has_exe(up) { best = Some(up.to_path_buf()) }
    }
    apps::from_folder(&best?)
}
