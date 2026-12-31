//! Mole's install-folder name lists and Steam rules.
//!
//! Port of the name lists and Steam checks in
//! `Test-MoleInstallFolder` in `ref/mole/bin/uninstall.ps1`.
//! Mole is GPL-3.0; this is a behaviour port. Stricter than
//! Mole: a match refuses on any segment below the Program
//! Files root, not only on the last segment, so a folder
//! below `Common Files`, `WindowsApps`, `ModifiableWindowsApps`
//! or any other listed folder refuses, not only the listed
//! folder itself. The one exception is `steamapps\common\<Game>`,
//! whose `common` segment is Steam's game folder, not Mole's
//! bare `Common` Windows folder; the Steam segment rule has
//! already required a game name below it.

use crate::lexical::{fold_case, segments_of};
use crate::program_folder::ProgramFolderRefusal;
use std::path::Path;

/// Mole's container names (8). Reused by the
/// unregistered-app scan (step 3f) to skip folders
/// that hold other apps rather than being one.
pub const CONTAINER_NAMES: [&str; 8] = [
    "Program Files",
    "Program Files (x86)",
    "ProgramData",
    "AppData",
    "Local",
    "LocalLow",
    "Roaming",
    "Programs",
];

/// Mole's shared-folder names (8), plus
/// `ModifiableWindowsApps`, the writable twin of
/// `WindowsApps`, and `Installer2`, where NVIDIA keeps the
/// uninstallers of all its packages. Reused by the
/// unregistered-app scan (step 3f) to skip shared folders.
pub const SHARED_NAMES: [&str; 11] = [
    "Windows",
    "Package Cache",
    "Installer",
    "Common Files",
    "Temp",
    "WindowsApps",
    "ModifiableWindowsApps",
    "InstallShield Installation Information",
    "Uninstall Information",
    "Downloaded Installations",
    "Installer2",
];

/// Mole's not-an-app-folder names (17), plus `Hyper-V`,
/// which belongs to a Windows feature. Reused by the unregistered-app scan (step 3f) to skip
/// folders that are not apps.
pub const NOT_APP_NAMES: [&str; 18] = [
    "Microsoft",
    "Microsoft Games",
    "Common",
    "Clients",
    "Downloads",
    "Desktop",
    "Documents",
    "Internet Explorer",
    "Windows NT",
    "Windows Defender",
    "Windows Mail",
    "Windows Media Player",
    "Windows Photo Viewer",
    "Reference Assemblies",
    "winsxs",
    "DirectX",
    "DirectXRedist",
    "Hyper-V",
];

/// Mole's name-list check, stricter than Mole: any segment
/// below the Program Files root that names a container,
/// shared or not-an-app folder refuses, not only a last
/// segment. `below` is the number of segments in the
/// Program Files root the spelling sits inside.
pub(crate) fn check_install_folder_names(
    spelling: &str,
    below: usize,
) -> Result<(), ProgramFolderRefusal> {
    let segments = segments_of(spelling);
    let mut previous: Option<String> = None;
    for segment in segments.iter().skip(below) {
        let folded = fold_case(segment);
        // `steamapps\common\<Game>` is a Steam game folder,
        // not Mole's bare `Common` Windows folder; the Steam
        // segment rule above has already required a game
        // name below it.
        if !(folded == "common" && previous.as_deref() == Some("steamapps"))
            && CONTAINER_NAMES
                .iter()
                .chain(SHARED_NAMES.iter())
                .chain(NOT_APP_NAMES.iter())
                .any(|name| fold_case(name) == folded)
        {
            return Err(ProgramFolderRefusal::SharedOrSystemFolder {
                path: spelling.to_owned(),
                segment: (*segment).to_owned(),
            });
        }
        previous = Some(folded);
    }
    Ok(())
}

/// Mole's Steam segment rule: a `steamapps` segment below
/// the Program Files root is allowed only as
/// `steamapps\common\<something>`.
pub(crate) fn check_steam_segments(
    spelling: &str,
    below: usize,
) -> Result<(), ProgramFolderRefusal> {
    let segments = segments_of(spelling);
    if let Some(index) = segments
        .iter()
        .skip(below)
        .position(|segment| fold_case(segment) == "steamapps")
        .map(|offset| offset + below)
    {
        let allowed = segments.len() >= index + 3 && fold_case(segments[index + 1]) == "common";
        if !allowed {
            return Err(ProgramFolderRefusal::SteamLibrary {
                path: spelling.to_owned(),
            });
        }
    }
    Ok(())
}

/// Mole's filesystem Steam rule: a `steamapps` child or a
/// `libraryfolder.vdf` file marks a Steam library root.
pub(crate) fn steam_library_on_disk(spelling: &str) -> bool {
    let child = Path::new(spelling).join("steamapps");
    if std::fs::metadata(&child).is_ok_and(|metadata| metadata.is_dir()) {
        return true;
    }
    let record = Path::new(spelling).join("libraryfolder.vdf");
    std::fs::metadata(&record).is_ok_and(|metadata| metadata.is_file())
}
