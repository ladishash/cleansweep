//! What the list says about each program besides its name: when it was last opened, and how big it really is.
use crate::apps::{App, Kind, Place};
use crate::deep;
use crate::env::Env;
use crate::guard;
use crate::reg;
use crate::scan;
use rayon::prelude::*;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Windows counts from 1601 in steps of 100 ns, the rest of the world from 1970.
pub fn from_filetime(t: u64) -> Option<u64> {
    (t / 10_000_000).checked_sub(11_644_473_600).filter(|s| *s > 0)
}

/// Seconds since 1970 -> YYYYMMDD
pub fn day(secs: u64) -> String {
    // Days to a date, counted in 400-year blocks that start in March.
    let z = secs / 86_400 + 719_468;
    let (era, doe) = (z / 146_097, z % 146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}{month:02}{:02}", yoe + era * 400 + u64::from(month <= 2), doy - (153 * mp + 2) / 5 + 1)
}

/// The day a folder was made, for programs that don't say when they were installed.
pub fn made(dir: &Path) -> Option<String> {
    let t = dir.metadata().ok()?.created().ok()?;
    Some(day(t.duration_since(SystemTime::UNIX_EPOCH).ok()?.as_secs()))
}

/// Windows can stop writing its start history, and then every date in it is misleading. After this many days without a new entry it is ignored.
const STALE: u64 = 14 * 86_400;

/// "C:\Program Files\WindowsApps\Maker.App_1.2.0.0_x64__id\app.exe" -> "maker.app_id", the family of a Store app.
fn family_of(path: &str) -> Option<String> {
    let full = path.split_once("\\windowsapps\\")?.1.split('\\').next()?;
    Some(format!("{}_{}", full.split('_').next()?, full.rsplit('_').next()?))
}

/// Names of the .exe files right in a program's folder or one level deeper, without its installers and updaters.
fn exes(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    let mut look = |d: &Path, subs: &mut Vec<PathBuf>| {
        crate::diskmap::list(d, |e| {
            let n = e.name.to_lowercase();
            if e.link { return }
            if e.dir { subs.push(d.join(e.name)) }
            else if n.ends_with(".exe") && !["unins", "setup", "install", "update", "crash", "vc_redist", "vcredist"].iter().any(|s| n.starts_with(s)) { out.push(n) }
        });
    };
    let mut subs = Vec::new();
    look(dir, &mut subs);
    for d in subs.into_iter().take(60) { look(&d, &mut Vec::new()) }
    out
}

/// Fills in when each program was last opened. Stays empty when nobody knows, which is not the same as never.
/// When in doubt it says too recent rather than too long ago, because people remove what they think they don't use.
pub fn last_opened(env: &Env, list: &mut [App]) {
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dirs: Vec<(usize, String)> = list.iter().enumerate().filter_map(|(n, a)| Some((n, a.dir.as_deref().and_then(guard::key)?))).collect();
    let by_family = |f: &str| list.iter().position(|a| a.family.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(f)));
    // The closest folder counts: a game inside Steam's folder is not Steam.
    let owner = |p: &Path| {
        let k = guard::key(p)?;
        family_of(&k).and_then(|f| by_family(&f)).or_else(|| dirs.iter().filter(|(_, d)| guard::within(&k, d)).max_by_key(|(_, d)| d.len()).map(|(n, _)| *n))
    };
    let mut seen: Vec<(usize, u64)> = Vec::new();

    // What was started from the Start menu, the taskbar and Explorer.
    if let Some(user) = env.software.first() {
        let assist = format!("{user}\\Microsoft\\Windows\\CurrentVersion\\Explorer\\UserAssist");
        let started: Vec<(String, u64)> = reg::subkeys(&assist).into_iter().flat_map(|id| reg::values(&format!("{assist}\\{id}\\Count")))
            .filter(|(_, v)| v.bytes.len() == 72)
            .filter_map(|(name, v)| Some((deep::user_assist_path(&name), from_filetime(u64::from_le_bytes(v.bytes[60..68].try_into().ok()?))?))).collect();
        if started.iter().any(|(_, at)| at + STALE > now) {
            for (path, at) in started {
                // Store apps are written as "Family_id!App".
                let app = match path.split_once('!') { Some((f, _)) => by_family(f), None => owner(Path::new(&path)) };
                seen.extend(app.map(|n| (n, at)));
            }
        }
    }

    // Windows notes every start of an .exe here, but only its name. Needs admin rights.
    let mut starts: HashMap<String, u64> = HashMap::new();
    for e in std::fs::read_dir(env.windows.join("Prefetch")).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let Some((exe, _)) = name.strip_suffix(".pf").and_then(|n| n.rsplit_once('-')) else { continue };
        let at = e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        let last = starts.entry(exe.to_string()).or_default();
        *last = at.max(*last);
    }
    if !starts.is_empty() {
        let found: Vec<(usize, u64)> = list.par_iter().enumerate().filter_map(|(n, a)| {
            let dir = if a.kind == Kind::Store { crate::store::folder(a.family.as_deref()?)? } else { a.dir.clone().filter(|d| !a.hidden && scan::owns(a, d))? };
            // Long names are cut off after 29 characters.
            let last = exes(&dir).iter().filter_map(|x| starts.get(&x.chars().take(29).collect::<String>())).max()?;
            Some((n, *last))
        }).collect();
        seen.extend(found);
    }

    if env.system {
        // Something that starts with Windows is in use, even if nobody ever clicks on it.
        seen.extend(crate::win::process_paths().iter().filter_map(|p| Some((owner(p)?, now))));
        // Everything that ran in the last week or so, by its full path. Needs admin rights.
        const BAM: &str = "HKLM\\SYSTEM\\CurrentControlSet\\Services\\bam\\State\\UserSettings";
        let drives: Vec<(String, String)> = (b'a'..=b'z').map(|c| format!("{}:", c as char)).filter_map(|d| Some((format!("{}\\", crate::win::device_of(&d)?.to_lowercase()), d))).collect();
        for (name, v) in reg::subkeys(BAM).into_iter().flat_map(|user| reg::values(&format!("{BAM}\\{user}"))) {
            let Some(at) = v.bytes.get(..8).and_then(|b| from_filetime(u64::from_le_bytes(b.try_into().ok()?))) else { continue };
            let low = name.to_lowercase();
            let app = match drives.iter().find_map(|(device, d)| Some(format!("{d}\\{}", low.strip_prefix(device.as_str())?))) { Some(p) => owner(Path::new(&p)), None => by_family(&low) };
            seen.extend(app.map(|n| (n, at)));
        }
    }
    for (n, at) in seen { list[n].used = list[n].used.max(Some(at)) }
}

/// Size of the program's folder. None when that folder says too little: a shared one, or one that holds other programs.
pub fn real_size(env: &Env, app: &App, all: &[App]) -> Option<u64> {
    let sum = |dirs: &[PathBuf]| Some(dirs.iter().map(|d| scan::folder_size(d)).sum::<u64>()).filter(|n| *n > 0);
    match app.kind {
        // Steam keeps count itself.
        Kind::Steam | Kind::Folder => None,
        Kind::Store => {
            let family = app.family.as_deref()?;
            let mut dirs = vec![env.local.join("Packages").join(family)];
            dirs.extend(crate::store::folder(family));
            sum(&dirs)
        }
        Kind::Desktop | Kind::Epic => {
            let dir = app.dir.as_deref().filter(|d| app.place == Place::Here && scan::owns(app, d))?;
            let k = guard::key(dir)?;
            let shared = env.protected().iter().filter_map(|p| guard::key(p)).any(|p| guard::within(&p, &k));
            let holds = all.iter().filter(|a| !a.hidden).filter_map(|a| a.dir.as_deref().and_then(guard::key)).any(|o| o != k && guard::within(&o, &k));
            // Plug-ins and drivers put a part of their files elsewhere, so what the installer said can be closer.
            if shared || holds { None } else { sum(&[dir.to_path_buf()]).map(|n| n.max(app.size)) }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_come_out_right() {
        for (secs, d) in [(0, "19700101"), (951_782_400, "20000229"), (1_709_164_800, "20240229"), (1_735_689_599, "20241231"), (1_735_689_600, "20250101")] { assert_eq!(day(secs), d) }
        assert_eq!(from_filetime(116_444_736_000_000_000 + 50_000_000), Some(5));
        assert_eq!(from_filetime(0), None);
        assert_eq!(family_of("c:\\program files\\windowsapps\\maker.app_1.2.0.0_x64__id9\\app.exe").as_deref(), Some("maker.app_id9"));
    }
}
