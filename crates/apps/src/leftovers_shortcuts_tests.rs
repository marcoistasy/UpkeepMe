//! Tests for the shortcut leftover search in
//! `leftovers::shortcuts`, against pretend file system
//! and shortcut sources. No real `.lnk` file is read.

use crate::fakes::{FakeLeftoverFileSystem, FakeShortcutSource};
use crate::leftovers::AppSnapshot;
use crate::leftovers::shortcuts::{ShortcutRoot, find_shortcuts};
use crate::{DirectoryEntry, EntryKind};
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, LeftoverKind};

const WINDOWS: Option<&str> = Some(r"C:\Windows");
const PROGRAMS: &str = r"C:\Users\Tester\AppData\Roaming\Microsoft\Windows\Start Menu\Programs";
const DESKTOP: &str = r"C:\Users\Tester\Desktop";

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn snapshot(id: &str, install: Option<&str>, uninstaller_path: Option<&str>) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known("AcmeTool".to_owned()));
    app.publisher = KnownOrUnknown::known("Globex".to_owned());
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

fn file(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: name.to_owned(),
        path: path.to_owned(),
        kind: EntryKind::File,
        system: false,
    }
}

fn dir(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        kind: EntryKind::Directory,
        ..file(name, path)
    }
}

fn link(name: &str, path: &str) -> DirectoryEntry {
    DirectoryEntry {
        kind: EntryKind::Link,
        ..file(name, path)
    }
}

fn programs_root() -> ShortcutRoot {
    ShortcutRoot {
        path: PROGRAMS.to_owned(),
        recursive: true,
    }
}

fn desktop_root() -> ShortcutRoot {
    ShortcutRoot {
        path: DESKTOP.to_owned(),
        recursive: false,
    }
}

fn target() -> AppSnapshot {
    snapshot(
        "{ONE}",
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\unins000.exe"),
    )
}

fn locations(result: &crate::leftovers::shortcuts::ShortcutSearchResult) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

#[test]
fn a_shortcut_into_the_install_folder_is_found() {
    // The shortcut's own name is rated against the app
    // name (`AcmeTool` in `snapshot`), so it is given
    // that name: a four-letter name never matches, as
    // in step 5b.
    let lnk = format!(r"{PROGRAMS}\AcmeTool.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("AcmeTool.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme\Acme.exe");
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(locations(&result), vec![lnk.as_str()]);
    let leftover = &result.leftovers[0];
    assert_eq!(leftover.kind, LeftoverKind::File);
    assert_eq!(
        leftover.reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::ProductNamePerfectMatch,
        ]
    );
    assert_eq!(leftover.raw_score(), 8);
    assert!(leftover.tickable);
}

#[test]
fn a_shortcut_at_the_uninstaller_is_found() {
    let lnk = format!(r"{PROGRAMS}\Uninstaller.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Uninstaller.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme\unins000.exe");
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert_eq!(locations(&result), vec![lnk.as_str()]);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn a_shortcut_at_the_uninstaller_outside_the_install_folder_is_found() {
    // The uninstaller is not in the install folder, so only
    // the uninstaller-file match can list this shortcut.
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Tools\Acme\unins000.exe");
    let target = snapshot(
        "{ONE}",
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Tools\Acme\unins000.exe"),
    );
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target, &[], WINDOWS);
    assert_eq!(locations(&result), vec![lnk.as_str()]);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn a_shortcut_into_a_subfolder_of_the_install_folder_is_found() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme\Sub\Acme.exe");
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_shortcut_pointing_elsewhere_is_not_listed() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Other\Acme.exe");
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_shortcut_into_a_similarly_named_folder_is_not_listed() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme2\Acme.exe");
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_shortcut_whose_target_could_not_be_read_is_not_listed() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().failing(&lnk);
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, lnk);
}

#[test]
fn a_shortcut_that_is_not_there_is_not_listed_nor_a_problem() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new();
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_shortcut_with_an_empty_target_is_not_listed() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, "");
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_shortcut_pointing_into_the_windows_folder_is_skipped() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Windows\Acme\Acme.exe");
    let target = snapshot("{ONE}", Some(r"C:\Windows\Acme"), None);
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target, &[], WINDOWS);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_recursive_root_searches_subfolders_but_a_top_only_root_does_not() {
    let nested = format!(r"{PROGRAMS}\Group\Acme.lnk");
    let nested_desktop = format!(r"{DESKTOP}\Group\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new()
        .children(PROGRAMS, vec![dir("Group", &format!(r"{PROGRAMS}\Group"))])
        .children(
            &format!(r"{PROGRAMS}\Group"),
            vec![file("Acme.lnk", &nested)],
        )
        .children(DESKTOP, vec![dir("Group", &format!(r"{DESKTOP}\Group"))])
        .children(
            &format!(r"{DESKTOP}\Group"),
            vec![file("Acme.lnk", &nested_desktop)],
        );
    let shortcuts = FakeShortcutSource::new()
        .target(&nested, r"C:\Apps\Acme\Acme.exe")
        .target(&nested_desktop, r"C:\Apps\Acme\Acme.exe");
    let result = find_shortcuts(
        &fs,
        &shortcuts,
        &[programs_root(), desktop_root()],
        &target(),
        &[],
        WINDOWS,
    );
    assert_eq!(locations(&result), vec![nested.as_str()]);
}

#[test]
fn an_unreadable_root_is_a_problem_and_the_next_root_is_still_searched() {
    let lnk = format!(r"{DESKTOP}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new()
        .unreadable(PROGRAMS)
        .children(DESKTOP, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme\Acme.exe");
    let result = find_shortcuts(
        &fs,
        &shortcuts,
        &[programs_root(), desktop_root()],
        &target(),
        &[],
        WINDOWS,
    );
    assert_eq!(locations(&result), vec![lnk.as_str()]);
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].target, PROGRAMS);
}

#[test]
fn the_same_shortcut_in_two_roots_is_listed_once() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new()
        .children(PROGRAMS, vec![file("Acme.lnk", &lnk)])
        .children(DESKTOP, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme\Acme.exe");
    let result = find_shortcuts(
        &fs,
        &shortcuts,
        &[programs_root(), desktop_root()],
        &target(),
        &[],
        WINDOWS,
    );
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_shared_install_folder_or_uninstaller_penalises_the_shortcut() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme\Acme.exe");
    let others = vec![snapshot(
        "{TWO}",
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\unins000.exe"),
    )];
    let result = find_shortcuts(
        &fs,
        &shortcuts,
        &[programs_root()],
        &target(),
        &others,
        WINDOWS,
    );
    assert_eq!(result.leftovers.len(), 1);
    assert!(
        result.leftovers[0]
            .reasons
            .contains(&ConfidenceReason::DirectoryStillUsed)
    );
}

#[test]
fn a_shortcut_in_the_windows_folder_is_listed_without_a_tick_box() {
    let root = r"C:\Windows\Start Menu\Programs";
    let lnk = format!(r"{root}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(root, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme\Acme.exe");
    let result = find_shortcuts(
        &fs,
        &shortcuts,
        &[ShortcutRoot {
            path: root.to_owned(),
            recursive: true,
        }],
        &target(),
        &[],
        WINDOWS,
    );
    assert_eq!(result.leftovers.len(), 1);
    assert!(!result.leftovers[0].tickable);
}

#[test]
fn unknown_install_folder_and_uninstaller_list_nothing() {
    let lnk = format!(r"{PROGRAMS}\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new().children(PROGRAMS, vec![file("Acme.lnk", &lnk)]);
    let shortcuts = FakeShortcutSource::new().target(&lnk, r"C:\Apps\Acme\Acme.exe");
    let target = snapshot("{ONE}", None, None);
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target, &[], WINDOWS);
    assert!(result.leftovers.is_empty());
}

#[test]
fn only_lnk_files_are_read_and_links_are_not_entered() {
    let through_link = format!(r"{PROGRAMS}\Link\Acme.lnk");
    let fs = FakeLeftoverFileSystem::new()
        .children(
            PROGRAMS,
            vec![
                file("readme.txt", &format!(r"{PROGRAMS}\readme.txt")),
                file("ACME.LNK", &format!(r"{PROGRAMS}\ACME.LNK")),
                link("Link", &format!(r"{PROGRAMS}\Link")),
            ],
        )
        .children(
            &format!(r"{PROGRAMS}\Link"),
            vec![file("Acme.lnk", &through_link)],
        );
    let shortcuts = FakeShortcutSource::new()
        .target(&format!(r"{PROGRAMS}\ACME.LNK"), r"C:\Apps\Acme\Acme.exe")
        .target(&through_link, r"C:\Apps\Acme\Acme.exe");
    let result = find_shortcuts(&fs, &shortcuts, &[programs_root()], &target(), &[], WINDOWS);
    assert_eq!(
        locations(&result),
        vec![format!(r"{PROGRAMS}\ACME.LNK").as_str()]
    );
}
