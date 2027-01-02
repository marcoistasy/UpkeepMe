//! Tests for the step 2e operation log (PLAN section 7, rule 13).
//! Every test writes only inside a fresh temporary directory it
//! created. The log format is checked by writing a record and
//! reading it back exactly, including brackets, quotes, control
//! characters and non-English letters.

use crate::op_log::MAX_LOG_BYTES;
use crate::op_log::{
    LogAction, OperationLog, OperationRecord, assert_safe_log_path, escape_log_value,
    format_record, format_utc_seconds, read_log, unescape_log_value,
};
use crate::test_support::TempTree;
use std::path::Path;

fn record_for(path: &str) -> OperationRecord {
    OperationRecord::new(
        "2026-12-30T12:00:00Z",
        "run-1",
        LogAction::Removed,
        path,
        Some(42),
        1,
        1,
        "ok",
    )
}

fn record_with_size(path: &str, size: Option<u64>) -> OperationRecord {
    OperationRecord::new(
        "2026-12-30T12:00:00Z",
        "run-1",
        LogAction::Removed,
        path,
        size,
        1,
        1,
        "ok",
    )
}

#[test]
fn uninstalled_writes_and_reads_back_as_uninstalled() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let record = OperationRecord::new(
        "2026-12-30T12:00:00Z",
        "run-7",
        LogAction::Uninstalled,
        "reg:a",
        Some(2048),
        1,
        1,
        "Alpha: Removed",
    );
    assert_eq!(LogAction::Uninstalled.as_str(), "uninstalled");
    assert!(format_record(&record).contains("\tuninstalled\t"));
    OperationLog::new(&log_path, "run-7")
        .append(&record)
        .expect("append uninstalled record");
    let read = read_log(Path::new(&log_path)).expect("read log");
    assert_eq!(read.damaged_lines, 0);
    assert_eq!(read.records, vec![record]);
}

#[test]
fn old_action_lines_still_read_alongside_uninstalled() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let old = [
        (LogAction::Removed, r"C:\a.txt"),
        (LogAction::Recycled, r"C:\b.txt"),
        (LogAction::Skipped, "reg:c"),
        (LogAction::Failed, "reg:d"),
    ]
    .into_iter()
    .map(|(action, path)| {
        OperationRecord::new(
            "2026-12-30T12:00:00Z",
            "run-1",
            action,
            path,
            None,
            0,
            1,
            "old",
        )
    })
    .collect::<Vec<_>>();
    let new = OperationRecord::new(
        "2026-12-30T12:01:00Z",
        "run-2",
        LogAction::Uninstalled,
        "reg:e",
        Some(1),
        1,
        1,
        "Beta",
    );
    let text = old
        .iter()
        .chain(std::iter::once(&new))
        .map(format_record)
        .collect::<Vec<_>>()
        .join("\r\n");
    std::fs::write(&log_path, format!("{text}\r\n")).expect("write old and new log");
    let read = read_log(Path::new(&log_path)).expect("read mixed log");
    assert_eq!(read.damaged_lines, 0);
    let mut expected = old;
    expected.push(new);
    assert_eq!(read.records, expected);
}

#[test]
fn started_writes_and_reads_back_as_started() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let record = OperationRecord::new(
        "2026-12-30T12:00:00Z",
        "run-7",
        LogAction::Started,
        "reg:a",
        Some(2048),
        0,
        1,
        "Alpha",
    );
    assert_eq!(LogAction::Started.as_str(), "started");
    assert!(format_record(&record).contains("\tstarted\t"));
    OperationLog::new(&log_path, "run-7")
        .append(&record)
        .expect("append started record");
    let read = read_log(Path::new(&log_path)).expect("read log");
    assert_eq!(read.damaged_lines, 0);
    assert_eq!(read.records, vec![record]);
}

#[test]
fn old_action_lines_still_read_alongside_started() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let old = [
        (LogAction::Removed, r"C:\a.txt"),
        (LogAction::Recycled, r"C:\b.txt"),
        (LogAction::Skipped, "reg:c"),
        (LogAction::Failed, "reg:d"),
    ]
    .into_iter()
    .map(|(action, path)| {
        OperationRecord::new(
            "2026-12-30T12:00:00Z",
            "run-1",
            action,
            path,
            None,
            0,
            1,
            "old",
        )
    })
    .collect::<Vec<_>>();
    let started = OperationRecord::new(
        "2026-12-30T12:01:00Z",
        "run-2",
        LogAction::Started,
        "reg:e",
        Some(1),
        0,
        1,
        "Beta",
    );
    let text = old
        .iter()
        .chain(std::iter::once(&started))
        .map(format_record)
        .collect::<Vec<_>>()
        .join("\r\n");
    std::fs::write(&log_path, format!("{text}\r\n")).expect("write old and started log");
    let read = read_log(Path::new(&log_path)).expect("read mixed log");
    assert_eq!(read.damaged_lines, 0);
    let mut expected = old;
    expected.push(started);
    assert_eq!(read.records, expected);
}

#[test]
fn operation_log_path_for_profile_is_the_removals_file() {
    let path = crate::op_log::operation_log_path_for_profile(r"C:\Users\tester");
    assert_eq!(
        path,
        Path::new(r"C:\Users\tester\.config\upkeepme\operations.log")
    );
}

#[test]
fn escaping_round_trips_controls_backslashes_and_unicode() {
    for value in [
        "plain",
        "C:\\Users\\tester\\file.txt",
        // A literal backslash followed by `n` is two characters; it
        // must not come back as a newline.
        "literal\\nnot-newline",
        "tab\there",
        "new\nline",
        "carriage\rreturn",
        "nul\u{0}byte",
        "del\u{7f}char",
        "Café [1] \"quoted\" (parens) 日本語",
    ] {
        let escaped = escape_log_value(value);
        assert!(
            !escaped.contains('\n') && !escaped.contains('\r') && !escaped.contains('\t'),
            "escaped value must contain no raw control: {escaped:?}"
        );
        assert_eq!(
            unescape_log_value(&escaped).expect("unescape"),
            value,
            "round trip of {value:?}"
        );
    }
}

#[test]
fn escaping_rejects_bad_escape_sequences() {
    assert!(unescape_log_value("bad\\q").is_err());
    assert!(unescape_log_value("bad\\").is_err());
    assert!(unescape_log_value("bad\\x1").is_err());
    assert!(unescape_log_value("bad\\xzz").is_err());
}

#[test]
fn format_and_read_back_preserve_every_field_exactly() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let log = OperationLog::new(&log_path, "run-9");
    let record = OperationRecord::new(
        "2026-12-30T12:34:56Z",
        "run-9",
        LogAction::Recycled,
        "C:\\Café [1] \"quoted\"\twith-tab\nand-newline 日本語",
        None,
        3,
        4,
        "partial failure: stopped at C:\\a (x)",
    );
    log.append(&record).expect("append record");
    let read = read_log(Path::new(&log_path)).expect("read log");
    assert_eq!(read.damaged_lines, 0);
    assert_eq!(read.records, vec![record]);
    // The file holds one physical line: the escaped controls did
    // not forge a second record.
    let text = std::fs::read_to_string(&log_path).expect("read raw log");
    assert_eq!(text.lines().count(), 1);
    assert!(!text.starts_with('\u{feff}'), "log must be UTF-8, no BOM");
}

#[test]
fn unknown_size_reads_back_as_unknown_not_zero() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let log = OperationLog::new(&log_path, "run-1");
    log.append(&record_with_size("dir", None))
        .expect("append unknown size");
    let read = read_log(Path::new(&log_path)).expect("read log");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].size, None);
    let zero = OperationRecord::new(
        "2026-12-30T12:00:00Z",
        "run-1",
        LogAction::Removed,
        "empty.txt",
        Some(0),
        1,
        1,
        "ok",
    );
    assert!(format_record(&zero).contains("\t0\t"));
    assert_eq!(
        unescape_log_value(&escape_log_value("")).expect("empty"),
        ""
    );
}

#[test]
fn reader_skips_damaged_lines_and_counts_them_without_losing_the_rest() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let first = record_for(r"C:\first.txt");
    let second = OperationRecord::new(
        "2026-12-30T12:01:00Z",
        "run-1",
        LogAction::Skipped,
        r"C:\second.txt",
        None,
        0,
        0,
        "refused: ProtectedTree",
    );
    let text = format!(
        "{}\r\nnot a record at all\r\n{}\r\n1\tbad\ttoo\tfew\r\n\r\n",
        format_record(&first),
        format_record(&second),
    );
    std::fs::write(&log_path, text).expect("write damaged log");
    let read = read_log(Path::new(&log_path)).expect("read damaged log");
    assert_eq!(read.records, vec![first, second]);
    assert_eq!(read.damaged_lines, 2);
}

#[test]
fn reader_counts_invalid_utf8_line_as_one_damaged_line_without_losing_the_rest() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let first = record_for(r"C:\first.txt");
    let second = OperationRecord::new(
        "2026-12-30T12:01:00Z",
        "run-1",
        LogAction::Skipped,
        r"C:\second.txt",
        None,
        0,
        0,
        "refused: ProtectedTree",
    );
    let mut bytes = format!("{}\r\n", format_record(&first)).into_bytes();
    bytes.extend_from_slice(&[0xff, 0xfe, b'x', b'\r', b'\n']);
    bytes.extend_from_slice(format!("{}\r\n", format_record(&second)).as_bytes());
    std::fs::write(&log_path, bytes).expect("write log with an invalid utf8 line");
    let read = read_log(Path::new(&log_path)).expect("invalid utf8 line must not lose the file");
    assert_eq!(read.records, vec![first, second]);
    assert_eq!(read.damaged_lines, 1);
}

#[test]
fn reader_rejects_invalid_utf8_and_missing_file() {
    let tree = TempTree::new();
    let bad = tree.path("bad.log");
    std::fs::write(&bad, [0xff, 0xfe, b'x']).expect("write invalid utf8");
    let read = read_log(Path::new(&bad)).expect("one invalid utf8 line is one damaged line");
    assert!(read.records.is_empty());
    assert_eq!(read.damaged_lines, 1);
    assert!(read_log(Path::new(&tree.path("missing.log"))).is_err());
}

#[test]
fn append_starts_new_record_on_new_line_when_log_does_not_end_in_line_break() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let first = record_for(r"C:\first.txt");
    // A log written without a trailing line break must not
    // glue the next record onto the last line.
    std::fs::write(&log_path, format_record(&first)).expect("write log without trailing break");
    let second = record_for(r"C:\second.txt");
    OperationLog::new(&log_path, "run-1")
        .append(&second)
        .expect("append after a log without a trailing break");
    let read = read_log(Path::new(&log_path)).expect("read log with two records");
    assert_eq!(read.records, vec![first, second]);
    assert_eq!(read.damaged_lines, 0);
}

#[test]
fn unsafe_log_paths_are_refused() {
    let tree = TempTree::new();
    // A directory at the log file path.
    tree.dir("as-dir");
    assert!(assert_safe_log_path(Path::new(&tree.path("as-dir"))).is_err());
    // A relative path.
    assert!(assert_safe_log_path(Path::new("ops.log")).is_err());
    // A log below a junction refuses, and so does the junction
    // itself as the log file.
    let target = tree.dir("target");
    let link = tree.path("link");
    if !crate::test_support::make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    assert!(assert_safe_log_path(Path::new(&format!("{link}\\ops.log"))).is_err());
    assert!(assert_safe_log_path(Path::new(&link)).is_err());
    let log = OperationLog::new(format!("{link}\\ops.log"), "run-1");
    assert!(log.append(&record_for("x")).is_err());
    assert_eq!(log.lost_records(), 1);
    crate::test_support::remove_junction(&link);
}

#[test]
fn append_creates_the_parent_directory() {
    let tree = TempTree::new();
    let log_path = tree.path(r"nested\deep\ops.log");
    OperationLog::new(&log_path, "run-1")
        .append(&record_for("x"))
        .expect("append creates parents");
    assert_eq!(
        read_log(Path::new(&log_path)).expect("read").records.len(),
        1
    );
}

#[test]
fn rotation_does_not_happen_at_exactly_the_limit() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    std::fs::write(&log_path, vec![b'x'; MAX_LOG_BYTES as usize]).expect("write 5 MB");
    OperationLog::new(&log_path, "run-1")
        .append(&record_for("x"))
        .expect("append at the limit");
    assert!(!Path::new(&format!("{log_path}.old")).exists());
    assert!(std::fs::metadata(&log_path).expect("stat").len() > MAX_LOG_BYTES);
}

#[test]
fn rotation_moves_an_over_limit_log_to_one_old_file() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    std::fs::write(&log_path, vec![b'x'; MAX_LOG_BYTES as usize + 1]).expect("write over limit");
    OperationLog::new(&log_path, "run-1")
        .append(&record_for("x"))
        .expect("append over the limit");
    let old = format!("{log_path}.old");
    assert_eq!(
        std::fs::metadata(&old).expect("old exists").len(),
        MAX_LOG_BYTES + 1
    );
    let read = read_log(Path::new(&log_path)).expect("new log holds only the record");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].path, "x");
}

#[test]
fn a_failed_rotation_still_writes_the_record() {
    // `.old` is a directory, so the rename cannot happen. The
    // record must still be appended to the original log.
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    std::fs::write(&log_path, vec![b'x'; MAX_LOG_BYTES as usize + 1]).expect("write over limit");
    tree.dir("ops.log.old");
    OperationLog::new(&log_path, "run-1")
        .append(&record_for(r"C:\still-recorded.txt"))
        .expect("append survives a failed rotation");
    let text = std::fs::read_to_string(&log_path).expect("read log");
    // Backslashes are escaped in the file, so the stored form
    // has two of them.
    assert!(text.contains(r"C:\\still-recorded.txt"));
    assert!(Path::new(&format!("{log_path}.old")).is_dir());
}

#[test]
fn utc_formatting_uses_the_civil_date() {
    assert_eq!(format_utc_seconds(0), "1970-01-01T00:00:00Z");
    assert_eq!(format_utc_seconds(-1), "1969-12-31T23:59:59Z");
    assert_eq!(format_utc_seconds(1_700_000_000), "2023-11-14T22:13:20Z");
    assert_eq!(format_utc_seconds(951_782_400), "2000-02-29T00:00:00Z");
    assert_eq!(
        format_utc_seconds(951_782_400 + 86_400),
        "2000-03-01T00:00:00Z"
    );
}
