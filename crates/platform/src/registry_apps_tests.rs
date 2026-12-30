//! Tests for the uninstall-root mapping in [`crate::registry_apps`]:
//! one opening method per view. The 32-bit view is selected by
//! `KEY_WOW64_32KEY` on the plain `Uninstall` path, exactly as
//! Mole's `Get-UninstallInventoryFingerprint` opens
//! `Registry32` with that path. Pairing the 32-bit flag with a
//! `WOW6432Node` path would redirect twice and open the wrong
//! key, so both views use the same plain path and only the
//! flag differs.

use crate::registry_apps::{RegistryView, uninstall_root_path, view_flags};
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
