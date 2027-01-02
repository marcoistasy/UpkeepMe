//! Tests for the DebugTracing leftover search in
//! `leftovers::debug_tracing`, against a pretend
//! registry. No real registry key is read.

use crate::RegistryKeyPath;
use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::debug_tracing::find_debug_tracing;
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

const TRACING: &str = r"SOFTWARE\Microsoft\Tracing";

fn snapshot(install: Option<&str>, executables: Option<&[&str]>) -> AppSnapshot {
    let mut app = App::from_registry_key(
        key("{ONE}"),
        KnownOrUnknown::known("Acme Editor".to_owned()),
    );
    if let Some(folder) = install {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    AppSnapshot {
        app,
        registry_keys: vec![key("{ONE}")],
        package_names: Vec::new(),
        install_folder: install
            .map(|folder| KnownOrUnknown::known(folder.to_owned()))
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: executables
            .map(|names| {
                KnownOrUnknown::known(names.iter().map(|name| (*name).to_owned()).collect())
            })
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
    }
}

#[test]
fn debug_tracing_keys_for_the_executables_are_listed() {
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(TRACING),
        vec!["acme_RASAPI32", "other_RASAPI32", "acme_RASMANCS"],
    );
    let result = find_debug_tracing(
        &source,
        &snapshot(Some(r"C:\Apps\Acme"), Some(&["acme.exe"])),
    );
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let locations: Vec<&str> = result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect();
    assert_eq!(
        locations,
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Tracing\acme_RASAPI32",
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Tracing\acme_RASMANCS",
        ]
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryKey);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn a_key_for_another_apps_executable_is_not_listed() {
    let source = FakeRegistrySearchSource::new().with_subkeys(&kp(TRACING), vec!["other_RASAPI32"]);
    let result = find_debug_tracing(
        &source,
        &snapshot(Some(r"C:\Apps\Acme"), Some(&["acme.exe"])),
    );
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_key_with_no_name_before_the_suffix_is_not_listed() {
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(TRACING),
        vec!["_RASAPI32", "RASAPI32", "acme_RASAPI32_extra"],
    );
    let result = find_debug_tracing(
        &source,
        &snapshot(Some(r"C:\Apps\Acme"), Some(&["acme.exe"])),
    );
    assert!(result.leftovers.is_empty());
}

#[test]
fn an_install_folder_without_a_root_searches_nothing() {
    let source = FakeRegistrySearchSource::new().with_subkeys(&kp(TRACING), vec!["acme_RASAPI32"]);
    let result = find_debug_tracing(&source, &snapshot(Some(r"Apps\Acme"), Some(&["acme.exe"])));
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unreadable_tracing_key_is_a_problem() {
    let source = FakeRegistrySearchSource::new().with_unreadable_key(&kp(TRACING));
    let result = find_debug_tracing(
        &source,
        &snapshot(Some(r"C:\Apps\Acme"), Some(&["acme.exe"])),
    );
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}
