//! Leftovers through the elevated helper (step 5q).
//!
//! The helper may recycle one leftover folder and remove one
//! registry item from the machine's registry. It trusts
//! nothing the app sent: a request names only the item and
//! the removed app's uninstall key, and this module re-runs
//! every check itself before touching anything.
//!
//! - A folder goes through `safety`'s program-folder door:
//!   `check_program_folder` with `ProgramFolderClaim::Leftover`
//!   reads the complete registered-app inventory itself and
//!   proves the uninstall entry is gone, and
//!   `recycle_program_folder` repeats that proof before
//!   recycling. Nothing else may recycle a Program Files
//!   folder.
//! - A registry item first proves the uninstall entry is
//!   gone, as read here just now. Then the helper backs the
//!   item up itself with `safety`'s backup functions, and
//!   `remove_registry_item` re-reads it, compares it with the
//!   backup, checks its allowlist and removes it. No backup
//!   the app sent is accepted, because none is sent.
//!
//! Both doors log their own operation-log records. A failure
//! keeps the item: there is no fallback from a failed recycle
//! to a permanent delete.

use std::path::Path;
use std::sync::{Mutex, PoisonError};

use platform::{RegistryHive, UninstallEntryState, UninstallKey, uninstall_entry_state};
use safety::{
    OwnerGuard, ProgramFolderClaim, RemovalContext, backup_registry_key, backup_registry_value,
    check_program_folder, default_registry_backups_dir, recycle_program_folder,
    remove_registry_item,
};

use super::message::{LeftoverFolderRequest, LeftoverRegistryItem, LeftoverRegistryRequest};

/// The two things the helper may do with a leftover. The
/// real implementation is [`SafetyLeftoverDoor`]; tests use
/// a fake that records the calls and answers as configured,
/// so a pretend line can prove the helper asks, refuses and
/// reports without touching the real PC.
pub trait LeftoverDoor: Send + Sync {
    fn recycle_folder(&self, request: &LeftoverFolderRequest) -> Result<(), String>;
    fn remove_registry(&self, request: &LeftoverRegistryRequest) -> Result<(), String>;
}

/// The helper's leftover door, over `safety`'s doors. The
/// removal context is built once, on first use, from the
/// real PC: the exclusion file beside the operation log,
/// when it exists, and the default exclusions always.
pub struct SafetyLeftoverDoor {
    context: Mutex<Option<RemovalContext>>,
}

impl SafetyLeftoverDoor {
    pub fn new() -> Self {
        Self {
            context: Mutex::new(None),
        }
    }

    /// Runs `use_` with the removal context, building it on
    /// first use. The lock is held while `use_` runs, so the
    /// context cannot be replaced underneath it.
    fn with_context(
        &self,
        use_: impl FnOnce(&RemovalContext) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut context = self.context.lock().unwrap_or_else(PoisonError::into_inner);
        if context.is_none() {
            *context = Some(removal_context()?);
        }
        let Some(context) = context.as_ref() else {
            return Err("removal context is missing".to_owned());
        };
        use_(context)
    }
}

impl LeftoverDoor for SafetyLeftoverDoor {
    fn recycle_folder(&self, request: &LeftoverFolderRequest) -> Result<(), String> {
        self.with_context(|context| {
            let permission = check_program_folder(
                context,
                &request.path,
                ProgramFolderClaim::Leftover {
                    registry_key: request.uninstall_key.clone(),
                },
            )
            .map_err(|err| err.to_string())?;
            // The permission's entry-gone proof is what makes
            // the app gone; the recycle repeats the full
            // proof, and there is no owner process left to
            // hold the folder.
            recycle_program_folder(context, permission, OwnerGuard::NoOwner, &|| false)
                .map(|_| ())
                .map_err(|err| err.to_string())
        })
    }

    fn remove_registry(&self, request: &LeftoverRegistryRequest) -> Result<(), String> {
        if request.address.hive != RegistryHive::LocalMachine {
            return Err(format!(
                "registry item is not in the machine's registry: {}",
                request.address.full_path()
            ));
        }
        // The removed app must be gone, as read just now.
        // An unreadable entry counts as still there.
        match uninstall_entry_state(&request.uninstall_key) {
            Ok(state) => check_entry_gone(&state, &request.uninstall_key)?,
            Err(err) => {
                return Err(format!(
                    "uninstall entry unreadable: {} ({err})",
                    request.uninstall_key
                ));
            }
        }
        self.with_context(|context| {
            let backups_dir = default_registry_backups_dir()
                .ok_or_else(|| "no backups folder for the current user".to_owned())?;
            let backup = match &request.item {
                LeftoverRegistryItem::Key => backup_registry_key(&request.address, &backups_dir),
                LeftoverRegistryItem::Value(name) => {
                    backup_registry_value(&request.address, name.as_deref(), &backups_dir)
                }
            }
            .map_err(|err| err.to_string())?;
            remove_registry_item(context, &backup)
                .map(|_| ())
                .map_err(|err| err.to_string())
        })
    }
}

/// Whether a freshly read uninstall entry counts as gone:
/// it does not exist, or it has no display name, or it has
/// no uninstall command. Anything else is still present.
fn check_entry_gone(state: &UninstallEntryState, key: &UninstallKey) -> Result<(), String> {
    match state {
        UninstallEntryState::NotFound => Ok(()),
        UninstallEntryState::Present {
            display_name,
            uninstall_string,
            quiet_uninstall_string,
        } => {
            let blank =
                |value: &Option<String>| value.as_deref().is_none_or(|text| text.trim().is_empty());
            if !blank(display_name) && !(blank(uninstall_string) && blank(quiet_uninstall_string)) {
                Err(format!("uninstall entry still present: {key}"))
            } else {
                Ok(())
            }
        }
    }
}

/// A removal context for the helper: the real locations,
/// the user exclusions beside the operation log when the
/// file exists, and the operation log itself.
fn removal_context() -> Result<RemovalContext, String> {
    let profile = std::env::var_os("USERPROFILE")
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "USERPROFILE is not set".to_owned())?;
    let exclusion_file = Path::new(&profile)
        .join(".config")
        .join("upkeepme")
        .join("exclusions.txt");
    RemovalContext::from_real(&exclusion_file).map_err(|err| err.to_string())
}

impl Default for SafetyLeftoverDoor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use platform::{RegistryKeyAddress, RegistryView};

    fn key() -> UninstallKey {
        UninstallKey {
            hive: RegistryHive::LocalMachine,
            view: RegistryView::View64,
            subkey: "acme".to_owned(),
        }
    }

    fn present(
        display_name: Option<&str>,
        uninstall_string: Option<&str>,
        quiet_uninstall_string: Option<&str>,
    ) -> UninstallEntryState {
        UninstallEntryState::Present {
            display_name: display_name.map(str::to_owned),
            uninstall_string: uninstall_string.map(str::to_owned),
            quiet_uninstall_string: quiet_uninstall_string.map(str::to_owned),
        }
    }

    #[test]
    fn a_not_found_entry_is_gone() {
        assert!(check_entry_gone(&UninstallEntryState::NotFound, &key()).is_ok());
    }

    #[test]
    fn a_present_entry_with_a_name_and_a_command_is_still_present() {
        let err =
            check_entry_gone(&present(Some("Acme"), Some("unins.exe"), None), &key()).unwrap_err();
        assert!(err.contains("still present"), "{err}");
        // A quiet-only command counts as a command too.
        assert!(
            check_entry_gone(&present(Some("Acme"), None, Some("unins.exe /S")), &key()).is_err()
        );
    }

    #[test]
    fn an_entry_with_no_name_or_no_command_counts_as_gone() {
        assert!(check_entry_gone(&present(None, Some("unins.exe"), None), &key()).is_ok());
        assert!(check_entry_gone(&present(Some("Acme"), None, None), &key()).is_ok());
        assert!(check_entry_gone(&present(Some("  "), Some("unins.exe"), None), &key()).is_ok());
    }

    #[test]
    fn a_current_user_registry_request_is_refused_before_any_read() {
        // The guard is first: this returns without reading
        // the registry or building a removal context.
        let request = LeftoverRegistryRequest {
            address: RegistryKeyAddress {
                hive: RegistryHive::CurrentUser,
                view: RegistryView::View64,
                subpath: r"SOFTWARE\Acme".to_owned(),
            },
            item: LeftoverRegistryItem::Key,
            uninstall_key: key(),
        };
        let err = SafetyLeftoverDoor::new()
            .remove_registry(&request)
            .unwrap_err();
        assert!(err.contains("not in the machine's registry"), "{err}");
    }
}
