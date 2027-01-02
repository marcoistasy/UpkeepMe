//! `leftovers::registry_target`, against a pretend registry.

use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::registry_target::{RegistryTargetItem, resolve_registry_target};
use crate::{RegistryKeyPath, RegistryValue, RegistryValueData, RegistryValueType};
use upkeepme_core::app::{RegistryHive, RegistryView};
use upkeepme_core::leftovers::LeftoverKind;

fn key(hive: RegistryHive, view: RegistryView, subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive,
        view,
        subpath: subpath.to_owned(),
    }
}

fn text_value(text: &str) -> RegistryValue {
    RegistryValue {
        value_type: RegistryValueType::Sz,
        data: RegistryValueData::Text(text.to_owned()),
    }
}

#[test]
fn a_registry_key_resolves_in_the_64_bit_view_first() {
    let source = FakeRegistrySearchSource::new()
        .with_key(&key(
            RegistryHive::CurrentUser,
            RegistryView::View64,
            r"Software\Acme",
        ))
        .with_key(&key(
            RegistryHive::CurrentUser,
            RegistryView::View32,
            r"Software\Acme",
        ));
    let resolved = resolve_registry_target(
        &source,
        LeftoverKind::RegistryKey,
        r"HKEY_CURRENT_USER\Software\Acme",
    )
    .expect("the key exists");
    assert_eq!(resolved.address.view, platform::RegistryView::View64);
    assert_eq!(resolved.address.subpath, r"Software\Acme");
    assert_eq!(resolved.item, RegistryTargetItem::Key);
}

#[test]
fn a_registry_key_resolves_when_only_one_view_has_it() {
    // The fake's key identity drops the view, so a key put
    // in under one view answers in both: this proves the
    // resolution asks, not which view a real PC answers
    // in (the 64-bit view is tried first).
    let source = FakeRegistrySearchSource::new().with_key(&key(
        RegistryHive::LocalMachine,
        RegistryView::View32,
        r"Software\Acme",
    ));
    let resolved = resolve_registry_target(
        &source,
        LeftoverKind::RegistryKey,
        r"HKEY_LOCAL_MACHINE\Software\Acme",
    )
    .expect("the key exists");
    assert_eq!(resolved.address.subpath, r"Software\Acme");
}

#[test]
fn a_value_name_with_a_backslash_is_not_split_as_a_key() {
    // Installer Folders value names are folder paths.
    let key_path = key(
        RegistryHive::LocalMachine,
        RegistryView::View64,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders",
    );
    let source = FakeRegistrySearchSource::new().with_value(
        &key_path,
        Some(r"C:\Apps\Acme"),
        text_value(""),
    );
    let resolved = resolve_registry_target(
        &source,
        LeftoverKind::RegistryValue,
        r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders\C:\Apps\Acme",
    )
    .expect("the value exists");
    assert_eq!(
        resolved.address.subpath,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders"
    );
    assert_eq!(
        resolved.item,
        RegistryTargetItem::Value(Some(r"C:\Apps\Acme".to_owned()))
    );
}

#[test]
fn a_default_value_resolves_to_the_key_itself() {
    let source = FakeRegistrySearchSource::new().with_value(
        &key(
            RegistryHive::CurrentUser,
            RegistryView::View64,
            r"Software\Acme\Settings",
        ),
        None,
        text_value("on"),
    );
    let resolved = resolve_registry_target(
        &source,
        LeftoverKind::RegistryValue,
        r"HKEY_CURRENT_USER\Software\Acme\Settings",
    )
    .expect("the default value exists");
    assert_eq!(resolved.item, RegistryTargetItem::Value(None));
    assert_eq!(resolved.address.subpath, r"Software\Acme\Settings");
}

#[test]
fn an_unreadable_value_resolves_to_nothing() {
    let key_path = key(
        RegistryHive::CurrentUser,
        RegistryView::View64,
        r"Software\Acme",
    );
    let source = FakeRegistrySearchSource::new()
        .with_value(&key_path, Some("Mode"), text_value("on"))
        .with_unreadable_value(&key_path, Some("Mode"));
    assert!(
        resolve_registry_target(
            &source,
            LeftoverKind::RegistryValue,
            r"HKEY_CURRENT_USER\Software\Acme\Mode"
        )
        .is_none(),
        "an unreadable value is unknown, never a guessed split"
    );
}

#[test]
fn a_folder_path_and_an_unknown_hive_resolve_to_nothing() {
    let source = FakeRegistrySearchSource::new();
    assert!(resolve_registry_target(&source, LeftoverKind::Folder, r"C:\Apps\Acme").is_none());
    assert!(
        resolve_registry_target(
            &source,
            LeftoverKind::RegistryKey,
            r"HKEY_USERS\Software\Acme"
        )
        .is_none()
    );
}
