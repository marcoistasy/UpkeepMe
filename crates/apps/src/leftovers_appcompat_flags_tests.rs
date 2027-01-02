//! Tests for the AppCompatFlags leftover search in
//! `leftovers::appcompat_flags`, against a pretend
//! registry. No real registry key is read.

use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::appcompat_flags::find_appcompat_flags;
use crate::{RegistryKeyPath, RegistryValue, RegistryValueData, RegistryValueType};
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, LeftoverKind};

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn kp(hive: RegistryHive, subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

const LM: RegistryHive = RegistryHive::LocalMachine;
const CU: RegistryHive = RegistryHive::CurrentUser;
const BASE: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags";

fn snapshot(install: Option<&str>) -> AppSnapshot {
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
        executables: KnownOrUnknown::unknown("not read"),
    }
}

fn dummy_value() -> RegistryValue {
    RegistryValue {
        value_type: RegistryValueType::Sz,
        data: RegistryValueData::Text(String::new()),
    }
}

fn locations(result: &crate::leftovers::appcompat_flags::AppCompatFlagsSearchResult) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

#[test]
fn a_layers_value_inside_the_install_folder_is_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, &format!(r"{BASE}\Layers")),
        Some(r"C:\Apps\Acme\acme.exe"),
        dummy_value(),
    );
    let result = find_appcompat_flags(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers\C:\Apps\Acme\acme.exe"
        ]
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryValue);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn a_store_value_under_the_current_user_is_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(CU, &format!(r"{BASE}\Compatibility Assistant\Store")),
        Some(r"C:\Apps\Acme\acme.exe"),
        dummy_value(),
    );
    let result = find_appcompat_flags(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert_eq!(result.leftovers.len(), 1);
    assert!(
        result.leftovers[0]
            .location
            .starts_with(r"HKEY_CURRENT_USER\")
    );
}

#[test]
fn a_value_in_a_similar_named_folder_is_not_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, &format!(r"{BASE}\Layers")),
        Some(r"C:\Apps\Acme2\acme.exe"),
        dummy_value(),
    );
    let result = find_appcompat_flags(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert!(result.leftovers.is_empty());
}

#[test]
fn an_unknown_install_folder_searches_nothing() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, &format!(r"{BASE}\Layers")),
        Some(r"C:\Apps\Acme\acme.exe"),
        dummy_value(),
    );
    let result = find_appcompat_flags(&source, &snapshot(None));
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unreadable_key_is_a_problem_and_the_others_still_run() {
    let source = FakeRegistrySearchSource::new()
        .with_unreadable_key(&kp(LM, &format!(r"{BASE}\Layers")))
        .with_value(
            &kp(CU, &format!(r"{BASE}\Layers")),
            Some(r"C:\Apps\Acme\acme.exe"),
            dummy_value(),
        );
    let result = find_appcompat_flags(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(result.problems.len(), 1);
}
