//! The final path the filesystem actually uses for a path.
//!
//! Port of `Resolve-MoleExistingPathInfo` and `Resolve-SafePath` in
//! Mole's `lib/core/base.ps1` (lines 386 and 860).
//!
//! `Path::GetFullPath` normalizes 8.3 and trailing-dot spellings, but a
//! junction or symbolic link can still lead to a different tree, so
//! the final path comes from `GetFinalPathNameByHandle` on an open
//! handle. The result has three states, because each needs a
//! different answer from the caller:
//!
//! - `NotFound`: no such path. Callers keep the lexical answer, so
//!   planning for a not-yet-existing candidate still works.
//! - `Resolved(path)`: the final spelling, folded back from the
//!   `\\?\` form to the drive-letter (or UNC) shape.
//! - `Unresolvable`: the path exists but its final path could not be
//!   read. The path could name any target, so callers must refuse it
//!   rather than guess. `safety` treats this as protected.
//!
//! Licence: Mole is GPL-3.0; this is a behaviour port.

use crate::error::PlatformError;
use crate::paths::{fold_prefix, normalize};
use crate::win32::{
    Handle, from_utf16, hresult_to_code, is_not_found, open_following, open_read_only,
};
use windows::Win32::Storage::FileSystem::{
    GETFINALPATHNAMEBYHANDLE_FLAGS, GetFinalPathNameByHandleW,
};

/// The three states of a final-path lookup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolvedPath {
    /// No such path. Keep the lexical answer.
    NotFound,
    /// The final spelling, folded back from `\\?\` form.
    Resolved(String),
    /// The path exists but cannot be resolved. Refuse it.
    Unresolvable,
}

/// Resolve `path` to its final spelling, or report that it does not
/// exist, or that it exists but cannot be resolved. The path is
/// lexically normalized first (see [`crate::paths`]), so an 8.3 or
/// trailing-dot spelling of an existing target resolves to the same
/// final path as the long spelling.
pub fn final_path(path: &str) -> Result<ResolvedPath, PlatformError> {
    let full = normalize(path)?;
    resolve_existing(&full)
}

/// Resolve an already-normalized path. Split out so callers that have
/// already normalized (for example, a snapshot's path) do not pay for
/// the normalization twice.
fn resolve_existing(full: &str) -> Result<ResolvedPath, PlatformError> {
    // Follow reparse points with `FLAGS_FOLLOW` (`0x02000000`:
    // `FILE_FLAG_BACKUP_SEMANTICS` only): the handle must refer to
    // the entry the path leads to, or GetFinalPathNameByHandle
    // returns the link's own spelling. Mole's resolver uses the
    // same `0x02000000` for the same reason.
    let handle = match open_following(full) {
        Ok(handle) => handle,
        Err(err) => {
            // A failed open is not proof of absence: a sharing
            // violation or a denied open means the path may exist
            // but cannot be read. Only a not-found code is NotFound.
            return if err.code().is_some_and(is_not_found) {
                Ok(ResolvedPath::NotFound)
            } else {
                Ok(ResolvedPath::Unresolvable)
            };
        }
    };
    // GetFinalPathNameByHandle returns the length it needs when the
    // buffer is too small; grow once and retry, as Mole does. A
    // return of 0 means the call failed: the path was opened, so it
    // exists but cannot be resolved.
    let mut buffer: Vec<u16> = vec![0; 512];
    let size = query_final_path(&handle, &mut buffer);
    if size == 0 {
        return Ok(ResolvedPath::Unresolvable);
    }
    if (size as usize) >= buffer.len() {
        let mut grown: Vec<u16> = vec![0; size as usize + 1];
        let size = query_final_path(&handle, &mut grown);
        if size == 0 || (size as usize) >= grown.len() {
            return Ok(ResolvedPath::Unresolvable);
        }
        return fold(resolved_string(&grown, size, full)?);
    }
    fold(resolved_string(&buffer, size, full)?)
}

/// One `GetFinalPathNameByHandle` call on an open handle. Returns the
/// number of UTF-16 units written, including the terminator, or 0 on
/// failure. A failed call makes the path unresolvable, never "not
/// found": the handle was opened, so the path exists.
fn query_final_path(handle: &Handle, buffer: &mut [u16]) -> u32 {
    // unsafe: GetFinalPathNameByHandleW writes through `buffer` and
    // reports how many UTF-16 units it used. The handle stays open
    // while the call runs; `buffer` is a Vec kept alive here.
    unsafe { GetFinalPathNameByHandleW(handle.raw(), buffer, GETFINALPATHNAMEBYHANDLE_FLAGS(0)) }
}

/// Take the first `size` units from a successful
/// `GetFinalPathNameByHandle` buffer. `size` is the number of
/// characters written, excluding the terminator (verified on this
/// machine: a 101-character path returns 101, and the buffer's last
/// unit is the final character, not a NUL).
fn resolved_string(buffer: &[u16], size: u32, path: &str) -> Result<String, PlatformError> {
    let count = size as usize;
    let units = buffer.get(..count).unwrap_or(&[]);
    from_utf16(units).map_err(|_| PlatformError::new("resolve final path", path))
}

/// Fold the `\\?\` form returned by `GetFinalPathNameByHandle` back
/// to the ordinary spelling.
fn fold(resolved: String) -> Result<ResolvedPath, PlatformError> {
    match fold_prefix(&resolved) {
        Some(folded) => Ok(ResolvedPath::Resolved(folded)),
        None => Err(PlatformError::new("resolve final path", resolved)),
    }
}

/// Lexically normalize `path` and, when it exists, resolve it to its
/// final spelling. Port of `Resolve-SafePath`: a not-found path
/// returns its normalized spelling; a path that exists but cannot be
/// resolved returns `Err`, so the caller refuses it instead of
/// treating it as missing.
pub fn resolve_safe(path: &str) -> Result<String, PlatformError> {
    let full = normalize(path)?;
    match final_path(&full)? {
        ResolvedPath::NotFound => Ok(full),
        ResolvedPath::Resolved(resolved) => Ok(resolved),
        ResolvedPath::Unresolvable => Err(PlatformError::new("resolve final path", path)),
    }
}

/// Whether `path` is a junction or symbolic link: the
/// `FILE_ATTRIBUTE_REPARSE_POINT` bit on the entry itself. The entry
/// is opened with `FLAGS_NO_FOLLOW` (`0x02200000`), so a junction is
/// judged as itself, never by its target. Port of `Test-IsReparsePoint`
/// in Mole's `lib/core/file_ops.ps1` (line 164), which reads
/// `Get-Item -Force` attributes. A missing path is not a link: the
/// caller gets `Ok(false)`, and a path that exists but cannot be
/// opened is an `Err`, so "cannot tell" is never read as "not a
/// link".
pub fn is_link(path: &str) -> Result<bool, PlatformError> {
    let full = normalize(path)?;
    match open_read_only(&full) {
        Ok(handle) => {
            // unsafe: GetFileInformationByHandle fills `info` from the
            // handle, which stays open until `handle` drops.
            // `zeroed` is safe here because the struct is fully
            // overwritten by the call.
            let mut info = unsafe { std::mem::zeroed() };
            match unsafe {
                windows::Win32::Storage::FileSystem::GetFileInformationByHandle(
                    handle.raw(),
                    &mut info,
                )
            } {
                Ok(()) => Ok((info.dwFileAttributes
                    & windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT.0)
                    != 0),
                Err(err) => Err(PlatformError::with_code(
                    "read link attribute",
                    path,
                    hresult_to_code(err),
                )),
            }
        }
        Err(err) => {
            if err.code().is_some_and(is_not_found) {
                Ok(false)
            } else {
                Err(err)
            }
        }
    }
}
