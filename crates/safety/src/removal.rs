//! The one delete and recycle door: PLAN section 7, rules 1, 6, 8,
//! 9, 11 and 12.
//!
//! Port of `Remove-SafeItem`, `Remove-SafeDirectoryTree`,
//! `Get-SafeDirectoryTreeItems` and `Move-MoleItemToRecycleBin` in
//! Mole's `lib/core/file_ops.ps1` (lines 652, 459, 362 and 559).
//! Mole is GPL-3.0; this is a behaviour port, not a translation.
//!
//! Every removal goes through here. The caller states the kind,
//! the purpose, the locations and the exclusion state read once
//! for the run; this module checks the path (typed and resolved
//! spelling, exclusions included), binds the target and its
//! ancestors to their volume and file IDs, walks a directory
//! without following links and checks every entry, then removes
//! one entry at a time, deepest first, rechecking protection and
//! identity immediately before each entry and before the root.
//! A recycle goes to the Recycle Bin only: when it fails the item
//! is kept, never deleted instead. The operation log (rule 13)
//! is a later step; nothing here writes one.

use crate::check::check_path_with_exclusions;
use crate::exclusions::ExclusionState;
use crate::locations::SystemLocations;
use crate::{Purpose, RefusalReason};
use platform::file_identity::{snapshot, snapshot_still_matches};
use platform::{FileIdentity, PathSnapshot, PlatformError};
use std::fmt;
use std::path::Path;

/// What the caller wants done with a checked entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalKind {
    /// Delete permanently, one entry at a time (rule 9).
    DeletePermanently,
    /// Move to the Recycle Bin as one shell item (rule 12).
    Recycle,
}

/// Whether the app that owns a cache is running.
///
/// `Some(true)` means the owner is running, `Some(false)` means it
/// is not, and `None` means the process list could not be read.
/// Rule 11 treats the unknown case as running: removal is blocked
/// unless the implementation can prove `Some(false)`.
pub trait OwnerCheck {
    /// Whether the owning app is running, or `None` when unknown.
    fn owner_running(&self) -> Option<bool>;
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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedTree {
    /// The normalized path of the root.
    pub path: String,
    /// The root's whole ancestor chain, leaf last.
    pub root_snapshot: PathSnapshot,
    /// Whether the root itself is a link: it is then removed as
    /// a leaf, and `entries` is empty (rule 6).
    pub root_is_link: bool,
    /// Every descendant, in walk order. Removal re-sorts
    /// deepest first.
    pub entries: Vec<TreeEntry>,
}

/// Why a removal did not happen, or stopped part-way.
#[derive(Debug, PartialEq)]
pub enum RemovalError {
    /// A protection or exclusion check refused the path.
    Refused(RefusalReason),
    /// The path or an entry changed since it was checked, so the
    /// reviewed target is no longer the one on disk (rules 8, 9).
    Changed {
        /// The path whose identity no longer matches.
        path: String,
    },
    /// The owning app is running, or the process list could not
    /// be read and the owner therefore counts as running (rule 11).
    OwnerRunning {
        /// The path that was kept.
        path: String,
    },
    /// A Windows call failed. The operation, target and Windows
    /// error code are preserved from `platform`.
    Platform(PlatformError),
}

impl fmt::Display for RemovalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused(reason) => write!(f, "removal refused ({reason:?})"),
            Self::Changed { path } => {
                write!(f, "path changed since it was checked: {path}")
            }
            Self::OwnerRunning { path } => {
                write!(
                    f,
                    "owner is running or the process list could not be read: {path}"
                )
            }
            Self::Platform(err) => write!(f, "{err}"),
        }
    }
}

impl std::error::Error for RemovalError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Platform(err) => Some(err),
            _ => None,
        }
    }
}

impl From<RefusalReason> for RemovalError {
    fn from(reason: RefusalReason) -> Self {
        Self::Refused(reason)
    }
}

impl From<PlatformError> for RemovalError {
    fn from(err: PlatformError) -> Self {
        Self::Platform(err)
    }
}

/// Remove `path` through the door, permanently or to the Recycle
/// Bin, checking protection, exclusions, identity and the owner
/// guard as each step requires. A directory is validated first,
/// then removed deepest first; a recycle of a directory is
/// validated the same way and then moved as one shell item.
/// `owner` is consulted once, before anything is removed, and
/// blocks removal unless it proves `Some(false)`.
pub fn remove_item(
    path: &str,
    kind: RemovalKind,
    purpose: Purpose,
    locations: &SystemLocations,
    exclusions: &ExclusionState,
    owner: Option<&dyn OwnerCheck>,
) -> Result<RemovalOutcome, RemovalError> {
    match kind {
        RemovalKind::Recycle => remove_recycle(path, purpose, locations, exclusions, owner),
        RemovalKind::DeletePermanently => {
            let tree = validate_tree(path, purpose, locations, exclusions)?;
            remove_validated_tree(&tree, purpose, locations, exclusions, owner)
        }
    }
}

/// Walk `path` without following links, check every entry against
/// protection and exclusions, and bind every entry and the root
/// to its identity chain. Deletes nothing. A file or a link
/// validates as a tree with no entries; a directory's entries
/// list links as leaves and never descend into them (rule 6).
/// Any refused or unverifiable entry fails the whole walk, so a
/// caller never acts on a partial listing.
pub fn validate_tree(
    path: &str,
    purpose: Purpose,
    locations: &SystemLocations,
    exclusions: &ExclusionState,
) -> Result<ValidatedTree, RemovalError> {
    check_now(path, purpose, locations, exclusions)?;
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
        });
    }
    let mut entries = Vec::new();
    walk(&root_path, purpose, locations, exclusions, &mut entries)?;
    Ok(ValidatedTree {
        path: root_path,
        root_snapshot,
        root_is_link: false,
        entries,
    })
}

/// Remove a tree validated by [`validate_tree`], deepest first,
/// one entry at a time. Each entry and the root are rechecked for
/// protection, exclusions and identity immediately before their
/// removal, and the owner guard is consulted once before any
/// entry goes. The first failure stops the removal: entries
/// already removed stay removed, the rest and the root stay. A
/// root that gained a file since the walk therefore fails at the
/// root and stays, with the new file in it (rule 9).
pub fn remove_validated_tree(
    tree: &ValidatedTree,
    purpose: Purpose,
    locations: &SystemLocations,
    exclusions: &ExclusionState,
    owner: Option<&dyn OwnerCheck>,
) -> Result<RemovalOutcome, RemovalError> {
    check_now(&tree.path, purpose, locations, exclusions)?;
    recheck_snapshot(&tree.root_snapshot)?;
    ensure_owner_may_remove(owner, &tree.path)?;
    // A child's path is strictly longer than its parent's, so
    // length descending is deepest first.
    let mut ordered: Vec<&TreeEntry> = tree.entries.iter().collect();
    ordered.sort_by_key(|entry| std::cmp::Reverse(entry.path.len()));
    let mut removed = 0;
    for entry in ordered {
        check_now(&entry.path, purpose, locations, exclusions)?;
        recheck_snapshot(&entry.snapshot)?;
        let leaf = leaf_identity(&entry.snapshot)?;
        platform::delete_entry(&entry.path, leaf)?;
        removed += 1;
    }
    check_now(&tree.path, purpose, locations, exclusions)?;
    recheck_snapshot(&tree.root_snapshot)?;
    let leaf = leaf_identity(&tree.root_snapshot)?;
    platform::delete_entry(&tree.path, leaf)?;
    removed += 1;
    Ok(RemovalOutcome {
        path: tree.path.clone(),
        kind: RemovalKind::DeletePermanently,
        entries_removed: removed,
        recycled_to: None,
    })
}

fn remove_recycle(
    path: &str,
    purpose: Purpose,
    locations: &SystemLocations,
    exclusions: &ExclusionState,
    owner: Option<&dyn OwnerCheck>,
) -> Result<RemovalOutcome, RemovalError> {
    check_now(path, purpose, locations, exclusions)?;
    // The leaf flag off: recycling a link would act on its
    // target, so a link root refuses here (rule 6).
    let root_snapshot = snapshot(path, false)?;
    ensure_owner_may_remove(owner, &root_snapshot.path)?;
    // A directory is re-validated in full before the shell call,
    // as Mole rebinds the tree before moving it. A failure keeps
    // the item: there is no fallback to permanent deletion.
    if metadata_kind(&root_snapshot.path)? == EntryKind::Directory {
        validate_tree(path, purpose, locations, exclusions)?;
        recheck_snapshot(&root_snapshot)?;
    }
    check_now(&root_snapshot.path, purpose, locations, exclusions)?;
    let recycled_to = platform::recycle(&root_snapshot.path, &root_snapshot)?;
    Ok(RemovalOutcome {
        path: root_snapshot.path,
        kind: RemovalKind::Recycle,
        entries_removed: 1,
        recycled_to: Some(recycled_to),
    })
}

/// Recursively list `dir`, checking and binding each child. Links
/// are listed as leaves and never descended into (rule 6); a
/// real directory is descended into only after its own check and
/// binding pass.
fn walk(
    dir: &str,
    purpose: Purpose,
    locations: &SystemLocations,
    exclusions: &ExclusionState,
    entries: &mut Vec<TreeEntry>,
) -> Result<(), RemovalError> {
    let read = std::fs::read_dir(dir).map_err(|err| io_error("list directory", dir, err))?;
    for item in read {
        let item = item.map_err(|err| io_error("list directory", dir, err))?;
        let file_name = item.file_name();
        let Some(name) = file_name.to_str() else {
            return Err(PlatformError::new("read directory entry name", dir).into());
        };
        let child = format!("{dir}\\{name}");
        check_now(&child, purpose, locations, exclusions)?;
        let child_snapshot = snapshot(&child, true)?;
        let kind = metadata_kind(&child)?;
        entries.push(TreeEntry {
            path: child.clone(),
            snapshot: child_snapshot,
            is_directory: kind == EntryKind::Directory,
        });
        if kind == EntryKind::Directory {
            walk(&child, purpose, locations, exclusions, entries)?;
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
fn ensure_owner_may_remove(owner: Option<&dyn OwnerCheck>, path: &str) -> Result<(), RemovalError> {
    if owner.is_some_and(|guard| guard.owner_running() != Some(false)) {
        return Err(RemovalError::OwnerRunning {
            path: path.to_owned(),
        });
    }
    Ok(())
}

fn check_now(
    path: &str,
    purpose: Purpose,
    locations: &SystemLocations,
    exclusions: &ExclusionState,
) -> Result<(), RemovalError> {
    Ok(check_path_with_exclusions(
        path, purpose, locations, exclusions,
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
