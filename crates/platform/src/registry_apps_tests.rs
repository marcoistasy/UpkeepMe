//! Tests for the uninstall-root mapping in [`crate::registry_apps`]:
//! one opening method per hive and view. HKLM's 32-bit view is
//! selected by `KEY_WOW64_32KEY` on the plain `Uninstall` path,
//! exactly as Mole's `Get-UninstallInventoryFingerprint` opens
//! `Registry32` with that path. Pairing the 32-bit flag with a
//! `WOW6432Node` path would redirect twice, so HKLM's views use
//! the same plain path and only the flag differs. HKCU's
//! `Software` is shared between the views, so HKCU's 32-bit
//! view instead reads the literal `WOW6432Node` path with the
//! 64-bit flag.

use crate::registry_apps::{
    RegistryHive, RegistryView, open_key, store_package_record, subkey_names, uninstall_root_path,
    uninstall_subpath, uninstall_view_flags, view_flags,
};
use windows::Win32::System::Registry::{KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};

#[test]
fn machine_views_open_the_plain_path_but_hkcu_32_bit_opens_the_literal_wow_path() {
    // HKLM: both views open the plain path, only the
    // flag differs (a WOW6432Node path plus the 32-bit
    // flag would redirect twice).
    assert_eq!(
        uninstall_root_path(RegistryHive::LocalMachine, RegistryView::View64),
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"
    );
    assert_eq!(
        uninstall_root_path(RegistryHive::LocalMachine, RegistryView::View32),
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"
    );
    // HKCU: Software is shared between the views, so
    // the 64-bit view reads the plain path once and the
    // 32-bit view reads the literal WOW6432Node path
    // with the 64-bit flag (see
    // `uninstall_view_flags`).
    assert_eq!(
        uninstall_root_path(RegistryHive::CurrentUser, RegistryView::View64),
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"
    );
    assert_eq!(
        uninstall_root_path(RegistryHive::CurrentUser, RegistryView::View32),
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"
    );
    assert_eq!(view_flags(RegistryView::View64), KEY_WOW64_64KEY);
    assert_eq!(view_flags(RegistryView::View32), KEY_WOW64_32KEY);
    assert_eq!(
        uninstall_view_flags(RegistryHive::CurrentUser, RegistryView::View32),
        KEY_WOW64_64KEY,
        "the literal WOW6432Node path opens with the 64-bit flag"
    );
    assert_eq!(
        uninstall_view_flags(RegistryHive::LocalMachine, RegistryView::View32),
        KEY_WOW64_32KEY
    );
    assert_eq!(
        uninstall_view_flags(RegistryHive::CurrentUser, RegistryView::View64),
        KEY_WOW64_64KEY
    );
}

#[test]
fn real_hkcu_views_return_the_same_key_names() {
    // Read-only proof of the HKCU sharing: `Software` under
    // HKCU is not redirected between the 32-bit and 64-bit
    // views, so opening the plain Uninstall path with
    // either flag returns the same key names. Reading
    // HKCU once and the literal WOW6432Node path (with
    // the 64-bit flag) for the 32-bit view is what stops
    // the current-user entries being counted twice.
    let root = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall";
    let mut names_by_view: Vec<Vec<String>> = Vec::new();
    for view in [RegistryView::View64, RegistryView::View32] {
        let Some(key) = open_key(
            RegistryHive::CurrentUser,
            root,
            KEY_READ | view_flags(view),
            root,
        )
        .expect("open HKCU Uninstall root") else {
            names_by_view.push(Vec::new());
            continue;
        };
        names_by_view.push(subkey_names(&key, root).expect("list HKCU Uninstall keys"));
    }
    let mut sorted = names_by_view.clone();
    for names in &mut sorted {
        names.sort();
    }
    println!(
        "real HKCU Uninstall key names: 64-bit view {}, 32-bit view {}",
        sorted[0].len(),
        sorted[1].len()
    );
    assert_eq!(
        sorted[0], sorted[1],
        "HKCU Software is shared between the views: both flags return the same names"
    );
}

#[test]
fn an_hkcu_32_bit_key_full_path_names_the_literal_path_it_opens() {
    let key = crate::registry_apps::UninstallKey {
        hive: RegistryHive::CurrentUser,
        view: RegistryView::View32,
        subkey: "Acme".to_owned(),
    };
    assert_eq!(
        key.full_path(),
        r"HKEY_CURRENT_USER\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\Acme"
    );
    assert_eq!(
        key.full_path(),
        format!(
            "HKEY_CURRENT_USER\\{}",
            uninstall_subpath(RegistryHive::CurrentUser, RegistryView::View32, "Acme")
        )
    );
}

#[test]
fn a_store_package_without_a_folder_refuses_and_names_the_package() {
    // On this PC every AppModel subkey carries `PackageRootFolder`
    // and none carries `InstallLocation`, so a package with no
    // readable folder is not harmless by default: it must refuse,
    // naming the package, instead of being skipped silently.
    let target = r"HKEY_CURRENT_USER\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages\Acme_1.0.0.0_x64__abc";
    for missing in [None, Some(String::new()), Some("   ".to_owned())] {
        let err = store_package_record("Acme_1.0.0.0_x64__abc".to_owned(), missing, target)
            .expect_err("a package with no readable folder must refuse");
        assert_eq!(err.operation, "read Store package folder");
        assert_eq!(err.target, target);
    }
    let record = store_package_record(
        "Acme_1.0.0.0_x64__abc".to_owned(),
        Some(r"C:\Program Files\WindowsApps\Acme".to_owned()),
        target,
    )
    .expect("a package with a folder must be read");
    assert_eq!(record.package, "Acme_1.0.0.0_x64__abc");
    assert_eq!(
        record.package_root_folder,
        r"C:\Program Files\WindowsApps\Acme"
    );
}

#[test]
fn an_uninstall_key_opens_the_same_subpath_it_was_read_from() {
    // Enumeration opens each entry through `uninstall_subpath`
    // and `uninstall_entry_state` must use the same helper, so a
    // leftover check never opens a different key than the one
    // that was read. The helper is the root plus the subkey,
    // nothing more.
    for hive in [RegistryHive::LocalMachine, RegistryHive::CurrentUser] {
        for view in [RegistryView::View64, RegistryView::View32] {
            assert_eq!(
                uninstall_subpath(hive, view, r"{1234-TEST}"),
                format!(r"{}\{{1234-TEST}}", uninstall_root_path(hive, view))
            );
        }
    }
}
