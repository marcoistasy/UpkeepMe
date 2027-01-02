//! Tests for the Program Files orphan search in
//! `leftovers::orphans`, against a pretend file system:
//! folders, files, links and unreadable places are what
//! the test put in, so no real folder is read.

use crate::fakes::{FakeLeftoverFileSystem, FakeRegistrySearchSource, FakeShortcutSource};
use crate::leftovers::folders::DriveFolderExclusions;
use crate::leftovers::manager::{CleanupRules, merge_leftovers};
use crate::leftovers::orphans::{OrphanSearchResult, find_program_files_orphans};
use crate::leftovers::{LeftoverSearchInputs, standard_searches};
use crate::{DirectoryEntry, EntryKind};
use std::sync::Arc;
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceLevel, ConfidenceReason, LeftoverKind};

const ROOT: &str = r"C:\Program Files";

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
        system: true,
        ..dir(name, path)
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

fn search(
    fs: FakeLeftoverFileSystem,
    apps: &[App],
    exclusions: DriveFolderExclusions,
) -> OrphanSearchResult {
    find_program_files_orphans(&fs, &[ROOT.to_owned()], apps, &exclusions)
}

fn no_exclusions() -> DriveFolderExclusions {
    DriveFolderExclusions::default()
}

fn locations(result: &OrphanSearchResult) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

#[test]
fn an_empty_folder_is_listed_as_empty_with_no_subfolders() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("EmptyApp", r"C:\Program Files\EmptyApp")])
        .children(r"C:\Program Files\EmptyApp", vec![]);
    let result = search(fs, &[], no_exclusions());
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(locations(&result), vec![r"C:\Program Files\EmptyApp"]);
    let leftover = &result.leftovers[0];
    assert_eq!(leftover.kind, LeftoverKind::Folder);
    assert_eq!(
        leftover.reasons,
        vec![
            ConfidenceReason::IsEmptyFolder,
            ConfidenceReason::FolderHasNoSubdirectories
        ]
    );
    assert_eq!(leftover.raw_score(), 6);
    assert_eq!(leftover.confidence(), ConfidenceLevel::VeryGood);
    assert!(leftover.orphan, "an orphan is marked as one");
    assert!(
        leftover.tickable,
        "the search does not gate; 5s gating does"
    );
}

#[test]
fn a_folder_with_a_program_is_listed_with_executables_present() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("OldApp", r"C:\Program Files\OldApp")])
        .children(
            r"C:\Program Files\OldApp",
            vec![file("old.exe", r"C:\Program Files\OldApp\old.exe")],
        );
    let result = search(fs, &[], no_exclusions());
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(locations(&result), vec![r"C:\Program Files\OldApp"]);
    let leftover = &result.leftovers[0];
    assert_eq!(
        leftover.reasons,
        vec![
            ConfidenceReason::ExecutablesArePresent,
            ConfidenceReason::FolderHasNoSubdirectories
        ]
    );
    assert_eq!(leftover.raw_score(), -2);
    assert_eq!(leftover.confidence(), ConfidenceLevel::Bad);
}

#[test]
fn a_folder_with_only_a_library_is_listed_with_executables_present() {
    // A library file, not just a program, counts as an
    // executable (BCU's library types), case-insensitively.
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("LibApp", r"C:\Program Files\LibApp")])
        .children(
            r"C:\Program Files\LibApp",
            vec![
                file("tool.DLL", r"C:\Program Files\LibApp\tool.DLL"),
                file("readme.txt", r"C:\Program Files\LibApp\readme.txt"),
            ],
        );
    let result = search(fs, &[], no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\Program Files\LibApp"]);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ExecutablesArePresent,
            ConfidenceReason::FolderHasNoSubdirectories
        ]
    );
}

#[test]
fn the_orphan_search_is_not_one_of_the_standard_searches() {
    // The orphan search starts only when the user asks for
    // it, so it is never built into the per-target searches.
    let inputs = LeftoverSearchInputs {
        fs: Arc::new(FakeLeftoverFileSystem::new()),
        registry: Arc::new(FakeRegistrySearchSource::new()),
        shortcuts: Arc::new(FakeShortcutSource::new()),
        drive_roots: Vec::new(),
        drive_exclusions: Default::default(),
        program_files: Vec::new(),
        windows_directory: None,
        prefetch_dir: None,
        wer_archives: Vec::new(),
        shortcut_roots: Vec::new(),
        include_32_bit: false,
        current_user_sid: None,
        env_lookup: Arc::new(|_: &str| None),
        user_assist_known_folders: Vec::new(),
    };
    let searches = standard_searches(&inputs);
    assert!(!searches.is_empty(), "the standard searches still exist");
    assert!(
        searches
            .iter()
            .all(|search| !search.name.to_lowercase().contains("orphan")),
        "no standard search is the orphan search: {:?}",
        searches
            .iter()
            .map(|search| search.name)
            .collect::<Vec<_>>()
    );
}

#[test]
fn a_program_only_in_a_subfolder_ranks_both_folders_and_recurses() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Vendor", r"C:\Program Files\Vendor")])
        .children(
            r"C:\Program Files\Vendor",
            vec![dir("Tool", r"C:\Program Files\Vendor\Tool")],
        )
        .children(
            r"C:\Program Files\Vendor\Tool",
            vec![file("tool.exe", r"C:\Program Files\Vendor\Tool\tool.exe")],
        );
    let result = search(fs, &[], no_exclusions());
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(
        locations(&result),
        vec![r"C:\Program Files\Vendor", r"C:\Program Files\Vendor\Tool"]
    );
    // The parent has no files of its own but a program below:
    // ExecutablesArePresent, at level 0, with a subfolder.
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExecutablesArePresent]
    );
    assert_eq!(result.leftovers[0].unnamed_score, 0);
    // The child is at level 1: the depth record costs 2.
    assert_eq!(result.leftovers[1].unnamed_score, -2);
    assert_eq!(result.leftovers[1].raw_score(), -4);
}

#[test]
fn more_than_100_files_adds_many_files_are_present() {
    let many: Vec<DirectoryEntry> = (0..101)
        .map(|index| {
            file(
                &format!("note{index}.txt"),
                &format!(r"C:\Program Files\Many\note{index}.txt"),
            )
        })
        .collect();
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Many", r"C:\Program Files\Many")])
        .children(r"C:\Program Files\Many", many);
    let result = search(fs, &[], no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\Program Files\Many"]);
    let leftover = &result.leftovers[0];
    assert_eq!(
        leftover.reasons,
        vec![
            ConfidenceReason::FilesArePresent,
            ConfidenceReason::ManyFilesArePresent,
            ConfidenceReason::FolderHasNoSubdirectories
        ]
    );
    assert_eq!(leftover.raw_score(), 0);
    assert_eq!(leftover.confidence(), ConfidenceLevel::Questionable);
}

#[test]
fn exactly_100_files_do_not_add_many_files_are_present() {
    let hundred: Vec<DirectoryEntry> = (0..100)
        .map(|index| {
            file(
                &format!("note{index}.txt"),
                &format!(r"C:\Program Files\Hundred\note{index}.txt"),
            )
        })
        .collect();
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Hundred", r"C:\Program Files\Hundred")])
        .children(r"C:\Program Files\Hundred", hundred);
    let result = search(fs, &[], no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\Program Files\Hundred"]);
    assert!(
        !result.leftovers[0]
            .reasons
            .contains(&ConfidenceReason::ManyFilesArePresent)
    );
}

#[test]
fn a_folder_an_app_installs_into_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("LiveApp", r"C:\Program Files\LiveApp")])
        .children(r"C:\Program Files\LiveApp", vec![]);
    let apps = vec![app(
        "{LIVE}",
        "LiveApp",
        "Live Publisher",
        Some(r"C:\Program Files\LiveApp"),
    )];
    let result = search(fs, &apps, no_exclusions());
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_folder_holding_an_app_install_folder_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Vendor", r"C:\Program Files\Vendor")])
        .children(
            r"C:\Program Files\Vendor",
            vec![dir("LiveApp", r"C:\Program Files\Vendor\LiveApp")],
        )
        .children(r"C:\Program Files\Vendor\LiveApp", vec![]);
    let apps = vec![app(
        "{LIVE}",
        "LiveApp",
        "Live Publisher",
        Some(r"C:\Program Files\Vendor\LiveApp"),
    )];
    let result = search(fs, &apps, no_exclusions());
    assert!(
        result.leftovers.is_empty(),
        "the vendor folder holds a live app: {:?}",
        locations(&result)
    );
}

#[test]
fn a_folder_merely_sharing_a_prefix_with_an_app_is_listed() {
    // Whole path parts: `Acme2` is not `Acme` (phase rule 4).
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Acme2", r"C:\Program Files\Acme2")])
        .children(
            r"C:\Program Files\Acme2",
            vec![file("readme.txt", r"C:\Program Files\Acme2\readme.txt")],
        );
    let apps = vec![app(
        "{ACME}",
        "Acme",
        "Acme Publisher",
        Some(r"C:\Program Files\Acme"),
    )];
    let result = search(fs, &apps, no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\Program Files\Acme2"]);
}

#[test]
fn a_folder_whose_name_is_still_used_gets_the_name_penalty() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(
            ROOT,
            vec![dir(
                "Acme Editor Tools",
                r"C:\Program Files\Acme Editor Tools",
            )],
        )
        .children(
            r"C:\Program Files\Acme Editor Tools",
            vec![file(
                "readme.txt",
                r"C:\Program Files\Acme Editor Tools\readme.txt",
            )],
        );
    let apps = vec![app("{ACME}", "Acme Editor", "Acme Publisher", None)];
    let result = search(fs, &apps, no_exclusions());
    assert_eq!(
        locations(&result),
        vec![r"C:\Program Files\Acme Editor Tools"]
    );
    assert!(
        result.leftovers[0]
            .reasons
            .contains(&ConfidenceReason::ProgramNameIsStillUsed)
    );
}

#[test]
fn a_folder_whose_name_is_a_publisher_gets_the_publisher_penalty() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(
            ROOT,
            vec![dir("Acme Publisher", r"C:\Program Files\Acme Publisher")],
        )
        .children(r"C:\Program Files\Acme Publisher", vec![]);
    let apps = vec![app("{OTHER}", "Unrelated", "Acme Publisher", None)];
    let result = search(fs, &apps, no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\Program Files\Acme Publisher"]);
    assert!(
        result.leftovers[0]
            .reasons
            .contains(&ConfidenceReason::PublisherIsStillUsed)
    );
}

#[test]
fn a_short_app_name_never_counts_as_still_used() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Ace Tools", r"C:\Program Files\Ace Tools")])
        .children(r"C:\Program Files\Ace Tools", vec![]);
    let apps = vec![app("{ACE}", "Ace", "Ace Publisher", None)];
    let result = search(fs, &apps, no_exclusions());
    assert!(
        !result.leftovers[0]
            .reasons
            .contains(&ConfidenceReason::ProgramNameIsStillUsed)
    );
}

#[test]
fn a_questionable_name_gets_the_questionable_penalty() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Data", r"C:\Program Files\Data")])
        .children(r"C:\Program Files\Data", vec![]);
    let result = search(fs, &[], no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\Program Files\Data"]);
    assert!(
        result.leftovers[0]
            .reasons
            .contains(&ConfidenceReason::QuestionableDirectoryName)
    );
}

#[test]
fn a_system_folder_and_its_children_are_not_listed() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(
            ROOT,
            vec![
                dir_system("WindowsApps", r"C:\Program Files\WindowsApps"),
                dir("Real", r"C:\Program Files\Real"),
            ],
        )
        .children(
            r"C:\Program Files\WindowsApps",
            vec![dir("Hidden", r"C:\Program Files\WindowsApps\Hidden")],
        )
        .children(r"C:\Program Files\WindowsApps\Hidden", vec![])
        .children(r"C:\Program Files\Real", vec![]);
    let result = search(fs, &[], no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\Program Files\Real"]);
}

#[test]
fn a_known_folder_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Known", r"C:\Program Files\Known")])
        .children(r"C:\Program Files\Known", vec![]);
    let mut exclusions = no_exclusions();
    exclusions
        .known_folders
        .push(r"C:\Program Files\Known".to_owned());
    let result = search(fs, &[], exclusions);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_link_is_neither_a_file_nor_a_subfolder() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Linked", r"C:\Program Files\Linked")])
        .children(
            r"C:\Program Files\Linked",
            vec![link("target", r"C:\Program Files\Linked\target")],
        );
    let result = search(fs, &[], no_exclusions());
    assert_eq!(locations(&result), vec![r"C:\Program Files\Linked"]);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::IsEmptyFolder,
            ConfidenceReason::FolderHasNoSubdirectories
        ]
    );
}

#[test]
fn an_unreadable_root_is_a_problem_not_an_empty_result() {
    let fs = FakeLeftoverFileSystem::new().unreadable(ROOT);
    let result = search(fs, &[], no_exclusions());
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, ROOT);
}

#[test]
fn an_unreadable_folder_is_a_problem_and_not_rated_empty() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Bad", r"C:\Program Files\Bad")])
        .unreadable(r"C:\Program Files\Bad");
    let result = search(fs, &[], no_exclusions());
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, r"C:\Program Files\Bad");
}

#[test]
fn an_unreadable_nested_folder_is_a_problem_for_its_parent_too() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("Parent", r"C:\Program Files\Parent")])
        .children(
            r"C:\Program Files\Parent",
            vec![dir("Bad", r"C:\Program Files\Parent\Bad")],
        )
        .unreadable(r"C:\Program Files\Parent\Bad");
    let result = search(fs, &[], no_exclusions());
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn a_missing_root_is_not_a_problem() {
    let fs = FakeLeftoverFileSystem::new();
    let result = search(fs, &[], no_exclusions());
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn merged_orphans_stay_orphans() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, vec![dir("EmptyApp", r"C:\Program Files\EmptyApp")])
        .children(r"C:\Program Files\EmptyApp", vec![]);
    let result = search(fs, &[], no_exclusions());
    let merged = merge_leftovers(&result.leftovers, &CleanupRules::default());
    assert_eq!(merged.len(), 1);
    assert!(merged[0].orphan);
}
