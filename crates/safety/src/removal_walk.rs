//! The no-follow walk, the tree validation built on it, and
//! the logging wrappers around the removal work in
//! [`crate::removal_impl`]: listing a tree without
//! descending into links, recording each entry's size, and
//! writing the operation-log record for a removal.

use crate::Purpose;
use crate::check::check_path_with_forms;
use crate::op_log::LogAction;
use crate::removal::{RemovalContext, RemovalError, RemovalOutcome, TreeEntry, ValidatedTree};
use crate::removal_error::{CancelSignal, OwnerGuard};
use platform::file_identity::{snapshot, snapshot_still_matches};
use platform::{FileIdentity, PathSnapshot, PlatformError};
use std::path::Path;

/// List `root` without following links, checking and binding
/// each child, and recording its size. Uses an explicit
/// stack instead of recursion. Links are listed as leaves
/// and never descended into (rule 6); a real directory is
/// pushed onto the stack only after its own check and
/// binding pass. Cancellation is checked for every
/// directory and every entry. The checker is supplied by the
/// caller: the standard door checks every entry with
/// [`check_now`]; the program-folder recycle checks with the
/// except-Program-Files variant, and nothing else changes.
pub(crate) fn walk(
    _ctx: &RemovalContext,
    root: &str,
    purpose: Purpose,
    cancel: &dyn CancelSignal,
    entries: &mut Vec<TreeEntry>,
    check: &dyn Fn(&str, Purpose) -> Result<(), RemovalError>,
) -> Result<(), RemovalError> {
    let mut stack: Vec<String> = vec![root.to_owned()];
    while let Some(dir) = stack.pop() {
        if cancel.cancelled() {
            return Err(RemovalError::Cancelled { path: dir });
        }
        let read = std::fs::read_dir(&dir).map_err(|err| io_error("list directory", &dir, err))?;
        for item in read {
            let item = item.map_err(|err| io_error("list directory", &dir, err))?;
            let file_name = item.file_name();
            let Some(name) = file_name.to_str() else {
                return Err(PlatformError::new("read directory entry name", &dir).into());
            };
            let child = format!("{dir}\\{name}");
            if cancel.cancelled() {
                return Err(RemovalError::Cancelled { path: child });
            }
            check(&child, purpose)?;
            let child_snapshot = snapshot(&child, true)?;
            let (kind, size) = metadata_kind(&child)?;
            entries.push(TreeEntry {
                path: child.clone(),
                snapshot: child_snapshot,
                is_directory: kind == EntryKind::Directory,
                size,
            });
            if kind == EntryKind::Directory {
                stack.push(child);
            }
        }
    }
    Ok(())
}

/// The kind of an entry as itself, never through a link.
#[derive(PartialEq)]
pub(crate) enum EntryKind {
    File,
    Directory,
    Link,
}

/// Read an entry's kind and, for a regular file, its byte
/// length, from its own metadata. A symlink is a link
/// whatever it points at; only the no-follow metadata call
/// can tell. A directory or a link has no file size here:
/// `None`, unknown, never zero.
pub(crate) fn metadata_kind(path: &str) -> Result<(EntryKind, Option<u64>), RemovalError> {
    let metadata = std::fs::symlink_metadata(Path::new(path))
        .map_err(|err| io_error("read entry kind", path, err))?;
    Ok(if metadata.file_type().is_symlink() {
        (EntryKind::Link, None)
    } else if metadata.is_dir() {
        (EntryKind::Directory, None)
    } else {
        (EntryKind::File, Some(metadata.len()))
    })
}

/// The leaf identity a snapshot bound for its path.
pub(crate) fn leaf_identity(snapshot: &PathSnapshot) -> Result<&FileIdentity, RemovalError> {
    snapshot
        .entries
        .last()
        .map(|entry| &entry.identity)
        .ok_or_else(|| RemovalError::Changed {
            path: snapshot.path.clone(),
        })
}

/// Rule 11: block unless the guard proves the owner is not
/// running. An unreadable process list (`None`) counts as
/// running, exactly like `Some(true)`.
pub(crate) fn ensure_owner_may_remove(
    owner: OwnerGuard<'_>,
    path: &str,
) -> Result<(), RemovalError> {
    if let OwnerGuard::Check(guard) = owner
        && guard.owner_running() != Some(false)
    {
        return Err(RemovalError::OwnerRunning {
            path: path.to_owned(),
        });
    }
    Ok(())
}

pub(crate) fn check_now(
    ctx: &RemovalContext,
    path: &str,
    purpose: Purpose,
) -> Result<(), RemovalError> {
    use crate::check::check_path_with_forms;
    Ok(check_path_with_forms(
        path,
        purpose,
        ctx.forms(),
        ctx.exclusions(),
    )?)
}

pub(crate) fn recheck_snapshot(snapshot: &PathSnapshot) -> Result<(), RemovalError> {
    if snapshot_still_matches(snapshot) {
        Ok(())
    } else {
        Err(RemovalError::Changed {
            path: snapshot.path.clone(),
        })
    }
}

/// Turn an `std::io::Error` into a `platform` error carrying
/// its Windows code when the error has one, so every removal
/// error keeps the same shape.
pub(crate) fn io_error(operation: &'static str, path: &str, err: std::io::Error) -> RemovalError {
    match err.raw_os_error().and_then(|code| u32::try_from(code).ok()) {
        Some(code) => PlatformError::with_code(operation, path, code).into(),
        None => PlatformError::new(operation, path).into(),
    }
}

/// Walk `path` without following links, check every entry
/// against protection and exclusions, record each entry's
/// size, and bind every entry and the root to its identity
/// chain. Deletes nothing. A file or a link validates as a
/// tree with no entries; a directory's entries list links
/// as leaves and never descend into them (rule 6). Any
/// refused or unverifiable entry fails the whole walk, so
/// a caller never acts on a partial listing. The purpose
/// is stored in the returned tree. Validation writes no
/// log record: only a removal does.
pub fn validate_tree(
    ctx: &RemovalContext,
    path: &str,
    purpose: Purpose,
    cancel: &dyn CancelSignal,
) -> Result<ValidatedTree, RemovalError> {
    if cancel.cancelled() {
        return Err(RemovalError::Cancelled {
            path: path.to_owned(),
        });
    }
    check_path_with_forms(path, purpose, ctx.forms(), ctx.exclusions())?;
    // The leaf may be a link (Mole binds the walk root with
    // the leaf flag on); an ancestor link always refuses
    // (rule 6).
    let root_snapshot = snapshot(path, true)?;
    let root_path = root_snapshot.path.clone();
    let (kind, size) = metadata_kind(&root_path)?;
    if kind != EntryKind::Directory {
        return Ok(ValidatedTree::new(
            root_path,
            root_snapshot,
            kind == EntryKind::Link,
            kind == EntryKind::File,
            size,
            Vec::new(),
            purpose,
        ));
    }
    let mut entries = Vec::new();
    walk(
        ctx,
        &root_path,
        purpose,
        cancel,
        &mut entries,
        &|path, purpose| check_now(ctx, path, purpose),
    )?;
    Ok(ValidatedTree::new(
        root_path,
        root_snapshot,
        false,
        false,
        None,
        entries,
        purpose,
    ))
}

pub(crate) fn finish_recycle(
    ctx: &RemovalContext,
    path: &str,
    result: Result<RemovalOutcome, RemovalError>,
) -> Result<RemovalOutcome, RemovalError> {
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
            // Nothing was recycled, so no bytes are reported.
            record_error(ctx, path, &err, 0, 1);
            Err(err)
        }
    }
}

/// Remove a tree validated by [`validate_tree`], deepest
/// first, one entry at a time. Each entry and the root are
/// rechecked for protection, exclusions and identity
/// immediately before their removal, under the purpose
/// stored in the tree, and the owner guard is consulted
/// before any entry goes. The first failure stops the
/// removal as a [`RemovalError::PartialFailure`]: entries
/// already removed stay removed, the rest and the root
/// stay. A root that gained a file since the walk
/// therefore fails at the root and stays, with the new
/// file in it (rule 9). Exactly one operation-log record
/// is written, including a partial failure, which says so.
pub fn remove_validated_tree(
    ctx: &RemovalContext,
    tree: &ValidatedTree,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> Result<RemovalOutcome, RemovalError> {
    let result = crate::removal_impl::remove_validated_tree_inner(ctx, tree, owner, cancel);
    match result {
        Ok(mut outcome) => {
            outcome.log_written = ctx.record_operation(
                LogAction::Removed,
                &outcome.path,
                outcome.bytes_freed,
                outcome.entries_removed,
                outcome.entries_removed,
                "ok".to_owned(),
            );
            Ok(outcome)
        }
        Err(RemovalError::PartialFailure {
            removed,
            total,
            bytes_removed,
            stopped_at,
            cause,
        }) => {
            let detail = format!(
                "partial failure: removed {removed} of {total} entries, stopped at {stopped_at}: {cause}"
            );
            // A partial failure is a failure, but a refusal
            // or owner block before any entry went is a
            // skip: nothing was removed and nothing failed
            // to remove.
            let action = if removed == 0
                && matches!(
                    &*cause,
                    RemovalError::Refused(_)
                        | RemovalError::OwnerRunning { .. }
                        | RemovalError::Cancelled { .. }
                ) {
                LogAction::Skipped
            } else {
                LogAction::Failed
            };
            ctx.record_operation(action, tree.path(), bytes_removed, removed, total, detail);
            Err(RemovalError::PartialFailure {
                removed,
                total,
                bytes_removed,
                stopped_at,
                cause,
            })
        }
        Err(err) => {
            record_error(ctx, tree.path(), &err, 0, 0);
            Err(err)
        }
    }
}

/// Log a failure that removed nothing, as a skip for a
/// refusal, owner block or cancellation and as a failure
/// for anything else. The record's path is the one the
/// caller asked for; the size stays unknown.
pub(crate) fn record_error(
    ctx: &RemovalContext,
    path: &str,
    err: &RemovalError,
    removed: usize,
    total: usize,
) {
    let action = match err {
        RemovalError::Refused(_)
        | RemovalError::OwnerRunning { .. }
        | RemovalError::Cancelled { .. } => LogAction::Skipped,
        _ => LogAction::Failed,
    };
    ctx.record_operation(action, path, None, removed, total, err.to_string());
}
