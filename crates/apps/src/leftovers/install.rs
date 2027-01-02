//! The app's own folder and uninstaller file, when they
//! stayed behind after the app was removed.
//!
//! Behaviour ports of `InstallLocationScanner`,
//! `UninstallerLocationScanner` and
//! `SpecificUninstallerKindScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Drive/`,
//! of `GetJunkNodeFromLocation` and `CheckIfDirIsStillUsed`
//! in `JunkCreatorBase`, of `IsInstallLocationValid` in
//! `ApplicationUninstallerEntry`, and of `GetGuid` in
//! `Factory/RegistryFactory.cs` (BCU, Apache-2.0). The
//! searches take only the facts step 5d kept in an
//! [`AppSnapshot`] — the install folder and the
//! uninstaller's path are read from it, never re-scanned
//! — and read the file system only through
//! [`LeftoverFileSystem`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! `InstallLocationScanner` / `GetJunkNodeFromLocation`:
//! 1. An unknown, blank or program-files-root install
//!    folder is not valid (`IsInstallLocationValid`).
//! 2. The folder must exist as a directory, have a
//!    parent (a drive root has none) and not sit in
//!    the Windows directory.
//! 3. Reasons, in order: `ExplicitConnection` (4), then
//!    `DirectoryStillUsed` (-7) when another app's
//!    install folder is the folder or inside it, then
//!    `IsStoreApp` (-10) for a Store app.
//!
//! `UninstallerLocationScanner`:
//! 4. An empty uninstaller location is not searched.
//! 5. First branch: the uninstaller's folder under a
//!    program-files folder, and not still used by
//!    another app, is listed with `ExplicitConnection`
//!    only (via `GetJunkNodeFromLocation` with an empty
//!    other list). A still-used folder falls through.
//! 6. Otherwise, for `Msiexec` with a bundle key, every
//!    entry in the uninstaller's folder whose *name*
//!    contains the key is listed with
//!    `ExplicitConnection`. A folder that could not be
//!    listed ends the search.
//!
//! `SpecificUninstallerKindScanner`:
//! 7. The uninstaller file must exist. `InstallShield`
//!    lists its *folder*, `InnoSetup` and `Nsis` list
//!    the file, `Msiexec` lists the file unless it is
//!    named `msiexec.exe` or carries the system
//!    attribute; every other kind lists nothing.
//! 8. Every listed item gets `ExplicitConnection`.
//!
//! Stricter than BCU, and required by this step:
//! - Folders are compared by whole path parts, not by
//!   string prefix (Phase 5 rule 4): `C:\Program
//!   Files2` is not under `C:\Program Files`, and a
//!   program-files root itself is never listed.
//! - A drive root, a shared folder (any segment in
//!   `safety`'s `SHARED_NAMES`, which includes
//!   `Windows`, `Common Files` and `Installer`) and
//!   anything in `C:\Windows\Installer` are never
//!   listed — including the `Msiexec` name search in
//!   limit 6, which BCU left unchecked.
//! - The system-attribute check for `Msiexec` reads
//!   the uninstaller's parent listing, the only way to
//!   see the attribute through [`LeftoverFileSystem`].
//! - `SpecificUninstallerKindScanner` gains the 5c
//!   still-used penalty when another app's install
//!   folder contains the uninstaller; BCU had no such
//!   check there. It lowers the rating, it does not
//!   hide the item.
//! - A failed read is a problem with a reason, never
//!   an empty result standing in for it. An unknown or
//!   blank snapshot fact is not a failed read: there
//!   is simply nothing to search.
//!
//! The bundle key for limit 6 comes from the snapshot's
//! facts, as BCU's `GetGuid` falls back: first a registry
//! key whose name is itself a braced GUID, then the
//! first braced GUID in the uninstall command. The
//! registry *value* BCU reads first is not kept by step
//! 5d, so a key that only that value names is unknown
//! here and the search does nothing.

use crate::path_is_at_or_below;
use crate::{EntryKind, LeftoverFileSystem, ReadOutcome, ScanProblem};
use safety::program_folder_rules::SHARED_NAMES;
use std::path::Path;
use upkeepme_core::app::{App, KnownOrUnknown, UninstallerType};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};
use upkeepme_core::similar_names::check_if_dir_is_still_used;

use super::before::AppSnapshot;

/// What one of these searches found: the leftovers, and
/// one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstallSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

impl InstallSearchResult {
    fn empty() -> Self {
        Self::default()
    }

    fn problem(target: &str, reason: String) -> Self {
        Self {
            leftovers: Vec::new(),
            problems: vec![ScanProblem::new("files", target, reason)],
        }
    }
}

/// `InstallLocationScanner`: the app's install folder,
/// when it stayed behind as a directory. `others` are
/// the other apps' snapshots; `program_files` are the
/// program-files folders and `windows_directory` the
/// Windows folder, both supplied by the caller.
pub fn find_install_location(
    fs: &dyn LeftoverFileSystem,
    target: &AppSnapshot,
    others: &[AppSnapshot],
    program_files: &[String],
    windows_directory: Option<&str>,
) -> InstallSearchResult {
    let Some(location) = known_trimmed(&target.install_folder) else {
        return InstallSearchResult::empty();
    };
    if program_files
        .iter()
        .any(|root| paths_equal(root, &location))
        || is_drive_root(&location)
        || has_shared_segment(&location)
        || under_windows(&location, windows_directory)
    {
        return InstallSearchResult::empty();
    }
    let mut reasons = Vec::new();
    match fs.entry_kind(&location) {
        ReadOutcome::Found(EntryKind::Directory) => {}
        ReadOutcome::Found(_) | ReadOutcome::NotThere => {
            return InstallSearchResult::empty();
        }
        ReadOutcome::Unreadable { reason } => {
            return InstallSearchResult::problem(&location, reason);
        }
    }
    reasons.push(ConfidenceReason::ExplicitConnection);
    if check_if_dir_is_still_used(&location, &other_install_locations(target, others)) {
        reasons.push(ConfidenceReason::DirectoryStillUsed);
    }
    if target.app.uninstaller_type == UninstallerType::StoreApp {
        reasons.push(ConfidenceReason::IsStoreApp);
    }
    InstallSearchResult {
        leftovers: vec![Leftover::new(
            LeftoverKind::Folder,
            location,
            target.app.id.clone(),
            reasons,
        )],
        problems: Vec::new(),
    }
}

/// `UninstallerLocationScanner`: the uninstaller's folder
/// under a program-files folder, or, for `Msiexec` with
/// a bundle key, the entries in that folder whose name
/// contains the key. Takes the same inputs as
/// [`find_install_location`].
pub fn find_uninstaller_location(
    fs: &dyn LeftoverFileSystem,
    target: &AppSnapshot,
    others: &[AppSnapshot],
    program_files: &[String],
    windows_directory: Option<&str>,
) -> InstallSearchResult {
    let Some(uninstaller_path) = known_trimmed(&target.uninstaller_path) else {
        return InstallSearchResult::empty();
    };
    let Some(uninstaller_dir) = parent_path(&uninstaller_path) else {
        return InstallSearchResult::empty();
    };
    let under_program_files = program_files.iter().any(|root| {
        path_is_at_or_below(&uninstaller_dir, root) && !paths_equal(root, &uninstaller_dir)
    });
    if under_program_files
        && !check_if_dir_is_still_used(&uninstaller_dir, &other_install_locations(target, others))
    {
        return node_from_location(fs, &uninstaller_dir, target, windows_directory);
    }
    if target.app.uninstaller_type != UninstallerType::Msiexec {
        return InstallSearchResult::empty();
    }
    let Some(key) = bundle_provider_key(&target.registry_keys, &target.app) else {
        return InstallSearchResult::empty();
    };
    match fs.list_folder(&uninstaller_dir) {
        ReadOutcome::Found(entries) => InstallSearchResult {
            leftovers: entries
                .into_iter()
                .filter(|entry| matches!(entry.kind, EntryKind::File | EntryKind::Directory))
                .filter(|entry| entry.name.to_lowercase().contains(&key.to_lowercase()))
                .filter(|entry| !entry.name.eq_ignore_ascii_case("msiexec.exe"))
                .filter(|entry| {
                    !is_drive_root(&entry.path)
                        && !has_shared_segment(&entry.path)
                        && !is_windows_installer(&entry.path, windows_directory)
                })
                .map(|entry| {
                    Leftover::new(
                        if entry.kind == EntryKind::Directory {
                            LeftoverKind::Folder
                        } else {
                            LeftoverKind::File
                        },
                        entry.path,
                        target.app.id.clone(),
                        [ConfidenceReason::ExplicitConnection],
                    )
                })
                .collect(),
            problems: Vec::new(),
        },
        ReadOutcome::NotThere => InstallSearchResult::empty(),
        ReadOutcome::Unreadable { reason } => {
            InstallSearchResult::problem(&uninstaller_dir, reason)
        }
    }
}

/// `SpecificUninstallerKindScanner`: the uninstaller
/// file itself, or its folder for `InstallShield`.
/// `others` supply the still-used penalty.
pub fn find_specific_uninstaller(
    fs: &dyn LeftoverFileSystem,
    target: &AppSnapshot,
    others: &[AppSnapshot],
    windows_directory: Option<&str>,
) -> InstallSearchResult {
    let Some(path) = known_trimmed(&target.uninstaller_path) else {
        return InstallSearchResult::empty();
    };
    match fs.entry_kind(&path) {
        ReadOutcome::Found(EntryKind::File) => {}
        ReadOutcome::Found(_) | ReadOutcome::NotThere => {
            return InstallSearchResult::empty();
        }
        ReadOutcome::Unreadable { reason } => return InstallSearchResult::problem(&path, reason),
    }
    match target.app.uninstaller_type {
        UninstallerType::InstallShield => {
            let Some(folder) = parent_path(&path) else {
                return InstallSearchResult::empty();
            };
            if is_drive_root(&folder)
                || has_shared_segment(&folder)
                || is_windows_installer(&folder, windows_directory)
            {
                return InstallSearchResult::empty();
            }
            folder_result(target, others, folder)
        }
        UninstallerType::InnoSetup | UninstallerType::Nsis => {
            if has_shared_segment(&path) || is_windows_installer(&path, windows_directory) {
                return InstallSearchResult::empty();
            }
            file_result(target, others, path)
        }
        UninstallerType::Msiexec => {
            let file_name = Path::new(&path).file_name().and_then(|name| name.to_str());
            if file_name.is_some_and(|name| name.eq_ignore_ascii_case("msiexec.exe"))
                || has_shared_segment(&path)
                || is_windows_installer(&path, windows_directory)
                || has_system_attribute(fs, &path)
            {
                return InstallSearchResult::empty();
            }
            file_result(target, others, path)
        }
        _ => InstallSearchResult::empty(),
    }
}

/// `GetJunkNodeFromLocation` for the first branch of
/// `UninstallerLocationScanner`: the folder, with
/// `ExplicitConnection` only, when it is a directory
/// with a parent and not in the Windows directory.
fn node_from_location(
    fs: &dyn LeftoverFileSystem,
    location: &str,
    target: &AppSnapshot,
    windows_directory: Option<&str>,
) -> InstallSearchResult {
    if is_drive_root(location)
        || has_shared_segment(location)
        || under_windows(location, windows_directory)
    {
        return InstallSearchResult::empty();
    }
    match fs.entry_kind(location) {
        ReadOutcome::Found(EntryKind::Directory) => InstallSearchResult {
            leftovers: vec![Leftover::new(
                LeftoverKind::Folder,
                location.to_owned(),
                target.app.id.clone(),
                [ConfidenceReason::ExplicitConnection],
            )],
            problems: Vec::new(),
        },
        ReadOutcome::Found(_) | ReadOutcome::NotThere => InstallSearchResult::empty(),
        ReadOutcome::Unreadable { reason } => InstallSearchResult::problem(location, reason),
    }
}

fn file_result(target: &AppSnapshot, others: &[AppSnapshot], path: String) -> InstallSearchResult {
    leftover_with_still_used(target, others, LeftoverKind::File, path)
}

fn folder_result(
    target: &AppSnapshot,
    others: &[AppSnapshot],
    path: String,
) -> InstallSearchResult {
    leftover_with_still_used(target, others, LeftoverKind::Folder, path)
}

fn leftover_with_still_used(
    target: &AppSnapshot,
    others: &[AppSnapshot],
    kind: LeftoverKind,
    path: String,
) -> InstallSearchResult {
    let mut reasons = vec![ConfidenceReason::ExplicitConnection];
    if others
        .iter()
        .filter(|other| other.app.id != target.app.id)
        .filter_map(|other| known_trimmed(&other.install_folder))
        .any(|other_location| path_is_at_or_below(&path, &other_location))
    {
        reasons.push(ConfidenceReason::DirectoryStillUsed);
    }
    InstallSearchResult {
        leftovers: vec![Leftover::new(kind, path, target.app.id.clone(), reasons)],
        problems: Vec::new(),
    }
}

/// The system attribute of `path`, read from its parent
/// listing. A listing that is not there or could not be
/// read says nothing about the attribute, so it does
/// not reject the item.
fn has_system_attribute(fs: &dyn LeftoverFileSystem, path: &str) -> bool {
    let Some(parent) = parent_path(path) else {
        return false;
    };
    let Some(file_name) = Path::new(path).file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    match fs.list_folder(&parent) {
        ReadOutcome::Found(entries) => entries
            .iter()
            .any(|entry| entry.system && entry.name.eq_ignore_ascii_case(file_name)),
        ReadOutcome::NotThere | ReadOutcome::Unreadable { .. } => false,
    }
}

/// The other apps' install locations, known and
/// non-empty, excluding the target by ID.
fn other_install_locations<'a>(target: &'a AppSnapshot, others: &'a [AppSnapshot]) -> Vec<&'a str> {
    others
        .iter()
        .filter(|other| other.app.id != target.app.id)
        .filter_map(|other| other.install_folder.as_known().map(|folder| folder.trim()))
        .filter(|location| !location.is_empty())
        .collect()
}

/// The snapshot's bundle key, as BCU's `GetGuid` falls
/// back from the registry value it reads first (not
/// kept by step 5d): a registry key named by a braced
/// GUID, then the first braced GUID in the uninstall
/// command.
fn bundle_provider_key(keys: &[upkeepme_core::app::RegistryKeyRef], app: &App) -> Option<String> {
    // BCU matches `*{BundleProviderKey}*`, and
    // `Guid.ToString()` has no braces, so the key is
    // returned unbraced however it was found.
    let unbraced = |candidate: &str| -> Option<String> {
        is_braced_guid(candidate).then(|| {
            candidate
                .strip_prefix('{')
                .and_then(|rest| rest.strip_suffix('}'))
                .unwrap_or(candidate)
                .to_owned()
        })
    };
    keys.iter()
        .map(|key| key.subkey.as_str())
        .find_map(unbraced)
        .or_else(|| {
            app.uninstall_command.as_known().and_then(|command| {
                let start = command.find('{')?;
                let end = command[start..].find('}')? + start;
                unbraced(&command[start..=end])
            })
        })
}

/// Whether `text` is a braced GUID: `{8-4-4-4-12}` in
/// hexadecimal.
fn is_braced_guid(text: &str) -> bool {
    let Some(inner) = text
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return false;
    };
    let groups: Vec<&str> = inner.split('-').collect();
    groups.len() == 5
        && groups.iter().map(|group| group.len()).collect::<Vec<_>>() == [8, 4, 4, 4, 12]
        && inner
            .chars()
            .all(|digit| digit == '-' || digit.is_ascii_hexdigit())
}

/// The known value, trimmed, when it is non-empty.
fn known_trimmed(value: &KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// The parent folder of `path`, trimmed, when there is
/// one. A bare file name and a drive root have none
/// that a search can use.
fn parent_path(path: &str) -> Option<String> {
    Path::new(path)
        .parent()
        .and_then(|parent| parent.to_str())
        .map(|parent| parent.trim_end_matches(['\\', '/']))
        .filter(|parent| !parent.is_empty())
        .map(str::to_owned)
}

/// A drive root (`C:\`, a bare `C:`) or a UNC share
/// root (`\\server\share`): never a leftover.
fn is_drive_root(path: &str) -> bool {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let segments = segments(trimmed);
    if segments.is_empty() {
        return true;
    }
    segments.len() == 1 || (trimmed.starts_with("\\\\") && segments.len() == 2)
}

/// Whether any path segment names a shared folder.
fn has_shared_segment(path: &str) -> bool {
    segments(path).iter().any(|segment| {
        SHARED_NAMES
            .iter()
            .any(|shared| shared.eq_ignore_ascii_case(segment))
    })
}

/// Whether `path` is at or below the Windows directory,
/// when the caller supplied it.
fn under_windows(path: &str, windows_directory: Option<&str>) -> bool {
    windows_directory.is_some_and(|windows| path_is_at_or_below(path, windows))
}

/// Whether `path` is at or below `C:\Windows\Installer`
/// or below the Windows directory's own `Installer`
/// folder, when the caller supplied it.
fn is_windows_installer(path: &str, windows_directory: Option<&str>) -> bool {
    path_is_at_or_below(path, r"C:\Windows\Installer")
        || windows_directory
            .is_some_and(|windows| path_is_at_or_below(path, &format!(r"{windows}\Installer")))
}

/// `PathTools.PathsEqual`: trim quotes, spaces and
/// separators from both ends, then compare
/// case-insensitively. Empty paths never equal.
fn paths_equal(first: &str, second: &str) -> bool {
    let first = first.trim_matches(['"', ' ', '\\', '/']);
    let second = second.trim_matches(['"', ' ', '\\', '/']);
    !first.is_empty() && first.eq_ignore_ascii_case(second)
}

fn segments(path: &str) -> Vec<&str> {
    path.trim_matches(['"', ' ', '\\', '/'])
        .split(['\\', '/'])
        .filter(|segment| !segment.is_empty())
        .collect()
}
