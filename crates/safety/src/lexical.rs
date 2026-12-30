//! Lexical path work for the protection check.
//!
//! Ports the lexical half of Mole's `Test-ProtectedPath` in
//! `lib/core/base.ps1`: `Convert-MoleProtectionPathForm` prefix
//! folding, `Get-MoleTrimmedSegmentPath` trailing-dot/space
//! trimming, and `Test-PathHasSegment` whole-segment matching.
//! Mole is GPL-3.0; this is a behaviour port.
//!
//! The final (resolved) spelling comes from
//! `platform::final_path`; this module never touches the file
//! system, so a spelling that cannot be judged here is refused
//! before any filesystem call.

use crate::RefusalReason;

/// Unicode case folding: each character is lowercased with
/// `char::to_lowercase`, so `Ë` folds to `ë` and `É` to `é` as
/// well as ASCII letters fold. `str::to_lowercase` on the whole
/// string is the same operation; comparing folded strings is what
/// makes `C:\Users\ZOË` match `C:\Users\Zoë`, where
/// `eq_ignore_ascii_case` would not.
pub(crate) fn fold_case(text: &str) -> String {
    text.chars().flat_map(char::to_lowercase).collect()
}

/// Whether two spellings are equal ignoring the case of every
/// letter.
pub(crate) fn folded_eq(a: &str, b: &str) -> bool {
    fold_case(a) == fold_case(b)
}

/// The segments of a normalized drive-letter path (`X:\a\b` gives
/// `["a", "b"]`; the root gives an empty list).
pub(crate) fn segments_of(normalized: &str) -> Vec<&str> {
    normalized.get(3..).map_or_else(Vec::new, |rest| {
        rest.split('\\')
            .filter(|segment| !segment.is_empty())
            .collect()
    })
}

/// Whether `segments` contains `pattern` as consecutive whole
/// segments, ignoring the case of every letter. A pattern such as
/// `Microsoft\Crypto` therefore does not match
/// `Microsoft\Cryptography`, and `Cookies` does not match
/// `CookiesBackup`.
pub(crate) fn has_segment_sequence(segments: &[&str], pattern: &str) -> bool {
    let needle: Vec<&str> = pattern.split('\\').collect();
    if needle.is_empty() || needle.len() > segments.len() {
        return false;
    }
    segments.windows(needle.len()).any(|window| {
        window
            .iter()
            .zip(needle.iter())
            .all(|(a, b)| fold_case(a) == fold_case(b))
    })
}

/// Whether `normalized` is a drive root, `X:\`.
pub(crate) fn is_drive_root(normalized: &str) -> bool {
    normalized.len() == 3 && normalized.ends_with('\\')
}

/// Whether `candidate` is `ancestor` itself or below it, on a
/// whole-segment boundary, ignoring letter case. `C:\Program
/// Files` is at or below `C:\Program Files`; `C:\Program Files2`
/// is not.
pub(crate) fn is_at_or_below(candidate: &str, ancestor: &str) -> bool {
    let (candidate, ancestor) = (fold_case(candidate), fold_case(ancestor));
    candidate == ancestor || candidate.starts_with(&format!("{ancestor}\\"))
}

/// Whether `candidate` is a proper ancestor of `descendant`, on a
/// whole-segment boundary, ignoring letter case.
pub(crate) fn is_above(candidate: &str, descendant: &str) -> bool {
    let (candidate, descendant) = (fold_case(candidate), fold_case(descendant));
    descendant.starts_with(&format!("{candidate}\\"))
}

/// Normalize a spelling lexically to `X:\...` form: fold
/// `\\?\`, `\\.\` and `\??\` prefixes, expand `.` and `..`, and
/// collapse duplicate separators. No filesystem access.
///
/// Refuses (fail closed, PLAN section 7 rule 2) an empty path,
/// a `/`, a NUL, a relative or drive-relative spelling, a network
/// path, a `GLOBALROOT` device path, and a `:` after the drive
/// colon (an alternate data stream). Trailing dots and spaces
/// on a segment are kept here; [`judge_spelling`] trims them to
/// test for a protected alias and then refuses the spelling.
pub(crate) fn normalize_lexical(raw: &str) -> Result<String, RefusalReason> {
    if raw.trim().is_empty() {
        return Err(RefusalReason::EmptyPath);
    }
    if raw.contains('\0') || raw.contains('/') {
        return Err(RefusalReason::InvalidSpelling);
    }
    let folded = fold_device_prefix(raw)?;
    if folded.starts_with("\\\\") {
        return Err(RefusalReason::NetworkPath);
    }
    let first_segment = folded.split('\\').next().unwrap_or("");
    if folded_eq(first_segment, "GLOBALROOT") {
        return Err(RefusalReason::UnsafeAlias);
    }
    let bytes = folded.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' {
        return Err(RefusalReason::RelativePath);
    }
    if bytes[2] != b'\\' {
        return Err(RefusalReason::RelativePath);
    }
    if folded[3..].contains(':') {
        return Err(RefusalReason::UnsafeAlias);
    }
    let mut parts: Vec<&str> = Vec::new();
    for segment in folded[3..].split('\\') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other if is_reserved_device_name(other) => {
                return Err(RefusalReason::UnsafeAlias);
            }
            other => parts.push(other),
        }
    }
    let mut out = String::with_capacity(folded.len());
    out.push_str(&folded[..2]);
    out.push('\\');
    out.push_str(&parts.join("\\"));
    Ok(out)
}

/// Fold an extended prefix, rejecting network (`UNC`) forms and
/// bare prefixes. The length checks use `get`, so a multi-byte
/// first character cannot panic the slice.
fn fold_device_prefix(raw: &str) -> Result<&str, RefusalReason> {
    for unc in [r"\\?\UNC\", r"\\.\UNC\", r"\??\UNC\"] {
        if starts_with_ci(raw, unc) {
            return Err(RefusalReason::NetworkPath);
        }
    }
    for prefix in [r"\\?\", r"\\.\", r"\??\"] {
        if let Some(rest) = strip_prefix_ci(raw, prefix) {
            return Ok(rest);
        }
    }
    if matches!(raw.to_ascii_uppercase().as_str(), r"\\?" | r"\\." | r"\??") {
        return Err(RefusalReason::InvalidSpelling);
    }
    Ok(raw)
}

/// Whether `text` starts with `prefix`, ASCII case-insensitively.
fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.get(..prefix.len())
        .is_some_and(|head| head.eq_ignore_ascii_case(prefix))
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    if starts_with_ci(text, prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}

/// Whether a segment names a reserved Windows device: `CON`,
/// `PRN`, `AUX`, `NUL`, `COM1` to `COM9` and `LPT1` to `LPT9`,
/// with or without an extension (`CON.txt` is still `CON`).
/// Windows reserves these names in every folder, so a spelling
/// naming one is ambiguous and refused (fail closed). `COM10`
/// and `LPT10` are ordinary names.
pub(crate) fn is_reserved_device_name(segment: &str) -> bool {
    let stem = segment.split('.').next().unwrap_or("");
    let stem = stem.trim_end_matches(['.', ' ']);
    let upper = stem.to_ascii_uppercase();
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

/// The spelling obtained by trimming trailing dots and spaces off
/// every segment of `normalized`, when that differs from
/// `normalized`. Returns `Err(UnsafeAlias)` when a segment
/// trims to nothing (for example `...`), which Windows would
/// reinterpret, and `Ok(None)` when no segment needs trimming.
pub(crate) fn trimmed_variant(normalized: &str) -> Result<Option<String>, RefusalReason> {
    let segments = segments_of(normalized);
    let mut changed = false;
    let mut trimmed: Vec<String> = Vec::with_capacity(segments.len());
    for segment in &segments {
        let value = segment.trim_end_matches(['.', ' ']);
        if value.is_empty() {
            return Err(RefusalReason::UnsafeAlias);
        }
        changed |= value.len() != segment.len();
        trimmed.push(value.to_owned());
    }
    if !changed {
        return Ok(None);
    }
    let mut out = String::with_capacity(normalized.len());
    out.push_str(&normalized[..2]);
    out.push('\\');
    out.push_str(&trimmed.join("\\"));
    Ok(Some(out))
}
