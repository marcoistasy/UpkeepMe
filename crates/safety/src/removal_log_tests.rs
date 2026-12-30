//! Tests for step 2e: the operation log (PLAN section 7, rule
//! 13) written by the removal door itself. Every test uses a log
//! in a temporary directory it created, and removal goes through
//! the door with a test context, so no real PC file is touched.

use crate::op_log::{LogAction, MAX_LOG_BYTES, read_log};
use crate::removal::{
    OwnerCheck, OwnerGuard, RemovalError, RemovalKind, remove_item, remove_validated_tree,
    validate_tree,
};
use crate::test_support::{self, TempTree, remove};
use crate::{Purpose, RefusalReason};
use std::path::Path;

struct Owner {
    running: Option<bool>,
}

impl OwnerCheck for Owner {
    fn owner_running(&self) -> Option<bool> {
        self.running
    }
}

fn read_records(tree: &TempTree) -> crate::op_log::LogRead {
    read_log(Path::new(&tree.path("ops.log"))).expect("read operation log")
}

#[test]
fn delete_logs_one_removed_record_with_the_file_size() {
    let tree = TempTree::new();
    let file = tree.file("plain.txt", "hello");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let outcome = remove(&ctx, &file, RemovalKind::DeletePermanently).expect("delete");
    assert_eq!(outcome.bytes_freed, Some(5));
    assert_eq!(outcome.bytes_recycled, None);
    assert!(outcome.log_written);
    assert_eq!(ctx.log_lost_count(), 0);
    assert_eq!(ctx.run_id(), "test-run");
    assert!(!tree.exists("plain.txt"));
    let read = read_records(&tree);
    assert_eq!(read.damaged_lines, 0);
    assert_eq!(read.records.len(), 1);
    let record = &read.records[0];
    assert_eq!(record.action, LogAction::Removed);
    assert_eq!(record.path, file);
    assert_eq!(record.size, Some(5));
    assert_eq!((record.entries_removed, record.entries_total), (1, 1));
    assert_eq!(record.run_id, "test-run");
    assert_eq!(record.timestamp.len(), 20);
    assert!(record.timestamp.ends_with('Z'));
}

#[test]
fn delete_of_a_tree_reports_the_sum_of_file_sizes() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    tree.file(r"tree\a.txt", "abc");
    tree.file(r"tree\sub\b.txt", "wxyz");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let outcome = remove(&ctx, &root, RemovalKind::DeletePermanently).expect("delete tree");
    // Four entries: root, a.txt, sub, sub\b.txt.
    assert_eq!(outcome.entries_removed, 4);
    assert_eq!(outcome.bytes_freed, Some(7));
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].size, Some(7));
    assert_eq!(
        (
            read.records[0].entries_removed,
            read.records[0].entries_total
        ),
        (4, 4)
    );
}

#[test]
fn recycle_logs_recycled_bytes_separately_from_freed_bytes() {
    let tree = TempTree::new();
    let file = tree.file("recycled.txt", "data");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let outcome = remove(&ctx, &file, RemovalKind::Recycle).expect("recycle");
    assert_eq!(outcome.bytes_recycled, Some(4));
    assert_eq!(outcome.bytes_freed, None);
    assert!(outcome.log_written);
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Recycled);
    assert_eq!(read.records[0].size, Some(4));
    assert_eq!(read.records[0].path, file);
}

#[test]
fn recycle_of_a_directory_reports_the_walked_file_sizes() {
    let tree = TempTree::new();
    let root = tree.dir("recycled-dir");
    tree.file(r"recycled-dir\inside.txt", "inside");
    tree.file(r"recycled-dir\other.bin", "xy");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let outcome = remove(&ctx, &root, RemovalKind::Recycle).expect("recycle directory");
    assert_eq!(outcome.bytes_recycled, Some(8));
    assert_eq!(outcome.entries_removed, 1);
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Recycled);
    assert_eq!(read.records[0].size, Some(8));
}

#[test]
fn a_refused_path_logs_skipped_and_keeps_the_item() {
    let tree = TempTree::new();
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    assert_eq!(
        remove(
            &ctx,
            r"D:\Program Files\SomeApp\file.exe",
            RemovalKind::DeletePermanently
        ),
        Err(RemovalError::Refused(RefusalReason::ProtectedTree))
    );
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    let record = &read.records[0];
    assert_eq!(record.action, LogAction::Skipped);
    assert_eq!(record.size, None);
    assert_eq!((record.entries_removed, record.entries_total), (0, 0));
    assert!(record.detail.contains("ProtectedTree"));
}

#[test]
fn a_partial_failure_logs_failed_and_says_so_with_the_bytes_removed() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    let deep = tree.file(r"tree\deep\child.txt", "original");
    let short = tree.file(r"tree\x.txt", "original");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate");
    std::fs::remove_file(&short).expect("swap original short entry");
    tree.file(r"tree\x.txt", "replacement");
    let result = remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false);
    match &result {
        Err(RemovalError::PartialFailure {
            removed,
            total,
            bytes_removed,
            ..
        }) => {
            assert_eq!((*removed, *total, *bytes_removed), (1, 4, Some(8)));
        }
        other => panic!("expected partial failure, got {other:?}"),
    }
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    let record = &read.records[0];
    assert_eq!(record.action, LogAction::Failed);
    assert_eq!(record.size, Some(8));
    assert_eq!((record.entries_removed, record.entries_total), (1, 4));
    assert!(
        record.detail.contains("partial failure"),
        "{}",
        record.detail
    );
    assert!(record.detail.contains(&short), "{}", record.detail);
    assert!(!Path::new(&deep).exists());
}

#[test]
fn an_owner_block_logs_skipped() {
    let tree = TempTree::new();
    let file = tree.file("cache.bin", "data");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let running = Owner {
        running: Some(true),
    };
    let result = remove_item(
        &ctx,
        &file,
        RemovalKind::DeletePermanently,
        Purpose::Other,
        OwnerGuard::Check(&running),
        &|| false,
    );
    assert!(matches!(result, Err(RemovalError::PartialFailure { .. })));
    assert!(tree.exists("cache.bin"));
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
    assert_eq!(read.records[0].size, Some(0));
    assert_eq!(
        (
            read.records[0].entries_removed,
            read.records[0].entries_total
        ),
        (0, 1)
    );
}

#[test]
fn an_unknown_size_is_unknown_not_zero() {
    // A link leaf is removed as only the link; its size is not a
    // file size and must read back as unknown.
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file(r"target\keep.txt", "keep");
    let link = tree.path("link");
    if !test_support::make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let outcome = remove(&ctx, &link, RemovalKind::DeletePermanently).expect("delete link");
    assert_eq!(outcome.bytes_freed, None);
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].size, None);
    assert!(tree.exists(r"target\keep.txt"));
}

#[test]
fn a_log_that_cannot_be_written_never_fails_the_removal_and_tells_the_caller() {
    let tree = TempTree::new();
    tree.dir("ops.log");
    let file = tree.file("plain.txt", "data");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let outcome =
        remove(&ctx, &file, RemovalKind::DeletePermanently).expect("delete still happens");
    assert!(!tree.exists("plain.txt"));
    assert!(!outcome.log_written);
    assert_eq!(ctx.log_lost_count(), 1);
}

#[test]
fn a_special_file_name_is_logged_once_and_reads_back_exactly() {
    let tree = TempTree::new();
    let file = tree.file(r"Café [1] x.txt", "data");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    remove(&ctx, &file, RemovalKind::DeletePermanently).expect("delete");
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].path, file);
    let text = std::fs::read_to_string(tree.path("ops.log")).expect("read raw log");
    assert_eq!(text.lines().count(), 1);
}

#[test]
fn validate_tree_alone_writes_no_record() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    tree.file(r"tree\inside.txt", "inside");
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate");
    assert!(!Path::new(&tree.path("ops.log")).exists());
    assert!(tree.exists(r"tree\inside.txt"));
}

#[test]
fn a_removal_over_the_limit_rotates_and_still_records() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    std::fs::write(&log_path, vec![b'x'; MAX_LOG_BYTES as usize + 1]).expect("write over limit");
    let file = tree.file("plain.txt", "hello");
    let ctx = test_support::context_with_log(&log_path);
    let outcome = remove(&ctx, &file, RemovalKind::DeletePermanently).expect("delete");
    assert!(outcome.log_written);
    assert!(!tree.exists("plain.txt"));
    assert_eq!(
        std::fs::metadata(Path::new(&format!("{log_path}.old")))
            .expect("old")
            .len(),
        MAX_LOG_BYTES + 1
    );
    let read = read_log(Path::new(&log_path)).expect("new log");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].path, file);
}

#[test]
fn a_failed_rotation_still_records_the_removal() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    std::fs::write(&log_path, vec![b'x'; MAX_LOG_BYTES as usize + 1]).expect("write over limit");
    tree.dir("ops.log.old");
    let file = tree.file("plain.txt", "hello");
    let ctx = test_support::context_with_log(&log_path);
    let outcome = remove(&ctx, &file, RemovalKind::DeletePermanently).expect("delete");
    assert!(outcome.log_written);
    assert!(!tree.exists("plain.txt"));
    let text = std::fs::read_to_string(&log_path).expect("read log");
    // Backslashes are escaped in the file, so the stored
    // form has two of them.
    assert!(text.contains(&file.replace('\\', "\\\\")));
    assert!(Path::new(&format!("{log_path}.old")).is_dir());
}
