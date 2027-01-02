//! Protected paths, exclusions, path identity, the only delete
//! and recycle functions, and the operation log.
//!
//! Steps 2b and 2c implement the path checks (PLAN section 7,
//! rules 2 to 5 and 7) and the exclusions (rule 10). Step 2d
//! builds the delete/recycle door in [`removal`] (rules 1, 6,
//! 8, 9, 11 and 12), and step 2e adds the operation log of
//! rule 13 in [`op_log`], written by the door itself.

pub mod app_cache_file;
pub mod check;
pub mod exclusions;
pub mod exclusions_env;
pub mod exclusions_text;
pub mod export_file;
pub mod leftover_folder;
pub mod leftover_removal;
pub mod lexical;
pub mod lists;
pub mod locations;
pub mod op_log;
pub mod op_log_write;
pub mod program_folder;
mod program_folder_content;
mod program_folder_inventory;
pub mod program_folder_recycle;
pub mod program_folder_rules;
pub mod registry_backup;
pub mod registry_removal;
pub mod removal;
pub mod removal_error;
mod removal_impl;
mod removal_walk;

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod app_cache_file_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod check_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod exclusions_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod export_file_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod leftover_folder_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod leftover_removal_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod one_door_tests;
#[cfg(test)]
mod one_starter_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod op_log_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod program_folder_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod real_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod registry_backup_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod registry_removal_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod removal_context_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod removal_log_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod removal_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod review_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod test_support;

pub use app_cache_file::{AppCacheError, AppCacheFile, MAX_APP_CACHE_BYTES};
pub use check::check_path;
pub use check::check_path_with_exclusions;
pub use check::check_path_with_locations;
pub use exclusions::ExclusionState;
pub use exclusions::{DEFAULT_EXCLUSION_SOURCES, default_exclusion_patterns};
pub use export_file::{ExportError, write_export_file};
pub use leftover_folder::{LeftoverFolderRefusal, check_leftover_folder};
pub use leftover_removal::{
    LeftoverItemOutcome, LeftoverRemovalReport, LeftoverRequest, remove_leftovers,
};
pub use lists::{
    CLEAN_PROTECTED_PATH_SEGMENTS, EXACT_PROTECTED_PATH_SOURCES, PROTECTED_PATH_SEGMENTS,
    PROTECTED_PATH_SOURCES,
};
pub use locations::SystemLocations;
pub use op_log::{
    LogAction, LogError, LogRead, MAX_LOG_BYTES, OperationLog, OperationRecord,
    assert_safe_log_path, escape_log_value, format_record, now_utc, operation_log_path,
    operation_log_path_for_profile, read_log,
};
pub use program_folder::{
    ProgramFolderClaim, ProgramFolderPermission, ProgramFolderRefusal, check_program_folder,
};
pub use program_folder_content::ContentRefusal;
pub use program_folder_recycle::{ProgramFolderError, recycle_program_folder};
pub use registry_backup::{
    RegistryBackup, RegistryBackupError, backup_registry_key, backup_registry_value,
    default_registry_backups_dir, registry_backups_dir,
};
pub use registry_removal::{
    RegistryRemovalError, RegistryRemovalOutcome, RegistryRemovalRefusal, remove_registry_item,
};
pub use removal::{
    CancelSignal, OwnerCheck, OwnerGuard, RemovalContext, RemovalError, RemovalKind,
    RemovalOutcome, TreeEntry, ValidatedTree, remove_item, remove_validated_tree, validate_tree,
};

/// What the caller is about to do. The clean-only protected
/// segments apply only when the caller states
/// [`Purpose::Cleaning`]; every other purpose, including
/// cleaning-adjacent planning, must say [`Purpose::Other`].
/// There is no global switch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Cleaning caches and similar maintenance.
    Cleaning,
    /// Any other use: uninstall, purge, storage browsing.
    Other,
}

/// Why a path check refused a path. Each variant is one rule or
/// sub-rule of PLAN section 7, so the app can explain the refusal
/// in its own words; this crate does not format user text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefusalReason {
    /// The path is empty or whitespace only (rule 2).
    EmptyPath,
    /// The path is relative, or drive-relative (`C:file`) (rule 2).
    RelativePath,
    /// A `\\server\share` or `\\?\UNC\` network path (rule 7).
    NetworkPath,
    /// The spelling cannot be normalized (rule 2).
    InvalidSpelling,
    /// A `GLOBALROOT` device path, an alternate data stream, or a
    /// trailing-dot/space alias that is not itself protected
    /// (rules 2 and 7).
    UnsafeAlias,
    /// The path exists but its final path could not be resolved,
    /// or a protected entry exists but cannot be resolved (rule 2).
    Unresolvable,
    /// A drive root such as `C:\` (stricter than Mole).
    DriveRoot,
    /// A folder that contains a protected folder, such as
    /// `C:\Users` (stricter than Mole).
    ParentOfProtected,
    /// At or below a protected tree (rule 3).
    ProtectedTree,
    /// Contains a protected segment such as `Microsoft\Crypto`
    /// (rule 3).
    ProtectedSegment,
    /// Contains a clean-only protected segment such as `.ssh`
    /// while cleaning (rule 5).
    CleanProtectedSegment,
    /// The user profile root itself (rule 4).
    ProfileRoot,
    /// Inside `LocalAppData\Packages`, outside the Teams cache
    /// exception while cleaning.
    Packages,
    /// A system location (Windows, Program Files, ProgramData,
    /// user profile or Local AppData) cannot be read. Every check
    /// is refused while this applies.
    SystemLocationUnavailable {
        /// The environment variable that could not be read.
        location: &'static str,
    },
    /// The path is at or below a user exclusion or one of the
    /// default exclusions (rule 10).
    Excluded,
    /// The exclusion file existed but could not be read. Every
    /// path is refused until the list is readable again
    /// (rule 10).
    ExclusionsUnreadable,
}
