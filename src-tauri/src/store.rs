//! Microsoft Store and other packaged apps. Windows installs and removes these itself, without an uninstaller window.
use crate::apps::{App, Kind};
use base64::Engine;
use windows::ApplicationModel::{Package, PackageSignatureKind};
use windows::Foundation::Size;
use windows::Management::Deployment::PackageManager;
use windows::Storage::Streams::DataReader;
use windows::core::{HSTRING, Result};

/// Windows or other apps stop working properly without these, so they aren't offered.
const KEEP: &[&str] = &["Microsoft.DesktopAppInstaller", "Microsoft.SecHealthUI", "Microsoft.WindowsStore", "Microsoft.StorePurchaseApp", "Microsoft.MicrosoftEdge.Stable"];

/// By family name: the full name holds the version, and that changes with every update in the background.
fn package(family: &str) -> Result<Package> {
    let all = PackageManager::new()?.FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(family))?;
    all.into_iter().next().ok_or_else(|| windows::core::Error::new(windows::core::HRESULT(0x8007_0490_u32 as i32), "This app is not installed any more."))
}

pub fn is_installed(family: &str) -> bool {
    package(family).is_ok()
}

fn describe(p: &Package) -> Result<Option<App>> {
    let id = p.Id()?;
    let name = id.Name()?.to_string();
    if p.IsFramework()? || p.IsResourcePackage()? || p.SignatureKind()? == PackageSignatureKind::System || KEEP.contains(&name.as_str()) { return Ok(None) }
    // Runtimes, codecs, language packs and add-ons of desktop programs have nothing in the Start menu.
    if p.GetAppListEntries()?.Size()? == 0 { return Ok(None) }
    let shown = p.DisplayName().map(|s| s.to_string()).ok().filter(|s| !s.is_empty() && !s.starts_with("ms-resource:")).unwrap_or(name);
    let v = id.Version()?;
    let family = id.FamilyName()?.to_string();
    Ok(Some(App {
        id: format!("store:{family}"),
        name: shown,
        publisher: p.PublisherDisplayName().map(|s| s.to_string()).unwrap_or_default(),
        version: format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision),
        installed: p.InstalledDate().ok().and_then(|d| crate::usage::from_filetime(d.UniversalTime.max(0) as u64)).map(crate::usage::day).unwrap_or_default(),
        kind: Kind::Store,
        has_uninstaller: true,
        family: Some(family),
        ..Default::default()
    }))
}

pub fn load() -> Vec<App> {
    let all = || -> Result<Vec<App>> {
        Ok(PackageManager::new()?.FindPackagesByUserSecurityId(&HSTRING::new())?.into_iter().filter_map(|p| describe(&p).ok().flatten()).collect())
    };
    all().unwrap_or_default()
}

/// Where Windows put the app itself.
pub fn folder(family: &str) -> Option<std::path::PathBuf> {
    let p = package(family).ok()?;
    p.EffectivePath().or_else(|_| p.InstalledPath()).ok().map(|s| s.to_string()).filter(|s| !s.is_empty()).map(Into::into)
}

/// Removes the app for this user. Windows deletes its data folder along with it.
pub fn remove(family: &str) -> std::result::Result<(), String> {
    let run = || -> Result<Option<String>> {
        let r = PackageManager::new()?.RemovePackageAsync(&package(family)?.Id()?.FullName()?)?.join()?;
        let code = r.ExtendedErrorCode()?;
        Ok(code.is_err().then(|| r.ErrorText().map(|t| t.to_string()).ok().filter(|t| !t.trim().is_empty()).unwrap_or_else(|| code.message())))
    };
    match run() {
        Ok(None) => Ok(()),
        Ok(Some(e)) => Err(e.trim().to_string()),
        Err(e) => Err(e.message().trim().to_string()),
    }
}

pub fn icon(family: &str) -> Option<String> {
    let read = || -> Result<Vec<u8>> {
        let stream = package(family)?.GetLogoAsRandomAccessStreamReference(Size { Width: 48.0, Height: 48.0 })?.OpenReadAsync()?.join()?;
        let size = stream.Size()?.min(2_000_000) as u32;
        let reader = DataReader::CreateDataReader(&stream)?;
        reader.LoadAsync(size)?.join()?;
        let mut bytes = vec![0; size as usize];
        reader.ReadBytes(&mut bytes)?;
        Ok(bytes)
    };
    let bytes = read().ok().filter(|b| b.starts_with(b"\x89PNG"))?;
    Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}
