//! The list of installed programs, and starting their own uninstallers.
use crate::env::Env;
use crate::guard;
use crate::names;
use crate::reg;
use regex::Regex;
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Kind { #[default] Desktop, Steam, Epic, Store, Folder }

/// Whether the program's folder is still where it should be.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Place {
    /// It never said where it is.
    #[default] Unknown,
    Here,
    /// Deleted by hand, most likely.
    Gone,
    /// On a drive that isn't connected, so nobody can tell.
    Away,
}

impl Place {
    fn of(dir: Option<&Path>) -> Place {
        let Some(k) = dir.and_then(guard::key) else { return Place::Unknown };
        if Path::new(&k).is_dir() { Place::Here } else if Path::new(&format!("{}\\", &k[..2])).exists() { Place::Gone } else { Place::Away }
    }
}

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct App {
    pub id: String,
    pub name: String,
    pub publisher: String,
    pub version: String,
    pub dir: Option<PathBuf>,
    pub place: Place,
    pub size: u64,
    /// YYYYMMDD
    pub installed: String,
    /// When it was last opened, in seconds since 1970. None when nobody knows.
    pub used: Option<u64>,
    pub kind: Kind,
    pub has_uninstaller: bool,
    /// Only for a picked folder: how many programs lie in it, when it is a collection.
    pub programs_inside: usize,
    /// Registered, but not meant to be removed on its own: parts of other programs, and Edge. Still protects its folder.
    #[serde(skip)] pub hidden: bool,
    /// Windows itself says that it can't be uninstalled.
    #[serde(skip)] pub fixed: bool,
    #[serde(skip)] pub dir_is_guess: bool,
    #[serde(skip)] pub uninstall: Option<String>,
    #[serde(skip)] pub icon: Option<String>,
    #[serde(skip)] pub reg_key: Option<String>,
    #[serde(skip)] pub steam_id: Option<String>,
    #[serde(skip)] pub manifest: Option<PathBuf>,
    /// Store apps: family name of the package.
    #[serde(skip)] pub family: Option<String>,
    #[serde(skip)] pub facts: Facts,
}

/// What the program's folder says about it. Read before uninstalling, because afterwards it's gone.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub exes: Vec<String>,
    /// Product name from Unity's app.info.
    pub products: Vec<String>,
    /// Unreal project folders.
    pub projects: Vec<String>,
    /// Who signed its programs.
    pub signers: Vec<String>,
    /// Files and registry entries that Windows Installer noted for this program and for no other.
    pub listed: Vec<String>,
    /// What a scan found right before its uninstaller ran, when all clues were still there.
    pub before: Vec<crate::scan::Item>,
    /// Folders with its name elsewhere on the drives.
    pub elsewhere: Vec<PathBuf>,
}

impl Facts {
    /// Something in here can't be read again after uninstalling.
    pub fn any(&self) -> bool { !self.exes.is_empty() || !self.listed.is_empty() || !self.before.is_empty() }
}

/// Reads what the program's folder and Windows Installer say about it, unless that is known already.
pub fn learn(env: &Env, app: &mut App) {
    if app.facts.exes.is_empty() && let Some(d) = &app.dir {
        let new = read_facts(d);
        app.facts = Facts { listed: std::mem::take(&mut app.facts.listed), before: std::mem::take(&mut app.facts.before), elsewhere: std::mem::take(&mut app.facts.elsewhere), ..new };
    }
    if app.facts.listed.is_empty() { app.facts.listed = installer_list(env, app) }
}

/// "{6D809377-6AF0-444B-8957-A3773F022009}" -> "773908D60FA6B44498753A77F3220090", the way Windows Installer writes it.
pub fn packed(id: &str) -> Option<String> {
    let h: Vec<char> = id.chars().filter(|c| *c != '{' && *c != '}' && *c != '-').collect();
    if h.len() != 32 || !h.iter().all(|c| c.is_ascii_hexdigit()) { return None }
    let turned = [0..8, 8..12, 12..16].into_iter().flat_map(|r| h[r].iter().rev());
    Some(turned.chain(h[16..].chunks(2).flat_map(|p| p.iter().rev())).collect::<String>().to_uppercase())
}

/// Windows Installer keeps one entry for each part of a program, with the programs that use it. Parts that others use too,
/// or that are meant to stay, are left out.
fn installer_list(env: &Env, app: &App) -> Vec<String> {
    use rayon::prelude::*;
    static ID: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\{[0-9A-Fa-f-]{36}\}").unwrap());
    let Some(un) = app.uninstall.as_deref().filter(|u| u.to_lowercase().contains("msiexec")) else { return vec![] };
    let Some(me) = ID.find(un).and_then(|m| packed(m.as_str())) else { return vec![] };
    let mut parts = Vec::new();
    for root in &env.software {
        let users = format!("{root}\\Microsoft\\Windows\\CurrentVersion\\Installer\\UserData");
        for user in reg::subkeys(&users) {
            let base = format!("{users}\\{user}\\Components");
            parts.extend(reg::subkeys(&base).into_iter().map(|p| format!("{base}\\{p}")));
        }
    }
    parts.par_iter().filter_map(|k| {
        let v = reg::values(k);
        if v.iter().any(|(n, _)| n.len() == 32 && *n != me) { return None }
        // A question mark in place of the colon: Windows counts how many programs use this file.
        v.iter().find(|(n, _)| *n == me).map(|(_, v)| reg::text(v)).filter(|t| t.len() > 3 && t.as_bytes()[1] != b'?')
    }).collect()
}

pub const UNINSTALL: &str = "Microsoft\\Windows\\CurrentVersion\\Uninstall";

pub fn expand(s: &str) -> String {
    static VAR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"%([^%\\]+)%").unwrap());
    VAR.replace_all(s, |c: &regex::Captures| std::env::var(&c[1]).unwrap_or_else(|_| c[0].to_string())).into_owned()
}

/// Splits a command line into program and arguments, also when the path has spaces but no quotes.
pub fn split_command(cmd: &str) -> (String, String) {
    let s = expand(cmd.trim());
    if let Some(rest) = s.strip_prefix('"') {
        let (exe, args) = rest.split_once('"').unwrap_or((rest, ""));
        return (exe.to_string(), args.trim().to_string());
    }
    let low = s.to_ascii_lowercase();
    let word = low.split_whitespace().next().unwrap_or_default();
    if ["cmd", "rundll32", "msiexec"].contains(&word.strip_suffix(".exe").unwrap_or(word)) {
        return (s[..word.len()].to_string(), s[word.len()..].trim().to_string());
    }
    let mut first = None;
    for ext in [".exe", ".cmd", ".bat", ".com", ".vbs", ".js", ".ps1", ".msi"] {
        for (i, _) in low.match_indices(ext) {
            let end = i + ext.len();
            if !(low[end..].is_empty() || low[end..].starts_with([' ', '\t'])) { continue }
            if Path::new(&s[..end]).is_file() { return (s[..end].to_string(), s[end..].trim().to_string()) }
            first = Some(first.map_or(end, |f: usize| f.min(end)));
        }
    }
    let end = first.or_else(|| s.find(' ')).unwrap_or(s.len());
    (s[..end].to_string(), s[end..].trim().to_string())
}

pub fn uninstall_command(app: &App) -> Option<(String, String)> {
    static INSTALL_FLAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"(?i)[/-](i|package)\s*("?\{)"#).unwrap());
    if let Some(id) = app.steam_id.as_ref().filter(|_| app.manifest.is_some()) {
        // Through Explorer, so Steam doesn't get started with admin rights.
        return Some((crate::win::explorer(), format!("\"steam://uninstall/{id}\"")));
    }
    if app.kind == Kind::Epic { return app.has_uninstaller.then(|| (crate::win::explorer(), format!("\"{}\"", crate::epic::LIBRARY))) }
    let (exe, args) = split_command(app.uninstall.as_deref()?);
    let is_msi = Path::new(&exe).file_stem().is_some_and(|s| s.eq_ignore_ascii_case("msiexec"));
    // Many MSI programs register "change" instead of "remove".
    let args = if is_msi { INSTALL_FLAG.replace(&args, "/X$2").into_owned() } else { args };
    // A bare name must come from Windows, not from whatever folder CleanSweep happens to sit in.
    let exe = if exe.contains(['\\', '/']) { exe } else { crate::win::system32(&exe).or_else(|| crate::win::store_alias(&exe))? };
    if exe.is_empty() { None } else { Some((exe, args)) }
}

pub fn is_installed(app: &App) -> bool {
    match app.kind {
        Kind::Steam | Kind::Epic => app.manifest.as_ref().is_some_and(|m| m.exists()),
        Kind::Desktop => app.reg_key.as_deref().is_some_and(|k| reg::read_string(k, "DisplayName").is_some()),
        Kind::Store => app.family.as_deref().is_some_and(crate::store::is_installed),
        Kind::Folder => false,
    }
}

fn tidy_dir(s: &str) -> Option<PathBuf> {
    let s = expand(s.trim().trim_matches('"')).replace('/', "\\");
    let mut p = PathBuf::from(s.trim_end_matches('\\'));
    // Some register their .exe instead of its folder.
    if p.is_file() { p = p.parent()?.to_path_buf() }
    guard::key(&p).filter(|k| k.contains('\\'))?;
    Some(p)
}

/// Many programs don't record their folder, but their uninstaller or icon sits in it.
fn guess_dir(env: &Env, uninstall: Option<&str>, icon: Option<&str>) -> Option<PathBuf> {
    let from_uninstall = uninstall.map(|u| split_command(u).0);
    let from_icon = icon.map(|i| icon_path(i).0);
    [from_uninstall, from_icon].into_iter().flatten().find_map(|f| {
        let file = PathBuf::from(f);
        let k = guard::key(&file)?;
        let shared = ["\\package cache\\", "\\installshield installation information\\", "\\common files\\", "\\windowsapps\\", "\\steam\\steam.exe"];
        if shared.iter().any(|s| k.contains(s)) || guard::key(&env.windows).is_some_and(|w| guard::within(&k, &w)) { return None }
        let mut dir = file.parent()?.to_path_buf();
        while dir.file_name().is_some_and(|n| ["bin", "uninstall", "uninst", "_uninst", "uninstaller", "installer"].contains(&n.to_string_lossy().to_lowercase().as_str())) {
            dir = dir.parent()?.to_path_buf();
        }
        tidy_dir(dir.to_str()?)
    })
}

/// "C:\x\app.exe,0" -> path and index
pub fn icon_path(s: &str) -> (String, i32) {
    let s = expand(s.trim());
    let (p, i) = match s.rsplit_once(',') {
        Some((p, i)) if i.trim().parse::<i32>().is_ok() => (p.to_string(), i.trim().parse().unwrap_or(0)),
        _ => (s, 0),
    };
    (p.trim().trim_matches('"').to_string(), i)
}

fn vdf(text: &str, name: &str) -> Vec<String> {
    let r = Regex::new(&format!(r#"(?i)"{name}"\s+"((?:[^"\\]|\\.)*)""#)).unwrap();
    r.captures_iter(text).map(|c| c[1].replace("\\\\", "\\").replace("\\\"", "\"")).collect()
}

pub fn steam_libraries(env: &Env) -> Vec<PathBuf> {
    let Some(steam) = &env.steam else { return vec![] };
    let mut libs = vec![steam.clone()];
    let text = std::fs::read_to_string(steam.join("steamapps\\libraryfolders.vdf")).unwrap_or_default();
    for p in vdf(&text, "path").into_iter().map(PathBuf::from) {
        if p.is_dir() && !libs.iter().any(|l| guard::key(l) == guard::key(&p)) { libs.push(p) }
    }
    libs
}

struct SteamGame { name: String, dir: Option<PathBuf>, size: u64, manifest: PathBuf, used: Option<u64> }

fn steam_games(env: &Env) -> HashMap<String, SteamGame> {
    let mut out = HashMap::new();
    for apps in steam_libraries(env).iter().map(|l| l.join("steamapps")) {
        for e in std::fs::read_dir(&apps).into_iter().flatten().flatten() {
            let file = e.file_name().to_string_lossy().into_owned();
            let Some(id) = file.strip_prefix("appmanifest_").and_then(|f| f.strip_suffix(".acf")) else { continue };
            if id == "228980" || id.is_empty() || !id.bytes().all(|b| b.is_ascii_digit()) { continue }
            let text = std::fs::read_to_string(e.path()).unwrap_or_default();
            let one = |n| vdf(&text, n).into_iter().next().unwrap_or_default();
            let folder = one("installdir");
            let plain = !folder.is_empty() && !folder.contains(['\\', '/', ':']) && folder != "." && folder != "..";
            out.insert(id.to_string(), SteamGame {
                name: one("name"),
                dir: plain.then(|| apps.join("common").join(folder)),
                size: one("SizeOnDisk").parse().unwrap_or(0),
                manifest: e.path(),
                used: one("LastPlayed").parse().ok().filter(|t| *t > 0),
            });
        }
    }
    out
}

pub fn load(env: &Env) -> Vec<App> {
    let mut games = steam_games(env);
    let mut list: Vec<App> = Vec::new();
    for root in &env.software {
        let base = format!("{root}\\{UNINSTALL}");
        for sub in reg::subkeys(&base) {
            let k = format!("{base}\\{sub}");
            let get = |n: &str| reg::read_string(&k, n);
            let Some(name) = get("DisplayName") else { continue };
            let release = get("ReleaseType").unwrap_or_default();
            if get("ParentKeyName").is_some() || release.contains("Update") || release.contains("Hotfix") { continue }
            let mut app = App {
                id: k.clone(), name,
                publisher: get("Publisher").unwrap_or_default(),
                version: get("DisplayVersion").unwrap_or_default(),
                size: reg::read_u32(&k, "EstimatedSize").unwrap_or(0) as u64 * 1024,
                installed: get("InstallDate").filter(|d| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()) && ("01".."13").contains(&&d[4..6]) && ("01".."32").contains(&&d[6..])).unwrap_or_default(),
                uninstall: get("UninstallString"),
                icon: get("DisplayIcon"),
                reg_key: Some(k.clone()),
                fixed: reg::read_u32(&k, "NoRemove") == Some(1),
                hidden: ["SystemComponent", "NoRemove"].iter().any(|n| reg::read_u32(&k, n) == Some(1)),
                ..Default::default()
            };
            if let Some(id) = sub.strip_prefix("Steam App ").filter(|i| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit())) {
                app.kind = Kind::Steam;
                app.steam_id = Some(id.to_string());
                if let Some(g) = games.remove(id) {
                    app.dir = g.dir;
                    app.size = g.size;
                    app.manifest = Some(g.manifest);
                    app.used = g.used;
                }
            } else {
                app.dir = get("InstallLocation").and_then(|d| tidy_dir(&d));
                if app.dir.is_none() {
                    app.dir = guess_dir(env, app.uninstall.as_deref(), app.icon.as_deref());
                    app.dir_is_guess = app.dir.is_some();
                }
            }
            app.has_uninstaller = uninstall_command(&app).is_some_and(|(exe, _)| std::fs::symlink_metadata(&exe).is_ok());
            // The same program can be registered twice, in the 32-bit and 64-bit lists.
            if !list.iter().any(|a| a.name == app.name && a.version == app.version && a.uninstall == app.uninstall && a.dir == app.dir) { list.push(app) }
        }
    }
    for (id, g) in games {
        if g.name.is_empty() { continue }
        list.push(App {
            id: format!("steam:{id}"), name: g.name, dir: g.dir, size: g.size, kind: Kind::Steam, steam_id: Some(id), manifest: Some(g.manifest), used: g.used,
            has_uninstaller: true, ..Default::default()
        });
    }
    find_folders(env, &mut list);
    crate::epic::add(env, &mut list);
    for a in &mut list {
        a.place = Place::of(a.dir.as_deref());
        // What it said when it was installed is of no use any more.
        if a.place == Place::Gone { a.size = 0 }
        if a.installed.is_empty() && a.place == Place::Here && a.dir.as_deref().is_some_and(|d| crate::scan::owns(a, d)) { a.installed = a.dir.as_deref().and_then(crate::usage::made).unwrap_or_default() }
    }
    if env.system { list.extend(crate::store::load()) }
    list.sort_by_cached_key(|a| a.name.to_lowercase());
    list
}

/// Some installers don't record any folder. Then a shortcut or a folder with exactly the program's name gives it away.
fn find_folders(env: &Env, list: &mut [App]) {
    let mut found: HashMap<String, PathBuf> = HashMap::new();
    for root in &env.program_files {
        for (p, name) in crate::scan::dirs_in(root) {
            for (q, sub) in crate::scan::dirs_in(&p) {
                found.insert(names::norm(&sub), q.clone());
                found.insert(names::norm(&name) + &names::norm(&sub), q);
            }
            found.insert(names::norm(&name), p);
        }
    }
    let wanted: Vec<String> = list.iter().filter(|a| a.dir.is_none() || a.hidden).map(|a| names::norm(&names::clean(&a.name))).collect();
    let mut in_menu: Vec<String> = Vec::new();
    for root in &env.start_menus {
        let mut stack = vec![(root.clone(), 0)];
        while let Some((d, depth)) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if e.file_type().is_ok_and(|t| t.is_dir()) { if depth < 3 { stack.push((p, depth + 1)) } continue }
                let n = names::norm(&names::clean(&p.file_stem().unwrap_or_default().to_string_lossy()));
                if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) || !wanted.contains(&n) { continue }
                in_menu.push(n.clone());
                if let Some(dir) = crate::win::shortcut_target(&p).and_then(|t| t.parent().map(Path::to_path_buf)) { found.insert(n, dir); }
            }
        }
    }
    // Marked as a part of something else, yet it has its own place in the Start menu: a program after all.
    let shown: Vec<String> = list.iter().filter(|a| !a.hidden).map(|a| names::norm(&names::clean(&a.name))).collect();
    for a in list.iter_mut().filter(|a| a.hidden && !a.fixed) {
        let n = names::norm(&names::clean(&a.name));
        if in_menu.contains(&n) && !shown.contains(&n) { a.hidden = false }
    }
    let windows = guard::key(&env.windows).unwrap_or_default();
    for a in list.iter_mut().filter(|a| a.dir.is_none() && a.kind == Kind::Desktop) {
        let n = names::norm(&names::clean(&a.name));
        if names::is_generic(&n) { continue }
        a.dir = found.get(&n).filter(|d| guard::key(d).is_some_and(|k| k.contains('\\') && !guard::within(&k, &windows))).cloned();
        a.dir_is_guess = a.dir.is_some();
    }
}

/// A folder the user picked: a portable program, or a game that never registered itself.
pub fn from_folder(dir: &Path) -> Option<App> {
    let name = dir.file_name()?.to_str()?.to_string();
    if !dir.exists() { return None }
    let uninstall = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).find(|p| {
        let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        n.ends_with(".exe") && (n.starts_with("unins") || n == "uninst.exe")
    });
    Some(App {
        id: format!("folder:{}", dir.display()), name, dir: Some(dir.to_path_buf()), kind: Kind::Folder,
        has_uninstaller: uninstall.is_some(),
        uninstall: uninstall.map(|u| format!("\"{}\"", u.display())),
        ..Default::default()
    })
}

pub fn read_facts(dir: &Path) -> Facts {
    static NOISE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(unins|setup|install|crash|unitycrash|vc_?redist|dxsetup|dotnet|ue4prereq|ueprereq|easyanticheat|start_protected|update|helper)").unwrap()
    });
    let mut f = Facts::default();
    let mut seen = 0;
    let mut stack = vec![(dir.to_path_buf(), 0)];
    while let Some((d, depth)) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 20_000 { return f }
            let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                if depth < 5 && !guard::is_link(&p) { stack.push((p, depth + 1)) }
            } else if name.eq_ignore_ascii_case("app.info") {
                let text = std::fs::read_to_string(&p).unwrap_or_default();
                f.products.extend(text.lines().nth(1).map(|l| l.trim().to_string()).filter(|l| !l.is_empty()));
            } else if let Some(stem) = name.to_lowercase().strip_suffix(".exe") {
                if NOISE.is_match(stem) { continue }
                f.exes.push(name[..name.len() - 4].to_string());
                let up: Vec<String> = p.ancestors().skip(1).take(3).map(|a| a.file_name().unwrap_or_default().to_string_lossy().to_lowercase()).collect();
                if up.len() == 3 && up[0] == "win64" && up[1] == "binaries" && up[2] != "engine" { f.projects.push(up[2].clone()) }
            }
        }
    }
    f.signers = crate::sign::signers_in(dir, 2);
    f
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_command_lines() {
        assert_eq!(split_command(r#""C:\A b\un.exe" /S"#), (r"C:\A b\un.exe".into(), "/S".into()));
        assert_eq!(split_command(r"C:\No such dir\un.exe /S /x"), (r"C:\No such dir\un.exe".into(), "/S /x".into()));
        assert_eq!(split_command("MsiExec.exe /I{ABC}"), ("MsiExec.exe".into(), "/I{ABC}".into()));
        let app = App { uninstall: Some("MsiExec.exe /I{ABC}".into()), ..Default::default() };
        assert_eq!(uninstall_command(&app).unwrap().1, "/X{ABC}");
        for (from, to) in [("MsiExec /I \"{A}\"", "/X\"{A}\""), ("msiexec.exe -I{A} /qb", "/X{A} /qb"), ("msiexec /package {A}", "/X{A}"), ("msiexec /X{A}", "/X{A}")] {
            let (exe, args) = uninstall_command(&App { uninstall: Some(from.into()), ..Default::default() }).unwrap();
            assert!(exe.to_lowercase().ends_with("\\system32\\msiexec.exe"), "{exe}");
            assert_eq!(args, to);
        }
        assert_eq!(split_command(r"cmd /c C:\x\un.bat"), ("cmd".into(), r"/c C:\x\un.bat".into()));
        assert_eq!(split_command(r"rundll32 a.dll,Un C:\a\setup.exe -u"), ("rundll32".into(), r"a.dll,Un C:\a\setup.exe -u".into()));
        assert!(uninstall_command(&App { uninstall: Some("no-such-tool-here /x".into()), ..Default::default() }).is_none());
    }

    #[test]
    fn packs_ids_like_windows_installer() {
        assert_eq!(packed("{12345678-90AB-CDEF-1234-567890ABCDEF}").unwrap(), "87654321BA09FEDC21436587 09BADCFE".replace(' ', ""));
        assert!(packed("{1234}").is_none());
    }

    #[test]
    fn reads_steam_files() {
        let t = "\"libraryfolders\" { \"0\" { \"path\"\t\t\"F:\\\\Steam\" } \"1\" { \"path\"  \"D:\\\\SteamLibrary\" } }";
        assert_eq!(vdf(t, "path"), ["F:\\Steam", "D:\\SteamLibrary"]);
    }

    #[test]
    fn icon_index_is_split_off() {
        assert_eq!(icon_path("\"C:\\a.exe\",-3"), ("C:\\a.exe".into(), -3));
        assert_eq!(icon_path("C:\\a, b.exe"), ("C:\\a, b.exe".into(), 0));
    }
}
