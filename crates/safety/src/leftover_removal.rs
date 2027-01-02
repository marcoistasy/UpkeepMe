//! Removing the leftovers the user ticked, in a second,
//! separate step (step 5p).
//!
//! This module decides nothing new: it re-runs, immediately
//! before acting on each item, the check that made the item
//! tickable, and then hands the item to the one door that may
//! touch it. A file or a folder outside Program Files goes
//! through [`check_leftover_folder`] (step 5m) and then the
//! standard recycle door, which re-validates the tree and
//! re-binds every entry before calling the shell. A folder
//! in Program Files goes through [`check_program_folder`]
//! with [`ProgramFolderClaim::Leftover`] and then
//! [`recycle_program_folder`], which repeats the ownership
//! check and the inventory fingerprint before recycling.
//! A registry item goes through [`remove_registry_item`]
//! (step 5o) with the finished step 5n backup taken when
//! the item was shown, so a change since then is caught by
//! that door's re-read. Every item also carries the
//! identity snapshot taken when it was shown: a file or
//! folder whose identity no longer matches is kept, even
//! when a fresh check would pass on the replacement.
//!
//! A failure keeps the item: there is no fallback from a
//! failed recycle to a permanent delete, and one item's
//! failure does not stop the others. The report counts
//! recycled and removed items separately and reports bytes
//! moved to the Recycle Bin only. Recycled bytes are never
//! counted as freed space: a recycle frees nothing yet,
//! and [`RemovalOutcome::bytes_freed`] is always `None` for
//! one. The doors write their own operation-log records;
//! this module writes none.

use std::sync::Arc;

use crate::Purpose;
#[cfg(test)]
use crate::leftover_folder::check_leftover_folder_for_test;
use crate::leftover_folder::{LeftoverFolderRefusal, check_leftover_folder};
#[cfg(test)]
use crate::program_folder::check_program_folder_for_test;
use crate::program_folder::{
    InventorySource, ProgramFolderClaim, ProgramFolderPermission, ProgramFolderRefusal,
    check_program_folder,
};
use crate::program_folder_recycle::recycle_program_folder_with_recycle;
use crate::registry_backup::RegistryBackup;
use crate::registry_removal::remove_registry_item;
use crate::removal::RemovalContext;
use crate::removal_error::{CancelSignal, OwnerGuard};
use crate::removal_impl::remove_recycle_inner;
use crate::removal_walk::finish_recycle;
use platform::{PathSnapshot, UninstallKey, snapshot_still_matches};
use upkeepme_core::leftovers::LeftoverKind;

/// One ticked leftover, as it was shown, ready for the
/// second step. The caller takes the snapshot (and, for a
/// registry item, the backup) when the list is shown; this
/// module never trusts a fresh reading of what was shown.
pub enum LeftoverRequest {
    /// A file or a folder on disk. `shown` is the identity
    /// snapshot taken when the item was shown. A folder
    /// below Program Files needs the app's uninstall key
    /// to prove the entry is gone; a folder elsewhere may
    /// carry one too, and it is checked there as well.
    FileSystem {
        /// `LeftoverKind::File` or `LeftoverKind::Folder`.
        /// Any other kind belongs in a [`LeftoverRequest::Registry`].
        kind: LeftoverKind,
        /// The path as shown.
        path: String,
        /// The identity snapshot taken when the item was shown.
        shown: PathSnapshot,
        /// The removed app's uninstall key, when known.
        uninstall_key: Option<UninstallKey>,
    },
    /// One registry key or value, with the finished step 5n
    /// backup taken when the item was shown. The backup is
    /// the only thing [`remove_registry_item`] takes, so no
    /// backup means no removal.
    Registry {
        /// The backup taken when the item was shown.
        backup: RegistryBackup,
    },
}

impl LeftoverRequest {
    /// A file-system request for `path`, with `shown` the
    /// snapshot taken when the list was shown.
    pub fn file_system(
        kind: LeftoverKind,
        path: impl Into<String>,
        shown: PathSnapshot,
        uninstall_key: Option<UninstallKey>,
    ) -> Self {
        Self::FileSystem {
            kind,
            path: path.into(),
            shown,
            uninstall_key,
        }
    }

    /// A registry request carrying the backup taken when
    /// the item was shown.
    pub fn registry(backup: RegistryBackup) -> Self {
        Self::Registry { backup }
    }
}

/// What happened to one ticked leftover. A kept item
/// carries the reason it was kept, in the door's own
/// words, so the caller can say so.
#[derive(Debug)]
pub enum LeftoverItemOutcome {
    /// Recycled to the Recycle Bin as one shell item.
    /// `bytes_freed` is always `None`: a recycle frees
    /// nothing yet.
    Recycled(crate::removal::RemovalOutcome),
    /// A registry item removed through step 5o.
    RegistryRemoved(crate::registry_removal::RegistryRemovalOutcome),
    /// Kept: changed since it was shown, refused by a
    /// fresh check, in use, or the recycle failed.
    Kept {
        /// The path or registry target that was kept.
        target: String,
        /// Why it was kept.
        reason: String,
    },
}

/// The result of one [`remove_leftovers`] run, in request
/// order. There is no freed-space total: recycled items
/// go to the Recycle Bin and free nothing yet, so only
/// `bytes_recycled` is reported.
#[derive(Debug)]
pub struct LeftoverRemovalReport {
    /// One outcome per request, in request order.
    pub results: Vec<LeftoverItemOutcome>,
    /// How many items were recycled to the Recycle Bin.
    pub recycled: usize,
    /// How many registry items were removed through step 5o.
    pub registry_removed: usize,
    /// How many items were kept.
    pub kept: usize,
    /// Bytes moved to the Recycle Bin, or `None` when a
    /// recycled item's size was unknown. Never a freed
    /// total.
    pub bytes_recycled: Option<u64>,
}

/// Remove every ticked leftover, rechecking each one
/// immediately before acting on it. A failure on one item
/// keeps that item and does not stop the others; the
/// doors write their own operation-log records. The
/// production recycle is `platform::recycle`.
#[allow(clippy::disallowed_methods)]
pub fn remove_leftovers(
    ctx: &RemovalContext,
    requests: Vec<LeftoverRequest>,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> LeftoverRemovalReport {
    remove_leftovers_with_recycle(ctx, requests, owner, cancel, &platform::recycle)
}

/// [`remove_leftovers`] with the recycle call supplied,
/// as the other doors take it: production passes
/// `platform::recycle`, and a test can make the call fail
/// deterministically to prove there is no fallback to a
/// permanent delete. The checks and logging are identical.
pub(crate) fn remove_leftovers_with_recycle(
    ctx: &RemovalContext,
    requests: Vec<LeftoverRequest>,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
    recycle: &dyn Fn(&str, &PathSnapshot) -> Result<String, platform::PlatformError>,
) -> LeftoverRemovalReport {
    run(ctx, requests, owner, cancel, recycle, None)
}

/// Test-only form of [`remove_leftovers_with_recycle`]
/// with the registered-app inventory supplied, so a
/// Program Files leftover can be tested without reading
/// the real registry. Production always passes `None`
/// and reads the real inventory.
#[cfg(test)]
pub(crate) fn remove_leftovers_with_recycle_and_inventory(
    ctx: &RemovalContext,
    requests: Vec<LeftoverRequest>,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
    recycle: &dyn Fn(&str, &PathSnapshot) -> Result<String, platform::PlatformError>,
    inventory: Arc<dyn InventorySource>,
) -> LeftoverRemovalReport {
    run(ctx, requests, owner, cancel, recycle, Some(inventory))
}

fn run(
    ctx: &RemovalContext,
    requests: Vec<LeftoverRequest>,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
    recycle: &dyn Fn(&str, &PathSnapshot) -> Result<String, platform::PlatformError>,
    inventory: Option<Arc<dyn InventorySource>>,
) -> LeftoverRemovalReport {
    let mut results = Vec::with_capacity(requests.len());
    let mut bytes_recycled: Option<u64> = Some(0);
    let mut recycled = 0;
    let mut registry_removed = 0;
    let mut kept = 0;
    let action = Action {
        owner,
        cancel,
        recycle,
        inventory,
    };
    for request in requests {
        let outcome = remove_one(ctx, request, &action);
        match &outcome {
            LeftoverItemOutcome::Recycled(removal) => {
                recycled += 1;
                bytes_recycled = match (bytes_recycled, removal.bytes_recycled) {
                    (Some(total), Some(bytes)) => total.checked_add(bytes),
                    _ => None,
                };
            }
            LeftoverItemOutcome::RegistryRemoved(_) => registry_removed += 1,
            LeftoverItemOutcome::Kept { .. } => kept += 1,
        }
        results.push(outcome);
    }
    LeftoverRemovalReport {
        results,
        recycled,
        registry_removed,
        kept,
        bytes_recycled,
    }
}

/// The owner guard, cancel signal and recycle call shared
/// by every item in one run. `inventory` is `Some` only
/// in tests, which supply a fake registered-app list;
/// production reads the real one.
struct Action<'a> {
    owner: OwnerGuard<'a>,
    cancel: &'a dyn CancelSignal,
    recycle: &'a dyn Fn(&str, &PathSnapshot) -> Result<String, platform::PlatformError>,
    inventory: Option<Arc<dyn InventorySource>>,
}

fn remove_one(
    ctx: &RemovalContext,
    request: LeftoverRequest,
    action: &Action<'_>,
) -> LeftoverItemOutcome {
    match request {
        LeftoverRequest::Registry { backup } => match remove_registry_item(ctx, &backup) {
            Ok(outcome) => LeftoverItemOutcome::RegistryRemoved(outcome),
            Err(err) => LeftoverItemOutcome::Kept {
                target: backup.target.clone(),
                reason: err.to_string(),
            },
        },
        LeftoverRequest::FileSystem {
            kind,
            path,
            shown,
            uninstall_key,
        } => remove_file_system(ctx, kind, &path, &shown, uninstall_key, action),
    }
}

fn remove_file_system(
    ctx: &RemovalContext,
    kind: LeftoverKind,
    path: &str,
    shown: &PathSnapshot,
    uninstall_key: Option<UninstallKey>,
    action: &Action<'_>,
) -> LeftoverItemOutcome {
    if !matches!(kind, LeftoverKind::File | LeftoverKind::Folder) {
        return kept(path, "registry item given as a file-system request");
    }
    // The shown identity first: a replaced file or folder
    // is not the reviewed target, whatever a fresh check
    // would say about the replacement.
    if !snapshot_still_matches(shown) {
        return kept_changed(path);
    }
    if kind == LeftoverKind::Folder {
        if let Some(key) = &uninstall_key {
            // A Program Files folder may only go through
            // its permission, whose own recheck repeats
            // the ownership proof before recycling.
            if let Ok(permission) = mint_permission(ctx, path, key, &action.inventory) {
                // A permission was minted, so the folder
                // is in Program Files and goes only through
                // the permission's own recycle.
                if permission.snapshot() != shown || !snapshot_still_matches(shown) {
                    return kept_changed(path);
                }
                return match recycle_program_folder_with_recycle(
                    ctx,
                    permission,
                    action.owner,
                    action.cancel,
                    action.recycle,
                ) {
                    Ok(outcome) => LeftoverItemOutcome::Recycled(outcome),
                    Err(err) => kept(path, &err.to_string()),
                };
            }
            // Not permitted as a Program Files folder:
            // fall through to the leftover-folder gate,
            // which re-runs the same proof and names the
            // refusal (and refuses a Program Files folder
            // whose entry is still present).
        }
        match check_leftover_folder_with(ctx, path, uninstall_key.as_ref(), &action.inventory) {
            Ok(()) => {}
            Err(err) => return kept(path, &err.to_string()),
        }
        if !snapshot_still_matches(shown) {
            return kept_changed(path);
        }
    }
    recycle_plain(ctx, path, action)
}

/// Recycle one file or one non-Program-Files folder
/// through the standard door, which re-validates the
/// tree and re-binds every entry immediately before the
/// shell call. A failure keeps the item and is logged by
/// the door; there is no fallback to deletion.
fn recycle_plain(ctx: &RemovalContext, path: &str, action: &Action<'_>) -> LeftoverItemOutcome {
    let result = remove_recycle_inner(
        ctx,
        path,
        Purpose::Other,
        action.owner,
        action.cancel,
        action.recycle,
    );
    match finish_recycle(ctx, path, result) {
        Ok(outcome) => LeftoverItemOutcome::Recycled(outcome),
        Err(err) => kept(path, &err.to_string()),
    }
}

/// Mint a Program Files leftover permission, reading the
/// real inventory in production and the supplied fake in
/// tests.
#[cfg(test)]
fn mint_permission(
    ctx: &RemovalContext,
    path: &str,
    key: &UninstallKey,
    inventory: &Option<Arc<dyn InventorySource>>,
) -> Result<ProgramFolderPermission, ProgramFolderRefusal> {
    match inventory {
        Some(source) => check_program_folder_for_test(
            ctx,
            path,
            ProgramFolderClaim::Leftover {
                registry_key: key.clone(),
            },
            source.clone(),
        ),
        None => check_program_folder(
            ctx,
            path,
            ProgramFolderClaim::Leftover {
                registry_key: key.clone(),
            },
        ),
    }
}

/// Mint a Program Files leftover permission against the
/// real registered-app inventory.
#[cfg(not(test))]
fn mint_permission(
    ctx: &RemovalContext,
    path: &str,
    key: &UninstallKey,
    _inventory: &Option<Arc<dyn InventorySource>>,
) -> Result<ProgramFolderPermission, ProgramFolderRefusal> {
    check_program_folder(
        ctx,
        path,
        ProgramFolderClaim::Leftover {
            registry_key: key.clone(),
        },
    )
}

/// The step 5m leftover-folder gate, reading the real
/// inventory in production and the supplied fake in
/// tests.
#[cfg(test)]
fn check_leftover_folder_with(
    ctx: &RemovalContext,
    path: &str,
    key: Option<&UninstallKey>,
    inventory: &Option<Arc<dyn InventorySource>>,
) -> Result<(), LeftoverFolderRefusal> {
    match inventory {
        Some(source) => check_leftover_folder_for_test(ctx, path, key, source.clone()),
        None => check_leftover_folder(ctx, path, key),
    }
}

/// The step 5m leftover-folder gate against the real
/// registered-app inventory.
#[cfg(not(test))]
fn check_leftover_folder_with(
    ctx: &RemovalContext,
    path: &str,
    key: Option<&UninstallKey>,
    _inventory: &Option<Arc<dyn InventorySource>>,
) -> Result<(), LeftoverFolderRefusal> {
    check_leftover_folder(ctx, path, key)
}

fn kept_changed(path: &str) -> LeftoverItemOutcome {
    LeftoverItemOutcome::Kept {
        target: path.to_owned(),
        reason: format!("changed since the list was shown: {path}"),
    }
}

fn kept(path: &str, reason: &str) -> LeftoverItemOutcome {
    LeftoverItemOutcome::Kept {
        target: path.to_owned(),
        reason: reason.to_owned(),
    }
}
