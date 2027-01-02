//! A test-only registry key under the current user.
//!
//! Compiled only with the `test-fixtures` feature, which
//! `safety`'s dev-dependency enables for its tests. No
//! production caller uses this: the one-door scan in
//! `safety` exempts this file for exactly that reason, and
//! the feature keeps it out of a normal build. It creates
//! one fresh key under
//! `Software\UpkeepMe\Tests`, sets values on it, and deletes
//! only that tree on drop.
//!
//! This is the same shape as the `TestKey` in
//! `leftover_reads_tests.rs`; it lives here, not in a
//! `*_tests.rs` file, so the `safety` crate's tests can use
//! it: `unsafe` is platform-only, and a `#[cfg(test)]`
//! module in this crate is not visible to another crate.

use std::sync::atomic::{AtomicU64, Ordering};

use crate::leftover_reads::RegistryKeyAddress;
use crate::registry_apps::{RegistryHive, RegistryView};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_ALL_ACCESS, KEY_WRITE, REG_BINARY, REG_DWORD, REG_EXPAND_SZ,
    REG_LINK, REG_MULTI_SZ, REG_NONE, REG_OPTION_CREATE_LINK, REG_QWORD, REG_SZ, REG_VALUE_TYPE,
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyExW, RegDeleteTreeW, RegOpenKeyExW, RegSetValueExW,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

/// One registry key a test created, deleted on drop. Only
/// keys this struct created are ever written or deleted.
pub struct TestRegistryKey {
    subpath: String,
}

impl TestRegistryKey {
    /// A fresh key under `Software\UpkeepMe\Tests`, unique
    /// to this process and this call.
    pub fn new(label: &str) -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let subpath = format!(
            r"Software\UpkeepMe\Tests\5n-{label}-{}-{stamp}-{n}",
            std::process::id()
        );
        create_only(&subpath);
        Self { subpath }
    }

    /// The subpath below `HKEY_CURRENT_USER`.
    pub fn subpath(&self) -> &str {
        &self.subpath
    }

    /// The address of the key, for the read-only reads.
    pub fn address(&self) -> RegistryKeyAddress {
        RegistryKeyAddress {
            hive: RegistryHive::CurrentUser,
            view: RegistryView::View64,
            subpath: self.subpath.clone(),
        }
    }

    /// Set one value, with its type and raw bytes.
    pub fn set_raw(&self, name: Option<&str>, value_type: REG_VALUE_TYPE, data: &[u8]) {
        let handle = open_for_write(&self.subpath);
        let name_buffer = name.map(wide);
        let name_ptr = match name_buffer.as_deref() {
            Some(buffer) => windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            // A null name sets the default value.
            None => windows::core::PCWSTR::null(),
        };
        // unsafe: RegSetValueExW writes `data` through the
        // pointer; `data` is a slice kept alive for the call.
        let status = unsafe { RegSetValueExW(handle, name_ptr, None, value_type, Some(data)) };
        assert_eq!(
            status, ERROR_SUCCESS,
            "setting value {name:?} on {}",
            self.subpath
        );
        // unsafe: RegCloseKey closes the handle opened above.
        unsafe {
            let _ = RegCloseKey(handle);
        }
    }

    /// Set a `REG_SZ` value.
    pub fn set_text(&self, name: &str, text: &str) {
        self.set_raw(Some(name), REG_SZ, &utf16_bytes(text));
    }

    /// Set the default value as `REG_SZ` text.
    pub fn set_default_text(&self, text: &str) {
        self.set_raw(None, REG_SZ, &utf16_bytes(text));
    }

    /// Set a `REG_EXPAND_SZ` value, unexpanded.
    pub fn set_expand_sz(&self, name: &str, text: &str) {
        self.set_raw(Some(name), REG_EXPAND_SZ, &utf16_bytes(text));
    }

    /// Set a `REG_MULTI_SZ` value.
    pub fn set_multi_sz(&self, name: &str, entries: &[&str]) {
        let mut units: Vec<u16> = Vec::new();
        for entry in entries {
            units.extend(entry.encode_utf16());
            units.push(0);
        }
        units.push(0);
        let bytes: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        self.set_raw(Some(name), REG_MULTI_SZ, &bytes);
    }

    /// Set a `REG_DWORD` value.
    pub fn set_dword(&self, name: &str, value: u32) {
        self.set_raw(Some(name), REG_DWORD, &value.to_le_bytes());
    }

    /// Set a `REG_QWORD` value.
    pub fn set_qword(&self, name: &str, value: u64) {
        self.set_raw(Some(name), REG_QWORD, &value.to_le_bytes());
    }

    /// Set a `REG_BINARY` value.
    pub fn set_binary(&self, name: &str, bytes: &[u8]) {
        self.set_raw(Some(name), REG_BINARY, bytes);
    }

    /// Set a `REG_NONE` value.
    pub fn set_none(&self, name: &str, bytes: &[u8]) {
        self.set_raw(Some(name), REG_NONE, bytes);
    }

    /// Create a subkey, returning its own fixture.
    pub fn create_child(&self, child: &str) -> TestRegistryKey {
        let subpath = format!(r"{}\{child}", self.subpath);
        create_only(&subpath);
        TestRegistryKey { subpath }
    }

    /// Create a symbolic-link subkey of this key pointing at
    /// `target`, returning its own fixture. The link is a
    /// real registry symbolic link, not a name only.
    pub fn create_child_link(&self, leaf: &str, target: &TestRegistryKey) -> TestRegistryLink {
        create_link(&format!(r"{}\{leaf}", self.subpath), &target.subpath)
    }

    /// Create a symbolic-link key under
    /// `Software\UpkeepMe\Tests`, at the same depth as a
    /// [`TestRegistryKey`], pointing at `target`.
    pub fn link_to(target: &TestRegistryKey, label: &str) -> TestRegistryLink {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let subpath = format!(
            r"Software\UpkeepMe\Tests\5n-link-{label}-{}-{stamp}-{n}",
            std::process::id()
        );
        create_link(&subpath, &target.subpath)
    }
}

/// A registry symbolic link a test created, deleted on
/// drop. Only the link itself is deleted, by leaf name
/// from its parent, so dropping it never follows the
/// link to its target.
pub struct TestRegistryLink {
    subpath: String,
}

impl TestRegistryLink {
    /// The subpath below `HKEY_CURRENT_USER`.
    pub fn subpath(&self) -> &str {
        &self.subpath
    }

    /// The address of the link, for the read-only reads.
    /// Opening it follows the link to its target, as a
    /// normal read does.
    pub fn address(&self) -> RegistryKeyAddress {
        RegistryKeyAddress {
            hive: RegistryHive::CurrentUser,
            view: RegistryView::View64,
            subpath: self.subpath.clone(),
        }
    }
}

impl Drop for TestRegistryLink {
    fn drop(&mut self) {
        let Some((parent, leaf)) = self.subpath.rsplit_once('\\') else {
            return;
        };
        let parent_buffer = wide(parent);
        let mut parent_handle: HKEY = HKEY::default();
        // unsafe: RegOpenKeyExW writes through `parent_handle`
        // on success; the handle is closed below.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR::from_raw(parent_buffer.as_ptr()),
                None,
                KEY_ALL_ACCESS,
                std::ptr::from_mut(&mut parent_handle),
            )
        };
        if status.is_err() {
            return;
        }
        let leaf_buffer = wide(leaf);
        // unsafe: RegDeleteKeyExW deletes only the named
        // empty link key from its parent; it never opens
        // the link, so the target is not touched.
        unsafe {
            let _ = RegDeleteKeyExW(
                parent_handle,
                windows::core::PCWSTR::from_raw(leaf_buffer.as_ptr()),
                KEY_ALL_ACCESS.0,
                None,
            );
            let _ = RegCloseKey(parent_handle);
        }
    }
}

/// Create a real symbolic link at `subpath` pointing at
/// the test key `target_subpath`.
///
/// The link key is created with `REG_OPTION_CREATE_LINK`
/// and its `SymbolicLinkValue` value is set with type
/// `REG_LINK`, not null-terminated, holding the target's
/// kernel-mode (native) path. `REG_OPTION_CREATE_LINK`
/// (2), `REG_LINK` (6) and `REG_OPTION_OPEN_LINK` are in
/// `windows-0.62.2/src/Windows/Win32/System/Registry/mod.rs`
/// and in the Windows SDK `winnt.h` (10.0.26100.0);
/// `RegCreateKeyExW` is in the SDK `winreg.h`
/// (10.0.26100.0). The current user's SID string comes
/// from `crate::store_packages::current_user_sid`, which
/// reads the process token with `GetTokenInformation` and
/// `TokenUser` and converts it with
/// `ConvertSidToStringSidW` (both in
/// `windows-0.62.2/src/Windows/Win32/Security/mod.rs`).
/// The `\REGISTRY\USER\<SID>` prefix is the kernel-mode
/// form of `HKEY_CURRENT_USER`; it is not in the
/// windows crate or the SDK headers, so it is taken from
/// MS-RRP 3.1.1.11, where `SymbolicLinkValue` holds the
/// target's Object Name, and is proved by the safety
/// tests following the link.
fn create_link(subpath: &str, target_subpath: &str) -> TestRegistryLink {
    let sid = crate::store_packages::current_user_sid().expect("current user SID for link test");
    let native_target = format!(r"\REGISTRY\USER\{sid}\{target_subpath}");
    let buffer = wide(subpath);
    let mut handle: HKEY = HKEY::default();
    // unsafe: RegCreateKeyExW writes through `handle` on
    // success; the handle is closed below.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            None,
            windows::core::PCWSTR::null(),
            REG_OPTION_CREATE_LINK,
            KEY_WRITE,
            None,
            &mut handle,
            None,
        )
    };
    assert_eq!(status, ERROR_SUCCESS, "creating link key {subpath}");
    let name_buffer = wide("SymbolicLinkValue");
    // The REG_LINK data has no terminating zero unit.
    let data: Vec<u8> = native_target
        .encode_utf16()
        .flat_map(|unit| unit.to_le_bytes())
        .collect();
    // unsafe: RegSetValueExW writes `data` through the
    // pointer; `data` is a Vec kept alive for the call.
    let status = unsafe {
        RegSetValueExW(
            handle,
            windows::core::PCWSTR::from_raw(name_buffer.as_ptr()),
            None,
            REG_LINK,
            Some(&data),
        )
    };
    assert_eq!(status, ERROR_SUCCESS, "setting link target of {subpath}");
    // unsafe: RegCloseKey closes the handle opened above.
    unsafe {
        let _ = RegCloseKey(handle);
    }
    TestRegistryLink {
        subpath: subpath.to_owned(),
    }
}

impl Drop for TestRegistryKey {
    fn drop(&mut self) {
        let buffer = wide(&self.subpath);
        // Deletes only the tree this fixture created under
        // HKCU. unsafe: RegDeleteTreeW removes that tree.
        unsafe {
            let _ = RegDeleteTreeW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            );
        }
    }
}

/// Open (creating if needed) `subpath` under HKCU for
/// writing, returning its handle. The caller closes it.
fn open_for_write(subpath: &str) -> HKEY {
    let buffer = wide(subpath);
    let mut handle: HKEY = HKEY::default();
    // unsafe: RegCreateKeyExW writes through `handle` on
    // success.
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            None,
            windows::core::PCWSTR::null(),
            windows::Win32::System::Registry::REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut handle,
            None,
        )
    };
    assert_eq!(status, ERROR_SUCCESS, "creating test key {subpath}");
    handle
}

/// Create `subpath` if needed and close it at once.
fn create_only(subpath: &str) {
    let handle = open_for_write(subpath);
    // unsafe: RegCloseKey closes the handle opened above.
    unsafe {
        let _ = RegCloseKey(handle);
    }
}
