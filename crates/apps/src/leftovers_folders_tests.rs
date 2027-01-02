//! Tests for the drive-folder leftover search in
//! `leftovers::folders`, against a pretend file system:
//! folders, files, links and unreadable places are what
//! the test put in, so no real folder is read.

use crate::fakes::FakeLeftoverFileSystem;
use crate::leftovers::folders::{
    DriveFolderExclusions, DriveFolderResult, find_drive_folders, junk_search_roots,
};
use crate::{DirectoryEntry, EntryKind};
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceLevel, ConfidenceReason, LeftoverKind};

fn key(id: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: id.to_owned(),
    }
}

fn app(id: &str, name: &str, publisher: &str, install: Option<&str>) -> App {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known(name.to_owned()));
    app.publisher = KnownOrUnknown::known(publisher.to_owned());
    if let Some(folder) = install {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    app
}

fn dir(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_owned(),
        path: path.to_owned(),
        kind: EntryKind::Directory,
        system: false,
    }
}

fn dir_system(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_owned(),
        path: path.to_owned(),
        kind: EntryKind::Directory,
        system: true,
    }
}

fn file(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_owned(),
        path: path.to_owned(),
        kind: EntryKind::File,
        system: false,
    }
}

fn link(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_owned(),
        path: path.to_owned(),
        kind: EntryKind::Link,
        system: false,
    }
}

fn root(fs: FakeLeftoverFileSystem, path: &str) -> FakeLeftoverFileSystem {
    fs.entry(path, EntryKind::Directory)
}

fn search(
    fs: FakeLeftoverFileSystem,
    roots: &[&str],
    target: &App,
    others: &[App],
    exclusions: DriveFolderExclusions,
) -> DriveFolderResult {
    let roots: Vec<String> = roots.iter().map(|root| root.to_string()).collect();
    find_drive_folders(&fs, &roots, target, others, &exclusions)
}

fn no_exclusions() -> DriveFolderExclusions {
    DriveFolderExclusions::default()
}

fn locations(result: &DriveFolderResult) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

#[test]
fn a_perfect_match_at_the_first_level_is_found() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
    let leftover = &result.leftovers[0];
    assert_eq!(leftover.kind, LeftoverKind::Folder);
    assert_eq!(leftover.location, r"C:\AppData\Acme Editor");
    assert_eq!(leftover.app_id, target.id);
    assert_eq!(
        leftover.reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
    assert_eq!(leftover.unnamed_score, 2);
    assert_eq!(leftover.raw_score(), 4);
    assert_eq!(leftover.confidence(), ConfidenceLevel::Good);
}

#[test]
fn a_dodgy_match_at_the_first_level_is_found() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor Pro", r"C:\AppData\Acme Editor Pro")],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNameDodgyMatch]
    );
    assert_eq!(result.leftovers[0].unnamed_score, 2);
    // -2 for the dodgy match and +2 for the depth.
    assert_eq!(result.leftovers[0].raw_score(), 0);
}

#[test]
fn a_parent_inside_the_publisher_gives_company_name_match() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(r"C:\AppData", vec![dir("Vendor", r"C:\AppData\Vendor")])
            .children(
                r"C:\AppData\Vendor",
                vec![dir("Acme Editor", r"C:\AppData\Vendor\Acme Editor")],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Vendor Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\AppData\Vendor\Acme Editor"]);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::CompanyNameMatch,
        ]
    );
    assert_eq!(result.leftovers[0].unnamed_score, 0);
}

#[test]
fn a_name_inside_the_publisher_gives_item_name_equals_company_name() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(r"C:\AppData", vec![dir("Vendor", r"C:\AppData\Vendor")]),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Vendor Editor", "Vendor Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNameDodgyMatch,
            ConfidenceReason::ItemNameEqualsCompanyName,
        ]
    );
    assert_eq!(result.leftovers[0].unnamed_score, 2);
}

#[test]
fn a_folder_directly_in_a_known_folder_is_penalised() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let exclusions = DriveFolderExclusions {
        known_folders: vec![r"C:\AppData".to_owned()],
        ..DriveFolderExclusions::default()
    };
    let result = search(fs, &[r"C:\AppData"], &target, &[], exclusions);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::DirectlyInsideKnownFolder,
        ]
    );
}

#[test]
fn a_questionable_directory_name_is_penalised() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(r"C:\AppData", vec![dir("Settings", r"C:\AppData\Settings")]),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Settings Tool", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNameDodgyMatch,
            ConfidenceReason::QuestionableDirectoryName,
        ]
    );
}

#[test]
fn all_subdirs_matched_is_added_when_every_subfolder_matches() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(
                r"C:\AppData",
                vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
            )
            .children(
                r"C:\AppData\Acme Editor",
                vec![dir("Acme Editor", r"C:\AppData\Acme Editor\Acme Editor")],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(result.leftovers.len(), 2);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::AllSubdirsMatched,
        ]
    );
    assert_eq!(
        result.leftovers[1].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
}

#[test]
fn a_file_inside_blocks_all_subdirs_matched() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(
                r"C:\AppData",
                vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
            )
            .children(
                r"C:\AppData\Acme Editor",
                vec![
                    dir("Acme Editor", r"C:\AppData\Acme Editor\Acme Editor"),
                    file("readme.txt", r"C:\AppData\Acme Editor\readme.txt"),
                ],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(result.leftovers.len(), 2);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
}

#[test]
fn a_folder_another_app_installs_in_is_still_used() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let other = app(
        "{TWO}",
        "Other App",
        "Other Inc",
        Some(r"C:\AppData\Acme Editor\bin"),
    );
    let result = search(fs, &[r"C:\AppData"], &target, &[other], no_exclusions());
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::DirectoryStillUsed,
        ]
    );
}

#[test]
fn a_sibling_with_a_similar_name_is_not_still_used() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let other = app(
        "{TWO}",
        "Other App",
        "Other Inc",
        Some(r"C:\AppData\Acme Editor Pro"),
    );
    let result = search(fs, &[r"C:\AppData"], &target, &[other], no_exclusions());
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
}

#[test]
fn a_folder_may_belong_to_a_similarly_named_app() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor Pro", "Acme Inc", None);
    let other = app("{TWO}", "Acme Editor Deluxe", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[other], no_exclusions());
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNameDodgyMatch,
            ConfidenceReason::UsedBySimilarNamedApp,
        ]
    );
}

#[test]
fn a_folder_at_the_deepest_level_is_found() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(r"C:\AppData", vec![dir("Alpha", r"C:\AppData\Alpha")])
            .children(
                r"C:\AppData\Alpha",
                vec![dir("Beta", r"C:\AppData\Alpha\Beta")],
            )
            .children(
                r"C:\AppData\Alpha\Beta",
                vec![dir("Acme Editor", r"C:\AppData\Alpha\Beta\Acme Editor")],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(
        locations(&result),
        vec![r"C:\AppData\Alpha\Beta\Acme Editor"]
    );
    assert_eq!(result.leftovers[0].unnamed_score, -2);
    assert_eq!(result.leftovers[0].raw_score(), 0);
}

#[test]
fn a_folder_below_the_deepest_level_is_not_found() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(r"C:\AppData", vec![dir("Alpha", r"C:\AppData\Alpha")])
            .children(
                r"C:\AppData\Alpha",
                vec![dir("Beta", r"C:\AppData\Alpha\Beta")],
            )
            .children(
                r"C:\AppData\Alpha\Beta",
                vec![dir("Gamma", r"C:\AppData\Alpha\Beta\Gamma")],
            )
            .children(
                r"C:\AppData\Alpha\Beta\Gamma",
                vec![dir(
                    "Acme Editor",
                    r"C:\AppData\Alpha\Beta\Gamma\Acme Editor",
                )],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
}

#[test]
fn a_dodgy_match_at_the_deepest_level_has_no_positive_record() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(r"C:\AppData", vec![dir("Alpha", r"C:\AppData\Alpha")])
            .children(
                r"C:\AppData\Alpha",
                vec![dir("Beta", r"C:\AppData\Alpha\Beta")],
            )
            .children(
                r"C:\AppData\Alpha\Beta",
                vec![dir(
                    "Acme Editor Pro",
                    r"C:\AppData\Alpha\Beta\Acme Editor Pro",
                )],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    // Dodgy (-2) and depth (-2) at level 2: no record above 0.
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn an_unreadable_subfolder_is_a_problem_but_the_folder_is_still_listed() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(
                r"C:\AppData",
                vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
            )
            .unreadable(r"C:\AppData\Acme Editor"),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\AppData\Acme Editor"]);
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, r"C:\AppData\Acme Editor");
    assert!(
        result.problems[0].reason.contains("pretend read failed"),
        "{}",
        result.problems[0].reason
    );
}

#[test]
fn an_unreadable_root_is_a_problem_and_no_leftovers() {
    let fs = FakeLeftoverFileSystem::new().unreadable(r"C:\AppData");
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, r"C:\AppData");
}

#[test]
fn missing_and_duplicate_roots_are_skipped_without_a_problem() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(
        fs,
        &[r"C:\Missing", r"C:\AppData", r"C:\AppData"],
        &target,
        &[],
        no_exclusions(),
    );
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_blacklisted_system_name_is_skipped() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(r"C:\AppData", vec![dir("Windows", r"C:\AppData\Windows")])
            .children(
                r"C:\AppData\Windows",
                vec![dir("Windows Tools", r"C:\AppData\Windows\Windows Tools")],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Windows Tools", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    // `Windows` is on the blacklist, so neither it nor the
    // folder under it is reached.
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_system_flagged_folder_is_skipped() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir_system("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_folder_under_the_windows_directory_is_skipped() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\Windows",
            vec![dir("Acme Editor", r"C:\Windows\Acme Editor")],
        ),
        r"C:\Windows",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let exclusions = DriveFolderExclusions {
        windows_directory: Some(r"C:\Windows".to_owned()),
        ..DriveFolderExclusions::default()
    };
    let result = search(fs, &[r"C:\Windows"], &target, &[], exclusions);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_folder_under_the_downloads_directory_is_skipped() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\Users\Sam\Downloads",
            vec![dir("Acme Editor", r"C:\Users\Sam\Downloads\Acme Editor")],
        ),
        r"C:\Users\Sam\Downloads",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let exclusions = DriveFolderExclusions {
        downloads_directory: Some(r"C:\Users\Sam\Downloads".to_owned()),
        ..DriveFolderExclusions::default()
    };
    let result = search(fs, &[r"C:\Users\Sam\Downloads"], &target, &[], exclusions);
    assert!(result.leftovers.is_empty());
}

#[test]
fn junk_search_roots_drop_duplicate_roots_case_insensitively() {
    let env = |name: &str| match name {
        "APPDATA" => Some(r"c:\users\sam\appdata\roaming".to_owned()),
        _ => None,
    };
    let roots = junk_search_roots(
        &env,
        &FakeLeftoverFileSystem::new(),
        Some(r"C:\Users\Sam\AppData\Roaming"),
        None,
        &[],
    );
    assert_eq!(roots, vec![r"C:\Users\Sam\AppData\Roaming".to_owned()]);
}

#[test]
fn a_known_folder_is_not_listed_but_its_children_still_are() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(
                r"C:\AppData",
                vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
            )
            .children(
                r"C:\AppData\Acme Editor",
                vec![dir("Acme Editor", r"C:\AppData\Acme Editor\Acme Editor")],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let exclusions = DriveFolderExclusions {
        known_folders: vec![r"C:\AppData\Acme Editor".to_owned()],
        ..DriveFolderExclusions::default()
    };
    let result = search(fs, &[r"C:\AppData"], &target, &[], exclusions);
    assert_eq!(
        locations(&result),
        vec![r"C:\AppData\Acme Editor\Acme Editor"]
    );
}

#[test]
fn a_link_is_not_listed_and_not_entered() {
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(
                r"C:\AppData",
                vec![link("Acme Editor", r"C:\AppData\Acme Editor")],
            )
            .children(
                r"C:\AppData\Acme Editor",
                vec![dir("Acme Editor", r"C:\AppData\Acme Editor\Acme Editor")],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_file_and_an_unrelated_folder_are_not_listed() {
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![
                file("Acme Editor", r"C:\AppData\Acme Editor"),
                dir("Unrelated", r"C:\AppData\Unrelated"),
            ],
        ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unknown_app_name_is_a_problem_and_nothing_is_searched() {
    let mut target = App::from_registry_key(
        key("{ONE}"),
        KnownOrUnknown::unknown("name could not be read"),
    );
    target.publisher = KnownOrUnknown::known("Acme Inc".to_owned());
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert!(
        result.problems[0].reason.contains("name"),
        "{}",
        result.problems[0].reason
    );
}

#[test]
fn an_unknown_publisher_still_matches_on_the_name() {
    let mut target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    target.publisher = KnownOrUnknown::unknown("publisher could not be read");
    let fs = root(
        FakeLeftoverFileSystem::new().children(
            r"C:\AppData",
            vec![dir("Acme Editor", r"C:\AppData\Acme Editor")],
        ),
        r"C:\AppData",
    );
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn junk_search_roots_follow_the_reference_order() {
    let env = |name: &str| match name {
        "APPDATA" => Some(r"C:\Users\Sam\AppData\Roaming".to_owned()),
        "ProgramData" => Some(r"C:\ProgramData".to_owned()),
        "LOCALAPPDATA" => Some(r"C:\Users\Sam\AppData\Local".to_owned()),
        "ProgramFiles" => Some(r"C:\Program Files".to_owned()),
        "ProgramFiles(x86)" => Some(r"C:\Program Files (x86)".to_owned()),
        _ => None,
    };
    let fs = FakeLeftoverFileSystem::new()
        .entry(r"C:\Users\Sam\AppData\LocalLow", EntryKind::Directory)
        .children(
            r"C:\Users\Sam\AppData\Local\VirtualStore",
            vec![
                dir(
                    "Program1",
                    r"C:\Users\Sam\AppData\Local\VirtualStore\Program1",
                ),
                file(
                    "notes.txt",
                    r"C:\Users\Sam\AppData\Local\VirtualStore\notes.txt",
                ),
                link("Linked", r"C:\Users\Sam\AppData\Local\VirtualStore\Linked"),
            ],
        );
    let roots = junk_search_roots(
        &env,
        &fs,
        Some(r"C:\Users\Sam\AppData\Roaming\Microsoft\Windows\Start Menu\Programs"),
        Some(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs"),
        &[r"D:\Apps".to_owned()],
    );
    assert_eq!(
        roots,
        vec![
            r"C:\Users\Sam\AppData\Roaming\Microsoft\Windows\Start Menu\Programs",
            r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs",
            r"C:\Users\Sam\AppData\Roaming",
            r"C:\ProgramData",
            r"C:\Users\Sam\AppData\Local",
            r"C:\Users\Sam\AppData\LocalLow",
            r"C:\Users\Sam\AppData\Local\VirtualStore\Program1",
            r"C:\Program Files",
            r"C:\Program Files (x86)",
            r"D:\Apps",
        ]
    );
}

#[test]
fn five_thousand_folders_are_all_rated_without_loss() {
    let children: Vec<DirectoryEntry> = (0..5_000)
        .map(|index| {
            dir(
                "Acme Editor",
                &format!(r"C:\AppData\Acme Editor {index:05}"),
            )
        })
        .collect();
    let fs = root(
        FakeLeftoverFileSystem::new().children(r"C:\AppData", children),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(
        result.leftovers.len(),
        5_000,
        "every matching folder is listed"
    );
    let mut locations: Vec<&str> = locations(&result);
    locations.sort();
    locations.dedup();
    assert_eq!(locations.len(), 5_000, "no folder is listed twice");
}

#[test]
fn a_junction_into_documents_is_neither_rated_nor_entered() {
    // A link named for the app, pointing into Documents,
    // with a matching folder below it: the link itself is
    // not a leftover and its target is never visited.
    let fs = root(
        FakeLeftoverFileSystem::new()
            .children(
                r"C:\AppData",
                vec![link("Acme Editor", r"C:\AppData\Acme Editor")],
            )
            .children(
                r"C:\AppData\Acme Editor",
                vec![dir("Acme Editor", r"C:\AppData\Acme Editor\Acme Editor")],
            ),
        r"C:\AppData",
    );
    let target = app("{ONE}", "Acme Editor", "Acme Inc", None);
    let result = search(fs, &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert!(
        result.leftovers.is_empty(),
        "a junction is neither rated nor entered: {:?}",
        result.leftovers
    );
}

#[test]
fn an_app_named_data_and_a_folder_named_common_find_nothing() {
    // `Data` has 4 characters, so it never matches a folder
    // name; `Common` is a blacklisted folder name, so it is
    // skipped whatever the app is called. Either way the
    // search ends with no leftovers and no problem.
    let make_fs = || {
        root(
            FakeLeftoverFileSystem::new().children(
                r"C:\AppData",
                vec![
                    dir("Data", r"C:\AppData\Data"),
                    dir("Common", r"C:\AppData\Common"),
                ],
            ),
            r"C:\AppData",
        )
    };
    let target = app("{DATA}", "Data", "Data Inc", None);
    let result = search(make_fs(), &[r"C:\AppData"], &target, &[], no_exclusions());
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert!(
        result.leftovers.is_empty(),
        "a 4-letter app and a blacklisted folder find nothing: {:?}",
        result.leftovers
    );
    // The same folders for an app actually named `Common`:
    // the blacklisted folder is still skipped.
    let common = app("{COMMON}", "Common", "Common Inc", None);
    let result = search(make_fs(), &[r"C:\AppData"], &common, &[], no_exclusions());
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert!(
        result.leftovers.is_empty(),
        "a folder named Common is never rated: {:?}",
        result.leftovers
    );
}

#[test]
fn junk_search_roots_drop_missing_values_and_a_missing_local_low() {
    let env = |name: &str| match name {
        "LOCALAPPDATA" => Some(r"C:\Users\Sam\AppData\Local".to_owned()),
        "ProgramFiles" => Some(r"C:\Program Files".to_owned()),
        _ => None,
    };
    let fs = FakeLeftoverFileSystem::new();
    let roots = junk_search_roots(&env, &fs, None, None, &[]);
    assert_eq!(
        roots,
        vec![r"C:\Users\Sam\AppData\Local", r"C:\Program Files"]
    );
}
