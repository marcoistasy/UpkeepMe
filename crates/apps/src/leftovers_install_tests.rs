//! Tests for the install-folder and uninstaller
//! leftover searches in `leftovers::install`, against a
//! pretend file system. The target and the other apps are
//! the facts step 5d kept, as `AppSnapshot`s; no real
//! folder is read.

use crate::fakes::FakeLeftoverFileSystem;
use crate::leftovers::AppSnapshot;
use crate::leftovers::install::{
    find_install_location, find_specific_uninstaller, find_uninstaller_location,
};
use crate::{DirectoryEntry, EntryKind};
use upkeepme_core::app::{
    App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, UninstallerType,
};
use upkeepme_core::leftovers::{ConfidenceReason, LeftoverKind};

const PF: &[&str] = &[r"C:\Program Files", r"C:\Program Files (x86)"];
const WINDOWS: Option<&str> = Some(r"C:\Windows");
const GUID: &str = "{11111111-2222-3333-4444-555555555555}";

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn snapshot(
    id: &str,
    install: Option<&str>,
    uninstaller_path: Option<&str>,
    kind: UninstallerType,
) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known("Acme".to_owned()));
    app.uninstaller_type = kind;
    AppSnapshot {
        app,
        registry_keys: vec![key(id)],
        package_names: Vec::new(),
        install_folder: install
            .map(|folder| KnownOrUnknown::known(folder.to_owned()))
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
        uninstaller_path: uninstaller_path
            .map(|path| KnownOrUnknown::known(path.to_owned()))
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
        executables: KnownOrUnknown::unknown("not read"),
    }
}

fn other(id: &str, install: &str) -> AppSnapshot {
    snapshot(id, Some(install), None, UninstallerType::Unknown)
}

fn pf() -> Vec<String> {
    PF.iter().map(|root| root.to_string()).collect()
}

fn file(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_owned(),
        path: path.to_owned(),
        kind: EntryKind::File,
        system: false,
    }
}

fn system_file(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        system: true,
        ..file(name, path)
    }
}

fn locations(result: &crate::leftovers::install::InstallSearchResult) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

// --- InstallLocationScanner ---------------------------------------------

#[test]
fn install_folder_that_stayed_is_found() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme", EntryKind::Directory);
    let target = snapshot(
        "{ONE}",
        Some(r"C:\Apps\Acme"),
        None,
        UninstallerType::Unknown,
    );
    let result = find_install_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.leftovers.len(), 1);
    let leftover = &result.leftovers[0];
    assert_eq!(leftover.kind, LeftoverKind::Folder);
    assert_eq!(leftover.location, r"C:\Apps\Acme");
    assert_eq!(leftover.app_id, target.app.id);
    assert_eq!(leftover.reasons, vec![ConfidenceReason::ExplicitConnection]);
    assert_eq!(leftover.raw_score(), 4);
}

#[test]
fn a_store_app_install_folder_gets_the_store_penalty() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme", EntryKind::Directory);
    let target = snapshot(
        "{ONE}",
        Some(r"C:\Apps\Acme"),
        None,
        UninstallerType::StoreApp,
    );
    let result = find_install_location(&fs, &target, &[], &pf(), WINDOWS);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::IsStoreApp
        ]
    );
    assert_eq!(result.leftovers[0].raw_score(), -6);
}

#[test]
fn install_folder_still_used_by_another_app_is_penalised_not_hidden() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme", EntryKind::Directory);
    let target = snapshot(
        "{ONE}",
        Some(r"C:\Apps\Acme"),
        None,
        UninstallerType::Unknown,
    );
    let others = vec![other("{TWO}", r"C:\Apps\Acme\Sub")];
    let result = find_install_location(&fs, &target, &others, &pf(), WINDOWS);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::DirectoryStillUsed
        ]
    );
    assert_eq!(result.leftovers[0].raw_score(), -3);
}

#[test]
fn a_similarly_named_folder_is_not_still_used() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme", EntryKind::Directory);
    let target = snapshot(
        "{ONE}",
        Some(r"C:\Apps\Acme"),
        None,
        UninstallerType::Unknown,
    );
    let others = vec![other("{TWO}", r"C:\Apps\Acme2")];
    let result = find_install_location(&fs, &target, &others, &pf(), WINDOWS);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn install_folder_that_is_not_there_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new();
    let target = snapshot(
        "{ONE}",
        Some(r"C:\Apps\Acme"),
        None,
        UninstallerType::Unknown,
    );
    let result = find_install_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn install_folder_that_could_not_be_read_is_a_problem() {
    let fs = FakeLeftoverFileSystem::new().unreadable(r"C:\Apps\Acme");
    let target = snapshot(
        "{ONE}",
        Some(r"C:\Apps\Acme"),
        None,
        UninstallerType::Unknown,
    );
    let result = find_install_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, r"C:\Apps\Acme");
}

#[test]
fn install_folder_is_never_a_drive_root_a_program_files_root_or_shared() {
    for folder in [
        r"C:\",
        r"C:\Program Files",
        r"C:\Program Files\Common Files\Acme",
        r"C:\Windows\Acme",
    ] {
        let fs = FakeLeftoverFileSystem::new().entry(folder, EntryKind::Directory);
        let target = snapshot("{ONE}", Some(folder), None, UninstallerType::Unknown);
        let result = find_install_location(&fs, &target, &[], &pf(), WINDOWS);
        assert!(
            result.leftovers.is_empty(),
            "install folder {folder} was listed"
        );
    }
}

#[test]
fn unknown_install_folder_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new();
    let target = snapshot("{ONE}", None, None, UninstallerType::Unknown);
    let result = find_install_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
}

// --- UninstallerLocationScanner ----------------------------------------

#[test]
fn uninstaller_folder_under_program_files_is_found() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Program Files\Acme", EntryKind::Directory);
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Program Files\Acme\unins000.exe"),
        UninstallerType::InnoSetup,
    );
    let result = find_uninstaller_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(locations(&result), vec![r"C:\Program Files\Acme"]);
    assert_eq!(result.leftovers[0].kind, LeftoverKind::Folder);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn uninstaller_folder_still_used_by_another_app_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Program Files\Acme", EntryKind::Directory);
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Program Files\Acme\unins000.exe"),
        UninstallerType::InnoSetup,
    );
    let others = vec![other("{TWO}", r"C:\Program Files\Acme\Sub")];
    let result = find_uninstaller_location(&fs, &target, &others, &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
}

#[test]
fn uninstaller_folder_that_is_not_there_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new();
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Program Files\Acme\unins000.exe"),
        UninstallerType::InnoSetup,
    );
    let result = find_uninstaller_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn uninstaller_folder_outside_program_files_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme", EntryKind::Directory);
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\un.exe"),
        UninstallerType::Unknown,
    );
    let result = find_uninstaller_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
}

#[test]
fn msiexec_files_named_for_the_bundle_key_are_found() {
    let mut target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\app.msi"),
        UninstallerType::Msiexec,
    );
    target.registry_keys = vec![key(GUID)];
    // Outside Program Files, so the first branch does not
    // fire and the Msiexec name search runs.
    let fs = FakeLeftoverFileSystem::new().children(
        r"C:\Apps\Acme",
        vec![
            file(
                "11111111-2222-3333-4444-555555555555_patch.msi",
                r"C:\Apps\Acme\11111111-2222-3333-4444-555555555555_patch.msi",
            ),
            file("other.msi", r"C:\Apps\Acme\other.msi"),
            file("msiexec.exe", r"C:\Apps\Acme\msiexec.exe"),
        ],
    );
    let result = find_uninstaller_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(
        locations(&result),
        vec![r"C:\Apps\Acme\11111111-2222-3333-4444-555555555555_patch.msi"]
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::File);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn msiexec_key_can_come_from_the_uninstall_command() {
    let mut target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\app.msi"),
        UninstallerType::Msiexec,
    );
    target.app.uninstall_command = KnownOrUnknown::known(format!(r"MsiExec.exe /X{GUID}"));
    let fs = FakeLeftoverFileSystem::new().children(
        r"C:\Apps\Acme",
        vec![file(
            "11111111-2222-3333-4444-555555555555.msi",
            r"C:\Apps\Acme\11111111-2222-3333-4444-555555555555.msi",
        )],
    );
    let result = find_uninstaller_location(&fs, &target, &[], &pf(), WINDOWS);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn msiexec_branch_never_lists_windows_installer() {
    let mut target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Windows\Installer\app.msi"),
        UninstallerType::Msiexec,
    );
    target.registry_keys = vec![key(GUID)];
    let fs = FakeLeftoverFileSystem::new().children(
        r"C:\Windows\Installer",
        vec![file(
            "11111111-2222-3333-4444-555555555555.msi",
            r"C:\Windows\Installer\11111111-2222-3333-4444-555555555555.msi",
        )],
    );
    let result = find_uninstaller_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
}

#[test]
fn msiexec_branch_read_that_could_not_be_done_is_a_problem() {
    let mut target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\app.msi"),
        UninstallerType::Msiexec,
    );
    target.registry_keys = vec![key(GUID)];
    let fs = FakeLeftoverFileSystem::new().unreadable(r"C:\Apps\Acme");
    let result = find_uninstaller_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

// --- SpecificUninstallerKindScanner ------------------------------------

#[test]
fn inno_and_nsis_uninstallers_are_found_as_files() {
    for kind in [UninstallerType::InnoSetup, UninstallerType::Nsis] {
        let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme\unins000.exe", EntryKind::File);
        let target = snapshot("{ONE}", None, Some(r"C:\Apps\Acme\unins000.exe"), kind);
        let result = find_specific_uninstaller(&fs, &target, &[], WINDOWS);
        assert_eq!(result.leftovers.len(), 1, "{kind:?}");
        assert_eq!(result.leftovers[0].kind, LeftoverKind::File);
        assert_eq!(
            result.leftovers[0].reasons,
            vec![ConfidenceReason::ExplicitConnection]
        );
    }
}

#[test]
fn installshield_uninstaller_is_found_as_its_folder() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme\uninstall.exe", EntryKind::File);
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\uninstall.exe"),
        UninstallerType::InstallShield,
    );
    let result = find_specific_uninstaller(&fs, &target, &[], WINDOWS);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(result.leftovers[0].kind, LeftoverKind::Folder);
    assert_eq!(result.leftovers[0].location, r"C:\Apps\Acme");
}

#[test]
fn specific_uninstaller_still_used_by_another_app_is_penalised() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme\unins000.exe", EntryKind::File);
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\unins000.exe"),
        UninstallerType::InnoSetup,
    );
    let others = vec![other("{TWO}", r"C:\Apps\Acme")];
    let result = find_specific_uninstaller(&fs, &target, &others, WINDOWS);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::DirectoryStillUsed
        ]
    );
}

#[test]
fn specific_uninstaller_that_is_not_there_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new();
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\unins000.exe"),
        UninstallerType::InnoSetup,
    );
    let result = find_specific_uninstaller(&fs, &target, &[], WINDOWS);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn specific_uninstaller_that_could_not_be_read_is_a_problem() {
    let fs = FakeLeftoverFileSystem::new().unreadable(r"C:\Apps\Acme\unins000.exe");
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\unins000.exe"),
        UninstallerType::InnoSetup,
    );
    let result = find_specific_uninstaller(&fs, &target, &[], WINDOWS);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn windows_own_msiexec_is_never_listed_but_an_msi_uninstaller_is() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(r"C:\Windows\System32\msiexec.exe", EntryKind::File)
        .entry(r"C:\Apps\Acme\setup.msi", EntryKind::File);
    let windows = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Windows\System32\msiexec.exe"),
        UninstallerType::Msiexec,
    );
    assert!(
        find_specific_uninstaller(&fs, &windows, &[], WINDOWS)
            .leftovers
            .is_empty()
    );
    let own = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\setup.msi"),
        UninstallerType::Msiexec,
    );
    assert_eq!(
        find_specific_uninstaller(&fs, &own, &[], WINDOWS)
            .leftovers
            .len(),
        1
    );
}

#[test]
fn msiexec_uninstaller_with_the_system_attribute_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(r"C:\Apps\Acme\setup.msi", EntryKind::File)
        .children(
            r"C:\Apps\Acme",
            vec![system_file("setup.msi", r"C:\Apps\Acme\setup.msi")],
        );
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\setup.msi"),
        UninstallerType::Msiexec,
    );
    assert!(
        find_specific_uninstaller(&fs, &target, &[], WINDOWS)
            .leftovers
            .is_empty()
    );
}

#[test]
fn specific_uninstaller_in_windows_installer_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Windows\Installer\un.exe", EntryKind::File);
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Windows\Installer\un.exe"),
        UninstallerType::InstallShield,
    );
    assert!(
        find_specific_uninstaller(&fs, &target, &[], WINDOWS)
            .leftovers
            .is_empty()
    );
}

#[test]
fn specific_uninstaller_in_windows_installer_is_not_listed_for_every_kind() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Windows\Installer\un.exe", EntryKind::File);
    for kind in [
        UninstallerType::InnoSetup,
        UninstallerType::Nsis,
        UninstallerType::Msiexec,
    ] {
        let target = snapshot("{ONE}", None, Some(r"C:\Windows\Installer\un.exe"), kind);
        assert!(
            find_specific_uninstaller(&fs, &target, &[], WINDOWS)
                .leftovers
                .is_empty(),
            "{kind:?}"
        );
    }
}

#[test]
fn specific_uninstaller_in_a_shared_folder_is_not_listed() {
    let path = r"C:\Program Files\Common Files\Acme\un.exe";
    let fs = FakeLeftoverFileSystem::new().entry(path, EntryKind::File);
    for kind in [
        UninstallerType::InnoSetup,
        UninstallerType::Nsis,
        UninstallerType::Msiexec,
        UninstallerType::InstallShield,
    ] {
        let target = snapshot("{ONE}", None, Some(path), kind);
        assert!(
            find_specific_uninstaller(&fs, &target, &[], WINDOWS)
                .leftovers
                .is_empty(),
            "{kind:?}"
        );
    }
}

#[test]
fn installshield_uninstaller_at_a_drive_root_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\un.exe", EntryKind::File);
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\un.exe"),
        UninstallerType::InstallShield,
    );
    assert!(
        find_specific_uninstaller(&fs, &target, &[], WINDOWS)
            .leftovers
            .is_empty()
    );
}

#[test]
fn uninstaller_folder_in_a_shared_folder_is_not_listed() {
    let fs = FakeLeftoverFileSystem::new()
        .entry(r"C:\Program Files\Common Files\Acme", EntryKind::Directory);
    let target = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Program Files\Common Files\Acme\unins000.exe"),
        UninstallerType::InnoSetup,
    );
    let result = find_uninstaller_location(&fs, &target, &[], &pf(), WINDOWS);
    assert!(result.leftovers.is_empty());
}

#[test]
fn unknown_kind_and_unknown_uninstaller_path_list_nothing() {
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Apps\Acme\un.exe", EntryKind::File);
    let unknown_kind = snapshot(
        "{ONE}",
        None,
        Some(r"C:\Apps\Acme\un.exe"),
        UninstallerType::Unknown,
    );
    assert!(
        find_specific_uninstaller(&fs, &unknown_kind, &[], WINDOWS)
            .leftovers
            .is_empty()
    );
    let unknown_path = snapshot("{ONE}", None, None, UninstallerType::InnoSetup);
    assert!(
        find_specific_uninstaller(&fs, &unknown_path, &[], WINDOWS)
            .leftovers
            .is_empty()
    );
}
