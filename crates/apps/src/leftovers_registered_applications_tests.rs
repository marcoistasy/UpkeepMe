//! Tests for the RegisteredApplications leftover search
//! in `leftovers::registered_applications`, against a
//! pretend registry. No real registry key is read.

use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::registered_applications::find_registered_applications;
use crate::{RegistryKeyPath, RegistryValue, RegistryValueData, RegistryValueType};
use upkeepme_core::app::{
    App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, UninstallerType,
};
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

fn snapshot(kind: UninstallerType, rating_id: Option<&str>) -> AppSnapshot {
    let mut app = App::from_registry_key(
        key("{ONE}"),
        KnownOrUnknown::known("Acme Editor".to_owned()),
    );
    app.uninstaller_type = kind;
    app.rating_id = rating_id.map(str::to_owned);
    AppSnapshot {
        app,
        registry_keys: vec![key("{ONE}")],
        package_names: Vec::new(),
        install_folder: KnownOrUnknown::unknown("not read"),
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

fn locations(
    result: &crate::leftovers::registered_applications::RegisteredApplicationsSearchResult,
) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

fn store_source() -> FakeRegistrySearchSource {
    // A Store entry: a 36-character value name starting
    // with "App", pointing at a Packages path (the
    // `Packages` part is at index 9, past BCU's index 8).
    FakeRegistrySearchSource::new().with_value(
        &kp(CU, r"Software\RegisteredApplications"),
        Some("App12345678-1234-1234-12345678901234"),
        text(r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages\Acme.Editor\1.0\Capabilities"),
    )
}

#[test]
fn a_store_app_matching_by_rating_id_lists_the_value_and_the_app_key() {
    let result = find_registered_applications(
        &store_source(),
        &snapshot(UninstallerType::StoreApp, Some("Acme.Editor")),
    );
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_CURRENT_USER\Software\RegisteredApplications\App12345678-1234-1234-12345678901234",
            r"HKEY_CURRENT_USER\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages\Acme.Editor",
        ]
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryValue);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
    assert_eq!(
        result.leftovers[1].reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::IsStoreApp
        ]
    );
}

#[test]
fn a_store_app_without_a_rating_id_is_a_problem() {
    let result =
        find_registered_applications(&store_source(), &snapshot(UninstallerType::StoreApp, None));
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn a_store_app_with_a_different_rating_id_finds_nothing() {
    let result = find_registered_applications(
        &store_source(),
        &snapshot(UninstallerType::StoreApp, Some("Other.Editor")),
    );
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_non_store_app_matching_by_name_lists_the_value_capabilities_and_owner() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, r"Software\RegisteredApplications"),
        Some("Acme Editor"),
        text(r"Software\Acme\Editor\Capabilities"),
    );
    let result = find_registered_applications(&source, &snapshot(UninstallerType::InnoSetup, None));
    // The value, the Capabilities key, and the owner key:
    // "Editor" is part of the app name, so it rates too.
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\Software\RegisteredApplications\Acme Editor",
            r"HKEY_LOCAL_MACHINE\Software\Acme\Editor\Capabilities",
            r"HKEY_LOCAL_MACHINE\Software\Acme\Editor",
        ]
    );
    // GenerateConfidence at level 0: perfect match, plus
    // the unnamed depth score of 2.
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
    assert_eq!(result.leftovers[0].unnamed_score, 2);
}

#[test]
fn a_non_store_app_whose_owner_does_not_match_lists_only_value_and_capabilities() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, r"Software\RegisteredApplications"),
        Some("Acme Editor"),
        text(r"Software\Acme\Widgets\Capabilities"),
    );
    let result = find_registered_applications(&source, &snapshot(UninstallerType::InnoSetup, None));
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\Software\RegisteredApplications\Acme Editor",
            r"HKEY_LOCAL_MACHINE\Software\Acme\Widgets\Capabilities",
        ]
    );
}

#[test]
fn a_non_store_app_with_no_name_match_finds_nothing() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, r"Software\RegisteredApplications"),
        Some("Unrelated Thing"),
        text(r"Software\Unrelated\Thing\Capabilities"),
    );
    let result = find_registered_applications(&source, &snapshot(UninstallerType::InnoSetup, None));
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_non_store_entry_pointing_at_packages_is_skipped() {
    // Value names of 36 characters starting with "App"
    // are Store entries, even for a non-Store target.
    let result =
        find_registered_applications(&store_source(), &snapshot(UninstallerType::InnoSetup, None));
    assert!(result.leftovers.is_empty());
}

#[test]
fn an_unreadable_registered_applications_key_is_a_problem() {
    let source = FakeRegistrySearchSource::new()
        .with_unreadable_key(&kp(CU, r"Software\RegisteredApplications"));
    let result = find_registered_applications(&source, &snapshot(UninstallerType::InnoSetup, None));
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn a_non_text_value_is_skipped() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(LM, r"Software\RegisteredApplications"),
        Some("Acme Editor"),
        RegistryValue {
            value_type: RegistryValueType::Dword,
            data: RegistryValueData::Number(1),
        },
    );
    let result = find_registered_applications(&source, &snapshot(UninstallerType::InnoSetup, None));
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}
