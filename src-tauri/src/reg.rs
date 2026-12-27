//! Registry helpers that take full paths such as "HKCU\Software\Foo".
use std::io;
use winreg::enums::*;
use winreg::{HKEY, RegKey, RegValue};

fn split(path: &str) -> io::Result<(HKEY, &'static str, &str)> {
    let (h, rest) = path.split_once('\\').ok_or_else(|| io::Error::other("not a registry path"))?;
    match h.to_ascii_uppercase().as_str() {
        "HKCU" => Ok((HKEY_CURRENT_USER, "HKEY_CURRENT_USER", rest)),
        "HKLM" => Ok((HKEY_LOCAL_MACHINE, "HKEY_LOCAL_MACHINE", rest)),
        _ => Err(io::Error::other("unknown registry hive")),
    }
}

pub fn open(path: &str) -> io::Result<RegKey> {
    let (h, _, rest) = split(path)?;
    RegKey::predef(h).open_subkey_with_flags(rest, KEY_READ | KEY_WOW64_64KEY)
}

fn open_write(path: &str) -> io::Result<RegKey> {
    let (h, _, rest) = split(path)?;
    RegKey::predef(h).open_subkey_with_flags(rest, KEY_READ | KEY_WRITE | KEY_WOW64_64KEY)
}

pub fn exists(path: &str) -> bool {
    open(path).is_ok()
}

/// Only "not found" counts as gone. A key we may not read is still there.
pub fn gone<T>(r: io::Result<T>) -> io::Result<bool> {
    match r {
        Ok(_) => Ok(false),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

/// True when every key and value below can be read. "reg export" quietly skips the ones that can't.
pub fn readable(path: &str) -> bool {
    let Ok(k) = open(path) else { return false };
    if !read_values(&k).is_some_and(|v| v.iter().all(|v| v.is_ok())) { return false }
    let subs: Vec<_> = k.enum_keys().collect();
    subs.into_iter().all(|s| s.is_ok_and(|s| readable(&format!("{path}\\{s}"))))
}

/// The registry library writes past its buffer for value names longer than this. No honest program uses such names.
const LONGEST_NAME: u32 = 2000;

/// Values of a key. None when a name is too long to be read safely.
pub fn read_values(k: &RegKey) -> Option<Vec<io::Result<(String, RegValue)>>> {
    (k.query_info().ok()?.max_value_name_len < LONGEST_NAME).then(|| k.enum_values().collect())
}

pub fn subkeys(path: &str) -> Vec<String> {
    open(path).map(|k| k.enum_keys().flatten().collect()).unwrap_or_default()
}

pub fn values(path: &str) -> Vec<(String, RegValue)> {
    open(path).ok().and_then(|k| read_values(&k)).map(|v| v.into_iter().flatten().collect()).unwrap_or_default()
}

pub fn read_string(path: &str, name: &str) -> Option<String> {
    open(path).ok()?.get_value::<String, _>(name).ok().map(|s| s.trim_end_matches('\0').trim().to_string()).filter(|s| !s.is_empty())
}

pub fn read_u32(path: &str, name: &str) -> Option<u32> {
    open(path).ok()?.get_value::<u32, _>(name).ok()
}

pub fn value(path: &str, name: &str) -> io::Result<RegValue> {
    open(path)?.get_raw_value(name)
}

#[cfg(test)]
pub fn has_value(path: &str, name: &str) -> bool {
    value(path, name).is_ok()
}

pub fn value_names(path: &str) -> Vec<String> {
    values(path).into_iter().map(|v| v.0).collect()
}

/// Text of a string-like value, empty for the rest.
pub fn text(v: &RegValue) -> String {
    match v.vtype {
        REG_SZ | REG_EXPAND_SZ | REG_MULTI_SZ => {
            let wide: Vec<u16> = v.bytes.chunks_exact(2).map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
            String::from_utf16_lossy(&wide).trim_end_matches('\0').replace('\0', "\n")
        }
        _ => String::new(),
    }
}

pub fn delete_key(path: &str) -> io::Result<()> {
    let (parent, leaf) = path.rsplit_once('\\').ok_or_else(|| io::Error::other("not a registry path"))?;
    if leaf.is_empty() { return Err(io::Error::other("refusing to delete an unnamed key")) }
    open_write(parent)?.delete_subkey_all(leaf)
}

pub fn delete_value(path: &str, name: &str) -> io::Result<()> {
    open_write(path)?.delete_value(name)
}

/// Deletes a key only when nothing is left in it.
pub fn delete_key_if_empty(path: &str) -> bool {
    let empty = open(path).is_ok_and(|k| k.query_info().is_ok_and(|i| i.sub_keys == 0 && i.values == 0));
    empty && path.rsplit_once('\\').is_some_and(|(p, l)| !l.is_empty() && open_write(p).is_ok_and(|k| k.delete_subkey(l).is_ok()))
}

/// One value in .reg file format, so a double click puts it back.
pub fn reg_file_entry(path: &str, name: &str, v: &RegValue) -> Option<String> {
    let (_, hive, rest) = split(path).ok()?;
    if [path, name].iter().any(|s| s.contains(['\n', '\r', '\0'])) { return None }
    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(",");
    let left = if name.is_empty() { "@".to_string() } else { format!("\"{}\"", esc(name)) };
    let bytes: &[u8] = &v.bytes;
    // Plain text only when it reads back as exactly the same bytes, raw bytes otherwise.
    let plain = text(v);
    let exact = !plain.contains(['\n', '\r']) && plain.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).eq(bytes.iter().copied());
    let right = match v.vtype {
        REG_SZ if exact => format!("\"{}\"", esc(&plain)),
        REG_DWORD if bytes.len() == 4 => format!("dword:{:08x}", u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])),
        REG_BINARY => format!("hex:{}", hex(bytes)),
        ref t => format!("hex({:x}):{}", t.clone() as u32, hex(bytes)),
    };
    Some(format!("[{hive}\\{rest}]\r\n{left}={right}\r\n\r\n"))
}

#[cfg(test)]
pub fn create(path: &str) -> RegKey {
    let (h, _, rest) = split(path).unwrap();
    RegKey::predef(h).create_subkey(rest).unwrap().0
}
