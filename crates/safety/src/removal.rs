//! The one delete and recycle door: PLAN section 7, rules
//! 1, 6, 8, 9, 11 and 12, plus the operation log of rule 13.
//!
//! Port of `Remove-SafeItem`, `Remove-SafeDirectoryTree`,
//! `Get-SafeDirectoryTreeItems` and `Move-MoleItemToRecycleBin`
//! in Mole's `lib/core/file_ops.ps1` (lines 652, 459, 362 and
//! 559). Mole is GPL-3.0; this is a behaviour port, not a
//! translation.
//!
//! Every removal goes through here, through one
//! [`RemovalContext`] built once for the run. The context
//! holds the real system locations, the exclusion state, the
//! protected folder forms built from them, and the operation
//! log with its run ID, so a large tree is checked against
//! the forms once, not resolved again for every entry.
//! Production code builds a context only with
//! [`RemovalContext::from_real`] (the real PC plus the
//! exclusion file); a context from fake locations, hand-made
//! exclusions and a log in a test's own temporary folder
//! exists only in tests. The caller states the kind and
//! the purpose, and states the owner explicitly with
//! [`OwnerGuard`]: either no app owns the item, or which
//! check to use. A directory is walked without following
//! links and every entry is checked and bound before
//! anything is removed, then entries go one at a time,
//! deepest first, rechecking protection and identity
//! immediately before each entry and before the root. A
//! recycle goes to the Recycle Bin only: when it fails the
//! item is kept, never deleted instead, and its owner check
//! runs after the walk, not before it. The sizes are
//! recorded during the walk, and this module, not the
//! caller, writes the operation-log record, so a removal
//! cannot be forgotten: a lost record is counted on the
//! context and reported on the outcome, never raised as a
//! removal failure. The work itself lives in
//! [`crate::removal_impl`].

use crate::Purpose;
use crate::check::ProtectedForms;
use crate::check::build_protected_forms;
use crate::exclusions::ExclusionState;
use crate::locations::SystemLocations;
use crate::op_log::{LogAction, OperationLog, OperationRecord, now_utc};
pub use crate::removal_error::{CancelSignal, OwnerCheck, OwnerGuard, RemovalError};
use crate::removal_impl::total_size;
pub use crate::removal_walk::{remove_validated_tree, validate_tree};
use platform::PathSnapshot;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// What the caller wants done with a checked entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemovalKind {
    /// Delete permanently, one entry at a time (rule 9).
    DeletePermanently,
    /// Move to the Recycle Bin as one shell item (rule 12).
    Recycle,
}

/// Everything a removal needs, built once for the run: the
/// system locations, the exclusion state, the protected
/// folder forms built from those locations, and the
/// operation log with its run ID. Production code can only
/// build one with [`RemovalContext::from_real`]; a context
/// from fake locations and hand-made exclusions is
/// available to tests only.
pub struct RemovalContext {
    locations: SystemLocations,
    exclusions: ExclusionState,
    forms: ProtectedForms,
    op_log: OperationLog,
}

impl RemovalContext {
    /// Build a context from the real PC: the locations from
    /// the process environment and the exclusions from
    /// `exclusion_file` (a missing file means no user
    /// patterns). The protected folder forms are built once
    /// here, from those locations. The operation log goes
    /// to `USERPROFILE\.config\upkeepme\operations.log`
    /// under a fresh run ID; tests use their own folder.
    pub fn from_real(exclusion_file: &Path) -> Result<Self, RemovalError> {
        let locations = SystemLocations::from_env()?;
        let exclusions = ExclusionState::load(exclusion_file, &locations);
        let log_path = PathBuf::from(&locations.user_profile)
            .join(".config")
            .join("upkeepme")
            .join("operations.log");
        let run_id = format!("{}-{}", epoch_millis(), std::process::id());
        Self::build(locations, exclusions, OperationLog::new(log_path, run_id))
    }

    fn build(
        locations: SystemLocations,
        exclusions: ExclusionState,
        op_log: OperationLog,
    ) -> Result<Self, RemovalError> {
        let forms = build_protected_forms(&locations)?;
        Ok(Self {
            locations,
            exclusions,
            forms,
            op_log,
        })
    }

    /// Build a context from supplied locations and exclusions,
    /// with a log in a fresh unique temporary file.
    /// Test-only: production code must not be able to hand
    /// the door fake locations or hand-made exclusions.
    #[cfg(test)]
    pub(crate) fn for_test(
        locations: SystemLocations,
        exclusions: ExclusionState,
    ) -> Result<Self, RemovalError> {
        locations.validate()?;
        Self::build(
            locations,
            exclusions,
            OperationLog::new(unique_test_log_path(), "test"),
        )
    }

    /// Build a context from supplied locations and exclusions
    /// with a log at `log_path` for `run_id`. Test-only, so
    /// the log tests can read what the door wrote.
    #[cfg(test)]
    pub(crate) fn for_test_with_log(
        locations: SystemLocations,
        exclusions: ExclusionState,
        log_path: &Path,
        run_id: &str,
    ) -> Result<Self, RemovalError> {
        locations.validate()?;
        Self::build(locations, exclusions, OperationLog::new(log_path, run_id))
    }

    /// The locations this context was built from.
    pub fn locations(&self) -> &SystemLocations {
        &self.locations
    }

    /// The exclusion state this context was built with.
    pub fn exclusions(&self) -> &ExclusionState {
        &self.exclusions
    }

    /// The operation log this context writes to.
    pub fn op_log(&self) -> &OperationLog {
        &self.op_log
    }

    /// The log file this context writes to.
    pub fn log_path(&self) -> &Path {
        self.op_log.path()
    }

    /// The run ID stamped on every record this context writes.
    pub fn run_id(&self) -> &str {
        self.op_log.run_id()
    }

    /// How many log records could not be written. A removal
    /// still succeeds when its record is lost; this, and
    /// [`RemovalOutcome::log_written`] on success, is how
    /// the caller is told.
    pub fn log_lost_count(&self) -> usize {
        self.op_log.lost_records()
    }

    pub(crate) fn forms(&self) -> &ProtectedForms {
        &self.forms
    }

    /// Write one operation-log record from this context's
    /// run ID and the current time. Returns whether the
    /// record was written; a failure is counted on the log
    /// and never raised, so the removal goes ahead.
    pub(crate) fn record_operation(
        &self,
        action: LogAction,
        path: &str,
        size: Option<u64>,
        entries_removed: usize,
        entries_total: usize,
        detail: String,
    ) -> bool {
        let record = OperationRecord::new(
            now_utc(),
            self.op_log.run_id(),
            action,
            path,
            size,
            entries_removed,
            entries_total,
            detail,
        );
        self.op_log.append(&record).is_ok()
    }
}

fn epoch_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| u64::try_from(d.as_millis()).ok())
        .unwrap_or(0)
}

#[cfg(test)]
static TEST_LOG_COUNTER: AtomicU64 = AtomicU64::new(0);

#[cfg(test)]
fn unique_test_log_path() -> PathBuf {
    let n = TEST_LOG_COUNTER.fetch_add(1, Ordering::Relaxed);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    std::env::temp_dir().join(format!("upkeepme-test-ops-{stamp}-{n}.log"))
}

/// What one successful removal did. Freed bytes (permanent
/// delete) and recycled bytes (Recycle Bin) are reported
/// separately, and each is `None` when its size was unknown,
/// never zero for an unknown size.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemovalOutcome {
    /// The normalized path that was removed.
    pub path: String,
    /// The kind that was requested.
    pub kind: RemovalKind,
    /// How many single-entry operations ran: every entry plus
    /// the root for a permanent delete, one for a recycle.
    pub entries_removed: usize,
    /// Bytes freed by a permanent delete, or `None` when a
    /// removed entry's size was unknown. Always `None` for a
    /// recycle, which frees nothing yet.
    pub bytes_freed: Option<u64>,
    /// Bytes moved to the Recycle Bin, or `None` when a
    /// moved entry's size was unknown. Always `None` for a
    /// permanent delete.
    pub bytes_recycled: Option<u64>,
    /// The Recycle Bin path read back after a recycle, or
    /// `None` for a permanent delete.
    pub recycled_to: Option<String>,
    /// Whether the operation-log record was written. A
    /// failed log write does not fail the removal; check
    /// [`RemovalContext::log_lost_count`] for the running
    /// total.
    pub log_written: bool,
}

/// One entry found by [`validate_tree`], bound to its
/// identity chain. A link entry is a leaf: the walk never
/// descends into it (rule 6). `size` is the file's byte
/// length recorded during the walk, or `None` for a
/// directory or a link, whose size is unknown, never zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    /// The entry's path, in the spelling the walk read it with.
    pub path: String,
    /// The whole ancestor chain, leaf last.
    pub snapshot: PathSnapshot,
    /// Whether it is a real directory, never a link.
    pub is_directory: bool,
    /// Byte length of a regular file, recorded during the
    /// walk; `None` for a directory or a link.
    pub size: Option<u64>,
}

/// A directory (or a single file or link) checked and
/// bound, ready for [`remove_validated_tree`]. The removal
/// rechecks every entry before acting, so a tree validated
/// earlier is still safe to act on, and a change between
/// validation and removal stops it.
///
/// The fields are private: the purpose the tree was checked
/// under is stored here, and [`remove_validated_tree`]
/// rechecks under that stored purpose, so a tree checked
/// for cleaning cannot be removed under looser rules.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedTree {
    /// The normalized path of the root.
    path: String,
    /// The root's whole ancestor chain, leaf last.
    root_snapshot: PathSnapshot,
    /// Whether the root itself is a link: it is then removed
    /// as a leaf, and `entries` is empty (rule 6).
    root_is_link: bool,
    /// Whether the root is a regular file.
    root_is_file: bool,
    /// The root file's byte length, recorded during the
    /// walk; `None` for a directory or a link.
    root_size: Option<u64>,
    /// Every descendant, in walk order. Removal re-sorts
    /// deepest first.
    entries: Vec<TreeEntry>,
    /// The purpose this tree was checked under.
    purpose: Purpose,
}

impl ValidatedTree {
    /// Build a validated tree. Only the walk in
    /// [`crate::removal_impl`] can build one.
    pub(crate) fn new(
        path: String,
        root_snapshot: PathSnapshot,
        root_is_link: bool,
        root_is_file: bool,
        root_size: Option<u64>,
        entries: Vec<TreeEntry>,
        purpose: Purpose,
    ) -> Self {
        Self {
            path,
            root_snapshot,
            root_is_link,
            root_is_file,
            root_size,
            entries,
            purpose,
        }
    }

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

    /// Whether the root is a regular file.
    pub fn root_is_file(&self) -> bool {
        self.root_is_file
    }

    /// The root's whole ancestor chain, leaf last.
    pub(crate) fn root_snapshot(&self) -> &PathSnapshot {
        &self.root_snapshot
    }

    /// The root file's byte length, or `None` for a
    /// directory or a link.
    pub fn root_size(&self) -> Option<u64> {
        self.root_size
    }

    /// The total size recorded during the walk, or `None`
    /// when any file or link size was unknown. Directories
    /// contribute nothing: their files are entries.
    pub fn total_size(&self) -> Option<u64> {
        total_size(
            &self.entries,
            self.root_is_link,
            self.root_is_file,
            self.root_size,
        )
    }

    /// The purpose this tree was checked under. Removal
    /// rechecks under this purpose, whatever the caller now
    /// thinks it is.
    pub fn purpose(&self) -> Purpose {
        self.purpose
    }
}

/// Remove `path` through the door, permanently or to the
/// Recycle Bin, checking protection, exclusions, identity
/// and the owner guard as each step requires. A directory
/// is validated first, then removed deepest first; a
/// recycle of a directory is validated the same way and
/// then moved as one shell item. The owner guard is
/// consulted after any walk, and blocks removal unless it
/// proves `Some(false)`. Exactly one operation-log record
/// is written for this call, by this function or by the
/// validated-tree removal it delegates to.
pub fn remove_item(
    ctx: &RemovalContext,
    path: &str,
    kind: RemovalKind,
    purpose: Purpose,
    owner: OwnerGuard<'_>,
    cancel: &dyn CancelSignal,
) -> Result<RemovalOutcome, RemovalError> {
    match kind {
        RemovalKind::Recycle => {
            let result = crate::removal_impl::remove_recycle_inner(
                ctx,
                path,
                purpose,
                owner,
                cancel,
                &platform::recycle,
            );
            crate::removal_walk::finish_recycle(ctx, path, result)
        }
        RemovalKind::DeletePermanently => {
            let tree = match validate_tree(ctx, path, purpose, cancel) {
                Ok(tree) => tree,
                Err(err) => {
                    // Nothing was walked, so the size is
                    // unknown and no entries were attempted.
                    crate::removal_walk::record_error(ctx, path, &err, 0, 0);
                    return Err(err);
                }
            };
            remove_validated_tree(ctx, &tree, owner, cancel)
        }
    }
}
