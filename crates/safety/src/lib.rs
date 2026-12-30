//! Protected paths, exclusions, path identity, the only delete
//! and recycle functions, and the operation log.
//!
//! Steps 2b and 2c implement the path checks (PLAN section 7,
//! rules 2 to 5 and 7) and the exclusions (rule 10). The
//! delete/recycle door and the log arrive in later steps;
//! nothing here deletes or recycles anything.

pub mod check;
pub mod exclusions;
pub mod lexical;
pub mod lists;
pub mod locations;

#[cfg(test)]
mod check_tests;
#[cfg(test)]
mod exclusions_tests;
#[cfg(test)]
mod real_tests;

pub use check::check_path;
pub use check::check_path_with_exclusions;
pub use check::check_path_with_locations;
pub use exclusions::ExclusionState;
pub use exclusions::{DEFAULT_EXCLUSION_SOURCES, default_exclusion_patterns};
pub use lists::{
    CLEAN_PROTECTED_PATH_SEGMENTS, EXACT_PROTECTED_PATH_SOURCES, PROTECTED_PATH_SEGMENTS,
    PROTECTED_PATH_SOURCES,
};
pub use locations::SystemLocations;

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
