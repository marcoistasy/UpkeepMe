//! Thin safe wrappers over Windows APIs. The only crate that may use `unsafe`.
//!
//! The file wrappers (`file_identity`, `final_path`, `is_link`,
//! `delete_entry`, `recycle`) are raw primitives: they check no
//! policy. The only caller is `safety`, which rechecks protection,
//! whitelist and path identity before calling them. `--demo` never
//! calls any of them, so demo mode stays unable to reach the real
//! system.

pub mod chocolatey;
pub mod delete_entry;
pub mod drives;
pub mod elevation;
pub mod error;
pub mod features;
pub mod file_identity;
pub mod final_path;
pub mod icon;
pub mod json;
pub mod leftover_reads;
pub mod msi_folders;
pub mod pipe;
pub mod process_family;
pub mod recycle;
pub mod registry_apps;
pub mod registry_delete;
pub mod registry_raw;
pub(crate) mod registry_raw_parse;
#[cfg(feature = "test-fixtures")]
pub mod registry_test_fixture;
pub mod save_dialog;
pub mod scoop;
pub mod steam;
pub(crate) mod store_manifest;
pub mod store_packages;
pub mod store_removal;

mod paths;
mod win32;
pub(crate) mod xml;

#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod chocolatey_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod delete_recycle_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod features_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod file_identity_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod final_path_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod icon_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod json_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod leftover_reads_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod msi_folders_tests;
#[cfg(test)]
mod pipe_tests;
#[cfg(test)]
mod process_family_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod registry_apps_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod registry_raw_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod save_dialog_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod scoop_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod steam_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod store_packages_tests;
#[cfg(test)]
mod store_removal_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod test_support;

pub use chocolatey::{ChocolateyAppRecord, ChocolateyEnumeration, enumerate_chocolatey};
pub use delete_entry::delete_entry;
pub use drives::{DriveKind, LogicalDrive, logical_drives};
pub use elevation::{
    KnownPlaces, PROMPT_DECLINED, PromptedProgram, common_desktop_folder, common_programs_folder,
    desktop_folder, downloads_folder, in_program_files, is_elevated, known_places, programs_folder,
    start_elevated,
};
pub use error::PlatformError;
pub use features::{
    FEATURE_QUERY_TIMEOUT, WindowsFeatureRecord, feature_from_state, list_windows_features,
};
pub use file_identity::{
    FileIdentity, IdentityEntry, PathSnapshot, snapshot, snapshot_still_matches,
};
pub use final_path::{ResolvedPath, final_path, is_link, resolve_safe};
pub use icon::{IconImage, extract_icon, load_image};
pub use leftover_reads::{
    DirectoryEntry, FileEntryKind, Lookup, RegistryKeyAddress, RegistryValue, RegistryValueData,
    RegistryValueType, entry_kind, list_directory, registry_key_exists, registry_key_is_link,
    registry_subkeys, registry_value, registry_value_names, resolve_shortcut,
};
pub use msi_folders::{local_day, msi_product_files, msi_product_icon, packed_product_code};
pub use pipe::{Pipe, PipeServer, Received, is_pipe_name};
pub use process_family::{
    ELEVATION_REQUIRED, FamilyMember, FamilyUsage, ProcessFamily, mutex_exists, start_family,
    system_folder,
};
pub use recycle::recycle;
pub use registry_apps::{
    RegistryHive, RegistryView, StorePackageRecord, UninstallEntryRecord, UninstallEntryState,
    UninstallKey, UninstallRootCount, read_store_packages, read_uninstall_entries,
    store_package_key_names, uninstall_entry_state, uninstall_root_counts,
};
pub use registry_delete::{delete_registry_subkey, delete_registry_value};
pub use registry_raw::{
    RawFieldProblem, RawRegistryEntry, list_uninstall_keys, read_raw_uninstall_entry,
};
#[cfg(feature = "test-fixtures")]
pub use registry_test_fixture::{TestRegistryKey, TestRegistryLink};
pub use save_dialog::{ExportFormat, SaveDialogResult, show_save_dialog};
pub use scoop::{ScoopAppRecord, ScoopEnumeration, enumerate_scoop};
pub use steam::{SteamEnumeration, SteamGameRecord, enumerate_steam, enumerate_steam_games};
pub use store_packages::{
    ManifestEvidence, RawStorePackage, StoreEnumeration, current_user_sid,
    enumerate_store_packages, list_store_package_names, list_store_packages, process_user_sid,
};
pub use store_removal::{
    StoreLookup, StoreRemoval, is_full_package_name, look_up_store_package, start_store_removal,
};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_DWORD, RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Whether Windows is in dark mode. `None` means the value could not
/// be read, which is unknown, not light.
///
/// Reads `AppsUseLightTheme` (a DWORD under the current user) from
/// the Personalize key: 0 means dark, 1 means light. Only that one
/// value is read; nothing is written.
pub fn windows_dark_mode() -> Option<bool> {
    let path = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("AppsUseLightTheme");

    // unsafe: RegOpenKeyExW writes through `key_out`. The key handle
    // is closed with RegCloseKey before returning on every path.
    let mut key_out: windows::Win32::System::Registry::HKEY = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR::from_raw(path.as_ptr()),
            None,
            KEY_READ,
            std::ptr::from_mut(&mut key_out),
        )
    };
    if status.is_err() {
        return None;
    }

    // unsafe: RegQueryValueExW writes through `value_out` and
    // `size_out`. `value_out` is a 4-byte DWORD buffer and `size_out`
    // is pre-set to its length, so the call cannot overrun it.
    let mut value: u32 = 0;
    let mut value_type: windows::Win32::System::Registry::REG_VALUE_TYPE = REG_DWORD;
    let mut size: u32 = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegQueryValueExW(
            key_out,
            windows::core::PCWSTR::from_raw(name.as_ptr()),
            None,
            Some(std::ptr::from_mut(&mut value_type)),
            Some(std::ptr::from_mut(&mut value).cast()),
            Some(std::ptr::from_mut(&mut size)),
        )
    };

    // unsafe: closes the handle opened above. The result does not
    // change the answer; a failed close only leaks one handle.
    let _ = unsafe { RegCloseKey(key_out) };

    if status.is_err() || value_type != REG_DWORD || size != std::mem::size_of::<u32>() as u32 {
        return None;
    }
    match value {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

/// Sets the native title bar of `hwnd` dark when `dark` is true.
/// Best effort: a failed call leaves the system title bar, which is
/// still usable, so the result is ignored by the caller.
pub fn set_title_bar_dark(hwnd: HWND, dark: bool) {
    // unsafe: DwmSetWindowAttribute reads through `attribute`. The
    // pointer and its length describe a single BOOL value, and the
    // handle is the window's own handle.
    let value: i32 = if dark { 1 } else { 0 };
    let _ = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            std::ptr::from_ref(&value).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
}
