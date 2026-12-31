//! Read-only logical drive enumeration, for the
//! unregistered-app scan's extra roots. Port of
//! `DriveInfo.GetDrives()` in `DirectoryFactory`
//! (BCU, Apache-2.0), through the `windows` crate
//! instead of starting a program.

use crate::error::PlatformError;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};

/// A logical drive's kind, from `GetDriveTypeW`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DriveKind {
    Fixed,
    Removable,
    Network,
    Other,
}

/// One logical drive: its root and its kind.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LogicalDrive {
    pub root: String,
    pub kind: DriveKind,
}

/// Every logical drive, in letter order. A failed
/// enumeration is an error, not an empty list.
pub fn logical_drives() -> Result<Vec<LogicalDrive>, PlatformError> {
    let mask = unsafe { GetLogicalDrives() };
    if mask == 0 {
        return Err(PlatformError::new(
            "enumerate logical drives",
            "drive letters",
        ));
    }
    let mut drives = Vec::new();
    for (index, letter) in (b'A'..=b'Z').enumerate() {
        if mask & (1u32 << index) == 0 {
            continue;
        }
        let root = format!("{}:\\", letter as char);
        let buffer: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
        // unsafe: GetDriveTypeW reads `buffer`, which
        // outlives the call.
        let kind = match unsafe { GetDriveTypeW(windows::core::PCWSTR::from_raw(buffer.as_ptr())) }
        {
            3 => DriveKind::Fixed,
            2 => DriveKind::Removable,
            4 => DriveKind::Network,
            _ => DriveKind::Other,
        };
        drives.push(LogicalDrive { root, kind });
    }
    Ok(drives)
}
