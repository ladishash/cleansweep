//! Windows' own log of what changed on a drive. With it a map is brought up to date without reading the whole drive again.
use std::collections::HashSet;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::*;

/// Which log, and up to where it was read. All zero when there is none.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Mark { pub id: u64, pub next: i64 }

/// Changes that matter for a map: data, size, new, deleted, renamed, compressed, linked.
const REASONS: u32 = 0x0013_3307;
/// With more changed folders than this, reading everything is quicker.
const MOST: usize = 20_000;

fn open(root: &Path) -> Option<std::fs::File> {
    let drive = root.to_string_lossy();
    if drive.len() != 3 { return None }
    let name = format!(r"\\.\{}", &drive[..2]);
    std::fs::OpenOptions::new().read(true).share_mode(7).open(&name)
        // Without admin rights the volume opens for this much, and the log can still be read.
        .or_else(|_| std::fs::OpenOptions::new().access_mode(FILE_TRAVERSE.0 | SYNCHRONIZE.0).share_mode(7).open(&name)).ok()
}

/// Where the log stands now. Asked before a drive is read, so nothing that changes meanwhile gets lost.
pub fn mark(root: &Path) -> Option<Mark> {
    let f = open(root)?;
    let (mut d, mut got) = (USN_JOURNAL_DATA_V0::default(), 0);
    unsafe { DeviceIoControl(HANDLE(f.as_raw_handle()), FSCTL_QUERY_USN_JOURNAL, None, 0, Some(&mut d as *mut _ as _), size_of_val(&d) as u32, Some(&mut got), None).ok()? };
    (got > 0 && d.UsnJournalID != 0).then_some(Mark { id: d.UsnJournalID, next: d.NextUsn })
}

/// Folder numbers in a piece of the log, which starts with the place to go on from.
fn parents(b: &[u8], out: &mut HashSet<u64>) {
    let num = |o: usize, n: usize| b.get(o..o + n).map(|x| x.iter().rev().fold(0u64, |v, c| v << 8 | *c as u64));
    let mut at = 8;
    while let (Some(len), Some(version)) = (num(at, 4), num(at + 4, 2)) {
        if len < 60 { break }
        if version == 2 && let Some(p) = num(at + 16, 8) { out.insert(p); }
        at += len as usize;
    }
}

/// The folders in which something changed since then. None when the log doesn't reach back that far, or too much changed.
pub fn changed(root: &Path, since: Mark) -> Option<(Vec<PathBuf>, Mark)> {
    let now = mark(root).filter(|n| n.id == since.id && since.id != 0)?;
    let f = open(root)?;
    let h = HANDLE(f.as_raw_handle());
    let mut found = HashSet::new();
    let mut buf = vec![0u64; 32 << 10];
    let mut ask = READ_USN_JOURNAL_DATA_V0 { StartUsn: since.next, ReasonMask: REASONS, UsnJournalID: since.id, ..Default::default() };
    while ask.StartUsn < now.next {
        let mut got = 0;
        let mut read = |code| unsafe { DeviceIoControl(h, code, Some(&ask as *const _ as _), size_of_val(&ask) as u32, Some(buf.as_mut_ptr() as _), (buf.len() * 8) as u32, Some(&mut got), None).is_ok() };
        if !read(FSCTL_READ_USN_JOURNAL) && !read(FSCTL_READ_UNPRIVILEGED_USN_JOURNAL) { return None }
        if got < 8 { return None }
        let next = buf[0] as i64;
        let bytes = unsafe { std::slice::from_raw_parts(buf.as_ptr() as *const u8, got as usize) };
        parents(bytes, &mut found);
        if found.len() > MOST { return None }
        if next <= ask.StartUsn { break }
        ask.StartUsn = next;
    }
    // A folder that is gone has no path any more. The one around it is in the log too.
    Some((found.into_iter().filter_map(|id| path_of(h, id)).collect(), now))
}

fn path_of(volume: HANDLE, id: u64) -> Option<PathBuf> {
    unsafe {
        let d = FILE_ID_DESCRIPTOR { dwSize: size_of::<FILE_ID_DESCRIPTOR>() as u32, Type: FileIdType, Anonymous: FILE_ID_DESCRIPTOR_0 { FileId: id as i64 } };
        let h = OpenFileById(volume, &d, FILE_READ_ATTRIBUTES.0, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, None, FILE_FLAG_BACKUP_SEMANTICS).ok()?;
        let mut buf = vec![0u16; 1024];
        let mut n = GetFinalPathNameByHandleW(h, &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) as usize;
        if n > buf.len() { buf.resize(n, 0); n = GetFinalPathNameByHandleW(h, &mut buf, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) as usize }
        let _ = CloseHandle(h);
        (n > 0 && n <= buf.len()).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n]).trim_start_matches(r"\\?\")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_folder_numbers_and_survives_nonsense() {
        let mut b = vec![0u8; 8];
        for (version, parent) in [(2u16, 77u64), (3, 5), (2, 99), (2, 77)] {
            let mut r = vec![0u8; 64];
            r[..4].copy_from_slice(&64u32.to_le_bytes());
            r[4..6].copy_from_slice(&version.to_le_bytes());
            r[16..24].copy_from_slice(&parent.to_le_bytes());
            b.extend(r);
        }
        let mut out = HashSet::new();
        parents(&b, &mut out);
        assert_eq!(out, HashSet::from([77, 99]));
        for cut in 0..b.len() { parents(&b[..cut], &mut HashSet::new()) }
        parents(&[0xff; 100], &mut HashSet::new());
        parents(&[0; 100], &mut HashSet::new());
    }
}
