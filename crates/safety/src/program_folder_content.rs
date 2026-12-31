//! Whether a program folder holds only one app's files.
//!
//! Port of `Test-MoleInstallContentFree` in
//! `ref/mole/bin/uninstall.ps1` (line 148). Mole is GPL-3.0;
//! this is a behaviour port. The check inspects the folder
//! root and its immediate child directories only, never
//! grandchildren. Uncertainty retains the folder: any
//! enumeration error, any reparse point, a snapshot change
//! during the walk, or a name or file type that suggests the
//! folder also holds a game library, save data or a virtual
//! disk refuses. The limits are Mole's: more than 4,096
//! entries, a queue of 257 folders, or more than 2,000 ms
//! refuses. Reaching a limit refuses rather than guessing
//! from a partial walk.

use crate::lexical::fold_case;
use std::path::Path;
use std::time::{Duration, Instant};

/// Mole's entry limit: the 4,097th entry refuses.
pub const MAX_CONTENT_ENTRIES: usize = 4096;
/// Mole's folder limit: the queue holds the root plus at
/// most 256 child directories.
pub const MAX_CONTENT_FOLDERS: usize = 257;
/// Mole's time limit, in milliseconds.
pub const MAX_CONTENT_MILLIS: u128 = 2000;

/// Why a folder's contents do not prove it holds only one app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContentRefusal {
    /// An entry, folder or time limit was reached.
    LimitExceeded,
    /// An entry is a junction or symbolic link.
    ReparsePoint {
        /// The link's path.
        path: String,
    },
    /// A child directory is named like game or save data.
    GameFolder {
        /// The directory name, as read.
        name: String,
    },
    /// A file is named or typed like a game library record or
    /// a virtual disk.
    MediaFile {
        /// The file name, as read.
        name: String,
    },
    /// The folder's identity changed while it was being
    /// inspected, so the listing may not describe it.
    SnapshotChanged {
        /// The folder whose snapshot changed.
        path: String,
    },
    /// A folder or entry could not be read.
    ReadError {
        /// The path that could not be read.
        path: String,
    },
}

/// Child-directory names that mark a game or save library,
/// from `Test-MoleInstallContentFree` (9 names, including
/// `steamapps`).
const GAME_FOLDER_NAMES: [&str; 9] = [
    "roms",
    "saves",
    "savegames",
    "states",
    "bios",
    "games",
    "gog games",
    "steamapps",
    ".egstore",
];

/// File names that mark a game library record.
const GAME_RECORD_NAMES: [&str; 2] = ["galaxy-2.0.db", "libraryfolder.vdf"];

/// Virtual-disk extensions, whatever the file's name.
const VIRTUAL_DISK_EXTENSIONS: [&str; 4] = [".vhdx", ".vhd", ".vmdk", ".vdi"];

/// Check `path` (a directory) the way
/// `Test-MoleInstallContentFree` does, returning the specific
/// reason when it refuses.
pub fn check_content_free(path: &str) -> Result<(), ContentRefusal> {
    let clock = Instant::now();
    let mut folders: Vec<String> = vec![path.to_owned()];
    let mut entries: usize = 0;
    let mut index: usize = 0;
    while index < folders.len() {
        let folder = folders[index].clone();
        let snapshot =
            platform::snapshot(&folder, false).map_err(|_| ContentRefusal::ReadError {
                path: folder.clone(),
            })?;
        let read = std::fs::read_dir(&folder).map_err(|_| ContentRefusal::ReadError {
            path: folder.clone(),
        })?;
        for item in read {
            let item = item.map_err(|_| ContentRefusal::ReadError {
                path: folder.clone(),
            })?;
            entries += 1;
            if entries > MAX_CONTENT_ENTRIES || clock.elapsed().as_millis() > MAX_CONTENT_MILLIS {
                return Err(ContentRefusal::LimitExceeded);
            }
            let child_path = item.path().to_string_lossy().into_owned();
            let metadata =
                std::fs::symlink_metadata(&child_path).map_err(|_| ContentRefusal::ReadError {
                    path: child_path.clone(),
                })?;
            let Some(name) = item.file_name().to_str().map(str::to_owned) else {
                return Err(ContentRefusal::ReadError {
                    path: child_path.clone(),
                });
            };
            if metadata.file_type().is_symlink() {
                return Err(ContentRefusal::ReparsePoint { path: child_path });
            }
            if metadata.is_dir() {
                if GAME_FOLDER_NAMES.contains(&fold_case(&name).as_str()) {
                    return Err(ContentRefusal::GameFolder { name });
                }
                if index == 0 {
                    if folders.len() >= MAX_CONTENT_FOLDERS {
                        return Err(ContentRefusal::LimitExceeded);
                    }
                    folders.push(child_path);
                }
            } else if is_game_or_disk_file(&name) {
                return Err(ContentRefusal::MediaFile { name });
            }
        }
        if !platform::snapshot_still_matches(&snapshot) {
            return Err(ContentRefusal::SnapshotChanged { path: folder });
        }
        index += 1;
    }
    if clock.elapsed() > Duration::from_millis(MAX_CONTENT_MILLIS as u64) {
        return Err(ContentRefusal::LimitExceeded);
    }
    Ok(())
}

fn is_game_or_disk_file(name: &str) -> bool {
    let folded = fold_case(name);
    if folded.starts_with("goggame-") && folded.ends_with(".info") {
        return true;
    }
    if GAME_RECORD_NAMES.contains(&folded.as_str()) {
        return true;
    }
    Path::new(name)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            VIRTUAL_DISK_EXTENSIONS
                .iter()
                .any(|candidate| fold_case(candidate) == format!(".{}", fold_case(ext)))
        })
}
