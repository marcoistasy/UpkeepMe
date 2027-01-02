//! The folders Windows Installer still lists for the
//! app.
//!
//! Behaviour port of `InstallerFoldersScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/InstallerFoldersScanner.cs`
//! and of `SubPathIsInsideBasePath` in
//! `ref/bcu/source/KlocTools/Tools/PathTools.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. An unknown or blank install folder lists
//!    nothing.
//! 2. The value names under
//!    `SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders`
//!    on the machine are folder paths. A value name is
//!    listed when it is at or below the install folder,
//!    by whole path parts (Phase 5 rule 4; BCU's
//!    `SubPathIsInsideBasePath` with `includeExactMatch`
//!    also counts the folder itself). Only the value
//!    names are read: the values themselves are not.
//! 3. A listed value also gets `DirectoryStillUsed`
//!    (-7) when it is at or below another app's install
//!    folder (`GetOtherInstallLocations` in
//!    `JunkCreatorBase`). The target's own folder is
//!    excluded by ID.
//! 4. A key that is not there lists nothing; a key
//!    that could not be read is a problem, never an
//!    empty result.
//! 5. The `Folders` key is Windows Installer
//!    bookkeeping, so its values are listed without a
//!    tick box.

use crate::path_is_at_or_below;
use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, ScanProblem};
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one Installer Folders search found: the
/// leftovers, and one problem per place that could not
/// be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InstallerFoldersSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the `Installer\Folders` values pointing into
/// the target's install folder. `others` supply the
/// still-used penalty.
pub fn find_installer_folders(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
    others: &[AppSnapshot],
) -> InstallerFoldersSearchResult {
    let Some(install_folder) = known_trimmed(&target.install_folder) else {
        return InstallerFoldersSearchResult::default();
    };
    let key = RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders".to_owned(),
    };
    let names = match source.value_names(&key) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return InstallerFoldersSearchResult::default(),
        ReadOutcome::Unreadable { reason } => {
            return InstallerFoldersSearchResult {
                leftovers: Vec::new(),
                problems: vec![ScanProblem::new("registry", key.full_path(), reason)],
            };
        }
    };
    let other_locations: Vec<String> = others
        .iter()
        .filter(|other| other.app.id != target.app.id)
        .filter_map(|other| known_trimmed(&other.install_folder))
        .collect();
    let leftovers = names
        .into_iter()
        .filter(|value_name| path_is_at_or_below(value_name, &install_folder))
        .map(|value_name| {
            let mut reasons = vec![ConfidenceReason::ExplicitConnection];
            if other_locations
                .iter()
                .any(|location| path_is_at_or_below(&value_name, location))
            {
                reasons.push(ConfidenceReason::DirectoryStillUsed);
            }
            let mut leftover = Leftover::new(
                LeftoverKind::RegistryValue,
                format!("{}\\{value_name}", key.full_path()),
                target.app.id.clone(),
                reasons,
            );
            leftover.set_tickable(false);
            leftover
        })
        .collect();
    InstallerFoldersSearchResult {
        leftovers,
        problems: Vec::new(),
    }
}

/// The known value, trimmed, when it is non-empty.
fn known_trimmed(value: &KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}
