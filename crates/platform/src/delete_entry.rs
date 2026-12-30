//! Deleting one entry through an open handle.
//!
//! Port of `Remove-TreeEntry` in Mole's `lib/core/file_ops.ps1`
//! (line 247). One entry only, never recursive: a folder is removed
//! with `RemoveDirectory` (non-recursive), so a folder that gained
//! entries since the walk fails and stays. The entry is opened
//! first and read through its handle; only then is it deleted.
//!
//! The read-only flag is cleared before the delete and restored if
//! the delete fails, matching `Remove-Item -Force`'s steps for a
//! file. A link is removed as a link: the entry is opened with
//! `FILE_FLAG_OPEN_REPARSE_POINT`, so `RemoveDirectoryW`/
//! `DeleteFileW` act on the link itself, never on its target.
//!
//! Licence: Mole is GPL-3.0; this is a behaviour port.
//!
//! This module is a raw primitive. The only caller is `safety`,
//! which rechecks protection, whitelist and path identity before
//! calling it. Nothing here checks policy.

use crate::error::PlatformError;
use crate::paths::normalize;
use crate::win32::{hresult_to_code, is_not_found, last_error_code, open_read_only, wide};
use windows::Win32::Storage::FileSystem::{
    DeleteFileW, FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_READONLY, FILE_FLAGS_AND_ATTRIBUTES,
    GetFileInformationByHandle, RemoveDirectoryW, SetFileAttributesW,
};
use windows::core::PCWSTR;

/// Delete one entry: a file, an empty directory, or a link (the link
/// itself only). Fails, leaving the entry in place, when the path
/// cannot be normalized, when it does not exist, when a directory
/// is not empty, or when the deletion itself fails.
///
/// The function is deliberately not idempotent about a missing
/// entry: Mole's `Remove-TreeEntry` throws when `GetAttributes`
/// fails, and a caller that expected an entry must learn it is gone.
/// Identity rechecking before a delete is `safety`'s job, which
/// takes a [`crate::file_identity::PathSnapshot`] and compares it
/// again just before calling this.
pub fn delete_entry(path: &str) -> Result<(), PlatformError> {
    let full = normalize(path)?;
    delete_normalized(&full, path)
}

/// Delete a path that is already normalized.
fn delete_normalized(full: &str, original: &str) -> Result<(), PlatformError> {
    // Read the entry through an open handle first: this proves it
    // exists and gives its kind. A link is opened as itself.
    let handle = match open_read_only(full) {
        Ok(handle) => handle,
        Err(err) => {
            if err.code().is_some_and(is_not_found) {
                return Err(PlatformError::new("delete entry", original));
            }
            return Err(err);
        }
    };
    // unsafe: GetFileInformationByHandle fills `info` from the
    // handle. The handle stays open until the block ends; the
    // values are copied out before it closes. `zeroed` is safe here
    // because the struct is fully overwritten by the call.
    let mut info = unsafe { std::mem::zeroed() };
    if unsafe { GetFileInformationByHandle(handle.raw(), &mut info) }.is_err() {
        return Err(PlatformError::with_code(
            "read entry attributes",
            original,
            last_error_code(),
        ));
    }
    // The handle is no longer needed once the attributes are read.
    drop(handle);

    let is_directory = (info.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY.0) != 0;
    let read_only = (info.dwFileAttributes & FILE_ATTRIBUTE_READONLY.0) != 0;
    let attributes = info.dwFileAttributes;

    if read_only {
        clear_read_only(full, original, attributes)?;
    }

    let result = if is_directory {
        // Non-recursive: a folder that gained entries after the
        // walk fails here, where `Remove-Item` without `-Recurse`
        // would have offered to delete them.
        // unsafe: RemoveDirectoryW deletes the directory at `full`.
        // The buffer outlives the call.
        let buffer = wide(full);
        unsafe { RemoveDirectoryW(PCWSTR::from_raw(buffer.as_ptr())) }
    } else {
        // unsafe: DeleteFileW deletes the file at `full`. The buffer
        // outlives the call.
        let buffer = wide(full);
        unsafe { DeleteFileW(PCWSTR::from_raw(buffer.as_ptr())) }
    };

    if let Err(err) = result {
        if read_only {
            // Restore the flag on a file that stayed, as
            // `Remove-Item -Force` does.
            restore_read_only(full, attributes);
        }
        return Err(PlatformError::with_code(
            "delete entry",
            original,
            hresult_to_code(err),
        ));
    }
    Ok(())
}

/// Clear the read-only bit, preserving every other attribute. Fails
/// the delete rather than deleting with the flag still set.
fn clear_read_only(full: &str, original: &str, attributes: u32) -> Result<(), PlatformError> {
    // unsafe: SetFileAttributesW writes the new attributes for `full`.
    // The buffer outlives the call.
    let buffer = wide(full);
    let ok = unsafe {
        SetFileAttributesW(
            PCWSTR::from_raw(buffer.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(attributes & !FILE_ATTRIBUTE_READONLY.0),
        )
    };
    if ok.is_err() {
        return Err(PlatformError::with_code(
            "clear read-only attribute",
            original,
            last_error_code(),
        ));
    }
    Ok(())
}

/// Restore the read-only bit after a failed delete. Best effort: if
/// the restore fails, the delete has already failed and the entry is
/// kept either way.
fn restore_read_only(full: &str, attributes: u32) {
    let buffer = wide(full);
    // unsafe: SetFileAttributesW restores the original attributes
    // for `full`. The result is ignored: the delete already failed.
    let _ = unsafe {
        SetFileAttributesW(
            PCWSTR::from_raw(buffer.as_ptr()),
            FILE_FLAGS_AND_ATTRIBUTES(attributes),
        )
    };
}
