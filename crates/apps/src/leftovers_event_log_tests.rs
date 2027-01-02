//! Tests for the EventLog leftover search in
//! `leftovers::event_log`, against a pretend registry.
//! No real registry key is read.

use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::event_log::find_event_log;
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
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

const APPLICATION: &str = r"SYSTEM\CurrentControlSet\Services\EventLog\Application";

fn snapshot(id: &str, name: &str, install: Option<&str>) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known(name.to_owned()));
    if let Some(folder) = install {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    AppSnapshot {
        app,
        registry_keys: vec![key(id)],
        package_names: Vec::new(),
        install_folder: install
            .map(|folder| KnownOrUnknown::known(folder.to_owned()))
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: KnownOrUnknown::unknown("not read"),
    }
}

fn target() -> AppSnapshot {
    snapshot("{ONE}", "Acme Editor", Some(r"C:\Apps\Acme"))
}

fn text(value: &str) -> RegistryValue {
    RegistryValue {
        value_type: RegistryValueType::Sz,
        data: RegistryValueData::Text(value.to_owned()),
    }
}

fn with_message_file(
    source: FakeRegistrySearchSource,
    subkey: &str,
    value: &str,
) -> FakeRegistrySearchSource {
    source.with_value(
        &kp(&format!(r"{APPLICATION}\{subkey}")),
        Some("EventMessageFile"),
        text(value),
    )
}

#[test]
fn a_matching_entry_pointing_into_the_install_folder_is_listed() {
    let source = with_message_file(
        FakeRegistrySearchSource::new().with_subkeys(&kp(APPLICATION), vec!["Acme Editor"]),
        "Acme Editor",
        r"C:\Apps\Acme\bin\acme.exe",
    );
    let result = find_event_log(&source, &target(), &[]);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].location,
        r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services\EventLog\Application\Acme Editor"
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryKey);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
}

#[test]
fn an_entry_pointing_into_another_apps_folder_is_not_listed() {
    let source = with_message_file(
        FakeRegistrySearchSource::new().with_subkeys(&kp(APPLICATION), vec!["Acme Editor"]),
        "Acme Editor",
        r"C:\Apps\Other\bin\other.exe",
    );
    let result = find_event_log(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_entry_named_for_another_app_is_not_listed() {
    let source = with_message_file(
        FakeRegistrySearchSource::new().with_subkeys(&kp(APPLICATION), vec!["Other Editor"]),
        "Other Editor",
        r"C:\Apps\Acme\bin\acme.exe",
    );
    let result = find_event_log(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
}

#[test]
fn an_unparseable_message_file_value_is_not_listed() {
    let source = with_message_file(
        FakeRegistrySearchSource::new().with_subkeys(&kp(APPLICATION), vec!["Acme Editor"]),
        "Acme Editor",
        "acme.exe",
    );
    let result = find_event_log(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_non_text_message_file_value_is_not_listed() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(APPLICATION), vec!["Acme Editor"])
        .with_value(
            &kp(&format!(r"{APPLICATION}\Acme Editor")),
            Some("EventMessageFile"),
            RegistryValue {
                value_type: RegistryValueType::Dword,
                data: RegistryValueData::Number(42),
            },
        );
    let result = find_event_log(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_program_directly_in_the_install_folder_is_not_listed() {
    // BCU tests the message file's folder with
    // `includeExactMatch: false`, so a program sitting in
    // the install folder itself does not count; only a
    // folder strictly below it does.
    let source = with_message_file(
        FakeRegistrySearchSource::new().with_subkeys(&kp(APPLICATION), vec!["Acme Editor"]),
        "Acme Editor",
        r"C:\Apps\Acme\acme.exe",
    );
    let result = find_event_log(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_folder_still_used_by_another_app_gets_the_penalty() {
    let other = snapshot("{TWO}", "Other Editor", Some(r"C:\Apps\Acme"));
    let source = with_message_file(
        FakeRegistrySearchSource::new().with_subkeys(&kp(APPLICATION), vec!["Acme Editor"]),
        "Acme Editor",
        r"C:\Apps\Acme\bin\acme.exe",
    );
    let result = find_event_log(&source, &target(), &[other]);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::DirectoryStillUsed
        ]
    );
}

#[test]
fn an_unreadable_application_key_is_a_problem() {
    let source = FakeRegistrySearchSource::new().with_unreadable_key(&kp(APPLICATION));
    let result = find_event_log(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn an_unreadable_message_file_is_a_problem() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(APPLICATION), vec!["Acme Editor"])
        .with_value(
            &kp(&format!(r"{APPLICATION}\Acme Editor")),
            Some("EventMessageFile"),
            text(r"C:\Apps\Acme\bin\acme.exe"),
        )
        .with_unreadable_value(
            &kp(&format!(r"{APPLICATION}\Acme Editor")),
            Some("EventMessageFile"),
        );
    let result = find_event_log(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}
