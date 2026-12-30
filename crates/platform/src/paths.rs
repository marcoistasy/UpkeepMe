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
    // `path.get(..n)` returns `None` when `n` splits a multi-byte
    // character instead of panicking, so non-ASCII paths such as
    // `C:\é` or `C:\日本語` are simply not prefix matches.
    let head = path.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        path.get(prefix.len()..)
    } else {
        None
    }
}

/// The `\\?\` form of a normalized drive-letter path. Opening in
/// this form stops Windows from reinterpreting the spelling (trailing
/// dots and spaces, 8.3 names) and allows paths longer than the
/// legacy 260-character limit. Callers normalize first, then open
/// through this spelling.
pub(crate) fn extended(normalized: &str) -> String {
    format!(r"\\?\{normalized}")
}

/// Lexically normalize a path to the ordinary `C:\…` spelling: expands
/// `.` and `..`, folds extended prefixes, and strips trailing
/// backslashes. This is the `Path::GetFullPath` step Mole runs before
/// any judgement. It makes no filesystem access, so it cannot be
/// fooled by a link, but it also cannot see one: callers that need the
/// final path use [`crate::final_path`].
///
/// Fails when the path is empty or whitespace-only, contains a `/`
/// or a NUL character, has a colon after the drive colon, starts
/// with a non-letter drive, or has a segment ending in a dot or a
/// space. Those spellings are reinterpreted by Windows (a trailing
/// dot or space, or a forward slash, names a different entry than
/// the spelling suggests), so they are refused rather than folded.
/// UNC and device paths are refused here on purpose: Mole's
/// `Get-MolePathSnapshot` accepts only `^[A-Za-z]:\`, and `safety`
/// treats the `Err` as "protected".
pub(crate) fn normalize(path: &str) -> Result<String, PlatformError> {
    if path.trim().is_empty() || path.contains('/') || path.contains('\0') {
        return Err(PlatformError::new("normalize path", path));
    }
    // Fold the prefix first so the root check below sees one spelling.
    let Some(folded) = fold_prefix(path) else {
        return Err(PlatformError::new("normalize path", path));
    };
    if folded.is_empty() {
        return Err(PlatformError::new("normalize path", path));
    }
    // A drive-letter root is exactly `X:\`, with a letter drive.
    // UNC and device paths fall through to the error below.
    let bytes = folded.as_bytes();
    if !(bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'\\')
    {
        return Err(PlatformError::new("normalize path", path));
    }
    if folded[2..].contains(':') {
        return Err(PlatformError::new("normalize path", path));
    }
    let mut parts: Vec<&str> = Vec::new();
    for segment in folded[3..].split('\\') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            seg => {
                if seg.ends_with('.') || seg.ends_with(' ') || is_reserved_device_name(seg) {
                    return Err(PlatformError::new("normalize path", path));
                }
                parts.push(seg);
            }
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

/// Whether a segment names a reserved Windows device (`CON`, `PRN`,
/// `AUX`, `NUL`, `COM1`-`COM9`, `LPT1`-`LPT9`, with or without an
/// extension). Such spellings are refused rather than opened, so a
/// device can never be mistaken for a file in a folder.
fn is_reserved_device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or("");
    let upper = stem.trim_end_matches(['.', ' ']).to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || matches!(
            upper.as_str(),
            "COM1"
                | "COM2"
                | "COM3"
                | "COM4"
                | "COM5"
                | "COM6"
                | "COM7"
                | "COM8"
                | "COM9"
                | "LPT1"
                | "LPT2"
                | "LPT3"
                | "LPT4"
                | "LPT5"
                | "LPT6"
                | "LPT7"
                | "LPT8"
                | "LPT9"
        )
}

#[cfg(test)]
mod tests {
    use super::{fold_prefix, normalize, strip_prefix_ci};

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

    #[test]
    fn strip_prefix_ci_does_not_panic_on_non_ascii_paths() {
        // Each prefix is longer in bytes than the first character(s)
        // after `C:\`, so slicing at `prefix.len()` splits a
        // multi-byte character and panics. `path.get(..n)` must be used.
        assert_eq!(strip_prefix_ci(r"C:\é", r"\\?\C:\"), None);
        assert_eq!(strip_prefix_ci(r"C:\Caché\x", r"\\?\C:\"), None);
        assert_eq!(strip_prefix_ci(r"C:\日本語", r"\\?\C:\"), None);
        assert_eq!(strip_prefix_ci(r"C:\é", r"\\?\C:"), None);
        assert_eq!(strip_prefix_ci("é", "\\\\?\\"), None);
        assert_eq!(strip_prefix_ci("日本語", "\\\\?\\"), None);
    }

    #[test]
    fn normalize_refuses_forward_slash_nul_and_colon_after_drive() {
        assert!(normalize(r"C:/a/b").is_err());
        assert!(normalize("C:\\a/b").is_err());
        assert!(normalize("C:\\a\u{0}b").is_err());
        assert!(normalize(r"C:\a:b").is_err());
        assert!(normalize(r"C:\a\b:c").is_err());
        // The drive colon itself is fine.
        assert!(normalize(r"C:\a\b").is_ok());
    }

    #[test]
    fn normalize_refuses_non_letter_drive_and_trailing_dot_or_space_segment() {
        assert!(normalize(r"1:\a").is_err());
        assert!(normalize(r":\a").is_err());
        assert!(normalize(r"C:\foo.").is_err());
        assert!(normalize(r"C:\foo ").is_err());
        assert!(normalize(r"C:\a\foo.\bar").is_err());
        assert!(normalize(r"C:\a\foo \bar").is_err());
        assert!(normalize(r"C:\foo. ").is_err());
        assert!(normalize(r"C:\a\b").is_ok());
    }
}
