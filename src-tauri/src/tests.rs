//! Runs the whole scan and removal against a fake PC in a temp folder and a throwaway registry key.
use crate::apps::{self, UNINSTALL};
use crate::env::Env;
use crate::scan::Kind;
use crate::{kept, orphans, reg, remove, scan, trace, usage};
use std::fs;
use std::path::{Path, PathBuf};

struct FakePc { root: PathBuf, key: String, env: Env }

impl FakePc {
    fn new(name: &str) -> FakePc {
        let id = format!("{name}-{}", std::process::id());
        let root = std::env::temp_dir().join(format!("cleansweep-test-{id}"));
        let _ = fs::remove_dir_all(&root);
        let key = format!("HKCU\\Software\\CleanSweepTest-{id}");
        let d = |s: &str| { let p = root.join(s); fs::create_dir_all(&p).unwrap(); fs::canonicalize(&p).map(|p| PathBuf::from(p.to_str().unwrap().trim_start_matches("\\\\?\\"))).unwrap() };
        let env = Env {
            local: d("Local"), roaming: d("Roaming"), local_low: d("LocalLow"), program_data: d("ProgramData"), profile: d("Profile"),
            documents: d("Documents"), saved_games: d("Saved Games"), public_documents: d("PublicDocuments"), windows: d("Windows"),
            program_files: vec![d("Program Files")], common_files: vec![d("Program Files\\Common Files")], desktops: vec![d("Desktop")], start_menus: vec![d("Start")],
            keep: vec![], steam: Some(d("Steam")), software: vec![format!("{key}\\Software")], system: false,
        };
        reg::create(&format!("{key}\\Software"));
        FakePc { root, key, env }
    }

    fn file(&self, rel: &str) -> PathBuf {
        let p = self.root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, "x").unwrap();
        p
    }

    fn sw(&self, rel: &str) -> String { format!("{}\\Software\\{rel}", self.key) }

    fn install(&self, sub: &str, name: &str, publisher: &str, dir: &Path) {
        let k = reg::create(&self.sw(&format!("{UNINSTALL}\\{sub}")));
        k.set_value("DisplayName", &name).unwrap();
        k.set_value("Publisher", &publisher).unwrap();
        k.set_value("InstallLocation", &dir.to_str().unwrap()).unwrap();
        k.set_value("UninstallString", &"C:\\nope\\unins000.exe").unwrap();
    }
}

impl Drop for FakePc {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
        let _ = reg::delete_key(&self.key);
    }
}

fn find<'a>(s: &'a scan::Scan, end: &str) -> Option<&'a scan::Item> {
    s.items.iter().find(|i| i.path.ends_with(end))
}

#[test]
fn desktop_program_from_scan_to_removal() {
    let pc = FakePc::new("desktop");
    let dir = pc.root.join("Program Files\\Zorbex Studio");
    pc.file("Program Files\\Zorbex Studio\\ZorbexStudio.exe");
    pc.file("Local\\Quux Labs\\Zorbex Studio\\cache\\a.bin");
    pc.file("Roaming\\Zorbex Studio\\settings.json");
    pc.file("Roaming\\Zorbex Studio Pro\\settings.json");
    pc.file("Documents\\Zorbex Studio\\my work.txt");
    pc.file("Local\\Other Vendor\\Other App\\keep.txt");
    pc.install("Zorbex", "Zorbex Studio 4.2.1 (x64)", "Quux Labs Ltd", &dir);
    pc.install("Other", "Other App", "Other Vendor", &pc.root.join("Program Files\\Other App"));
    reg::create(&pc.sw("Quux Labs\\Zorbex Studio")).set_value("a", &"1").unwrap();
    let run = pc.sw("Microsoft\\Windows\\CurrentVersion\\Run");
    let k = reg::create(&run);
    k.set_value("Zorbex", &format!("\"{}\\ZorbexStudio.exe\" -tray", dir.display())).unwrap();
    k.set_value("Neighbour", &format!("\"{} Two\\x.exe\"", dir.display())).unwrap();

    let all = apps::load(&pc.env);
    let app = all.iter().find(|a| a.name.starts_with("Zorbex")).unwrap();
    let s = scan::scan(&pc.env, app, &all);
    assert!(s.still_installed);
    for p in ["Program Files\\Zorbex Studio", "Local\\Quux Labs\\Zorbex Studio", "Roaming\\Zorbex Studio", "Quux Labs\\Zorbex Studio", "Uninstall\\Zorbex"] {
        assert!(find(&s, p).is_some_and(|i| i.sure), "{p} missing: {:#?}", s.items);
    }
    let pro = find(&s, "Roaming\\Zorbex Studio Pro").unwrap();
    assert!(!pro.sure, "a longer name is only a maybe");
    let docs = find(&s, "Documents\\Zorbex Studio").unwrap();
    assert!(!docs.sure && docs.saves, "personal files start unticked");
    assert!(!s.items.iter().any(|i| i.path.contains("Other") || i.value.as_deref() == Some("Neighbour")), "{:#?}", s.items);

    let picked: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    let r = remove::remove(&pc.env, app, &all, &remove::find(&s.items, &picked), 0);
    assert!(r.failed.is_empty(), "{:#?}", r.failed);
    assert!(!dir.exists());
    assert!(!pc.env.local.join("Quux Labs").exists(), "the empty vendor folder goes too");
    assert!(pc.env.roaming.join("Zorbex Studio Pro").exists() && pc.env.documents.join("Zorbex Studio\\my work.txt").exists());
    assert!(pc.env.local.join("Other Vendor\\Other App\\keep.txt").exists());
    assert!(!reg::exists(&pc.sw("Quux Labs")) && !reg::has_value(&run, "Zorbex") && reg::has_value(&run, "Neighbour"));
    assert!(reg::exists(&pc.sw(&format!("{UNINSTALL}\\Other"))));
    let backup = PathBuf::from(r.backup.unwrap());
    assert!(fs::read_dir(&backup).unwrap().count() >= 2, "registry entries are backed up");
}

#[test]
fn steam_game_keeps_saves_apart() {
    let pc = FakePc::new("steam");
    fs::create_dir_all(pc.root.join("Steam\\steamapps\\common\\ACE COMBAT 8\\Game\\Binaries\\Win64")).unwrap();
    pc.file("Steam\\steamapps\\common\\ACE COMBAT 8\\Game\\Binaries\\Win64\\AceCombat8.exe");
    pc.file("Steam\\steamapps\\common\\ACE COMBAT 6\\game.exe");
    fs::write(pc.root.join("Steam\\steamapps\\appmanifest_2288340.acf"), "\"AppState\"{\"name\" \"ACE COMBAT 8: WINGS OF THEVE\" \"installdir\" \"ACE COMBAT 8\" \"SizeOnDisk\" \"5\"}").unwrap();
    pc.file("Steam\\userdata\\1\\2288340\\remotecache.vdf");
    pc.file("Steam\\userdata\\1\\22883401\\remotecache.vdf");
    let base = "Local\\BANDAI NAMCO Entertainment\\ACE COMBAT 8\\Saved";
    for f in ["Config\\Engine.ini", "Crashes\\a.dmp", "x.upipelinecache", "SaveGames\\Campaign.sav", "SaveGames\\steam_autocloud.vdf"] { pc.file(&format!("{base}\\{f}")); }
    fs::write(pc.root.join("Desktop\\ACE.url"), "[InternetShortcut]\r\nURL=steam://rungameid/2288340\r\n").unwrap();
    fs::write(pc.root.join("Desktop\\Else.url"), "[InternetShortcut]\r\nURL=steam://rungameid/22883401\r\n").unwrap();

    let all = apps::load(&pc.env);
    let mut app = all[0].clone();
    app.facts = apps::read_facts(app.dir.as_ref().unwrap());
    let s = scan::scan(&pc.env, &app, &all);
    let saves = find(&s, "Saved\\SaveGames").expect("saves listed on their own");
    assert!(saves.saves && !saves.sure);
    for p in ["Entertainment\\ACE COMBAT 8", "common\\ACE COMBAT 8", "userdata\\1\\2288340", "ACE.url"] {
        assert!(find(&s, p).is_some_and(|i| i.sure), "{p}: {:#?}", s.items);
    }
    assert!(!s.items.iter().any(|i| i.path.contains("ACE COMBAT 6") || i.path.contains("22883401") || i.path.contains("Else")));

    let picked: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    let r = remove::remove(&pc.env, &app, &all, &remove::find(&s.items, &picked), 0);
    assert!(r.failed.is_empty(), "{:#?}", r.failed);
    assert!(pc.root.join(base).join("SaveGames\\Campaign.sav").exists());
    assert!(!pc.root.join(base).join("Config").exists() && pc.root.join("Steam\\steamapps\\common\\ACE COMBAT 6\\game.exe").exists());
}

#[test]
fn a_folder_that_holds_another_program_is_refused() {
    let pc = FakePc::new("nested");
    pc.file("Program Files\\Suite\\Plugin\\p.exe");
    pc.install("Suite", "Suite", "V", &pc.root.join("Program Files\\Suite"));
    pc.install("Plugin", "Plugin Thing", "V", &pc.root.join("Program Files\\Suite\\Plugin"));
    let all = apps::load(&pc.env);
    let s = scan::scan(&pc.env, all.iter().find(|a| a.name == "Suite").unwrap(), &all);
    assert!(!s.items.iter().any(|i| i.kind == Kind::Folder), "{:#?}", s.items);
    assert!(s.notes[0].contains("Plugin Thing"));
}

#[test]
fn links_are_never_followed() {
    let pc = FakePc::new("links");
    let real = pc.file("Elsewhere\\precious.txt");
    fs::create_dir_all(pc.root.join("Local\\Zorbex")).unwrap();
    pc.install("Zorbex", "Zorbex", "Q", &pc.root.join("Program Files\\Zorbex"));
    for link in ["Roaming\\Zorbex", "Local\\Zorbex\\inner"] {
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(pc.root.join(link)).arg(real.parent().unwrap()).output().unwrap();
        assert!(ok.status.success());
    }
    let all = apps::load(&pc.env);
    let s = scan::scan(&pc.env, &all[0], &all);
    assert!(find(&s, "Roaming\\Zorbex").is_none());
    let ids: Vec<usize> = s.items.iter().map(|i| i.id).collect();
    remove::remove(&pc.env, &all[0], &all, &remove::find(&s.items, &ids), 0);
    assert!(!pc.root.join("Local\\Zorbex").exists() && real.exists());
}

#[test]
fn a_nested_program_survives_an_oddly_written_folder() {
    let pc = FakePc::new("odd");
    pc.file("Program Files\\Suite\\Plugin\\p.exe");
    pc.install("Suite", "Suite", "V", &pc.root.join("Program Files\\Suite"));
    pc.install("Plugin", "Plugin Thing", "V", Path::new(&format!("{}\\Program Files\\\\Suite\\Plugin", pc.root.display())));
    let all = apps::load(&pc.env);
    let s = scan::scan(&pc.env, all.iter().find(|a| a.name == "Suite").unwrap(), &all);
    assert!(!s.items.iter().any(|i| i.kind == Kind::Folder), "{:#?}", s.items);
}

#[test]
fn a_shared_folder_registered_as_its_own_is_not_ticked() {
    let pc = FakePc::new("shared");
    pc.file("Games\\Someone Else\\game.exe");
    pc.file("Stuff\\Someone Else\\game.exe");
    pc.install("A", "Zorbex Studio", "Q", &pc.root.join("Games"));
    pc.install("B", "Quuxer Deluxe", "Q", &pc.root.join("Stuff"));
    let all = apps::load(&pc.env);
    for app in &all {
        let s = scan::scan(&pc.env, app, &all);
        assert!(s.items.iter().filter(|i| i.kind == Kind::Folder).all(|i| !i.sure), "{:#?}", s.items);
    }
}

#[test]
fn a_locked_folder_keeps_the_program_in_the_list() {
    use std::os::windows::fs::OpenOptionsExt;
    let pc = FakePc::new("locked");
    let f = pc.file("Program Files\\Zorbex\\open.dat");
    pc.file("Program Files\\Zorbex\\other.dat");
    pc.install("Zorbex", "Zorbex", "Q", &pc.root.join("Program Files\\Zorbex"));
    let all = apps::load(&pc.env);
    let s = scan::scan(&pc.env, &all[0], &all);
    let ids: Vec<usize> = s.items.iter().map(|i| i.id).collect();
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(&f).unwrap();
    let r = remove::remove(&pc.env, &all[0], &all, &remove::find(&s.items, &ids), 0);
    assert_eq!(r.recycled_bytes, 0);
    assert!(f.exists() && reg::exists(&pc.sw(&format!("{UNINSTALL}\\Zorbex"))) && r.failed.len() == 2, "{r:#?}");
    drop(held);
    let r = remove::remove(&pc.env, &all[0], &all, &remove::find(&s.items, &ids), 0);
    assert!(r.failed.is_empty() && r.recycled_bytes == 2 && r.deleted_bytes == 0, "{r:#?}");
}

#[test]
fn registry_backups_restore_exactly() {
    use winreg::{RegValue, enums::*};
    let pc = FakePc::new("backup");
    pc.install("Zorbex", "Zorbex...", "Q", &pc.root.join("Program Files\\Zorbex"));
    let k = pc.sw("Values");
    let wide = |s: &str| s.encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<u8>>();
    let cases = [
        ("plain", REG_SZ, wide("C:\\a \"b\" \u{e9}\0")), ("lines", REG_SZ, wide("a\r\nb\0")), ("no end", REG_SZ, wide("abc")),
        ("", REG_SZ, wide("default\0")), ("exp", REG_EXPAND_SZ, wide("%TEMP%\0")), ("multi", REG_MULTI_SZ, wide("a\0b\0\0")), ("dw", REG_DWORD, vec![1, 2, 3, 4]),
        ("qw", REG_QWORD, vec![9; 8]), ("bin", REG_BINARY, vec![0, 255]), ("none", REG_NONE, vec![]), ("q\"u\\o", REG_SZ, wide("x\0")),
    ];
    let items: Vec<scan::Item> = cases.iter().enumerate().map(|(id, (n, t, b))| {
        reg::create(&k).set_raw_value(n, &RegValue { bytes: b.clone(), vtype: t.clone() }).unwrap();
        scan::Item { id, kind: Kind::RegValue, path: k.clone(), value: Some(n.to_string()), label: None, reason: String::new(), size: 0, sure: true, saves: false, empty: false, parts: None, tidy_to: None }
    }).collect();
    let all = apps::load(&pc.env);
    let r = remove::remove(&pc.env, &all[0], &all, &items.iter().collect::<Vec<_>>(), 0);
    assert!(r.failed.is_empty() && reg::values(&k).is_empty(), "{r:#?}");
    for f in fs::read_dir(r.backup.unwrap()).unwrap().flatten() {
        assert!(std::process::Command::new("reg.exe").arg("import").arg(f.path()).output().unwrap().status.success());
    }
    for (n, t, b) in cases {
        let v = reg::value(&k, n).unwrap();
        // Windows adds a missing end marker to broken text by itself.
        assert!(v.vtype == t && (v.bytes[..] == b[..] || t == REG_SZ && v.bytes.starts_with(&b) && v.bytes[b.len()..].iter().all(|x| *x == 0)), "{n}: {:?} {:?}", v.vtype, v.bytes);
    }
}

#[test]
fn personal_files_are_never_ticked() {
    let pc = FakePc::new("personal");
    // The program's own folder is already gone, only its parent is left.
    pc.file("Local\\Zorbex\\User Data\\Projects\\draft1\\clip.json");
    pc.file("Local\\Zorbex\\Cache\\a.bin");
    pc.file("Roaming\\Quux\\Zorbex\\Default\\Login Data");
    pc.file("Roaming\\Quux\\Zorbex\\GPUCache\\x");
    pc.file("Roaming\\Zorbex\\settings.xml");
    pc.file("Roaming\\Zorbex\\backup\\new 1@2026-12-13");
    pc.file("Documents\\Quux\\Zorbex\\save games\\1.dat");
    pc.install("Zorbex", "Zorbex", "Quux", &pc.root.join("Local\\Zorbex\\Apps"));
    let all = apps::load(&pc.env);
    let s = scan::scan(&pc.env, &all[0], &all);
    for p in ["Zorbex\\User Data", "Zorbex\\Default", "Zorbex\\backup", "Documents\\Quux\\Zorbex"] {
        assert!(find(&s, p).is_some_and(|i| i.saves && !i.sure), "{p}: {:#?}", s.items);
    }
    let ids: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    let r = remove::remove(&pc.env, &all[0], &all, &remove::find(&s.items, &ids), 0);
    assert!(r.failed.is_empty(), "{r:#?}");
    for p in ["Local\\Zorbex\\User Data\\Projects\\draft1\\clip.json", "Roaming\\Quux\\Zorbex\\Default\\Login Data", "Roaming\\Zorbex\\backup\\new 1@2026-12-13", "Documents\\Quux\\Zorbex\\save games\\1.dat"] {
        assert!(pc.root.join(p).exists(), "{p} was deleted");
    }
    for p in ["Local\\Zorbex\\Cache", "Roaming\\Quux\\Zorbex\\GPUCache", "Roaming\\Zorbex\\settings.xml"] { assert!(!pc.root.join(p).exists(), "{p} is still there") }
}

#[test]
fn a_guessed_vendor_folder_is_not_ticked() {
    let pc = FakePc::new("vendor");
    pc.file("ProgramData\\Quux\\Zorbex Tune\\a.dll");
    pc.file("ProgramData\\Quux\\unins000.exe");
    pc.install("Zorbex", "Quux Zorbex Tune", "Quux & Team", &pc.root.join("x"));
    let k = reg::create(&pc.sw(&format!("{UNINSTALL}\\Zorbex")));
    k.delete_value("InstallLocation").unwrap();
    k.set_value("UninstallString", &format!("\"{}\"", pc.root.join("ProgramData\\Quux\\unins000.exe").display())).unwrap();
    let all = apps::load(&pc.env);
    let s = scan::scan(&pc.env, &all[0], &all);
    assert!(s.items.iter().all(|i| !i.sure || !i.path.ends_with("ProgramData\\Quux")), "{:#?}", s.items);
}

/// Look-only run over the real programs on this PC: cargo test --lib real_programs -- --ignored --nocapture
/// Set CLEANSWEEP_DRY_RUN to a file for the full list.
#[test]
#[ignore]
fn real_programs_dry_run() {
    let env = Env::real();
    let all = apps::load(&env);
    let next = std::sync::atomic::AtomicUsize::new(0);
    let parts = std::sync::Mutex::new(std::collections::BTreeMap::new());
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let n = next.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                let Some(app) = all.get(n) else { break };
                let mut text = String::new();
                let mut app = app.clone();
                let t = std::time::Instant::now();
                app.facts = app.dir.as_deref().map(apps::read_facts).unwrap_or_default();
                let s = scan::scan(&env, &app, &all);
                text += &format!("\n## {} [{} ms] uninstall={:?}\n", app.name, t.elapsed().as_millis(), apps::uninstall_command(&app));
                for i in &s.items { text += &format!("{} {:?} {} {} ({}, {} MB)\n", if i.sure { "[x]" } else if i.saves { "[p]" } else { "[ ]" }, i.kind, i.path, i.value.as_deref().unwrap_or(""), i.reason, i.size >> 20) }
                parts.lock().unwrap().insert(n, text);
            });
        }
    });
    let out: String = parts.into_inner().unwrap().into_values().collect();
    if let Some(f) = std::env::var_os("CLEANSWEEP_DRY_RUN") { fs::write(f, out).unwrap() }
}

#[test]
fn a_folder_of_files_leads_to_its_program() {
    let pc = FakePc::new("trace");
    pc.file("Program Files\\Zorbex\\bin\\zorbex.exe");
    pc.file("Program Files\\Viewer\\viewer.exe");
    pc.install("Zorbex", "Zorbex 10.0", "Q", &pc.root.join("Program Files\\Zorbex"));
    pc.install("Viewer", "Viewer", "V", &pc.root.join("Program Files\\Viewer"));
    pc.file("MyStuff\\thing\\a.zorbex_pro");
    pc.file("MyStuff\\thing\\b.qqq");
    pc.file("MyStuff\\projects\\notes.txt");
    // Same name as the folder, but nothing to do with it.
    pc.file("Roaming\\MyStuff\\x.txt");
    reg::create(&pc.sw("Classes\\.qqq")).set_value("", &"QqqFile").unwrap();
    reg::create(&pc.sw("Classes\\QqqFile\\shell\\open\\command")).set_value("", &format!("\"{}\" \"%1\"", pc.root.join("Program Files\\Viewer\\viewer.exe").display())).unwrap();
    let all = apps::load(&pc.env);
    let dir = pc.root.join("MyStuff");
    let t = trace::trace(&pc.env, &dir, &all).unwrap();
    let why: Vec<(String, String)> = t.links.iter().map(|l| (l.app.name.clone(), l.why.clone())).collect();
    assert_eq!(why[0], ("Zorbex 10.0".into(), "Its .zorbex_pro files belong to it".into()));
    assert_eq!(why[1], ("Viewer".into(), "Opens its .qqq files".into()));
    let app = t.app.unwrap();
    assert_eq!(app.programs_inside, 0);

    // Both together: the program's leftovers and the folder.
    let zorbex = &t.links[0].app;
    let s = scan::scan_both(&pc.env, zorbex, &app, &all);
    let picked = find(&s, "MyStuff").unwrap();
    assert!(picked.sure && picked.reason.starts_with("The folder you picked"), "{picked:#?}");
    assert!(s.items.iter().any(|i| i.path.ends_with("MyStuff\\projects") && i.saves && !i.sure), "own projects start unticked");
    assert!(find(&s, "Roaming\\MyStuff").is_none_or(|i| !i.sure), "an equal name proves nothing for a folder of files");
    assert!(find(&s, "Program Files\\Zorbex").is_some_and(|i| i.sure));
    assert!(s.items.iter().enumerate().all(|(n, i)| n == i.id));
    let ids: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    let r = remove::remove(&pc.env, zorbex, &all, &remove::find(&s.items, &ids), 0);
    assert!(r.failed.is_empty() && !dir.join("thing").exists() && dir.join("projects\\notes.txt").exists() && pc.env.roaming.join("MyStuff").exists() && pc.root.join("Program Files\\Viewer\\viewer.exe").exists(), "{r:#?}");
}

#[test]
fn part_of_a_program_leads_to_the_whole() {
    let pc = FakePc::new("part");
    pc.file("Program Files\\Zorbex\\bin\\zorbex.exe");
    pc.install("Zorbex", "Zorbex", "Q", &pc.root.join("Program Files\\Zorbex"));
    pc.file("Stuff\\Portable Quuxer\\quuxer.exe");
    pc.file("Stuff\\Portable Quuxer\\data\\deep\\a.dat");
    let all = apps::load(&pc.env);
    let t = trace::trace(&pc.env, &pc.root.join("Program Files\\Zorbex\\bin"), &all).unwrap();
    assert!(t.app.is_none() && t.blocked.unwrap().contains("belongs to Zorbex") && t.links[0].relation == trace::Relation::Part);
    let t = trace::trace(&pc.env, &pc.root.join("Program Files"), &all).unwrap();
    assert!(t.app.is_none() && t.links.iter().any(|l| l.why == "Installed inside this folder"), "{t:#?}");
    let t = trace::trace(&pc.env, &pc.root.join("Stuff\\Portable Quuxer\\data\\deep"), &all).unwrap();
    assert!(t.app.is_some() && t.links[0].app.name == "Portable Quuxer", "{t:#?}");
    // A program that only registered its uninstaller still counts as installed here.
    pc.file("Stuff\\Guessed\\uninst.exe");
    pc.install("Guessed", "Guessed Tool", "Q", Path::new(""));
    reg::create(&pc.sw(&format!("{UNINSTALL}\\Guessed"))).set_value("UninstallString", &format!("\"{}\"", pc.root.join("Stuff\\Guessed\\uninst.exe").display())).unwrap();
    let all = apps::load(&pc.env);
    let t = trace::trace(&pc.env, &pc.root.join("Stuff\\Guessed"), &all).unwrap();
    assert!(t.app.is_some_and(|a| a.name == "Guessed Tool" && a.kind == apps::Kind::Desktop));
    // Two programs in one folder: neither may be broken by removing the folder.
    pc.install("Second", "Second Tool", "Q", &pc.root.join("Program Files\\Zorbex"));
    let all = apps::load(&pc.env);
    let t = trace::trace(&pc.env, &pc.root.join("Program Files\\Zorbex"), &all).unwrap();
    assert!(t.app.is_none() && t.links.iter().filter(|l| l.relation == trace::Relation::Here).count() == 2, "{t:#?}");
}

/// Look-only: cargo test --lib real_folders -- --ignored --nocapture, with the folders in CLEANSWEEP_FOLDERS separated by ;
#[test]
#[ignore]
fn real_folders_dry_run() {
    let env = Env::real();
    let t = std::time::Instant::now();
    let all = apps::load(&env);
    println!("list: {} programs in {} ms, hidden: {}", all.iter().filter(|a| !a.hidden).count(), t.elapsed().as_millis(), all.iter().filter(|a| a.hidden).map(|a| a.name.as_str()).collect::<Vec<_>>().join(" / "));
    for a in all.iter().filter(|a| a.kind == apps::Kind::Store) { println!("store | {} | {} | icon {}", a.name, a.publisher, crate::store::icon(a.family.as_ref().unwrap()).is_some()) }
    for f in std::env::var("CLEANSWEEP_FOLDERS").unwrap_or_default().split(';').filter(|f| !f.is_empty()) {
        let at = std::time::Instant::now();
        let Some(t) = trace::trace(&env, Path::new(f), &all) else { println!("\n## {f}: unreadable"); continue };
        println!("\n## {f} [{} ms] blocked={:?}", at.elapsed().as_millis(), t.blocked);
        for l in &t.links { println!("   -> {} ({})", l.app.name, l.why) }
        if let Some(mut a) = t.app {
            a.facts = apps::read_facts(Path::new(f));
            for i in scan::scan(&env, &a, &all).items { println!("   {} {:?} {} {} ({})", if i.sure { "[x]" } else { "[ ]" }, i.kind, i.path, i.value.unwrap_or_default(), i.reason) }
        }
    }
}

#[test]
fn deeper_registry_places_are_cleaned() {
    let pc = FakePc::new("deep");
    let exe = pc.file("Program Files\\Zorbex\\zorbex.exe");
    let neighbour = pc.file("Program Files\\Zorbex Two\\two.exe");
    pc.install("Zorbex", "Zorbex", "Q", &pc.root.join("Program Files\\Zorbex"));
    pc.install("Two", "Zorbex Two", "Q", &pc.root.join("Program Files\\Zorbex Two"));
    let (id, other) = ("{6D809377-6AF0-444B-8957-A3773F022001}", "{6D809377-6AF0-444B-8957-A3773F022002}");
    let set = |k: &str, v: &str| reg::create(&pc.sw(k)).set_value("", &v).unwrap();
    let (cmd, other_cmd) = (format!("\"{}\" \"%1\"", exe.display()), format!("\"{}\" \"%1\"", neighbour.display()));
    set(&format!("Classes\\CLSID\\{id}\\InprocServer32"), exe.to_str().unwrap());
    set(&format!("Classes\\CLSID\\{other}\\InprocServer32"), neighbour.to_str().unwrap());
    set("Classes\\Zorbex.doc\\shell\\open\\command", &cmd);
    set("Classes\\txtfile\\shell\\open\\command", &cmd);
    set("Classes\\Strange.doc\\shell\\open\\command", &cmd);
    set("Classes\\Two.doc\\shell\\open\\command", &other_cmd);
    set("Classes\\Applications\\zorbex.exe\\shell\\open\\command", &cmd);
    set("Classes\\Directory\\shell\\OpenZorbex\\command", &cmd);
    set("Classes\\Directory\\shell\\OpenTwo\\command", &other_cmd);
    set("Classes\\*\\shellex\\ContextMenuHandlers\\ZorbexMenu", id);
    set("Classes\\*\\shellex\\ContextMenuHandlers\\TwoMenu", other);
    reg::create(&pc.sw("Classes\\.zdoc\\OpenWithProgids")).set_value("Zorbex.doc", &"").unwrap();
    reg::create(&pc.sw("Zorbex\\Capabilities"));
    reg::create(&pc.sw("RegisteredApplications")).set_value("Zorbex App", &"Software\\Zorbex\\Capabilities").unwrap();
    reg::create(&pc.sw("Microsoft\\Tracing\\zorbex_RASAPI32"));
    reg::create(&pc.sw("Microsoft\\Tracing\\two_RASAPI32"));
    let rot: String = exe.to_str().unwrap().chars().map(|c| match c { 'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char, 'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char, c => c }).collect();
    let count = "Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist\\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\\Count";
    reg::create(&pc.sw(count)).set_value(&rot, &1u32).unwrap();

    let all = apps::load(&pc.env);
    let mut app = all.iter().find(|a| a.name == "Zorbex").unwrap().clone();
    app.facts = apps::read_facts(app.dir.as_ref().unwrap());
    let s = scan::scan(&pc.env, &app, &all);
    let gone = [
        format!("Classes\\CLSID\\{id}"), "Classes\\Zorbex.doc".into(), "Classes\\Applications\\zorbex.exe".into(), "Classes\\Directory\\shell\\OpenZorbex".into(),
        "Classes\\*\\shellex\\ContextMenuHandlers\\ZorbexMenu".into(), "Microsoft\\Tracing\\zorbex_RASAPI32".into(), "Zorbex".into(),
    ];
    for k in &gone { assert!(find(&s, &format!("Software\\{k}")).is_some_and(|i| i.sure), "{k}: {:#?}", s.items) }
    assert!(find(&s, "Classes\\txtfile").is_none(), "Windows' own file type");
    assert!(find(&s, "Classes\\Strange.doc").is_some_and(|i| !i.sure), "another name is only a maybe");
    assert!(!s.items.iter().any(|i| i.path.contains("Two") || i.path.contains(other) || i.path.contains("two_")), "{:#?}", s.items);
    let ids: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    let r = remove::remove(&pc.env, &app, &all, &remove::find(&s.items, &ids), 0);
    assert!(r.failed.is_empty(), "{r:#?}");
    for k in &gone { assert!(!reg::exists(&pc.sw(k)), "{k} is still there") }
    assert!(!reg::has_value(&pc.sw("RegisteredApplications"), "Zorbex App") && !reg::has_value(&pc.sw(count), &rot) && !reg::has_value(&pc.sw("Classes\\.zdoc\\OpenWithProgids"), "Zorbex.doc"));
    for k in ["Classes\\txtfile".into(), "Classes\\Two.doc".into(), format!("Classes\\CLSID\\{other}"), "Classes\\Directory\\shell\\OpenTwo".into(), "Classes\\*\\shellex\\ContextMenuHandlers\\TwoMenu".into()] { assert!(reg::exists(&pc.sw(&k)), "{k} was deleted") }
}

#[test]
fn old_leftovers_are_found_but_never_ticked() {
    let pc = FakePc::new("orphans");
    let old = |p: &str| {
        let f = pc.file(p);
        let t = std::time::SystemTime::now() - std::time::Duration::from_secs(200 * 86_400);
        fs::File::options().write(true).open(f).unwrap().set_modified(t).unwrap();
    };
    old("Local\\Vanished Game\\a.dat");
    old("Roaming\\Zorbex\\a.dat");
    old("Roaming\\Quux Labs\\Forgotten Tool\\a.dat");
    old("Roaming\\Quux Labs\\Zorbex\\a.dat");
    old("ProgramData\\Microsoft\\a.dat");
    old("Local\\Zorbex\\GPU things\\a.dat");
    old("Local\\Vanished Two\\saves\\slot");
    pc.file("Local\\Still Written To\\a.dat");
    pc.install("Zorbex", "Zorbex", "Quux Labs", &pc.root.join("Program Files\\Zorbex"));
    pc.file("Program Files\\Zorbex\\zorbex.exe");
    let gone = pc.root.join("Program Files\\Nothing Here");
    pc.install("Ghost", "Ghost Program", "Nobody", &gone);
    reg::create(&pc.sw(&format!("{UNINSTALL}\\Ghost"))).set_value("UninstallString", &format!("\"{}\\un.exe\"", gone.display())).unwrap();
    let k = reg::create(&pc.sw("Microsoft\\Windows\\CurrentVersion\\Run"));
    k.set_value("Dead", &format!("{}\\x.exe", gone.display())).unwrap();
    k.set_value("Unplugged", &"Q:\\somewhere\\x.exe").unwrap();
    let s = orphans::scan(&pc.env, &apps::load(&pc.env));
    for p in ["Local\\Vanished Game", "Quux Labs\\Forgotten Tool", "Uninstall\\Ghost"] { assert!(find(&s, p).is_some(), "{p}: {:#?}", s.items) }
    assert!(s.items.iter().any(|i| i.value.as_deref() == Some("Dead")) && !s.items.iter().any(|i| i.value.as_deref() == Some("Unplugged")));
    for p in ["Roaming\\Zorbex", "Quux Labs\\Zorbex", "ProgramData\\Microsoft", "Local\\Still Written To", "Uninstall\\Zorbex"] { assert!(find(&s, p).is_none(), "{p}: {:#?}", s.items) }
    assert!(s.items.iter().all(|i| !i.sure) && find(&s, "Vanished Two").unwrap().saves && find(&s, "GPU things").is_none());
}

/// Look-only: what the search for old leftovers would show on this PC.
#[test]
#[ignore]
fn real_orphans_dry_run() {
    let env = Env::real();
    let t = std::time::Instant::now();
    let s = orphans::scan(&env, &apps::load(&env));
    println!("{} items in {} ms", s.items.len(), t.elapsed().as_millis());
    for i in s.items { println!("{:?} | {} MB | {} {} | {}", i.kind, i.size >> 20, i.path, i.value.unwrap_or_default(), i.reason) }
}

#[test]
fn a_makers_name_is_not_one_programs_name() {
    let pc = FakePc::new("maker");
    pc.file("Program Files\\Zorbex\\zorbex.exe");
    pc.install("Zorbex", "Zorbex", "Quux Labs Ltd.", &pc.root.join("Program Files\\Zorbex"));
    pc.file("Program Files\\Quux Labs\\q.exe");
    pc.install("Quux", "Quux Labs", "Quux Labs Ltd.", &pc.root.join("Program Files\\Quux Labs"));
    pc.file("Roaming\\Quux Labs\\Zorbex\\settings.ini");
    reg::create(&pc.sw("Quux Labs\\Zorbex"));
    pc.file("Stuff\\Quux Labs\\tool.exe");
    let all = apps::load(&pc.env);
    let quux = all.iter().find(|a| a.name == "Quux Labs").unwrap();
    let picked = apps::from_folder(&pc.root.join("Stuff\\Quux Labs")).map(|mut a| { a.facts = apps::read_facts(a.dir.as_ref().unwrap()); a }).unwrap();
    for app in [quux, &picked] {
        let s = scan::scan(&pc.env, app, &all);
        assert!(!s.items.iter().any(|i| i.sure && (i.path.contains("Roaming") || i.path.ends_with("Software\\Quux Labs"))), "{:#?}", s.items);
    }
}

#[test]
fn a_picked_folder_never_takes_what_is_listed_unticked() {
    let pc = FakePc::new("both");
    pc.file("Program Files\\Zorbex\\zorbex.exe");
    pc.install("Zorbex", "Zorbex", "Quux Labs", &pc.root.join("Program Files\\Zorbex"));
    let mine = pc.file("Documents\\Quux Labs\\Zorbex\\my work.txt");
    pc.file("Documents\\Quux Labs\\tool.exe");
    pc.file("Documents\\Quux Labs\\saves\\1.dat");
    pc.file("Documents\\Quux Labs\\other.txt");
    let all = apps::load(&pc.env);
    // The first round only looks, the second one also removes.
    for with_exe in [false, true] {
        let mut folder = apps::from_folder(&pc.root.join("Documents\\Quux Labs")).unwrap();
        if with_exe { folder.facts = apps::read_facts(folder.dir.as_ref().unwrap()) }
        let s = scan::scan_both(&pc.env, &all[0], &folder, &all);
        assert!(find(&s, "Quux Labs\\Zorbex").is_some_and(|i| !i.sure && i.saves), "{:#?}", s.items);
        assert!(s.items.iter().any(|i| i.path.ends_with("Documents\\Quux Labs") && i.sure));
        assert!(find(&s, "Quux Labs\\saves").is_some_and(|i| !i.sure), "saves stay apart, with or without a program next to them");
        if !with_exe { continue }
        let ids: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
        remove::remove(&pc.env, &all[0], &all, &remove::find(&s.items, &ids), 0);
        assert!(mine.exists() && !pc.env.documents.join("Quux Labs\\other.txt").exists());
    }
}

#[test]
fn very_long_value_names_are_harmless() {
    let pc = FakePc::new("long");
    pc.install("Zorbex", "Zorbex", "Q", &pc.root.join("Program Files\\Zorbex"));
    let k = pc.sw("Microsoft\\Windows\\CurrentVersion\\Run");
    reg::create(&k).set_value("x".repeat(6000), &"y").unwrap();
    assert!(reg::values(&k).is_empty() && !reg::readable(&k));
    let all = apps::load(&pc.env);
    scan::scan(&pc.env, &all[0], &all);
    orphans::scan(&pc.env, &all);
}

#[test]
fn folders_that_something_points_to_are_not_old_leftovers() {
    let pc = FakePc::new("used");
    let old = |p: &str| {
        let f = pc.file(p);
        fs::File::options().write(true).open(&f).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(200 * 86_400)).unwrap();
        f
    };
    let dll = old("Program Files\\Mystery Part\\part.dll");
    reg::create(&pc.sw("Classes\\CLSID\\{6D809377-6AF0-444B-8957-A3773F022009}\\InprocServer32")).set_value("", &dll.to_str().unwrap()).unwrap();
    old("Local\\Vanished\\LCSaveFile1");
    old("LocalLow\\Vanished Too\\data");
    old("Local\\Hidden Thing\\a.dat");
    reg::create(&pc.sw(&format!("{UNINSTALL}\\Part"))).set_value("DisplayName", &"Hidden Thing").unwrap();
    reg::create(&pc.sw(&format!("{UNINSTALL}\\Part"))).set_value("SystemComponent", &1u32).unwrap();
    let all = apps::load(&pc.env);
    let s = orphans::scan(&pc.env, &all);
    assert!(find(&s, "Mystery Part").is_none(), "{:#?}", s.items);
    assert!(find(&s, "Local\\Vanished").unwrap().saves && find(&s, "Vanished Too").unwrap().saves);
    assert!(find(&s, "Hidden Thing").unwrap().reason.contains("hides it"));
    let items: Vec<&scan::Item> = s.items.iter().collect();
    assert_eq!(orphans::still_there(&pc.env, &all, &items).len(), items.len());
    pc.install("Vanished", "Vanished", "Q", &pc.root.join("Program Files\\Vanished"));
    assert!(!orphans::still_there(&pc.env, &apps::load(&pc.env), &items).contains(&find(&s, "Local\\Vanished").unwrap().id), "it was installed again meanwhile");
}

#[test]
fn a_program_deleted_by_hand_is_recognised_and_its_entry_can_go() {
    let pc = FakePc::new("byhand");
    let was = pc.root.join("Games\\Vanished Souls");
    pc.install("Vanished", "Vanished Souls", "", &was);
    reg::create(&pc.sw(&format!("{UNINSTALL}\\Vanished"))).set_value("UninstallString", &format!("\"{}\\unins000.exe\"", was.display())).unwrap();
    reg::create(&pc.sw(&format!("{UNINSTALL}\\Vanished"))).set_value("EstimatedSize", &5000u32).unwrap();
    pc.file("Program Files\\Zorbex\\zorbex.exe");
    pc.install("Zorbex", "Zorbex", "Q", &pc.root.join("Program Files\\Zorbex"));
    pc.install("Stick", "On A Stick", "Q", Path::new("Q:\\Tools\\Stick"));
    let all = apps::load(&pc.env);
    let get = |n: &str| all.iter().find(|a| a.name == n).unwrap();
    assert!(get("Zorbex").place == apps::Place::Here && get("On A Stick").place == apps::Place::Away);
    let app = get("Vanished Souls");
    assert!(app.place == apps::Place::Gone && app.size == 0 && !app.has_uninstaller && app.dir.as_deref() == Some(&*was));
    let s = scan::scan(&pc.env, app, &all);
    let ids: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    assert!(!ids.is_empty(), "{:#?}", s.items);
    remove::remove(&pc.env, app, &all, &remove::find(&s.items, &ids), 0);
    assert!(!apps::load(&pc.env).iter().any(|a| a.name == "Vanished Souls") && apps::load(&pc.env).len() == 2);
}

#[test]
fn several_picked_at_once_are_each_checked() {
    let pc = FakePc::new("several");
    let keep = pc.file("Program Files\\Zorbex\\zorbex.exe");
    pc.install("Zorbex", "Zorbex", "Q", &pc.root.join("Program Files\\Zorbex"));
    let textures = pc.file("Stuff\\Textures\\wall.png");
    let deep = pc.file("Stuff\\Textures\\more\\floor.png");
    let single = pc.file("Stuff\\PS3UPDAT.PUP");
    let other = pc.file("Stuff\\Not picked\\note.txt");
    let game = pc.file("Stuff\\Vanished Souls\\Vanished.exe");
    let save = pc.file("Stuff\\Vanished Souls\\Saves\\slot1.sav");
    let own = pc.file("Stuff\\Has One\\unins000.exe");
    let dir = |p: &Path| p.parent().unwrap().to_path_buf();
    let all = apps::load(&pc.env);
    let s = trace::several(&pc.env, &[dir(&deep), dir(&textures), single.clone(), dir(&game), dir(&keep), dir(&own), pc.root.join("Stuff\\Missing")], &all);
    let ticked: Vec<&str> = s.items.iter().filter(|i| i.sure).map(|i| i.path.as_str()).collect();
    for p in [&dir(&textures), &single, &dir(&game)] { assert!(ticked.iter().any(|t| Path::new(t) == p.as_path()), "{p:?} missing in {ticked:?}") }
    assert!(!s.items.iter().any(|i| Path::new(&i.path) == dir(&deep)), "a folder inside a picked one is not listed twice");
    assert!(!s.items.iter().any(|i| i.path.contains("Program Files") || i.path.contains("Has One")), "{:#?}", s.items);
    assert_eq!(s.notes.iter().filter(|n| n.starts_with("Left ")).count(), 3, "{:#?}", s.notes);
    assert!(s.items.iter().any(|i| i.saves && !i.sure), "saves are listed and stay unticked");
    let mut ids: Vec<usize> = s.items.iter().map(|i| i.id).collect();
    ids.dedup();
    assert_eq!(ids, (0..s.items.len()).collect::<Vec<_>>(), "every item has its own number");
    let app = apps::App { id: "several".into(), name: "6 items".into(), kind: apps::Kind::Folder, ..Default::default() };
    let sure: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    let r = remove::remove(&pc.env, &app, &all, &remove::find(&s.items, &sure), 0);
    assert!(r.failed.is_empty(), "{:?}", r.failed.iter().map(|f| &f.error).collect::<Vec<_>>());
    assert!(!textures.exists() && !single.exists() && !game.exists());
    assert!(keep.exists() && other.exists() && save.exists() && own.exists());
}

/// Look-only: how long several picked folders take. The folders are in CLEANSWEEP_FOLDERS, separated by ;
#[test]
#[ignore]
fn real_several_dry_run() {
    let env = Env::real();
    let all = apps::load(&env);
    let picked: Vec<_> = std::env::var("CLEANSWEEP_FOLDERS").unwrap_or_default().split(';').filter(|f| !f.is_empty()).map(Into::into).collect();
    for n in [1, picked.len()] {
        let t = std::time::Instant::now();
        let s = trace::several(&env, &picked[..n], &all);
        println!("{n} picked: {} ms, {} items ({} ticked), {} notes", t.elapsed().as_millis(), s.items.len(), s.items.iter().filter(|i| i.sure).count(), s.notes.len());
    }
}

#[test]
fn several_never_ticks_saves_or_installed_programs() {
    let pc = FakePc::new("severalsafe");
    let dir = |p: &Path| p.parent().unwrap().to_path_buf();
    // What is left of an old game: no program in it any more, only its saves and settings.
    let old_save = pc.file("Stuff\\Old Game\\Saves\\slot1.sav");
    let ini = pc.file("Stuff\\Old Game\\config.ini");
    let lone = pc.file("Stuff\\slot9.sav");
    // Installed, but its installer never wrote down where.
    let msi = pc.file("Tools\\Zorbex\\zorbex.exe");
    reg::create(&pc.sw(&format!("{UNINSTALL}\\{{6D809377-6AF0-444B-8957-A3773F022009}}"))).set_value("DisplayName", &"Zorbex").unwrap();
    reg::create(&pc.sw(&format!("{UNINSTALL}\\{{6D809377-6AF0-444B-8957-A3773F022009}}"))).set_value("UninstallString", &"MsiExec.exe /X{6D809377-6AF0-444B-8957-A3773F022009}").unwrap();
    let steam = pc.file("Lib2\\steamapps\\appmanifest_10.acf");
    // Both picks lead to the same cache folder.
    pc.file("G\\Vanished Souls\\Vanished.exe");
    let cache = pc.file("Roaming\\Vanished Souls\\cache\\big.bin");
    pc.file("Roaming\\Vanished Souls\\saves\\1.dat");
    let all = apps::load(&pc.env);
    assert!(all.iter().any(|a| a.name == "Zorbex"), "the installed program is listed");
    let picked = [dir(&ini), lone.clone(), dir(&msi), steam, pc.root.join("G\\Vanished Souls"), pc.env.roaming.join("Vanished Souls\\cache"), pc.root.join("odd.")];
    let s = trace::several(&pc.env, &picked, &all);
    let on = |p: &Path| s.items.iter().any(|i| i.sure && Path::new(&i.path) == p);
    assert!(on(&dir(&ini)) && !on(&dir(&old_save)) && !on(&lone), "{:#?}", s.items);
    assert!(s.items.iter().filter(|i| i.saves).all(|i| !i.sure) && s.items.iter().any(|i| i.saves && Path::new(&i.path) == lone));
    assert!(!s.items.iter().any(|i| i.path.contains("Tools") || i.path.contains("steamapps")), "{:#?}", s.items);
    for n in ["Zorbex", "Steam", "normal path"] { assert!(s.notes.iter().any(|x| x.starts_with("Left ") && x.contains(n)), "{n}: {:#?}", s.notes) }
    let holds = s.items.iter().filter(|i| i.sure && (guard_key(&i.path) == guard_key(&dir(&cache).to_string_lossy()) || i.parts.iter().flatten().any(|p| *p == dir(&cache)))).count();
    assert_eq!(holds, 1, "the shared folder counts once: {:#?}", s.items);
    let ids: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    let r = remove::remove(&pc.env, &apps::App { id: "several".into(), kind: apps::Kind::Folder, ..Default::default() }, &all, &remove::find(&s.items, &ids), 0);
    assert!(r.failed.is_empty() && r.deleted_bytes == 0, "deleted for good: {}", r.deleted_bytes);
    assert!(!ini.exists() && !cache.exists() && old_save.exists() && lone.exists() && msi.exists());
}

fn guard_key(p: &str) -> Option<String> {
    crate::guard::key(Path::new(p))
}

#[test]
fn a_picture_gets_its_thumbnail() {
    let pc = FakePc::new("thumb");
    let f = pc.file("Pictures\\red.png");
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, 64, 32);
    enc.set_color(png::ColorType::Rgb);
    enc.write_header().unwrap().write_image_data(&[200, 30, 30].repeat(64 * 32)).unwrap();
    fs::write(&f, bytes).unwrap();
    assert!(crate::win::thumbnail(&f).is_some_and(|t| t.starts_with("data:image/png;base64,")));
    assert!(crate::win::thumbnail(&pc.file("Pictures\\broken.mp4")).is_none());
}

#[test]
fn several_programs_share_one_list_but_keep_their_own_rules() {
    let pc = FakePc::new("programs");
    for n in ["Zorbex", "Quuxer"] {
        pc.file(&format!("Program Files\\{n}\\{n}.exe"));
        pc.file(&format!("Roaming\\{n}\\settings.ini"));
        pc.file(&format!("Local\\{n}\\Saves\\slot1.sav"));
        pc.install(n, n, "Q", &pc.root.join("Program Files").join(n));
    }
    // To Zorbex this is only a similar name, but it is the third program's own.
    pc.file("Roaming\\Zorbex Pro\\settings.ini");
    pc.file("Program Files\\Zorbex Pro\\pro.exe");
    pc.install("Pro", "Zorbex Pro", "Q", &pc.root.join("Program Files\\Zorbex Pro"));
    pc.file("Program Files\\Neighbour\\n.exe");
    pc.install("Neighbour", "Neighbour", "Q", &pc.root.join("Program Files\\Neighbour"));
    let all = apps::load(&pc.env);
    let pick = |names: &[&str]| -> Vec<apps::App> { names.iter().map(|n| all.iter().find(|a| a.name == *n).unwrap().clone()).collect() };

    let two = scan::scan_programs(&pc.env, &pick(&["Zorbex", "Quuxer"]), &all);
    assert!(!two.items.iter().any(|i| i.sure && i.path.contains("Zorbex Pro")), "a program that stays keeps its things: {:#?}", two.items);

    let picked = pick(&["Zorbex", "Zorbex Pro", "Quuxer"]);
    let s = scan::scan_programs(&pc.env, &picked, &all);
    assert!(s.owners.len() == s.items.len() && s.items.iter().enumerate().all(|(n, i)| n == i.id));
    for (p, owner) in [("Roaming\\Zorbex", 0), ("Roaming\\Zorbex Pro", 1), ("Program Files\\Zorbex Pro", 1), ("Roaming\\Quuxer", 2), ("Uninstall\\Quuxer", 2)] {
        let i = find(&s, p).unwrap_or_else(|| panic!("{p}: {:#?}", s.items));
        assert!(i.sure && s.owners[i.id] == owner, "{p}: {i:#?} of {}", s.owners[i.id]);
    }
    assert!(s.items.iter().filter(|i| i.saves).count() == 2 && s.items.iter().all(|i| !(i.saves && i.sure)), "saves stay unticked");
    assert!(!s.items.iter().any(|i| i.path.contains("Neighbour")));

    let ids: Vec<usize> = s.items.iter().filter(|i| i.sure).map(|i| i.id).collect();
    let r = remove::remove_each(&pc.env, &picked, &s.owners, &all, &remove::find(&s.items, &ids), 0);
    assert!(r.failed.is_empty() && r.removed.len() == ids.len() && r.deleted_bytes == 0, "{r:#?}");
    assert!(Path::new(r.backup.as_ref().unwrap()) == pc.env.backups());
    for n in ["Zorbex", "Quuxer"] {
        assert!(!pc.root.join("Program Files").join(n).exists() && !pc.env.roaming.join(n).exists());
        assert!(pc.env.local.join(n).join("Saves\\slot1.sav").exists());
    }
    assert!(pc.root.join("Program Files\\Neighbour\\n.exe").exists());
    assert_eq!(apps::load(&pc.env).len(), 1);
}

#[test]
fn epic_games_are_listed_once_and_without_their_add_ons() {
    let pc = FakePc::new("epic");
    let game = |file: &str, id: &str, main: &str, name: &str, dir: &str| {
        pc.file(&format!("Games\\{dir}\\game.exe"));
        let f = pc.file(&format!("ProgramData\\Epic\\EpicGamesLauncher\\Data\\Manifests\\{file}.item"));
        fs::write(&f, serde_json::json!({ "AppName": id, "MainGameAppName": main, "DisplayName": name, "InstallLocation": pc.root.join("Games").join(dir).to_str().unwrap().replace('\\', "/"), "LaunchExecutable": "game.exe", "InstallSize": 5000 }).to_string()).unwrap();
        f
    };
    let note = game("a", "Fern", "Fern", "Zorbex Saga", "ZorbexSaga");
    game("b", "FernDlc", "Fern", "Zorbex Saga Extra", "ZorbexSaga");
    game("c", "Moss", "", "Quuxer Racing", "QuuxerRacing");
    fs::write(pc.env.program_data.join("Epic\\EpicGamesLauncher\\Data\\Manifests\\broken.item"), "{").unwrap();
    pc.install("Quuxer", "Quuxer Racing", "Q", &pc.root.join("Games\\QuuxerRacing"));
    let all = apps::load(&pc.env);
    assert_eq!(all.iter().map(|a| (a.name.as_str(), a.kind)).collect::<Vec<_>>(), [("Quuxer Racing", apps::Kind::Epic), ("Zorbex Saga", apps::Kind::Epic)]);
    let saga = &all[1];
    assert!(saga.size == 5000 && !saga.has_uninstaller && apps::uninstall_command(saga).is_none(), "without the launcher there is nothing to open");
    assert!(apps::is_installed(saga) && !saga.installed.is_empty());
    reg::create(&pc.sw("Classes\\com.epicgames.launcher\\shell\\open\\command"));
    let with = apps::load(&pc.env);
    assert!(apps::uninstall_command(&with[1]).unwrap().1.contains("com.epicgames.launcher://"));

    let s = scan::scan(&pc.env, saga, &all);
    assert!(find(&s, "a.item").is_some_and(|i| i.sure) && find(&s, "Games\\ZorbexSaga").is_some_and(|i| i.sure) && !s.items.iter().any(|i| i.path.contains("Quuxer")), "{:#?}", s.items);
    fs::remove_file(note).unwrap();
    assert!(!apps::is_installed(saga));
}

#[test]
fn sizes_and_last_use_are_read() {
    let pc = FakePc::new("usage");
    let exe = pc.file("Program Files\\Zorbex\\zorbex.exe");
    let inner = pc.file("Program Files\\Zorbex\\Quuxer\\quuxer.exe");
    pc.file("Program Files\\Quiet\\quiet.exe");
    fs::write(&inner, [0; 700]).unwrap();
    for (n, d) in [("Zorbex", "Zorbex"), ("Quuxer", "Zorbex\\Quuxer"), ("Quiet", "Quiet")] { pc.install(n, n, "Q", &pc.root.join("Program Files").join(d)) }
    let count = reg::create(&pc.sw("Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist\\{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}\\Count"));
    let rot = |p: &Path| p.to_str().unwrap().chars().map(|c| match c { 'a'..='z' => ((c as u8 - b'a' + 13) % 26 + b'a') as char, 'A'..='Z' => ((c as u8 - b'A' + 13) % 26 + b'A') as char, c => c }).collect::<String>();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let note = |p: &Path, secs: u64| {
        let mut bytes = vec![0u8; 72];
        bytes[60..68].copy_from_slice(&((secs + 11_644_473_600) * 10_000_000).to_le_bytes());
        count.set_raw_value(rot(p), &winreg::RegValue { bytes: bytes.into(), vtype: winreg::enums::REG_BINARY }).unwrap();
    };
    let load = || { let mut l = apps::load(&pc.env); usage::last_opened(&pc.env, &mut l); l };
    note(&exe, 1_700_000_000);
    assert!(load().iter().all(|a| a.used.is_none()), "a history that Windows stopped writing says nothing");
    note(&inner, now - 86_400);
    let all = load();
    let get = |n: &str| all.iter().find(|a| a.name == n).unwrap();
    assert_eq!((get("Zorbex").used, get("Quuxer").used, get("Quiet").used), (Some(1_700_000_000), Some(now - 86_400), None));
    // A newer start that only Prefetch knows about.
    fs::File::options().write(true).open(pc.file("Windows\\Prefetch\\QUIET.EXE-1A2B3C4D.pf")).unwrap().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_760_000_000)).unwrap();
    assert_eq!(load().iter().find(|a| a.name == "Quiet").unwrap().used, Some(1_760_000_000));
    assert_eq!(usage::real_size(&pc.env, get("Quuxer"), &all), Some(700));
    assert_eq!(usage::real_size(&pc.env, get("Zorbex"), &all), None, "it holds another program, so its folder says too little");
    assert_eq!(usage::real_size(&pc.env, get("Quiet"), &all), Some(1));
}

#[test]
fn hidden_old_leftovers_are_remembered() {
    let pc = FakePc::new("kept");
    for p in ["Local\\Vanished Game\\a.dat", "Local\\Forgotten Tool\\a.dat"] {
        fs::File::options().write(true).open(pc.file(p)).unwrap().set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(200 * 86_400)).unwrap();
    }
    let s = orphans::scan(&pc.env, &[]);
    let game = find(&s, "Vanished Game").unwrap();
    assert!(kept::among(&pc.env, &s.items).is_empty());
    kept::set(&pc.env, game, true).unwrap();
    let again = orphans::scan(&pc.env, &[]);
    assert_eq!(kept::among(&pc.env, &again.items), [find(&again, "Vanished Game").unwrap().id]);
    kept::set(&pc.env, game, false).unwrap();
    assert!(kept::among(&pc.env, &again.items).is_empty());
}

/// Look-only: sizes, dates and last use of the programs on this PC.
#[test]
#[ignore]
fn real_usage_dry_run() {
    let env = Env::real();
    let t = std::time::Instant::now();
    let mut all = apps::load(&env);
    usage::last_opened(&env, &mut all);
    println!("list in {} ms", t.elapsed().as_millis());
    let t = std::time::Instant::now();
    for a in all.iter().filter(|a| !a.hidden) {
        println!("{:?} | {} | installed {} | opened {} | said {} MB, folder {:?} MB", a.kind, a.name, a.installed, a.used.map(usage::day).unwrap_or_default(), a.size >> 20, usage::real_size(&env, a, &all).map(|n| n >> 20));
    }
    println!("sizes in {} ms", t.elapsed().as_millis());
}

/// The path of a file as Windows Installer writes it down for each part of a program.
fn installer_part(pc: &FakePc, part: &str, products: &[(&str, &str)]) {
    let k = reg::create(&pc.sw(&format!("Microsoft\\Windows\\CurrentVersion\\Installer\\UserData\\S-1-5-18\\Components\\{part}")));
    for (id, path) in products { k.set_value(apps::packed(id).unwrap(), path).unwrap(); }
}

#[test]
fn windows_installers_list_finds_files_with_other_names() {
    const ID: &str = "{6D809377-6AF0-444B-8957-A3773F022011}";
    const OTHER: &str = "{6D809377-6AF0-444B-8957-A3773F022012}";
    let pc = FakePc::new("msi");
    let dir = pc.root.join("Program Files\\Zorbex");
    pc.file("Program Files\\Zorbex\\zorbex.exe");
    pc.install(ID, "Zorbex", "Quux Labs", &dir);
    let k = reg::create(&pc.sw(&format!("{UNINSTALL}\\{ID}")));
    k.set_value("UninstallString", &format!("MsiExec.exe /I{ID}")).unwrap();
    let odd = pc.file("Roaming\\qx\\helper.dat");
    let shared = pc.file("Roaming\\qx\\both.dat");
    let common = pc.file("Program Files\\Common Files\\qx\\part.dll");
    let mine = pc.file("Documents\\sample.zbx");
    let counted = pc.file("Roaming\\qx\\counted.dll");
    reg::create(&pc.sw("Qx Things\\Zb")).set_value("a", &"1").unwrap();
    for (n, p) in [&odd, &common, &mine].iter().enumerate() { installer_part(&pc, &format!("A{n}"), &[(ID, p.to_str().unwrap())]) }
    installer_part(&pc, "B", &[(ID, shared.to_str().unwrap()), (OTHER, shared.to_str().unwrap())]);
    installer_part(&pc, "C", &[(ID, &counted.to_str().unwrap().replacen(':', "?", 1))]);
    let all = apps::load(&pc.env);
    let mut app = all.iter().find(|a| a.name == "Zorbex").unwrap().clone();
    apps::learn(&pc.env, &mut app);
    let s = scan::scan(&pc.env, &app, &all);
    let ticked = |p: &Path| s.items.iter().find(|i| Path::new(&i.path) == p).map(|i| i.sure);
    assert_eq!(ticked(&odd), Some(true), "{:#?}", s.items);
    assert_eq!(ticked(&common), Some(false), "a shared folder is only a maybe");
    assert_eq!(ticked(&mine), Some(false), "something in Documents is never ticked");
    assert_eq!((ticked(&shared), ticked(&counted)), (None, None), "other programs use these too");

    // Many files: a folder stands for them, ticked only when Windows lists all that is in it.
    for (f, extra) in [("Whole", false), ("Nearly", true), ("Mixed", true)] {
        for n in 0..8 { let p = pc.file(&format!("Local\\Qx{f}\\in\\{n}.dat")); installer_part(&pc, &format!("{f}{n}"), &[(ID, p.to_str().unwrap())]) }
        if extra { pc.file(&format!("Local\\Qx{f}\\mine.txt")); }
    }
    for n in 0..20 { pc.file(&format!("Local\\QxMixed\\others\\{n}.txt")); }
    app.facts = Default::default();
    apps::learn(&pc.env, &mut app);
    let s = scan::scan(&pc.env, &app, &all);
    assert!(find(&s, "\\QxWhole").is_some_and(|i| i.sure) && find(&s, "\\QxNearly").is_some_and(|i| !i.sure), "{:#?}", s.items);
    assert!(find(&s, "\\QxMixed").is_none() && find(&s, "\\QxMixed\\in").is_some_and(|i| i.sure) && !s.items.iter().any(|i| i.path.ends_with("0.dat")), "{:#?}", s.items);
}

#[test]
fn what_was_there_before_uninstalling_is_not_forgotten() {
    let pc = FakePc::new("before");
    let dir = pc.root.join("Program Files\\Zorbex");
    pc.file("Program Files\\Zorbex\\zorbex.exe");
    pc.install("Zorbex", "Zorbex", "Quux Labs", &dir);
    pc.file("Roaming\\Zorbex\\settings.ini");
    let save = pc.file("Local\\Odd Name\\saves\\1.sav");
    let gone = pc.file("Local\\Gone\\x.txt");
    let other = pc.file("Program Files\\Neighbour\\n.exe");
    let mut all = apps::load(&pc.env);
    let mut app = all.iter().find(|a| a.name == "Zorbex").unwrap().clone();
    apps::learn(&pc.env, &mut app);
    let mut before = scan::scan(&pc.env, &app, &all).items;
    let like = before.iter().find(|i| i.path.ends_with("Roaming\\Zorbex")).unwrap().clone();
    for p in [save.parent().unwrap().parent().unwrap(), gone.parent().unwrap(), other.parent().unwrap()] { before.push(scan::Item { path: p.to_string_lossy().into_owned(), ..like.clone() }) }
    app.facts.before = before;
    fs::remove_dir_all(&dir).unwrap();
    fs::remove_dir_all(gone.parent().unwrap()).unwrap();
    // Since then someone installed a program in one of these folders.
    pc.install("N", "Neighbour", "Else", other.parent().unwrap());
    all = apps::load(&pc.env);
    let s = scan::scan(&pc.env, &app, &all);
    assert!(find(&s, "Roaming\\Zorbex").is_some_and(|i| i.sure));
    assert!(s.items.iter().filter(|i| i.path.contains("Odd Name")).all(|i| !i.sure) && s.items.iter().any(|i| i.path.contains("Odd Name") && i.saves), "{:#?}", s.items);
    assert!(!s.items.iter().any(|i| i.path.contains("Gone") || i.path.contains("Neighbour") || i.path.ends_with("Program Files\\Zorbex")), "{:#?}", s.items);
}

#[test]
fn folders_elsewhere_are_found_but_never_ticked() {
    let pc = FakePc::new("elsewhere");
    let dir = pc.root.join("Program Files\\Zorbex Studio");
    pc.file("Program Files\\Zorbex Studio\\zorbex.exe");
    pc.install("Zorbex", "Zorbex Studio", "Quux Labs", &dir);
    pc.file("Old stuff\\Zorbex Studio\\data.bin");
    pc.file("Old stuff\\Zorbex Studio 2\\data.bin");
    pc.file("Code\\node_modules\\zorbex-studio\\index.js");
    pc.file("Tools\\Zorbex Studio\\tool.exe");
    pc.file("Tools\\Zorbex Studio\\Inner\\inner.exe");
    pc.install("Tool", "Some Tool", "Else", &pc.root.join("Tools\\Zorbex Studio\\Inner"));
    let all = apps::load(&pc.env);
    let mut app = all.iter().find(|a| a.name == "Zorbex Studio").unwrap().clone();
    apps::learn(&pc.env, &mut app);
    let map = std::sync::Arc::new(crate::diskmap::Map::build(&fs::canonicalize(&pc.root).map(|p| PathBuf::from(p.to_str().unwrap().trim_start_matches("\\\\?\\"))).unwrap(), &Default::default()).unwrap());
    app.facts.elsewhere = scan::elsewhere(&pc.env, &app, &all, &[map]);
    assert_eq!(app.facts.elsewhere.len(), 1, "{:?}", app.facts.elsewhere);
    let s = scan::scan(&pc.env, &app, &all);
    assert!(find(&s, "Old stuff\\Zorbex Studio").is_some_and(|i| !i.sure), "{:#?}", s.items);
}

#[test]
fn a_real_signature_is_read() {
    let edge = PathBuf::from("C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe");
    if edge.exists() { assert!(crate::sign::signer(&edge).is_some_and(|s| s.starts_with("Microsoft"))) }
    assert!(crate::sign::signer(Path::new("C:\\nothing.exe")).is_none());
}

/// What the clues beyond names change, for every program on this PC. Only looks. Lines with "now [x]" need reading.
#[test]
#[ignore]
fn real_clues_dry_run() {
    let env = Env::real();
    let all = apps::load(&env);
    let maps: Vec<_> = std::thread::scope(|s| crate::diskmap::drives().into_iter().map(|d| s.spawn(move || crate::diskmap::Map::build(Path::new(&d.path), &Default::default()))).collect::<Vec<_>>().into_iter().filter_map(|j| j.join().unwrap()).map(std::sync::Arc::new).collect());
    let next = std::sync::atomic::AtomicUsize::new(0);
    let out = std::sync::Mutex::new((String::new(), Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| loop {
                let Some(app) = all.get(next.fetch_add(1, std::sync::atomic::Ordering::SeqCst)) else { break };
                if app.hidden || std::env::var("CLEANSWEEP_ONLY").is_ok_and(|o| !o.split(';').any(|n| app.name.contains(n))) { continue }
                let (mut old, mut new) = (app.clone(), app.clone());
                let t = std::time::Instant::now();
                old.facts = app.dir.as_deref().map(apps::read_facts).unwrap_or_default();
                old.facts.signers.clear();
                let before = scan::scan(&env, &old, &all).items;
                let first = t.elapsed();
                let t = std::time::Instant::now();
                apps::learn(&env, &mut new);
                let learned = t.elapsed();
                new.facts.elsewhere = scan::elsewhere(&env, &new, &all, &maps);
                let after = scan::scan(&env, &new, &all).items;
                let second = t.elapsed();
                let state = |l: &[scan::Item], i: &scan::Item| l.iter().find(|o| o.kind == i.kind && o.path == i.path && o.value == i.value).map_or("not listed", |o| if o.sure { "[x]" } else { "[ ]" });
                let mut text = String::new();
                for i in after.iter().chain(before.iter().filter(|i| state(&after, i) == "not listed")) {
                    let (a, b) = (state(&before, i), state(&after, i));
                    if a != b { text += &format!("   was {a}, now {b}: {:?} {} ({})\n", i.kind, i.path, i.reason) }
                }
                let mut o = out.lock().unwrap();
                if !text.is_empty() { o.0 += &format!("## {} | listed by Windows Installer: {} | signed by {:?}\n{text}", new.name, new.facts.listed.len(), new.facts.signers) }
                o.1.push((second.as_millis(), first.as_millis(), learned.as_millis(), new.name.clone()));
            });
        }
    });
    let (text, mut times) = out.into_inner().unwrap();
    times.sort();
    let mid = |f: fn(&(u128, u128, u128, String)) -> u128| { let mut v: Vec<u128> = times.iter().map(f).collect(); v.sort(); v[v.len() / 2] };
    println!("{text}\n{} programs. In the middle: {} ms before, {} ms now, {} ms of that for the clues. Slowest now: {:?}", times.len(), mid(|t| t.1), mid(|t| t.0), mid(|t| t.2), times.iter().rev().take(4).collect::<Vec<_>>());
}

#[test]
fn empty_folders_are_cleaned_up_too() {
    let pc = FakePc::new("empty");
    let dir = |p: &str| { fs::create_dir_all(pc.root.join(p)).unwrap(); pc.root.join(p) };
    pc.file("Program Files\\Zorbex\\zorbex.exe");
    pc.install("Zorbex", "Zorbex", "Quux Labs", &pc.root.join("Program Files\\Zorbex"));
    dir("Documents\\Zorbex\\Presets\\Mine");
    pc.file("Roaming\\Zorbex\\settings.ini");
    dir("Roaming\\Zorbex\\Saves");
    // Of a program that is gone, of someone's own, and of one that is still there.
    dir("Documents\\VanishedTune");
    dir("Documents\\Quux Labs\\Forgotten Synth");
    pc.file("Documents\\Quux Labs\\notes.txt");
    pc.file("Documents\\Homework\\essay.txt");
    // Part of a program without an installer, and the folder of a maker with something installed.
    pc.file("Documents\\Emulator\\bios.bin");
    dir("Documents\\Emulator\\covers");
    dir("Roaming\\Quux Labs");
    dir("Start\\Dead Menu");
    let all = apps::load(&pc.env);
    let app = all.iter().find(|a| a.name == "Zorbex").unwrap();
    let s = scan::scan(&pc.env, app, &all);
    let docs = find(&s, "Documents\\Zorbex").unwrap();
    assert!(docs.sure && docs.empty && !docs.saves, "{:#?}", s.items);
    assert!(find(&s, "Roaming\\Zorbex").is_some_and(|i| i.sure && !i.empty && i.parts.is_none()), "an empty Saves is nothing to keep: {:#?}", s.items);

    let o = orphans::scan(&pc.env, &all);
    for p in ["Documents\\VanishedTune", "Quux Labs\\Forgotten Synth", "Start\\Dead Menu"] { assert!(find(&o, p).is_some_and(|i| i.empty && !i.sure), "{p}: {:#?}", o.items) }
    for p in ["Documents\\Zorbex", "Documents\\Quux Labs", "Roaming\\Quux Labs", "covers", "Homework", "Documents\\My Games"] { assert!(find(&o, p).is_none(), "{p}: {:#?}", o.items) }

    // Something was put into one of them after the search.
    let late = pc.file("Documents\\VanishedTune\\new.txt");
    let ids: Vec<usize> = o.items.iter().filter(|i| i.empty).map(|i| i.id).collect();
    let r = remove::remove(&pc.env, &Default::default(), &all, &remove::find(&o.items, &ids), 0);
    assert!(late.exists() && r.failed.len() == 1 && !pc.root.join("Documents\\Quux Labs\\Forgotten Synth").exists(), "{r:#?}");
}
