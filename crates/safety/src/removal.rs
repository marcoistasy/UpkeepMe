//! The one delete and recycle door: PLAN section 7, rules 1, 6,
//! 8, 9, 11 and 12.
//!
//! Port of `Remove-SafeItem`, `Remove-SafeDirectoryTree`,
//! `Get-SafeDirectoryTreeItems` and `Move-MoleItemToRecycleBin` in
//! Mole's `lib/core/file_ops.ps1` (lines 652, 459, 362 and 559).
//! Mole is GPL-3.0; this is a behaviour port, not a translation.
//!
//! Every removal goes through here, through one
//! [`RemovalContext`] built once for the run. The context holds
//! the real system locations, the exclusion state and the
//! protected folder forms built from them, so a large tree is
//! checked against the forms once, not resolved again for every
//! entry. Production code builds a context only with
//! [`RemovalContext::from_real`] (the real PC plus the exclusion
//! file); a context from fake locations and hand-made exclusions
//! exists only in tests. The caller states the kind and the
//! purpose, and states the owner explicitly with
//! [`OwnerGuard`]: either no app owns the item, or which check
//! to use. A directory is walked without following links and
//! every entry is checked and bound before anything is removed,
//! then entries go one at a time, deepest first, rechecking
//! protection and identity immediately before each entry and
//! before the root. A recycle goes to the Recycle Bin only: when
//! it fails the item is kept, never deleted instead, and its
//! owner check runs after the walk, not before it. The operation
//! log (rule 13) is a later step; nothing here writes one.

use crate::Purpose;
use crate::check::ProtectedForms;
use crate::check::{build_protected_forms, check_path_with_forms};
use crate::exclusions::ExclusionState;
use crate::locations::SystemLocations;
pub use crate::removal_error::{CancelSignal, OwnerCheck, OwnerGuard, RemovalError};
use platform::file_identity::{snapshot, snapshot_still_matches};
use platform::{FileIdentity, PathSnapshot, PlatformError};
use std::path::Path;

/// What the caller wants done with a checked entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalKind {
    /// Delete permanently, one entry at a time (rule 9).
    DeletePermanently,
    /// Move to the Recycle Bin as one shell item (rule 12).
    Recycle,
}

/// Everything a removal needs, built once for the run: the
/// system locations, the exclusion state and the protected
/// folder forms built from those locations. Production code
/// can only build one with [`RemovalContext::from_real`]; a
/// context from fake locations and hand-made exclusions is
/// available to tests only.
pub struct RemovalContext {
    locations: SystemLocations,
    exclusions: ExclusionState,
    forms: ProtectedForms,
}

impl RemovalContext {
    /// Build a context from the real PC: the locations from the
    /// process environment and the exclusions from `exclusion_file`
    /// (a missing file means no user patterns). The protected
    /// folder forms are built once here, from those locations.
    pub fn from_real(exclusion_file: &Path) -> Result<Self, RemovalError> {
        let locations = SystemLocations::from_env()?;
        let exclusions = ExclusionState::load(exclusion_file, &locations);
        let forms = build_protected_forms(&locations)?;
        Ok(Self {
            locations,
            exclusions,
            forms,
        })
    }

    /// Build a context from supplied locations and exclusions.
    /// Test-only: production code must not be able to hand the
    /// door fake locations or hand-made exclusions.
    #[cfg(test)]
    pub(crate) fn for_test(
        locations: SystemLocations,
        exclusions: ExclusionState,
    ) -> Result<Self, RemovalError> {
        locations.validate()?;
        let forms = build_protected_forms(&locations)?;
        Ok(Self {
            locations,
            exclusions,
            forms,
        })
    }

    /// The locations this context was built from.
    pub fn locations(&self) -> &SystemLocations {
        &self.locations
    }

    /// The exclusion state this context was built with.
    pub fn exclusions(&self) -> &ExclusionState {
        &self.exclusions
    }
}

/// What one successful removal did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalOutcome {
    /// The normalized path that was removed.
    pub path: String,
    /// The kind that was requested.
    pub kind: RemovalKind,
    /// How many single-entry operations ran: every entry plus the
    /// root for a permanent delete, one for a recycle.
    pub entries_removed: usize,
    /// The Recycle Bin path read back after a recycle, or `None`
    /// for a permanent delete.
    pub recycled_to: Option<String>,
}

/// One entry found by [`validate_tree`], bound to its identity
/// chain. A link entry is a leaf: the walk never descends into
/// it (rule 6).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    /// The entry's path, in the spelling the walk read it with.
    pub path: String,
    /// The whole ancestor chain, leaf last.
    pub snapshot: PathSnapshot,
    /// Whether it is a real directory, never a link.
    pub is_directory: bool,
}

/// A directory (or a single file or link) checked and bound, ready
/// for [`remove_validated_tree`]. The removal rechecks every entry
/// before acting, so a tree validated earlier is still safe to
/// act on, and a change between validation and removal stops it.
///
/// The fields are private: the purpose the tree was checked
/// under is stored here, and [`remove_validated_tree`] rechecks
/// under that stored purpose, so a tree checked for cleaning
/// cannot be removed under looser rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedTree {
    /// The normalized path of the root.
    path: String,
    /// The root's whole ancestor chain, leaf last.
    root_snapshot: PathSnapshot,
    /// Whether the root itself is a link: it is then removed as
    /// a leaf, and `entries` is empty (rule 6).
    root_is_link: bool,
    /// Every descendant, in walk order. Removal re-sorts
    /// deepest first.
    entries: Vec<TreeEntry>,
    /// The purpose this tree was checked under.
    purpose: Purpose,
}

impl ValidatedTree {
    /// The normalized path of the root.
    pub fn path(&self) -> &str {
        &self.path
    }

    /// Every descendant, in walk order.
    pub fn entries(&self) -> &[TreeEntry] {
        &self.entries
    }

    /// Whether the root itself is a link.
    pub fn root_is_link(&self) -> bool {
        self.root_is_link
    }

    /// The purpose this tree was checked under. Removal rechecks
    /// under this purpose, whatever the caller now thinks it is.
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }
}

/// Wrap a failure during [`remove_validated_tree`] with the
/// progress made so far, so the caller learns how many entries
/// went, the total, where it stopped and why.
fn partial(removed: usize, total: usize, stopped_at: &str, cause: RemovalError) -> RemovalError {
    RemovalError::PartialFailure {
        removed,
        total,
        stopped_at: stopped_at.to_owned(),
        cause: Box::new(cause),
    }
}

/// Remove `path` through the door, permanently or to the Recycle
/// Bin, checking protection, exclusions, identity and the owner
/// guard as each step requires. A directory is validated first,
/// then removed deepest first; a recycle of a directory is
/// validated the same way and then moved as one shell item.
/// The owner guard is consulted after any walk, and blocks
/// removal unless it proves `Some(false)`.
pub fn remove_item(
    ctx: &RemovalContext,
    path: &str,
    kind: RemovalKind,
    purpose: Purpose,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> Result<RemovalOutcome, RemovalError> {
    match kind {
        RemovalKind::Recycle => remove_recycle(ctx, path, purpose, owner, cancel),
        RemovalKind::DeletePermanently => {
            let tree = validate_tree(ctx, path, purpose, cancel)?;
            remove_validated_tree(ctx, &tree, owner, cancel)
        }
    }
}

/// Walk `path` without following links, check every entry against
/// protection and exclusions, and bind every entry and the root
/// to its identity chain. Deletes nothing. A file or a link
/// validates as a tree with no entries; a directory's entries
/// list links as leaves and never descend into them (rule 6).
/// Any refused or unverifiable entry fails the whole walk, so a
/// caller never acts on a partial listing. The purpose is
/// stored in the returned tree.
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
    check_now(ctx, path, purpose)?;
    // The leaf may be a link (Mole binds the walk root with the
    // leaf flag on); an ancestor link always refuses (rule 6).
    let root_snapshot = snapshot(path, true)?;
    let root_path = root_snapshot.path.clone();
    let kind = metadata_kind(&root_path)?;
    if kind != EntryKind::Directory {
        return Ok(ValidatedTree {
            path: root_path,
            root_snapshot,
            root_is_link: kind == EntryKind::Link,
            entries: Vec::new(),
            purpose,
        });
    }
    let mut entries = Vec::new();
    walk(ctx, &root_path, purpose, cancel, &mut entries)?;
    Ok(ValidatedTree {
        path: root_path,
        root_snapshot,
        root_is_link: false,
        entries,
        purpose,
    })
}

/// Remove a tree validated by [`validate_tree`], deepest first,
/// one entry at a time. Each entry and the root are rechecked for
/// protection, exclusions and identity immediately before their
/// removal, under the purpose stored in the tree, and the owner
/// guard is consulted before any entry goes. The first failure
/// stops the removal as a [`RemovalError::PartialFailure`]:
/// entries already removed stay removed, the rest and the root
/// stay. A root that gained a file since the walk therefore
/// fails at the root and stays, with the new file in it (rule 9).
#[allow(clippy::disallowed_methods)]
pub fn remove_validated_tree(
    ctx: &RemovalContext,
    tree: &ValidatedTree,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> Result<RemovalOutcome, RemovalError> {
    let total = tree.entries.len() + 1;
    if cancel.cancelled() {
        return Err(partial(
            0,
            total,
            &tree.path,
            RemovalError::Cancelled {
                path: tree.path.clone(),
            },
        ));
    }
    if let Err(err) = check_now(ctx, &tree.path, tree.purpose) {
        return Err(partial(0, total, &tree.path, err));
    }
    if let Err(err) = recheck_snapshot(&tree.root_snapshot) {
        return Err(partial(0, total, &tree.path, err));
    }
    if let Err(err) = ensure_owner_may_remove(owner, &tree.path) {
        return Err(partial(0, total, &tree.path, err));
    }
    // A child's path is strictly longer than its parent's, so
    // length descending is deepest first.
    let mut ordered: Vec<&TreeEntry> = tree.entries.iter().collect();
    ordered.sort_by_key(|entry| std::cmp::Reverse(entry.path.len()));
    let mut removed = 0;
    for entry in ordered {
        if cancel.cancelled() {
            return Err(partial(
                removed,
                total,
                &entry.path,
                RemovalError::Cancelled {
                    path: entry.path.clone(),
                },
            ));
        }
        if let Err(err) = check_now(ctx, &entry.path, tree.purpose) {
            return Err(partial(removed, total, &entry.path, err));
        }
        if let Err(err) = recheck_snapshot(&entry.snapshot) {
            return Err(partial(removed, total, &entry.path, err));
        }
        let leaf = match leaf_identity(&entry.snapshot) {
            Ok(leaf) => leaf,
            Err(err) => return Err(partial(removed, total, &entry.path, err)),
        };
        if let Err(err) = platform::delete_entry(&entry.path, leaf) {
            return Err(partial(removed, total, &entry.path, err.into()));
        }
        removed += 1;
    }
    if cancel.cancelled() {
        return Err(partial(
            removed,
            total,
            &tree.path,
            RemovalError::Cancelled {
                path: tree.path.clone(),
            },
        ));
    }
    if let Err(err) = check_now(ctx, &tree.path, tree.purpose) {
        return Err(partial(removed, total, &tree.path, err));
    }
    if let Err(err) = recheck_snapshot(&tree.root_snapshot) {
        return Err(partial(removed, total, &tree.path, err));
    }
    let leaf = match leaf_identity(&tree.root_snapshot) {
        Ok(leaf) => leaf,
        Err(err) => return Err(partial(removed, total, &tree.path, err)),
    };
    if let Err(err) = platform::delete_entry(&tree.path, leaf) {
        return Err(partial(removed, total, &tree.path, err.into()));
    }
    removed += 1;
    Ok(RemovalOutcome {
        path: tree.path.clone(),
        kind: RemovalKind::DeletePermanently,
        entries_removed: removed,
        recycled_to: None,
    })
}

#[allow(clippy::disallowed_methods)]
fn remove_recycle(
    ctx: &RemovalContext,
    path: &str,
    purpose: Purpose,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> Result<RemovalOutcome, RemovalError> {
    check_now(ctx, path, purpose)?;
    // The leaf flag off: recycling a link would act on its
    // target, so a link root refuses here (rule 6).
    let root_snapshot = snapshot(path, false)?;
    // A directory is re-validated in full before the shell call,
    // as Mole rebinds the tree before moving it. A failure keeps
    // the item: there is no fallback to permanent deletion.
    if metadata_kind(&root_snapshot.path)? == EntryKind::Directory {
        validate_tree(ctx, path, purpose, cancel)?;
        recheck_snapshot(&root_snapshot)?;
    }
    check_now(ctx, &root_snapshot.path, purpose)?;
    // The owner check runs after the walk, not before it.
    ensure_owner_may_remove(owner, &root_snapshot.path)?;
    if cancel.cancelled() {
        return Err(RemovalError::Cancelled {
            path: root_snapshot.path.clone(),
        });
    }
    let recycled_to = platform::recycle(&root_snapshot.path, &root_snapshot)?;
    Ok(RemovalOutcome {
        path: root_snapshot.path,
        kind: RemovalKind::Recycle,
        entries_removed: 1,
        recycled_to: Some(recycled_to),
    })
}

/// List `root` without following links, checking and binding
/// each child, using an explicit stack instead of recursion.
/// Links are listed as leaves and never descended into
/// (rule 6); a real directory is pushed onto the stack only
/// after its own check and binding pass. Cancellation is
/// checked for every directory and every entry.
fn walk(
    ctx: &RemovalContext,
    root: &str,
    purpose: Purpose,
    cancel: &dyn CancelSignal,
    entries: &mut Vec<TreeEntry>,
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
            check_now(ctx, &child, purpose)?;
            let child_snapshot = snapshot(&child, true)?;
            let kind = metadata_kind(&child)?;
            entries.push(TreeEntry {
                path: child.clone(),
                snapshot: child_snapshot,
                is_directory: kind == EntryKind::Directory,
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
enum EntryKind {
    File,
    Directory,
    Link,
}

/// Read an entry's kind from its own metadata. A symlink is a
/// link whatever it points at; only the no-follow metadata call
/// can tell.
fn metadata_kind(path: &str) -> Result<EntryKind, RemovalError> {
    let metadata = std::fs::symlink_metadata(Path::new(path))
        .map_err(|err| io_error("read entry kind", path, err))?;
    Ok(if metadata.file_type().is_symlink() {
        EntryKind::Link
    } else if metadata.is_dir() {
        EntryKind::Directory
    } else {
        EntryKind::File
    })
}

/// The leaf identity a snapshot bound for its path.
fn leaf_identity(snapshot: &PathSnapshot) -> Result<&FileIdentity, RemovalError> {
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
fn ensure_owner_may_remove(owner: OwnerGuard<'_>, path: &str) -> Result<(), RemovalError> {
    if let OwnerGuard::Check(guard) = owner
        && guard.owner_running() != Some(false)
    {
        return Err(RemovalError::OwnerRunning {
            path: path.to_owned(),
        });
    }
    Ok(())
}

fn check_now(ctx: &RemovalContext, path: &str, purpose: Purpose) -> Result<(), RemovalError> {
    Ok(check_path_with_forms(
        path,
        purpose,
        &ctx.forms,
        &ctx.exclusions,
    )?)
}

fn recheck_snapshot(snapshot: &PathSnapshot) -> Result<(), RemovalError> {
    if snapshot_still_matches(snapshot) {
        Ok(())
    } else {
        Err(RemovalError::Changed {
            path: snapshot.path.clone(),
        })
    }
}

/// Turn an `std::io::Error` into a `platform` error carrying its
/// Windows code when the error has one, so every removal error
/// keeps the same shape.
fn io_error(operation: &'static str, path: &str, err: std::io::Error) -> RemovalError {
    match err.raw_os_error().and_then(|code| u32::try_from(code).ok()) {
        Some(code) => PlatformError::with_code(operation, path, code).into(),
        None => PlatformError::new(operation, path).into(),
    }
}
