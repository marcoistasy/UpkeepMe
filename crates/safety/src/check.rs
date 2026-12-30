//! The path check: PLAN section 7, rules 2 to 5 and 7.
//!
//! Port of `Test-SafePath` in Mole's `lib/core/file_ops.ps1`
//! (line 105) and `Test-ProtectedPath`,
//! `Test-MoleProtectedPathForm` and `Get-MoleProtectedPathForms`
//! in `lib/core/base.ps1` (lines 641, 510 and 480). Mole is
//! GPL-3.0; this is a behaviour port. Step 2b is path checks
//! only; the whitelist half of `Test-SafePath` is step 2c,
//! in [`crate::exclusions`] and [`check_path_with_exclusions`].
//!
//! Two stricter-than-Mole rules are added, as instructed:
//! a drive root is refused, and any folder containing a protected
//! folder is refused (for example `C:\Users`). The
//! `CleanProtectedPathSegments` list applies only when the caller
//! states [`Purpose::Cleaning`]; there is no global switch.

use crate::exclusions::ExclusionState;
use crate::lexical::{
    folded_eq, has_segment_sequence, is_above, is_at_or_below, is_drive_root, normalize_lexical,
    segments_of, trimmed_variant,
};
use crate::lists::{
    CLEAN_PROTECTED_PATH_SEGMENTS, EXACT_PROTECTED_PATH_SOURCES, PROTECTED_PATH_SEGMENTS,
};
use crate::locations::SystemLocations;
use crate::{Purpose, RefusalReason};
use platform::final_path::ResolvedPath;

/// The protected folders for one check, each in its typed and its
/// resolved (final) spelling. Built fresh per check from the
/// caller's locations: nothing is cached in a global, so a
/// changed location is never judged by a stale form.
pub(crate) struct ProtectedForms {
    pub(crate) trees: Vec<String>,
    pub(crate) exact: Vec<String>,
    pub(crate) packages: Vec<String>,
}

pub(crate) fn build_protected_forms(
    locations: &SystemLocations,
) -> Result<ProtectedForms, RefusalReason> {
    let mut trees = Vec::new();
    for source in crate::lists::PROTECTED_PATH_SOURCES {
        let Some(raw) = source.value(locations) else {
            return Err(RefusalReason::SystemLocationUnavailable {
                location: source.location_name(),
            });
        };
        push_forms(&mut trees, &raw, source.location_name())?;
    }
    let mut exact = Vec::new();
    for source in EXACT_PROTECTED_PATH_SOURCES {
        let Some(raw) = source.value(locations) else {
            return Err(RefusalReason::SystemLocationUnavailable {
                location: source.location_name(),
            });
        };
        push_forms(&mut exact, &raw, source.location_name())?;
    }
    let packages_raw = format!(
        "{}\\Packages",
        locations.local_appdata.trim_end_matches('\\')
    );
    let mut packages = Vec::new();
    push_forms(&mut packages, &packages_raw, "LOCALAPPDATA")?;
    Ok(ProtectedForms {
        trees,
        exact,
        packages,
    })
}

/// Add the typed spelling of `raw` and, when the entry exists,
/// its resolved spelling, to `out`, deduplicated ignoring
/// letter case. A missing entry contributes only its typed
/// spelling; an entry that exists but cannot be resolved refuses
/// the whole check, because its final spelling is unknown.
fn push_forms(
    out: &mut Vec<String>,
    raw: &str,
    location: &'static str,
) -> Result<(), RefusalReason> {
    let typed = normalize_lexical(raw)
        .map_err(|_| RefusalReason::SystemLocationUnavailable { location })?;
    if !out.iter().any(|form| folded_eq(form, &typed)) {
        out.push(typed.clone());
    }
    match platform::final_path(&typed) {
        Ok(ResolvedPath::NotFound) => Ok(()),
        Ok(ResolvedPath::Resolved(resolved)) => {
            let resolved = normalize_lexical(&resolved)?;
            if !out.iter().any(|form| folded_eq(form, &resolved)) {
                out.push(resolved);
            }
            Ok(())
        }
        Ok(ResolvedPath::Unresolvable) => Err(RefusalReason::Unresolvable),
        Err(_) => Err(RefusalReason::Unresolvable),
    }
}

/// Judge one normalized spelling against every protected rule.
/// `Ok(())` means this spelling is not protected; it says
/// nothing about the other spelling, which the caller judges
/// separately. `except_trees` names protected-tree forms this
/// spelling may sit below: only the Program Files roots, and
/// only for the program-folder recycle, which has already
/// proved the folder is strictly inside one of them. Every
/// other rule still applies, including the parent-of-protected
/// rule, so a Program Files root itself still refuses.
fn judge_normalized(
    normalized: &str,
    purpose: Purpose,
    forms: &ProtectedForms,
    except_trees: &[String],
) -> Result<(), RefusalReason> {
    if is_drive_root(normalized) {
        return Err(RefusalReason::DriveRoot);
    }
    let segments = segments_of(normalized);
    if PROTECTED_PATH_SEGMENTS
        .iter()
        .any(|pattern| has_segment_sequence(&segments, pattern))
    {
        return Err(RefusalReason::ProtectedSegment);
    }
    if purpose == Purpose::Cleaning
        && CLEAN_PROTECTED_PATH_SEGMENTS
            .iter()
            .any(|pattern| has_segment_sequence(&segments, pattern))
    {
        return Err(RefusalReason::CleanProtectedSegment);
    }
    if forms.exact.iter().any(|form| folded_eq(normalized, form)) {
        return Err(RefusalReason::ProfileRoot);
    }
    if forms
        .trees
        .iter()
        .filter(|form| !except_trees.iter().any(|except| folded_eq(form, except)))
        .any(|form| is_at_or_below(normalized, form))
    {
        return Err(RefusalReason::ProtectedTree);
    }
    for form in &forms.packages {
        if is_at_or_below(normalized, form)
            && !(purpose == Purpose::Cleaning && is_teams_cache(normalized, form))
        {
            return Err(RefusalReason::Packages);
        }
    }
    if forms
        .trees
        .iter()
        .chain(forms.exact.iter())
        .chain(forms.packages.iter())
        .any(|form| is_above(normalized, form))
    {
        return Err(RefusalReason::ParentOfProtected);
    }
    Ok(())
}

/// Judge a normalized spelling, including its trailing-dot/space
/// trimmed alias: if the alias is protected, that refusal wins;
/// otherwise a spelling that needs trimming is refused as an
/// ambiguous alias.
fn judge_spelling(
    normalized: &str,
    purpose: Purpose,
    forms: &ProtectedForms,
    except_trees: &[String],
) -> Result<(), RefusalReason> {
    judge_normalized(normalized, purpose, forms, except_trees)?;
    match trimmed_variant(normalized) {
        Ok(None) => Ok(()),
        Ok(Some(trimmed)) => {
            judge_normalized(&trimmed, purpose, forms, except_trees)?;
            Err(RefusalReason::UnsafeAlias)
        }
        Err(err) => Err(err),
    }
}

/// Whether `normalized`, which is at or below the `packages`
/// form, is one of the Teams WebView disposable leaves Mole
/// allows during clean:
///
/// `Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\<profile>\<Cache|Code Cache|GPUCache>`
///
/// The caller only consults this when `purpose == Cleaning`;
/// for every other purpose the Packages rule refuses outright.
fn is_teams_cache(normalized: &str, packages: &str) -> bool {
    let candidate = crate::lexical::fold_case(normalized);
    let root = crate::lexical::fold_case(packages);
    let Some(relative) = candidate.strip_prefix(&root) else {
        return false;
    };
    let parts: Vec<&str> = relative
        .split('\\')
        .filter(|part| !part.is_empty())
        .collect();
    parts.len() >= 7
        && parts[0] == "msteams_8wekyb3d8bbwe"
        && parts[1] == "localcache"
        && parts[2] == "microsoft"
        && parts[3] == "msteams"
        && parts[4] == "ebwebview"
        && matches!(parts[6], "cache" | "code cache" | "gpucache")
}

/// Check `path` for `purpose`, using the real system locations.
/// Refuses everything when a location cannot be read.
pub fn check_path(path: &str, purpose: Purpose) -> Result<(), RefusalReason> {
    check_path_with_locations(path, purpose, &SystemLocations::from_env()?)
}

/// Check `path` for `purpose` against already-built protected
/// `forms` (from [`build_protected_forms`]) and the exclusion
/// state loaded once for the run (rule 10). The protected rules
/// run first, then the exclusion is judged on both the spelling
/// given and its final resolved form, as `Test-SafePath`
/// judges both spellings: a whitelisted root that is itself a
/// junction matches only its typed spelling, and a resolved
/// target may fall under an exclusion the typed spelling misses.
/// An unreadable user list refuses everything with
/// [`RefusalReason::ExclusionsUnreadable`]. Building the forms
/// once and reusing them is what lets the removal door check a
/// large tree without resolving the protected folders again
/// for every entry.
pub(crate) fn check_path_with_forms(
    path: &str,
    purpose: Purpose,
    forms: &ProtectedForms,
    exclusions: &ExclusionState,
) -> Result<(), RefusalReason> {
    let normalized = normalize_lexical(path)?;
    judge_spelling(&normalized, purpose, forms, &[])?;
    let resolved = resolve_candidate(&normalized)?;
    if !folded_eq(&resolved, &normalized) {
        judge_spelling(&resolved, purpose, forms, &[])?;
    }
    if exclusions.retain_all() {
        return Err(RefusalReason::ExclusionsUnreadable);
    }
    if exclusions.is_excluded(&normalized) {
        return Err(RefusalReason::Excluded);
    }
    if !folded_eq(&resolved, &normalized) && exclusions.is_excluded(&resolved) {
        return Err(RefusalReason::Excluded);
    }
    Ok(())
}

/// Check `path` for `purpose` against the supplied locations and
/// the exclusion state loaded once for the run (rule 10). The
/// protected forms are built once for this one check.
pub fn check_path_with_exclusions(
    path: &str,
    purpose: Purpose,
    locations: &SystemLocations,
    exclusions: &ExclusionState,
) -> Result<(), RefusalReason> {
    locations.validate()?;
    let forms = build_protected_forms(locations)?;
    check_path_with_forms(path, purpose, &forms, exclusions)
}

/// Check `path` for `purpose` against the supplied locations.
///
/// Judges both the spelling given and its final resolved form:
/// either being protected refuses the path, as does a path that
/// exists but cannot be resolved. A not-found path is judged on
/// its lexical spelling alone, so planning for a candidate that
/// does not exist yet still works.
pub fn check_path_with_locations(
    path: &str,
    purpose: Purpose,
    locations: &SystemLocations,
) -> Result<(), RefusalReason> {
    locations.validate()?;
    let forms = build_protected_forms(locations)?;
    let normalized = normalize_lexical(path)?;
    judge_spelling(&normalized, purpose, &forms, &[])?;
    let resolved = resolve_candidate(&normalized)?;
    if folded_eq(&resolved, &normalized) {
        Ok(())
    } else {
        judge_spelling(&resolved, purpose, &forms, &[])
    }
}

/// The final spelling of `normalized`, resolving the longest
/// existing prefix when the whole path does not exist: a short
/// name or junction in a parent still leads to a protected tree
/// even when the child itself is only a candidate that does not
/// exist yet. A prefix that exists but cannot be resolved
/// refuses the whole check.
pub(crate) fn resolve_candidate(normalized: &str) -> Result<String, RefusalReason> {
    let mut current = normalized;
    loop {
        match platform::final_path(current) {
            Ok(ResolvedPath::Resolved(resolved)) => {
                let resolved = normalize_lexical(&resolved)?;
                if current == normalized {
                    return Ok(resolved);
                }
                let suffix = if is_drive_root(current) {
                    &normalized[current.len() - 1..]
                } else {
                    &normalized[current.len()..]
                };
                return Ok(if resolved.ends_with('\\') {
                    format!("{}{}", resolved, suffix.trim_start_matches('\\'))
                } else {
                    format!("{resolved}{suffix}")
                });
            }
            Ok(ResolvedPath::NotFound) => {
                let Some(parent) = parent_of(current) else {
                    return Ok(normalized.to_owned());
                };
                current = parent;
            }
            Ok(ResolvedPath::Unresolvable) => return Err(RefusalReason::Unresolvable),
            Err(_) => return Err(RefusalReason::Unresolvable),
        }
    }
}

/// The typed and resolved spellings of the two Program Files
/// roots under `locations`. A root that exists but cannot be
/// resolved refuses the whole check, as in
/// [`build_protected_forms`].
pub(crate) fn program_file_forms(
    locations: &SystemLocations,
) -> Result<Vec<String>, RefusalReason> {
    let mut out: Vec<String> = Vec::new();
    for raw in [&locations.program_files, &locations.program_files_x86] {
        let typed = normalize_lexical(raw)?;
        if !out.iter().any(|form| folded_eq(form, &typed)) {
            out.push(typed.clone());
        }
        match platform::final_path(&typed) {
            Ok(ResolvedPath::NotFound) => {}
            Ok(ResolvedPath::Resolved(resolved)) => {
                let resolved = normalize_lexical(&resolved)?;
                if !out.iter().any(|form| folded_eq(form, &resolved)) {
                    out.push(resolved);
                }
            }
            Ok(ResolvedPath::Unresolvable) | Err(_) => {
                return Err(RefusalReason::Unresolvable);
            }
        }
    }
    Ok(out)
}

/// Like [`check_path_with_forms`], except that `except_trees`
/// (the Program Files roots) do not refuse a path below them.
/// This is the only exception to the Program Files protection,
/// and it is used solely by the program-folder recycle, which
/// has already proved the folder strictly inside one of those
/// roots with the full ownership check. Protected segments,
/// Windows Defender and every other protected tree, exclusions
/// on both spellings, and the alias, drive-root and
/// parent-of-protected rules all still apply.
pub(crate) fn check_path_with_forms_except_trees(
    path: &str,
    purpose: Purpose,
    forms: &ProtectedForms,
    exclusions: &ExclusionState,
    except_trees: &[String],
) -> Result<(), RefusalReason> {
    let normalized = normalize_lexical(path)?;
    judge_spelling(&normalized, purpose, forms, except_trees)?;
    let resolved = resolve_candidate(&normalized)?;
    if !folded_eq(&resolved, &normalized) {
        judge_spelling(&resolved, purpose, forms, except_trees)?;
    }
    if exclusions.retain_all() {
        return Err(RefusalReason::ExclusionsUnreadable);
    }
    if exclusions.is_excluded(&normalized) {
        return Err(RefusalReason::Excluded);
    }
    if !folded_eq(&resolved, &normalized) && exclusions.is_excluded(&resolved) {
        return Err(RefusalReason::Excluded);
    }
    Ok(())
}

/// The parent of a normalized drive-letter path, or `None` for
/// the drive root itself.
fn parent_of(normalized: &str) -> Option<&str> {
    if is_drive_root(normalized) {
        return None;
    }
    let segments = segments_of(normalized);
    if segments.is_empty() {
        return None;
    }
    if segments.len() == 1 {
        return Some(&normalized[..3]);
    }
    let cut = normalized[3..].rfind('\\')?;
    Some(&normalized[..3 + cut])
}
