//! Where things live on this PC. Tests swap in a fake one.
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::core::GUID;

#[derive(Clone, Debug, Default)]
pub struct Env {
    pub local: PathBuf,
    pub roaming: PathBuf,
    pub local_low: PathBuf,
    pub program_data: PathBuf,
    pub profile: PathBuf,
    pub documents: PathBuf,
    pub saved_games: PathBuf,
    pub public_documents: PathBuf,
    pub windows: PathBuf,
    pub program_files: Vec<PathBuf>,
    pub common_files: Vec<PathBuf>,
    pub desktops: Vec<PathBuf>,
    pub start_menus: Vec<PathBuf>,
    /// Folders that must survive, on top of the ones above.
    pub keep: Vec<PathBuf>,
    pub steam: Option<PathBuf>,
    /// Registry roots that play the part of "Software".
    pub software: Vec<String>,
    /// False in tests: skips services, scheduled tasks and the firewall.
    pub system: bool,
}

/// A Windows folder by its id, such as "{6D809377-6AF0-444B-8957-A3773F02200E}" for Program Files.
pub fn known_folder(id: &str) -> Option<PathBuf> {
    let hex: String = id.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 32 { return None }
    known(&GUID::from_u128(u128::from_str_radix(&hex, 16).ok()?))
}

fn known(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

impl Env {
    pub fn real() -> Env {
        let k = |id: &GUID| known(id).unwrap_or_default();
        let list = |ids: &[&GUID]| {
            let mut v: Vec<PathBuf> = ids.iter().filter_map(|i| known(i)).collect();
            v.dedup();
            v
        };
        let steam = crate::reg::read_string("HKCU\\Software\\Valve\\Steam", "SteamPath")
            .map(|s| PathBuf::from(s.replace('/', "\\")))
            .filter(|p| p.is_dir());
        Env {
            local: k(&FOLDERID_LocalAppData),
            roaming: k(&FOLDERID_RoamingAppData),
            local_low: k(&FOLDERID_LocalAppDataLow),
            program_data: k(&FOLDERID_ProgramData),
            profile: k(&FOLDERID_Profile),
            documents: k(&FOLDERID_Documents),
            saved_games: k(&FOLDERID_SavedGames),
            public_documents: k(&FOLDERID_PublicDocuments),
            windows: k(&FOLDERID_Windows),
            program_files: list(&[&FOLDERID_ProgramFilesX64, &FOLDERID_ProgramFilesX86]),
            common_files: list(&[&FOLDERID_ProgramFilesCommonX64, &FOLDERID_ProgramFilesCommonX86]),
            desktops: list(&[&FOLDERID_Desktop, &FOLDERID_PublicDesktop]),
            start_menus: list(&[&FOLDERID_Programs, &FOLDERID_CommonPrograms]),
            keep: list(&[
                &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos, &FOLDERID_Public, &FOLDERID_Fonts,
                &FOLDERID_Startup, &FOLDERID_CommonStartup, &FOLDERID_SkyDrive, &FOLDERID_Favorites,
            ]),
            steam,
            software: ["HKCU\\Software", "HKLM\\SOFTWARE", "HKLM\\SOFTWARE\\WOW6432Node"].map(String::from).to_vec(),
            system: true,
        }
    }

    pub fn backups(&self) -> PathBuf {
        self.local.join("CleanSweep").join("Backups")
    }

    /// Where Windows keeps its crash reports.
    pub fn crash_reports(&self) -> Vec<PathBuf> {
        [&self.program_data, &self.local].iter().flat_map(|d| ["ReportArchive", "ReportQueue"].map(|s| d.join("Microsoft\\Windows\\WER").join(s))).collect()
    }

    pub fn recent(&self) -> PathBuf {
        self.roaming.join("Microsoft\\Windows\\Recent")
    }

    pub fn pins(&self) -> PathBuf {
        self.roaming.join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned")
    }

    /// Every folder that must never be deleted, nor anything above it.
    pub fn protected(&self) -> Vec<PathBuf> {
        let mut v = vec![
            self.local.clone(), self.roaming.clone(), self.local_low.clone(), self.program_data.clone(), self.profile.clone(),
            self.documents.clone(), self.documents.join("My Games"), self.saved_games.clone(), self.public_documents.clone(),
            self.windows.clone(), self.local.join("CleanSweep"),
        ];
        for sub in ["Programs", "Packages", "Temp", "Microsoft", "CrashDumps"] { v.push(self.local.join(sub)) }
        v.push(self.roaming.join("Microsoft"));
        v.push(self.recent());
        v.extend(self.crash_reports());
        for sub in ["AutomaticDestinations", "CustomDestinations"] { v.push(self.recent().join(sub)) }
        for m in &self.start_menus { for sub in ["Administrative Tools", "Accessories", "Accessibility", "System Tools", "Maintenance", "Windows PowerShell", "Startup"] { v.push(m.join(sub)) } }
        v.push(self.program_data.join("Microsoft"));
        v.push(self.program_data.join("Package Cache"));
        for l in [&self.program_files, &self.common_files, &self.desktops, &self.start_menus, &self.keep] { v.extend(l.iter().cloned()) }
        for p in &self.program_files { v.push(p.join("WindowsApps")) }
        // Plug-ins of many audio programs lie side by side here.
        for p in &self.common_files { for sub in ["VST2", "VST3", "CLAP", "Steinberg", "Avid"] { v.push(p.join(sub)) } }
        v.push(self.local.join("Programs\\Common"));
        for sub in ["", "TaskBar", "StartMenu", "ImplicitAppShortcuts"] { v.push(self.pins().join(sub)) }
        for s in crate::apps::steam_libraries(self) {
            for sub in ["", "userdata", "config", "steamapps", "steamapps\\common", "steamapps\\shadercache", "steamapps\\compatdata", "steamapps\\downloading", "steamapps\\temp", "steamapps\\workshop", "steamapps\\workshop\\content"] { v.push(s.join(sub)) }
        }
        if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf)) { v.push(d) }
        v.retain(|p| p.components().count() > 1);
        v
    }
}
