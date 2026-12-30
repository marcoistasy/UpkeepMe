//! Moving one entry to the Recycle Bin.
//!
//! Port of `Move-MoleItemToRecycleBin` in Mole's
//! `lib/core/file_ops.ps1` (line 559), through the shell's
//! `ITransferSource::RecycleItem`, exactly as Mole's
//! `RecycleOnly` does. That is a recycle-only operation: there
//! is no `FO_DELETE`/`SHFileOperationW` path, which could go
//! permanent without `FOF_ALLOWUNDO`, and no fallback to
//! `delete_entry` or any other deletion API when it fails.
//! `safety` never calls `delete_entry` after a failed recycle.
//!
//! How it works, following Mole: on an STA thread, create a
//! shell item for the path, take its parent, create the
//! Recycle Bin item (`::{645FF040-5081-101B-9F08-00AA002F954E}`),
//! bind the parent to an `ITransferSource` handler
//! (`D5E346A1-F753-4932-B403-4574800E2498`), and call
//! `RecycleItem`. Success requires both: `RecycleItem` returns
//! a recycled item (a failed call or an empty result is an
//! error), and the original path is gone afterwards. The
//! drive must be a local fixed drive (`DriveType.Fixed` in
//! Mole, `DRIVE_FIXED` here) and a link is refused, because
//! the shell would act on its target.
//!
//! Difference from Mole: `SHUpdateRecycleBinIcon` is not in
//! the `windows` 0.62 bindings, so the desktop icon refresh is
//! omitted (cosmetic only; the icon refreshes on the next shell
//! refresh). Recorded here so it does not look like an oversight.
//!
//! Licence: Mole is GPL-3.0; this is a behaviour port.
//!
//! This module is a raw primitive. The only caller is `safety`,
//! which rechecks protection, whitelist and path identity, and
//! re-enumerates directory contents, before calling it. Nothing
//! here checks policy beyond the fixed-drive and link rules.

use crate::error::PlatformError;
use crate::final_path::is_link;
use crate::paths::normalize;
use crate::win32::{is_not_found, open_read_only, wide};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows::Win32::System::WindowsProgramming::DRIVE_FIXED;
use windows::Win32::UI::Shell::{
    IShellItem, ITransferSource, SHCreateItemFromParsingName, SIGDN_DESKTOPABSOLUTEEDITING,
};
use windows::core::{GUID, PCWSTR};

const TRANSFER_BINDING_GUID: GUID = GUID::from_u128(0xd5e346a1_f753_4932_b403_4574800e2498);

/// Move `path` to the Recycle Bin. Refuses, leaving the entry in
/// place, when the path cannot be normalized, is a junction or
/// symbolic link, or sits on anything other than a local fixed
/// drive. Fails when the shell refuses the recycle, returns no
/// recycled item, or the entry is still there afterwards — a
/// partial recycle is reported as a failure, never as success.
pub fn recycle(path: &str) -> Result<(), PlatformError> {
    let full = normalize(path)?;

    // Mole requires a local fixed drive (`DriveType.Fixed`).
    // Anything else — removable, network, CD-ROM, unknown — is
    // refused, so a network share is never recycled through a
    // local bin.
    let root = drive_root(&full);
    let buffer = wide(root);
    // unsafe: GetDriveTypeW reads the drive type for `root`; the
    // buffer outlives the call.
    let drive_type = unsafe { GetDriveTypeW(PCWSTR::from_raw(buffer.as_ptr())) };
    if drive_type != DRIVE_FIXED {
        return Err(PlatformError::new("recycle", path));
    }

    // A link is never recycled: the shell would act on its target.
    // `is_link` returns `Ok(false)` for a missing path, so a
    // missing entry falls through to the shell call, which
    // reports it.
    if is_link(&full)? {
        return Err(PlatformError::new("recycle link", path));
    }

    // `RecycleItem` needs an STA apartment, as in Mole's
    // `RecycleOnly`, so run it on a dedicated thread and join it.
    let full_for_thread = full.clone();
    let outcome = std::thread::spawn(move || recycle_on_sta_thread(&full_for_thread))
        .join()
        .map_err(|_| PlatformError::new("recycle", path))?;
    outcome.map_err(|err| {
        if err == 0 {
            PlatformError::new("recycle", path)
        } else {
            PlatformError::with_code("recycle", path, err)
        }
    })
}

fn recycle_on_sta_thread(full: &str) -> Result<(), u32> {
    // unsafe: CoInitializeEx sets up the STA apartment for this
    // thread. `S_FALSE` means it was already initialised as an
    // STA, which is fine; anything else fails the recycle.
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if init != windows::core::HRESULT(0) && init != windows::core::HRESULT(1) {
        return Err(init.0 as u32);
    }
    let result = recycle_with_shell(full);
    // unsafe: CoUninitialize balances the successful
    // CoInitializeEx above.
    unsafe { CoUninitialize() };
    result
}

fn recycle_with_shell(full: &str) -> Result<(), u32> {
    // unsafe: SHCreateItemFromParsingName creates shell items for
    // the path, its parent and the Recycle Bin. All buffers
    // outlive the calls.
    let buffer = wide(full);
    let item: IShellItem = unsafe {
        SHCreateItemFromParsingName(PCWSTR::from_raw(buffer.as_ptr()), None)
            .map_err(|err| err.code().0 as u32)?
    };
    let parent = unsafe { item.GetParent().map_err(|err| err.code().0 as u32)? };
    let bin_buffer = wide("::{645FF040-5081-101B-9F08-00AA002F954E}");
    let bin: IShellItem = unsafe {
        SHCreateItemFromParsingName(PCWSTR::from_raw(bin_buffer.as_ptr()), None)
            .map_err(|err| err.code().0 as u32)?
    };
    let handler: ITransferSource = unsafe {
        parent
            .BindToHandler(None, &TRANSFER_BINDING_GUID)
            .map_err(|err| err.code().0 as u32)?
    };
    // unsafe: RecycleItem moves `item` into the bin and returns
    // the recycled item. The returned item is the proof the
    // operation happened; `safety` must not trust a bare
    // success code.
    let recycled = unsafe { handler.RecycleItem(&item, &bin, 0) };
    let Ok(recycled) = recycled else {
        return Err(0);
    };
    // A returned item whose display name cannot be read is not
    // proof either: Mole reads it back before returning success.
    if unsafe { recycled.GetDisplayName(SIGDN_DESKTOPABSOLUTEEDITING) }.is_err() {
        return Err(0);
    }
    // Mole's second check: the original path must be gone.
    if entry_exists(full) {
        return Err(0);
    }
    Ok(())
}

/// Whether `path` still exists, from an open-handle probe with
/// `FLAGS_NO_FOLLOW`, so a surviving link is seen as itself. A
/// probe that fails for any reason other than "not found" is
/// treated as "still there", so a verification failure is never
/// read as a completed recycle.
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
