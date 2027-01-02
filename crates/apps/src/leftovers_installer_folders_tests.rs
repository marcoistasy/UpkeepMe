//! Tests for the Installer Folders leftover search in
//! `leftovers::installer_folders`, against a pretend
//! registry. No real registry key is read.

use crate::RegistryKeyPath;
use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::installer_folders::find_installer_folders;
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
const FOLDERS: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders";

fn snapshot(id: &str, install: Option<&str>) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known("Acme Editor".to_owned()));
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
    snapshot("{ONE}", Some(r"C:\Apps\Acme"))
}

fn locations(
    result: &crate::leftovers::installer_folders::InstallerFoldersSearchResult,
) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

#[test]
fn a_value_inside_the_install_folder_is_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, FOLDERS),
        Some(r"C:\Apps\Acme\data"),
        crate::RegistryValue {
            value_type: crate::RegistryValueType::Sz,
            data: crate::RegistryValueData::Text(String::new()),
        },
    );
    let result = find_installer_folders(&source, &target(), &[]);
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders\C:\Apps\Acme\data"
        ]
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryValue);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
    assert!(result.problems.is_empty());
}

#[test]
fn a_value_naming_the_install_folder_itself_is_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, FOLDERS),
        Some(r"C:\Apps\Acme"),
        crate::RegistryValue {
            value_type: crate::RegistryValueType::Sz,
            data: crate::RegistryValueData::Text(String::new()),
        },
    );
    let result = find_installer_folders(&source, &target(), &[]);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_value_in_a_sibling_with_a_similar_name_is_not_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, FOLDERS),
        Some(r"C:\Apps\Acme2\data"),
        crate::RegistryValue {
            value_type: crate::RegistryValueType::Sz,
            data: crate::RegistryValueData::Text(String::new()),
        },
    );
    let result = find_installer_folders(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_value_inside_another_app_is_penalised() {
    let other = snapshot("{TWO}", Some(r"C:\Apps\Acme\shared"));
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, FOLDERS),
        Some(r"C:\Apps\Acme\shared"),
        crate::RegistryValue {
            value_type: crate::RegistryValueType::Sz,
            data: crate::RegistryValueData::Text(String::new()),
        },
    );
    let result = find_installer_folders(&source, &target(), &[other]);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::DirectoryStillUsed,
        ]
    );
}

#[test]
fn an_unknown_install_folder_searches_nothing() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, FOLDERS),
        Some(r"C:\Apps\Acme\data"),
        crate::RegistryValue {
            value_type: crate::RegistryValueType::Sz,
            data: crate::RegistryValueData::Text(String::new()),
        },
    );
    let result = find_installer_folders(&source, &snapshot("{ONE}", None), &[]);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unreadable_folders_key_is_a_problem() {
    let source = FakeRegistrySearchSource::new().with_unreadable_key(&kp(LM, FOLDERS));
    let result = find_installer_folders(&source, &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn a_missing_folders_key_is_not_a_problem() {
    let result = find_installer_folders(&FakeRegistrySearchSource::new(), &target(), &[]);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_value_in_the_installer_folders_key_is_listed_without_a_tick_box() {
    // The `Folders` key is Windows Installer bookkeeping.
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, FOLDERS),
        Some(r"C:\Apps\Acme\data"),
        crate::RegistryValue {
            value_type: crate::RegistryValueType::Sz,
            data: crate::RegistryValueData::Text(String::new()),
        },
    );
    let result = find_installer_folders(&source, &target(), &[]);
    assert_eq!(result.leftovers.len(), 1);
    assert!(!result.leftovers[0].tickable);
}
