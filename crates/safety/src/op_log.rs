//! The operation log: PLAN section 7, rule 13.
//!
//! Port of `Write-MoleOperation`, `ConvertTo-MoleLogValue`,
//! `Assert-MoleSafeLogPath` and `Add-MoleOperationText` in
//! Mole's `lib/core/log.ps1`. Mole is GPL-3.0; this is a
//! behaviour port, not a translation.
//!
//! What is ported: control characters are escaped so a file
//! name cannot forge a record; a log path that is a link, is
//! below a link, or is a folder is refused; writes use UTF-8
//! with no BOM and retry a sharing violation a few times; a
//! log over 5 MB rotates to one `.old` file; a write failure
//! never fails the removal it describes.
//!
//! What is stricter than Mole, by the step brief: the record
//! carries a run ID, the action, the size, the entries
//! removed out of the total, and the result or reason, and the
//! format is tab-separated with every field escaped, so a
//! reader can read a record back exactly, including paths
//! with brackets, quotes and non-English letters. Mole's
//! backslashes stay literal in its format; here a backslash
//! is escaped too, otherwise a name containing `\n` could
//! not be told from an escaped newline. A failed rotation
//! still writes the record. The log has no session header:
//! one physical line is one removal.

use std::fmt;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// The size at which the log rotates to one `.old` file.
/// Mole uses `5MB` (`5 * 1024 * 1024`); rotation happens only
/// when the file is strictly over this size.
pub const MAX_LOG_BYTES: u64 = 5 * 1024 * 1024;

/// What a removal did, in the words the log records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogAction {
    /// Deleted permanently.
    Removed,
    /// An app was uninstalled and its entry is gone.
    Uninstalled,
    /// Moved to the Recycle Bin.
    Recycled,
    /// Kept: refused, owner running, or cancelled. Nothing was
    /// removed.
    Skipped,
    /// Failed, including a partial failure (the detail says
    /// so, with how many entries went).
    Failed,
    /// An app's uninstaller was started. Written before the
    /// result, so closing the app mid-run still leaves a
    /// trace of the start.
    Started,
}

impl LogAction {
    /// The word written in the log file.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Removed => "removed",
            Self::Uninstalled => "uninstalled",
            Self::Recycled => "recycled",
            Self::Skipped => "skipped",
            Self::Failed => "failed",
            Self::Started => "started",
        }
    }
}

fn parse_action(text: &str) -> Result<LogAction, LogError> {
    match text {
        "removed" => Ok(LogAction::Removed),
        "uninstalled" => Ok(LogAction::Uninstalled),
        "recycled" => Ok(LogAction::Recycled),
        "skipped" => Ok(LogAction::Skipped),
        "failed" => Ok(LogAction::Failed),
        "started" => Ok(LogAction::Started),
        _ => Err(parse_error(format!("unknown log action {text:?}"))),
    }
}

/// One removal, as written to and read back from the log.
/// `size` is the bytes removed (freed for [`LogAction::Removed`],
/// recycled for [`LogAction::Recycled`]); `None` means the
/// size could not be read and is never written as zero.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationRecord {
    /// UTC, `YYYY-MM-DDTHH:MM:SSZ`.
    pub timestamp: String,
    /// The run that made the removal.
    pub run_id: String,
    /// What happened.
    pub action: LogAction,
    /// The path as the removal knew it.
    pub path: String,
    /// Bytes removed, or `None` when unknown.
    pub size: Option<u64>,
    /// Entries removed before the removal ended.
    pub entries_removed: usize,
    /// Entries the removal was going to remove.
    pub entries_total: usize,
    /// The result, or the reason when nothing was removed.
    pub detail: String,
}

impl OperationRecord {
    /// Build a record. The removal door fills the timestamp
    /// and run ID from its context; tests state them. One
    /// argument per field: the record is the log line.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        timestamp: impl Into<String>,
        run_id: impl Into<String>,
        action: LogAction,
        path: impl Into<String>,
        size: Option<u64>,
        entries_removed: usize,
        entries_total: usize,
        detail: impl Into<String>,
    ) -> Self {
        Self {
            timestamp: timestamp.into(),
            run_id: run_id.into(),
            action,
            path: path.into(),
            size,
            entries_removed,
            entries_total,
            detail: detail.into(),
        }
    }
}

/// Why a log operation failed. The removal door treats every
/// one of these as "the record was lost", never as a removal
/// failure.
#[derive(Debug)]
pub struct LogError {
    /// What was being done.
    pub operation: &'static str,
    /// The log file involved.
    pub target: String,
    /// What went wrong, with the Windows error code when one
    /// was reported.
    pub detail: String,
}

impl fmt::Display for LogError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} on {}: {}", self.operation, self.target, self.detail)
    }
}

impl std::error::Error for LogError {}

pub(crate) fn io_error(operation: &'static str, target: &Path, err: std::io::Error) -> LogError {
    let detail = match err.raw_os_error() {
        Some(code) => format!("{err} (Windows error {code})"),
        None => err.to_string(),
    };
    LogError {
        operation,
        target: target.display().to_string(),
        detail,
    }
}

fn parse_error(detail: String) -> LogError {
    LogError {
        operation: "parse operation log record",
        target: String::new(),
        detail,
    }
}

/// Escape one field: control characters become `\t`, `\n`,
/// `\r` or `\xNN` (lowercase hex, two digits), and a
/// backslash becomes `\\`. Everything else, including
/// brackets, quotes, parentheses and non-English letters,
/// stays literal, so the tab separator is the only thing that
/// can split fields and a control character can never start
/// a second physical line.
pub fn escape_log_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 || c as u32 == 0x7f => {
                out.push_str(&format!("\\x{:02x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out
}

/// Reverse [`escape_log_value`]. A bad escape, a raw control
/// character, or a `\x` value that is not a control character
/// (the writer only writes those) makes the field damaged.
pub(crate) fn unescape_log_value(value: &str) -> Result<String, LogError> {
    let mut out = String::new();
    let mut chars = value.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            if (ch as u32) < 0x20 || ch as u32 == 0x7f {
                return Err(parse_error("raw control character in log field".to_owned()));
            }
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some('x') => {
                let pair: String = chars.by_ref().take(2).collect();
                if pair.len() != 2 {
                    return Err(parse_error(format!(
                        "bad \\x escape in log field: {pair:?}"
                    )));
                }
                let Ok(byte) = u8::from_str_radix(&pair, 16) else {
                    return Err(parse_error(format!(
                        "bad \\x escape in log field: {pair:?}"
                    )));
                };
                if byte >= 0x20 && byte != 0x7f {
                    return Err(parse_error(format!(
                        "\\x escape for non-control byte {byte:#04x} in log field"
                    )));
                }
                out.push(char::from(byte));
            }
            other => {
                return Err(parse_error(format!("bad escape in log field: {other:?}")));
            }
        }
    }
    Ok(out)
}

/// One record as one physical line, fields joined by a tab:
/// version, timestamp, run ID, action, path, size
/// (`unknown` or a decimal count), entries removed, entries
/// total, detail. No trailing newline; the writer adds CRLF.
pub fn format_record(record: &OperationRecord) -> String {
    let size = match record.size {
        Some(bytes) => bytes.to_string(),
        None => "unknown".to_owned(),
    };
    [
        "1",
        &record.timestamp,
        &record.run_id,
        record.action.as_str(),
        &record.path,
        &size,
        &record.entries_removed.to_string(),
        &record.entries_total.to_string(),
        &record.detail,
    ]
    .iter()
    .map(|field| escape_log_value(field))
    .collect::<Vec<_>>()
    .join("\t")
}

fn valid_timestamp(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() != 20
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || bytes[10] != b'T'
        || bytes[13] != b':'
        || bytes[16] != b':'
        || bytes[19] != b'Z'
    {
        return false;
    }
    let number = |start: usize, len: usize| -> Option<u32> {
        let part = std::str::from_utf8(&bytes[start..start + len]).ok()?;
        if !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        part.parse().ok()
    };
    matches!(
        (number(0, 4), number(5, 2), number(8, 2), number(11, 2), number(14, 2), number(17, 2)),
        (Some(_), Some(month), Some(day), Some(hour), Some(minute), Some(second))
            if (1..=12).contains(&month)
                && (1..=31).contains(&day)
                && hour <= 23
                && minute <= 59
                && second <= 59
    )
}

fn parse_count(text: &str) -> Result<usize, LogError> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(parse_error(format!("bad entry count {text:?}")));
    }
    text.parse()
        .map_err(|_| parse_error(format!("entry count out of range {text:?}")))
}

fn parse_size(text: &str) -> Result<Option<u64>, LogError> {
    if text == "unknown" {
        return Ok(None);
    }
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return Err(parse_error(format!("bad size {text:?}")));
    }
    text.parse()
        .map(Some)
        .map_err(|_| parse_error(format!("size out of range {text:?}")))
}

/// Parse one physical line back into a record. A wrong field
/// count, an unknown version or action, a bad timestamp, a
/// bad size or count, a removed count over the total, a raw
/// control character, or a bad escape makes the line
/// damaged: the caller counts it and keeps reading.
pub(crate) fn parse_record_line(line: &str) -> Result<OperationRecord, LogError> {
    if line
        .chars()
        .any(|c| ((c as u32) < 0x20 && c != '\t') || c as u32 == 0x7f)
    {
        return Err(parse_error("raw control character in log line".to_owned()));
    }
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() != 9 {
        return Err(parse_error(format!(
            "expected 9 tab-separated fields, got {}",
            fields.len()
        )));
    }
    if fields[0] != "1" {
        return Err(parse_error(format!("unknown log version {:?}", fields[0])));
    }
    if !valid_timestamp(fields[1]) {
        return Err(parse_error(format!("bad log timestamp {:?}", fields[1])));
    }
    let run_id = unescape_log_value(fields[2])?;
    if run_id.is_empty() {
        return Err(parse_error("empty run ID in log record".to_owned()));
    }
    let action = parse_action(fields[3])?;
    let path = unescape_log_value(fields[4])?;
    if path.is_empty() {
        return Err(parse_error("empty path in log record".to_owned()));
    }
    let size = parse_size(fields[5])?;
    let entries_removed = parse_count(fields[6])?;
    let entries_total = parse_count(fields[7])?;
    if entries_removed > entries_total {
        return Err(parse_error(format!(
            "removed {entries_removed} of {entries_total} entries"
        )));
    }
    Ok(OperationRecord::new(
        fields[1],
        run_id,
        action,
        path,
        size,
        entries_removed,
        entries_total,
        unescape_log_value(fields[8])?,
    ))
}

/// Format seconds since the Unix epoch as UTC
/// `YYYY-MM-DDTHH:MM:SSZ`, using the civil-from-days
/// conversion. Negative values (before 1970) work too.
pub(crate) fn format_utc_seconds(secs: i64) -> String {
    let days = secs.div_euclid(86_400);
    let rest = secs.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60
    )
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    // Days since 1970-01-01 to a civil date. The shift moves
    // the epoch to 0000-03-01 so leap days fall at era ends.
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    if month <= 2 {
        year += 1;
    }
    (year, month, day)
}

/// The current time as UTC `YYYY-MM-DDTHH:MM:SSZ`.
pub fn now_utc() -> String {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|d| i64::try_from(d.as_secs()).ok())
        .unwrap_or(0);
    format_utc_seconds(secs)
}

pub use crate::op_log_write::{
    LogRead, OperationLog, assert_safe_log_path, operation_log_path,
    operation_log_path_for_profile, read_log,
};
