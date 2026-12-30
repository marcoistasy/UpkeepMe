//! The removal work behind the public door in
//! [`crate::removal`]: the deepest-first single-entry removal,
//! the Recycle Bin move, and the no-follow walk that records
//! each entry's size. These functions return outcomes with
//! `log_written` unset; the public wrappers in `removal.rs`
//! write the operation-log record and set it, so a removal
//! is logged exactly once, here or never twice.

use crate::Purpose;
use crate::removal::{
    RemovalContext, RemovalError, RemovalKind, RemovalOutcome, TreeEntry, ValidatedTree,
};
use crate::removal_error::{CancelSignal, OwnerGuard};
use crate::removal_walk::{
    EntryKind, check_now, ensure_owner_may_remove, leaf_identity, metadata_kind, recheck_snapshot,
};
use platform::file_identity::snapshot;

/// Wrap a failure during the removal with the progress made
/// so far, so the caller learns how many entries went, the
/// total, the bytes removed, where it stopped and why.
pub(crate) fn partial(
    removed: usize,
    total: usize,
    bytes_removed: Option<u64>,
    stopped_at: &str,
    cause: RemovalError,
) -> RemovalError {
    RemovalError::PartialFailure {
        removed,
        total,
        bytes_removed,
        stopped_at: stopped_at.to_owned(),
        cause: Box::new(cause),
    }
}

/// Add one entry's size to a running total. A link or a
/// size that could not be read makes the whole total unknown
/// (`None`), never zero; directories contribute nothing,
/// because their files are entries of their own.
pub(crate) fn accumulate(bytes: &mut Option<u64>, size: Option<u64>) {
    match (*bytes, size) {
        (Some(total), Some(add)) => {
            *bytes = total.checked_add(add);
        }
        _ => *bytes = None,
    }
}

/// The total size of a validated tree: the root file, if
/// it is one, plus every entry. A link anywhere makes the
/// total unknown; directories contribute nothing.
pub(crate) fn total_size(
    entries: &[TreeEntry],
    root_is_link: bool,
    root_is_file: bool,
    root_size: Option<u64>,
) -> Option<u64> {
    if root_is_link {
        return None;
    }
    let mut bytes = Some(0);
    if root_is_file {
        accumulate(&mut bytes, root_size);
    }
    for entry in entries {
        if !entry.is_directory {
            accumulate(&mut bytes, entry.size);
        }
    }
    bytes
}

/// Remove a tree validated by [`crate::removal::validate_tree`],
/// deepest first, one entry at a time, rechecking protection,
/// exclusions and identity immediately before each entry and
/// before the root, under the purpose stored in the tree. The
/// first failure stops the removal as a
/// [`RemovalError::PartialFailure`]: entries already removed
/// stay removed, the rest and the root stay.
#[allow(clippy::disallowed_methods)]
pub(crate) fn remove_validated_tree_inner(
    ctx: &RemovalContext,
    tree: &ValidatedTree,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> Result<RemovalOutcome, RemovalError> {
    let total = tree.entries().len() + 1;
    let mut bytes_removed: Option<u64> = Some(0);
    if cancel.cancelled() {
        return Err(partial(
            0,
            total,
            Some(0),
            tree.path(),
            RemovalError::Cancelled {
                path: tree.path().to_owned(),
            },
        ));
    }
    if let Err(err) = check_now(ctx, tree.path(), tree.purpose()) {
        return Err(partial(0, total, Some(0), tree.path(), err));
    }
    if let Err(err) = recheck_snapshot(tree.root_snapshot()) {
        return Err(partial(0, total, Some(0), tree.path(), err));
    }
    if let Err(err) = ensure_owner_may_remove(owner, tree.path()) {
        return Err(partial(0, total, Some(0), tree.path(), err));
    }
    // A child's path is strictly longer than its parent's, so
    // length descending is deepest first.
    let mut ordered: Vec<&TreeEntry> = tree.entries().iter().collect();
    ordered.sort_by_key(|entry| std::cmp::Reverse(entry.path.len()));
    let mut removed = 0;
    for entry in ordered {
        if cancel.cancelled() {
            return Err(partial(
                removed,
                total,
                bytes_removed,
                &entry.path,
                RemovalError::Cancelled {
                    path: entry.path.clone(),
                },
            ));
        }
        // The owner may have started since the check above, so
        // re-prove it is not running just before each entry.
        if let Err(err) = ensure_owner_may_remove(owner, &entry.path) {
            return Err(partial(removed, total, bytes_removed, &entry.path, err));
        }
        if let Err(err) = check_now(ctx, &entry.path, tree.purpose()) {
            return Err(partial(removed, total, bytes_removed, &entry.path, err));
        }
        if let Err(err) = recheck_snapshot(&entry.snapshot) {
            return Err(partial(removed, total, bytes_removed, &entry.path, err));
        }
        let leaf = match leaf_identity(&entry.snapshot) {
            Ok(leaf) => leaf,
            Err(err) => return Err(partial(removed, total, bytes_removed, &entry.path, err)),
        };
        if let Err(err) = platform::delete_entry(&entry.path, leaf) {
            return Err(partial(
                removed,
                total,
                bytes_removed,
                &entry.path,
                err.into(),
            ));
        }
        if !entry.is_directory {
            accumulate(&mut bytes_removed, entry.size);
        }
        removed += 1;
    }
    if cancel.cancelled() {
        return Err(partial(
            removed,
            total,
            bytes_removed,
            tree.path(),
            RemovalError::Cancelled {
                path: tree.path().to_owned(),
            },
        ));
    }
    if let Err(err) = ensure_owner_may_remove(owner, tree.path()) {
        return Err(partial(removed, total, bytes_removed, tree.path(), err));
    }
    if let Err(err) = check_now(ctx, tree.path(), tree.purpose()) {
        return Err(partial(removed, total, bytes_removed, tree.path(), err));
    }
    if let Err(err) = recheck_snapshot(tree.root_snapshot()) {
        return Err(partial(removed, total, bytes_removed, tree.path(), err));
    }
    let leaf = match leaf_identity(tree.root_snapshot()) {
        Ok(leaf) => leaf,
        Err(err) => return Err(partial(removed, total, bytes_removed, tree.path(), err)),
    };
    if let Err(err) = platform::delete_entry(tree.path(), leaf) {
        return Err(partial(
            removed,
            total,
            bytes_removed,
            tree.path(),
            err.into(),
        ));
    }
    if tree.root_is_link() {
        // A link removed as only the link has no file size.
        bytes_removed = None;
    } else if tree.root_is_file() {
        accumulate(&mut bytes_removed, tree.root_size());
    }
    removed += 1;
    Ok(RemovalOutcome {
        path: tree.path().to_owned(),
        kind: RemovalKind::DeletePermanently,
        entries_removed: removed,
        bytes_freed: bytes_removed,
        bytes_recycled: None,
        recycled_to: None,
        log_written: false,
    })
}

/// The production recycle: [`remove_recycle_inner`] with
/// the real `platform::recycle`. Kept here so the lint's
/// allowed call stays inside the door's own functions.
#[allow(clippy::disallowed_methods)]
pub(crate) fn remove_recycle(
    ctx: &RemovalContext,
    path: &str,
    purpose: Purpose,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> Result<RemovalOutcome, RemovalError> {
    remove_recycle_inner(ctx, path, purpose, owner, cancel, &platform::recycle)
}

/// Recycle one item as one shell item, re-validating a
/// directory in full first. The owner check runs after the
/// walk. A failure keeps the item: there is no fallback to
/// permanent deletion. The size is recorded during the
/// walk for a directory, and from the leaf's metadata for
/// a file; a link or an unreadable size is unknown.
#[allow(clippy::disallowed_methods)]
pub(crate) fn remove_recycle_inner(
    ctx: &RemovalContext,
    path: &str,
    purpose: Purpose,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
    recycle: &dyn Fn(&str, &platform::PathSnapshot) -> Result<String, platform::PlatformError>,
) -> Result<RemovalOutcome, RemovalError> {
    check_now(ctx, path, purpose)?;
    // The leaf flag off: recycling a link would act on its
    // target, so a link root refuses here (rule 6).
    let root_snapshot = snapshot(path, false)?;
    let (kind, size) = metadata_kind(&root_snapshot.path)?;
    let bytes_recycled = if kind == EntryKind::Directory {
        // A directory is re-validated in full before the
        // shell call, as Mole rebinds the tree before moving
        // it. A failure keeps the item.
        let validated = crate::removal::validate_tree(ctx, path, purpose, cancel)?;
        let bytes = validated.total_size();
        recheck_snapshot(&root_snapshot)?;
        bytes
    } else {
        size
    };
    check_now(ctx, &root_snapshot.path, purpose)?;
    // The owner check runs after the walk, not before it.
    ensure_owner_may_remove(owner, &root_snapshot.path)?;
    if cancel.cancelled() {
        return Err(RemovalError::Cancelled {
            path: root_snapshot.path.clone(),
        });
    }
    // No fallback: if the recycle call fails, this returns
    // the error and the item stays. `recycle` is a parameter
    // only so a test can make it fail deterministically; the
    // production caller passes `platform::recycle`.
    let recycled_to = recycle(&root_snapshot.path, &root_snapshot)?;
    Ok(RemovalOutcome {
        path: root_snapshot.path,
        kind: RemovalKind::Recycle,
        entries_removed: 1,
        bytes_freed: None,
        bytes_recycled,
        recycled_to: Some(recycled_to),
        log_written: false,
    })
}
