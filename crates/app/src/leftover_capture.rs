//! Capturing a leftover as it was shown, before it may be
//! removed (step 5p, decision 16 in `docs/PROGRESS.md`).
//!
//! A file or folder carries the identity snapshot
//! [`platform::snapshot`] took when the list was shown, so
//! [`safety::remove_leftovers`] can refuse a replacement.
//! A registry item in the current user's registry carries
//! the step 5n backup taken when the list was shown.
//! Items that only the elevated helper may touch — a
//! folder in Program Files, or an item in the machine's
//! registry — carry only their helper target: the helper
//! re-proves everything itself and backs registry items
//! up itself, so no snapshot or backup is taken here.
//!
//! Capture reads only. A failure leaves the item listed
//! but without a tick box: unknown is never shown as
//! ready to remove.

use apps::leftovers::registry_target::{RegistryTargetItem, resolve_registry_target};
use upkeepme_core::leftovers::LeftoverKind;

/// What one helper request needs, besides the item's
/// path and the removed app's uninstall key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HelperTarget {
    /// A folder in Program Files, recycled by the helper.
    Folder,
    /// A registry item in the machine's registry.
    Registry {
        address: platform::RegistryKeyAddress,
        item: RegistryTargetItem,
    },
}

/// One item as shown, ready for the second step.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Captured {
    /// A file or folder, with its shown identity.
    FileSystem { shown: platform::PathSnapshot },
    /// One registry item, with the backup taken when shown.
    Registry { backup: safety::RegistryBackup },
    /// Only the helper may touch it; see [`HelperTarget`].
    Helper(HelperTarget),
}

/// Takes the shown form of one leftover. Only the real
/// implementation touches the PC; tests substitute a
/// recording one.
pub trait LeftoverCapture: Send + Sync {
    fn capture(&self, kind: LeftoverKind, path: &str) -> Result<Captured, String>;
}

/// The real capture, over `platform` and `safety`.
#[derive(Debug, Default)]
pub struct RealLeftoverCapture;

impl LeftoverCapture for RealLeftoverCapture {
    fn capture(&self, kind: LeftoverKind, path: &str) -> Result<Captured, String> {
        match kind {
            LeftoverKind::Folder | LeftoverKind::File => {
                if kind == LeftoverKind::Folder && platform::in_program_files(path) {
                    return Ok(Captured::Helper(HelperTarget::Folder));
                }
                platform::snapshot(path, false)
                    .map(|shown| Captured::FileSystem { shown })
                    .map_err(|err| err.to_string())
            }
            LeftoverKind::RegistryKey | LeftoverKind::RegistryValue => {
                let Some(target) =
                    resolve_registry_target(&apps::PlatformRegistrySearchSource, kind, path)
                else {
                    return Err(format!("registry item could not be read as shown: {path}"));
                };
                if target.address.hive == platform::RegistryHive::LocalMachine {
                    return Ok(Captured::Helper(HelperTarget::Registry {
                        address: target.address,
                        item: target.item,
                    }));
                }
                let Some(backups_dir) = safety::default_registry_backups_dir() else {
                    return Err("no backups folder for the current user".to_owned());
                };
                let backup = match target.item {
                    RegistryTargetItem::Key => {
                        safety::backup_registry_key(&target.address, &backups_dir)
                    }
                    RegistryTargetItem::Value(name) => safety::backup_registry_value(
                        &target.address,
                        name.as_deref(),
                        &backups_dir,
                    ),
                }
                .map_err(|err| err.to_string())?;
                Ok(Captured::Registry { backup })
            }
        }
    }
}
