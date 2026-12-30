//! Shared Win32 handle helpers for the file wrappers.
//!
//! Every helper opens a file, reads what it needs and closes the
//! handle before returning. A failed open is reported as an error with
//! the Windows code; callers that must distinguish "does not exist"
//! from "cannot open" check `is_not_found` on the code.

use crate::error::PlatformError;
use windows::Win32::Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_READ,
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

/// Open `path` read-only, sharing everything, without following a
/// reparse point. Opening a junction this way reads the link itself
/// (its attributes and file ID), never its target. Returns `Err`
/// with the Windows code on failure; `FILE_FLAG_OPEN_REPARSE_POINT`
/// is what makes a link open as itself.
pub(crate) fn open_read_only(path: &str) -> Result<Handle, PlatformError> {
    open(path, true)
}

/// Open `path` read-only, sharing everything, following reparse
/// points. Used only by `final_path`, where the handle must refer to
/// the entry the path *leads to* so `GetFinalPathNameByHandle`
/// returns the target's spelling, not the link's.
pub(crate) fn open_following(path: &str) -> Result<Handle, PlatformError> {
    open(path, false)
}

fn open(path: &str, open_reparse_point: bool) -> Result<Handle, PlatformError> {
    let buffer = wide(path);
    // unsafe: CreateFileW opens `path` and returns its handle.
    // FILE_FLAG_OPEN_REPARSE_POINT makes a link open as itself;
    // without it the handle follows the link. The buffer outlives
    // the call.
    let mut flags = FILE_FLAG_BACKUP_SEMANTICS.0;
    if open_reparse_point {
        flags |= FILE_FLAG_OPEN_REPARSE_POINT.0;
    }
    let handle = unsafe {
        CreateFileW(
            PCWSTR::from_raw(buffer.as_ptr()),
            FILE_GENERIC_READ.0,
            windows::Win32::Storage::FileSystem::FILE_SHARE_MODE(
                FILE_SHARE_READ.0 | FILE_SHARE_WRITE.0 | FILE_SHARE_DELETE.0,
            ),
            None,
            OPEN_EXISTING,
            // FILE_FLAG_BACKUP_SEMANTICS is required to open a
            // directory at all on this machine (access denied
            // otherwise). Mole's C# identity reader uses the reparse
            // flag alone and its callers run as administrators;
            // the Rust wrapper is used by a normal user, so both
            // flags are needed here.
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

/// The Windows error code from the last Win32 call, as a `u32`.
pub(crate) fn last_error_code() -> u32 {
    // unsafe: reads the thread's last-error value set by the
    // preceding Win32 call.
    unsafe { GetLastError().0 }
}

/// Convert a UTF-16 unit slice (without a terminator) to an owned
/// `String`. Returns `Err` when the units are not valid UTF-16.
pub(crate) fn from_utf16(units: &[u16]) -> Result<String, PlatformError> {
    String::from_utf16(units).map_err(|_| PlatformError::new("decode UTF-16 path", ""))
}
