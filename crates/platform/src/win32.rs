//! Shared Win32 handle helpers for the file wrappers.
//!
//! Every helper opens a file, reads what it needs and closes the
//! handle before returning. A failed open is reported as an error with
//! the Windows code; callers that must distinguish "does not exist"
//! from "cannot open" check `is_not_found` on the code.

use crate::error::PlatformError;
use crate::file_identity::FileIdentity;
use crate::paths::extended;
use windows::Win32::Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, DELETE, FILE_ATTRIBUTE_TAG_INFO, FILE_DISPOSITION_FLAG_DELETE,
    FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE, FILE_DISPOSITION_FLAG_POSIX_SEMANTICS,
    FILE_DISPOSITION_INFO_EX, FILE_DISPOSITION_INFO_EX_FLAGS, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_ID_INFO, FILE_READ_ATTRIBUTES, GetFileInformationByHandleEx,
    SetFileInformationByHandle,
};
use windows::Win32::Storage::FileSystem::{
    FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::core::PCWSTR;

/// A UTF-16 buffer with a terminating NUL, for `PCWSTR` parameters.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A handle owned by this module. Closes on drop, including the
/// `INVALID_HANDLE_VALUE` case, which `CloseHandle` rejects.
pub(crate) struct Handle(HANDLE);

impl Handle {
    /// The raw handle, for passing to Win32 functions.
    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        if self.0 != INVALID_HANDLE_VALUE {
            // unsafe: CloseHandle closes `self.0`. The value is not
            // reused after this; `Handle` is never copied.
            unsafe {
                let _ = CloseHandle(self.0);
            }
        }
    }
}

/// Whether a Windows error code means "the path does not exist":
/// `ERROR_FILE_NOT_FOUND` (2), `ERROR_PATH_NOT_FOUND` (3) or
/// `ERROR_NO_MORE_FILES` (18).
pub(crate) fn is_not_found(code: u32) -> bool {
    matches!(code, 2 | 3 | 18)
}

/// Flags for an open that must see the link itself: the
/// `0x02200000` of Mole's identity reader (`file_ops.ps1:57`),
/// which is `FILE_FLAG_BACKUP_SEMANTICS` (`0x02000000`) |
/// `FILE_FLAG_OPEN_REPARSE_POINT` (`0x00200000`).
/// `FILE_FLAG_BACKUP_SEMANTICS` is required on every PC to open a
/// directory at all, not just this one; Mole already sets it in
/// both of its `CreateFile` calls (`0x02200000` there, `0x02000000`
/// in `base.ps1:408`).
pub(crate) const FLAGS_NO_FOLLOW: u32 =
    FILE_FLAG_BACKUP_SEMANTICS.0 | FILE_FLAG_OPEN_REPARSE_POINT.0;

/// Flags for an open that must follow reparse points: the
/// `0x02000000` of Mole's final-path resolver (`base.ps1:408`),
/// `FILE_FLAG_BACKUP_SEMANTICS` alone.
pub(crate) const FLAGS_FOLLOW: u32 = FILE_FLAG_BACKUP_SEMANTICS.0;

/// Open `path` for reading its identity, link flag or final path,
/// sharing everything, without following a reparse point, with
/// `FLAGS_NO_FOLLOW` (`0x02200000`). Access is `FILE_READ_ATTRIBUTES`
/// (`0x80`) only: no data is read, as Mole's identity reader uses
/// `0x80`. Opening a junction this way reads the link itself, never
/// its target. Returns `Err` with the Windows code on failure.
pub(crate) fn open_read_only(path: &str) -> Result<Handle, PlatformError> {
    open(path, FLAGS_NO_FOLLOW, FILE_READ_ATTRIBUTES.0)
}

/// Open `path` for its final path, sharing everything, following
/// reparse points, with `FLAGS_FOLLOW` (`0x02000000`). Access is
/// `FILE_READ_ATTRIBUTES` (`0x80`) only. Used only by `final_path`,
/// where the handle must refer to the entry the path *leads to* so
/// `GetFinalPathNameByHandle` returns the target's spelling, not the
/// link's.
pub(crate) fn open_following(path: &str) -> Result<Handle, PlatformError> {
    open(path, FLAGS_FOLLOW, FILE_READ_ATTRIBUTES.0)
}

/// Open `path` for deletion, sharing everything, without following a
/// reparse point, with `FLAGS_NO_FOLLOW` (`0x02200000`). Access is
/// `DELETE` plus `FILE_READ_ATTRIBUTES` (`0x80`): the identity check
/// and the `SetFileInformationByHandle` disposition both need this
/// one handle, and opening without `DELETE` is what produced error 5
/// when the disposition was attempted on a read-only handle.
pub(crate) fn open_for_delete(path: &str) -> Result<Handle, PlatformError> {
    open(path, FLAGS_NO_FOLLOW, DELETE.0 | FILE_READ_ATTRIBUTES.0)
}

fn open(path: &str, flags: u32, access: u32) -> Result<Handle, PlatformError> {
    // Open the `\\?\` form of the (already normalized) path, so
    // Windows cannot reinterpret the spelling and long paths work.
    let buffer = wide(&extended(path));
    // unsafe: CreateFileW opens `path` and returns its handle.
    // `FILE_FLAG_OPEN_REPARSE_POINT` (in `flags` for
    // `open_read_only`) makes a link open as itself; without it
    // the handle follows the link. The buffer outlives the call.
    let handle = unsafe {
        CreateFileW(
            PCWSTR::from_raw(buffer.as_ptr()),
            access,
            windows::Win32::Storage::FileSystem::FILE_SHARE_MODE(
                FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0,
            ),
            None,
            OPEN_EXISTING,
            windows::Win32::Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES(flags),
            None,
        )
    };
    match handle {
        Ok(handle) => Ok(Handle(handle)),
        Err(err) => Err(PlatformError::with_code(
            "open file for reading",
            path,
            hresult_to_code(err),
        )),
    }
}

/// Read the identity and link flag of an open handle with
/// `GetFileInformationByHandleEx`: `FileIdInfo` gives the 64-bit
/// volume serial and the 128-bit file ID, and `FileAttributeTagInfo`
/// gives the attributes, including the reparse-point bit. Returns
/// `(identity, is_link)`.
pub(crate) fn read_identity_and_link(
    handle: &Handle,
    path: &str,
) -> Result<(FileIdentity, bool), PlatformError> {
    // unsafe: GetFileInformationByHandleEx fills `info` from the
    // handle. The handle stays open for the whole call.
    let mut info = FILE_ID_INFO::default();
    if let Err(err) = unsafe {
        GetFileInformationByHandleEx(
            handle.raw(),
            windows::Win32::Storage::FileSystem::FileIdInfo,
            std::ptr::from_mut(&mut info).cast(),
            std::mem::size_of::<FILE_ID_INFO>() as u32,
        )
    } {
        return Err(PlatformError::with_code(
            "read file identity",
            path,
            hresult_to_code(err),
        ));
    }
    // unsafe: second Ex call for the attributes on the same handle.
    let mut attrs = FILE_ATTRIBUTE_TAG_INFO::default();
    if let Err(err) = unsafe {
        GetFileInformationByHandleEx(
            handle.raw(),
            windows::Win32::Storage::FileSystem::FileAttributeTagInfo,
            std::ptr::from_mut(&mut attrs).cast(),
            std::mem::size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32,
        )
    } {
        return Err(PlatformError::with_code(
            "read file identity",
            path,
            hresult_to_code(err),
        ));
    }
    Ok((
        FileIdentity {
            volume: info.VolumeSerialNumber,
            file_id: info.FileId.Identifier,
        },
        (attrs.FileAttributes
            & windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT.0)
            != 0,
    ))
}

/// Delete the entry behind an open `DELETE` handle with
/// `SetFileInformationByHandle` and `FileDispositionInfoEx`:
/// `DELETE` | `POSIX_SEMANTICS` | `IGNORE_READONLY_ATTRIBUTE`.
/// POSIX semantics delete the entry itself (a link, not its target)
/// and refuse a non-empty directory, and the read-only flag is
/// ignored by the disposition, so no path-based delete and no
/// read-only clearing or restoring is needed. If the drive does
/// not support this, the call fails and the entry is kept.
pub(crate) fn delete_open_handle(handle: &Handle, path: &str) -> Result<(), PlatformError> {
    let flags: FILE_DISPOSITION_INFO_EX_FLAGS = FILE_DISPOSITION_INFO_EX_FLAGS(
        FILE_DISPOSITION_FLAG_DELETE.0
            | FILE_DISPOSITION_FLAG_POSIX_SEMANTICS.0
            | FILE_DISPOSITION_FLAG_IGNORE_READONLY_ATTRIBUTE.0,
    );
    let info = FILE_DISPOSITION_INFO_EX { Flags: flags };
    // unsafe: SetFileInformationByHandle marks the entry behind
    // `handle` for deletion; it stays in place until the handle
    // closes, which the caller's drop does after this returns.
    if let Err(err) = unsafe {
        SetFileInformationByHandle(
            handle.raw(),
            windows::Win32::Storage::FileSystem::FileDispositionInfoEx,
            std::ptr::from_ref(&info).cast(),
            std::mem::size_of::<FILE_DISPOSITION_INFO_EX>() as u32,
        )
    } {
        return Err(PlatformError::with_code(
            "delete entry",
            path,
            hresult_to_code(err),
        ));
    }
    Ok(())
}

/// The Win32 error code carried by a `windows::core::Error`, as a
/// `u32`. `Error::code()` returns an `HRESULT`. For the failures
/// these wrappers report, the error was raised by
/// `HRESULT_FROM_WIN32`, so the low 16 bits are the Win32 code
/// and the high word is `0x8007`. Other `HRESULT`s are returned
/// unchanged.
pub(crate) fn hresult_to_code(err: windows::core::Error) -> u32 {
    let hr = err.code().0 as u32;
    if hr & 0xFFFF_0000 == 0x8007_0000 {
        hr & 0xFFFF
    } else {
        hr
    }
}

/// Convert a UTF-16 unit slice (without a terminator) to an owned
/// `String`. Returns `Err` when the units are not valid UTF-16.
pub(crate) fn from_utf16(units: &[u16]) -> Result<String, PlatformError> {
    String::from_utf16(units).map_err(|_| PlatformError::new("decode UTF-16 path", ""))
}
