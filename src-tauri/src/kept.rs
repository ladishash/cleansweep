//! Old leftovers the user doesn't want to see again.
use crate::env::Env;
use crate::scan::Item;
use std::collections::BTreeSet;
use std::path::PathBuf;

fn file(env: &Env) -> PathBuf { env.local.join("CleanSweep\\kept.json") }

fn name(i: &Item) -> String {
    format!("{:?}|{}|{}", i.kind, i.path, i.value.as_deref().unwrap_or_default()).to_lowercase()
}

fn load(env: &Env) -> BTreeSet<String> {
    std::fs::read(file(env)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// Numbers of the items that are on the list.
pub fn among(env: &Env, items: &[Item]) -> Vec<usize> {
    let kept = load(env);
    items.iter().filter(|i| kept.contains(&name(i))).map(|i| i.id).collect()
}

pub fn set(env: &Env, item: &Item, on: bool) -> Result<(), String> {
    let mut kept = load(env);
    if on { kept.insert(name(item)); } else { kept.remove(&name(item)); }
    let (f, failed) = (file(env), |e: std::io::Error| format!("CleanSweep couldn't remember that: {e}"));
    std::fs::create_dir_all(f.parent().unwrap()).map_err(failed)?;
    // Under another name first, so a half-written list never replaces a good one.
    let part = f.with_extension("part");
    std::fs::write(&part, serde_json::to_vec_pretty(&kept).map_err(|e| e.to_string())?).and_then(|_| std::fs::rename(&part, &f)).map_err(failed)
}
