//! Writing and reading the operation log: PLAN section 7, rule 13.
//!
//! The record format, escaping and timestamp live in [`crate::op_log`];
//! this module only touches the file: safety-checking the path,
//! appending with Mole's short retries, rotating at 5 MB, and
//! reading records back, skipping and counting damaged lines.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;

use crate::op_log::{
    LogError, MAX_LOG_BYTES, OperationRecord, format_record, io_error, parse_record_line,
};

/// The operation log for one run: a file and a run ID. Every
/// append that cannot be written is counted here, so the
/// caller can tell a record was lost even though the
/// removal itself went ahead.
pub struct OperationLog {
    path: PathBuf,
    run_id: String,
    lost: Mutex<usize>,
}

impl OperationLog {
    /// A log at `path` for runs identified by `run_id`.
    pub fn new(path: impl Into<PathBuf>, run_id: impl Into<String>) -> Self {
        Self {
            path: path.into(),
            run_id: run_id.into(),
            lost: Mutex::new(0),
        }
    }

    /// The log file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The run ID stamped on records.
    pub fn run_id(&self) -> &str {
        &self.run_id
    }

    /// How many records could not be written.
    pub fn lost_records(&self) -> usize {
        self.lost.lock().map_or(0, |guard| *guard)
    }

    /// Append one record, creating the parent directory when
    /// needed and rotating first when the file is over the
    /// limit. A failed rotation still writes the record. A
    /// write that fails after the short retries is counted
    /// in [`Self::lost_records`] and reported as an error;
    /// the caller must not fail the removal over it.
    pub fn append(&self, record: &OperationRecord) -> Result<(), LogError> {
        // Every failure, including an unsafe path, counts as a
        // lost record: the caller must be told, however the
        // write failed.
        match self.append_inner(record) {
            Ok(()) => Ok(()),
            Err(err) => {
                if let Ok(mut guard) = self.lost.lock() {
                    *guard += 1;
                }
                Err(err)
            }
        }
    }

    fn append_inner(&self, record: &OperationRecord) -> Result<(), LogError> {
        assert_safe_log_path(&self.path)?;
        if let Some(parent) = self.path.parent()
            && !parent.as_os_str().is_empty()
            && !parent.exists()
        {
            std::fs::create_dir_all(parent)
                .map_err(|err| io_error("create operation log directory", parent, err))?;
        }
        assert_safe_log_path(&self.path)?;
        // A failed rotation must not lose the record: keep
        // writing to the over-limit file instead.
        let _ = rotate_if_needed(&self.path);
        let mut text = String::new();
        if needs_leading_break(&self.path) {
            // The existing log does not end in a line break,
            // so start this record on a new line instead of
            // gluing it onto the last one.
            text.push_str("\r\n");
        }
        text.push_str(&format_record(record));
        text.push_str("\r\n");
        append_text(&self.path, &text)
    }
}

/// The operation log's file under a user profile: the same
/// place [`crate::removal::RemovalContext::from_real`] uses,
/// so uninstall records and removal records share one file.
pub fn operation_log_path_for_profile(profile: &str) -> PathBuf {
    PathBuf::from(profile)
        .join(".config")
        .join("upkeepme")
        .join("operations.log")
}

/// The operation log's file for the current user, from
/// `USERPROFILE`. `None` when the variable is missing or
/// empty: the caller then writes no record instead of
/// guessing a place.
pub fn operation_log_path() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .filter(|value| !value.is_empty())
        .map(|value| operation_log_path_for_profile(&value.to_string_lossy()))
}

/// Refuse a log path that is empty, relative, a folder, a
/// link, or below a link. Every existing ancestor is checked
/// with no-follow metadata, so a junction anywhere above the
/// file refuses, and the file itself is refused when it is a
/// link or a directory. A component that cannot be read for
/// a reason other than not existing refuses too.
pub fn assert_safe_log_path(path: &Path) -> Result<(), LogError> {
    if path.as_os_str().is_empty() {
        return Err(LogError {
            operation: "check operation log path",
            target: String::new(),
            detail: "empty log path".to_owned(),
        });
    }
    if !path.is_absolute() {
        return Err(LogError {
            operation: "check operation log path",
            target: path.display().to_string(),
            detail: "log path is not absolute".to_owned(),
        });
    }
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        match std::fs::symlink_metadata(ancestor) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(LogError {
                        operation: "check operation log path",
                        target: ancestor.display().to_string(),
                        detail: "log path is or is below a link".to_owned(),
                    });
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(io_error("check operation log path", ancestor, err)),
        }
    }
    if let Ok(metadata) = std::fs::symlink_metadata(path)
        && metadata.is_dir()
    {
        return Err(LogError {
            operation: "check operation log path",
            target: path.display().to_string(),
            detail: "directory at log file path".to_owned(),
        });
    }
    Ok(())
}

/// Append `text`, retrying a failed write up to five times
/// with a short, growing pause (20, 40, 60, 80 ms), as Mole
/// retries a sharing violation. The safety check runs before
/// every attempt; an unsafe path fails at once.
fn append_text(path: &Path, text: &str) -> Result<(), LogError> {
    for attempt in 1..=5u64 {
        assert_safe_log_path(path)?;
        match OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .and_then(|mut file| file.write_all(text.as_bytes()))
        {
            Ok(()) => return Ok(()),
            Err(err) => {
                if attempt == 5 {
                    return Err(io_error("append operation log record", path, err));
                }
                std::thread::sleep(Duration::from_millis(20 * attempt));
            }
        }
    }
    Err(LogError {
        operation: "append operation log record",
        target: path.display().to_string(),
        detail: "retries exhausted".to_owned(),
    })
}

/// Rotate the log to `<log>.old` when it is strictly over
/// the limit, overwriting any previous `.old`: there is one
/// rotated file, never a growing set. The destination is
/// safety-checked first, so a link or folder at `.old`
/// makes the rotation fail instead of following it.
///
/// This is the one place in the crate that renames a file,
/// and it is allowed to, for one reason: it moves only this
/// crate's own operation log, never a removal target, a user
/// file, or anything the door is about to delete. The
/// caller ignores a failure and still writes the record to
/// the over-limit file, so rotation can never lose a
/// record.
#[allow(clippy::disallowed_methods)]
fn rotate_if_needed(path: &Path) -> Result<(), LogError> {
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return Ok(());
    };
    if metadata.len() <= MAX_LOG_BYTES {
        return Ok(());
    }
    if !metadata.is_file() {
        return Err(LogError {
            operation: "rotate operation log",
            target: path.display().to_string(),
            detail: "operation log is not a regular file".to_owned(),
        });
    }
    let mut old = path.as_os_str().to_owned();
    old.push(".old");
    let old = PathBuf::from(old);
    assert_safe_log_path(&old)?;
    std::fs::rename(path, &old).map_err(|err| io_error("rotate operation log", path, err))
}

/// What [`read_log`] returns: the records that parsed, and
/// how many lines were damaged and skipped.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LogRead {
    /// Records read, in file order.
    pub records: Vec<OperationRecord>,
    /// Lines that did not parse and were skipped.
    pub damaged_lines: usize,
}

/// Whether the log at `path` exists, is non-empty and does
/// not end in a line break, so an append must start with one.
/// A file that cannot be read is treated as needing no
/// leading break: the append itself will report the error.
fn needs_leading_break(path: &Path) -> bool {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return false;
    };
    let Ok(len) = file.metadata().map(|metadata| metadata.len()) else {
        return false;
    };
    if len == 0 {
        return false;
    }
    let mut last = [0_u8; 1];
    file.seek(SeekFrom::Start(len - 1)).is_ok()
        && file.read_exact(&mut last).is_ok()
        && last[0] != b'\n'
}

/// Read a log file back. A damaged line is skipped and
/// counted, never losing the rest of the file: that includes
/// a line that is not valid UTF-8, which counts as exactly
/// one damaged line. Only a file that cannot be read at all
/// is an error.
pub fn read_log(path: &Path) -> Result<LogRead, LogError> {
    let bytes = std::fs::read(path).map_err(|err| io_error("read operation log", path, err))?;
    let mut read = LogRead::default();
    for raw in bytes.split(|byte| *byte == b'\n') {
        let raw = if raw.last() == Some(&b'\r') {
            &raw[..raw.len() - 1]
        } else {
            raw
        };
        if raw.is_empty() {
            continue;
        }
        let Ok(line) = std::str::from_utf8(raw) else {
            read.damaged_lines += 1;
            continue;
        };
        match parse_record_line(line) {
            Ok(record) => read.records.push(record),
            Err(_) => read.damaged_lines += 1,
        }
    }
    Ok(read)
}
