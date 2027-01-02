//! Tests for the HeapLeakDetection leftover search in
//! `leftovers::heap_leak`, against a pretend registry.
//! No real registry key is read.

use crate::RegistryKeyPath;
use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::heap_leak::find_heap_leak_detection;
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, LeftoverKind};

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn kp(subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

const DIAGNOSED: &str = r"SOFTWARE\Microsoft\RADAR\HeapLeakDetection\DiagnosedApplications";

fn snapshot(executables: Option<&[&str]>) -> AppSnapshot {
    let app = App::from_registry_key(
        key("{ONE}"),
        KnownOrUnknown::known("Acme Editor".to_owned()),
    );
    AppSnapshot {
        app,
        registry_keys: vec![key("{ONE}")],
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

#[test]
fn a_diagnosed_executable_is_listed_with_its_stored_spelling() {
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(DIAGNOSED), vec!["Acme.exe", "other.exe"]);
    let result = find_heap_leak_detection(&source, &snapshot(Some(&[r"C:\Apps\Acme\acme.exe"])));
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].location,
        r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\RADAR\HeapLeakDetection\DiagnosedApplications\Acme.exe"
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryKey);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn a_diagnosed_executable_of_another_app_is_not_listed() {
    let source = FakeRegistrySearchSource::new().with_subkeys(&kp(DIAGNOSED), vec!["other.exe"]);
    let result = find_heap_leak_detection(&source, &snapshot(Some(&["acme.exe"])));
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_executable_with_no_file_name_is_not_listed() {
    let source = FakeRegistrySearchSource::new().with_subkeys(&kp(DIAGNOSED), vec!["acme.exe"]);
    let result = find_heap_leak_detection(&source, &snapshot(Some(&["", r"C:\Apps\Acme\"])));
    assert!(result.leftovers.is_empty());
}

#[test]
fn unknown_executables_list_nothing() {
    let source = FakeRegistrySearchSource::new().with_subkeys(&kp(DIAGNOSED), vec!["acme.exe"]);
    let result = find_heap_leak_detection(&source, &snapshot(None));
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unreadable_key_is_a_problem() {
    let source = FakeRegistrySearchSource::new().with_unreadable_key(&kp(DIAGNOSED));
    let result = find_heap_leak_detection(&source, &snapshot(Some(&["acme.exe"])));
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}
