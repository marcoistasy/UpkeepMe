//! Tests for the similar-name and still-used penalties in
//! [`crate::similar_names`], from `TestForSimilarNames` in
//! `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceGenerators.cs`
//! and `CheckIfDirIsStillUsed` / `GetOtherInstallLocations` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/JunkCreatorBase.cs`
//! (BCU, Apache-2.0).

use crate::leftovers::{ConfidenceLevel, ConfidenceReason, Leftover, LeftoverKind};
use crate::similar_names::{
    NamedLeftover, OtherApp, check_if_dir_is_still_used, other_install_locations,
    test_for_similar_names,
};

fn other<'a>(display_name: &'a str, install_location: Option<&'a str>) -> OtherApp<'a> {
    OtherApp {
        display_name,
        install_location,
    }
}

fn leftover(location: &str, reasons: Vec<ConfidenceReason>) -> Leftover {
    Leftover::new(
        LeftoverKind::Folder,
        location,
        r"HKEY_LOCAL_MACHINE\SOFTWARE\Uninstall\{ONE}",
        reasons,
    )
}

fn cand<'a>(item_name: &'a str, leftover: &'a mut Leftover) -> NamedLeftover<'a> {
    NamedLeftover {
        item_name,
        leftover,
    }
}

fn penalised(leftover: &Leftover) -> bool {
    leftover
        .reasons
        .contains(&ConfidenceReason::UsedBySimilarNamedApp)
}

fn penalised_still_used(leftover: &Leftover) -> bool {
    leftover
        .reasons
        .contains(&ConfidenceReason::DirectoryStillUsed)
}

// --- TestForSimilarNames: two apps from one publisher ---

#[test]
fn two_apps_from_one_publisher_penalise_the_shared_publisher_prefix() {
    // BCU's check never sees the publisher: two apps from one
    // publisher show up as names sharing its prefix. A leftover
    // named for the shared prefix may belong to either app, so it
    // gets UsedBySimilarNamedApp (-2); the exact name does not.
    let mut exact = leftover(r"C:\Apps\Acme Editor", vec![]);
    let mut shared = leftover(r"C:\Apps\Acme", vec![]);
    let mut candidates = [cand("Acme Editor", &mut exact), cand("Acme", &mut shared)];
    test_for_similar_names(
        "Acme Editor",
        &[other("Acme Writer", None)],
        &mut candidates,
    );
    assert!(!penalised(&exact));
    assert!(penalised(&shared));
    assert_eq!(
        shared.reasons,
        vec![ConfidenceReason::UsedBySimilarNamedApp]
    );
}

#[test]
fn the_similar_name_penalty_lowers_the_rating() {
    let mut item = leftover(
        r"C:\Apps\Acme",
        vec![ConfidenceReason::ProductNamePerfectMatch],
    );
    let mut candidates = [cand("Acme", &mut item)];
    test_for_similar_names(
        "Acme Editor",
        &[other("Acme Writer", None)],
        &mut candidates,
    );
    // +2 perfect match, then -2 similar name: 0, Questionable,
    // where the unpenalised item would be Good.
    assert_eq!(item.raw_score(), 0);
    assert_eq!(item.confidence(), ConfidenceLevel::Questionable);
}

#[test]
fn a_leftover_matching_only_the_other_app_is_penalised_even_alone() {
    let mut item = leftover(r"C:\Apps\Acme Writer", vec![]);
    let mut candidates = [cand("Acme Writer", &mut item)];
    test_for_similar_names(
        "Acme Editor",
        &[other("Acme Writer", None)],
        &mut candidates,
    );
    assert!(penalised(&item));
}

// --- TestForSimilarNames: one name is part of another's ---

#[test]
fn the_best_match_is_kept_and_the_other_match_is_penalised() {
    // "AppX" is part of "AppX Extended". Whichever order the
    // leftovers come in, the closer name keeps its rating.
    for order in [false, true] {
        let mut short = leftover(r"C:\Apps\AppX", vec![]);
        let mut extended = leftover(r"C:\Apps\AppX Extended", vec![]);
        let mut candidates = if order {
            [
                cand("AppX Extended", &mut extended),
                cand("AppX", &mut short),
            ]
        } else {
            [
                cand("AppX", &mut short),
                cand("AppX Extended", &mut extended),
            ]
        };
        test_for_similar_names("AppX", &[other("AppX Extended", None)], &mut candidates);
        assert!(!penalised(&short), "short first: {order}");
        assert!(penalised(&extended), "short first: {order}");
    }
}

#[test]
fn the_reverse_direction_also_penalises_the_shorter_name() {
    let mut short = leftover(r"C:\Apps\AppX", vec![]);
    let mut extended = leftover(r"C:\Apps\AppX Extended", vec![]);
    let mut candidates = [
        cand("AppX", &mut short),
        cand("AppX Extended", &mut extended),
    ];
    test_for_similar_names("AppX Extended", &[other("AppX", None)], &mut candidates);
    assert!(penalised(&short));
    assert!(!penalised(&extended));
}

#[test]
fn a_single_matching_leftover_gets_no_containment_penalty() {
    // BCU's containment branch only runs with two or more
    // leftovers: the "best match" is kept and the rest
    // penalised. Alone, there is no rest.
    let mut item = leftover(r"C:\Apps\AppX Extended", vec![]);
    let mut candidates = [cand("AppX Extended", &mut item)];
    test_for_similar_names("AppX", &[], &mut candidates);
    assert!(!penalised(&item));
}

#[test]
fn an_unrelated_other_app_penalises_nothing() {
    let mut exact = leftover(r"C:\Apps\Acme Editor", vec![]);
    let mut close = leftover(r"C:\Apps\Acme Edtor", vec![]);
    let mut candidates = [
        cand("Acme Editor", &mut exact),
        cand("Acme Edtor", &mut close),
    ];
    test_for_similar_names(
        "Acme Editor",
        &[other("Zebra Toolbox", None)],
        &mut candidates,
    );
    assert!(!penalised(&exact));
    assert!(!penalised(&close));
}

#[test]
fn no_leftovers_is_a_no_op() {
    // With nothing to rate there is nothing to penalise, and
    // no other app is consulted.
    let mut candidates: [NamedLeftover<'_>; 0] = [];
    test_for_similar_names("AppX", &[other("AppX Extended", None)], &mut candidates);
}

// --- GetOtherInstallLocations ---

#[test]
fn other_install_locations_skips_unknown_and_empty_locations() {
    let others = [
        other("Acme Game", Some(r"C:\Games\Acme")),
        other("Zebra", None),
        other("No location", Some("")),
        other("Other Game", Some(r"D:\Games\Other")),
    ];
    assert_eq!(
        other_install_locations(&others),
        vec![r"C:\Games\Acme", r"D:\Games\Other"]
    );
    assert!(other_install_locations(&[]).is_empty());
}

// --- CheckIfDirIsStillUsed: a shared folder ---

#[test]
fn a_folder_another_app_is_installed_in_is_still_used() {
    let others = other_install_locations(&[
        other("Acme Game", Some(r"C:\Games\Shared\Acme")),
        other("Zebra", None),
    ]);
    assert!(check_if_dir_is_still_used(r"C:\Games\Shared", &others));
    // The same folder, as the other app's own install folder.
    assert!(check_if_dir_is_still_used(r"C:\Games\Shared\Acme", &others));
    // A folder below the shared one is not the shared folder.
    assert!(!check_if_dir_is_still_used(
        r"C:\Games\Shared\Acme\Sub",
        &others
    ));
}

#[test]
fn a_folder_shared_with_another_app_loses_seven_points() {
    let mut item = leftover(
        r"C:\Games\Shared",
        vec![ConfidenceReason::ExplicitConnection],
    );
    let others = other_install_locations(&[other("Acme Game", Some(r"C:\Games\Shared\Acme"))]);
    if check_if_dir_is_still_used(&item.location, &others) {
        item.add_reason(ConfidenceReason::DirectoryStillUsed);
    }
    // +4 explicit connection, then -7 still used: -3, Uncertain,
    // where the unpenalised item would be Good.
    assert!(penalised_still_used(&item));
    assert_eq!(item.raw_score(), -3);
    assert_eq!(item.confidence(), ConfidenceLevel::Bad);
}

#[test]
fn a_sibling_with_a_similar_name_is_not_the_shared_folder() {
    // Whole path parts only: BCU's prefix test would call
    // C:\Games\Shared the parent of C:\Games\Shared2.
    let others = vec![r"C:\Games\Shared2\Acme"];
    assert!(!check_if_dir_is_still_used(r"C:\Games\Shared", &others));
    assert!(!check_if_dir_is_still_used(
        r"C:\Games\Shared",
        &[r"C:\Games\Shared2"]
    ));
    // ... while the real shared folder still matches.
    assert!(check_if_dir_is_still_used(
        r"C:\Games\Shared",
        &[r"C:\Games\Shared\Acme"]
    ));
}

#[test]
fn the_still_used_check_is_case_insensitive_and_ignores_trailing_slashes() {
    assert!(check_if_dir_is_still_used(
        r"c:\games\shared",
        &[r"C:\Games\Shared\Acme"]
    ));
    assert!(check_if_dir_is_still_used(
        r"C:\Games\Shared\",
        &[r"C:\Games\Shared\Acme\"]
    ));
    assert!(check_if_dir_is_still_used(r"C:\", &[r"C:\Games\Acme"]));
}

#[test]
fn an_empty_location_and_an_empty_list_are_never_still_used() {
    assert!(!check_if_dir_is_still_used("", &[r"C:\Games\Acme"]));
    assert!(!check_if_dir_is_still_used(r"C:\Games", &[]));
    assert!(!check_if_dir_is_still_used(r"C:\Games", &[""]));
}
