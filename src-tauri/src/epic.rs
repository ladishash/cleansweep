//! Games from the Epic Games Launcher. It keeps one small JSON file per installed game.
use crate::apps::{App, Kind};
use crate::env::Env;
use crate::guard;
use crate::reg;
use std::path::PathBuf;

/// Opens the launcher at the user's games. There is no documented link that uninstalls one, so the user does that there.
pub const LIBRARY: &str = "com.epicgames.launcher://store/library";

/// Is the launcher there to open such links?
pub fn has_launcher(env: &Env) -> bool {
    env.software.iter().any(|r| reg::exists(&format!("{r}\\Classes\\com.epicgames.launcher\\shell\\open\\command")))
}

pub fn games(env: &Env) -> Vec<App> {
    let launcher = has_launcher(env);
    let mut out: Vec<App> = Vec::new();
    for file in std::fs::read_dir(env.program_data.join("Epic\\EpicGamesLauncher\\Data\\Manifests")).into_iter().flatten().flatten().map(|e| e.path()) {
        if !file.extension().is_some_and(|x| x.eq_ignore_ascii_case("item")) { continue }
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        let Ok(j) = serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')) else { continue };
        let get = |n: &str| j[n].as_str().unwrap_or_default().trim().to_string();
        let (id, name, main) = (get("AppName"), get("DisplayName"), get("MainGameAppName"));
        // Add-ons lie in the folder of their game and go along with it.
        if id.is_empty() || name.is_empty() || (!main.is_empty() && main != id) { continue }
        let dir = PathBuf::from(get("InstallLocation").replace('/', "\\"));
        let Some(k) = guard::key(&dir).filter(|k| k.contains('\\')) else { continue };
        if out.iter().any(|a| a.dir.as_deref().and_then(guard::key).as_ref() == Some(&k)) { continue }
        let exe = get("LaunchExecutable").replace('/', "\\");
        out.push(App {
            id: format!("epic:{id}"), name, version: get("AppVersionString"), size: j["InstallSize"].as_u64().unwrap_or(0), kind: Kind::Epic,
            icon: (!exe.is_empty()).then(|| dir.join(exe).to_string_lossy().into_owned()),
            dir: Some(dir), manifest: Some(file), has_uninstaller: launcher, ..Default::default()
        });
    }
    out
}

/// Some games also register themselves with Windows. Then that entry becomes the Epic game, so it's listed once.
pub fn add(env: &Env, list: &mut Vec<App>) {
    for g in games(env) {
        let k = g.dir.as_deref().and_then(guard::key);
        match list.iter_mut().find(|a| a.kind == Kind::Desktop && !a.hidden && !a.dir_is_guess && a.dir.as_deref().and_then(guard::key) == k) {
            Some(a) => { a.kind = Kind::Epic; a.manifest = g.manifest; a.size = g.size; a.has_uninstaller = g.has_uninstaller; }
            None => list.push(g),
        }
    }
}
