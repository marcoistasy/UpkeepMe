//! Tests for the name-matching port in [`crate::name_match`], from
//! `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceGenerators.cs`
//! (BCU, Apache-2.0). Every limit gets a name that just matches and
//! one that just does not.

use crate::leftovers::ConfidenceReason;
use crate::name_match::{
    ConfidenceRecord, depth_score, generate_confidence, generate_confidence_for_name,
    item_name_equals_company_name, match_string_to_product_name, raw_confidence_records,
};

fn named(reason: ConfidenceReason) -> ConfidenceRecord {
    ConfidenceRecord::named(reason)
}

fn unnamed(change: i32) -> ConfidenceRecord {
    ConfidenceRecord::unnamed(change)
}

// --- MatchStringToProductName: the shortest side must be over 4 ---

#[test]
fn a_name_of_four_or_fewer_characters_never_matches() {
    assert_eq!(match_string_to_product_name("Acme", "", "Acme Editor"), -1);
    assert_eq!(match_string_to_product_name("AcmeX", "", "Acme"), -1);
    // Both sides at 5 do match.
    assert_eq!(match_string_to_product_name("AcmeX", "", "AcmeX"), 0);
    assert_eq!(match_string_to_product_name("AcmeX", "", "AcmeY"), 1);
}

// --- MatchStringToProductName: distance 1 is perfect, 2 is not ---

#[test]
fn a_distance_of_one_is_perfect_and_two_is_dodgy() {
    // One deleted character.
    assert_eq!(
        match_string_to_product_name("Acme Editor", "", "Acme Edtor"),
        1
    );
    // Two edits, still under the hard cut-off for an 11-letter name.
    assert_eq!(
        match_string_to_product_name("Acme Editor", "", "Acme Edtox"),
        2
    );
}

// --- MatchStringToProductName: the hard cut-off ---

#[test]
fn the_hard_cut_off_is_strict() {
    // Lowest length 10, so the cut-off is 10 / 3 = 3: a distance
    // of 2 passes and a distance of 3 does not.
    assert_eq!(
        match_string_to_product_name("AcmeEditor", "", "AcmeExxtor"),
        2
    );
    assert_eq!(
        match_string_to_product_name("AcmeEditor", "", "AcmeExxtxr"),
        -1
    );
    // Lowest length 6, so the cut-off is 2: a distance of 1
    // passes and a distance of 2 does not.
    assert_eq!(match_string_to_product_name("AcmeEd", "", "AcmeXd"), 1);
    assert_eq!(match_string_to_product_name("AcmeEd", "", "AcmeXX"), -1);
}

// --- MatchStringToProductName: containment either way ---

#[test]
fn containment_either_way_is_a_dodgy_match() {
    // The item name contains the product name.
    assert_eq!(
        match_string_to_product_name("Acme Editor", "", "Acme Editor Pro"),
        2
    );
    // The product name contains the item name.
    assert_eq!(
        match_string_to_product_name("Acme Editor Pro", "", "Acme Editor"),
        2
    );
    // Neither contains the other and the distance is too large.
    assert_eq!(
        match_string_to_product_name("AcmeEditor", "", "AcmeExxtxr"),
        -1
    );
}

// --- MatchStringToProductName: the publisher-trimmed retry ---

#[test]
fn a_publisher_in_the_product_name_can_be_trimmed_and_retried() {
    assert_eq!(
        match_string_to_product_name("Adobe Acrobat", "Adobe", "Acrobat"),
        0
    );
    // The trimmed retry is a match at distance 1, too.
    assert_eq!(
        match_string_to_product_name("Adobe Acrobat", "Adobe", "Acroba"),
        1
    );
}

#[test]
fn a_publisher_occurring_twice_is_trimmed_every_time() {
    // Removing only the first "Adobe" would leave
    // "adobe acrobat", whose retry is not a perfect match;
    // removing every occurrence leaves "acrobat" itself.
    assert_eq!(
        match_string_to_product_name("Adobe Adobe Acrobat", "Adobe", "Acrobat"),
        0
    );
}

#[test]
fn a_publisher_of_four_or_fewer_characters_is_not_trimmed() {
    // Trimming "Acme" would leave "Editor", but a publisher of
    // 4 characters is never trimmed, so the containment rule
    // answers 2 instead of the retry's 0.
    assert_eq!(
        match_string_to_product_name("Acme Editor", "Acme", "Editor"),
        2
    );
}

#[test]
fn a_trimmed_product_name_of_four_or_fewer_characters_fails_at_once() {
    // Trimming leaves "Pro", so this is -1 even though the
    // full name is checked first and the containment rule
    // would otherwise be reached.
    assert_eq!(
        match_string_to_product_name("Adobe Pro", "Adobe", "Pro Editor"),
        -1
    );
}

#[test]
fn a_four_character_name_with_a_multibyte_letter_never_matches() {
    // `Café` is 4 characters (5 bytes): the short-name
    // limit counts characters, so it never matches, exactly
    // as `Acme` does.
    assert_eq!(match_string_to_product_name("Café", "", "Café"), -1);
    assert_eq!(match_string_to_product_name("Café X", "", "Café"), -1);
    // Five characters, one of them multibyte, does match.
    assert_eq!(match_string_to_product_name("Café X", "", "Café X"), 0);
}

#[test]
fn a_publisher_equal_to_the_app_name_does_not_break_the_match() {
    // Trimming the publisher out of a product name that is
    // the publisher leaves nothing, so the retry must not
    // run at all: the exact name is perfect and a name
    // containing the product name is a dodgy match, as
    // when the publisher is different.
    assert_eq!(
        match_string_to_product_name("Acme Pad", "Acme Pad", "Acme Pad"),
        0
    );
    assert_eq!(
        match_string_to_product_name("Acme Pad", "Acme Pad", "Acme Pad Pro"),
        2
    );
    assert_eq!(
        match_string_to_product_name("Acme Pad", "ACME PAD", "Pad Editor"),
        -1
    );
}

#[test]
fn a_trimmed_retry_that_still_does_not_match_falls_through() {
    // "Acrobat" is a trimmed match at distance 4, so the
    // containment rule answers 2.
    assert_eq!(
        match_string_to_product_name("Adobe Acrobat Pro", "Adobe", "Acrobat"),
        2
    );
    // "AcrobaX" matches neither the full nor the trimmed name
    // closely enough, and neither contains the other.
    assert_eq!(
        match_string_to_product_name("Adobe Acrobat Pro", "Adobe", "AcrobaX"),
        -1
    );
}

// --- MatchStringToProductName: normalisation ---

#[test]
fn the_item_name_is_lowercased_trimmed_and_underscores_become_spaces() {
    assert_eq!(
        match_string_to_product_name("Acme Editor", "", "  ACME_EDITOR  "),
        0
    );
    // The product name is only lowercased: its underscore stays,
    // so the normalised item name is one edit away.
    assert_eq!(
        match_string_to_product_name("Acme_Editor", "", "Acme_Editor"),
        1
    );
}

// --- ItemNameEqualsCompanyName ---

#[test]
fn an_item_name_inside_the_publisher_matches() {
    assert!(item_name_equals_company_name(
        "Acme Editor",
        "Acme Inc.",
        "Acme"
    ));
    assert!(item_name_equals_company_name(
        "Acme Editor",
        "Acme Inc.",
        "ACME"
    ));
    // No length limit here, unlike the publisher trim retry.
    assert!(item_name_equals_company_name("Ab Editor", "Ab", "Ab"));
}

#[test]
fn an_item_name_outside_the_publisher_does_not_match() {
    assert!(!item_name_equals_company_name(
        "Acme Editor",
        "Acme Inc.",
        "AcmeXYZ"
    ));
    // Underscores are not turned into spaces here.
    assert!(!item_name_equals_company_name(
        "Acme Editor",
        "Acme_Inc",
        "Acme Inc"
    ));
}

#[test]
fn a_publisher_equal_to_the_display_name_never_matches() {
    assert!(!item_name_equals_company_name(
        "Acme Editor",
        "Acme Editor",
        "Acme"
    ));
    assert!(!item_name_equals_company_name(
        "Acme Editor",
        "ACME EDITOR",
        "Acme"
    ));
}

#[test]
fn an_empty_item_name_matches_any_different_publisher() {
    // BCU's `publisher.Contains("")` is true, and the port keeps
    // that behaviour.
    assert!(item_name_equals_company_name("Acme Editor", "Acme", ""));
    assert!(!item_name_equals_company_name(
        "Acme Editor",
        "Acme Editor",
        ""
    ));
}

// --- GenerateConfidence: the similarity gate and the first record ---

#[test]
fn a_negative_similarity_gives_no_records() {
    assert!(generate_confidence("Acme Editor", "Acme Editor", "", -1, None, 0, false).is_empty());
    assert!(generate_confidence("Acme Editor", "Acme Editor", "", -5, None, 0, false).is_empty());
}

#[test]
fn similarities_below_two_are_perfect_and_two_and_over_are_dodgy() {
    assert_eq!(
        generate_confidence("Acme Editor", "Acme Editor", "", 0, None, 0, false),
        vec![named(ConfidenceReason::ProductNamePerfectMatch), unnamed(2)]
    );
    assert_eq!(
        generate_confidence("Acme Editor", "Acme Editor", "", 1, None, 0, false),
        vec![named(ConfidenceReason::ProductNamePerfectMatch), unnamed(2)]
    );
    assert_eq!(
        generate_confidence("Acme Editor", "Acme Editor", "", 2, None, 0, false),
        vec![named(ConfidenceReason::ProductNameDodgyMatch), unnamed(2)]
    );
    assert_eq!(
        generate_confidence("Acme Editor", "Acme Editor", "", 9, None, 0, false),
        vec![named(ConfidenceReason::ProductNameDodgyMatch), unnamed(2)]
    );
}

// --- GenerateConfidence: the depth score ---

#[test]
fn the_depth_score_is_two_minus_twice_the_level() {
    assert_eq!(depth_score(0), 2);
    assert_eq!(depth_score(1), 0);
    assert_eq!(depth_score(2), -2);
    assert_eq!(depth_score(3), -4);
    // BCU uses the absolute level.
    assert_eq!(depth_score(-1), 0);
    assert_eq!(depth_score(-2), -2);
}

#[test]
fn the_depth_record_comes_second_and_carries_no_reason() {
    assert_eq!(
        generate_confidence("Acme Editor", "Acme Editor", "", 0, None, 2, false),
        vec![
            named(ConfidenceReason::ProductNamePerfectMatch),
            unnamed(-2)
        ]
    );
}

// --- GenerateConfidence: the company-name records ---

#[test]
fn the_records_come_in_bcu_order() {
    // Dodgy match, depth 1, item name inside the publisher, the
    // parent folder name inside the publisher, and a known
    // parent folder.
    let records = generate_confidence(
        "Acme",
        "Acme Editor",
        "Acme Inc.",
        2,
        Some(r"C:\Apps\Acme"),
        1,
        true,
    );
    assert_eq!(
        records,
        vec![
            named(ConfidenceReason::ProductNameDodgyMatch),
            unnamed(0),
            named(ConfidenceReason::ItemNameEqualsCompanyName),
            named(ConfidenceReason::CompanyNameMatch),
            named(ConfidenceReason::DirectlyInsideKnownFolder),
        ]
    );
    // Dodgy -2, depth 0, item name -2, company match +4,
    // known folder -1.
    assert_eq!(raw_confidence_records(&records), -1);
}

#[test]
fn the_parent_folder_name_match_needs_a_level_over_zero() {
    let at_zero = generate_confidence(
        "Acme Editor",
        "Acme Editor",
        "Acme Inc.",
        0,
        Some(r"C:\Apps\Acme"),
        0,
        false,
    );
    assert_eq!(
        at_zero,
        vec![named(ConfidenceReason::ProductNamePerfectMatch), unnamed(2)]
    );
    let at_one = generate_confidence(
        "Acme Editor",
        "Acme Editor",
        "Acme Inc.",
        0,
        Some(r"C:\Apps\Acme"),
        1,
        false,
    );
    assert_eq!(
        at_one,
        vec![
            named(ConfidenceReason::ProductNamePerfectMatch),
            unnamed(0),
            named(ConfidenceReason::CompanyNameMatch),
        ]
    );
}

#[test]
fn a_level_over_zero_with_no_parent_path_adds_neither_parent_record() {
    // The parent-name match needs a parent path to name, and
    // the known-folder record needs one too, even at level 1
    // with a publisher that would match any last part.
    let records = generate_confidence("Acme Editor", "Acme Editor", "Acme Inc.", 0, None, 1, true);
    assert_eq!(
        records,
        vec![named(ConfidenceReason::ProductNamePerfectMatch), unnamed(0)]
    );
}

#[test]
fn the_parent_folder_name_is_the_last_path_part_with_underscores_as_spaces() {
    // The last part is "Acme_Inc", normalised to "acme inc",
    // which the publisher contains.
    let records = generate_confidence(
        "Acme Editor",
        "Acme Editor",
        "Acme Inc.",
        0,
        Some(r"C:\Apps\Acme_Inc"),
        1,
        false,
    );
    assert!(records.contains(&named(ConfidenceReason::CompanyNameMatch)));
    // A last part the publisher does not contain gives nothing.
    let records = generate_confidence(
        "Acme Editor",
        "Acme Editor",
        "Acme Inc.",
        0,
        Some(r"C:\Apps\Toolbox"),
        1,
        false,
    );
    assert!(!records.contains(&named(ConfidenceReason::CompanyNameMatch)));
    // A parent path without a backslash has no last part in
    // BCU's `PathTools.GetName`, and an empty name is contained
    // in every publisher.
    let records = generate_confidence(
        "Acme Editor",
        "Acme Editor",
        "Acme Inc.",
        0,
        Some("Acme"),
        1,
        false,
    );
    assert!(records.contains(&named(ConfidenceReason::CompanyNameMatch)));
}

#[test]
fn a_known_parent_folder_adds_its_record_at_any_level() {
    let records = generate_confidence(
        "Acme Editor",
        "Acme Editor",
        "",
        0,
        Some(r"C:\Users\Me"),
        0,
        true,
    );
    assert_eq!(
        records,
        vec![
            named(ConfidenceReason::ProductNamePerfectMatch),
            unnamed(2),
            named(ConfidenceReason::DirectlyInsideKnownFolder),
        ]
    );
    let records = generate_confidence(
        "Acme Editor",
        "Acme Editor",
        "",
        0,
        Some(r"C:\Users\Me"),
        0,
        false,
    );
    assert!(!records.contains(&named(ConfidenceReason::DirectlyInsideKnownFolder)));
    // With no parent path there is no known-folder record, even
    // if the caller says the parent is known.
    let records = generate_confidence("Acme Editor", "Acme Editor", "", 0, None, 0, true);
    assert!(!records.contains(&named(ConfidenceReason::DirectlyInsideKnownFolder)));
}

// --- GenerateConfidence: the wrapper that matches first ---

#[test]
fn the_wrapper_matches_the_name_before_generating() {
    assert_eq!(
        generate_confidence_for_name("Acme Editor", "Acme Editor", ""),
        vec![named(ConfidenceReason::ProductNamePerfectMatch), unnamed(2)]
    );
    assert!(generate_confidence_for_name("Toolbox", "Acme Editor", "").is_empty());
    // The wrapper is BCU's two-argument overload: level 0 and
    // no parent path, so no `CompanyNameMatch`. The item name
    // is inside the publisher, so `ItemNameEqualsCompanyName`
    // still applies.
    assert_eq!(
        generate_confidence_for_name("Acme Editor", "Acme Editor", "Acme Editor Pro"),
        vec![
            named(ConfidenceReason::ProductNamePerfectMatch),
            unnamed(2),
            named(ConfidenceReason::ItemNameEqualsCompanyName),
        ]
    );
}
