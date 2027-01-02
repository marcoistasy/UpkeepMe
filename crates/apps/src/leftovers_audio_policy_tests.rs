//! Tests for the AudioPolicyConfig leftover search in
//! `leftovers::audio_policy`, against a pretend
//! registry. No real registry key is read.

use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::audio_policy::find_audio_policy_config;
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

fn kp(subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive: RegistryHive::CurrentUser,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

const PROPERTY_STORE: &str =
    r"SOFTWARE\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore";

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

fn text(value: &str) -> RegistryValue {
    RegistryValue {
        value_type: RegistryValueType::Sz,
        data: RegistryValueData::Text(value.to_owned()),
    }
}

fn with_default(
    source: FakeRegistrySearchSource,
    subkey: &str,
    value: &str,
) -> FakeRegistrySearchSource {
    source.with_value(
        &kp(&format!(r"{PROPERTY_STORE}\{subkey}")),
        None,
        text(value),
    )
}

#[test]
fn a_default_value_naming_the_install_folder_is_listed() {
    let source = with_default(
        FakeRegistrySearchSource::new().with_subkeys(&kp(PROPERTY_STORE), vec!["1111"]),
        "1111",
        r"record for Apps\Acme\acme.exe",
    );
    let result = find_audio_policy_config(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].location,
        r"HKEY_CURRENT_USER\SOFTWARE\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore\1111"
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryKey);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn a_default_value_naming_another_app_is_not_listed() {
    let source = with_default(
        FakeRegistrySearchSource::new().with_subkeys(&kp(PROPERTY_STORE), vec!["2222"]),
        "2222",
        r"record for Apps\Other\other.exe",
    );
    let result = find_audio_policy_config(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_non_text_default_value_is_not_listed() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(PROPERTY_STORE), vec!["3333"])
        .with_value(
            &kp(&format!(r"{PROPERTY_STORE}\3333")),
            None,
            RegistryValue {
                value_type: RegistryValueType::Dword,
                data: RegistryValueData::Number(42),
            },
        );
    let result = find_audio_policy_config(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_install_folder_without_a_root_searches_nothing() {
    let source = with_default(
        FakeRegistrySearchSource::new().with_subkeys(&kp(PROPERTY_STORE), vec!["1111"]),
        "1111",
        r"record for Apps\Acme\acme.exe",
    );
    let result = find_audio_policy_config(&source, &snapshot(Some(r"Apps\Acme")));
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unreadable_property_store_is_a_problem() {
    let source = FakeRegistrySearchSource::new().with_unreadable_key(&kp(PROPERTY_STORE));
    let result = find_audio_policy_config(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn an_unreadable_default_value_is_a_problem() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(PROPERTY_STORE), vec!["4444"])
        .with_value(
            &kp(&format!(r"{PROPERTY_STORE}\4444")),
            None,
            text(r"record for Apps\Acme\acme.exe"),
        )
        .with_unreadable_value(&kp(&format!(r"{PROPERTY_STORE}\4444")), None);
    let result = find_audio_policy_config(&source, &snapshot(Some(r"C:\Apps\Acme")));
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}
