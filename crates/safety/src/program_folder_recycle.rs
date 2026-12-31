//! Recycle one program folder through a permission.
//!
//! [`recycle_program_folder`] is the only consumer of a
//! [`ProgramFolderPermission`], and it takes the permission
//! by value: there is no other way to recycle a folder
//! below Program Files, and no way to delete one
//! permanently through this path. It repeats the full
//! ownership check immediately before recycling, compares
//! the registered-app inventory fingerprint and the folder's
//! identity with what the permission was checked against,
//! and only then walks the folder with the
//! except-Program-Files check (see
//! `check_path_with_forms_except_trees`): Windows
//! Defender, protected segments, exclusions, links,
//! identity, the running-app check and the operation log
//! all still apply, exactly as in the standard door. A
//! failed recycle keeps the folder: there is no fallback
//! to permanent deletion.

use crate::Purpose;
use crate::check::{check_path_with_forms_except_trees, program_file_forms};
use crate::op_log::LogAction;
use crate::program_folder::{
    ProgramFolderPermission, ProgramFolderRefusal, recheck_program_folder,
};
use crate::removal::{RemovalContext, RemovalError, RemovalKind, RemovalOutcome, ValidatedTree};
use crate::removal_error::{CancelSignal, OwnerGuard};
use crate::removal_walk::{EntryKind, ensure_owner_may_remove, metadata_kind, walk};
use platform::file_identity::snapshot;
use std::fmt;

/// Why a program-folder recycle did not happen.
#[derive(Debug, PartialEq)]
pub enum ProgramFolderError {
    /// The repeated ownership check refused the folder, or
    /// the inventory changed since the permission was
    /// checked. The folder is kept.
    Refused(ProgramFolderRefusal),
    /// A door-level failure: identity changed, the owner is
    /// running, cancellation, a platform error, or a
    /// protection or exclusion refusal found while walking
    /// the folder. The folder is kept unless a partial
    /// failure says otherwise, and a recycle never falls
    /// back to deletion.
    Removal(RemovalError),
}

impl fmt::Display for ProgramFolderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(reason) => write!(f, "{reason}"),
            Self::Removal(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for ProgramFolderError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Refused(_) => None,
            Self::Removal(err) => Some(err),
        }
    }
}

impl From<ProgramFolderRefusal> for ProgramFolderError {
    fn from(reason: ProgramFolderRefusal) -> Self {
        Self::Refused(reason)
    }
}

impl From<RemovalError> for ProgramFolderError {
    fn from(err: RemovalError) -> Self {
        Self::Removal(err)
    }
}

impl From<platform::PlatformError> for ProgramFolderError {
    fn from(err: platform::PlatformError) -> Self {
        Self::Removal(RemovalError::Platform(err))
    }
}

/// Recycle the folder a permission was checked for, or keep
/// it. The permission is consumed, the full ownership
/// check is repeated against the current registered apps
/// and uninstall entry, the folder's identity and the
/// inventory fingerprint are compared with the check that
/// minted the permission, and only then is the folder
/// walked and recycled as one shell item. Exactly one
/// operation-log record is written, by this function.
/// The production recycle: [`recycle_program_folder_with_recycle`]
/// with the real `platform::recycle`.
#[allow(clippy::disallowed_methods)]
pub fn recycle_program_folder(
    ctx: &RemovalContext,
    permission: ProgramFolderPermission,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> Result<RemovalOutcome, ProgramFolderError> {
    recycle_program_folder_with_recycle(ctx, permission, owner, cancel, &platform::recycle)
}

/// [`recycle_program_folder`] with the recycle call supplied,
/// as [`crate::removal_impl::remove_recycle_inner`] takes it:
/// production passes `platform::recycle`, and a test can make
/// the call fail deterministically to prove there is no
/// fallback to permanent deletion. The logging is identical
/// either way.
pub(crate) fn recycle_program_folder_with_recycle(
    ctx: &RemovalContext,
    permission: ProgramFolderPermission,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
    recycle: &dyn Fn(&str, &platform::PathSnapshot) -> Result<String, platform::PlatformError>,
) -> Result<RemovalOutcome, ProgramFolderError> {
    let permission_path = permission.path().to_owned();
    let result = recycle_program_folder_inner(ctx, permission, owner, cancel, recycle);
    match result {
        Ok(mut outcome) => {
            outcome.log_written = ctx.record_operation(
                LogAction::Recycled,
                &outcome.path,
                outcome.bytes_recycled,
                outcome.entries_removed,
                1,
                "ok".to_owned(),
            );
            Ok(outcome)
        }
        Err(err) => {
            record_error(ctx, &permission_path, &err);
            Err(err)
        }
    }
}

#[allow(clippy::disallowed_methods)]
fn recycle_program_folder_inner(
    ctx: &RemovalContext,
    permission: ProgramFolderPermission,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
    recycle: &dyn Fn(&str, &platform::PathSnapshot) -> Result<String, platform::PlatformError>,
) -> Result<RemovalOutcome, ProgramFolderError> {
    let path = permission.path().to_owned();
    let snapshot = permission.snapshot().clone();
    let claim = permission.claim().clone();
    let inventory = permission.inventory().clone();
    // The full ownership check again, against the current
    // registered apps and uninstall entry. A new owner, a
    // still-present entry, or a folder that has become
    // contentful keeps the folder.
    let rechecked = recheck_program_folder(ctx, &path, claim.clone(), inventory.clone())?;
    if rechecked.fingerprint() != permission.fingerprint() {
        return Err(ProgramFolderError::Refused(
            ProgramFolderRefusal::InventoryChanged { path },
        ));
    }
    if !platform::snapshot_still_matches(&snapshot) {
        return Err(RemovalError::Changed { path }.into());
    }
    let skip = program_file_forms(ctx.locations())
        .map_err(|reason| ProgramFolderError::Removal(RemovalError::Refused(reason)))?;
    let validated = validate_program_folder_tree(ctx, &path, cancel, &skip)?;
    if !platform::snapshot_still_matches(&snapshot) {
        return Err(RemovalError::Changed { path }.into());
    }
    // Repeat the whole proof immediately before recycling:
    // the walk took time, and an app may have registered, or
    // the folder may have been replaced, while it ran. The
    // ownership check, the inventory fingerprint and the
    // folder identity are all re-proved here, against the
    // permission the caller was given.
    let final_recheck = recheck_program_folder(ctx, &path, claim.clone(), inventory)?;
    if final_recheck.fingerprint() != permission.fingerprint() {
        return Err(ProgramFolderError::Refused(
            ProgramFolderRefusal::InventoryChanged { path },
        ));
    }
    if final_recheck.snapshot() != &snapshot || !platform::snapshot_still_matches(&snapshot) {
        return Err(RemovalError::Changed { path }.into());
    }
    let root_snapshot = validated.root_snapshot().clone();
    // The running-app check runs after the walk, as in the
    // standard recycle.
    ensure_owner_may_remove(owner, &root_snapshot.path)?;
    if cancel.cancelled() {
        return Err(RemovalError::Cancelled {
            path: root_snapshot.path.clone(),
        }
        .into());
    }
    // No fallback: if the recycle call fails, this returns
    // the error and the folder stays. `recycle` is a parameter
    // only so a test can make it fail deterministically; the
    // production caller passes `platform::recycle`.
    let recycled_to = recycle(&root_snapshot.path, &root_snapshot)?;
    Ok(RemovalOutcome {
        path: root_snapshot.path,
        kind: RemovalKind::Recycle,
        entries_removed: 1,
        bytes_freed: None,
        bytes_recycled: validated.total_size(),
        recycled_to: Some(recycled_to),
        log_written: false,
    })
}

/// Walk a program folder with the except-Program-Files
/// check, binding every entry to its identity as the
/// standard [`crate::removal::validate_tree`] does. The
/// root must be a real directory; a link root refuses.
fn validate_program_folder_tree(
    ctx: &RemovalContext,
    path: &str,
    cancel: &dyn CancelSignal,
    skip_trees: &[String],
) -> Result<ValidatedTree, RemovalError> {
    check_program_folder_entry(ctx, path, skip_trees)?;
    let root_snapshot = snapshot(path, false)?;
    let root_path = root_snapshot.path.clone();
    let (kind, _size) = metadata_kind(&root_path)?;
    if kind != EntryKind::Directory {
        return Err(RemovalError::Changed {
            path: root_path.clone(),
        });
    }
    let mut entries = Vec::new();
    walk(
        ctx,
        &root_path,
        Purpose::Other,
        cancel,
        &mut entries,
        &|child, _purpose| check_program_folder_entry(ctx, child, skip_trees),
    )?;
    Ok(ValidatedTree::new(
        root_path,
        root_snapshot,
        false,
        false,
        None,
        entries,
        Purpose::Other,
    ))
}

/// Check one path with the except-Program-Files variant:
/// every protection rule except the Program Files tree
/// forms themselves, plus exclusions on both spellings.
fn check_program_folder_entry(
    ctx: &RemovalContext,
    path: &str,
    skip_trees: &[String],
) -> Result<(), RemovalError> {
    Ok(check_path_with_forms_except_trees(
        path,
        Purpose::Other,
        ctx.forms(),
        ctx.exclusions(),
        skip_trees,
    )?)
}

/// Log a failed program-folder recycle as a skip when it is
/// a refusal, owner block, cancellation or identity
/// change, and as a failure otherwise. The record always
/// carries the permission's own `path`, never an empty path
/// and never a path embedded in the error: every error
/// type, including the ones that carry no path at all,
/// identifies the folder that was kept. The record's size
/// stays unknown, as in the standard door's error path.
pub(crate) fn record_error(ctx: &RemovalContext, path: &str, err: &ProgramFolderError) {
    let action = match err {
        ProgramFolderError::Refused(_) => LogAction::Skipped,
        ProgramFolderError::Removal(RemovalError::Refused(_))
        | ProgramFolderError::Removal(RemovalError::OwnerRunning { .. })
        | ProgramFolderError::Removal(RemovalError::Cancelled { .. })
        | ProgramFolderError::Removal(RemovalError::Changed { .. }) => LogAction::Skipped,
        _ => LogAction::Failed,
    };
    ctx.record_operation(action, path, None, 0, 0, err.to_string());
}
