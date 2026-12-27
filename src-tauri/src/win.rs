//! Direct Windows calls: Recycle Bin, icons, running programs, clock.
use base64::Engine;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::QueryDosDeviceW;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetSystemWindowsDirectoryW};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::Win32::System::Services::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Ref, implement};

fn windows_dir() -> PathBuf {
    let mut buf = [0u16; 260];
    let n = unsafe { GetSystemWindowsDirectoryW(Some(&mut buf)) } as usize;
    PathBuf::from(String::from_utf16_lossy(&buf[..n.min(buf.len())]))
}

pub fn explorer() -> String {
    windows_dir().join("explorer.exe").to_string_lossy().into_owned()
}

/// Full path of a Windows tool. A bare name could start a file of that name lying next to CleanSweep.
pub fn system32(name: &str) -> Option<String> {
    let name = if name.to_ascii_lowercase().ends_with(".exe") { name.to_string() } else { format!("{name}.exe") };
    let p = windows_dir().join("System32").join(name);
    p.is_file().then(|| p.to_string_lossy().into_owned())
}

/// winget and other Store tools live in the user's own folder.
pub fn store_alias(name: &str) -> Option<String> {
    let stem = Path::new(name).file_stem()?.to_str()?;
    if !stem.eq_ignore_ascii_case("winget") { return None }
    let p = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Microsoft\\WindowsApps\\winget.exe");
    std::fs::symlink_metadata(&p).is_ok().then(|| p.to_string_lossy().into_owned())
}

pub fn powershell() -> String {
    windows_dir().join("System32\\WindowsPowerShell\\v1.0\\powershell.exe").to_string_lossy().into_owned()
}

fn with_service<T>(name: &str, access: u32, f: impl FnOnce(SC_HANDLE) -> windows::core::Result<T>) -> windows::core::Result<T> {
    unsafe {
        let scm = OpenSCManagerW(PCWSTR::null(), PCWSTR::null(), SC_MANAGER_CONNECT)?;
        let r = OpenServiceW(scm, &HSTRING::from(name), access).and_then(|s| {
            let r = f(s);
            let _ = CloseServiceHandle(s);
            r
        });
        let _ = CloseServiceHandle(scm);
        r
    }
}

/// Stops a service and waits until it really has stopped, 20 seconds at most.
pub fn stop_service(name: &str) -> bool {
    with_service(name, SERVICE_STOP | SERVICE_QUERY_STATUS, |s| unsafe {
        let mut st = SERVICE_STATUS::default();
        let _ = ControlService(s, SERVICE_CONTROL_STOP, &mut st);
        for _ in 0..100 {
            QueryServiceStatus(s, &mut st)?;
            if st.dwCurrentState == SERVICE_STOPPED { return Ok(true) }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        Ok(false)
    }).unwrap_or(false)
}

pub fn delete_service(name: &str) -> Result<(), String> {
    // 0x10000 is the DELETE right.
    with_service(name, 0x0001_0000, |s| unsafe { DeleteService(s) }).map_err(|e| e.message().trim().to_string())
}

/// Listens to the delete, because only then Windows tells whether the item went to the Recycle Bin.
#[implement(IFileOperationProgressSink)]
struct Watcher(Arc<AtomicBool>);

type Hr = windows::core::Result<()>;
type It<'a> = Ref<'a, IShellItem>;
#[allow(non_snake_case)]
impl IFileOperationProgressSink_Impl for Watcher_Impl {
    fn StartOperations(&self) -> Hr { Ok(()) }
    fn FinishOperations(&self, _: windows::core::HRESULT) -> Hr { Ok(()) }
    fn PreRenameItem(&self, _: u32, _: It, _: &PCWSTR) -> Hr { Ok(()) }
    fn PostRenameItem(&self, _: u32, _: It, _: &PCWSTR, _: windows::core::HRESULT, _: It) -> Hr { Ok(()) }
    fn PreMoveItem(&self, _: u32, _: It, _: It, _: &PCWSTR) -> Hr { Ok(()) }
    fn PostMoveItem(&self, _: u32, _: It, _: It, _: &PCWSTR, _: windows::core::HRESULT, _: It) -> Hr { Ok(()) }
    fn PreCopyItem(&self, _: u32, _: It, _: It, _: &PCWSTR) -> Hr { Ok(()) }
    fn PostCopyItem(&self, _: u32, _: It, _: It, _: &PCWSTR, _: windows::core::HRESULT, _: It) -> Hr { Ok(()) }
    fn PreDeleteItem(&self, _: u32, _: It) -> Hr { Ok(()) }
    fn PostDeleteItem(&self, _: u32, _: It, _: windows::core::HRESULT, new: It) -> Hr {
        if new.is_some() { self.0.store(true, Ordering::SeqCst) }
        Ok(())
    }
    fn PreNewItem(&self, _: u32, _: It, _: &PCWSTR) -> Hr { Ok(()) }
    fn PostNewItem(&self, _: u32, _: It, _: &PCWSTR, _: &PCWSTR, _: u32, _: windows::core::HRESULT, _: It) -> Hr { Ok(()) }
    fn UpdateProgress(&self, _: u32, _: u32) -> Hr { Ok(()) }
    fn ResetTimer(&self) -> Hr { Ok(()) }
    fn PauseTimer(&self) -> Hr { Ok(()) }
    fn ResumeTimer(&self) -> Hr { Ok(()) }
}

/// Moves files and folders to the Recycle Bin, all in one go. If something doesn't fit there, Windows asks before
/// deleting it for good. Tells for each whether it is in the Recycle Bin now.
pub fn recycle(paths: &[PathBuf], owner: isize) -> Vec<Result<bool, String>> {
    if paths.is_empty() { return vec![] }
    let all = paths.to_vec();
    // The shell wants its own single-threaded COM apartment.
    std::thread::spawn(move || unsafe {
        let marks: Vec<Arc<AtomicBool>> = all.iter().map(|_| Arc::default()).collect();
        let result = (|| -> windows::core::Result<()> {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).ok()?;
            let op: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
            let flags = FOFX_RECYCLEONDELETE | FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_NOERRORUI;
            // With several, one that is in use must not keep the others.
            op.SetOperationFlags(if all.len() == 1 { flags | FOFX_EARLYFAILURE } else { flags })?;
            if owner != 0 { op.SetOwnerWindow(HWND(owner as _))? }
            for (p, mark) in all.iter().zip(&marks) {
                let Ok(item) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(p.as_os_str()), None) else { continue };
                let watcher: IFileOperationProgressSink = Watcher(mark.clone()).into();
                op.DeleteItem(&item, &watcher)?;
            }
            op.PerformOperations()
        })();
        CoUninitialize();
        let why = result.err().map_or(String::new(), |e| format!(" ({})", e.message().trim()));
        all.iter().zip(marks).map(|(p, mark)| match std::fs::symlink_metadata(p) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(mark.load(Ordering::SeqCst)),
            _ => Err(format!("Not deleted: it is in use or you chose to keep it{why}")),
        }).collect()
    })
    .join()
    .unwrap_or_else(|_| paths.iter().map(|_| Err("Could not delete it".into())).collect())
}

/// "c:" -> "\Device\HarddiskVolume3", lower case
pub fn device_of(drive: &str) -> Option<String> {
    let mut buf = [0u16; 512];
    let n = unsafe { QueryDosDeviceW(&HSTRING::from(drive), Some(&mut buf)) } as usize;
    let end = buf[..n.min(buf.len())].iter().position(|c| *c == 0)?;
    Some(String::from_utf16_lossy(&buf[..end]).to_lowercase())
}

/// Where a shortcut leads. None for shortcuts to apps, web pages and settings.
pub fn shortcut_target(p: &Path) -> Option<PathBuf> {
    use windows::core::Interface;
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(p.as_os_str()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let len = buf.iter().position(|c| *c == 0)?;
        (len > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len])))
    }
}

pub fn process_paths() -> Vec<PathBuf> {
    let mut out = Vec::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return out };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                let mut buf = vec![0u16; 32768];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                    out.push(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])));
                }
                let _ = CloseHandle(h);
            }
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

pub fn timestamp() -> String {
    let t = unsafe { GetLocalTime() };
    format!("{:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// A program's icon as a PNG data URL.
pub fn icon(path: &str, index: i32) -> Option<String> {
    const SIZE: i32 = 48;
    let mut name = [0u16; 260];
    let wide: Vec<u16> = path.encode_utf16().collect();
    if wide.is_empty() || wide.len() >= name.len() { return None }
    name[..wide.len()].copy_from_slice(&wide);
    unsafe {
        let mut icons = [HICON::default()];
        if PrivateExtractIconsW(&name, index, SIZE, SIZE, Some(&mut icons), None, 0) != 1 || icons[0].is_invalid() { return None }
        let pixels = icon_pixels(icons[0]);
        let _ = DestroyIcon(icons[0]);
        let (w, h, rgba) = pixels?;
        picture(w, h, &rgba)
    }
}

fn picture(w: u32, h: u32, rgba: &[u8]) -> Option<String> {
    let mut bytes = Vec::new();
    let mut enc = png::Encoder::new(&mut bytes, w, h);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().ok()?.write_image_data(rgba).ok()?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// The thumbnail Explorer shows for a picture or video, up to 256 pixels wide or high.
pub fn thumbnail(path: &Path) -> Option<String> {
    use std::os::windows::fs::MetadataExt;
    // Only online, such as in OneDrive: looking at it could download it.
    if std::fs::metadata(path).ok()?.file_attributes() & (0x1000 | 0x40_0000) != 0 { return None }
    let name = HSTRING::from(path.as_os_str());
    let (tell, hear) = std::sync::mpsc::channel();
    // On a thread of its own, because a broken video can keep Windows busy for long.
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        let made = (|| {
            let item: IShellItemImageFactory = SHCreateItemFromParsingName(&name, None).ok()?;
            let bmp = item.GetImage(windows::Win32::Foundation::SIZE { cx: 256, cy: 256 }, SIIGBF_THUMBNAILONLY).ok()?;
            let pixels = bitmap_pixels(bmp);
            let _ = DeleteObject(bmp.into());
            let (w, h, rgba) = pixels?;
            picture(w, h, &rgba)
        })();
        CoUninitialize();
        let _ = tell.send(made);
    });
    hear.recv_timeout(std::time::Duration::from_secs(8)).ok().flatten()
}

unsafe fn bitmap_pixels(b: HBITMAP) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut bmp = BITMAP::default();
        GetObjectW(b.into(), size_of::<BITMAP>() as i32, Some(&mut bmp as *mut _ as _));
        let (w, h) = (bmp.bmWidth, bmp.bmHeight.abs());
        if w <= 0 || h <= 0 || w > 1024 || h > 1024 { return None }
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut px = vec![0u8; (w * h * 4) as usize];
        let dc = GetDC(None);
        let lines = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        if lines != h { return None }
        // Most thumbnails have no transparency and leave that part empty.
        let solid = px.chunks_exact(4).all(|p| p[3] == 0);
        for p in px.chunks_exact_mut(4) {
            p.swap(0, 2);
            if solid { p[3] = 255 }
        }
        Some((w as u32, h as u32, px))
    }
}

unsafe fn icon_pixels(icon: HICON) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mut info = ICONINFO::default();
        GetIconInfo(icon, &mut info).ok()?;
        let mut bmp = BITMAP::default();
        GetObjectW(info.hbmColor.into(), size_of::<BITMAP>() as i32, Some(&mut bmp as *mut _ as _));
        let (w, h) = (bmp.bmWidth, bmp.bmHeight);
        let read = |b: HBITMAP| {
            let mut bi = BITMAPINFO::default();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..Default::default() };
            let mut px = vec![0u8; (w * h * 4) as usize];
            let dc = GetDC(None);
            let lines = GetDIBits(dc, b, 0, h as u32, Some(px.as_mut_ptr() as _), &mut bi, DIB_RGB_COLORS);
            ReleaseDC(None, dc);
            (lines == h).then_some(px)
        };
        let result = if w > 0 && h > 0 && w <= 256 && h <= 256 {
            read(info.hbmColor).map(|mut px| {
                // Old icons have no transparency of their own, only a separate mask.
                if px.chunks_exact(4).all(|p| p[3] == 0) {
                    if let Some(mask) = read(info.hbmMask) {
                        for (p, m) in px.chunks_exact_mut(4).zip(mask.chunks_exact(4)) { p[3] = if m[0] == 0 { 255 } else { 0 } }
                    }
                }
                for p in px.chunks_exact_mut(4) { p.swap(0, 2) }
                (w as u32, h as u32, px)
            })
        } else { None };
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
        result
    }
}
