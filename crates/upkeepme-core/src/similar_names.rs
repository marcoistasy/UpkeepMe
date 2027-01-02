//! The two "another app may own this too" penalties: a leftover
//! whose name may belong to a similarly named app, and a folder
//! another app is still installed in.
//!
//! Behaviour port of `TestForSimilarNames` in
//! `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceGenerators.cs`
//! and of `CheckIfDirIsStillUsed` and `GetOtherInstallLocations`
//! in
//! `ref/bcu/source/UninstallTools/Junk/Finders/JunkCreatorBase.cs`
//! (BCU, Apache-2.0). The penalties reuse the
//! [`ConfidenceReason`] numbers from step 5a:
//! `UsedBySimilarNamedApp` is -2 and `DirectoryStillUsed` is
//! -7. A penalty only lowers a rating; it never removes
//! anything (Phase 5 rule 3).
//!
//! Every limit in the reference, in the order the code checks
//! it:
//!
//! `test_for_similar_names`:
//! 1. No leftovers at all: nothing happens.
//! 2. An other app whose display name contains this app's
//!    display name is filtered out first, so an app such as
//!    `AppX Extended` does not penalise leftovers of `AppX`
//!    in the next step. The caller passes only other apps
//!    (BCU's `GetOtherUninstallers`, by identity); this
//!    function only applies the contains filter.
//! 3. Every leftover whose name occurs inside a remaining
//!    other app's display name gets the penalty.
//! 4. Only with two or more leftovers: leftovers whose name
//!    contains, or is contained in, this app's display name
//!    are ordered by [`crate::sift4::simplest_distance`]
//!    from this app's name, and every one except the first
//!    (the best match) gets the penalty. The sort is stable,
//!    so ties keep their given order.
//! 5. A leftover picked in both branches gets the penalty
//!    once: [`Leftover::add_reason`] de-duplicates.
//!
//! `Contains` is BCU's ordinal, case-sensitive substring
//! test, as in Rust's `str::contains`. An empty name is
//! contained in every name, as in BCU. The callers pass
//! BCU's already-trimmed display names, as in step 5b.
//! BCU passes `maxOffset = 100` to `Sift4.SimplestDistance`
//! when ordering; the existing `simplest_distance` is fixed
//! at `maxOffset = 3` (see `crate::sift4`), so that order
//! may differ for names far from this app's name.
//!
//! `check_if_dir_is_still_used`:
//! 6. An empty `location` is never still used.
//! 7. An other install location counts when it is the same
//!    folder, or a folder inside `location`, compared by
//!    whole path parts and case-insensitively, ignoring a
//!    trailing `\` on either side. BCU used a plain prefix
//!    test, so `C:\Games\Foo` also "matched"
//!    `C:\Games\Foobar`; Phase 5 rule 4 forbids that, so
//!    this port requires a `\` boundary.
//!
//! `other_install_locations` is BCU's select-and-filter only:
//! the other apps (without the target) are the caller's
//! `GetOtherUninstallers` result, and only their non-empty,
//! known install locations are returned. An unknown
//! location (`None`) is skipped, never treated as empty
//! or as still used.

use crate::leftovers::{ConfidenceReason, Leftover};
use crate::sift4::simplest_distance;

/// Another installed app, as the two checks in this module
/// see it: its already-trimmed display name and its install
/// location. `None` means the location could not be read,
/// not that there is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtherApp<'a> {
    /// The app's display name, already trimmed.
    pub display_name: &'a str,
    /// The app's install location, or `None` when unknown.
    pub install_location: Option<&'a str>,
}

/// One leftover to rate, with the name its search found it
/// by: the file name without extension, or the registry key
/// name, as BCU passes to `TestForSimilarNames`.
pub struct NamedLeftover<'a> {
    /// The name the search matched on.
    pub item_name: &'a str,
    /// The leftover to penalise.
    pub leftover: &'a mut Leftover,
}

/// Port of `ConfidenceGenerators.TestForSimilarNames`: add
/// `UsedBySimilarNamedApp` (-2) to every leftover that may
/// belong to another app, following the limits in this
/// module's documentation. `others` holds the other apps
/// only; this app's own display name is `this_display_name`.
pub fn test_for_similar_names(
    this_display_name: &str,
    others: &[OtherApp<'_>],
    candidates: &mut [NamedLeftover<'_>],
) {
    if candidates.is_empty() {
        return;
    }

    // Other apps whose name contains this app's name do not
    // penalise in the first branch; the second branch
    // handles the `AppX` / `AppX Extended` pair instead.
    let other_filtered: Vec<&str> = others
        .iter()
        .map(|app| app.display_name)
        .filter(|other_name| !other_name.contains(this_display_name))
        .collect();

    let mut sketchy: Vec<usize> = Vec::new();
    for (index, candidate) in candidates.iter().enumerate() {
        if other_filtered
            .iter()
            .any(|other_name| other_name.contains(candidate.item_name))
        {
            sketchy.push(index);
        }
    }

    if candidates.len() >= 2 {
        // Closest name first; `sort_by_key` is stable, as
        // BCU's `OrderBy` is, so ties keep their order.
        // `skip(1)` keeps the best match and penalises the
        // rest.
        let mut related: Vec<usize> = candidates
            .iter()
            .enumerate()
            .filter(|(_, candidate)| {
                candidate.item_name.contains(this_display_name)
                    || this_display_name.contains(candidate.item_name)
            })
            .map(|(index, _)| index)
            .collect();
        related.sort_by_key(|&index| {
            simplest_distance(candidates[index].item_name, this_display_name)
        });
        sketchy.extend(related.into_iter().skip(1));
    }

    for index in sketchy {
        // De-duplicated by `add_reason`, so a candidate
        // picked in both branches is penalised once.
        candidates[index]
            .leftover
            .add_reason(ConfidenceReason::UsedBySimilarNamedApp);
    }
}

/// Port of `JunkCreatorBase.GetOtherInstallLocations`,
/// minus its `GetOtherUninstallers` step: the other apps'
/// install locations, in order, dropping unknown (`None`)
/// and empty locations.
pub fn other_install_locations<'a>(others: &[OtherApp<'a>]) -> Vec<&'a str> {
    others
        .iter()
        .filter_map(|app| app.install_location)
        .filter(|location| !location.is_empty())
        .collect()
}

/// Port of `JunkCreatorBase.CheckIfDirIsStillUsed`: true
/// when another app's install location is `location`
/// itself or a folder inside it, by whole path parts (see
/// limit 7 in this module's documentation). An empty
/// `location` is never still used.
pub fn check_if_dir_is_still_used(location: &str, other_install_locations: &[&str]) -> bool {
    if location.is_empty() {
        return false;
    }
    let location = trim_trailing_separators(location);
    other_install_locations.iter().any(|other| {
        let other = trim_trailing_separators(other);
        other.eq_ignore_ascii_case(location)
            || (other.len() > location.len()
                && other.is_char_boundary(location.len())
                && other[..location.len()].eq_ignore_ascii_case(location)
                && other.as_bytes()[location.len()] == b'\\')
    })
}

/// A path without trailing `\` characters. A drive root
/// such as `C:\` becomes `C:`, which still matches only
/// paths on that drive.
fn trim_trailing_separators(path: &str) -> &str {
    path.trim_end_matches('\\')
}
