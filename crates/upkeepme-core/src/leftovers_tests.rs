//! Tests for the leftover scoring port in
//! [`crate::leftovers`], from
//! `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceRecords.cs`
//! and `ConfidenceCollection.cs` (BCU, Apache-2.0).

use crate::leftovers::{
    ConfidenceLevel, ConfidenceReason, Leftover, LeftoverKind, confidence_level, raw_confidence,
};

fn leftover(kind: LeftoverKind, location: &str, reasons: Vec<ConfidenceReason>) -> Leftover {
    Leftover::new(
        kind,
        location,
        "HKEY_LOCAL_MACHINE\\SOFTWARE\\Uninstall\\{ONE}",
        reasons,
    )
}

#[test]
fn every_reason_from_bcu_has_its_exact_number_and_plain_sentence() {
    let expected: [(ConfidenceReason, i32, &str); 20] = [
        (
            ConfidenceReason::CompanyNameDidNotMatch,
            -2,
            "The company name does not match",
        ),
        (
            ConfidenceReason::CompanyNameMatch,
            4,
            "The company name matches",
        ),
        (
            ConfidenceReason::AllSubdirsMatched,
            4,
            "All subfolders match",
        ),
        (
            ConfidenceReason::DirectoryStillUsed,
            -7,
            "Still used by another app",
        ),
        (
            ConfidenceReason::ExplicitConnection,
            4,
            "The uninstaller explicitly mentions this item",
        ),
        (
            ConfidenceReason::ItemNameEqualsCompanyName,
            -2,
            "Its name is a whole publisher category",
        ),
        (
            ConfidenceReason::ProductNameDodgyMatch,
            -2,
            "Its name only partly matches",
        ),
        (
            ConfidenceReason::ProductNamePerfectMatch,
            2,
            "Its name matches exactly",
        ),
        (
            ConfidenceReason::QuestionableDirectoryName,
            -3,
            "Its folder name is questionable",
        ),
        (
            ConfidenceReason::IsUninstallerRegistryKey,
            20,
            "It is an uninstall registry entry",
        ),
        (
            ConfidenceReason::IsStoreApp,
            -10,
            "Removing Store app data is risky",
        ),
        (ConfidenceReason::IsEmptyFolder, 4, "The folder is empty"),
        (
            ConfidenceReason::ExecutablesArePresent,
            -4,
            "Executables are still in it",
        ),
        (
            ConfidenceReason::FilesArePresent,
            0,
            "Files are still in it",
        ),
        (
            ConfidenceReason::ManyFilesArePresent,
            -2,
            "Many files are still in it",
        ),
        (
            ConfidenceReason::ProgramNameIsStillUsed,
            -4,
            "Its program name is still used",
        ),
        (
            ConfidenceReason::FolderHasNoSubdirectories,
            2,
            "It has no subfolders",
        ),
        (
            ConfidenceReason::PublisherIsStillUsed,
            -4,
            "Its publisher is still used",
        ),
        (
            ConfidenceReason::UsedBySimilarNamedApp,
            -2,
            "It might belong to an app with a similar name",
        ),
        (
            ConfidenceReason::DirectlyInsideKnownFolder,
            -1,
            "It sits directly in a known folder",
        ),
    ];
    assert_eq!(expected.len(), 20);
    for (reason, change, sentence) in expected {
        assert_eq!(reason.change(), change, "{reason:?} change");
        assert_eq!(reason.reason(), sentence, "{reason:?} reason");
    }
}

#[test]
fn a_leftover_keeps_its_kind_location_app_id_and_reasons_in_order() {
    let item = leftover(
        LeftoverKind::RegistryValue,
        r"HKEY_CURRENT_USER\Software\Acme\Settings",
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::IsEmptyFolder,
        ],
    );
    assert_eq!(item.kind, LeftoverKind::RegistryValue);
    assert_eq!(item.location, r"HKEY_CURRENT_USER\Software\Acme\Settings");
    assert_eq!(item.app_id, r"HKEY_LOCAL_MACHINE\SOFTWARE\Uninstall\{ONE}");
    assert_eq!(
        item.reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::IsEmptyFolder
        ]
    );
}

#[test]
fn all_four_kinds_are_representable() {
    for kind in [
        LeftoverKind::Folder,
        LeftoverKind::File,
        LeftoverKind::RegistryKey,
        LeftoverKind::RegistryValue,
    ] {
        let item = leftover(kind, "C:\\Acme", Vec::new());
        assert_eq!(item.kind, kind);
    }
}

#[test]
fn the_same_reason_counts_once_from_the_constructor_and_from_add_reason() {
    let mut item = leftover(
        LeftoverKind::Folder,
        r"C:\Acme",
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::DirectlyInsideKnownFolder,
        ],
    );
    assert_eq!(
        item.reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::DirectlyInsideKnownFolder
        ]
    );
    assert_eq!(item.raw_score(), 1);
    item.add_reason(ConfidenceReason::ProductNamePerfectMatch);
    item.add_reason(ConfidenceReason::DirectlyInsideKnownFolder);
    assert_eq!(item.reasons.len(), 2);
    assert_eq!(item.raw_score(), 1);
    item.add_reason(ConfidenceReason::CompanyNameMatch);
    assert_eq!(item.reasons.len(), 3);
    assert_eq!(item.raw_score(), 5);
}

#[test]
fn different_reasons_with_the_same_number_each_count() {
    // CompanyNameMatch and AllSubdirsMatched are both +4.
    let item = leftover(
        LeftoverKind::Folder,
        r"C:\Acme",
        vec![
            ConfidenceReason::CompanyNameMatch,
            ConfidenceReason::AllSubdirsMatched,
        ],
    );
    assert_eq!(item.raw_score(), 8);
    assert_eq!(item.confidence(), ConfidenceLevel::VeryGood);
}

#[test]
fn no_reasons_at_all_is_unknown_not_questionable() {
    let item = leftover(LeftoverKind::Folder, r"C:\Acme", Vec::new());
    assert_eq!(item.raw_score(), 0);
    assert_eq!(item.confidence(), ConfidenceLevel::Unknown);
    assert_eq!(confidence_level(&[]), ConfidenceLevel::Unknown);
    assert_eq!(raw_confidence(&[]), 0);
}

#[test]
fn the_unnamed_score_counts_towards_the_total_but_has_no_reason() {
    let mut item = leftover(
        LeftoverKind::Folder,
        r"C:\Acme",
        vec![ConfidenceReason::ProductNamePerfectMatch],
    );
    assert_eq!(item.unnamed_score, 0);
    assert_eq!(item.raw_score(), 2);
    item.set_unnamed_score(-2);
    // The depth record at level 2: the total falls to 0.
    assert_eq!(item.raw_score(), 0);
    assert_eq!(item.confidence(), ConfidenceLevel::Questionable);
    item.set_unnamed_score(2);
    assert_eq!(item.raw_score(), 4);
    assert_eq!(item.confidence(), ConfidenceLevel::Good);
    // An unnamed score alone is not "no reasons at all".
    let mut empty = leftover(LeftoverKind::Folder, r"C:\Acme", Vec::new());
    empty.set_unnamed_score(-2);
    assert_eq!(empty.confidence(), ConfidenceLevel::Bad);
}

#[test]
fn a_zero_score_with_a_reason_is_questionable() {
    // FilesArePresent is 0, so the total is 0 but there is
    // a reason, unlike the empty case above.
    let item = leftover(
        LeftoverKind::Folder,
        r"C:\Acme",
        vec![ConfidenceReason::FilesArePresent],
    );
    assert_eq!(item.raw_score(), 0);
    assert_eq!(item.confidence(), ConfidenceLevel::Questionable);
}

#[test]
fn below_zero_is_bad_and_the_window_calls_it_uncertain() {
    // -1 is the closest score below 0.
    let item = leftover(
        LeftoverKind::Folder,
        r"C:\Acme",
        vec![ConfidenceReason::DirectlyInsideKnownFolder],
    );
    assert_eq!(item.raw_score(), -1);
    assert_eq!(item.confidence(), ConfidenceLevel::Bad);
    assert_eq!(ConfidenceLevel::Bad.label(), "Uncertain");
    assert_eq!(
        confidence_level(&[ConfidenceReason::IsStoreApp]),
        ConfidenceLevel::Bad
    );
}

#[test]
fn zero_and_one_are_questionable() {
    assert_eq!(
        confidence_level(&[ConfidenceReason::FilesArePresent]),
        ConfidenceLevel::Questionable
    );
    // 2 + (-1) = 1, the top of Questionable.
    assert_eq!(
        confidence_level(&[
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::DirectlyInsideKnownFolder
        ]),
        ConfidenceLevel::Questionable
    );
}

#[test]
fn two_to_four_are_good() {
    // 2 is the bottom of Good.
    assert_eq!(
        confidence_level(&[ConfidenceReason::ProductNamePerfectMatch]),
        ConfidenceLevel::Good
    );
    // 2 + 2 = 4 is the top of Good.
    assert_eq!(
        confidence_level(&[
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::FolderHasNoSubdirectories
        ]),
        ConfidenceLevel::Good
    );
    assert_eq!(
        confidence_level(&[ConfidenceReason::CompanyNameMatch]),
        ConfidenceLevel::Good
    );
}

#[test]
fn five_or_more_are_very_good() {
    // 4 + 2 + (-1) = 5, the bottom of VeryGood.
    assert_eq!(
        confidence_level(&[
            ConfidenceReason::CompanyNameMatch,
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::DirectlyInsideKnownFolder
        ]),
        ConfidenceLevel::VeryGood
    );
    assert_eq!(
        confidence_level(&[ConfidenceReason::IsUninstallerRegistryKey]),
        ConfidenceLevel::VeryGood
    );
}

#[test]
fn the_free_functions_sum_the_same_as_the_leftover() {
    let reasons = [
        ConfidenceReason::CompanyNameMatch,
        ConfidenceReason::DirectoryStillUsed,
    ];
    assert_eq!(raw_confidence(&reasons), -3);
    assert_eq!(confidence_level(&reasons), ConfidenceLevel::Bad);
    let item = leftover(LeftoverKind::Folder, r"C:\Acme", reasons.to_vec());
    assert_eq!(item.raw_score(), -3);
    assert_eq!(item.confidence(), ConfidenceLevel::Bad);
}

#[test]
fn a_new_leftover_can_be_ticked_until_marked_information_only() {
    let mut item = leftover(LeftoverKind::File, r"C:\Acme\Acme.exe", Vec::new());
    assert!(item.tickable);
    item.set_tickable(false);
    assert!(!item.tickable);
    item.set_tickable(true);
    assert!(item.tickable);
}

#[test]
fn level_labels_match_the_window_wording() {
    assert_eq!(ConfidenceLevel::Unknown.label(), "Unknown");
    assert_eq!(ConfidenceLevel::Bad.label(), "Uncertain");
    assert_eq!(ConfidenceLevel::Questionable.label(), "Questionable");
    assert_eq!(ConfidenceLevel::Good.label(), "Good");
    assert_eq!(ConfidenceLevel::VeryGood.label(), "Very good");
}
