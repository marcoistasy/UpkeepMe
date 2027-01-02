//! Tests for the WER report leftover search in
//! `leftovers::wer`, against a pretend file system. No
//! real WER folder is read.

use crate::fakes::FakeLeftoverFileSystem;
use crate::leftovers::AppSnapshot;
use crate::leftovers::wer::find_wer_reports;
use crate::{DirectoryEntry, EntryKind};
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, LeftoverKind};

const WINDOWS: Option<&str> = Some(r"C:\Windows");
const ARCHIVE: &str = r"C:\Users\Tester\AppData\Local\Microsoft\Windows\WER\ReportArchive";
const OTHER_ARCHIVE: &str = r"C:\Users\Tester\AppData\Roaming\Microsoft\Windows\WER\ReportQueue";

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn snapshot(id: &str, executables: Option<&[&str]>) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known("Acme".to_owned()));
    app.publisher = KnownOrUnknown::known("Globex".to_owned());
    AppSnapshot {
        app,
        registry_keys: vec![key(id)],
        package_names: Vec::new(),
        install_folder: KnownOrUnknown::unknown("not read"),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: executables
            .map(|names| {
                KnownOrUnknown::known(names.iter().map(|name| (*name).to_owned()).collect())
            })
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
    }
}

fn dir(name: &str, archive: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_owned(),
        path: format!(r"{archive}\{name}"),
        kind: EntryKind::Directory,
        system: false,
    }
}

fn file(name: &str, archive: &str) -> DirectoryEntry {
    DirectoryEntry {
        kind: EntryKind::File,
        ..dir(name, archive)
    }
}

fn link(name: &str, archive: &str) -> DirectoryEntry {
    DirectoryEntry {
        kind: EntryKind::Link,
        ..dir(name, archive)
    }
}

#[test]
fn a_crash_report_for_an_executable_is_found() {
    let report = "AppCrash_Acme_1234567890_ABCDEF01_00000000";
    let fs = FakeLeftoverFileSystem::new().children(ARCHIVE, vec![dir(report, ARCHIVE)]);
    let result = find_wer_reports(
        &fs,
        &[ARCHIVE.to_owned()],
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &[],
        WINDOWS,
    );
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
    let leftover = &result.leftovers[0];
    assert_eq!(leftover.kind, LeftoverKind::Folder);
    assert_eq!(leftover.location, format!(r"{ARCHIVE}\{report}"));
    assert_eq!(leftover.reasons, vec![ConfidenceReason::ExplicitConnection]);
    assert!(leftover.tickable);
}

#[test]
fn the_report_name_is_a_prefix_of_the_executable_name() {
    let fs = FakeLeftoverFileSystem::new().children(
        ARCHIVE,
        vec![
            dir("AppCrash_AcmeHelper_123_ABC", ARCHIVE),
            dir("AppCrash_Acme_123_ABC", ARCHIVE),
        ],
    );
    let result = find_wer_reports(
        &fs,
        &[ARCHIVE.to_owned()],
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &[],
        WINDOWS,
    );
    assert_eq!(result.leftovers.len(), 1);
    assert!(
        result.leftovers[0]
            .location
            .ends_with(r"AppCrash_Acme_123_ABC")
    );
}

#[test]
fn a_program_name_another_app_also_uses_gets_the_penalty() {
    let fs = FakeLeftoverFileSystem::new()
        .children(ARCHIVE, vec![dir("AppCrash_Acme_123_ABC", ARCHIVE)]);
    let others = vec![snapshot("{TWO}", Some(&["AcmeHelper.exe"]))];
    let result = find_wer_reports(
        &fs,
        &[ARCHIVE.to_owned()],
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &others,
        WINDOWS,
    );
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::UsedBySimilarNamedApp,
        ]
    );
}

#[test]
fn a_program_name_only_this_app_uses_gets_no_penalty() {
    let fs = FakeLeftoverFileSystem::new()
        .children(ARCHIVE, vec![dir("AppCrash_Acme_123_ABC", ARCHIVE)]);
    let others = vec![snapshot("{TWO}", Some(&["Zed.exe"]))];
    let result = find_wer_reports(
        &fs,
        &[ARCHIVE.to_owned()],
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &others,
        WINDOWS,
    );
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn the_crash_label_match_is_case_insensitive() {
    let fs = FakeLeftoverFileSystem::new()
        .children(ARCHIVE, vec![dir("appcrash_acme_123_ABC", ARCHIVE)]);
    let result = find_wer_reports(
        &fs,
        &[ARCHIVE.to_owned()],
        &snapshot("{ONE}", Some(&["ACME.EXE"])),
        &[],
        WINDOWS,
    );
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn malformed_report_names_are_skipped() {
    let fs = FakeLeftoverFileSystem::new().children(
        ARCHIVE,
        vec![
            dir("SomeOther_Acme_123_ABC", ARCHIVE),
            dir("AppCrash_A_123_ABC", ARCHIVE),
            dir("AppCrash__123_ABC", ARCHIVE),
        ],
    );
    // The first has no `AppCrash_` label, the second has
    // a one-letter program name, and the third has no
    // program name at all (the `_` follows the label
    // at once).
    let result = find_wer_reports(
        &fs,
        &[ARCHIVE.to_owned()],
        &snapshot("{ONE}", Some(&["Acme.exe", "A.exe"])),
        &[],
        WINDOWS,
    );
    assert!(result.leftovers.is_empty());
}

#[test]
fn unknown_or_empty_executables_list_nothing() {
    let fs = FakeLeftoverFileSystem::new()
        .children(ARCHIVE, vec![dir("AppCrash_Acme_123_ABC", ARCHIVE)]);
    assert!(
        find_wer_reports(
            &fs,
            &[ARCHIVE.to_owned()],
            &snapshot("{ONE}", None),
            &[],
            WINDOWS,
        )
        .leftovers
        .is_empty()
    );
    assert!(
        find_wer_reports(
            &fs,
            &[ARCHIVE.to_owned()],
            &snapshot("{ONE}", Some(&[])),
            &[],
            WINDOWS,
        )
        .leftovers
        .is_empty()
    );
}

#[test]
fn a_missing_archive_lists_nothing_and_an_unreadable_one_is_a_problem() {
    let fs = FakeLeftoverFileSystem::new()
        .unreadable(OTHER_ARCHIVE)
        .children(ARCHIVE, vec![dir("AppCrash_Acme_123_ABC", ARCHIVE)]);
    let missing = r"C:\Users\Tester\AppData\Local\Microsoft\Windows\WER\ReportQueue";
    let result = find_wer_reports(
        &fs,
        &[
            missing.to_owned(),
            OTHER_ARCHIVE.to_owned(),
            ARCHIVE.to_owned(),
        ],
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &[],
        WINDOWS,
    );
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, OTHER_ARCHIVE);
}

#[test]
fn only_subdirectories_of_an_archive_count() {
    let fs = FakeLeftoverFileSystem::new().children(
        ARCHIVE,
        vec![
            file("AppCrash_Acme_123_ABC", ARCHIVE),
            link("AppCrash_Acme_123_ABC2", ARCHIVE),
        ],
    );
    let result = find_wer_reports(
        &fs,
        &[ARCHIVE.to_owned()],
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &[],
        WINDOWS,
    );
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_report_in_the_windows_folder_is_listed_without_a_tick_box() {
    let archive = r"C:\Windows\WER\ReportArchive";
    let fs = FakeLeftoverFileSystem::new()
        .children(archive, vec![dir("AppCrash_Acme_123_ABC", archive)]);
    let result = find_wer_reports(
        &fs,
        &[archive.to_owned()],
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &[],
        WINDOWS,
    );
    assert_eq!(result.leftovers.len(), 1);
    assert!(!result.leftovers[0].tickable);
}
