//! CleanSweep: runs a program's uninstaller, then finds and removes what it left behind.
mod apps;
mod deep;
mod diskmap;
mod env;
mod epic;
mod guard;
mod journal;
mod kept;
#[allow(dead_code)]
mod mft;
mod names;
mod reg;
mod orphans;
mod remove;
mod scan;
mod sign;
mod store;
mod trace;
mod update;
mod usage;
mod win;
#[cfg(test)]
mod tests;

use apps::{App, Kind};
use env::Env;
use serde::Serialize;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use tauri::{Manager, State, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

/// The window only sends back ids and the number of the scan they came from, never paths.
/// So it can't ask for anything that wasn't found here, and a late scan of another program can't swap the list.
#[derive(Default)]
struct Shared {
    apps: Mutex<Vec<App>>,
    /// The latest scan of each side of a window, so the disk map can't make the list of the programs out of date.
    current: Mutex<HashMap<String, Current>>,
    /// Program whose uninstaller was started last, and whether that is still open.
    running: Mutex<HashMap<String, Running>>,
    picked: Mutex<Option<PathBuf>>,
    scans: AtomicU64,
    /// Drives that were read stay here, so opening them again is instant.
    maps: Mutex<Vec<Loaded>>,
    mapping: Mutex<Arc<diskmap::Progress>>,
    /// One lock per drive, so a click on a drive that is being read waits for it instead of reading it twice.
    reading: Mutex<HashMap<String, Arc<Mutex<()>>>>,
    update: Mutex<Option<update::Update>>,
    busy: AtomicBool,
    backup: Mutex<HashMap<String, PathBuf>>,
}

/// `saved`: from an earlier start of the app, so possibly out of date.
struct Loaded { token: u64, drive: String, at: std::time::SystemTime, saved: bool, map: Arc<diskmap::Map> }

impl Loaded {
    fn file(drive: &str) -> PathBuf {
        Env::real().local.join("CleanSweep\\Maps").join(format!("{}.map", &drive[..1]))
    }

    fn write(&self) {
        let (bytes, file) = (self.map.to_bytes(), Loaded::file(&self.drive));
        std::thread::spawn(move || {
            let _ = std::fs::create_dir_all(file.parent().unwrap());
            // Under another name first, so a half-written map is never read.
            let part = file.with_extension("part");
            if std::fs::write(&part, bytes).is_ok() { let _ = std::fs::rename(part, file); }
        });
    }
}

struct Running { open: Arc<AtomicBool>, error: Arc<Mutex<Option<String>>> }

#[derive(Clone)]
/// `apps`, `owners`: only for several programs at once.
struct Current { token: u64, app: App, items: Vec<scan::Item>, apps: Vec<App>, owners: Vec<usize> }

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|p| p.into_inner())
}

/// `side`: "list" or "map". The main window shows both as tabs.
fn slot(window: &WebviewWindow, side: &str) -> String { format!("{}/{side}", window.label()) }

/// Keeps a scan, unless this side has started a newer one meanwhile.
fn keep(state: &Shared, slot: String, scan: Current) {
    let mut all = lock(&state.current);
    if !all.get(&slot).is_some_and(|c| c.token > scan.token) { all.insert(slot, scan); }
}

/// The scan with this number and where it is kept, as long as it is the latest one of its side.
fn current(state: &Shared, window: &WebviewWindow, token: u64) -> Res<(String, Current)> {
    let all = lock(&state.current);
    ["list", "map"].iter().map(|s| slot(window, s)).find_map(|s| all.get(&s).filter(|c| c.token == token).map(|c| (s.clone(), c.clone()))).ok_or_else(|| "This list is out of date. Scan again.".into())
}

/// Clears the flag again however the function ends.
struct Busy<'a>(&'a AtomicBool);
impl Drop for Busy<'_> {
    fn drop(&mut self) { self.0.store(false, Ordering::SeqCst) }
}

type Res<T> = Result<T, String>;

fn find(state: &Shared, id: &str) -> Res<App> {
    lock(&state.apps).iter().find(|a| a.id == id).cloned().ok_or_else(|| "That program is no longer in the list. Refresh it and try again.".into())
}

#[tauri::command(async)]
fn list_apps(state: State<Shared>) -> Vec<App> {
    let env = Env::real();
    let mut list = apps::load(&env);
    usage::last_opened(&env, &mut list);
    let mut apps = lock(&state.apps);
    // Picked folders aren't in the shown list, but their screens may still be open.
    let (picked, before): (Vec<App>, Vec<App>) = apps.drain(..).partition(|a| a.kind == Kind::Folder);
    *apps = list.iter().cloned().chain(picked).collect();
    let list: Vec<App> = list.into_iter().filter(|a| !a.hidden).collect();
    // What was read from a program's folder before uninstalling can't be read again.
    for old in before.into_iter().filter(|a| a.facts.any()) {
        match apps.iter_mut().find(|a| a.id == old.id) { Some(a) => a.facts = old.facts, None => apps.push(old) }
    }
    list
}

/// Opens the program's folder. When that is gone: the closest folder around it that still exists.
#[tauri::command(async)]
fn show_app(state: State<Shared>, id: String) -> Res<()> {
    let dir = find(&state, &id)?.dir.ok_or("This program doesn't say where it was installed.")?;
    let open = dir.ancestors().find(|d| d.is_dir()).ok_or("The drive it was on isn't connected.")?;
    // In quotes, because Explorer splits at commas.
    std::process::Command::new(win::explorer()).raw_arg(format!("\"{}\"", open.display())).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn app_icon(state: State<Shared>, id: String) -> Option<String> {
    let app = find(&state, &id).ok()?;
    if let Some(f) = &app.family { return store::icon(f) }
    // Local files only: a network path that no longer answers would hold up all icons.
    let from = |s: &str| { let (p, i) = apps::icon_path(s); guard::key(Path::new(&p)).and_then(|_| win::icon(&p, i)) };
    app.icon.as_deref().and_then(from).or_else(|| {
        let dir = app.dir.as_ref().filter(|_| app.kind != Kind::Steam)?;
        let exe = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| {
            let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
            n.ends_with(".exe") && !n.starts_with("unins")
        })?;
        win::icon(exe.to_str()?, 0)
    })
}

#[tauri::command(async)]
/// Only asks. Reading the folder can take a moment, so the window shows that as a step of its own.
fn pick_folder(window: WebviewWindow, state: State<Shared>) -> Res<Option<String>> {
    // The end-to-end test can't steer the Windows dialog, so the test build takes its answer from here.
    #[cfg(debug_assertions)]
    if let Ok(p) = std::env::var("CLEANSWEEP_TEST_FOLDER") {
        *lock(&state.picked) = Some(PathBuf::from(&p));
        return Ok(Some(p));
    }
    let Some(picked) = window.dialog().file().set_parent(&window).set_title("Pick the folder to remove").blocking_pick_folder() else { return Ok(None) };
    let path = picked.into_path().map_err(|e| e.to_string())?;
    let shown = path.to_string_lossy().into_owned();
    *lock(&state.picked) = Some(path);
    Ok(Some(shown))
}

/// Looks at the picked folder, or at one that an earlier look came up with.
#[tauri::command(async)]
fn trace_folder(state: State<Shared>, id: Option<String>) -> Res<trace::Trace> {
    let dir = match id {
        Some(id) => find(&state, &id)?.dir,
        None => lock(&state.picked).clone(),
    };
    look_at(&state, &dir.ok_or("Pick a folder first.")?)
}

fn look_at(state: &Shared, dir: &Path) -> Res<trace::Trace> {
    let env = Env::real();
    let all = apps::load(&env);
    let found = trace::trace(&env, dir, &all).ok_or("That folder can't be read, or it is not on a drive of this PC.")?;
    let mut list = lock(&state.apps);
    for a in found.app.iter().chain(found.links.iter().map(|l| &l.app)) {
        match list.iter_mut().find(|x| x.id == a.id) { Some(x) => {
                // Read before uninstalling, and by now the files that told are gone.
                let facts = std::mem::take(&mut x.facts);
                *x = a.clone();
                if !x.facts.any() { x.facts = facts }
            }
            None => list.push(a.clone()),
        }
    }
    Ok(found)
}

#[derive(Serialize)]
struct Data { size: u64 }

/// What Windows deletes along with a Store app.
#[tauri::command(async)]
fn store_data(state: State<Shared>, id: String) -> Res<Data> {
    Ok(Data { size: scan::folder_size(&store_dir(&state, &id)?) })
}

#[tauri::command(async)]
fn show_store_data(state: State<Shared>, id: String) -> Res<()> {
    let dir = store_dir(&state, &id)?;
    if !dir.is_dir() { return Err("This app has no data folder.".into()) }
    std::process::Command::new(win::explorer()).arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

fn store_dir(state: &Shared, id: &str) -> Res<PathBuf> {
    let family = find(state, id)?.family.ok_or("Only Store apps have such a folder.")?;
    Ok(Env::real().local.join("Packages").join(family))
}

#[tauri::command(async)]
fn start_uninstall(state: State<Shared>, id: String) -> Res<()> {
    let mut app = find(&state, &id)?;
    if !lock(&state.running).get(&id).is_some_and(|r| r.open.load(Ordering::SeqCst)) {
        // Now, because after uninstalling the folder that holds these clues is gone.
        app.facts = apps::Facts::default();
        app.facts = look_before(app.clone());
        if let Some(a) = lock(&state.apps).iter_mut().find(|a| a.id == id) { a.facts = app.facts.clone() }
    }
    let (open, error) = (Arc::new(AtomicBool::new(true)), Arc::new(Mutex::new(None)));
    {
        // Checked and claimed in one go, so two quick clicks can't both start it.
        let mut running = lock(&state.running);
        if running.get(&id).is_some_and(|r| r.open.load(Ordering::SeqCst)) { return Err("Its uninstaller is already open. Finish or close it first.".into()) }
        running.insert(id.clone(), Running { open: open.clone(), error: error.clone() });
    }
    if let Some(p) = app.family.clone() {
        std::thread::spawn(move || {
            if let Err(e) = store::remove(&p) { *lock(&error) = Some(format!("Windows didn't remove it: {e}")) }
            open.store(false, Ordering::SeqCst);
        });
        return Ok(());
    }
    let Some((exe, args)) = apps::uninstall_command(&app) else {
        open.store(false, Ordering::SeqCst);
        return Err("This program has no uninstaller. You can still clean up its files.".into());
    };
    let mut cmd = std::process::Command::new(&exe);
    cmd.raw_arg(&args);
    // Not the program's own folder: Windows can't delete a folder that a process was started in.
    cmd.current_dir(Env::real().windows);
    match cmd.spawn() {
        Ok(mut child) => {
            std::thread::spawn(move || { let _ = child.wait(); open.store(false, Ordering::SeqCst); });
            Ok(())
        }
        Err(e) => {
            open.store(false, Ordering::SeqCst);
            Err(if e.kind() == std::io::ErrorKind::NotFound { "Its uninstaller is missing. You can still clean up its files.".into() } else { format!("Its uninstaller didn't start: {e}") })
        }
    }
}

/// Everything that can be told about a program while it is still there. Uninstalling doesn't wait longer than this for it.
fn look_before(mut app: App) -> apps::Facts {
    const LONGEST: std::time::Duration = std::time::Duration::from_secs(12);
    let (tell, hear) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let env = Env::real();
        apps::learn(&env, &mut app);
        let _ = tell.send(app.facts.clone());
        app.facts.before = scan::scan(&env, &app, &apps::load(&env)).items;
        let _ = tell.send(app.facts);
    });
    let first = hear.recv_timeout(LONGEST).unwrap_or_default();
    hear.recv_timeout(LONGEST).unwrap_or(first)
}

/// The newest map of every drive that was read before.
fn newest_maps(state: &State<Shared>) -> Vec<Arc<diskmap::Map>> {
    if lock(&state.maps).is_empty() { drives(state.clone()); }
    let maps = lock(&state.maps);
    let mut newest: Vec<&Loaded> = Vec::new();
    for m in maps.iter().rev() { if !newest.iter().any(|n| n.drive == m.drive) { newest.push(m) } }
    newest.into_iter().map(|m| m.map.clone()).collect()
}

/// Clues for the scan that only the whole PC can give.
fn look_around(state: &State<Shared>, env: &Env, app: &mut App, all: &[App]) {
    apps::learn(env, app);
    app.facts.elsewhere = scan::elsewhere(env, app, all, &newest_maps(state));
}

#[derive(Serialize)]
struct Anywhere { path: String, name: String, folder: String, size: u64, dir: bool }

/// Files and folders on all drives whose name fits best.
#[tauri::command(async)]
fn find_anywhere(state: State<Shared>, text: String) -> Vec<Anywhere> {
    const MOST: usize = 20;
    let mut all = newest_maps(&state).iter().flat_map(|m| m.best(&text, MOST)).collect::<Vec<_>>();
    all.sort_by_key(|(rank, h)| (*rank, std::cmp::Reverse(h.size)));
    all.into_iter().take(MOST).map(|(_, h)| Anywhere { path: format!("{}\\{}", h.folder.trim_end_matches('\\'), h.name), name: h.name, folder: h.folder, size: h.size, dir: h.dir }).collect()
}

#[derive(Serialize)]
struct Status { installed: bool, running: bool, error: Option<String> }

#[tauri::command(async)]
fn uninstall_status(state: State<Shared>, id: String) -> Res<Status> {
    let app = find(&state, &id)?;
    let running = lock(&state.running);
    let mine = running.get(&id);
    Ok(Status { installed: apps::is_installed(&app), running: mine.is_some_and(|r| r.open.load(Ordering::SeqCst)), error: mine.and_then(|r| lock(&r.error).clone()) })
}

#[tauri::command(async)]
/// `folder`: a picked folder that goes together with the program.
fn scan_leftovers(window: WebviewWindow, state: State<Shared>, side: String, id: String, folder: Option<String>) -> Res<scan::Scan> {
    let token = state.scans.fetch_add(1, Ordering::SeqCst) + 1;
    let mut app = find(&state, &id)?;
    let env = Env::real();
    // Read the list again: what is installed right now decides what must be left alone.
    let all = apps::load(&env);
    look_around(&state, &env, &mut app, &all);
    let mut result = match folder.filter(|f| *f != app.id) {
        None => scan::scan(&env, &app, &all),
        Some(f) => {
            let mut extra = find(&state, &f)?;
            extra.facts = extra.dir.as_deref().map(apps::read_facts).unwrap_or_default();
            scan::scan_both(&env, &app, &extra, &all)
        }
    };
    result.token = token;
    keep(&state, slot(&window, &side), Current { token, app, items: result.items.clone(), apps: vec![], owners: vec![] });
    Ok(result)
}

/// The leftovers of several programs in one list.
#[tauri::command(async)]
fn scan_programs(window: WebviewWindow, state: State<Shared>, side: String, ids: Vec<String>) -> Res<scan::Scan> {
    let token = state.scans.fetch_add(1, Ordering::SeqCst) + 1;
    let mut picked = ids.iter().map(|id| find(&state, id)).collect::<Res<Vec<_>>>()?;
    let env = Env::real();
    let all = apps::load(&env);
    for a in &mut picked { look_around(&state, &env, a, &all) }
    // Someone cancelled its uninstaller, so its files are still needed.
    let (stay, go): (Vec<_>, Vec<_>) = picked.iter().cloned().enumerate().partition(|(_, a)| a.has_uninstaller && apps::is_installed(a));
    let (at, go): (Vec<usize>, Vec<App>) = go.into_iter().unzip();
    let mut result = scan::scan_programs(&env, &go, &all);
    // Numbers of the programs as the window sent them.
    for o in &mut result.owners { *o = at[*o] }
    for (_, a) in stay { result.notes.push(format!("Left {} alone because it is still installed.", a.name)) }
    result.token = token;
    let app = App { id: "programs".into(), name: format!("{} programs", picked.len()), kind: Kind::Folder, ..Default::default() };
    keep(&state, slot(&window, &side), Current { token, app, items: result.items.clone(), apps: picked, owners: result.owners.clone() });
    Ok(result)
}

/// Real sizes of these programs' folders, for the ones where that can be told. Takes a few seconds.
#[tauri::command(async)]
fn app_sizes(state: State<Shared>, ids: Vec<String>) -> HashMap<String, u64> {
    let (env, all) = (Env::real(), lock(&state.apps).clone());
    all.iter().filter(|a| ids.contains(&a.id)).filter_map(|a| Some((a.id.clone(), usage::real_size(&env, a, &all)?))).collect()
}

/// Hides one of the old leftovers from later searches, or shows it again.
#[tauri::command(async)]
fn keep_item(window: WebviewWindow, state: State<Shared>, scan: u64, id: usize, on: bool) -> Res<()> {
    let (_, cur) = current(&state, &window, scan)?;
    kept::set(&Env::real(), cur.items.iter().find(|i| i.id == id).ok_or("That item is gone.")?, on)
}

const ORPHANS: &str = "orphans";

/// Leftovers of programs that are already gone.
#[tauri::command(async)]
fn scan_orphans(window: WebviewWindow, state: State<Shared>, side: String) -> scan::Scan {
    let token = state.scans.fetch_add(1, Ordering::SeqCst) + 1;
    let env = Env::real();
    let mut result = orphans::scan(&env, &apps::load(&env));
    result.token = token;
    result.kept = kept::among(&env, &result.items);
    let app = App { id: ORPHANS.into(), name: "Old leftovers".into(), kind: Kind::Folder, ..Default::default() };
    keep(&state, slot(&window, &side), Current { token, app, items: result.items.clone(), apps: vec![], owners: vec![] });
    result
}

#[tauri::command(async)]
fn remove_items(window: WebviewWindow, state: State<Shared>, scan: u64, ids: Vec<usize>) -> Res<remove::Report> {
    if state.busy.swap(true, Ordering::SeqCst) { return Err("Still busy with the previous cleanup.".into()) }
    let _busy = Busy(&state.busy);
    let (slot, cur) = current(&state, &window, scan)?;
    let items = remove::find(&cur.items, &ids);
    let env = Env::real();
    let mut changed = Vec::new();
    let items: Vec<&scan::Item> = if cur.app.id == ORPHANS {
        let still = orphans::still_there(&env, &apps::load(&env), &items);
        let (go, stay): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| still.contains(&i.id));
        changed = stay.iter().map(|i| remove::Failure { path: i.path.clone(), error: "Kept, because something uses it again since the search".into() }).collect();
        go
    } else {
        items
    };
    let close_first = |names: Vec<String>| if names.is_empty() { Ok(()) } else { Err(format!("Close {} first, it is still running.", names.join(", "))) };
    // Ask before stopping any service, so a refusal leaves everything as it was.
    close_first(remove::to_close(&items))?;
    remove::stop_services(&items);
    close_first(remove::running(&items))?;
    let owner = window.hwnd().map(|h| h.0 as isize).unwrap_or(0);
    let all = apps::load(&env);
    let mut report = if cur.apps.is_empty() { remove::remove(&env, &cur.app, &all, &items, owner) } else { remove::remove_each(&env, &cur.apps, &cur.owners, &all, &items, owner) };
    let gone: Vec<&Path> = items.iter().filter(|i| matches!(i.kind, scan::Kind::Folder | scan::Kind::File) && report.removed.contains(&i.id))
        .flat_map(|i| match &i.parts { Some(p) => p.iter().map(PathBuf::as_path).collect(), None => vec![Path::new(&i.path)] }).collect();
    for Loaded { map, .. } in lock(&state.maps).iter_mut() { if !gone.is_empty() { Arc::make_mut(map).forget(&gone) } }
    report.failed.extend(changed);
    match &report.backup { Some(b) => { lock(&state.backup).insert(slot, b.into()); } None => { lock(&state.backup).remove(&slot); } }
    Ok(report)
}

/// Opens the disk map in a window of its own, or brings it to the front.
#[tauri::command]
async fn open_disk(app: tauri::AppHandle) -> Res<()> {
    if let Some(w) = app.get_webview_window("disk") {
        let _ = w.unminimize();
        return w.set_focus().map_err(|e| e.to_string());
    }
    let mut conf = app.config().app.windows.first().cloned().ok_or("The window could not be opened.")?;
    conf.label = "disk".into();
    conf.title = "CleanSweep disk map".into();
    conf.url = tauri::WebviewUrl::App("disk.html".into());
    // A little beside the main window instead of right on top of it.
    conf.center = false;
    if let Some(at) = app.get_webview_window("main").and_then(|m| Some(m.outer_position().ok()?.to_logical::<f64>(m.scale_factor().ok()?))) {
        (conf.x, conf.y) = (Some(at.x + 48.0), Some(at.y + 48.0));
    }
    tauri::WebviewWindowBuilder::from_config(&app, &conf).and_then(|b| b.build()).map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn map_locate(state: State<Shared>, token: u64, path: String) -> Option<u32> {
    lock(&state.maps).iter().find(|m| m.token == token).and_then(|m| m.map.locate(Path::new(&path)))
}

#[tauri::command(async)]
fn drives(state: State<Shared>) -> Vec<diskmap::Drive> {
    let all = diskmap::drives();
    let mut maps = lock(&state.maps);
    if maps.is_empty() {
        let read = |d: &diskmap::Drive| {
            let file = Loaded::file(&d.path);
            let at = file.metadata().ok()?.modified().ok()?;
            let map = diskmap::Map::from_bytes(&std::fs::read(file).ok()?)?;
            Some(Loaded { token: state.scans.fetch_add(1, Ordering::SeqCst) + 1, drive: d.path.clone(), at, saved: true, map: Arc::new(map) })
        };
        *maps = std::thread::scope(|s| all.iter().map(|d| s.spawn(move || read(d))).collect::<Vec<_>>().into_iter().filter_map(|j| j.join().ok().flatten()).collect());
    }
    // The newest one is always the last.
    all.into_iter().map(|d| diskmap::Drive { read: maps.iter().rfind(|m| m.drive == d.path).map(|m| m.at.elapsed().map_or(0, |t| t.as_secs())), ..d }).collect()
}

#[derive(Serialize)]
struct MapInfo { token: u64, unreadable: u32 }

/// None when cancelled. Only looks, so the window may name the drive.
#[tauri::command(async)]
/// `again`: read it even when its map is still there.
fn map_scan(state: State<Shared>, drive: String, again: bool) -> Res<Option<MapInfo>> {
    // What is there opens at once, also while the drive is being read in the background.
    if !again {
        if let Some(m) = lock(&state.maps).iter().rfind(|m| m.drive == drive) { return Ok(Some(MapInfo { token: m.token, unreadable: m.map.unreadable })) }
    }
    let gate = lock(&state.reading).entry(drive.clone()).or_default().clone();
    let _alone = lock(&gate);
    if !again {
        if let Some(m) = lock(&state.maps).iter().rfind(|m| m.drive == drive) { return Ok(Some(MapInfo { token: m.token, unreadable: m.map.unreadable })) }
    }
    let drive = diskmap::drives().into_iter().find(|d| d.path == drive).ok_or("That drive is gone.")?;
    let progress = Arc::new(diskmap::Progress::default());
    std::mem::replace(&mut *lock(&state.mapping), progress.clone()).cancel.store(true, Ordering::Relaxed);
    let Some(map) = diskmap::Map::build(Path::new(&drive.path), &progress) else { return Ok(None) };
    let info = MapInfo { token: state.scans.fetch_add(1, Ordering::SeqCst) + 1, unreadable: map.unreadable };
    let mut maps = lock(&state.maps);
    maps.retain(|m| m.drive != drive.path);
    let new = Loaded { token: info.token, drive: drive.path, at: std::time::SystemTime::now(), saved: false, map: Arc::new(map) };
    new.write();
    maps.push(new);
    Ok(Some(info))
}

/// Reads all drives ahead while the user still looks at the list. Only when the fast way works, which takes a second or so.
#[tauri::command(async)]
fn map_ahead(state: State<Shared>) {
    std::thread::scope(|s| {
        for d in diskmap::drives() {
            let state = &state;
            s.spawn(move || {
                let gate = lock(&state.reading).entry(d.path.clone()).or_default().clone();
                let _alone = lock(&gate);
                if lock(&state.maps).iter().any(|m| m.drive == d.path && !m.saved) { return }
                // From the last time, brought up to date. That is quicker than reading everything, and works without admin rights too.
                let caught_up = { let maps = lock(&state.maps); maps.iter().rfind(|m| m.drive == d.path).map(|m| m.map.clone()) }.and_then(|m| m.refresh());
                let Some(map) = caught_up.or_else(|| diskmap::Map::read_table(Path::new(&d.path), &diskmap::Progress::default())) else { return };
                let token = state.scans.fetch_add(1, Ordering::SeqCst) + 1;
                let new = Loaded { token, drive: d.path, at: std::time::SystemTime::now(), saved: false, map: Arc::new(map) };
                new.write();
                // A saved one stays until then, because the user may be looking at it.
                lock(&state.maps).push(new);
            });
        }
    });
}

#[tauri::command]
fn map_progress(state: State<Shared>) -> (u64, u64) {
    let p = lock(&state.mapping).clone();
    (p.files.load(Ordering::Relaxed), p.bytes.load(Ordering::Relaxed))
}

#[tauri::command]
fn map_cancel(state: State<Shared>) {
    lock(&state.mapping).cancel.store(true, Ordering::Relaxed);
}

#[tauri::command(async)]
/// `disk`: by the room it takes on the disk instead of the size of the files.
fn map_view(state: State<Shared>, token: u64, id: u32, disk: bool) -> Res<diskmap::View> {
    lock(&state.maps).iter().find(|m| m.token == token).and_then(|m| m.map.view(id, disk)).ok_or_else(|| "This map is out of date. Read the drive again.".into())
}

#[tauri::command(async)]
fn map_find(state: State<Shared>, token: u64, text: String, filter: diskmap::Filter, disk: bool) -> Res<diskmap::Found> {
    let map = lock(&state.maps).iter().find(|m| m.token == token).map(|m| m.map.clone());
    map.map(|m| m.find(&text, &filter, disk)).ok_or_else(|| "This map is out of date. Read the drive again.".into())
}

#[tauri::command(async)]
fn map_chart(state: State<Shared>, token: u64, id: u32, width: f64, height: f64, disk: bool) -> Res<diskmap::Chart> {
    lock(&state.maps).iter().find(|m| m.token == token).map(|m| m.map.chart(id, width.min(8000.0), height.min(8000.0), disk)).ok_or_else(|| "This map is out of date. Read the drive again.".into())
}

fn map_path(state: &Shared, token: u64, id: u32) -> Res<PathBuf> {
    lock(&state.maps).iter().find(|m| m.token == token).filter(|m| !m.map.is_fixed(id)).and_then(|m| m.map.path(id)).ok_or_else(|| "This map is out of date. Read the drive again.".into())
}

#[tauri::command(async)]
fn map_trace(state: State<Shared>, token: u64, id: u32) -> Res<trace::Trace> {
    look_at(&state, &map_path(&state, token, id)?)
}

/// Several files and folders of the map at once.
#[tauri::command(async)]
fn scan_picked(window: WebviewWindow, state: State<Shared>, side: String, token: u64, ids: Vec<u32>) -> Res<scan::Scan> {
    let paths = ids.iter().map(|id| map_path(&state, token, *id)).collect::<Res<Vec<_>>>()?;
    let token = state.scans.fetch_add(1, Ordering::SeqCst) + 1;
    let env = Env::real();
    let mut result = trace::several(&env, &paths, &apps::load(&env));
    result.token = token;
    let app = App { id: "several".into(), name: format!("{} items", paths.len()), kind: Kind::Folder, ..Default::default() };
    keep(&state, slot(&window, &side), Current { token, app, items: result.items.clone(), apps: vec![], owners: vec![] });
    Ok(result)
}

#[tauri::command(async)]
fn map_show(state: State<Shared>, token: u64, id: u32) -> Res<()> {
    let p = map_path(&state, token, id)?;
    std::process::Command::new(win::explorer()).raw_arg(format!("/select,\"{}\"", p.display())).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn map_thumb(state: State<Shared>, token: u64, id: u32) -> Option<String> {
    win::thumbnail(&map_path(&state, token, id).ok()?)
}

/// Pictures, videos, sound and plain documents. Nothing that runs: CleanSweep has admin rights.
const SHOWS: &[&str] = &[
    "jpg", "jpeg", "jfif", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "heif", "avif", "ico", "mp4", "m4v", "mov", "mkv", "avi", "webm", "wmv", "mpg", "mpeg", "3gp",
    "mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma", "pdf", "txt", "md", "log", "csv", "srt",
];

/// Opens a file with the program Windows uses for it.
#[tauri::command(async)]
fn map_open(state: State<Shared>, token: u64, id: u32) -> Res<()> {
    let p = map_path(&state, token, id)?;
    if !p.is_file() { return Err(format!("{} is gone.", p.display())) }
    if !p.extension().is_some_and(|x| SHOWS.contains(&x.to_string_lossy().to_lowercase().as_str())) { return Err("CleanSweep only opens pictures, videos, sound and documents.".into()) }
    // By way of Explorer, so the player or viewer doesn't get admin rights too.
    std::process::Command::new(win::explorer()).raw_arg(format!("\"{}\"", p.display())).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn check_update(state: State<Shared>) -> Res<Option<update::Update>> {
    let found = update::check()?;
    *lock(&state.update) = found.clone();
    Ok(found)
}

#[tauri::command(async)]
fn install_update(app: tauri::AppHandle, state: State<Shared>) -> Res<()> {
    if state.busy.swap(true, Ordering::SeqCst) { return Err("Wait until the cleanup is done.".into()) }
    let _busy = Busy(&state.busy);
    let u = lock(&state.update).clone().ok_or("Check for updates first.")?;
    update::install(&u)?;
    app.exit(0);
    Ok(())
}

#[tauri::command(async)]
fn show_item(window: WebviewWindow, state: State<Shared>, scan: u64, id: usize) -> Res<()> {
    let (_, cur) = current(&state, &window, scan)?;
    let item = cur.items.iter().find(|i| i.id == id).ok_or("That item is gone.")?;
    if !matches!(item.kind, scan::Kind::Folder | scan::Kind::File) { return Err("Only files and folders can be shown.".into()) }
    std::process::Command::new(win::explorer()).raw_arg(format!("/select,\"{}\"", item.path)).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
fn open_backup(window: WebviewWindow, state: State<Shared>, side: String) -> Res<()> {
    let dir = lock(&state.backup).get(&slot(&window, &side)).cloned().ok_or("There is no backup from this cleanup.")?;
    std::process::Command::new(win::explorer()).arg(dir).spawn().map(|_| ()).map_err(|e| e.to_string())
}

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Shared::default())
        .invoke_handler(tauri::generate_handler![
            list_apps, show_app, app_icon, pick_folder, trace_folder, store_data, show_store_data, start_uninstall, uninstall_status, scan_leftovers, scan_programs, app_sizes, keep_item, scan_orphans, remove_items, show_item, open_backup,
            open_disk, map_locate, drives, map_ahead, find_anywhere, map_scan, map_progress, map_cancel, map_view, map_find, map_chart, map_trace, scan_picked, map_show, map_thumb, map_open, check_update, install_update
        ])
        .setup(|app| {
            update::clean_up();
            if let Some(w) = app.get_webview_window("main") { let _ = w.set_focus(); }
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("CleanSweep could not start");
}
