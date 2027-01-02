//! Tests for the uninstaller-key leftover search in
//! `leftovers::uninstaller_keys`, against a pretend
//! registry. No real registry key is read.

use crate::RegistryKeyPath;
use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::uninstaller_keys::find_uninstaller_keys;
use upkeepme_core::app::{
    App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, UninstallerType,
};
use upkeepme_core::leftovers::{ConfidenceReason, LeftoverKind};

fn key(hive: RegistryHive, view: RegistryView, subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive,
        view,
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

fn snapshot(kind: UninstallerType, keys: Vec<RegistryKeyRef>) -> AppSnapshot {
    let first = keys.first().cloned().unwrap_or_else(|| {
        key(
            LM,
            RegistryView::View64,
            "{11111111-2222-3333-4444-555555555555}",
        )
    });
    let mut app = App::from_registry_key(
        first.clone(),
        KnownOrUnknown::known("Acme Editor".to_owned()),
    );
    app.uninstaller_type = kind;
    AppSnapshot {
        app,
        registry_keys: keys,
        package_names: Vec::new(),
        install_folder: KnownOrUnknown::unknown("not read"),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: KnownOrUnknown::unknown("not read"),
    }
}

fn locations(result: &crate::leftovers::uninstaller_keys::UninstallerKeySearchResult) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

#[test]
fn a_still_existing_uninstall_key_is_listed() {
    let target_key = key(
        LM,
        RegistryView::View64,
        "{11111111-2222-3333-4444-555555555555}",
    );
    let source = FakeRegistrySearchSource::new().with_key(&kp(
        LM,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{11111111-2222-3333-4444-555555555555}",
    ));
    let result = find_uninstaller_keys(
        &source,
        &snapshot(UninstallerType::Unknown, vec![target_key]),
        None,
    );
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{11111111-2222-3333-4444-555555555555}"
        ]
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryKey);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::IsUninstallerRegistryKey]
    );
    assert!(result.leftovers[0].tickable);
    assert!(result.problems.is_empty());
}

#[test]
fn a_gone_uninstall_key_is_not_listed() {
    let target_key = key(
        LM,
        RegistryView::View64,
        "{11111111-2222-3333-4444-555555555555}",
    );
    let result = find_uninstaller_keys(
        &FakeRegistrySearchSource::new(),
        &snapshot(UninstallerType::Unknown, vec![target_key]),
        None,
    );
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unreadable_uninstall_key_is_a_problem_not_gone() {
    let target_key = key(
        LM,
        RegistryView::View64,
        "{11111111-2222-3333-4444-555555555555}",
    );
    let source = FakeRegistrySearchSource::new().with_unreadable_key(&kp(
        LM,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{11111111-2222-3333-4444-555555555555}",
    ));
    let result = find_uninstaller_keys(
        &source,
        &snapshot(UninstallerType::Unknown, vec![target_key]),
        None,
    );
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn an_msiexec_bundle_key_matches_the_reversed_product_key() {
    // BCU's ConvertBetweenUpgradeAndProductCode reverses each
    // chunk of the N form by pattern 8,4,4,2,2,2,2,2,2,2,2.
    let target_key = key(
        LM,
        RegistryView::View64,
        "{12345678-1234-1234-1234-123456789ABC}",
    );
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(LM, r"SOFTWARE\Classes\Installer\Products"),
        vec![
            "8765432143214321214321436587A9CB",
            "DEADBEEFDEADBEEFDEADBEEFDEADBEEF",
        ],
    );
    let result = find_uninstaller_keys(
        &source,
        &snapshot(UninstallerType::Msiexec, vec![target_key]),
        None,
    );
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes\Installer\Products\8765432143214321214321436587A9CB"
        ]
    );
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
    // Classes\Installer belongs to Windows Installer.
    assert!(!result.leftovers[0].tickable);
}

#[test]
fn a_non_msiexec_app_gets_no_bundle_key_search() {
    let target_key = key(
        LM,
        RegistryView::View64,
        "{12345678-1234-1234-1234-123456789ABC}",
    );
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(LM, r"SOFTWARE\Classes\Installer\Products"),
        vec!["8765432143214321214321436587A9CB"],
    );
    let result = find_uninstaller_keys(
        &source,
        &snapshot(UninstallerType::InnoSetup, vec![target_key]),
        None,
    );
    assert!(result.leftovers.is_empty());
}

#[test]
fn the_bundle_key_can_come_from_the_uninstall_command() {
    let target_key = key(LM, RegistryView::View64, "AcmeEditor");
    let mut target = snapshot(UninstallerType::Msiexec, vec![target_key]);
    target.app.uninstall_command =
        KnownOrUnknown::known(r#"MsiExec.exe /X{12345678-1234-1234-1234-123456789ABC}"#.to_owned());
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(LM, r"SOFTWARE\Classes\Installer\Patches"),
        vec!["8765432143214321214321436587a9cb"],
    );
    let result = find_uninstaller_keys(&source, &target, None);
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes\Installer\Patches\8765432143214321214321436587a9cb"
        ]
    );
}

#[test]
fn user_data_paths_are_searched_only_with_a_long_sid() {
    let target_key = key(
        LM,
        RegistryView::View64,
        "{12345678-1234-1234-1234-123456789ABC}",
    );
    let sid = "S-1-5-21-100-200-300-1001";
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(
            LM,
            r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-21-100-200-300-1001\Components",
        ),
        vec!["8765432143214321214321436587A9CB"],
    );
    let result = find_uninstaller_keys(
        &source,
        &snapshot(UninstallerType::Msiexec, vec![target_key.clone()]),
        Some(sid),
    );
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-21-100-200-300-1001\Components\8765432143214321214321436587A9CB"
        ]
    );
    assert!(!result.leftovers[0].tickable);

    // A short SID is skipped, as BCU skips it.
    let result = find_uninstaller_keys(
        &source,
        &snapshot(UninstallerType::Msiexec, vec![target_key]),
        Some("S-1-5"),
    );
    assert!(result.leftovers.is_empty());
}

#[test]
fn an_unreadable_installer_parent_is_a_problem_not_empty() {
    let target_key = key(
        LM,
        RegistryView::View64,
        "{12345678-1234-1234-1234-123456789ABC}",
    );
    let source = FakeRegistrySearchSource::new()
        .with_unreadable_key(&kp(LM, r"SOFTWARE\Classes\Installer\Products"));
    let result = find_uninstaller_keys(
        &source,
        &snapshot(UninstallerType::Msiexec, vec![target_key]),
        None,
    );
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}
