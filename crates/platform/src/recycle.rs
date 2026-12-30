//! Moving one entry to the Recycle Bin.
//!
//! Port of `Move-MoleItemToRecycleBin` in Mole's `lib/core/file_ops.ps1`
//! (line 559), using `SHFileOperationW` with `FO_DELETE` and
//! `FOF_ALLOWUNDO` — the same operation Mole's `ITransferSource`
//! `RecycleItem` performs, through the shell's own API instead of the
//! COM handler. `FOF_ALLOWUNDO` is the only flag that makes a delete
//! go to the Recycle Bin; without it the delete would be permanent.
//! There is no fallback: if the shell call fails or reports an
//! abort, this function returns an error and the entry stays put.
//! `safety` never calls `delete_entry` after a failed recycle.
//!
//! Difference from Mole: the desktop Recycle Bin icon refresh
//! (`SHUpdateRecycleBinIcon`) is not in the `windows` crate's
//! bindings for 0.62, and the Windows SDK's shell32 import library
//! has no entry for it, so the symbol cannot be linked. The icon
//! refreshes itself on the next shell refresh; it is cosmetic only.
//! Recorded here so it does not look like an oversight.
//!
//! Licence: Mole is GPL-3.0; this is a behaviour port.
//!
//! This module is a raw primitive. The only caller is `safety`,
//! which rechecks protection, whitelist and path identity, and
//! re-enumerates directory contents, before calling it. Nothing
//! here checks policy beyond the fixed-drive rule Mole enforces.

use crate::error::PlatformError;
use crate::final_path::is_link;
use crate::paths::normalize;
use crate::win32::{is_not_found, open_read_only, wide};
use windows::Win32::Foundation::HWND;
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;
use windows::Win32::UI::Shell::{
    FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, SHFILEOPSTRUCTW, SHFileOperationW,
};
use windows::core::PCWSTR;

/// Move `path` to the Recycle Bin. Refuses, leaving the entry in
/// place, when the path cannot be normalized, does not exist, is a
/// junction or symbolic link, or sits on anything other than a local
/// fixed drive. Fails when the shell refuses or aborts the
/// operation, or when the entry is still there afterwards — a
/// partial recycle is reported as a failure, never as success.
pub fn recycle(path: &str) -> Result<(), PlatformError> {
    let full = normalize(path)?;

    // Mole requires a local fixed drive (`DriveType.Fixed`). Anything
    // else — removable, network, CD-ROM, unknown — is refused, so a
    // network share is never recycled through a local bin.
    let root = drive_root(&full);
    let buffer = wide(root);
    // unsafe: GetDriveTypeW reads the drive type for `root`; the
    // buffer outlives the call.
    let drive_type = unsafe { GetDriveTypeW(PCWSTR::from_raw(buffer.as_ptr())) };
    if drive_type != DRIVE_FIXED {
        return Err(PlatformError::new("recycle", path));
    }

    // A link is never recycled: the shell would act on its target.
    // `is_link` returns `Ok(false)` for a missing path, so a missing
    // entry falls through to the shell call, which reports it.
    if is_link(&full)? {
        return Err(PlatformError::new("recycle link", path));
    }

    // SHFileOperationW takes a NUL-terminated UTF-16 path list,
    // each entry separated by a NUL and the whole list closed by a
    // second NUL. One entry here.
    let mut from = wide(&full);
    from.push(0);
    let mut op = SHFILEOPSTRUCTW {
        hwnd: HWND::default(),
        wFunc: FO_DELETE,
        pFrom: PCWSTR::from_raw(from.as_ptr()),
        pTo: PCWSTR::null(),
        fFlags: FOF_ALLOWUNDO.0 as u16 | FOF_NOCONFIRMATION.0 as u16 | FOF_NOERRORUI.0 as u16,
        fAnyOperationsAborted: windows::core::BOOL(0),
        hNameMappings: std::ptr::null_mut(),
        lpszProgressTitle: PCWSTR::null(),
    };
    // unsafe: SHFileOperationW reads `op` and its path buffer, and
    // writes `fAnyOperationsAborted`. Both outlive the call.
    let result = unsafe { SHFileOperationW(&mut op) };
    if result != 0 {
        return Err(PlatformError::with_code(
            "recycle",
            path,
            result.try_into().unwrap_or(u32::MAX),
        ));
    }
    if op.fAnyOperationsAborted.0 != 0 {
        return Err(PlatformError::new("recycle aborted", path));
    }

    // The shell reports success even when nothing moved; verify the
    // entry is gone, as Mole's `Recycle` does after `RecycleItem`.
    if entry_exists(&full) {
        return Err(PlatformError::new("recycle did not complete", path));
    }

    Ok(())
}

/// Whether `path` still exists, from an open-handle probe. A probe
/// that fails for any reason other than "not found" is treated as
/// "still there", so a verification failure is never read as a
/// completed recycle.
fn entry_exists(path: &str) -> bool {
    match open_read_only(path) {
        Ok(_) => true,
        Err(err) => !err.code().is_some_and(is_not_found),
    }
}

/// `X:\` for a normalized drive-letter path. Falls back to the first
/// three characters; `normalize` has already rejected anything
/// without that shape.
fn drive_root(full: &str) -> &str {
    &full[..3]
}
