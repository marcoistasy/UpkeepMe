//! Deleting one entry.
//!
//! Port of `Remove-TreeEntry` in Mole's `lib/core/file_ops.ps1`
//! (line 247). One entry only, never recursive: the deletion is
//! `SetFileInformationByHandle` with `FileDispositionInfoEx` and
//! `POSIX_SEMANTICS` on the open handle, so a folder that gained
//! entries since the walk fails and stays, and a link is deleted
//! as a link, never by its target.
//!
//! The entry is opened once, with `FLAGS_NO_FOLLOW` (`0x02200000`:
//! `FILE_FLAG_BACKUP_SEMANTICS` | `FILE_FLAG_OPEN_REPARSE_POINT`)
//! and `DELETE` plus `FILE_READ_ATTRIBUTES` (`0x80`), in the `\\?\`
//! form of the normalized path. The volume serial and 128-bit file
//! ID are read from that same handle with
//! `GetFileInformationByHandleEx` (`FileIdInfo`) and compared with
//! the `expected` identity the caller bound earlier; a mismatch
//! refuses the delete before any disposition runs, so a file
//! swapped for another of the same name is never hit. The
//! disposition then deletes through the same handle with
//! `DELETE` | `POSIX_SEMANTICS` | `IGNORE_READONLY_ATTRIBUTE`, so
//! the read-only flag needs no clearing or restoring and no
//! path-based delete runs. Opening without `DELETE` access is what
//! produced error 5 when a disposition was attempted on a
//! read-only handle. If the drive does not support
//! `FileDispositionInfoEx`, the call fails and the entry is kept.
//!
//! Licence: Mole is GPL-3.0; this is a behaviour port.
//!
//! This module is a raw primitive. The only caller is `safety`,
//! which rechecks protection, whitelist and path identity before
//! calling it. Nothing here checks policy.

use crate::error::PlatformError;
use crate::file_identity::FileIdentity;
use crate::paths::normalize;
use crate::win32::{delete_open_handle, is_not_found, open_for_delete, read_identity_and_link};

/// Delete one entry: a file, an empty directory, or a link (the
/// link itself only). `expected` is the volume serial and file ID
/// bound by [`crate::file_identity::snapshot`] for this path; the
/// identity read back from the open handle must match it exactly,
/// or the delete is refused and the entry stays. Fails, leaving
/// the entry in place, when the path cannot be normalized, when it
/// does not exist, when the handle's identity differs from
/// `expected`, or when the disposition itself fails (including a
/// directory that is not empty, or a drive without
/// `FileDispositionInfoEx` support).
///
/// The function is deliberately not idempotent about a missing
/// entry: Mole's `Remove-TreeEntry` throws when `GetAttributes`
/// fails, and a caller that expected an entry must learn it is
/// gone.
pub fn delete_entry(path: &str, expected: &FileIdentity) -> Result<(), PlatformError> {
    let full = normalize(path)?;
    let handle = match open_for_delete(&full) {
        Ok(handle) => handle,
        Err(err) => {
            if err.code().is_some_and(is_not_found) {
                return Err(PlatformError::new("delete entry", path));
            }
            return Err(err);
        }
    };
    // Identity check on the same handle the disposition will use.
    let (actual, _is_link) = read_identity_and_link(&handle, path)?;
    if &actual != expected {
        return Err(PlatformError::new(
            "delete entry",
            format!("{path} identity changed"),
        ));
    }
    delete_open_handle(&handle, path)
}
