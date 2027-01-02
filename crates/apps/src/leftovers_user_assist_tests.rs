//! Tests for the UserAssist leftover search in
//! `leftovers::user_assist`, against a pretend registry.
//! No real registry key is read.

use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::user_assist::{USER_ASSIST_GUIDS, find_user_assist};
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

const CU: RegistryHive = RegistryHive::CurrentUser;
const COUNT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\UserAssist";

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

fn count_key(guid: &str) -> RegistryKeyPath {
    kp(CU, &format!(r"{COUNT}\{guid}\Count"))
}

fn rot13(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            'a'..='z' => (b'a' + ((ch as u8 - b'a' + 13) % 26)) as char,
            'A'..='Z' => (b'A' + ((ch as u8 - b'A' + 13) % 26)) as char,
            _ => ch,
        })
        .collect()
}

#[test]
fn the_guid_list_keeps_bcu_spelling_including_its_typos() {
    assert_eq!(
        USER_ASSIST_GUIDS,
        [
            "{75048700-EF1F-11D0-9888-006097DEACF9}",
            "{5E6AB780-7743-11CF-A12B-00AA004AE837",
            "{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}",
            "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}}",
        ]
    );
}

#[test]
fn a_rot13_value_name_inside_the_install_folder_is_listed() {
    let guid = "{75048700-EF1F-11D0-9888-006097DEACF9}";
    let source = FakeRegistrySearchSource::new().with_value(
        &count_key(guid),
        Some(&rot13(r"C:\Apps\Acme\acme.exe")),
        dummy_value(),
    );
    let result = find_user_assist(&source, &snapshot(Some(r"C:\Apps\Acme")), &[]);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryValue);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
    assert!(
        result.leftovers[0]
            .location
            .ends_with(&format!(r"\Count\{}", rot13(r"C:\Apps\Acme\acme.exe")))
    );
}

#[test]
fn a_guid_prefixed_value_resolves_through_the_known_folder_map() {
    let guid = "{75048700-EF1F-11D0-9888-006097DEACF9}";
    let decoded = format!(r"{guid}\acme.exe");
    let source = FakeRegistrySearchSource::new().with_value(
        &count_key(guid),
        Some(&rot13(&decoded)),
        dummy_value(),
    );
    let result = find_user_assist(
        &source,
        &snapshot(Some(r"C:\Apps\Acme")),
        &[(guid, r"C:\Apps\Acme")],
    );
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_guid_prefixed_value_without_a_known_folder_does_not_match() {
    let guid = "{75048700-EF1F-11D0-9888-006097DEACF9}";
    let decoded = format!(r"{guid}\acme.exe");
    let source = FakeRegistrySearchSource::new().with_value(
        &count_key(guid),
        Some(&rot13(&decoded)),
        dummy_value(),
    );
    let result = find_user_assist(&source, &snapshot(Some(r"C:\Apps\Acme")), &[]);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_value_in_a_similar_named_folder_is_not_listed() {
    let guid = "{75048700-EF1F-11D0-9888-006097DEACF9}";
    let source = FakeRegistrySearchSource::new().with_value(
        &count_key(guid),
        Some(&rot13(r"C:\Apps\Acme2\acme.exe")),
        dummy_value(),
    );
    let result = find_user_assist(&source, &snapshot(Some(r"C:\Apps\Acme")), &[]);
    assert!(result.leftovers.is_empty());
}

#[test]
fn an_unknown_install_folder_searches_nothing() {
    let guid = "{75048700-EF1F-11D0-9888-006097DEACF9}";
    let source = FakeRegistrySearchSource::new().with_value(
        &count_key(guid),
        Some(&rot13(r"C:\Apps\Acme\acme.exe")),
        dummy_value(),
    );
    let result = find_user_assist(&source, &snapshot(None), &[]);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unreadable_count_key_is_a_problem_and_the_others_still_run() {
    let good = "{75048700-EF1F-11D0-9888-006097DEACF9}";
    let bad = "{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}";
    let source = FakeRegistrySearchSource::new()
        .with_unreadable_key(&count_key(bad))
        .with_value(
            &count_key(good),
            Some(&rot13(r"C:\Apps\Acme\acme.exe")),
            dummy_value(),
        );
    let result = find_user_assist(&source, &snapshot(Some(r"C:\Apps\Acme")), &[]);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(result.problems.len(), 1);
}
