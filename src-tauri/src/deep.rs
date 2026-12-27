//! The less obvious places: file types, right-click menus, COM components, usage history, crash reports.
//! Where to look was learned from Bulk Crap Uninstaller (Apache-2.0); the code and the rules for what gets ticked are our own.
use crate::apps;
use crate::env::known_folder;
use crate::guard;
use crate::names::{self, Hit};
use crate::reg;
use crate::scan::{self, Kind, Scanner, mentions};
use std::collections::HashSet;
use std::path::Path;

/// Parts of Explorer that programs add their menu entries to.
pub const MENU_HOSTS: &[&str] = &["*", "AllFilesystemObjects", "Directory", "Directory\\Background", "DesktopBackground", "Drive", "Folder"];

pub fn is_menu_host(name: &str) -> bool {
    MENU_HOSTS.iter().any(|h| h.eq_ignore_ascii_case(name))
}

struct Found { kind: Kind, path: String, value: Option<String>, sure: bool, reason: &'static str }

pub fn is_guid(s: &str) -> bool {
    s.len() == 38 && s.starts_with('{') && s.ends_with('}') && scan::is_bare_guid(&s[1..37])
}

/// Windows' own components use ids of this form.
pub fn is_windows_guid(s: &str) -> bool {
    let s = s.to_lowercase();
    s.contains("-0000-") || ["-c000-000000000046}", "-08002b30309d}", "dc1c5a9c-e88a-4dde-a5a1-60f82a20aef7}", "c0b4e2f3-ba21-4773-8dba-335ec946eb8b}"].iter().any(|e| s.ends_with(e))
}

fn rot13(s: &str) -> String {
    s.chars().map(|c| match c {
        'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char,
        'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char,
        _ => c,
    }).collect()
}

/// "{6D809377-...}\Foo\foo.exe" -> "C:\Program Files\Foo\foo.exe"
pub fn user_assist_path(name: &str) -> String {
    let plain = rot13(name);
    if let Some((id, rest)) = plain.split_once('}').filter(|(id, _)| id.starts_with('{')) {
        if let Some(dir) = known_folder(&format!("{id}}}")) { return format!("{}{rest}", dir.display()) }
    }
    plain
}

/// Everything under one "Classes" key that points into `dir`.
fn classes(base: &str, dir: &str, ours: &(dyn Fn(&str) -> bool + Sync)) -> Vec<Found> {
    let mut out = Vec::new();
    let key = |path: String, sure, reason| Found { kind: Kind::RegKey, path, value: None, sure, reason };
    let points_here = |k: &winreg::RegKey, sub: &str| {
        k.open_subkey(sub).ok().and_then(|s| s.get_value::<String, _>("").ok()).is_some_and(|v| mentions(&apps::expand(&v), dir))
    };
    let mut ids: HashSet<String> = HashSet::new();
    if let Ok(k) = reg::open(&format!("{base}\\CLSID")) {
        for id in k.enum_keys().flatten().filter(|i| is_guid(i) && !is_windows_guid(i)) {
            if ["InprocServer32", "LocalServer32"].iter().any(|s| points_here(&k, &format!("{id}\\{s}"))) {
                out.push(key(format!("{base}\\CLSID\\{id}"), true, "Component this program registered with Windows"));
                ids.insert(id.to_lowercase());
            }
        }
    }
    if let Ok(k) = reg::open(&format!("{base}\\TypeLib")) {
        for id in k.enum_keys().flatten().filter(|i| is_guid(i) && !is_windows_guid(i)) {
            let Ok(lib) = k.open_subkey(&id) else { continue };
            let versions: Vec<String> = lib.enum_keys().flatten().collect();
            // Another program may have registered a different version of the same library.
            if !versions.is_empty() && versions.iter().all(|v| ["0\\win32", "0\\win64", "9\\win32", "9\\win64"].iter().any(|p| points_here(&lib, &format!("{v}\\{p}")))) {
                out.push(key(format!("{base}\\TypeLib\\{id}"), true, "Component this program registered with Windows"));
            }
        }
    }
    let mut types: HashSet<String> = HashSet::new();
    if let Ok(k) = reg::open(base) {
        let all: Vec<String> = k.enum_keys().flatten().collect();
        for name in all.iter().filter(|n| !n.starts_with('.') && !is_menu_host(n)) {
            if points_here(&k, &format!("{name}\\shell\\open\\command")) {
                // "txtfile" and the like belong to Windows, even when this program took them over.
                out.push(key(format!("{base}\\{name}"), ours(name), "File type or link opened by this program"));
                if ours(name) { types.insert(name.to_lowercase()); }
            }
        }
        for ext in all.iter().filter(|n| n.starts_with('.')) {
            let sub = format!("{ext}\\OpenWithProgids");
            let Ok(o) = k.open_subkey(&sub) else { continue };
            for v in reg::read_values(&o).unwrap_or_default().into_iter().flatten().map(|v| v.0).filter(|v| types.contains(&v.to_lowercase())) {
                out.push(Found { kind: Kind::RegValue, path: format!("{base}\\{sub}"), value: Some(v), sure: true, reason: "Entry in the \"Open with\" list" });
            }
        }
    }
    if let Ok(k) = reg::open(&format!("{base}\\Applications")) {
        for exe in k.enum_keys().flatten() {
            let verbs: Vec<String> = k.open_subkey(format!("{exe}\\shell")).map(|s| s.enum_keys().flatten().collect()).unwrap_or_default();
            if !verbs.is_empty() && verbs.iter().all(|v| points_here(&k, &format!("{exe}\\shell\\{v}\\command"))) {
                out.push(key(format!("{base}\\Applications\\{exe}"), true, "Entry in the \"Open with\" list"));
            }
        }
    }
    for host in MENU_HOSTS {
        let shell = format!("{base}\\{host}\\shell");
        if let Ok(k) = reg::open(&shell) {
            let handler = |v: &String| k.open_subkey(v).ok().and_then(|s| s.get_value::<String, _>("ExplorerCommandHandler").ok()).is_some_and(|h| ids.contains(&h.trim().to_lowercase()));
            for v in k.enum_keys().flatten().filter(|v| points_here(&k, &format!("{v}\\command")) || handler(v)) {
                out.push(key(format!("{shell}\\{v}"), true, "Entry in the right-click menu"));
            }
        }
        let handlers = format!("{base}\\{host}\\shellex\\ContextMenuHandlers");
        if let Ok(k) = reg::open(&handlers) {
            for h in k.enum_keys().flatten() {
                let id = k.open_subkey(&h).ok().and_then(|s| s.get_value::<String, _>("").ok()).unwrap_or_default().trim().to_lowercase();
                if ids.contains(&id) || ids.contains(&h.to_lowercase()) { out.push(key(format!("{handlers}\\{h}"), true, "Entry in the right-click menu")) }
            }
        }
    }
    out
}

impl Scanner<'_> {
    pub fn deep(&mut self) {
        if let Some(dir) = self.dir.clone() {
            self.program_classes(&dir);
            self.history(&dir);
            if self.env.system { self.system_history(&dir) }
        }
        self.registered_applications();
        self.traces();
        self.reports();
    }

    /// Does this file or class name clearly belong to the program?
    fn ours(&self, name: &str) -> bool {
        // "VLC.mp4" for vlc.exe, and "blk_auto_file", which Windows makes when you pick a program to open a file with.
        let first = name.split('.').next().unwrap_or(name);
        if first.chars().count() >= 3 && !names::is_generic(&names::norm(first)) && self.app.facts.exes.iter().any(|e| e.eq_ignore_ascii_case(first)) || name.ends_with("_auto_file") { return true }
        self.named(name)
    }

    /// Only by the program's name. An .exe it merely brings along can belong to another program too.
    pub fn named(&self, name: &str) -> bool {
        let n = names::exe_name(name);
        self.terms.hit(name) == Hit::Strong || self.terms.strong.iter().any(|t| {
            t.chars().count() >= 4 && n.strip_prefix(t.as_str()).is_some_and(|r| !r.starts_with(|c: char| c.is_ascii_digit()))
        })
    }

    fn program_classes(&mut self, dir: &str) {
        // The 32-bit root shows the same classes again, except for the part below WOW6432Node.
        let bases: Vec<String> = self.env.software.iter().filter(|r| !r.ends_with("\\WOW6432Node"))
            .flat_map(|r| [format!("{r}\\Classes"), format!("{r}\\Classes\\WOW6432Node")]).collect();
        let me: &Self = self;
        let ours = |n: &str| me.ours(n);
        // Thousands of small keys, so each part gets its own thread.
        let found: Vec<Found> = std::thread::scope(|s| {
            let jobs: Vec<_> = bases.iter().map(|b| s.spawn(|| classes(b, dir, &ours))).collect();
            jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
        });
        for f in found { self.reg_item(f.kind, f.path, f.value, f.sure, f.reason, None) }
    }

    fn history(&mut self, dir: &str) {
        let Some(user) = self.env.software.first().cloned() else { return };
        let assist = format!("{user}\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist");
        for id in reg::subkeys(&assist) {
            let k = format!("{assist}\\{id}\\Count");
            for name in reg::value_names(&k) {
                let plain = user_assist_path(&name);
                if !mentions(&plain, dir) { continue }
                self.reg_item(Kind::RegValue, k.clone(), Some(name), true, "Start count kept by Windows", None);
                if let Some(i) = self.out.items.last_mut() { i.label = Some(plain) }
            }
        }
        // Paths here start with \Device\HarddiskVolume3 instead of a drive letter.
        let sound = format!("{user}\\Microsoft\\Internet Explorer\\LowRegistry\\Audio\\PolicyConfig\\PropertyStore");
        let Some(device) = crate::win::device_of(&dir[..2]) else { return };
        let start = format!("{device}{}\\", &dir[2..]);
        for id in reg::subkeys(&sound) {
            let k = format!("{sound}\\{id}");
            let path = reg::read_string(&k, "").unwrap_or_default().to_lowercase();
            if path.find("\\device\\").is_some_and(|i| path[i..].starts_with(&start)) { self.reg_item(Kind::RegKey, k, None, true, "Volume setting for this program", None) }
        }
    }

    fn system_history(&mut self, dir: &str) {
        const FOLDERS: &str = "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Installer\\Folders";
        for name in reg::value_names(FOLDERS) {
            if mentions(&name, dir) { self.reg_item(Kind::RegValue, FOLDERS.into(), Some(name), true, "Folder remembered by Windows Installer", None) }
        }
        for root in ["HKCU\\Software", "HKLM\\SOFTWARE", "HKLM\\SOFTWARE\\WOW6432Node"] {
            for list in ["ImplicitLayers", "ExplicitLayers"] {
                let k = format!("{root}\\Khronos\\Vulkan\\{list}");
                for name in reg::value_names(&k) { if mentions(&name, dir) { self.reg_item(Kind::RegValue, k.clone(), Some(name), true, "Graphics add-on that loads into games", None) } }
            }
        }
        const LOG: &str = "HKLM\\SYSTEM\\CurrentControlSet\\Services\\EventLog\\Application";
        for name in reg::subkeys(LOG) {
            let k = format!("{LOG}\\{name}");
            let files = reg::read_string(&k, "EventMessageFile").unwrap_or_default();
            if !files.is_empty() && files.split(';').all(|f| mentions(&apps::expand(f), dir)) { self.reg_item(Kind::RegKey, k, None, true, "Source in the Windows event log", None) }
        }
    }

    /// "Default apps" list. Its entries point to a key of the program itself.
    fn registered_applications(&mut self) {
        let keys: Vec<String> = self.out.items.iter().filter(|i| i.kind == Kind::RegKey && i.sure).map(|i| i.path.to_lowercase()).collect();
        // Windows shows the same list under WOW6432Node.
        for root in self.env.software.iter().filter(|r| !r.ends_with("\\WOW6432Node")).cloned().collect::<Vec<_>>() {
            let k = format!("{root}\\RegisteredApplications");
            for (name, v) in reg::values(&k) {
                let target = reg::text(&v).trim_matches('\\').to_lowercase();
                let Some(rel) = target.strip_prefix("software\\") else { continue };
                let full = format!("{root}\\{rel}").to_lowercase();
                if keys.iter().any(|have| guard::within(&full, have)) { self.reg_item(Kind::RegValue, k.clone(), Some(name), true, "Entry in the \"Default apps\" list", None) }
            }
        }
    }

    /// Diagnostic settings that Windows makes per .exe name. Only names that are clearly this program's.
    fn traces(&mut self) {
        let exes: Vec<String> = self.app.facts.exes.iter().filter(|e| self.named(e)).map(|e| e.to_lowercase()).collect();
        if exes.is_empty() { return }
        for root in self.env.software.clone() {
            let k = format!("{root}\\Microsoft\\Tracing");
            for sub in reg::subkeys(&k) {
                let low = sub.to_lowercase();
                let stem = low.strip_suffix("_rasapi32").or_else(|| low.strip_suffix("_rasmancs"));
                if stem.is_some_and(|s| exes.iter().any(|e| e == s)) { self.reg_item(Kind::RegKey, format!("{k}\\{sub}"), None, true, "Diagnostic setting for this program", None) }
            }
            let k = format!("{root}\\Microsoft\\RADAR\\HeapLeakDetection\\DiagnosedApplications");
            for sub in reg::subkeys(&k) {
                if sub.to_lowercase().strip_suffix(".exe").is_some_and(|s| exes.iter().any(|e| e == s)) {
                    self.reg_item(Kind::RegKey, format!("{k}\\{sub}"), None, true, "Diagnostic setting for this program", None);
                }
            }
        }
    }

    /// Windows' crash reports and start-up traces.
    fn reports(&mut self) {
        let exes: Vec<String> = self.app.facts.exes.iter().filter(|e| self.named(e)).map(|e| e.to_lowercase()).collect();
        if exes.is_empty() { return }
        let list = |d: &Path| -> Vec<std::path::PathBuf> { std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).collect() };
        for d in self.env.crash_reports() {
            for p in list(&d) {
                let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
                // AppCrash_foo.exe_<ids>, with long names cut off after 30 characters or so.
                let exe = name.split_once("crash_").or_else(|| name.split_once("hang_")).map(|(_, r)| r.split('_').next().unwrap_or("").to_string()).unwrap_or_default();
                if exe.len() > 6 && exes.iter().any(|e| format!("{e}.exe") == exe) { self.path(&p, true, false, "Crash report", None) }
            }
        }
        for p in list(&self.env.windows.join("Prefetch")) {
            let name = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            let ours = name.ends_with(".pf") && name.rsplit_once('-').is_some_and(|(n, _)| exes.iter().any(|e| format!("{e}.exe") == n));
            if ours { self.path(&p, true, false, "Start-up trace kept by Windows", None) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_hidden_usage_history() {
        assert_eq!(user_assist_path("P:\\Sbb\\one.rkr"), "C:\\Foo\\bar.exe");
        let pf = user_assist_path("{6Q809377-6NS0-444O-8957-N3773S02200R}\\Sbb\\one.rkr").to_lowercase();
        assert!(pf.ends_with("program files\\foo\\bar.exe"), "{pf}");
    }

    #[test]
    fn windows_components_are_recognised() {
        assert!(is_windows_guid("{00020400-0000-0000-C000-000000000046}"));
        assert!(!is_windows_guid("{6D809377-6AF0-444B-8957-A3773F02200E}") && is_guid("{6D809377-6AF0-444B-8957-A3773F02200E}"));
    }
}
