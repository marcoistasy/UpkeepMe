//! Tests for the prefetch leftover search in
//! `leftovers::prefetch`, against a pretend file
//! system. No real Prefetch folder is read.

use crate::fakes::FakeLeftoverFileSystem;
use crate::leftovers::AppSnapshot;
use crate::leftovers::prefetch::find_prefetch;
use crate::{DirectoryEntry, EntryKind};
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, LeftoverKind};

const PREFETCH: &str = r"C:\Windows\Prefetch";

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

fn file(name: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_owned(),
        path: format!(r"{PREFETCH}\{name}"),
        kind: EntryKind::File,
        system: false,
    }
}

#[test]
fn a_prefetch_file_for_an_executable_is_found_without_a_tick_box() {
    let fs = FakeLeftoverFileSystem::new().children(PREFETCH, vec![file("ACME.EXE-12345678.pf")]);
    let result = find_prefetch(&fs, PREFETCH, &snapshot("{ONE}", Some(&["Acme.exe"])), &[]);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
    let leftover = &result.leftovers[0];
    assert_eq!(leftover.kind, LeftoverKind::File);
    assert_eq!(
        leftover.location,
        r"C:\Windows\Prefetch\ACME.EXE-12345678.pf"
    );
    assert_eq!(leftover.reasons, vec![ConfidenceReason::ExplicitConnection]);
    assert_eq!(leftover.raw_score(), 4);
    // The Prefetch folder is inside the Windows folder,
    // which `safety` refuses, so there is no tick box.
    assert!(!leftover.tickable);
}

#[test]
fn hits_follow_the_target_executables_order() {
    let fs = FakeLeftoverFileSystem::new().children(
        PREFETCH,
        vec![file("ACME.EXE-11111111.pf"), file("ZED.EXE-22222222.pf")],
    );
    let result = find_prefetch(
        &fs,
        PREFETCH,
        &snapshot("{ONE}", Some(&["Zed.exe", "Acme.exe"])),
        &[],
    );
    let locations: Vec<&str> = result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect();
    assert_eq!(
        locations,
        vec![
            r"C:\Windows\Prefetch\ZED.EXE-22222222.pf",
            r"C:\Windows\Prefetch\ACME.EXE-11111111.pf",
        ]
    );
}

#[test]
fn a_program_name_another_app_also_uses_gets_the_penalty() {
    let fs = FakeLeftoverFileSystem::new().children(PREFETCH, vec![file("ACME.EXE-12345678.pf")]);
    let others = vec![snapshot("{TWO}", Some(&["acme.exe"]))];
    let result = find_prefetch(
        &fs,
        PREFETCH,
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &others,
    );
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::UsedBySimilarNamedApp,
        ]
    );
    assert_eq!(result.leftovers[0].raw_score(), 2);
}

#[test]
fn a_prefetch_name_only_a_sibling_executable_uses_gets_no_penalty() {
    // Prefetch matching is by exact file name, not by
    // prefix: `AcmeHelper.exe` is not `Acme.exe`.
    let fs = FakeLeftoverFileSystem::new().children(PREFETCH, vec![file("ACME.EXE-12345678.pf")]);
    let others = vec![snapshot("{TWO}", Some(&["AcmeHelper.exe"]))];
    let result = find_prefetch(
        &fs,
        PREFETCH,
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &others,
    );
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn a_program_name_only_this_app_uses_gets_no_penalty() {
    let fs = FakeLeftoverFileSystem::new().children(PREFETCH, vec![file("ACME.EXE-12345678.pf")]);
    let others = vec![snapshot("{TWO}", Some(&["Zed.exe"]))];
    let result = find_prefetch(
        &fs,
        PREFETCH,
        &snapshot("{ONE}", Some(&["Acme.exe"])),
        &others,
    );
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn unknown_or_empty_executables_list_nothing() {
    let fs = FakeLeftoverFileSystem::new().children(PREFETCH, vec![file("ACME.EXE-12345678.pf")]);
    assert!(
        find_prefetch(&fs, PREFETCH, &snapshot("{ONE}", None), &[])
            .leftovers
            .is_empty()
    );
    assert!(
        find_prefetch(&fs, PREFETCH, &snapshot("{ONE}", Some(&[])), &[])
            .leftovers
            .is_empty()
    );
}

#[test]
fn only_files_whose_name_ends_in_dash_exe_then_pf_count() {
    let fs = FakeLeftoverFileSystem::new().children(
        PREFETCH,
        vec![
            file("ACME.EXE-12345678.pf"),
            file("ACME.EXE-12345678.txt"),
            file("ACME-12345678.pf"),
            file("ACME.EXE-BACKUP-12345678.pf"),
            file("README.pf"),
        ],
    );
    let result = find_prefetch(&fs, PREFETCH, &snapshot("{ONE}", Some(&["Acme.exe"])), &[]);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].location,
        r"C:\Windows\Prefetch\ACME.EXE-12345678.pf"
    );
}

#[test]
fn a_prefetch_folder_that_is_not_there_lists_nothing_without_a_problem() {
    let fs = FakeLeftoverFileSystem::new();
    let result = find_prefetch(&fs, PREFETCH, &snapshot("{ONE}", Some(&["Acme.exe"])), &[]);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_prefetch_folder_that_could_not_be_read_is_a_problem() {
    let fs = FakeLeftoverFileSystem::new().unreadable(PREFETCH);
    let result = find_prefetch(&fs, PREFETCH, &snapshot("{ONE}", Some(&["Acme.exe"])), &[]);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, PREFETCH);
}

#[test]
fn a_duplicate_executable_name_lists_the_file_once() {
    let fs = FakeLeftoverFileSystem::new().children(PREFETCH, vec![file("ACME.EXE-12345678.pf")]);
    let result = find_prefetch(
        &fs,
        PREFETCH,
        &snapshot("{ONE}", Some(&["Acme.exe", "acme.exe"])),
        &[],
    );
    assert_eq!(result.leftovers.len(), 1);
}
