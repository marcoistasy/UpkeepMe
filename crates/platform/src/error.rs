//! Error type for the `platform` crate.
//!
//! Every error carries the operation, the target and the Windows error
//! code, as PLAN.md section 6 requires. The `safety` crate decides
//! whether an error means "refuse this item"; `app` turns the message
//! into user wording. Nothing here formats user text.

use std::fmt;

/// A failed Windows call, or a path that cannot be used safely.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlatformError {
    /// The operation that failed, e.g. `"read file identity"`.
    pub operation: &'static str,
    /// The path or other target the operation was aimed at.
    pub target: String,
    /// The Windows error code, or `None` when the failure was detected
    /// before any Windows call (for example, a missing path).
    pub code: Option<u32>,
}

impl PlatformError {
    pub fn new(operation: &'static str, target: impl Into<String>) -> Self {
        Self {
            operation,
            target: target.into(),
            code: None,
        }
    }

    pub fn with_code(operation: &'static str, target: impl Into<String>, code: u32) -> Self {
        Self {
            operation,
            target: target.into(),
            code: Some(code),
        }
    }

    /// The Windows error code, or `None` for a pre-call failure.
    pub fn code(&self) -> Option<u32> {
        self.code
    }

    /// Whether this error looks like a sharing violation or a locked
    /// file: Win32 error 32 (ERROR_SHARING_VIOLATION) or 33
    /// (ERROR_LOCK_VIOLATION). Ported from `Test-MoleSharingViolation`
    /// in Mole's `lib/core/file_ops.ps1`, which matches the same two
    /// codes up an exception chain.
    pub fn is_sharing_violation(&self) -> bool {
        matches!(self.code, Some(32) | Some(33))
    }
}

impl fmt::Display for PlatformError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.code {
            Some(code) => write!(
                f,
                "{} failed for {} (Windows error {})",
                self.operation, self.target, code
            ),
            None => write!(f, "{} failed for {}", self.operation, self.target),
        }
    }
}

impl std::error::Error for PlatformError {}

#[cfg(test)]
mod tests {
    use super::PlatformError;

    #[test]
    fn sharing_violation_matches_only_32_and_33() {
        assert!(PlatformError::with_code("delete", "C:\\x", 32).is_sharing_violation());
        assert!(PlatformError::with_code("delete", "C:\\x", 33).is_sharing_violation());
        assert!(!PlatformError::with_code("delete", "C:\\x", 5).is_sharing_violation());
        assert!(!PlatformError::with_code("delete", "C:\\x", 0).is_sharing_violation());
        assert!(!PlatformError::new("delete", "C:\\x").is_sharing_violation());
    }

    #[test]
    fn display_carries_operation_target_and_code() {
        assert_eq!(
            PlatformError::with_code("read file identity", "C:\\x", 3).to_string(),
            "read file identity failed for C:\\x (Windows error 3)"
        );
        assert_eq!(
            PlatformError::new("resolve final path", "C:\\y").to_string(),
            "resolve final path failed for C:\\y"
        );
    }
}
