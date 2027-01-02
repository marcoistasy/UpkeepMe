//! Tests for the leftover-search fakes in `fakes.rs`:
//! each answers found, not there or could not be read
//! from what the test put in, and a failure for one entry
//! does not hide the others.

use crate::fakes::{FakeLeftoverFileSystem, FakeRegistrySearchSource, FakeShortcutSource};
use crate::{
    DirectoryEntry, EntryKind, LeftoverFileSystem, ReadOutcome, RegistryKeyPath,
    RegistrySearchSource, RegistryValue, RegistryValueData, RegistryValueType, ShortcutSource,
};
use upkeepme_core::app::{RegistryHive, RegistryView};

fn key(subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive: RegistryHive::CurrentUser,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

#[test]
fn the_fake_file_system_answers_found_not_there_and_unreadable() {
    let fake = FakeLeftoverFileSystem::new()
        .entry(r"C:\Apps\Acme", EntryKind::Directory)
        .entry(r"C:\Apps\Acme\Acme.exe", EntryKind::File)
        .unreadable(r"C:\Locked");
    assert_eq!(
        fake.entry_kind(r"C:\Apps\Acme"),
        ReadOutcome::found(EntryKind::Directory)
    );
    assert_eq!(fake.entry_kind(r"C:\Missing"), ReadOutcome::not_there());
    assert!(matches!(
        fake.entry_kind(r"C:\Locked"),
        ReadOutcome::Unreadable { .. }
    ));
    assert_eq!(fake.list_folder(r"C:\Missing"), ReadOutcome::not_there());
    assert!(matches!(
        fake.list_folder(r"C:\Locked"),
        ReadOutcome::Unreadable { .. }
    ));
}

#[test]
fn the_fake_file_system_lists_only_what_the_test_put_in() {
    let fake = FakeLeftoverFileSystem::new().children(
        r"C:\Apps\Acme",
        vec![
            DirectoryEntry {
                name: "Acme.exe".to_owned(),
                path: r"C:\Apps\Acme\Acme.exe".to_owned(),
                kind: EntryKind::File,
                system: false,
            },
            DirectoryEntry {
                name: "Sub".to_owned(),
                path: r"C:\Apps\Acme\Sub".to_owned(),
                kind: EntryKind::Directory,
                system: false,
            },
        ],
    );
    assert_eq!(
        fake.list_folder(r"C:\Apps\Acme"),
        ReadOutcome::found(vec![
            DirectoryEntry {
                name: "Acme.exe".to_owned(),
                path: r"C:\Apps\Acme\Acme.exe".to_owned(),
                kind: EntryKind::File,
                system: false,
            },
            DirectoryEntry {
                name: "Sub".to_owned(),
                path: r"C:\Apps\Acme\Sub".to_owned(),
                kind: EntryKind::Directory,
                system: false,
            },
        ])
    );
}

#[test]
fn the_fake_shortcut_source_resolves_only_what_the_test_put_in() {
    let fake = FakeShortcutSource::new()
        .target(r"C:\Links\Acme.lnk", r"C:\Apps\Acme\Acme.exe")
        .failing(r"C:\Links\Broken.lnk");
    assert_eq!(
        fake.resolve(r"C:\Links\Acme.lnk"),
        ReadOutcome::found(r"C:\Apps\Acme\Acme.exe".to_owned())
    );
    assert_eq!(fake.resolve(r"C:\Links\No.lnk"), ReadOutcome::not_there());
    assert!(matches!(
        fake.resolve(r"C:\Links\Broken.lnk"),
        ReadOutcome::Unreadable { .. }
    ));
}

#[test]
fn the_fake_registry_reads_keys_subkeys_and_values() {
    let root = key(r"Software\Acme");
    let fake = FakeRegistrySearchSource::new()
        .with_key(&root)
        .with_subkeys(&root, vec!["Child", "Other"])
        .with_value(
            &root,
            Some("DisplayName"),
            RegistryValue {
                value_type: RegistryValueType::Sz,
                data: RegistryValueData::Text("Acme".to_owned()),
            },
        )
        .with_value(
            &root,
            None,
            RegistryValue {
                value_type: RegistryValueType::Sz,
                data: RegistryValueData::Text("the default".to_owned()),
            },
        );
    assert_eq!(fake.key_exists(&root), ReadOutcome::found(()));
    assert_eq!(
        fake.subkeys(&root),
        ReadOutcome::found(vec!["Child".to_owned(), "Other".to_owned()])
    );
    assert_eq!(
        fake.value_names(&root),
        ReadOutcome::found(vec!["".to_owned(), "DisplayName".to_owned()])
    );
    assert_eq!(
        fake.read_value(&root, Some("DisplayName")),
        ReadOutcome::found(RegistryValue {
            value_type: RegistryValueType::Sz,
            data: RegistryValueData::Text("Acme".to_owned()),
        })
    );
    assert_eq!(
        fake.read_value(&root, None),
        ReadOutcome::found(RegistryValue {
            value_type: RegistryValueType::Sz,
            data: RegistryValueData::Text("the default".to_owned()),
        })
    );
    // A known key with no such value is not there, and a
    // key the test never made is not there either.
    assert_eq!(
        fake.read_value(&root, Some("Absent")),
        ReadOutcome::not_there()
    );
    assert_eq!(
        fake.key_exists(&key(r"Software\Nope")),
        ReadOutcome::not_there()
    );
    assert_eq!(
        fake.subkeys(&key(r"Software\Nope")),
        ReadOutcome::not_there()
    );
    assert_eq!(
        fake.read_value(&key(r"Software\Nope"), Some("DisplayName")),
        ReadOutcome::not_there()
    );
}

#[test]
fn a_fake_registry_failure_for_one_key_does_not_hide_the_others() {
    let good = key(r"Software\Good");
    let bad = key(r"Software\Bad");
    let fake = FakeRegistrySearchSource::new()
        .with_key(&good)
        .with_key(&bad)
        .with_unreadable_key(&bad)
        .with_value(
            &good,
            Some("DisplayName"),
            RegistryValue {
                value_type: RegistryValueType::Sz,
                data: RegistryValueData::Text("Good".to_owned()),
            },
        );
    assert!(matches!(
        fake.key_exists(&bad),
        ReadOutcome::Unreadable { .. }
    ));
    assert!(matches!(fake.subkeys(&bad), ReadOutcome::Unreadable { .. }));
    assert!(matches!(
        fake.read_value(&bad, Some("DisplayName")),
        ReadOutcome::Unreadable { .. }
    ));
    assert_eq!(fake.key_exists(&good), ReadOutcome::found(()));
    assert_eq!(
        fake.read_value(&good, Some("DisplayName")),
        ReadOutcome::found(RegistryValue {
            value_type: RegistryValueType::Sz,
            data: RegistryValueData::Text("Good".to_owned()),
        })
    );
}

#[test]
fn a_fake_registry_failure_for_one_value_keeps_the_other_values() {
    let root = key(r"Software\Acme");
    let fake = FakeRegistrySearchSource::new()
        .with_key(&root)
        .with_value(
            &root,
            Some("Good"),
            RegistryValue {
                value_type: RegistryValueType::Dword,
                data: RegistryValueData::Number(1),
            },
        )
        .with_value(
            &root,
            Some("Broken"),
            RegistryValue {
                value_type: RegistryValueType::Dword,
                data: RegistryValueData::Number(2),
            },
        )
        .with_unreadable_value(&root, Some("Broken"));
    assert!(matches!(
        fake.read_value(&root, Some("Broken")),
        ReadOutcome::Unreadable { .. }
    ));
    assert_eq!(
        fake.read_value(&root, Some("Good")),
        ReadOutcome::found(RegistryValue {
            value_type: RegistryValueType::Dword,
            data: RegistryValueData::Number(1),
        })
    );
}
