//! UpkeepMe's own app-list cache: one fixed file under
//! `%LOCALAPPDATA%\UpkeepMe`.
//!
//! PLAN section 7, rule 1 says only `safety` may change a
//! file. The app list is slow to build, so a copy is kept to
//! show at the next start. This module writes that copy and
//! nothing else. The caller gives text and never a path, so
//! the function cannot be pointed at another file.
//!
//! The text is written to a temporary file beside the cache
//! and then swapped in, so a crash leaves the old copy or the
//! new one and never half of each. A link at the file, at the
//! temporary file or at any folder above them refuses.

use std::fs::OpenOptions;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use crate::RefusalReason;
use crate::locations::SystemLocations;
use crate::op_log_write::assert_safe_log_path;

/// The largest cache read or written. A list of 5,000 apps
/// takes about 3 MB.
pub const MAX_APP_CACHE_BYTES: usize = 16 * 1024 * 1024;

const FOLDER_NAME: &str = "UpkeepMe";
const FILE_NAME: &str = "app-list.json";
const TEMPORARY_NAME: &str = "app-list.json.new";

/// Why the cache could not be read or written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppCacheError {
    pub operation: &'static str,
    pub target: String,
    pub detail: String,
}

impl std::fmt::Display for AppCacheError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}): {}", self.operation, self.target, self.detail)
    }
}

impl std::error::Error for AppCacheError {}

/// The one cache file. Its folder is always the real Local
/// AppData folder in production.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppCacheFile {
    folder: PathBuf,
}

impl AppCacheFile {
    /// The cache in the current user's Local AppData folder.
    pub fn from_system() -> Result<Self, RefusalReason> {
        let locations = SystemLocations::from_env()?;
        Ok(Self {
            folder: Path::new(&locations.local_appdata).join(FOLDER_NAME),
        })
    }

    /// A cache under a folder the test made.
    #[cfg(test)]
    pub(crate) fn for_test(local_appdata: &Path) -> Self {
        Self {
            folder: local_appdata.join(FOLDER_NAME),
        }
    }

    /// The cache file's path, for messages and tests.
    pub fn path(&self) -> PathBuf {
        self.folder.join(FILE_NAME)
    }

    /// The cached text. `Ok(None)` when there is no cache yet.
    pub fn read(&self) -> Result<Option<String>, AppCacheError> {
        let path = self.path();
        refuse_unsafe(&path)?;
        let file = match std::fs::File::open(&path) {
            Ok(file) => file,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(err) => return Err(failed("read app cache", &path, &err)),
        };
        // Read one byte past the limit to notice a larger file
        // without loading all of it.
        let mut bytes = Vec::new();
        file.take(MAX_APP_CACHE_BYTES as u64 + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| failed("read app cache", &path, &err))?;
        if bytes.len() > MAX_APP_CACHE_BYTES {
            return Err(too_large("read app cache", &path));
        }
        String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| AppCacheError {
                operation: "read app cache",
                target: path.display().to_string(),
                detail: "not valid UTF-8".to_owned(),
            })
    }

    /// Replace the cached text.
    ///
    /// This is the only function in the crate that swaps in a
    /// new file, and both paths are fixed above. A leftover
    /// temporary file from a crash is overwritten next time.
    #[allow(clippy::disallowed_methods)]
    pub fn write(&self, text: &str) -> Result<(), AppCacheError> {
        let path = self.path();
        let temporary = self.folder.join(TEMPORARY_NAME);
        if text.len() > MAX_APP_CACHE_BYTES {
            return Err(too_large("write app cache", &path));
        }
        refuse_unsafe(&path)?;
        refuse_unsafe(&temporary)?;
        std::fs::create_dir_all(&self.folder)
            .map_err(|err| failed("create app cache folder", &self.folder, &err))?;
        // Checked again now that the folder exists.
        refuse_unsafe(&temporary)?;
        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(&temporary)
            .map_err(|err| failed("write app cache", &temporary, &err))?;
        file.write_all(text.as_bytes())
            .and_then(|()| file.sync_all())
            .map_err(|err| failed("write app cache", &temporary, &err))?;
        drop(file);
        refuse_unsafe(&path)?;
        std::fs::rename(&temporary, &path).map_err(|err| failed("replace app cache", &path, &err))
    }
}

/// The same rule as the operation log: refuse a relative
/// path, a folder at the file's place, a link, or anything
/// below a link.
fn refuse_unsafe(path: &Path) -> Result<(), AppCacheError> {
    assert_safe_log_path(path).map_err(|err| AppCacheError {
        operation: "check app cache path",
        target: err.target,
        detail: err.detail.replace("log ", "cache "),
    })
}

fn failed(operation: &'static str, path: &Path, err: &std::io::Error) -> AppCacheError {
    AppCacheError {
        operation,
        target: path.display().to_string(),
        detail: match err.raw_os_error() {
            Some(code) => format!("Windows error {code}"),
            None => err.kind().to_string(),
        },
    }
}

fn too_large(operation: &'static str, path: &Path) -> AppCacheError {
    AppCacheError {
        operation,
        target: path.display().to_string(),
        detail: format!("larger than {MAX_APP_CACHE_BYTES} bytes"),
    }
}
