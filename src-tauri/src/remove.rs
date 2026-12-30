//! Deletes what the user ticked: files to the Recycle Bin, registry entries after a backup.
use crate::apps::App;
use crate::env::Env;
use crate::guard::{self, Guard};
use crate::reg;
use crate::scan::{self, Item, Kind};
use crate::win;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::Write;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Serialize, Debug, Default)]
pub struct Failure { pub path: String, pub error: String }

#[derive(Serialize, Debug, Default)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub removed: Vec<usize>,
    pub failed: Vec<Failure>,
    pub recycled_bytes: u64,
    /// Too big for the Recycle Bin, and the user told Windows to delete it anyway.
    pub deleted_bytes: u64,
    pub backup: Option<String>,
}

const NO_WINDOW: u32 = 0x0800_0000;

struct Backup { dir: PathBuf, used: bool, count: usize, values: Option<PathBuf> }

impl Backup {
    fn file(&mut self, ext: &str) -> Result<PathBuf, String> {
        std::fs::create_dir_all(&self.dir).map_err(|e| format!("could not create the backup folder: {e}"))?;
        self.used = true;
        self.count += 1;
        Ok(self.dir.join(format!("{:03}.{ext}", self.count)))
    }

    fn key(&mut self, path: &str) -> Result<(), String> {
        // "reg export" reports success even when it had to skip something.
        if !reg::readable(path) { return Err("part of it can't be read, so it can't be backed up and was kept".into()) }
        let f = self.file("reg")?;
        let out = Command::new(win::system32("reg.exe").ok_or("reg.exe is missing")?).args(["export", path]).arg(&f).arg("/y").creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
        if out.status.success() && f.metadata().is_ok_and(|m| m.len() > 0) { Ok(()) } else { Err("the backup failed, so it was kept".into()) }
    }

    fn value(&mut self, path: &str, name: &str) -> Result<(), String> {
        let v = reg::open(path).and_then(|k| k.get_raw_value(name)).map_err(|e| e.to_string())?;
        let entry = reg::reg_file_entry(path, name, &v).ok_or("it has an unusual name that can't be backed up, so it was kept")?;
        let failed = |e: std::io::Error| format!("the backup failed, so it was kept: {e}");
        let utf16 = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
        let f = match &self.values {
            Some(f) => f.clone(),
            None => {
                let f = self.file("reg")?;
                std::fs::write(&f, utf16("\u{feff}Windows Registry Editor Version 5.00\r\n\r\n")).map_err(failed)?;
                self.values = Some(f.clone());
                f
            }
        };
        let mut h = std::fs::OpenOptions::new().append(true).open(&f).map_err(failed)?;
        let before = h.metadata().map_err(failed)?.len();
        h.write_all(&utf16(&entry)).and_then(|_| h.sync_data()).map_err(|e| {
            // Half an entry would spoil the ones after it. If it can't be cut off, start a new file next time.
            if h.set_len(before).is_err() { self.values = None }
            failed(e)
        })
    }
}

fn run(program: &str, args: &[&str], envs: &[(&str, &str)]) -> Result<(), String> {
    let out = Command::new(program).args(args).envs(envs.iter().copied()).creation_flags(NO_WINDOW).output().map_err(|e| e.to_string())?;
    if out.status.success() { return Ok(()) }
    let text = format!("{}{}", String::from_utf8_lossy(&out.stderr), String::from_utf8_lossy(&out.stdout));
    Err(text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("Windows refused").to_string())
}

/// Programs that still run from one of the ticked folders.
pub fn running(items: &[&Item]) -> Vec<String> {
    let dirs: Vec<String> = items.iter().filter(|i| i.kind == Kind::Folder || i.kind == Kind::File).flat_map(|i| guard::keys(Path::new(&i.path))).collect();
    let mut names: Vec<String> = win::process_paths().into_iter()
        .filter(|p| guard::key(p).is_some_and(|k| dirs.iter().any(|d| guard::within(&k, d))))
        .filter_map(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())).collect();
    names.sort();
    names.dedup();
    names
}

/// Programs the user has to close. The ticked services don't count, those get stopped.
pub fn to_close(items: &[&Item]) -> Vec<String> {
    let services: Vec<String> = items.iter().filter(|i| i.kind == Kind::Service).filter_map(|i| reg::read_string(&i.path, "ImagePath")).map(|p| p.to_lowercase()).collect();
    running(items).into_iter().filter(|n| !services.iter().any(|s| s.contains(&n.to_lowercase()))).collect()
}

/// Stops the ticked services, because a running one locks its files and shows up as a running program.
pub fn stop_services(items: &[&Item]) {
    for i in items.iter().filter(|i| i.kind == Kind::Service) { win::stop_service(i.value.as_deref().unwrap_or_default()); }
}

fn backup_dir(env: &Env, name: &str) -> PathBuf {
    let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_.".contains(c) { c } else { ' ' }).take(60).collect();
    let safe = safe.trim_matches([' ', '.']);
    let base = format!("{} {}", win::timestamp(), if safe.is_empty() { "program" } else { safe });
    let first = env.backups().join(&base);
    if !first.exists() { return first }
    (2..).map(|n| env.backups().join(format!("{base} ({n})"))).find(|p| !p.exists()).unwrap()
}

pub fn remove(env: &Env, app: &App, all: &[App], items: &[&Item], owner: isize) -> Report {
    let guard = scan::guard_for(env, app, all);
    let mut backup = Backup { dir: backup_dir(env, &app.name), used: false, count: 0, values: None };
    let own = app.dir.as_deref().map(guard::keys).unwrap_or_default();
    let mut files_left = false;
    let mut report = Report::default();
    // Services first, because a running one locks its files.
    let order = |k: Kind| match k { Kind::Service => 0, Kind::Task => 1, Kind::Folder | Kind::File => 2, _ => 3 };
    let mut sorted: Vec<&&Item> = items.iter().collect();
    sorted.sort_by_key(|i| order(i.kind));
    // Windows gets all files at once, and all firewall rules at once.
    let mut rules = firewall(&sorted, &mut backup);
    let mut files = files(&guard, &sorted, owner);
    for item in sorted {
        let result = if item.kind == Kind::Firewall {
            rules.remove(&item.id).unwrap_or(Err("Windows refused".into()))
        } else if let Some(r) = files.remove(&item.id) {
            r
        } else if files_left && app.reg_key.as_deref() == Some(item.path.as_str()) {
            Err("Kept, so the program stays in the list until the rest of its files are gone".into())
        } else {
            one(&guard, item, &mut backup)
        };
        match result {
            Ok(done) => {
                report.removed.push(item.id);
                match done { Done::Recycled => report.recycled_bytes += item.size, Done::Deleted => report.deleted_bytes += item.size, Done::Other => {} }
                tidy(&guard, item);
            }
            Err(error) => {
                files_left |= matches!(item.kind, Kind::Folder | Kind::File) && guard::key(Path::new(&item.path)).is_some_and(|k| own.iter().any(|o| guard::within(&k, o)));
                let path = match &item.value { Some(v) if item.kind != Kind::Task => format!("{} : {v}", item.path), _ => item.path.clone() };
                report.failed.push(Failure { path, error });
            }
        }
    }
    report.backup = backup.used.then(|| backup.dir.to_string_lossy().into_owned());
    report
}

/// Removes items of several programs, each under the rules for its own program.
pub fn remove_each(env: &Env, apps: &[App], owners: &[usize], all: &[App], items: &[&Item], owner: isize) -> Report {
    let mut out = Report::default();
    for (n, app) in apps.iter().enumerate() {
        let mine: Vec<&Item> = items.iter().copied().filter(|i| owners.get(i.id) == Some(&n)).collect();
        if mine.is_empty() { continue }
        let r = remove(env, app, all, &mine, owner);
        out.removed.extend(r.removed);
        out.failed.extend(r.failed);
        out.recycled_bytes += r.recycled_bytes;
        out.deleted_bytes += r.deleted_bytes;
        // One backup folder per program, so with more than one the folder around them.
        out.backup = match (out.backup, r.backup) { (Some(_), Some(_)) => Some(env.backups().to_string_lossy().into_owned()), (a, b) => a.or(b) };
    }
    out
}

enum Done { Recycled, Deleted, Other }

/// All firewall rules in one go, because starting PowerShell takes a while.
fn firewall(items: &[&&Item], backup: &mut Backup) -> HashMap<usize, Result<Done, String>> {
    let mut out = HashMap::new();
    let mut todo = Vec::new();
    for i in items.iter().filter(|i| i.kind == Kind::Firewall) {
        let name = i.value.as_deref().unwrap_or_default();
        match reg::gone(reg::value(&i.path, name)) {
            Ok(true) => { out.insert(i.id, Ok(Done::Other)); }
            Err(e) => { out.insert(i.id, Err(e.to_string())); }
            Ok(false) => match backup.value(&i.path, name) {
                Ok(()) => todo.push((i.id, i.path.as_str(), name)),
                Err(e) => { out.insert(i.id, Err(e)); }
            },
        }
    }
    let script = "$env:CLEANSWEEP_RULES -split \"`n\" | ForEach-Object { Remove-NetFirewallRule -Name ([WildcardPattern]::Escape($_)) -ErrorAction Continue }";
    for part in todo.chunks(40) {
        let names = part.iter().map(|t| t.2).collect::<Vec<_>>().join("\n");
        let result = run(&win::powershell(), &["-NoProfile", "-NonInteractive", "-Command", script], &[("CLEANSWEEP_RULES", &names)]);
        for (id, path, name) in part {
            let gone = reg::gone(reg::value(path, name)).unwrap_or(false);
            out.insert(*id, if gone { Ok(Done::Other) } else { Err(result.clone().err().unwrap_or("Windows kept this rule".into())) });
        }
    }
    out
}

fn files(guard: &Guard, items: &[&&Item], owner: isize) -> HashMap<usize, Result<Done, String>> {
    let mut out = HashMap::new();
    let mut todo: Vec<(usize, PathBuf)> = Vec::new();
    for i in items.iter().filter(|i| matches!(i.kind, Kind::Folder | Kind::File)) {
        let whole = [PathBuf::from(&i.path)];
        out.insert(i.id, Ok(Done::Other));
        if i.empty && Path::new(&i.path).exists() && !scan::is_empty(Path::new(&i.path)) {
            out.insert(i.id, Err("Kept, because something is in it now".into()));
            continue;
        }
        for p in i.parts.as_deref().unwrap_or(&whole) {
            match reg::gone(std::fs::symlink_metadata(p)) {
                Ok(true) => continue,
                Err(e) => { out.insert(i.id, Err(e.to_string())); continue }
                Ok(false) => {}
            }
            match guard.check(p) { Ok(()) => todo.push((i.id, p.clone())), Err(e) => { out.insert(i.id, Err(format!("Kept because {e}"))); } }
        }
    }
    // Two items can share a file. Windows would report the second one as deleted for good.
    let mut paths: Vec<PathBuf> = Vec::new();
    let at: Vec<usize> = todo.iter().map(|(_, p)| paths.iter().position(|x| x == p).unwrap_or_else(|| { paths.push(p.clone()); paths.len() - 1 })).collect();
    let results = win::recycle(&paths, owner);
    for ((id, path), result) in todo.into_iter().zip(at.into_iter().map(|n| results[n].clone())) {
        let Some(slot) = out.get_mut(&id) else { continue };
        match (result, &slot) {
            (Err(e), Ok(_)) => *slot = Err(if items.iter().any(|i| i.id == id && i.parts.is_some()) { format!("{}: {e}", path.display()) } else { e }),
            (Ok(false), Ok(_)) => *slot = Ok(Done::Deleted),
            (Ok(true), Ok(Done::Other)) => *slot = Ok(Done::Recycled),
            _ => {}
        }
    }
    out
}

fn one(guard: &Guard, item: &Item, backup: &mut Backup) -> Result<Done, String> {
    let name = item.value.as_deref().unwrap_or_default();
    let text = |e: std::io::Error| e.to_string();
    match item.kind {
        Kind::Folder | Kind::File => unreachable!("done together in files()"),
        Kind::RegKey => {
            if reg::gone(reg::open(&item.path)).map_err(text)? { return Ok(Done::Other) }
            guard.check_reg_key(&item.path).map_err(|e| format!("Kept because {e}"))?;
            backup.key(&item.path)?;
            reg::delete_key(&item.path).map(|_| Done::Other).map_err(text)
        }
        Kind::RegValue => {
            if reg::gone(reg::value(&item.path, name)).map_err(text)? { return Ok(Done::Other) }
            backup.value(&item.path, name)?;
            reg::delete_value(&item.path, name).map(|_| Done::Other).map_err(text)
        }
        Kind::Firewall => unreachable!("done together in firewall()"),
        Kind::Service => {
            if reg::gone(reg::open(&item.path)).map_err(text)? { return Ok(Done::Other) }
            backup.key(&item.path)?;
            win::stop_service(name);
            win::delete_service(name).map(|_| Done::Other)
        }
        Kind::Task => {
            if reg::gone(std::fs::metadata(&item.path)).map_err(text)? { return Ok(Done::Other) }
            let f = backup.file("xml")?;
            std::fs::copy(&item.path, f).map_err(|e| format!("the backup failed, so it was kept: {e}"))?;
            run(&win::system32("schtasks.exe").ok_or("schtasks.exe is missing")?, &["/Delete", "/TN", name, "/F"], &[]).map(|_| Done::Other)
        }
    }
}

/// Removes the vendor folder or key around a deleted item, if that left it empty.
fn tidy(guard: &Guard, item: &Item) {
    let Some(top) = &item.tidy_to else { return };
    if item.kind == Kind::RegKey {
        if guard.check_reg_key(top).is_ok() { reg::delete_key_if_empty(top); }
        return;
    }
    let Some(top) = guard::key(Path::new(top)) else { return };
    let one = [PathBuf::from(&item.path)];
    for path in item.parts.as_deref().unwrap_or(&one) {
        let mut p = path.parent();
        while let Some(d) = p {
            if !guard::key(d).is_some_and(|k| guard::within(&k, &top)) || guard.check(d).is_err() || std::fs::remove_dir(d).is_err() { break }
            p = d.parent();
        }
    }
}

pub fn find<'a>(items: &'a [Item], ids: &[usize]) -> Vec<&'a Item> {
    let ids: HashSet<usize> = ids.iter().copied().collect();
    items.iter().filter(|i| ids.contains(&i.id)).collect()
}
