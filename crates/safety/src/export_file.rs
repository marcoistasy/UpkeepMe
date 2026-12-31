//! The one writer for an export the user asked for.
//!
//! PLAN section 7, rule 1 says only `safety` may change a
//! file. Step 3h's export goes through this function and no
//! other path: the bytes are written to a temporary file
//! beside the target, synced, and then swapped in with a
//! rename, so a failed write leaves the old file whole and
//! never leaves a half-written one. The target is the file
//! the user picked in the save dialog; this function may
//! create it or replace it, and nothing else.
//!
//! A link at the target, at the temporary file or at any
//! folder above them refuses, as does a folder at the
//! target's place, a relative path and a network path.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Component, Path, PathBuf};

use crate::op_log_write::assert_safe_log_path;

/// Why an export could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportError {
    pub operation: &'static str,
    pub target: String,
    pub detail: String,
    /// The Windows error code, when Windows gave one.
    pub code: Option<i32>,
}

impl std::fmt::Display for ExportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} ({}): {}", self.operation, self.target, self.detail)
    }
}

impl std::error::Error for ExportError {}

/// Write `bytes` to `path`, replacing any file there, or
/// create it. A failed write leaves an existing file whole.
#[allow(clippy::disallowed_methods)]
pub fn write_export_file(path: &Path, bytes: &[u8]) -> Result<(), ExportError> {
    let target = checked_target(path)?;
    let temporary = temporary_for(&target);
    refuse_unsafe("write export", &target)?;
    refuse_unsafe("write export", &temporary)?;
    // A file that is open in Excel cannot be replaced. Found out
    // here, before a temporary file exists that would be left
    // behind. Opening it like this changes nothing in it.
    match OpenOptions::new().write(true).open(&target) {
        Ok(_) => {}
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(failed("replace export", &target, &err)),
    }
    let mut file = OpenOptions::new()
        .create(true)
        .write(true)
        .truncate(true)
        .open(&temporary)
        .map_err(|err| temporary_failed(&temporary, &err))?;
    file.write_all(bytes)
        .and_then(|()| file.sync_all())
        .map_err(|err| temporary_failed(&temporary, &err))?;
    drop(file);
    // Checked again now that the temporary file exists.
    refuse_unsafe("write export", &target)?;
    refuse_unsafe("write export", &temporary)?;
    std::fs::rename(&temporary, &target).map_err(|err| failed("replace export", &target, &err))
}

/// The path as checked: absolute, on a local drive, with a
/// parent and a file name. Network paths (`\\server\share`
/// and `\\?\UNC\...`) refuse before anything is touched.
fn checked_target(path: &Path) -> Result<PathBuf, ExportError> {
    let target = path.to_path_buf();
    if target.as_os_str().is_empty() {
        return Err(ExportError {
            operation: "write export",
            target: String::new(),
            detail: "empty export path".to_owned(),
            code: None,
        });
    }
    if target.components().next().is_some_and(|component| {
        matches!(
            component,
            Component::Prefix(prefix)
                if matches!(
                    prefix.kind(),
                    std::path::Prefix::UNC { .. } | std::path::Prefix::VerbatimUNC { .. }
                )
        )
    }) {
        return Err(ExportError {
            operation: "write export",
            target: target.display().to_string(),
            detail: "network export path".to_owned(),
            code: None,
        });
    }
    if !target.is_absolute() {
        return Err(ExportError {
            operation: "write export",
            target: target.display().to_string(),
            detail: "export path is not absolute".to_owned(),
            code: None,
        });
    }
    match (target.parent(), target.file_name()) {
        (Some(parent), Some(name)) if !parent.as_os_str().is_empty() && !name.is_empty() => {
            Ok(target)
        }
        _ => Err(ExportError {
            operation: "write export",
            target: target.display().to_string(),
            detail: "export path has no file name".to_owned(),
            code: None,
        }),
    }
}

/// The temporary file beside the target: `.<name>.upkeepme-tmp`.
/// A leftover from a crash is overwritten by the next write.
fn temporary_for(target: &Path) -> PathBuf {
    let name = target.file_name().map_or_else(
        || "export".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    target
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .join(format!(".{name}.upkeepme-tmp"))
}

/// The same rule as the operation log and the app cache:
/// refuse a relative path, a folder at the file's place, a
/// link, or anything below a link. The log's wording is
/// kept, with the operation renamed for this writer.
fn refuse_unsafe(operation: &'static str, path: &Path) -> Result<(), ExportError> {
    assert_safe_log_path(path).map_err(|err| ExportError {
        operation,
        target: err.target,
        detail: err
            .detail
            .replace("log path", "export path")
            .replace("log file", "export file"),
        code: None,
    })
}

fn temporary_failed(path: &Path, err: &std::io::Error) -> ExportError {
    ExportError {
        operation: "write temporary export file",
        target: path.display().to_string(),
        detail: format!(
            "temporary export file: {}",
            match err.raw_os_error() {
                Some(code) => format!("Windows error {code}"),
                None => err.kind().to_string(),
            }
        ),
        code: err.raw_os_error(),
    }
}

fn failed(operation: &'static str, path: &Path, err: &std::io::Error) -> ExportError {
    ExportError {
        operation,
        target: path.display().to_string(),
        detail: match err.raw_os_error() {
            Some(code) => format!("Windows error {code}"),
            None => err.kind().to_string(),
        },
        code: err.raw_os_error(),
    }
}
