//! Phase 2 review attacks (docs/history/PHASE2-REVIEW-EVIDENCE.md). Every test
//! works only inside a fresh temporary directory the test created,
//! with fake system locations. Checks that name real protected
//! folders only ask whether removal would be allowed; nothing here
//! deletes a real-machine file. These tests were added by the
//! review: they pin behaviour the earlier suites did not cover,
//! and the ones that failed on first run drove the fixes in the
//! same commits.

use crate::check::check_path_with_locations;
use crate::exclusions::ExclusionState;
use crate::op_log::{LogAction, OperationLog, OperationRecord, read_log};
use crate::removal::{
    OwnerCheck, OwnerGuard, RemovalError, RemovalKind, remove_item, remove_validated_tree,
    validate_tree,
};
use crate::test_support::{self, TempTree, make_junction, remove_junction};
use crate::{Purpose, RefusalReason, SystemLocations};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

fn fake_locations() -> SystemLocations {
    SystemLocations {
        system_root: r"D:\SysRoot".to_owned(),
        windir: r"D:\WinDir".to_owned(),
        program_files: r"D:\Program Files".to_owned(),
        program_files_x86: r"D:\Program Files (x86)".to_owned(),
        program_data: r"D:\ProgramData".to_owned(),
        user_profile: r"C:\Users\tester".to_owned(),
        local_appdata: r"C:\Users\tester\AppData\Local".to_owned(),
        appdata: r"C:\Users\tester\AppData\Roaming".to_owned(),
    }
}

fn check(path: &str, purpose: Purpose) -> Result<(), RefusalReason> {
    check_path_with_locations(path, purpose, &fake_locations())
}

#[test]
fn review_reserved_device_names_are_refused() {
    for name in [
        "NUL", "nul", "CON", "con", "PRN", "AUX", "COM1", "com9", "LPT1", "LPT9", "NUL.txt",
        "CON.log", "COM1.bin", "aux.dat",
    ] {
        assert!(
            check(&format!(r"D:\Safe\{name}"), Purpose::Other).is_err(),
            "reserved name {name} must be refused"
        );
        assert!(
            check(&format!(r"D:\Safe\sub\{name}\file.txt"), Purpose::Other).is_err(),
            "reserved name {name} as a parent must be refused"
        );
    }
    // Similar ordinary names stay allowed.
    assert!(check(r"D:\Safe\NULL", Purpose::Other).is_ok());
    assert!(check(r"D:\Safe\CONSOLE", Purpose::Other).is_ok());
    assert!(check(r"D:\Safe\COM10", Purpose::Other).is_ok());
    assert!(check(r"D:\Safe\LPT10", Purpose::Other).is_ok());
    assert!(check(r"D:\Safe\auxiliary", Purpose::Other).is_ok());
}

#[test]
fn review_device_prefix_spellings_are_judged_like_the_drive_spelling() {
    assert_eq!(
        check(r"\\.\C:\Windows\System32", Purpose::Other),
        Err(RefusalReason::ProtectedTree)
    );
    assert!(check(r"\\.\D:\Safe\file.txt", Purpose::Other).is_ok());
    assert_eq!(
        check(
            r"\\.\GLOBALROOT\Device\HarddiskVolume1\Windows",
            Purpose::Other
        ),
        Err(RefusalReason::UnsafeAlias)
    );
    assert!(check(r"\\.\PhysicalDrive0", Purpose::Other).is_err());
    assert!(check(r"\\.\UNC\server\share\file.txt", Purpose::Other).is_err());
    assert!(
        check(
            r"\\.\Volume{11111111-2222-3333-4444-555555555555}\file",
            Purpose::Other
        )
        .is_err()
    );
}

#[test]
fn review_alternate_streams_and_network_spellings_are_refused() {
    for path in [
        r"D:\Safe\file:$DATA",
        r"D:\Safe\file:stream",
        r"D:\Safe\:stream",
        r"\\server",
        r"\\server\share",
        r"\\?\UNC\server\share",
        r"\\?\UNC\server\share\file.txt",
        r"\\.\UNC\server\share\file.txt",
        r"\\?\\C:\Safe\file.txt",
    ] {
        assert!(
            check(path, Purpose::Other).is_err(),
            "{path} must be refused"
        );
    }
    // The allowed neighbours: an ordinary file, and the \\?\ form.
    assert!(check(r"D:\Safe\file.txt", Purpose::Other).is_ok());
    assert!(check(r"\\?\D:\Safe\file.txt", Purpose::Other).is_ok());
}

#[test]
fn review_dot_dot_can_reach_a_protected_tree() {
    assert_eq!(
        check(r"D:\Safe\..\Program Files\App\file.exe", Purpose::Other),
        Err(RefusalReason::ProtectedTree)
    );
    assert_eq!(
        check(r"C:\Windows\..\Windows\System32", Purpose::Other),
        Err(RefusalReason::ProtectedTree)
    );
    // `C:\Users\tester\..\Windows` is `C:\Users\Windows`, an
    // ordinary folder: the `..` stays in safe territory.
    assert!(check(r"C:\Users\tester\..\Windows\file.txt", Purpose::Other).is_ok());
    // A .. that stays in safe territory is allowed.
    assert!(check(r"D:\Safe\a\..\file.txt", Purpose::Other).is_ok());
}

#[test]
fn review_protected_segments_match_in_any_letter_case() {
    assert_eq!(
        check(
            r"C:\Users\tester\AppData\Roaming\MICROSOFT\CRYPTO\RSA\k",
            Purpose::Other
        ),
        Err(RefusalReason::ProtectedSegment)
    );
    assert_eq!(
        check(
            r"C:\Users\tester\microsoft\credentials\secret",
            Purpose::Other
        ),
        Err(RefusalReason::ProtectedSegment)
    );
    assert!(check(r"C:\Users\tester\Microsoft\Crypto2\k", Purpose::Other).is_ok());
}

#[test]
fn review_long_path_over_260_is_checked_and_removed() {
    let tree = TempTree::new();
    // Build a path well over 260 characters under the temp root.
    let mut current = tree.root.clone();
    for i in 0..12 {
        current = current.join(format!("segment{i:02}-with-a-fairly-long-name"));
        std::fs::create_dir_all(&current).expect("create deep segment");
    }
    let leaf = current.join("deep-file.txt");
    std::fs::write(&leaf, "deep").expect("write deep file");
    let leaf_text = leaf.to_string_lossy().into_owned();
    assert!(
        leaf_text.len() > 260,
        "test path must exceed 260, got {}",
        leaf_text.len()
    );
    assert!(
        check_path_with_locations(&leaf_text, Purpose::Other, &fake_locations()).is_ok(),
        "a long safe path must be allowed"
    );
    let outcome = test_support::remove(
        &test_support::test_context(),
        &leaf_text,
        RemovalKind::DeletePermanently,
    )
    .expect("delete a file on a >260 path");
    assert_eq!(outcome.entries_removed, 1);
    assert!(!leaf.exists());
}

#[test]
fn review_junction_in_a_parent_is_refused_for_recycle_too() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    let real = tree.file(r"target\inner.txt", "inner");
    let link = tree.path("link");
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let through_link = format!(r"{link}\inner.txt");
    assert!(
        test_support::remove(
            &test_support::test_context(),
            &through_link,
            RemovalKind::Recycle
        )
        .is_err(),
        "recycle through a junction parent must refuse"
    );
    assert!(tree.exists(r"target\inner.txt"));
    // The real spelling recycles cleanly.
    test_support::remove(&test_support::test_context(), &real, RemovalKind::Recycle)
        .expect("recycle via real spelling");
    assert!(!tree.exists(r"target\inner.txt"));
    remove_junction(&link);
}

#[test]
fn review_junction_child_swapped_for_a_real_folder_is_kept() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    let root = tree.dir("tree");
    let link = tree.path(r"tree\link");
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate");
    // Swap the link for a real folder holding a file.
    remove_junction(&link);
    tree.file(r"tree\link\replacement.txt", "replacement");
    let result = remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false);
    assert!(
        matches!(result, Err(RemovalError::PartialFailure { .. })),
        "swapping a junction child for a folder must stop the removal, got {result:?}"
    );
    assert_eq!(
        std::fs::read_to_string(tree.path(r"tree\link\replacement.txt")).expect("kept"),
        "replacement"
    );
    assert!(tree.exists("tree"));
    assert!(tree.exists(r"target"));
}

#[test]
fn review_recycle_of_a_directory_with_a_junction_child_keeps_the_target() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file(r"target\keep.txt", "keep");
    let root = tree.dir("tree");
    tree.file(r"tree\real.txt", "real");
    let link = tree.path(r"tree\link");
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let outcome = test_support::remove(&test_support::test_context(), &root, RemovalKind::Recycle)
        .expect("recycle a directory holding a junction child");
    assert!(!tree.exists("tree"), "source directory is recycled");
    assert!(outcome.recycled_to.is_some());
    assert_eq!(
        std::fs::read_to_string(tree.path(r"target\keep.txt")).expect("target survives"),
        "keep"
    );
    remove_junction(&link);
}

#[test]
fn review_read_only_file_made_after_validation_still_removes() {
    let tree = TempTree::new();
    let file = tree.file("ro.txt", "data");
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &file, Purpose::Other, &|| false).expect("validate");
    let mut perms = std::fs::metadata(&file).expect("stat").permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&file, perms).expect("make read-only");
    remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false)
        .expect("read-only flag must not block the handle disposition");
    assert!(!tree.exists("ro.txt"));
}

#[test]
fn review_recycle_of_a_file_is_cancelled_before_moving() {
    let tree = TempTree::new();
    let file = tree.file("keep.txt", "data");
    let result = remove_item(
        &test_support::test_context(),
        &file,
        RemovalKind::Recycle,
        Purpose::Other,
        OwnerGuard::NoOwner,
        &|| true,
    );
    assert!(
        matches!(result, Err(RemovalError::Cancelled { .. })),
        "cancelled file recycle must report cancellation, got {result:?}"
    );
    assert!(tree.exists("keep.txt"));
}

struct FlippingOwner {
    calls: AtomicUsize,
}

impl OwnerCheck for FlippingOwner {
    fn owner_running(&self) -> Option<bool> {
        // Clear for the first check, running from the second on.
        Some(self.calls.fetch_add(1, Ordering::Relaxed) >= 1)
    }
}

#[test]
fn review_owner_starting_during_removal_stops_the_rest() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    tree.file(r"tree\deep\child.txt", "deep");
    tree.file(r"tree\x.txt", "short");
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate");
    let owner = FlippingOwner {
        calls: AtomicUsize::new(0),
    };
    let result = remove_validated_tree(&ctx, &validated, OwnerGuard::Check(&owner), &|| false);
    assert!(
        matches!(
            result,
            Err(RemovalError::PartialFailure {
                ref cause,
                ..
            }) if matches!(&**cause, RemovalError::OwnerRunning { .. })
        ),
        "an owner that starts mid-removal must stop the rest, got {result:?}"
    );
    assert!(tree.exists("tree"), "root stays when the owner starts");
}

struct ConstantOwner(bool);

impl OwnerCheck for ConstantOwner {
    fn owner_running(&self) -> Option<bool> {
        Some(self.0)
    }
}

#[test]
fn review_recycle_of_a_file_blocks_on_running_or_unknown_owner() {
    for running in [Some(true), None] {
        let tree = TempTree::new();
        let file = tree.file("cache.bin", "data");
        let owner = ConstantOwner(running == Some(true));
        // None is simulated by a separate trait object below.
        let result = if running.is_none() {
            struct Unknown;
            impl OwnerCheck for Unknown {
                fn owner_running(&self) -> Option<bool> {
                    None
                }
            }
            remove_item(
                &test_support::test_context(),
                &file,
                RemovalKind::Recycle,
                Purpose::Other,
                OwnerGuard::Check(&Unknown),
                &|| false,
            )
        } else {
            remove_item(
                &test_support::test_context(),
                &file,
                RemovalKind::Recycle,
                Purpose::Other,
                OwnerGuard::Check(&owner),
                &|| false,
            )
        };
        assert!(
            matches!(result, Err(RemovalError::OwnerRunning { .. })),
            "owner {running:?} must block a file recycle, got {result:?}"
        );
        assert!(tree.exists("cache.bin"));
    }
    let tree = TempTree::new();
    let file = tree.file("cache.bin", "data");
    test_support::remove(&test_support::test_context(), &file, RemovalKind::Recycle)
        .expect("no-owner recycle of a file");
    assert!(!tree.exists("cache.bin"));
}

#[test]
fn review_delete_of_a_tree_containing_a_link_reports_unknown_size() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file(r"target\keep.txt", "keep");
    let root = tree.dir("tree");
    tree.file(r"tree\real.txt", "real");
    let link = tree.path(r"tree\link");
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let outcome = test_support::remove(
        &test_support::test_context(),
        &root,
        RemovalKind::DeletePermanently,
    )
    .expect("delete tree with a link child");
    assert_eq!(
        outcome.bytes_freed, None,
        "a link in the tree makes the freed size unknown"
    );
    assert!(!tree.exists("tree"));
    assert!(tree.exists(r"target\keep.txt"));
}

#[test]
fn review_junction_child_into_protected_tree_refuses_the_whole_walk() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    let link = tree.path(r"tree\win-link");
    if !make_junction(&link, r"C:\Windows") {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let result = validate_tree(
        &test_support::test_context(),
        &root,
        Purpose::Other,
        &|| false,
    );
    assert!(
        matches!(
            result,
            Err(RemovalError::Refused(RefusalReason::ProtectedTree))
        ),
        "a junction child into C:\\Windows must refuse the walk, got {result:?}"
    );
    assert!(tree.exists("tree"));
    remove_junction(&link);
}

#[test]
fn review_exclusion_lines_with_crlf_and_lone_cr_both_apply() {
    let tree = TempTree::new();
    let file = tree.path("whitelist.txt");
    std::fs::write(&file, "D:\\KeepOne\r\nD:\\KeepTwo\rD:\\KeepThree\n").expect("write file");
    let state = ExclusionState::load(Path::new(&file), &fake_locations());
    assert!(!state.retain_all());
    assert!(state.is_excluded(r"D:\KeepOne\a"));
    assert!(state.is_excluded(r"D:\KeepTwo\a"));
    assert!(state.is_excluded(r"D:\KeepThree\a"));
    assert!(!state.is_excluded(r"D:\Other\a"));
}

#[test]
fn review_truncated_utf16_exclusion_file_retains_everything() {
    let tree = TempTree::new();
    let file = tree.path("whitelist.txt");
    // UTF-16 LE BOM followed by a single dangling byte.
    std::fs::write(&file, [0xFF, 0xFE, b'D']).expect("write truncated file");
    let state = ExclusionState::load(Path::new(&file), &fake_locations());
    assert!(state.retain_all());
    assert!(state.is_excluded(r"D:\Anything\at-all"));
}

#[test]
fn review_exclusion_value_with_trailing_backslash_expands() {
    let tree = TempTree::new();
    let file = tree.path("whitelist.txt");
    std::fs::write(&file, "%BASE%\\Keep\n").expect("write file");
    let state = ExclusionState::load_with_env(
        Path::new(&file),
        &fake_locations(),
        &[("BASE", r"D:\Base\")],
    );
    assert!(
        !state.retain_all(),
        "trailing backslash in a value must not break the line"
    );
    assert!(state.is_excluded(r"D:\Base\Keep\file.txt"));
    assert!(!state.is_excluded(r"D:\Base\Other\file.txt"));
}

#[test]
fn review_exclusion_star_matches_everything_under_the_drive() {
    let state = ExclusionState::from_patterns(vec![r"D:\*".to_owned()]);
    assert!(!state.retain_all());
    assert!(state.is_excluded(r"D:\anything\at-all"));
    assert!(!state.is_excluded(r"C:\anything\at-all"));
}

#[test]
fn review_log_appends_twice_without_truncating_and_rotates_to_one_old() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let log = OperationLog::new(&log_path, "run-1");
    for i in 0..2 {
        log.append(&OperationRecord::new(
            "2026-12-30T12:00:00Z",
            "run-1",
            LogAction::Removed,
            format!("C:\\file{i}.txt"),
            Some(i),
            1,
            1,
            "ok",
        ))
        .expect("append");
    }
    let read = read_log(Path::new(&log_path)).expect("read");
    assert_eq!(read.records.len(), 2, "second append must not truncate");
    // Force two rotations; only one .old may exist, holding the
    // second over-limit generation.
    std::fs::write(
        &log_path,
        vec![b'a'; crate::op_log::MAX_LOG_BYTES as usize + 1],
    )
    .expect("pad");
    log.append(&OperationRecord::new(
        "2026-12-30T12:00:00Z",
        "run-1",
        LogAction::Removed,
        "C:\\second.txt",
        Some(1),
        1,
        1,
        "ok",
    ))
    .expect("append after first rotation");
    assert_eq!(
        std::fs::metadata(format!("{log_path}.old"))
            .expect("old")
            .len(),
        crate::op_log::MAX_LOG_BYTES + 1
    );
    std::fs::write(
        &log_path,
        vec![b'b'; crate::op_log::MAX_LOG_BYTES as usize + 1],
    )
    .expect("pad");
    log.append(&OperationRecord::new(
        "2026-12-30T12:00:00Z",
        "run-1",
        LogAction::Removed,
        "C:\\third.txt",
        Some(1),
        1,
        1,
        "ok",
    ))
    .expect("append after second rotation");
    let old_bytes = std::fs::read(format!("{log_path}.old")).expect("read old");
    assert_eq!(old_bytes.len(), crate::op_log::MAX_LOG_BYTES as usize + 1);
    assert_eq!(
        old_bytes[0], b'b',
        "the newest over-limit log replaces .old"
    );
    let read = read_log(Path::new(&log_path)).expect("read new");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].path, "C:\\third.txt");
}

#[test]
fn review_log_path_with_a_line_break_in_its_name_fails_closed() {
    // Windows refuses control characters in file names (error
    // 123, verified by the failing first run of this test, which
    // tried to create such a log file and was refused by the
    // operating system, not by UpkeepMe). A log path with a line
    // break therefore cannot be a real log file; the door must
    // fail closed, count the record as lost and still remove.
    let tree = TempTree::new();
    let log_path = tree.path("bad\nname.log");
    let log = OperationLog::new(&log_path, "run-1");
    assert!(
        log.append(&OperationRecord::new(
            "2026-12-30T12:00:00Z",
            "run-1",
            LogAction::Removed,
            "C:\\file.txt",
            Some(1),
            1,
            1,
            "ok",
        ))
        .is_err()
    );
    assert_eq!(log.lost_records(), 1);
    // The line break belongs in a record's *path field*, where it
    // is escaped and reads back exactly (see
    // `format_and_read_back_preserve_every_field_exactly`).
    let ctx = test_support::context_with_log(&tree.path("ops.log"));
    let file = tree.file("plain.txt", "data");
    test_support::remove(&ctx, &file, RemovalKind::DeletePermanently).expect("removal");
    let read = read_log(Path::new(&tree.path("ops.log"))).expect("read");
    assert_eq!(read.records.len(), 1);
}

#[test]
#[allow(clippy::permissions_set_readonly_false)]
fn review_read_only_log_file_loses_the_record_but_not_the_removal() {
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    std::fs::write(&log_path, "").expect("create log");
    let mut perms = std::fs::metadata(&log_path).expect("stat").permissions();
    perms.set_readonly(true);
    std::fs::set_permissions(&log_path, perms).expect("make log read-only");
    let ctx = test_support::context_with_log(&log_path);
    let file = tree.file("plain.txt", "data");
    let outcome = remove_item(
        &ctx,
        &file,
        RemovalKind::DeletePermanently,
        Purpose::Other,
        OwnerGuard::NoOwner,
        &|| false,
    )
    .expect("removal must succeed when the log cannot be written");
    assert!(!outcome.log_written);
    assert_eq!(ctx.log_lost_count(), 1);
    assert!(!tree.exists("plain.txt"));
    // Restore permissions so TempTree cleanup can remove the root.
    let mut perms = std::fs::metadata(&log_path).expect("stat").permissions();
    perms.set_readonly(false);
    let _ = std::fs::set_permissions(&log_path, perms);
}

#[test]
fn review_log_below_a_file_as_parent_loses_the_record_but_not_the_removal() {
    let tree = TempTree::new();
    tree.file("blocker", "not a directory");
    let log_path = format!(r"{}\ops.log", tree.path("blocker"));
    let ctx = test_support::context_with_log(&log_path);
    let file = tree.file("plain.txt", "data");
    let outcome = remove_item(
        &ctx,
        &file,
        RemovalKind::DeletePermanently,
        Purpose::Other,
        OwnerGuard::NoOwner,
        &|| false,
    )
    .expect("removal must succeed when the log parent is a file");
    assert!(!outcome.log_written);
    assert_eq!(ctx.log_lost_count(), 1);
    assert!(!tree.exists("plain.txt"));
}

#[test]
fn review_large_flat_tree_of_10000_files_validates_and_removes() {
    let tree = TempTree::new();
    let root = tree.dir("large");
    let start = Instant::now();
    for i in 0..10_000 {
        std::fs::write(Path::new(&root).join(format!("file{i:05}.txt")), "x").expect("write file");
    }
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate 10k");
    let validate_elapsed = start.elapsed();
    assert_eq!(validated.entries().len(), 10_000);
    let remove_start = Instant::now();
    remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false)
        .expect("remove 10k tree");
    assert!(!tree.exists("large"));
    eprintln!(
        "review large flat tree: 10,000 files validated in {:?}, removed in {:?}, total {:?}",
        validate_elapsed,
        remove_start.elapsed(),
        start.elapsed()
    );
}

#[test]
fn review_deep_tree_of_200_nested_folders_removes() {
    let tree = TempTree::new();
    let mut current = tree.root.clone();
    for i in 0..200 {
        current = current.join(format!("d{i:03}"));
        std::fs::create_dir(&current).expect("create nested folder");
    }
    std::fs::write(current.join("leaf.txt"), "leaf").expect("write leaf");
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &current.to_string_lossy(), Purpose::Other, &|| false)
        .expect("validate 200-deep tree");
    assert_eq!(validated.entries().len(), 1);
    remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false)
        .expect("remove 200-deep tree");
    assert!(!current.exists());
}

#[test]
fn review_cancelling_the_large_tree_walk_and_removal_removes_nothing_then_stops() {
    let tree = TempTree::new();
    let root = tree.dir("large");
    for i in 0..100 {
        std::fs::write(Path::new(&root).join(format!("file{i:03}.txt")), "x").expect("write file");
    }
    let ctx = test_support::test_context();
    assert!(
        matches!(
            validate_tree(&ctx, &root, Purpose::Other, &|| true),
            Err(RemovalError::Cancelled { .. })
        ),
        "a cancelled walk must remove nothing"
    );
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate");
    let calls = AtomicUsize::new(0);
    let cancel = || calls.fetch_add(1, Ordering::Relaxed) >= 3;
    let result = remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &cancel);
    assert!(
        matches!(
            result,
            Err(RemovalError::PartialFailure {
                ref cause,
                ..
            }) if matches!(&**cause, RemovalError::Cancelled { .. })
        ),
        "cancellation must stop the removal part-way, got {result:?}"
    );
    assert!(tree.exists("large"));
    assert!(
        std::path::Path::new(&root)
            .read_dir()
            .expect("list")
            .count()
            > 0
    );
}

#[test]
fn review_cancel_signal_firing_in_a_directory_recycle_walk_keeps_everything() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    tree.file(r"tree\inside.txt", "inside");
    let calls = AtomicUsize::new(0);
    // First cancel check passes, the walk's check cancels.
    let cancel = || calls.fetch_add(1, Ordering::Relaxed) >= 1;
    let result = remove_item(
        &test_support::test_context(),
        &root,
        RemovalKind::Recycle,
        Purpose::Other,
        OwnerGuard::NoOwner,
        &cancel,
    );
    assert!(
        matches!(result, Err(RemovalError::Cancelled { .. })),
        "cancel during the recycle walk must keep the tree, got {result:?}"
    );
    assert!(tree.exists(r"tree\inside.txt"));
}
