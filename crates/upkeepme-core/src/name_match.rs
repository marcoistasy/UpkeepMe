//! Matching a folder or item name against an app's name, and
//! rating the match.
//!
//! Behaviour port of `ConfidenceGenerators` in
//! `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceGenerators.cs`
//! (BCU, Apache-2.0), using the existing
//! [`crate::sift4::simplest_distance`] and the
//! [`ConfidenceReason`] numbers from step 5a. The callers pass
//! the app's already-trimmed display name and publisher (BCU's
//! `DisplayNameTrimmed` and `PublisherTrimmed`); this module
//! does not trim them again, and an unknown name or publisher
//! stays the caller's decision, as in step 5a's design.
//!
//! Every limit in the reference, in the order the code checks
//! them:
//!
//! `match_string_to_product_name`:
//! 1. The item name is normalised first: `_` becomes a space,
//!    then lowercased and trimmed. The product name is only
//!    lowercased. Lengths count characters (BCU counts UTF-16
//!    code units; see `sift4`).
//! 2. If the shorter of the two names has 4 or fewer
//!    characters, the match fails (`-1`).
//! 3. A distance of 0 or 1 is a perfect match and is
//!    returned as-is.
//! 4. If the publisher is longer than 4 characters and occurs
//!    in the product name, it is removed (every occurrence)
//!    and the result trimmed. A trimmed name of 4 or fewer
//!    characters fails at once (`-1`). A trimmed distance of
//!    0 or 1 is returned. Otherwise the checks below run on the
//!    untrimmed name.
//! 5. If either name contains the other, the result is `2`.
//! 6. Hard cut-off: the distance is returned only when it is
//!    strictly below `shorter_length / 3` (integer division).
//!    Otherwise the match fails (`-1`).
//!
//! `item_name_equals_company_name`:
//! 7. The publisher and the item name are lowercased only (no
//!    `_` or trim handling). True when the publisher differs
//!    from the display name and the publisher contains the
//!    item name. There is no length limit. An empty item name
//!    is contained in every publisher, as in BCU.
//!
//! `generate_confidence`:
//! 8. A similarity below 0 gives no records at all.
//! 9. Similarity below 2 is a perfect match (`+2`); 2 or more
//!    is a dodgy match (`-2`).
//! 10. A depth record follows, unnamed, worth `2 - 2 * |level|`
//!     (BCU's `2 - Math.Abs(level) * 2`; non-negative levels
//!     give 2 minus twice the level).
//! 11. `ItemNameEqualsCompanyName` (`-2`) when the check above
//!     holds.
//! 12. Only at `level > 0`: when the publisher contains the
//!     last part of the parent path (after the last `\`, `_`
//!     as spaces, lowercased; a path with no `\` has an empty
//!     last part, which every publisher contains), a
//!     `CompanyNameMatch` (`+4`).
//! 13. When the parent path is given and is a known folder, a
//!     `DirectlyInsideKnownFolder` (`-1`). The caller supplies
//!     that answer; BCU's known-folder list is not ported here.
//!
//! BCU passes `maxOffset = 1` to `Sift4.SimplestDistance` in
//! these two checks. Step 5b asked for the existing
//! `simplest_distance`, which is fixed at `maxOffset = 3` for
//! `CompareStrings`, so no new parameter was added.

use crate::leftovers::ConfidenceReason;
use crate::sift4::simplest_distance;

/// One confidence record as BCU's `ConfidenceGenerators`
/// yields it: a named [`ConfidenceReason`], or the unnamed
/// depth record, which BCU creates as a bare
/// `new ConfidenceRecord(change)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConfidenceRecord {
    /// How much this record moves the total.
    pub change: i32,
    /// The reason, or `None` for the unnamed depth record.
    pub reason: Option<ConfidenceReason>,
}

impl ConfidenceRecord {
    /// A record carrying one of step 5a's reasons.
    pub fn named(reason: ConfidenceReason) -> Self {
        Self {
            change: reason.change(),
            reason: Some(reason),
        }
    }

    /// A record with no reason: the depth record from
    /// [`generate_confidence`].
    pub fn unnamed(change: i32) -> Self {
        Self {
            change,
            reason: None,
        }
    }
}

/// The total of the records' numbers, as BCU's
/// `ConfidenceCollection.GetRawConfidence` sums them.
pub fn raw_confidence_records(records: &[ConfidenceRecord]) -> i32 {
    records.iter().map(|record| record.change).sum()
}

/// The depth score for a level: `2 - 2 * |level|`.
pub fn depth_score(level: i32) -> i32 {
    2 - level.abs() * 2
}

/// Match an item name against an app's display name: `-1` if
/// the match fails, `0` or `1` if it is perfect, `2` if it is
/// dodgy, or the distance itself when it passes the hard
/// cut-off. See the limits in this module's documentation.
pub fn match_string_to_product_name(display_name: &str, publisher: &str, item_name: &str) -> i32 {
    let product_name = display_name.to_lowercase();
    let item_name = item_name.replace('_', " ").to_lowercase();
    let item_name = item_name.trim();
    let lowest_length = product_name.chars().count().min(item_name.chars().count());

    // Don't match short strings.
    if lowest_length <= 4 {
        return -1;
    }

    let result = simplest_distance(&product_name, item_name);

    // Strings match perfectly.
    if result <= 1 {
        return result as i32;
    }

    // If the product name contains the company name, try
    // trimming it and testing again.
    let publisher = publisher.to_lowercase();
    // A publisher equal to the whole product name trims
    // it to nothing; the retry can only fail, so the
    // containment and cut-off checks below decide instead.
    if publisher != product_name
        && publisher.chars().count() > 4
        && product_name.contains(&publisher)
    {
        let trimmed_product_name_owned = product_name.replace(&publisher, "");
        let trimmed_product_name = trimmed_product_name_owned.trim();
        if trimmed_product_name.chars().count() <= 4 {
            return -1;
        }
        let trimmed_result = simplest_distance(trimmed_product_name, item_name);
        if trimmed_result <= 1 {
            return trimmed_result as i32;
        }
    }

    let dir_to_name = item_name.contains(&product_name);
    let name_to_dir = product_name.contains(item_name);
    if dir_to_name || name_to_dir {
        return 2;
    }

    // Hard cut-off if the difference is more than a third of
    // the checked name.
    if result < lowest_length / 3 {
        return result as i32;
    }
    -1
}

/// Whether the item name is inside the app's publisher, and the
/// publisher is not the display name itself. See limit 7 in
/// this module's documentation.
pub fn item_name_equals_company_name(display_name: &str, publisher: &str, item_name: &str) -> bool {
    let publisher = publisher.to_lowercase();
    !publisher.eq_ignore_ascii_case(display_name) && publisher.contains(&item_name.to_lowercase())
}

/// The last part of a Windows path after the last `\`, as
/// BCU's `PathTools.GetName` returns it: an empty string
/// when there is no `\` or nothing follows the last one.
fn last_path_part(parent_path: &str) -> &str {
    let trimmed = parent_path.trim_end_matches(['"', ' ', '\\']);
    match trimmed.rfind('\\') {
        Some(index) if index + 1 < trimmed.len() => &trimmed[index + 1..],
        _ => "",
    }
}

/// Rate an item name against an app, given the similarity
/// [`match_string_to_product_name`] returned. `parent_path`
/// is the item's parent folder, and `parent_is_known_folder`
/// is the caller's answer to whether that parent is a known
/// folder. Records come in BCU's order; a negative
/// `similarity` gives none. See limits 8 to 13 in this
/// module's documentation.
pub fn generate_confidence(
    item_name: &str,
    display_name: &str,
    publisher: &str,
    similarity: i32,
    parent_path: Option<&str>,
    level: i32,
    parent_is_known_folder: bool,
) -> Vec<ConfidenceRecord> {
    if similarity < 0 {
        return Vec::new();
    }
    let mut records = vec![
        ConfidenceRecord::named(if similarity < 2 {
            ConfidenceReason::ProductNamePerfectMatch
        } else {
            ConfidenceReason::ProductNameDodgyMatch
        }),
        // Base rating according to path depth. 0 is best.
        ConfidenceRecord::unnamed(depth_score(level)),
    ];
    if item_name_equals_company_name(display_name, publisher, item_name) {
        records.push(ConfidenceRecord::named(
            ConfidenceReason::ItemNameEqualsCompanyName,
        ));
    }
    if level > 0
        && let Some(parent_path) = parent_path
    {
        let parent_name = last_path_part(parent_path).replace('_', " ").to_lowercase();
        if publisher.to_lowercase().contains(&parent_name) {
            records.push(ConfidenceRecord::named(ConfidenceReason::CompanyNameMatch));
        }
    }
    if parent_path.is_some() && parent_is_known_folder {
        records.push(ConfidenceRecord::named(
            ConfidenceReason::DirectlyInsideKnownFolder,
        ));
    }
    records
}

/// BCU's two-argument `GenerateConfidence`: match the name
/// first, then rate it at level 0 with no parent path.
pub fn generate_confidence_for_name(
    item_name: &str,
    display_name: &str,
    publisher: &str,
) -> Vec<ConfidenceRecord> {
    let similarity = match_string_to_product_name(display_name, publisher, item_name);
    generate_confidence(
        item_name,
        display_name,
        publisher,
        similarity,
        None,
        0,
        false,
    )
}
