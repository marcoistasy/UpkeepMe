//! Tests for the Tracing leftover search in
//! `leftovers::tracing`, against a pretend registry.
//! No real registry key is read.

use crate::RegistryKeyPath;
use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::tracing::find_tracing;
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

fn snapshot(id: &str, name: &str) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known(name.to_owned()));
    app.publisher = KnownOrUnknown::known("Globex".to_owned());
    AppSnapshot {
        app,
        registry_keys: vec![key(id)],
        package_names: Vec::new(),
        install_folder: KnownOrUnknown::unknown("not read"),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: KnownOrUnknown::unknown("not read"),
    }
}

fn target() -> AppSnapshot {
    snapshot("{ONE}", "Acme Editor")
}

#[test]
fn a_tracing_key_named_for_the_app_is_listed() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(TRACING), vec!["Acme Editor_1234", "Other Editor_1234"]);
    let result = find_tracing(&source, &target(), &[]);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].location,
        r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Tracing\Acme Editor_1234"
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryKey);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
    assert_eq!(result.leftovers[0].unnamed_score, 2);
}

#[test]
fn a_tracing_key_named_for_another_app_is_not_listed() {
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(TRACING), vec!["Other Editor_1234"]);
    let result = find_tracing(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_key_with_no_name_before_the_underscore_is_not_listed() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(TRACING), vec!["Acme Editor", "_1234", "Globex"]);
    let result = find_tracing(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_second_matching_key_gets_the_similar_name_penalty() {
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(TRACING),
        vec!["Acme Editor_1", "Acme Editor Extended_2"],
    );
    let result = find_tracing(&source, &target(), &[]);
    assert_eq!(result.leftovers.len(), 2);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
    assert_eq!(
        result.leftovers[1].reasons,
        vec![
            ConfidenceReason::ProductNameDodgyMatch,
            ConfidenceReason::UsedBySimilarNamedApp
        ]
    );
}

#[test]
fn an_unreadable_tracing_key_is_a_problem() {
    let source = FakeRegistrySearchSource::new().with_unreadable_key(&kp(TRACING));
    let result = find_tracing(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}
