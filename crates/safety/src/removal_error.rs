//! The owner guard, cancel signal and error types for the
//! removal door in [`crate::removal`] (PLAN section 7, rules
//! 11 and 9). Kept apart from `removal.rs` so the door's
//! functions stay readable.

use crate::RefusalReason;
use platform::PlatformError;
use std::fmt;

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

/// The owner guard for one removal. The caller must state it:
/// either no app owns the item ([`OwnerGuard::NoOwner`]) or
/// which check to use ([`OwnerGuard::Check`]). There is no
/// silent default, so a caller cannot forget the rule 11 guard.
#[derive(Clone, Copy)]
pub enum OwnerGuard<'a> {
    /// No app owns the item: nothing can be running that would
    /// hold its cache.
    NoOwner,
    /// Use this check; removal is blocked unless it proves the
    /// owner is not running.
    Check(&'a dyn OwnerCheck),
}

/// A signal the caller can raise to stop a walk or a removal.
/// Any `Fn() -> bool` is one: return `true` to cancel.
pub trait CancelSignal {
    /// Whether cancellation has been requested.
    fn cancelled(&self) -> bool;
}

impl<F> CancelSignal for F
where
    F: Fn() -> bool,
{
    fn cancelled(&self) -> bool {
        self()
    }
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
    /// Cancellation was requested. In a removal this is the
    /// cause inside a [`RemovalError::PartialFailure`], so the
    /// caller still learns how far the removal got.
    Cancelled {
        /// The path being processed when cancellation landed.
        path: String,
    },
    /// A Windows call failed. The operation, target and Windows
    /// error code are preserved from `platform`.
    Platform(PlatformError),
    /// A removal that had already removed some entries stopped.
    /// The entries already removed stay removed; the rest and
    /// the root stay. The cause is the failure at `stopped_at`.
    PartialFailure {
        /// How many entries were removed before the failure.
        removed: usize,
        /// The total to remove: every entry plus the root.
        total: usize,
        /// Bytes removed before the failure, recorded during
        /// the walk. `None` means a removed entry's size was
        /// unknown (a link), never zero for an unknown size.
        bytes_removed: Option<u64>,
        /// The path the removal stopped at.
        stopped_at: String,
        /// Why it stopped.
        cause: Box<RemovalError>,
    },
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
            Self::Cancelled { path } => write!(f, "removal cancelled at: {path}"),
            Self::Platform(err) => write!(f, "{err}"),
            Self::PartialFailure {
                removed,
                total,
                bytes_removed,
                stopped_at,
                cause,
            } => {
                let bytes = match bytes_removed {
                    Some(bytes) => format!(" ({bytes} bytes removed)"),
                    None => " (bytes removed unknown)".to_owned(),
                };
                write!(
                    f,
                    "removal stopped at {stopped_at} after removing {removed} of {total} entries{bytes}: {cause}"
                )
            }
        }
    }
}

impl std::error::Error for RemovalError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Platform(err) => Some(err),
            Self::PartialFailure { cause, .. } => Some(cause),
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
