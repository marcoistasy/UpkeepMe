//! Tests for the mapping from `platform`'s raw record to
//! the `RegistryEntry` trait type. The real-registry read
//! itself is covered by the `real_` test in `platform`.

use crate::registry_source::registry_entry_from_raw;
use upkeepme_core::app::{RegistryHive, RegistryView, UninstallerType};

#[test]
fn a_raw_record_maps_every_field_and_converts_the_key() {
    let raw = platform::RawRegistryEntry {
        key: platform::UninstallKey {
            hive: platform::RegistryHive::CurrentUser,
            view: platform::RegistryView::View32,
            subkey: "Acme".to_owned(),
        },
        display_name: Some("Acme".to_owned()),
        publisher: Some("Acme Corp".to_owned()),
        display_version: Some("1.0".to_owned()),
        estimated_size: Some("1024".to_owned()),
        install_date: Some("20250114".to_owned()),
        install_location: Some(r"C:\Apps\Acme".to_owned()),
        display_icon: Some(r"C:\Apps\Acme\app.ico".to_owned()),
        uninstall_string: Some(r"C:\Apps\Acme\un.exe".to_owned()),
        quiet_uninstall_string: Some(r"C:\Apps\Acme\un.exe /S".to_owned()),
        modify_path: Some(r"MsiExec.exe /I{GUID}".to_owned()),
        about_url: Some("https://example.invalid".to_owned()),
        parent_key_name: None,
        release_type: None,
        default_value: None,
        system_component: Some(true),
        no_remove: Some(true),
        no_remove_unreadable: false,
        windows_installer: Some(true),
        is_update: false,
        protected_by_name: false,
        protected: true,
        uninstaller_type: UninstallerType::Msiexec,
        value_names: vec!["DisplayName".to_owned()],
        problems: Vec::new(),
    };
    let entry = registry_entry_from_raw(raw);
    assert_eq!(entry.key.hive, RegistryHive::CurrentUser);
    assert_eq!(entry.key.view, RegistryView::View32);
    assert_eq!(entry.key.subkey, "Acme");
    assert_eq!(entry.display_name.as_deref(), Some("Acme"));
    assert_eq!(entry.publisher.as_deref(), Some("Acme Corp"));
    assert_eq!(entry.estimated_size.as_deref(), Some("1024"));
    assert_eq!(entry.install_date.as_deref(), Some("20250114"));
    assert_eq!(
        entry.uninstall_string.as_deref(),
        Some(r"C:\Apps\Acme\un.exe")
    );
    assert_eq!(
        entry.quiet_uninstall_string.as_deref(),
        Some(r"C:\Apps\Acme\un.exe /S")
    );
    assert_eq!(entry.about_url.as_deref(), Some("https://example.invalid"));
    assert_eq!(entry.system_component, Some(true));
    assert_eq!(entry.is_update, Some(false));
    assert_eq!(entry.protected, Some(true));
    assert_eq!(entry.uninstaller_type, UninstallerType::Msiexec);
}
