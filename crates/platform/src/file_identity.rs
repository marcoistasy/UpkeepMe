//! Volume and file identity, and the whole ancestor chain.
//!
//! Port of `Get-MolePathSnapshot` and `Test-MolePathSnapshot` in
//! Mole's `lib/core/file_ops.ps1` (lines 32 and 93). Path spelling
//! alone cannot distinguish a directory replaced after a preview or
//! sizing, so every existing component is bound to its Windows
//! volume serial and file ID before measuring, and compared again
//! just before deleting (PLAN section 7, rule 8).
//!
//! Licence: Mole is GPL-3.0; this is a behaviour port, not a
//! translation of the PowerShell.

use crate::error::PlatformError;
use crate::paths::normalize;
use crate::win32::{hresult_to_code, open_read_only};
use windows::Win32::Storage::FileSystem::{
    FILE_ATTRIBUTE_REPARSE_POINT, GetFileInformationByHandle,
};

/// The identity of one path component: the volume serial number and
/// the 64-bit file ID from `FILE_ID_INFO` via
/// `GetFileInformationByHandle`. Two entries with the same
/// `(volume, file_id)` are the same file on the same volume.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct FileIdentity {
    pub volume: u32,
    pub file_id: u64,
}

/// One entry of a [`PathSnapshot`]: the normalized spelling of a
/// component and its identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdentityEntry {
    pub path: String,
    pub identity: FileIdentity,
}

/// A chain binding every existing component of a path, from the
/// drive root down to the leaf, to its [`FileIdentity`].
///
/// A snapshot is only ever a complete chain. If any component cannot
/// be opened or read, the whole snapshot fails, so a caller can never
/// act on a partial binding. `allow_leaf_link` records whether the
/// leaf itself was allowed to be a junction or symbolic link; every
/// other component is always refused when it is a link, because the
/// walk must never follow one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PathSnapshot {
    /// The normalized path this snapshot was taken of.
    pub path: String,
    /// One entry per component, in root-first order.
    pub entries: Vec<IdentityEntry>,
    /// Whether the leaf may be a link. `safety` recycles with this
    /// false (Mole passes `-AllowLeafLink:(-not $Recycle)`), because
    /// recycling a link through the shell would act on its target;
    /// deletion of a leaf link is allowed.
    pub allow_leaf_link: bool,
}

impl PathSnapshot {
    /// Whether this snapshot was taken with the leaf allowed to be a
    /// link.
    pub fn allow_leaf_link(&self) -> bool {
        self.allow_leaf_link
    }
}

/// Read the identity of one path component, opening it with
/// `FLAGS_NO_FOLLOW` (`0x02200000`: `FILE_FLAG_BACKUP_SEMANTICS` |
/// `FILE_FLAG_OPEN_REPARSE_POINT`), so a link is read as itself.
/// The returned `(identity, is_link)` pair
/// carries the `FILE_ATTRIBUTE_REPARSE_POINT` bit from
/// `GetFileInformationByHandle`.
fn read_component_identity(path: &str) -> Result<(FileIdentity, bool), PlatformError> {
    let handle = open_read_only(path)?;
    // unsafe: GetFileInformationByHandle fills `info` from the handle.
    // The handle stays open until `handle` drops at the end of this
    // function, after the values have been copied out. `zeroed` is
    // safe here because the struct is fully overwritten by the call.
    let mut info = unsafe { std::mem::zeroed() };
    if let Err(err) = unsafe { GetFileInformationByHandle(handle.raw(), &mut info) } {
        return Err(PlatformError::with_code(
            "read file identity",
            path,
            hresult_to_code(err),
        ));
    }
    let identity = FileIdentity {
        volume: info.dwVolumeSerialNumber,
        file_id: ((info.nFileIndexHigh as u64) << 32) | (info.nFileIndexLow as u64),
    };
    let is_link = (info.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0) != 0;
    Ok((identity, is_link))
}

/// Take a snapshot of `path` and every ancestor down to the drive
/// root. `allow_leaf_link` permits a leaf that is a junction or
/// symbolic link; a link anywhere above the leaf always fails, as
/// does any component that cannot be opened or read, a path that
/// cannot be normalized to a drive-letter path, and a path that does
/// not exist.
pub fn snapshot(path: &str, allow_leaf_link: bool) -> Result<PathSnapshot, PlatformError> {
    snapshot_of(path, allow_leaf_link)
}

fn snapshot_of(path: &str, allow_leaf_link: bool) -> Result<PathSnapshot, PlatformError> {
    let full = normalize(path)?;
    let mut entries: Vec<IdentityEntry> = Vec::new();
    let mut current: &str = &full;
    let mut leaf = true;
    loop {
        let (identity, is_link) = read_component_identity(current)?;
        if is_link && (!leaf || !allow_leaf_link) {
            return Err(PlatformError::new(
                "bind path identity",
                format!("{current} is a link"),
            ));
        }
        entries.push(IdentityEntry {
            path: current.to_owned(),
            identity,
        });
        let Some(parent) = parent_of(current) else {
            break;
        };
        current = parent;
        leaf = false;
    }
    entries.reverse();
    Ok(PathSnapshot {
        path: full,
        entries,
        allow_leaf_link,
    })
}

/// The parent of a normalized drive-letter path, or `None` for the
/// drive root itself (`C:\`). The drive root is kept with its
/// trailing separator, as Mole keeps it.
fn parent_of(path: &str) -> Option<&str> {
    if path.len() <= 3 {
        return None;
    }
    match path[3..].rfind('\\') {
        None => Some(&path[..3]),
        Some(0) => Some(&path[..3]),
        Some(cut) => Some(&path[..3 + cut]),
    }
}

/// Re-take a snapshot of `snapshot.path` with the same leaf-link
/// rule and compare the two chains. Returns `false` when the
/// re-take fails, the number of entries changed, or any entry's
/// identity changed. This is the "just before deleting" check:
/// a replaced directory or file is not the reviewed target.
pub fn snapshot_still_matches(snapshot: &PathSnapshot) -> bool {
    let now = match snapshot_of(snapshot.path.as_str(), snapshot.allow_leaf_link) {
        Ok(now) => now,
        Err(_) => return false,
    };
    if now.entries.len() != snapshot.entries.len() {
        return false;
    }
    now.entries
        .iter()
        .zip(snapshot.entries.iter())
        .all(|(a, b)| a.path == b.path && a.identity == b.identity)
}
