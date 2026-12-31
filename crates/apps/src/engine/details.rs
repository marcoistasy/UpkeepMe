//! Details an app's own entry leaves out: its install folder,
//! its install date and its icon. They are looked up before the folder
//! scan, so an installed app's folder is never listed a second
//! time as an app nobody registered.
//!
//! Ported from BCU's `MsiInfoAdder.cs`,
//! `InstallLocationGenerator.cs` and `InstallDateAdder.cs` in
//! `ref/bcu/source/UninstallTools/Factory/InfoAdders/`
//! (Apache-2.0). Two differences: BCU's last guess for an MSI
//! without programs, the folder with the most files, is left
//! out, because it is often one that many apps share; and a
//! folder's creation date is used, not its last change.

use std::collections::HashMap;
use std::path::Path;
use std::time::SystemTime;

use upkeepme_core::app::{App, UninstallerType};

use super::icons::own_uninstaller;
use super::sizes::is_on_local_drive;

/// What was found for one app. Only missing details are filled.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FoundDetails {
    pub install_folder: Option<String>,
    pub install_date: Option<SystemTime>,
    /// A `DisplayIcon` value, not yet checked or loaded.
    pub icon_source: Option<String>,
}

pub(crate) type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// The product code of an MSI entry without a folder.
pub(crate) fn product_code_without_folder(app: &App) -> Option<&str> {
    (!app.install_folder.is_known())
        .then(|| product_code(app))
        .flatten()
}

/// The product code of an MSI entry.
pub(crate) fn product_code(app: &App) -> Option<&str> {
    if app.uninstaller_type != UninstallerType::Msiexec {
        return None;
    }
    app.registry_keys
        .iter()
        .map(|key| key.subkey.as_str())
        .find(|key| platform::packed_product_code(key).is_some())
}

/// The folder of an MSI product, from the programs it installed:
/// one under Program Files first, then the shortest, which is
/// most likely the app's root.
pub(crate) fn folder_from_files(files: &[String], lookup: Lookup) -> Option<String> {
    let inside = |folder: &str, variable: &str| {
        lookup(variable).is_some_and(|root| is_at_or_below(folder, &root))
    };
    files
        .iter()
        .filter(|file| {
            file.get(file.len().saturating_sub(4)..)
                .is_some_and(|end| end.eq_ignore_ascii_case(".exe"))
        })
        .filter_map(|file| Path::new(file).parent()?.to_str())
        .filter(|folder| {
            !inside(folder, "SystemRoot")
                && !folder
                    .split('\\')
                    .any(|part| part.eq_ignore_ascii_case("Common Files"))
                && folder.split('\\').filter(|part| !part.is_empty()).count() > 1
                && !["ProgramFiles", "ProgramFiles(x86)", "ProgramData"]
                    .iter()
                    .any(|name| lookup(name).is_some_and(|root| root.eq_ignore_ascii_case(folder)))
        })
        .min_by_key(|folder| {
            let program_files =
                inside(folder, "ProgramFiles") || inside(folder, "ProgramFiles(x86)");
            (!program_files, folder.len(), folder.to_lowercase())
        })
        .map(str::to_owned)
}

/// The folder an NSIS or Inno Setup uninstaller sits in. Both
/// put it in the app's own folder.
pub(crate) fn folder_from_uninstaller(app: &App, lookup: Lookup) -> Option<String> {
    let file = own_uninstaller(app.uninstall_command.as_known()?, lookup)?;
    let path = Path::new(&file);
    let name = path.file_name()?.to_str()?;
    let typical = name
        .get(.."unins".len())
        .is_some_and(|start| start.eq_ignore_ascii_case("unins"));
    let kind = matches!(
        app.uninstaller_type,
        UninstallerType::Nsis | UninstallerType::InnoSetup
    );
    (kind || typical)
        .then(|| path.parent()?.to_str().map(str::to_owned))
        .flatten()
}

/// Looks up every app's missing folder, date and icon. `files`
/// is what [`platform::msi_product_files`] found; without it,
/// folders stay unknown and are not guessed.
pub(crate) fn find_details(
    apps: &[App],
    files: &HashMap<String, Vec<String>>,
    lookup: Lookup,
    cancelled: &dyn Fn() -> bool,
) -> HashMap<String, FoundDetails> {
    let mut found = HashMap::new();
    for app in apps {
        if cancelled() {
            break;
        }
        let mut details = FoundDetails::default();
        if !app.install_folder.is_known() {
            details.install_folder = product_code_without_folder(app)
                .and_then(|code| folder_from_files(files.get(code)?, lookup))
                .or_else(|| folder_from_uninstaller(app, lookup))
                .filter(|folder| Path::new(folder).is_dir());
        }
        if !app.install_date.is_known() {
            let folder = details
                .install_folder
                .as_ref()
                .or(app.install_folder.as_known());
            details.install_date = created(app, folder, lookup);
        }
        if !app.icon_source.is_known() {
            details.icon_source = product_code(app).and_then(platform::msi_product_icon);
        }
        if details != FoundDetails::default() {
            found.insert(app.id.clone(), details);
        }
    }
    found
}

/// When the app's own uninstaller, or else its folder, was
/// created. Never read from the Windows folder or a network.
fn created(app: &App, folder: Option<&String>, lookup: Lookup) -> Option<SystemTime> {
    let day = |path: &str| {
        let time = std::fs::metadata(path).ok()?.created().ok()?;
        platform::local_day(time)
    };
    let uninstaller = app
        .uninstall_command
        .as_known()
        .and_then(|command| own_uninstaller(command, lookup));
    uninstaller.as_deref().and_then(day).or_else(|| {
        let folder = folder?.trim_matches(['"', ' ']);
        let in_windows = lookup("SystemRoot").is_none_or(|root| is_at_or_below(folder, &root));
        (is_on_local_drive(folder) && !in_windows)
            .then(|| day(folder))
            .flatten()
    })
}

pub(crate) fn is_at_or_below(path: &str, root: &str) -> bool {
    let parts = |path: &str| -> Vec<String> {
        path.trim_matches(['"', ' '])
            .split(['\\', '/'])
            .filter(|part| !part.is_empty())
            .map(str::to_lowercase)
            .collect()
    };
    let (path, root) = (parts(path), parts(root));
    !root.is_empty() && path.starts_with(&root)
}
