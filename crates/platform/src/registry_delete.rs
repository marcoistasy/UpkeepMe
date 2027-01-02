//! Deleting one registry value or one empty registry key.
//!
//! Raw primitives for the `safety` door (step 5o). Nothing
//! here checks policy: the caller rechecks the allowlist
//! and the backup just before calling. A key is deleted by
//! opening its *parent* and naming the leaf, never by a
//! whole-tree call and never by opening the leaf itself, so
//! a leaf that is a registry link is removed as a link,
//! not through it. `RegDeleteKeyExW` deletes only an empty
//! key, so the caller removes values and subkeys first,
//! deepest first; a key that gained an entry since the
//! check fails here and stays.
//!
//! The view handling is the same as the read-only reads:
//! [`RegistryKeyAddress::open_path`] gives the subpath and
//! view flag, including the current user's 32-bit
//! `Software` rule. The `DELETE` right (0x00010000, the
//! generic `DELETE` access right in `winnt.h` of the
//! Windows SDK, `10.0.26100.0`) is added to the view flag
//! when opening a parent for deletion, and `KEY_SET_VALUE`
//! when opening a key to delete a value from.
//!
//! Licence: no reference behaviour is ported here; this is
//! a thin wrapper over the Win32 registry API, as in
//! `leftover_reads.rs` (BCU, Apache-2.0, for the reads).

use crate::error::PlatformError;
use crate::leftover_reads::RegistryKeyAddress;
use crate::registry_apps::open_key;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    KEY_SET_VALUE, REG_SAM_FLAGS, RegDeleteKeyExW, RegDeleteValueW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The generic `DELETE` access right, added to a view flag
/// when opening a parent key for deletion. `winnt.h`
/// (`10.0.26100.0`): `#define DELETE (0x00010000L)`.
const DELETE_RIGHT: REG_SAM_FLAGS = REG_SAM_FLAGS(0x0001_0000);

/// Delete one value of `address` (`None` is the default
/// value). Fails when the key or the value is not there,
/// or when Windows refuses the delete; the value then stays.
pub fn delete_registry_value(
    address: &RegistryKeyAddress,
    name: Option<&str>,
) -> Result<(), PlatformError> {
    let target = match name {
        Some(name) => format!(r"{}\{name}", address.full_path()),
        None => format!(r"{} (default)", address.full_path()),
    };
    let (subpath, view_flags) = address.open_path();
    let Some(open) = open_key(
        address.hive,
        &subpath,
        KEY_SET_VALUE | view_flags,
        &address.full_path(),
    )?
    else {
        return Err(PlatformError::new("delete registry value", target));
    };
    // `open` is closed by its `Drop`, on every path.
    let status = unsafe {
        let name_buffer = name.map(wide);
        let name_ptr = match name_buffer.as_deref() {
            Some(buffer) => windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            // A null name deletes the default value.
            None => windows::core::PCWSTR::null(),
        };
        // unsafe: RegDeleteValueW deletes the named value
        // of `open.0`; the name buffer outlives the call.
        // The handle is closed by `open`'s `Drop`.
        RegDeleteValueW(open.0, name_ptr)
    };
    match status {
        ERROR_SUCCESS => Ok(()),
        _ => Err(PlatformError::with_code(
            "delete registry value",
            target,
            status.0,
        )),
    }
}

/// Delete one subkey, `leaf`, of `parent`. The key is
/// deleted by name from the parent handle, so it must be
/// empty: subkeys and values must go first. Fails when the
/// parent or leaf is not there, or when Windows refuses
/// the delete; the leaf then stays.
pub fn delete_registry_subkey(
    parent: &RegistryKeyAddress,
    leaf: &str,
) -> Result<(), PlatformError> {
    let target = format!(r"{}\{leaf}", parent.full_path());
    let (subpath, view_flags) = parent.open_path();
    let Some(open) = open_key(
        parent.hive,
        &subpath,
        DELETE_RIGHT | view_flags,
        &parent.full_path(),
    )?
    else {
        return Err(PlatformError::new("delete registry subkey", target));
    };
    let buffer = wide(leaf);
    // unsafe: RegDeleteKeyExW deletes the named subkey of
    // `open.0`; the name buffer outlives the call. The
    // handle is closed by `open`'s `Drop`.
    let status = unsafe {
        RegDeleteKeyExW(
            open.0,
            windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            DELETE_RIGHT.0 | view_flags.0,
            None,
        )
    };
    match status {
        ERROR_SUCCESS => Ok(()),
        _ => Err(PlatformError::with_code(
            "delete registry subkey",
            target,
            status.0,
        )),
    }
}
