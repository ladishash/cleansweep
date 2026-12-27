//! The rules that keep shared folders and other programs safe. Checked while scanning and again right before deleting.
use crate::deep;
use crate::env::Env;
use crate::store;
use std::path::{Component, Path, PathBuf, Prefix};

/// Lower case, backslashes, no trailing slash and no \\?\ prefix. None for anything that isn't a plain "C:\..." path.
pub fn key(p: &Path) -> Option<String> {
    let s = p.to_str()?.replace('/', "\\");
    let s = s.strip_prefix("\\\\?\\").unwrap_or(&s).trim_end_matches('\\').to_string();
    let path = PathBuf::from(format!("{s}\\"));
    let mut parts = path.components();
    let disk = matches!(parts.next(), Some(Component::Prefix(x)) if matches!(x.kind(), Prefix::Disk(_)));
    if !disk || parts.next() != Some(Component::RootDir) { return None }
    // Rebuilt from its parts, so "C:\\a\\\\b" and "C:\\a\\b" come out the same.
    let mut out = s.get(..2)?.to_string();
    for c in parts {
        let Component::Normal(c) = c else { return None };
        let c = c.to_str()?;
        // Windows ignores trailing dots and spaces, so such names could point somewhere else.
        if c.ends_with(['.', ' ']) || c.contains(':') { return None }
        out.push('\\');
        out.push_str(c);
    }
    Some(out.to_lowercase())
}

/// The path as written, plus where it really leads: through links and short 8.3 names.
pub fn keys(p: &Path) -> Vec<String> {
    let mut v: Vec<String> = [key(p), std::fs::canonicalize(p).ok().and_then(|r| key(&r))].into_iter().flatten().collect();
    v.dedup();
    v
}

/// True when `a` is `b` or lies inside it (both from `key`).
pub fn within(a: &str, b: &str) -> bool {
    a == b || a.strip_prefix(b).is_some_and(|r| r.starts_with('\\'))
}

pub fn is_link(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_attributes() & 0x400 != 0)
}

pub struct Guard {
    protected: Vec<String>,
    /// Off limits including everything inside.
    system: Vec<String>,
    /// Shortcuts and crash reports live inside Windows' own folders, and those may go.
    start_menus: Vec<String>,
    prefetch: String,
    steam: Option<String>,
    others: Vec<(String, String)>,
    own: Vec<String>,
    software: Vec<String>,
    /// Data of Store apps, checked against what is installed.
    packages: Option<String>,
    users: Option<String>,
    profile: String,
}

const KEEP_KEYS: &[&str] = &[
    "Microsoft", "Classes", "Policies", "WOW6432Node", "Wow6432Node", "Clients", "RegisteredApplications", "Windows", "ODBC", "OpenSSH", "Khronos",
    "Intel", "NVIDIA Corporation", "AMD", "ATI Technologies", "Realtek", "Google", "Mozilla", "Valve", "Valve\\Steam", "Valve\\Steam\\Apps", "Partner",
    "DefaultUserEnvironment", "Setup", "Volatile",
];

const WINDOWS_PROGRAMS: &[&str] = &[
    "WindowsApps", "ModifiableWindowsApps", "Windows Defender", "Windows Defender Advanced Threat Protection", "Windows Mail", "Windows Media Player",
    "Windows NT", "Windows Photo Viewer", "Windows Security", "Windows Sidebar", "WindowsPowerShell", "Internet Explorer", "Hyper-V", "dotnet",
];
const WINDOWS_ROOTS: &[&str] = &[
    "recovery", "boot", "efi", "perflogs", "$recycle.bin", "system volume information", "$winreagent", "$windows.~bt", "$windows.~ws", "windows.old",
    "documents and settings", "config.msi", "pagefile.sys", "swapfile.sys", "hiberfil.sys", "dumpstack.log", "dumpstack.log.tmp", "bootmgr", "bootnxt", "msocache", "windowsapps", "wpsystem", "$sysreset", "inetpub",
];

impl Guard {
    /// `others`: name and folder of every other installed program.
    pub fn new(env: &Env, own: Option<&Path>, others: &[(String, PathBuf)]) -> Guard {
        let protected: Vec<String> = env.protected().iter().filter_map(|p| key(p)).collect();
        let shared = |k: &str| protected.iter().any(|p| within(p, k));
        let others = others.iter().flat_map(|(n, d)| keys(d).into_iter().map(|k| (n.clone(), k))).filter(|(_, d)| d.contains('\\') && !shared(d)).collect();
        let mut system = vec![
            env.windows.clone(), env.program_data.join("Microsoft"), env.program_data.join("Package Cache"),
            env.local.join("Microsoft\\Windows"), env.local.join("Microsoft\\Credentials"), env.local.join("Microsoft\\Vault"), env.local.join("Microsoft\\Protect"),
            env.roaming.join("Microsoft\\Protect"), env.roaming.join("Microsoft\\Credentials"), env.roaming.join("Microsoft\\Crypto"), env.roaming.join("Microsoft\\Vault"), env.roaming.join("Microsoft\\SystemCertificates"), env.local.join("Microsoft\\WindowsApps"), env.roaming.join("Microsoft\\Windows"),
        ];
        for p in &env.program_files { system.extend(WINDOWS_PROGRAMS.iter().map(|w| p.join(w))) }
        for p in &env.common_files { system.extend(["microsoft shared", "System", "Services"].map(|w| p.join(w))) }
        let profile = key(&env.profile).unwrap_or_default();
        let users = profile.rsplit_once('\\').map(|(u, _)| u.to_string()).filter(|u| u.ends_with("\\users"));
        Guard {
            system: system.iter().filter_map(|p| key(p)).collect(),
            start_menus: env.start_menus.iter().cloned().chain([env.recent()]).chain(env.crash_reports()).filter_map(|p| key(&p)).collect(),
            prefetch: key(&env.windows.join("Prefetch")).unwrap_or_default(),
            steam: env.steam.as_deref().and_then(key),
            own: own.map(keys).unwrap_or_default(),
            software: env.software.clone(),
            others,
            protected,
            packages: key(&env.local.join("Packages")).filter(|_| env.system),
            users,
            profile,
        }
    }

    pub fn check(&self, p: &Path) -> Result<(), String> {
        if is_link(p) { return Err("it is a link to another folder".into()) }
        self.check_key(&key(p).ok_or("it is not a normal folder path")?)?;
        // The real location can differ through links higher up or short 8.3 names.
        if let Ok(real) = std::fs::canonicalize(p) {
            self.check_key(&key(&real).ok_or("it is not on a local drive")?)?;
        }
        Ok(())
    }

    fn check_key(&self, k: &str) -> Result<(), String> {
        if !k.contains('\\') { return Err("it is a whole drive".into()) }
        if self.protected.iter().any(|p| within(p, k)) { return Err("it is a shared Windows, Steam or personal folder".into()) }
        let trace = k.strip_prefix(self.prefetch.as_str()).and_then(|r| r.strip_prefix('\\')).is_some_and(|r| !r.contains('\\') && r.ends_with(".pf"));
        let shortcut = trace || self.start_menus.iter().any(|m| within(k, m));
        let top = k.split('\\').nth(1).unwrap_or_default();
        if !shortcut && self.system.iter().any(|w| within(k, w)) || WINDOWS_ROOTS.contains(&top) { return Err("it belongs to Windows".into()) }
        if let Some(rel) = self.steam.as_deref().and_then(|s| k.strip_prefix(s)).and_then(|r| r.strip_prefix('\\')) {
            // Only the places where Steam keeps things per game.
            let places = [
                ("steamapps\\common\\", 1), ("steamapps\\shadercache\\", 1), ("steamapps\\compatdata\\", 1), ("steamapps\\downloading\\", 1), ("steamapps\\temp\\", 1),
                ("steamapps\\workshop\\content\\", 1), ("steamapps\\workshop\\appworkshop_", 1), ("userdata\\", 2), ("appcache\\stats\\", 1), ("config\\stplug-in\\", 1),
            ];
            let game = places.iter().any(|(p, deep)| rel.strip_prefix(p).is_some_and(|r| r.split('\\').filter(|s| !s.is_empty()).count() >= *deep));
            if !game { return Err("it belongs to Steam".into()) }
        }
        // Steam's own notes about a game, in any of its libraries.
        if k.rsplit_once("\\steamapps\\").is_some_and(|(_, f)| !f.contains('\\') && (f.ends_with(".acf") || f.ends_with(".vdf"))) { return Err("it belongs to Steam".into()) }
        if self.users.as_deref().is_some_and(|u| within(k, u) && !within(k, &self.profile) && !within(k, &format!("{u}\\public"))) { return Err("it belongs to another user of this PC".into()) }
        if top == "windows" && Path::new(&format!("{}\\windows\\system32", &k[..2])).is_dir() { return Err("it belongs to Windows".into()) }
        if let Some(f) = self.packages.as_deref().and_then(|p| k.strip_prefix(p)).and_then(|r| r.strip_prefix('\\')).and_then(|r| r.split('\\').next()) {
            if store::is_installed(f) { return Err("it belongs to a Store app that is still installed".into()) }
        }
        if let Some((n, _)) = self.others.iter().find(|(_, d)| within(d, k)) { return Err(format!("it also holds {n}")) }
        let parent = self.others.iter().find(|(_, d)| {
            within(k, d) && self.steam.as_deref() != Some(d) && !self.own.iter().any(|o| o != d && within(o, d) && within(k, o))
        });
        if let Some((n, _)) = parent { return Err(format!("it belongs to {n}")) }
        Ok(())
    }

    pub fn check_reg_key(&self, path: &str) -> Result<(), String> {
        let low = path.to_lowercase();
        if low.contains(|c: char| c.is_control()) { return Err("it has an unusual name".into()) }
        // One program's own source in the event log.
        if low.strip_prefix("hklm\\system\\currentcontrolset\\services\\eventlog\\application\\").is_some_and(|r| !r.is_empty() && !r.contains('\\') && r != "application") { return Ok(()) }
        // Longest root first, so WOW6432Node isn't read as a key of SOFTWARE.
        let mut roots: Vec<String> = self.software.iter().map(|r| r.to_lowercase()).collect();
        roots.sort_by_key(|r| std::cmp::Reverse(r.len()));
        let rel = roots.iter().find_map(|r| low.strip_prefix(r.as_str())?.strip_prefix('\\')).ok_or("it is outside the Software keys")?;
        if rel.is_empty() || rel.split('\\').any(|p| p.is_empty() || p.ends_with(' ')) { return Err("it is not a full key path".into()) }
        if KEEP_KEYS.iter().any(|k| k.to_lowercase() == rel) { return Err("it is a shared key".into()) }
        if let Some(ms) = rel.strip_prefix("microsoft\\") {
            // Inside Microsoft only a program's own entry in these lists may go.
            let ok = [
                "windows\\currentversion\\uninstall\\", "windows\\currentversion\\app paths\\", "tracing\\", "radar\\heapleakdetection\\diagnosedapplications\\",
                "internet explorer\\lowregistry\\audio\\policyconfig\\propertystore\\",
            ]
                .iter()
                .any(|l| ms.strip_prefix(l).is_some_and(|r| !r.contains('\\')));
            if !ok { return Err("it belongs to Windows".into()) }
        }
        if let Some(class) = rel.strip_prefix("classes\\") { return check_class(class) }
        if ["policies\\", "clients\\", "wow6432node\\"].iter().any(|p| rel.starts_with(p)) { return Err("it is a shared key".into()) }
        Ok(())
    }
}

/// Explorer's own actions. A program can take them over, but without them folders don't open any more.
const BUILT_IN_VERBS: &[&str] = &["open", "explore", "find", "cmd", "powershell", "opennewwindow", "opennewprocess", "opennewtab", "runas", "pintohome", "pintohomefile"];

/// Single entries under Classes may go: one component, one file type, one menu entry. Never a list of them.
fn check_class(rel: &str) -> Result<(), String> {
    let rel = rel.strip_prefix("wow6432node\\").unwrap_or(rel);
    let shared = Err("it is a shared key".to_string());
    for list in ["clsid\\", "typelib\\"] {
        if let Some(id) = rel.strip_prefix(list) { return if deep::is_guid(id) && !deep::is_windows_guid(id) { Ok(()) } else { shared } }
    }
    if let Some(exe) = rel.strip_prefix("applications\\") { return if exe.is_empty() || exe.contains('\\') { shared } else { Ok(()) } }
    for host in deep::MENU_HOSTS {
        for list in ["shell\\", "shellex\\contextmenuhandlers\\"] {
            if let Some(e) = rel.strip_prefix(&format!("{}\\{list}", host.to_lowercase())) { return if e.is_empty() || e.contains('\\') || BUILT_IN_VERBS.contains(&e) { shared } else { Ok(()) } }
        }
    }
    let windows = [
        "clsid", "typelib", "interface", "applications", "appid", "installer", "local settings", "wow6432node", "extensions", "mime", "protocols", "systemfileassociations",
        "component categories", "packagedcom", "activatableclasses", "record", "media type", "unknown", "file", "shell", "http", "https", "ftp", "mailto", "lnkfile", "internetshortcut",
        "exefile", "comfile", "batfile", "cmdfile", "regfile", "scrfile", "piffile", "msi.package", "msi.patch", "txtfile", "inifile", "inffile", "dllfile", "sysfile", "drvfile", "cplfile",
        "htmlfile", "xmlfile", "jpegfile", "pngfile", "giffile", "paint.picture", "rtffile", "jsfile", "vbsfile", "wsffile", "zipfile", "compressedfolder", "ms-settings", "mscfile", "chm.file", "hlpfile", "icofile", "ttffile", "otffile", "microsoft.powershellscript.1",
        "libraryfolder", "search-ms", "search", "windows.isofile", "cabfolder", "network", "printers", "stack", "ms-windows-store", "cssfile", "svgfile", "emffile", "wmffile",
    ];
    // What is left is a file type, such as "VLC.mp4": a direct child, never an extension.
    if rel.is_empty() || rel.contains('\\') || rel.starts_with('.') || windows.contains(&rel) || deep::is_menu_host(rel) { shared } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env() -> Env {
        Env {
            local: r"C:\Users\me\AppData\Local".into(),
            roaming: r"C:\Users\me\AppData\Roaming".into(),
            local_low: r"C:\Users\me\AppData\LocalLow".into(),
            program_data: r"C:\ProgramData".into(),
            profile: r"C:\Users\me".into(),
            documents: r"C:\Users\me\Documents".into(),
            saved_games: r"C:\Users\me\Saved Games".into(),
            public_documents: r"C:\Users\Public\Documents".into(),
            windows: r"C:\Windows".into(),
            program_files: vec![r"C:\Program Files".into()],
            steam: Some(r"F:\Steam".into()),
            software: ["HKCU\\Software", "HKLM\\SOFTWARE", "HKLM\\SOFTWARE\\WOW6432Node"].map(String::from).to_vec(),
            ..Default::default()
        }
    }

    #[test]
    fn refuses_shared_and_foreign_folders() {
        let others = vec![("Other".to_string(), PathBuf::from(r"D:\Apps\Other")), ("Steam".to_string(), PathBuf::from(r"F:\Steam")), ("Bad".to_string(), PathBuf::from(r"C:\Program Files"))];
        let g = Guard::new(&env(), None, &others);
        for bad in [
            r"C:\", r"C:", r"C:\Windows", r"C:\Windows\System32\foo", r"C:\Program Files", r"c:\program files\", r"C:\Users", r"C:\Users\me\AppData",
            r"C:\Users\me\Documents", r"F:\Steam", r"F:\Steam\steamapps\common", r"D:\Apps", r"D:\Apps\Other", r"D:\Apps\Other\data", r"\\nas\share\x",
            r"relative\path", r"C:\Program Files\..\Windows", r"C:\Windows.", "", r"C:Windows",
        ] {
            assert!(g.check(Path::new(bad)).is_err(), "{bad} should be refused");
        }
        assert_eq!(key(Path::new(r"C:\Program Files\\Foo\.")), key(Path::new(r"c:/program files/foo/")));
        for ok in [r"C:\Program Files\Foo", r"F:\Steam\steamapps\common\Foo", r"D:\Apps\Foo", r"D:\Apps\Other2", r"C:\Users\me\AppData\Local\Foo"] {
            assert!(g.check(Path::new(ok)).is_ok(), "{ok} should be fine: {:?}", g.check(Path::new(ok)));
        }
    }

    #[test]
    fn odd_spellings_of_another_programs_folder_still_protect_it() {
        let others = vec![("Other".to_string(), PathBuf::from(r"D:\Apps\\Other"))];
        let g = Guard::new(&env(), None, &others);
        for bad in [r"D:\Apps", r"D:\Apps\Other", r"D:\Apps\\Other\x", r"D:/apps/other"] { assert!(g.check(Path::new(bad)).is_err(), "{bad}") }
    }

    #[test]
    fn refuses_parts_of_windows_and_steam() {
        let g = Guard::new(&env(), None, &[]);
        for bad in [r"C:\Recovery", r"D:\$Recycle.Bin\x", r"C:\Program Files\Windows Defender", r"C:\ProgramData\Microsoft\Windows", r"C:\Users\me\AppData\Local\Microsoft\Windows\INetCache", r"F:\Steam\bin", r"F:\Steam\userdata"] {
            assert!(g.check(Path::new(bad)).is_err(), "{bad} should be refused");
        }
        assert!(g.check(Path::new(r"F:\Steam\userdata\1\10")).is_ok());
    }

    #[test]
    fn a_program_inside_another_programs_folder_can_go() {
        let others = vec![("Suite".to_string(), PathBuf::from(r"D:\Suite"))];
        assert!(Guard::new(&env(), Some(Path::new(r"D:\Suite\Addon")), &others).check(Path::new(r"D:\Suite\Addon")).is_ok());
        assert!(Guard::new(&env(), Some(Path::new(r"D:\Suite\Addon")), &others).check(Path::new(r"D:\Suite\Core")).is_err());
    }

    #[test]
    fn refuses_shared_registry_keys() {
        let g = Guard::new(&env(), None, &[]);
        for bad in [
            "HKCU\\Software", "HKCU\\Software\\", "HKLM\\SOFTWARE\\Microsoft", "HKLM\\SOFTWARE\\WOW6432Node", "HKLM\\SOFTWARE\\WOW6432Node\\Microsoft",
            "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall", "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\", "HKCU\\Software\\Classes\\.txt",
            "HKLM\\SYSTEM\\CurrentControlSet", "HKLM\\SYSTEM\\CurrentControlSet\\Services\\EventLog\\Application", "HKLM\\SYSTEM\\CurrentControlSet\\Services\\EventLog\\Application\\a\\b",
            "HKCU\\Software\\Classes", "HKCU\\Software\\Classes\\CLSID", "HKLM\\SOFTWARE\\Classes\\CLSID\\{00020400-0000-0000-C000-000000000046}", "HKLM\\SOFTWARE\\Classes\\*", "HKLM\\SOFTWARE\\Classes\\*\\shell",
            "HKLM\\SOFTWARE\\Classes\\Directory\\shellex\\ContextMenuHandlers", "HKLM\\SOFTWARE\\Classes\\exefile", "HKLM\\SOFTWARE\\Classes\\exefile\\shell", "HKLM\\SOFTWARE\\Classes\\WOW6432Node\\CLSID",
            "HKLM\\SOFTWARE\\Microsoft\\Tracing", "HKLM\\SOFTWARE\\Microsoft\\RADAR\\HeapLeakDetection\\DiagnosedApplications", "HKLM\\SOFTWARE\\WOW6432Node\\Valve\\Steam",
        ] {
            assert!(g.check_reg_key(bad).is_err(), "{bad} should be refused");
        }
        for ok in ["HKCU\\Software\\Foo", "HKLM\\SOFTWARE\\WOW6432Node\\Foo\\Bar", "HKLM\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Foo", "HKCU\\Software\\Valve\\Steam\\Apps\\10",
            "HKLM\\SOFTWARE\\Classes\\VLC.mp4", "HKLM\\SOFTWARE\\Classes\\WOW6432Node\\CLSID\\{6D809377-6AF0-444B-8957-A3773F02200E}", "HKCU\\Software\\Classes\\*\\shell\\Foo", "HKLM\\SOFTWARE\\Microsoft\\Tracing\\foo_RASAPI32"] {
            assert!(g.check_reg_key(ok).is_ok(), "{ok}");
        }
    }
}
