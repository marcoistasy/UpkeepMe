//! Read-only reads of the registered-app inventory: the four
//! uninstall registry locations and the Store package repository.
//!
//! This is the read half of Mole's `Get-MoleInstallOwners` and
//! `Get-UninstallInventoryFingerprint` in `ref/mole/bin/uninstall.ps1`:
//! the same four uninstall roots (HKLM and HKCU, 64-bit and
//! WOW6432Node), and the AppModel Repository `Packages` key under
//! HKCU for Store packages. Mole is GPL-3.0; this is a behaviour
//! port. Store packages are read from that registry key rather
//! than through the WinRT `PackageManager`, whose `Package` type
//! has no synchronous install location in the `windows` 0.62
//! bindings (`GetFolderAsync` is asynchronous); the registry key
//! is the same inventory Mole fingerprints, it is synchronous,
//! and this wrapper never starts PowerShell.
//!
//! Every function here is read-only: `KEY_READ` only, no writes,
//! no deletion. A missing root is reported as `Ok` with no
//! entries, because an absent uninstall hive (for example a
//! machine with no 32-bit entries) is normal. Any other read
//! error is a `PlatformError` carrying the operation, the target
//! and the Windows error code, so `safety` can refuse and name
//! the entry responsible instead of treating unknown as absent.

use crate::error::PlatformError;
use std::fmt;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY,
    REG_EXPAND_SZ, REG_MULTI_SZ, REG_SZ, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW,
    RegQueryValueExW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Which root a registry key lives under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryHive {
    /// `HKEY_LOCAL_MACHINE`.
    LocalMachine,
    /// `HKEY_CURRENT_USER`.
    CurrentUser,
}

/// The registry view a key was read through. The two views of each
/// hive are separate inventories: an entry visible through one
/// may not be visible through the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryView {
    /// The 64-bit view.
    View64,
    /// The 32-bit (WOW6432Node) view.
    View32,
}

/// One uninstall registry key: a leaf subkey under an
/// uninstall root, identified by hive, view and leaf name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallKey {
    pub hive: RegistryHive,
    pub view: RegistryView,
    /// The leaf subkey name, for example `{1234...}`.
    pub subkey: String,
}

impl UninstallKey {
    /// The physical registry path of this key, for example
    /// `HKEY_LOCAL_MACHINE\SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{...}`
    /// for a 32-bit entry. Opening it uses the plain
    /// `Uninstall` path with the view flag (see
    /// [`uninstall_root_path`]), which resolves to this same
    /// physical key; the display path is not the open path.
    pub fn full_path(&self) -> String {
        let hive = match self.hive {
            RegistryHive::LocalMachine => "HKEY_LOCAL_MACHINE",
            RegistryHive::CurrentUser => "HKEY_CURRENT_USER",
        };
        let base = match self.view {
            RegistryView::View64 => r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            RegistryView::View32 => {
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"
            }
        };
        format!(r"{hive}\{base}\{}", self.subkey)
    }
}

impl fmt::Display for UninstallKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.full_path())
    }
}

/// One raw uninstall registry entry, read as written. Values
/// that are absent are `None`; a value present but not a
/// string makes the whole read fail instead of being dropped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallEntryRecord {
    pub key: UninstallKey,
    pub install_location: Option<String>,
    pub display_icon: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
}

/// One Store package as recorded in the AppModel Repository
/// `Packages` key: the package subkey name and its raw
/// `PackageRootFolder` value. That is the folder value this
/// registry key actually carries (verified on a real PC: every
/// subkey had `PackageRootFolder` and none had `InstallLocation`,
/// and the values matched `Get-AppxPackage` `InstallLocation`
/// for the packages installed for the current user). A package
/// with no readable folder is refused by
/// [`store_package_record`], naming the package, rather than
/// being skipped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorePackageRecord {
    pub package: String,
    pub package_root_folder: String,
}

/// The state of one uninstall key, as read for a leftover
/// check: not found, or present with the values that decide
/// whether it is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UninstallEntryState {
    /// The key does not exist.
    NotFound,
    /// The key exists; `None` means the value is absent.
    Present {
        display_name: Option<String>,
        uninstall_string: Option<String>,
        quiet_uninstall_string: Option<String>,
    },
}

/// A registry handle closed on drop, so every `unsafe` open
/// below has a matching close on every return path.
pub(crate) struct OwnedKey(pub(crate) HKEY);

impl Drop for OwnedKey {
    fn drop(&mut self) {
        // unsafe: RegCloseKey closes the handle opened above. A
        // failed close only leaks one handle; the value read
        // already happened.
        unsafe {
            let _ = RegCloseKey(self.0);
        }
    }
}

/// The `REG_SAM_FLAGS` view selector for `view`.
pub(crate) fn view_flags(view: RegistryView) -> windows::Win32::System::Registry::REG_SAM_FLAGS {
    match view {
        RegistryView::View64 => KEY_WOW64_64KEY,
        RegistryView::View32 => KEY_WOW64_32KEY,
    }
}

pub(crate) fn hive_root(hive: RegistryHive) -> HKEY {
    match hive {
        RegistryHive::LocalMachine => HKEY_LOCAL_MACHINE,
        RegistryHive::CurrentUser => HKEY_CURRENT_USER,
    }
}

/// The subkey path of an uninstall root under its hive.
/// HKLM: both views open the plain `Uninstall` path; the
/// view is selected only by the flag in [`view_flags`].
/// Pairing `KEY_WOW64_32KEY` with a `WOW6432Node` path
/// would redirect twice, so HKLM's 32-bit view never
/// names `WOW6432Node`. HKCU is different: `Software`
/// under `HKEY_CURRENT_USER` is shared between the
/// views, so both flags return the same keys from the
/// plain path (proved by
/// `real_hkcu_views_return_the_same_key_names`). The
/// 64-bit view reads the plain path once and the
/// 32-bit view reads the literal `WOW6432Node` path,
/// which is the opening Mole's fingerprint uses
/// (`OpenBaseKey(hive, Registry32)` on this path).
pub(crate) fn uninstall_root_path(hive: RegistryHive, view: RegistryView) -> &'static str {
    match (hive, view) {
        (RegistryHive::CurrentUser, RegistryView::View32) => {
            r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"
        }
        _ => r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
    }
}

/// The view flag to open a root or entry with: the
/// 64-bit flag for the literal `WOW6432Node` path
/// (HKCU 32-bit view), and the view's own flag
/// everywhere else.
pub(crate) fn uninstall_view_flags(
    hive: RegistryHive,
    view: RegistryView,
) -> windows::Win32::System::Registry::REG_SAM_FLAGS {
    match (hive, view) {
        (RegistryHive::CurrentUser, RegistryView::View32) => {
            windows::Win32::System::Registry::KEY_WOW64_64KEY
        }
        _ => view_flags(view),
    }
}

/// The open subpath of one uninstall key: its view's root plus
/// the leaf subkey. Enumeration and
/// [`uninstall_entry_state`] both open through this helper, so
/// a leftover check opens the same key that was read.
pub(crate) fn uninstall_subpath(hive: RegistryHive, view: RegistryView, subkey: &str) -> String {
    format!(r"{}\{subkey}", uninstall_root_path(hive, view))
}

/// Open `subpath` under `hive` with `flags`. Returns `Ok(None)`
/// only when the key is not found; every other failure is an
/// error carrying the target and the Windows code.
pub(crate) fn open_key(
    hive: RegistryHive,
    subpath: &str,
    flags: windows::Win32::System::Registry::REG_SAM_FLAGS,
    target: &str,
) -> Result<Option<OwnedKey>, PlatformError> {
    let buffer = wide(subpath);
    // unsafe: RegOpenKeyExW writes through `key_out` on success.
    // The handle, when returned, is closed by `OwnedKey`.
    let mut key_out: HKEY = HKEY::default();
    let status = unsafe {
        RegOpenKeyExW(
            hive_root(hive),
            windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            None,
            flags,
            std::ptr::from_mut(&mut key_out),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status.is_err() {
        return Err(PlatformError::with_code(
            "open registry key",
            target,
            status.0,
        ));
    }
    Ok(Some(OwnedKey(key_out)))
}

/// Read one string value. `Ok(None)` only when the value is
/// absent; `name: None` reads the key's default value. A
/// present value of a non-string type, or a read failure,
/// is an error: silently dropping it could hide an install
/// folder from the ownership check.
pub(crate) fn read_string_value(
    key: &OwnedKey,
    name: Option<&str>,
    target: &str,
) -> Result<Option<String>, PlatformError> {
    let name_buffer = name.map(wide);
    let name_ptr = match name_buffer.as_deref() {
        Some(buffer) => windows::core::PCWSTR::from_raw(buffer.as_ptr()),
        None => windows::core::PCWSTR::null(),
    };
    let label = format!("{target}\\{}", name.unwrap_or("(default)"));
    let mut type_out: REG_VALUE_TYPE = REG_VALUE_TYPE(0);
    let mut size: u32 = 0;
    // unsafe: the first call sizes the buffer; no value pointer
    // is passed, so nothing is written through it.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name_ptr,
            None,
            Some(std::ptr::from_mut(&mut type_out)),
            None,
            Some(std::ptr::from_mut(&mut size)),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status.is_err() {
        return Err(PlatformError::with_code(
            "read registry value",
            label.clone(),
            status.0,
        ));
    }
    if !matches!(type_out, REG_SZ | REG_EXPAND_SZ | REG_MULTI_SZ) {
        return Err(PlatformError::new(
            "read registry value",
            format!("{label} (not a string value)"),
        ));
    }
    let units = usize::try_from(size).unwrap_or(0);
    let mut buffer: Vec<u16> = vec![0; units];
    // unsafe: RegQueryValueExW writes through `buffer` and
    // `size`; `buffer` is a Vec kept alive for the call and
    // `size` was pre-set to its length.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name_ptr,
            None,
            Some(std::ptr::from_mut(&mut type_out)),
            Some(buffer.as_mut_ptr().cast::<u8>()),
            Some(std::ptr::from_mut(&mut size)),
        )
    };
    if status.is_err() {
        return Err(PlatformError::with_code(
            "read registry value",
            label,
            status.0,
        ));
    }
    let text = String::from_utf16_lossy(&buffer);
    let first = text.split('\0').next().unwrap_or("").to_owned();
    Ok(Some(first))
}

/// The subkey names under `key`, in enumeration order. A
/// failure to enumerate is an error: a partial list must
/// never be read as complete.
pub(crate) fn subkey_names(key: &OwnedKey, target: &str) -> Result<Vec<String>, PlatformError> {
    let mut names = Vec::new();
    let mut index: u32 = 0;
    loop {
        let mut capacity: u32 = 512;
        let mut buffer: Vec<u16> = vec![0; capacity as usize];
        // unsafe: RegEnumKeyExW writes the name through
        // `buffer` and its length through `capacity`; both
        // outlive the call.
        let status = unsafe {
            RegEnumKeyExW(
                key.0,
                index,
                Some(windows::core::PWSTR::from_raw(buffer.as_mut_ptr())),
                std::ptr::from_mut(&mut capacity),
                None,
                None,
                None,
                None,
            )
        };
        if status == ERROR_MORE_DATA {
            // Grow once and retry the same index with a larger
            // buffer, up to a generous bound.
            if capacity > 8192 {
                return Err(PlatformError::with_code(
                    "enumerate registry subkeys",
                    target,
                    status.0,
                ));
            }
            let mut grown: Vec<u16> = vec![0; capacity as usize + 1];
            let mut grown_capacity = capacity;
            // unsafe: same write-through call as above, on the
            // grown buffer.
            let status = unsafe {
                RegEnumKeyExW(
                    key.0,
                    index,
                    Some(windows::core::PWSTR::from_raw(grown.as_mut_ptr())),
                    std::ptr::from_mut(&mut grown_capacity),
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status.is_err() {
                return Err(PlatformError::with_code(
                    "enumerate registry subkeys",
                    target,
                    status.0,
                ));
            }
            let units = usize::try_from(grown_capacity).unwrap_or(0);
            names.push(String::from_utf16_lossy(&grown[..units.min(grown.len())]));
            index += 1;
            continue;
        }
        if status.is_err() {
            // ERROR_NO_MORE_ITEMS (259) ends a clean enumeration.
            if status.0 == 259 {
                break;
            }
            return Err(PlatformError::with_code(
                "enumerate registry subkeys",
                target,
                status.0,
            ));
        }
        let units = usize::try_from(capacity).unwrap_or(0);
        names.push(String::from_utf16_lossy(&buffer[..units.min(buffer.len())]));
        index += 1;
    }
    Ok(names)
}

/// How many subkeys one uninstall root has, as opened
/// through the same view flag and plain path as
/// [`read_uninstall_entries`]. Roots that do not exist are
/// omitted; a root that exists is always listed, so a caller
/// can prove an entry list is complete for that root instead
/// of trusting an empty list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallRootCount {
    pub hive: RegistryHive,
    pub view: RegistryView,
    pub subkey_count: usize,
}

/// Count the subkeys of every uninstall root that exists,
/// through the same opening method as
/// [`read_uninstall_entries`]. A missing root contributes
/// nothing; any other read error fails the whole count.
pub fn uninstall_root_counts() -> Result<Vec<UninstallRootCount>, PlatformError> {
    let mut out = Vec::new();
    for hive in [RegistryHive::LocalMachine, RegistryHive::CurrentUser] {
        for view in [RegistryView::View64, RegistryView::View32] {
            let root_path = uninstall_root_path(hive, view);
            let target = format!("{hive:?}\\{root_path} ({view:?})");
            let Some(root) = open_key(
                hive,
                root_path,
                KEY_READ | uninstall_view_flags(hive, view),
                &target,
            )?
            else {
                continue;
            };
            out.push(UninstallRootCount {
                hive,
                view,
                subkey_count: subkey_names(&root, &target)?.len(),
            });
        }
    }
    Ok(out)
}

/// Read every uninstall entry from all four uninstall roots.
/// A missing root contributes nothing; any other read error
/// fails the whole inventory, because an incomplete list must
/// never be read as "no other app owns this folder".
pub fn read_uninstall_entries() -> Result<Vec<UninstallEntryRecord>, PlatformError> {
    let mut out = Vec::new();
    for hive in [RegistryHive::LocalMachine, RegistryHive::CurrentUser] {
        for view in [RegistryView::View64, RegistryView::View32] {
            let root_path = uninstall_root_path(hive, view);
            let target = format!("{hive:?}\\{root_path}");
            let Some(root) = open_key(
                hive,
                root_path,
                KEY_READ | uninstall_view_flags(hive, view),
                &target,
            )?
            else {
                continue;
            };
            for subkey in subkey_names(&root, &target)? {
                let key = UninstallKey {
                    hive,
                    view,
                    subkey: subkey.clone(),
                };
                let key_full = key.full_path();
                let Some(entry) = open_key(
                    hive,
                    &uninstall_subpath(hive, view, &subkey),
                    KEY_READ | uninstall_view_flags(hive, view),
                    &key.full_path(),
                )?
                else {
                    // Vanished between enumeration and open:
                    // a not-found entry owns nothing now, and
                    // the caller's recheck covers the race.
                    continue;
                };
                out.push(UninstallEntryRecord {
                    key: UninstallKey { hive, view, subkey },
                    install_location: read_string_value(
                        &entry,
                        Some("InstallLocation"),
                        &key_full,
                    )?,
                    display_icon: read_string_value(&entry, Some("DisplayIcon"), &key_full)?,
                    uninstall_string: read_string_value(
                        &entry,
                        Some("UninstallString"),
                        &key_full,
                    )?,
                    quiet_uninstall_string: read_string_value(
                        &entry,
                        Some("QuietUninstallString"),
                        &key_full,
                    )?,
                });
            }
        }
    }
    Ok(out)
}

/// The AppModel Repository `Packages` key, under HKCU.
const STORE_PACKAGES_PATH: &str = "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages";

/// Build one Store package record from its raw
/// `PackageRootFolder` value. A missing or blank folder refuses
/// and names the package through `target`: an unknown folder
/// must never be read as "this package owns nothing".
pub(crate) fn store_package_record(
    package: String,
    folder: Option<String>,
    target: &str,
) -> Result<StorePackageRecord, PlatformError> {
    match folder {
        Some(folder) if !folder.trim().is_empty() => Ok(StorePackageRecord {
            package,
            package_root_folder: folder,
        }),
        _ => Err(PlatformError::new("read Store package folder", target)),
    }
}

/// The full names of the Store packages recorded in the
/// AppModel Repository `Packages` key, and nothing about
/// them. Used only to notice that the list changed, as
/// Mole's `Get-UninstallInventoryFingerprint` uses it. A
/// missing key means no recorded packages; a failed or
/// partial listing is an error.
pub fn store_package_key_names() -> Result<Vec<String>, PlatformError> {
    let target = format!(r"HKEY_CURRENT_USER\{STORE_PACKAGES_PATH}");
    let Some(root) = open_key(
        RegistryHive::CurrentUser,
        STORE_PACKAGES_PATH,
        KEY_READ,
        &target,
    )?
    else {
        return Ok(Vec::new());
    };
    subkey_names(&root, &target)
}

/// Read the Store packages from the AppModel Repository
/// `Packages` key. A missing key means no recorded Store
/// packages; any other read error, including a package with no
/// readable folder, fails the whole inventory.
pub fn read_store_packages() -> Result<Vec<StorePackageRecord>, PlatformError> {
    let target = format!(r"HKEY_CURRENT_USER\{STORE_PACKAGES_PATH}");
    let Some(root) = open_key(
        RegistryHive::CurrentUser,
        STORE_PACKAGES_PATH,
        KEY_READ,
        &target,
    )?
    else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    for package in subkey_names(&root, &target)? {
        let Some(entry) = open_key(
            RegistryHive::CurrentUser,
            &format!("{STORE_PACKAGES_PATH}\\{package}"),
            KEY_READ,
            &format!(r"{target}\{package}"),
        )?
        else {
            continue;
        };
        let package_target = format!(r"{target}\{package}");
        let folder = read_string_value(&entry, Some("PackageRootFolder"), &package_target)?;
        out.push(store_package_record(package, folder, &package_target)?);
    }
    Ok(out)
}

/// Read the three values that decide whether an uninstall
/// entry is gone. `NotFound` only when the key itself does
/// not exist; any other read error is an error, so the
/// caller counts an unreadable key as still there.
pub fn uninstall_entry_state(key: &UninstallKey) -> Result<UninstallEntryState, PlatformError> {
    let subpath = uninstall_subpath(key.hive, key.view, &key.subkey);
    let Some(entry) = open_key(
        key.hive,
        &subpath,
        KEY_READ | uninstall_view_flags(key.hive, key.view),
        &key.full_path(),
    )?
    else {
        return Ok(UninstallEntryState::NotFound);
    };
    Ok(UninstallEntryState::Present {
        display_name: read_string_value(&entry, Some("DisplayName"), &key.full_path())?,
        uninstall_string: read_string_value(&entry, Some("UninstallString"), &key.full_path())?,
        quiet_uninstall_string: read_string_value(
            &entry,
            Some("QuietUninstallString"),
            &key.full_path(),
        )?,
    })
}
