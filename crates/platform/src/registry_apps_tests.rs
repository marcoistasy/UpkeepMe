//! Tests for the uninstall-root mapping in [`crate::registry_apps`]:
//! one opening method per view. The 32-bit view is selected by
//! `KEY_WOW64_32KEY` on the plain `Uninstall` path, exactly as
//! Mole's `Get-UninstallInventoryFingerprint` opens
//! `Registry32` with that path. Pairing the 32-bit flag with a
//! `WOW6432Node` path would redirect twice and open the wrong
//! key, so both views use the same plain path and only the
//! flag differs.

use crate::registry_apps::{
    RegistryView, store_package_record, uninstall_root_path, uninstall_subpath, view_flags,
};
use windows::Win32::System::Registry::{KEY_WOW64_32KEY, KEY_WOW64_64KEY};

#[test]
fn both_views_open_the_plain_uninstall_path_with_only_their_flag() {
    assert_eq!(
        uninstall_root_path(RegistryView::View64),
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"
    );
    assert_eq!(
        uninstall_root_path(RegistryView::View32),
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
        "the 32-bit view must open the plain Uninstall path, not WOW6432Node"
    );
    assert_eq!(view_flags(RegistryView::View64), KEY_WOW64_64KEY);
    assert_eq!(view_flags(RegistryView::View32), KEY_WOW64_32KEY);
    assert_ne!(
        view_flags(RegistryView::View64),
        view_flags(RegistryView::View32)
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
    for view in [RegistryView::View64, RegistryView::View32] {
        assert_eq!(
            uninstall_subpath(view, r"{1234-TEST}"),
            format!(r"{}\{{1234-TEST}}", uninstall_root_path(view))
        );
    }
}
