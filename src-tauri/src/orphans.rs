//! Looks for what programs left behind that are already gone, without knowing their names.
//! Nothing here is certain, so nothing is ever ticked.
use crate::apps::{self, App};
use crate::deep;
use crate::env::Env;
use crate::guard::{self, Guard};
use crate::names;
use crate::reg;
use crate::scan::{self, Item, Kind, Scan};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Folders that belong to Windows, drivers or shared parts, or that hold other programs' folders.
const KNOWN: &[&str] = &[
    "applicationdata", "applicationinsights", "apps", "assembly", "deployment", "isolatedstorage", "backup", "cache", "caches", "cef", "comms", "common", "commonfiles", "connecteddevicesplatform", "crashdumps", "d3dscache", "desktop",
    "diagnostics", "documents", "dotnet", "elevateddiagnostics", "ebwebview", "fontcache", "fontconfig", "fonts", "history", "identitynexusintegration", "installshieldinstallationinformation", "intel",
    "internetexplorer", "microsoft", "microsoftnet", "modifiablewindowsapps", "msbuild", "networkservice", "nuget", "nvidia", "nvidiacorporation", "amd", "packagecache", "packages",
    "peerdistrepub", "placeholdertilelogofolder", "programs", "publishers", "realtek", "referenceassemblies", "regid199106commicrosoft", "softwaredistribution", "ssh", "startmenu", "steinberg", "vstplugins", "vst3", "temp",
    "templates", "temporaryinternetfiles", "toastnotificationmanagercompat", "usoprivate", "usoshared", "virtualstore", "windows", "windowsapps", "windowsholographicdevices", "cleansweep",
    "uninstallinformation", "unity", "crashreportclient", "unrealengine", "squirreltemp", "adobe", "khronos", "oem", "whesvc", "usertile", "mozilla", "google", "steam", "valve", "customofficetemplates", "mygames",
];

struct Known {
    names: Vec<String>,
    vendors: HashSet<String>,
    /// Names of .exe files that exist: started lately, running, or lying in the user's folders.
    alive: HashSet<String>,
    /// Files that Windows or a shortcut points to, and that exist.
    used: Vec<String>,
}

/// Every name that is still in use: installed programs, programs the user started lately, tools on the PATH.
fn in_use(env: &Env, all: &[&App]) -> Known {
    let mut names = Vec::new();
    let mut vendors = HashSet::new();
    for a in all {
        names.push(names::norm(&names::clean(&a.name)));
        vendors.insert(names::vendor_word(&a.publisher));
        // Every word in the program's own path: "C:\Program Files\Proton\VPN"
        if let Some(d) = &a.dir { names.extend(d.components().skip(2).map(|c| names::norm(&c.as_os_str().to_string_lossy()))) }
        if let Some(f) = &a.family { names.extend(f.split(['.', '_']).map(names::norm)) }
        if let Some(k) = a.reg_key.as_deref().and_then(|k| k.rsplit('\\').next()).filter(|k| !k.starts_with('{')) { names.push(names::norm(k)) }
    }
    let user = env.software.first().cloned().unwrap_or_default();
    let assist = format!("{user}\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist");
    let started = reg::subkeys(&assist).into_iter().flat_map(|id| reg::value_names(&format!("{assist}\\{id}\\Count"))).map(|n| PathBuf::from(deep::user_assist_path(&n)));
    let muis = reg::value_names(&format!("{user}\\{MUI}")).into_iter().filter_map(|n| mui_file(&n));
    let mut alive = HashSet::new();
    for exe in started.chain(muis).filter(|p| guard::key(p).is_some() && p.is_file()).chain(portable(env)) {
        alive.extend(exe.file_stem().map(|s| names::exe_name(&s.to_string_lossy())));
        names.extend(exe.parent().and_then(|p| p.file_name()).map(|s| names::norm(&s.to_string_lossy())));
    }
    if env.system {
        for d in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).filter(|d| guard::key(d).is_some_and(|k| !guard::within(&k, &guard::key(&env.windows).unwrap_or_default()))) {
            for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.extension().is_some_and(|x| ["exe", "cmd", "bat"].contains(&x.to_string_lossy().to_lowercase().as_str())) { names.extend(p.file_stem().map(|s| names::norm(&s.to_string_lossy()))) }
            }
        }
        for p in crate::win::process_paths() { alive.extend(p.file_stem().map(|s| names::exe_name(&s.to_string_lossy()))) }
        for s in reg::subkeys(scan::SERVICES) { names.push(names::norm(&s)) }
    }
    names.extend(alive.iter().cloned());
    names.retain(|n| n.chars().count() >= 3 && !names::is_generic(n));
    names.sort();
    names.dedup();
    vendors.retain(|v| v.chars().count() >= 3 && !names::is_generic(v));
    Known { names, vendors, alive, used: used_files(env) }
}

/// Portable programs the user keeps around: .exe files up to three folders deep in their own folders and on other drives.
fn portable(env: &Env) -> Vec<PathBuf> {
    let home = guard::key(&env.windows).map(|w| w[..2].to_string()).unwrap_or_default();
    let mut stack: Vec<(PathBuf, usize)> = env.desktops.iter().cloned().chain([env.documents.clone(), env.profile.join("Downloads")]).map(|d| (d, 0)).collect();
    if env.system { stack.extend((b'c'..=b'z').map(|c| format!("{}:", c as char)).filter(|d| *d != home).map(|d| (PathBuf::from(format!("{d}\\")), 0)).filter(|(d, _)| d.is_dir())) }
    // Each place gets its own share, so one huge folder can't use up the time for the others.
    let roots = std::mem::take(&mut stack);
    std::thread::scope(|s| {
        let jobs: Vec<_> = roots.into_iter().map(|r| s.spawn(move || exes_in(r))).collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    })
}

fn exes_in(root: (PathBuf, usize)) -> Vec<PathBuf> {
    let (mut out, mut seen) = (Vec::new(), 0);
    let mut queue = std::collections::VecDeque::from([root]);
    while let Some((d, depth)) = queue.pop_front() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 20_000 { return out }
            let (Ok(t), p) = (e.file_type(), e.path()) else { continue };
            if t.is_dir() { if depth < 3 && e.file_name() != "node_modules" && !guard::is_link(&p) { queue.push_back((p, depth + 1)) } }
            else if p.extension().is_some_and(|x| ["exe", "bat", "cmd", "pyw", "jar", "ahk"].contains(&x.to_string_lossy().to_lowercase().as_str())) { out.push(p) }
        }
    }
    out
}

/// Files that shortcuts, services, start-up entries and components point to.
fn used_files(env: &Env) -> Vec<String> {
    let mut out: Vec<PathBuf> = Vec::new();
    for root in env.desktops.iter().chain(&env.start_menus).chain([&env.pins()]) {
        let mut stack = vec![(root.clone(), 0)];
        while let Some((d, depth)) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { if depth < 3 && !guard::is_link(&p) { stack.push((p, depth + 1)) } }
                else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) { out.extend(crate::win::shortcut_target(&p)) }
            }
        }
    }
    let mut command = |c: &str| {
        let c = c.trim().trim_start_matches("\\??\\");
        out.push(PathBuf::from(apps::split_command(c).0));
        out.push(PathBuf::from(apps::expand(c).trim_matches('"')));
    };
    for root in &env.software {
        let cv = format!("{root}\\Microsoft\\Windows\\CurrentVersion");
        for (_, v) in ["Run", "RunOnce"].iter().flat_map(|r| reg::values(&format!("{cv}\\{r}"))) { command(&reg::text(&v)) }
        for s in reg::subkeys(&format!("{cv}\\App Paths")) { reg::read_string(&format!("{cv}\\App Paths\\{s}"), "").iter().for_each(|v| command(v)) }
        for s in reg::subkeys(&format!("{cv}\\Uninstall")).into_iter().filter(|s| reg::read_u32(&format!("{cv}\\Uninstall\\{s}"), "SystemComponent") != Some(1)) {
            for n in ["DisplayIcon", "UninstallString", "ModifyPath"] { reg::read_string(&format!("{cv}\\Uninstall\\{s}"), n).iter().for_each(|v| command(&apps::icon_path(v).0)) }
        }
        for list in ["ImplicitLayers", "ExplicitLayers"] { reg::value_names(&format!("{root}\\Khronos\\Vulkan\\{list}")).iter().for_each(|v| command(v)) }
        if let Ok(k) = reg::open(&format!("{root}\\Classes\\TypeLib")) {
            for id in k.enum_keys().flatten() {
                for ver in k.open_subkey(&id).map(|l| l.enum_keys().flatten().collect::<Vec<_>>()).unwrap_or_default() {
                    for w in ["win32", "win64"] { if let Ok(v) = k.open_subkey(format!("{id}\\{ver}\\0\\{w}")).and_then(|s| s.get_value::<String, _>("")) { command(&v) } }
                }
            }
        }
        let Ok(k) = reg::open(&format!("{root}\\Classes\\CLSID")) else { continue };
        for id in k.enum_keys().flatten() {
            for sub in ["InprocServer32", "LocalServer32"] {
                if let Ok(v) = k.open_subkey(format!("{id}\\{sub}")).and_then(|s| s.get_value::<String, _>("")) { command(&v) }
            }
        }
    }
    if env.system { for s in reg::subkeys(scan::SERVICES) { reg::read_string(&format!("{}\\{s}", scan::SERVICES), "ImagePath").iter().for_each(|v| command(v)) } }
    let mut keys: Vec<String> = out.iter().filter_map(|p| guard::key(p)).filter(|k| k.contains('\\')).collect();
    keys.sort();
    keys.dedup();
    let windows = guard::key(&env.windows).unwrap_or_default();
    keys.retain(|k| !guard::within(k, &windows) && Path::new(k).is_file());
    keys
}

impl Known {
    /// Generous on purpose: better to miss an old folder than to suggest one that is in use.
    fn uses(&self, folder: &str) -> bool {
        let n = names::norm(&names::clean(folder));
        let long = |s: &str| s.chars().count() >= 4;
        n.chars().count() < 3 || self.names.iter().any(|k| *k == n || (k.chars().count() >= 7 && n.contains(k.as_str())) || (long(&n) && k.contains(&n)))
    }
}

const MUI: &str = "Classes\\Local Settings\\Software\\Microsoft\\Windows\\Shell\\MuiCache";

fn mui_file(name: &str) -> Option<PathBuf> {
    let p = name.strip_suffix(".FriendlyAppName").or_else(|| name.strip_suffix(".ApplicationCompany"))?;
    Some(PathBuf::from(p))
}

/// Size and the last time anything in it changed.
fn measure(dir: &Path) -> (u64, Option<SystemTime>) {
    let (size, last) = crate::diskmap::measure(dir);
    // Windows counts from 1601, the rest of the world from 1970.
    (size, last.checked_sub(11_644_473_600).filter(|_| last > 0).map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s)))
}

fn ago(t: Option<SystemTime>) -> String {
    let days = t.and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() / 86_400);
    match days {
        None => "it is empty".into(),
        Some(0..=1) => "changed today or yesterday".into(),
        Some(d @ 2..=59) => format!("last changed {d} days ago"),
        Some(d @ 60..=729) => format!("last changed {} months ago", d / 30),
        Some(d) => format!("last changed {} years ago", d / 365),
    }
}

/// True when the path is on a drive that is there, but the file is gone. A drive that isn't plugged in proves nothing.
/// Windows' own parts are left out, some of them are only there at times.
fn missing(env: &Env, p: &Path) -> bool {
    let Some(k) = guard::key(p) else { return false };
    if guard::key(&env.windows).is_some_and(|w| guard::within(&k, &w)) { return false }
    Path::new(&format!("{}\\", &k[..2])).exists() && std::fs::symlink_metadata(p).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
}

pub fn scan(env: &Env, all: &[App]) -> Scan {
    let (parts, shown): (Vec<&App>, Vec<&App>) = all.iter().partition(|a| a.hidden);
    let known = in_use(env, &shown);
    let others: Vec<(String, PathBuf)> = shown.iter().filter_map(|a| Some((a.name.clone(), a.dir.clone()?))).collect();
    let guard = Guard::new(env, None, &others);
    let mut out = Scan::default();
    let mut folders: Vec<(PathBuf, String)> = Vec::new();
    // Hidden parts don't make a folder "in use", but the user should know that Windows still lists them.
    let hidden = |p: &Path| -> Option<String> {
        let here: Vec<String> = [p.file_name().unwrap_or_default().to_string_lossy().into_owned()].into_iter().chain(scan::dirs_in(p).into_iter().map(|d| d.1)).map(|n| names::norm(&names::clean(&n))).collect();
        parts.iter().find(|a| here.contains(&names::norm(&names::clean(&a.name)))).map(|a| a.name.clone())
    };
    let user_data = [&env.local, &env.roaming, &env.local_low, &env.program_data];
    for root in user_data.into_iter().chain([&env.local.join("Programs")]).chain(&env.program_files) {
        for (p, name) in scan::dirs_in(root) {
            let n = names::norm(&name);
            if name.starts_with('.') || deep::is_guid(&name) || KNOWN.contains(&n.as_str()) || n.starts_with("microsoft") || n.starts_with("windows") { continue }
            if scan::is_bare_guid(&name) || known.uses(&name) { continue }
            if known.vendors.contains(&names::vendor_word(&name)) {
                // The maker still has something installed here, so look at its folders one by one.
                for (q, sub) in scan::dirs_in(&p) {
                    let s = names::norm(&sub);
                    if !names::is_generic(&s) && !KNOWN.contains(&s.as_str()) && !known.uses(&sub) && looks_like_program(&q) { folders.push((q, format!("No installed program is called {sub}, though other {name} programs are installed"))) }
                }
            } else if !scan::dirs_in(&p).iter().any(|(_, sub)| known.names.contains(&names::norm(&names::clean(sub)))) {
                let why = hidden(&p).map_or("No installed program matches this name".to_string(), |h| format!("Windows still lists {h}, but hides it from the list of programs"));
                folders.push((p, why));
            }
        }
    }
    for lib in apps::steam_libraries(env) {
        for (p, _) in scan::dirs_in(&lib.join("steamapps\\common")) {
            let k = guard::key(&p);
            if !all.iter().any(|a| a.steam_id.is_some() && a.dir.as_deref().and_then(guard::key) == k) { folders.push((p, "Steam has no game installed in this folder".into())) }
        }
    }
    folders.retain(|(p, _)| guard.check(p).is_ok() && guard::key(p).is_some_and(|k| !known.used.iter().any(|u| guard::within(u, &k))));
    // Measuring is slow for big folders, so do several at once.
    let next = std::sync::atomic::AtomicUsize::new(0);
    let sized = std::sync::Mutex::new(Vec::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some((p, why)) = folders.get(i) else { break };
                let (size, last) = measure(p);
                sized.lock().unwrap().push((p.clone(), why.clone(), size, last));
            });
        }
    });
    let mut sized = sized.into_inner().unwrap();
    sized.sort_by(|a, b| b.2.cmp(&a.2).then(a.0.cmp(&b.0)));
    for (p, why, size, last) in sized {
        // Still being written to: something uses it, whatever it is called.
        if last.and_then(|t| t.elapsed().ok()).is_some_and(|d| d < Duration::from_secs(7 * 86_400)) { continue }
        // Unity games keep their saves in LocalLow under any name they like.
        let saves = p.starts_with(&env.local_low) || names::norm(&p.file_name().unwrap_or_default().to_string_lossy()).contains("save") || scan::holds_personal(&p) || scan::may_hold_saves(&p);
        let mut i = item(Kind::Folder, p.to_string_lossy().into_owned(), None, format!("{why}, {}", ago(last)), size);
        i.empty = size == 0 && last.is_none() && scan::is_empty(&p);
        i.saves = saves && !i.empty;
        out.items.push(i);
    }
    for (p, name) in empty_folders(env, &known) {
        let path = p.to_string_lossy().into_owned();
        if guard.check(&p).is_err() || out.items.iter().any(|i| i.path == path) { continue }
        let changed = p.metadata().and_then(|m| m.modified()).ok();
        let mut i = item(Kind::Folder, path, None, format!("Empty, and no installed program is called {name}, {}", ago(changed)), 0);
        i.empty = true;
        out.items.push(i);
    }
    broken(env, &known, &mut out);
    for (i, item) in out.items.iter_mut().enumerate() { item.id = i }
    out
}

/// Looks again right before removing. Something may have been installed or started since.
pub fn still_there(env: &Env, all: &[App], items: &[&Item]) -> HashSet<usize> {
    let now: HashSet<(String, Option<String>)> = scan(env, all).items.into_iter().map(|i| (i.path, i.value)).collect();
    items.iter().filter(|i| now.contains(&(i.path.clone(), i.value.clone()))).map(|i| i.id).collect()
}

fn item(kind: Kind, path: String, value: Option<String>, reason: String, size: u64) -> Item {
    Item { id: 0, kind, path, value, label: None, reason, size, sure: false, saves: false, empty: false, parts: None, tidy_to: None }
}

/// Folders without a single file, in the places where programs make their folders. One level deeper only below a maker that
/// still has something installed: elsewhere an empty folder in there is most likely part of a program.
fn empty_folders(env: &Env, known: &Known) -> Vec<(PathBuf, String)> {
    let mut roots = vec![env.documents.clone(), env.documents.join("My Games"), env.saved_games.clone(), env.public_documents.clone(), env.local.clone(), env.local.join("Programs"), env.roaming.clone(), env.local_low.clone(), env.program_data.clone()];
    roots.extend(env.program_files.iter().chain(&env.common_files).chain(&env.start_menus).cloned());
    let skip = |name: &str| {
        let n = names::norm(name);
        name.starts_with('.') || deep::is_guid(name) || scan::is_bare_guid(name) || KNOWN.contains(&n.as_str()) || n.starts_with("microsoft") || n.starts_with("windows") || known.uses(name)
    };
    let mut out = Vec::new();
    for root in roots.iter().filter(|r| !r.as_os_str().is_empty()) {
        for (p, name) in scan::dirs_in(root) {
            if roots.contains(&p) || skip(&name) { continue }
            if !known.vendors.contains(&names::vendor_word(&name)) {
                if scan::is_empty(&p) { out.push((p, name)) }
                continue;
            }
            for (q, sub) in scan::dirs_in(&p) {
                // "Cache" or "Logs" says nothing about whose it is.
                if !skip(&sub) && !names::is_generic(&names::norm(&sub)) && scan::is_empty(&q) { out.push((q, sub)) }
            }
        }
    }
    out
}

fn looks_like_program(d: &Path) -> bool {
    std::fs::read_dir(d).is_ok_and(|mut r| r.next().is_some())
}

/// Registry entries and shortcuts whose program file is gone.
fn broken(env: &Env, known: &Known, out: &mut Scan) {
    const GONE: &str = "Its file no longer exists";
    for root in &env.desktops.iter().chain(&env.start_menus).cloned().collect::<Vec<_>>() {
        let mut stack = vec![(root.clone(), 0)];
        while let Some((d, depth)) = stack.pop() {
            for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
                let p = e.path();
                if p.is_dir() { if depth < 3 && !guard::is_link(&p) && !env.desktops.contains(root) { stack.push((p, depth + 1)) } continue }
                let target = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")).then(|| crate::win::shortcut_target(&p)).flatten();
                if let Some(t) = target.filter(|t| missing(env, t)) { out.items.push(item(Kind::File, p.to_string_lossy().into_owned(), None, format!("Shortcut to {}, which no longer exists", t.display()), 0)) }
            }
        }
    }
    for root in &env.software {
        let un = format!("{root}\\{}", apps::UNINSTALL);
        for sub in reg::subkeys(&un) {
            if let Some(id) = sub.strip_prefix("Steam App ") {
                let there = apps::steam_libraries(env).iter().any(|l| l.join(format!("steamapps\\appmanifest_{id}.acf")).exists());
                let name = reg::read_string(&format!("{un}\\{sub}"), "DisplayName").unwrap_or_else(|| sub.clone());
                if !there && env.steam.is_some() { out.items.push(item(Kind::RegKey, format!("{un}\\{sub}"), None, format!("{name} is listed as installed, but Steam doesn't have it"), 0)) }
                continue;
            }
            let k = format!("{un}\\{sub}");
            let (Some(name), Some(cmd)) = (reg::read_string(&k, "DisplayName"), reg::read_string(&k, "UninstallString")) else { continue };
            // The entry may be out of date while the program lives on elsewhere.
            if known.alive.contains(&names::norm(&names::clean(&name))) { continue }
            let exe = PathBuf::from(apps::split_command(&cmd).0);
            let dir = reg::read_string(&k, "InstallLocation").map(|d| PathBuf::from(d.trim_matches('"')));
            if missing(env, &exe) && dir.as_deref().is_none_or(|d| guard::key(d).is_none() || missing(env, d)) {
                out.items.push(item(Kind::RegKey, k, None, format!("{name} is listed as installed, but its uninstaller and folder are gone"), 0));
            }
        }
        if !root.ends_with("WOW6432Node") {
            let ap = format!("{root}\\Microsoft\\Windows\\CurrentVersion\\App Paths");
            for sub in reg::subkeys(&ap) {
                let k = format!("{ap}\\{sub}");
                if reg::read_string(&k, "").is_some_and(|v| missing(env, Path::new(apps::expand(&v).trim_matches('"')))) { out.items.push(item(Kind::RegKey, k, None, GONE.into(), 0)) }
            }
        }
        for run in ["Run", "RunOnce"] {
            let k = format!("{root}\\Microsoft\\Windows\\CurrentVersion\\{run}");
            for (name, v) in reg::values(&k) {
                if missing(env, Path::new(&apps::split_command(&reg::text(&v)).0)) { out.items.push(item(Kind::RegValue, k.clone(), Some(name), "Starts with Windows, but its file no longer exists".into(), 0)) }
            }
        }
    }
    let Some(user) = env.software.first() else { return };
    let k = format!("{user}\\{MUI}");
    for name in reg::value_names(&k) {
        if mui_file(&name).is_some_and(|p| missing(env, &p)) { out.items.push(item(Kind::RegValue, k.clone(), Some(name), GONE.into(), 0)) }
    }
    let k = format!("{user}\\Microsoft\\Windows NT\\CurrentVersion\\AppCompatFlags\\Compatibility Assistant\\Store");
    for name in reg::value_names(&k) {
        if missing(env, Path::new(&name)) { out.items.push(item(Kind::RegValue, k.clone(), Some(name), GONE.into(), 0)) }
    }
    if !env.system { return }
    for name in reg::subkeys(scan::SERVICES) {
        let k = format!("{}\\{name}", scan::SERVICES);
        let Some(path) = reg::read_string(&k, "ImagePath") else { continue };
        let exe = PathBuf::from(apps::split_command(path.trim_start_matches("\\??\\")).0);
        if missing(env, &exe) { out.items.push(item(Kind::Service, k, Some(name), format!("Background service whose file {} no longer exists", exe.display()), 0)) }
    }
    for (name, v) in reg::values(scan::FIREWALL) {
        let text = reg::text(&v);
        // Windows' own rules have a name from one of its files.
        if text.contains("|Name=@") { continue }
        let app = text.split('|').find_map(|p| p.strip_prefix("App=")).map(apps::expand);
        if app.is_some_and(|a| missing(env, Path::new(&a))) { out.items.push(item(Kind::Firewall, scan::FIREWALL.into(), Some(name), "Firewall rule for a file that no longer exists".into(), 0)) }
    }
}
