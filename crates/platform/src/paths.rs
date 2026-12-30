//! Shared path helpers for the file wrappers.
//!
//! Ports the lexical side of `GetFullPath` plus the prefix folding in
//! Mole's `Convert-MoleProtectionPathForm` (`lib/core/base.ps1:580`).
//! Everything here is pure string work: no filesystem access, so it is
//! unit-testable without touching the real machine.

use crate::error::PlatformError;

/// `\\?\UNC\server\share` and `\\.\UNC\…`/`\??\UNC\…` spellings, plus the
/// bare `\\?\` / `\\.\` / `\??\` prefixes. Returns the ordinary
/// `C:\…` or `\\server\share` spelling, or `None` for a bare prefix with
/// nothing after it (Mole returns the empty string there; `None` is
/// the Rust "unusable" value, and callers fail closed on it).
pub(crate) fn fold_prefix(path: &str) -> Option<String> {
    if let Some(rest) = strip_prefix_ci(path, "\\\\?\\UNC\\") {
        return Some(format!("\\\\{}", rest));
    }
    if let Some(rest) = strip_prefix_ci(path, "\\\\.\\UNC\\") {
        return Some(format!("\\\\{}", rest));
    }
    if let Some(rest) = strip_prefix_ci(path, "\\??\\UNC\\") {
        return Some(format!("\\\\{}", rest));
    }
    if let Some(rest) = strip_prefix_ci(path, "\\\\?\\") {
        return Some(rest.to_owned());
    }
    if let Some(rest) = strip_prefix_ci(path, "\\\\.\\") {
        return Some(rest.to_owned());
    }
    if let Some(rest) = strip_prefix_ci(path, "\\??\\") {
        return Some(rest.to_owned());
    }
    if matches!(
        path.to_ascii_uppercase().as_str(),
        "\\\\?" | "\\\\." | "\\??"
    ) {
        return None;
    }
    Some(path.to_owned())
}

/// Strip `prefix` from `path` comparing ASCII case-insensitively
/// (`\\?\UNC\` is a device-path prefix, and Windows accepts the
/// letters in either case). Returns the remainder.
pub(crate) fn strip_prefix_ci<'a>(path: &'a str, prefix: &str) -> Option<&'a str> {
    if path.len() >= prefix.len() && path[..prefix.len()].eq_ignore_ascii_case(prefix) {
        Some(&path[prefix.len()..])
    } else {
        None
    }
}

/// Lexically normalize a path to the ordinary `C:\…` spelling: expands
/// `.` and `..`, folds extended prefixes, and strips trailing
/// backslashes. This is the `Path::GetFullPath` step Mole runs before
/// any judgement. It makes no filesystem access, so it cannot be
/// fooled by a link, but it also cannot see one: callers that need the
/// final path use [`crate::final_path`].
///
/// Fails when the path is empty or whitespace-only, or when the result
/// is not a rooted `X:\…` path. UNC and device paths are refused
/// here on purpose: Mole's `Get-MolePathSnapshot` accepts only
/// `^[A-Za-z]:\`, and `safety` treats the `Err` as "protected".
pub(crate) fn normalize(path: &str) -> Result<String, PlatformError> {
    if path.trim().is_empty() {
        return Err(PlatformError::new("normalize path", path));
    }
    // Fold the prefix first so the root check below sees one spelling.
    let Some(folded) = fold_prefix(path) else {
        return Err(PlatformError::new("normalize path", path));
    };
    if folded.is_empty() {
        return Err(PlatformError::new("normalize path", path));
    }
    // A drive-letter root is exactly `X:\`. UNC and device paths fall
    // through to the error below.
    let bytes = folded.as_bytes();
    if !(bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'\\') {
        return Err(PlatformError::new("normalize path", path));
    }
    let mut parts: Vec<&str> = Vec::new();
    for segment in folded[3..].split('\\') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            seg => parts.push(seg),
        }
    }
    let mut out = String::with_capacity(folded.len());
    out.push_str(&folded[..2]);
    out.push('\\');
    out.push_str(&parts.join("\\"));
    if parts.is_empty() {
        // The drive root itself: `C:\`, with the trailing separator
        // that Mole keeps for the root.
        return Ok(out);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{fold_prefix, normalize};

    #[test]
    fn folds_extended_prefixes() {
        assert_eq!(
            fold_prefix(r"\\?\C:\Windows"),
            Some("C:\\Windows".to_owned())
        );
        assert_eq!(
            fold_prefix(r"\\.\C:\Windows"),
            Some("C:\\Windows".to_owned())
        );
        assert_eq!(
            fold_prefix(r"\??\C:\Windows"),
            Some("C:\\Windows".to_owned())
        );
        assert_eq!(
            fold_prefix(r"\\?\UNC\server\share"),
            Some("\\\\server\\share".to_owned())
        );
        assert_eq!(
            fold_prefix(r"\\.\UNC\server\share"),
            Some("\\\\server\\share".to_owned())
        );
        assert_eq!(
            fold_prefix(r"\??\UNC\server\share"),
            Some("\\\\server\\share".to_owned())
        );
        assert_eq!(fold_prefix(r"\\?"), None);
        assert_eq!(fold_prefix(r"\\."), None);
        assert_eq!(fold_prefix(r"\??"), None);
        assert_eq!(fold_prefix(r"C:\plain"), Some("C:\\plain".to_owned()));
    }

    #[test]
    fn normalize_expands_dots_and_folds_prefix() {
        assert_eq!(normalize(r"C:\a\b\..\c").unwrap(), r"C:\a\c");
        assert_eq!(normalize(r"C:\a\.\b").unwrap(), r"C:\a\b");
        assert_eq!(normalize(r"\\?\C:\a\b").unwrap(), r"C:\a\b");
        assert_eq!(normalize(r"C:\").unwrap(), r"C:\");
        assert_eq!(normalize(r"C:\a\\").unwrap(), r"C:\a");
        // `..` above the root is clamped, as Path.GetFullPath does.
        assert_eq!(normalize(r"C:\..\a").unwrap(), r"C:\a");
    }

    #[test]
    fn normalize_refuses_empty_relative_unc_and_device() {
        assert!(normalize("").is_err());
        assert!(normalize("   ").is_err());
        assert!(normalize(r"relative\path").is_err());
        assert!(normalize(r"\\server\share").is_err());
        assert!(normalize(r"\\?\GLOBALROOT\Device\HarddiskVolume1\Windows").is_err());
    }
}
