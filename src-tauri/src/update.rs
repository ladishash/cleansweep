//! Updates from the project's GitHub releases. A release needs a tag like v1.2.0 and the file CleanSweep.exe.
use crate::win;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const REPO: &str = "ladishash/cleansweep";
const FILE: &str = "CleanSweep.exe";

#[derive(Deserialize)]
struct Release { tag_name: String, #[serde(default)] body: Option<String>, assets: Vec<Asset> }

#[derive(Deserialize)]
struct Asset { name: String, size: u64, browser_download_url: String, #[serde(default)] digest: Option<String> }

#[derive(Clone, Serialize, Debug)]
pub struct Update {
    pub version: String,
    pub notes: String,
    pub size: u64,
    #[serde(skip)] url: String,
    #[serde(skip)] sha256: String,
}

fn numbers(v: &str) -> Vec<u64> {
    v.trim_start_matches(['v', 'V']).split(['.', '-', '+']).map_while(|p| p.parse().ok()).collect()
}

fn is_newer(a: &str, b: &str) -> bool {
    let (mut a, mut b) = (numbers(a), numbers(b));
    let n = a.len().max(b.len());
    a.resize(n, 0);
    b.resize(n, 0);
    a > b
}

/// Windows brings its own curl, so no network code has to be built in.
fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let exe = win::system32("curl.exe").ok_or("curl.exe is missing from Windows")?;
    let base = ["--silent", "--show-error", "--location", "--proto", "=https", "--proto-redir", "=https", "--connect-timeout", "10", "--user-agent", "CleanSweep"];
    let out = Command::new(exe).args(base).args(args).creation_flags(0x0800_0000).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(out.stdout) } else { Err("GitHub can't be reached. Check your internet connection.".into()) }
}

fn parse(json: &[u8], name: &str, current: &str) -> Result<Option<Update>, String> {
    let r: Release = match serde_json::from_slice(json) {
        Ok(r) => r,
        // GitHub answers with only a message when there is no release yet.
        Err(_) if String::from_utf8_lossy(json).contains("Not Found") => return Ok(None),
        Err(_) => return Err("GitHub's answer could not be read. Try again later.".into()),
    };
    if !is_newer(&r.tag_name, current) { return Ok(None) }
    let version = r.tag_name.trim_start_matches(['v', 'V']).to_string();
    let a = r.assets.into_iter().find(|a| a.name.eq_ignore_ascii_case(name)).ok_or(format!("Version {version} is out, but its {name} isn't there yet."))?;
    let sha256 = a.digest.as_deref().and_then(|d| d.strip_prefix("sha256:")).map(str::to_lowercase).ok_or("The new version has no checksum, so it can't be verified.")?;
    if !a.browser_download_url.starts_with("https://github.com/") { return Err("The download is not on GitHub.".into()) }
    Ok(Some(Update { version, notes: r.body.unwrap_or_default(), size: a.size, url: a.browser_download_url, sha256 }))
}

pub fn check() -> Result<Option<Update>, String> {
    parse(&curl(&["--max-time", "20", &format!("https://api.github.com/repos/{REPO}/releases/latest")])?, FILE, env!("CARGO_PKG_VERSION"))
}

fn verify(file: &Path, u: &Update) -> Result<(), String> {
    let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
    let sum: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if bytes.len() as u64 == u.size && sum == u.sha256 && bytes.starts_with(b"MZ") { Ok(()) } else { Err("The download is damaged, so it was not used. Try again.".into()) }
}

fn beside(exe: &Path, ext: &str) -> PathBuf {
    exe.with_extension(ext)
}

/// A running program can't be overwritten, but it can be renamed.
fn swap(exe: &Path, new: &Path) -> Result<(), String> {
    let old = beside(exe, "old");
    let _ = std::fs::remove_file(&old);
    std::fs::rename(exe, &old).map_err(|e| format!("The old version can't be replaced: {e}"))?;
    std::fs::rename(new, exe).map_err(|e| {
        let _ = std::fs::rename(&old, exe);
        format!("The new version can't be put in place: {e}")
    })
}

/// Downloads next to the program, checks it, swaps it in and starts it.
pub fn install(u: &Update) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = beside(&exe, "new");
    let result = curl(&["--fail", "--max-time", "600", "--output", &new.to_string_lossy(), &u.url]).and_then(|_| verify(&new, u)).and_then(|_| swap(&exe, &new));
    if result.is_err() { let _ = std::fs::remove_file(&new); }
    result?;
    Command::new(&exe).spawn().map(|_| ()).map_err(|e| format!("Updated, but it didn't start again: {e}"))
}

/// The version before an update can only go once it no longer runs.
pub fn clean_up() {
    if let Ok(exe) = std::env::current_exe() {
        std::thread::spawn(move || for _ in 0..20 {
            if !beside(&exe, "old").exists() || std::fs::remove_file(beside(&exe, "old")).is_ok() { return }
            std::thread::sleep(std::time::Duration::from_millis(500));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions() {
        assert!(is_newer("v1.10.0", "1.9.3") && is_newer("2", "1.9") && !is_newer("v1.0", "1.0.0") && !is_newer("0.9", "1.0.0") && !is_newer("junk", "1.0.0"));
    }

    #[test]
    fn only_accepts_a_newer_release_with_a_checksum() {
        let json = |tag: &str, digest: &str| format!(r#"{{"tag_name":"{tag}","body":"x","assets":[{{"name":"CleanSweep.exe","size":2,"browser_download_url":"https://github.com/a/b.exe"{digest}}}]}}"#);
        let sum = r#","digest":"sha256:AB""#;
        assert_eq!(parse(json("v2.0.0", sum).as_bytes(), FILE, "1.0.0").unwrap().unwrap().sha256, "ab");
        assert!(parse(json("v1.0.0", sum).as_bytes(), FILE, "1.0.0").unwrap().is_none());
        assert!(parse(json("v2.0.0", "").as_bytes(), FILE, "1.0.0").is_err());
        assert!(parse(br#"{"message":"Not Found"}"#, FILE, "1.0.0").unwrap().is_none());
    }

    #[test]
    fn swaps_only_a_verified_file() {
        let d = std::env::temp_dir().join(format!("cleansweep-test-update-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let (exe, new) = (d.join("App.exe"), d.join("App.new"));
        std::fs::write(&exe, "MZold").unwrap();
        std::fs::write(&new, "MZnew").unwrap();
        let sum: String = Sha256::digest(b"MZnew").iter().map(|b| format!("{b:02x}")).collect();
        let mut u = Update { version: "2".into(), notes: String::new(), size: 5, url: String::new(), sha256: sum };
        assert!(verify(&new, &u).is_ok());
        swap(&exe, &new).unwrap();
        assert_eq!((std::fs::read(&exe).unwrap(), std::fs::read(d.join("App.old")).unwrap()), (b"MZnew".to_vec(), b"MZold".to_vec()));
        u.sha256 = "00".into();
        assert!(verify(&exe, &u).is_err());
        assert!(swap(&exe, &new).is_err() && exe.exists(), "a missing download must not cost the old version");
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Needs the internet: what an older version would find, download and accept right now.
    #[test]
    #[ignore]
    fn real_download() {
        let json = curl(&[&format!("https://api.github.com/repos/{REPO}/releases/latest")]).unwrap();
        let u = parse(&json, FILE, "0.0.1").unwrap().expect("no release yet");
        let f = std::env::temp_dir().join("cleansweep-test-download.bin");
        curl(&["--fail", "--output", &f.to_string_lossy(), &u.url]).unwrap();
        verify(&f, &u).unwrap();
        std::fs::remove_file(f).unwrap();
        println!("{} with {} bytes verified", u.version, u.size);
    }
}
