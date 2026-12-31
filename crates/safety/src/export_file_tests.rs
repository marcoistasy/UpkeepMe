//! Tests for the one export writer: a user-picked file,
//! written to a temporary file beside it and then swapped in.
//! Every test uses its own temporary folder.

use crate::export_file::{ExportError, write_export_file};
use crate::test_support::{TempTree, make_junction, remove_junction};
use std::path::Path;

fn err_kind(err: &ExportError) -> &str {
    &err.detail
}

#[test]
fn a_new_file_is_written_and_an_existing_one_is_replaced() {
    let tree = TempTree::new();
    let path = tree.root.join("apps.csv");
    write_export_file(&path, b"first").expect("write new");
    assert_eq!(std::fs::read(&path).expect("read"), b"first");
    write_export_file(&path, b"second, longer").expect("replace");
    assert_eq!(std::fs::read(&path).expect("read"), b"second, longer");
    // Only the target remains: the temporary file was swapped in.
    let names: Vec<String> = std::fs::read_dir(&tree.root)
        .expect("list")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names, ["apps.csv"]);
}

#[test]
fn a_failed_write_leaves_the_old_file_whole() {
    let tree = TempTree::new();
    let path = tree.root.join("apps.csv");
    std::fs::write(&path, b"old whole file").expect("seed");
    // A folder at the temporary file's place makes the write fail
    // before any byte reaches the target.
    let temporary = tree.root.join(".apps.csv.upkeepme-tmp");
    std::fs::create_dir(&temporary).expect("block the temporary file");
    let err = write_export_file(&path, b"new").expect_err("the write must fail");
    assert!(
        err_kind(&err).contains("temporary") || err_kind(&err).contains("directory"),
        "the failure names the blocked temporary file: {err:?}"
    );
    assert_eq!(
        std::fs::read(&path).expect("read"),
        b"old whole file",
        "the old file is untouched"
    );
}

#[test]
fn a_folder_or_relative_path_refuses() {
    let tree = TempTree::new();
    let folder = tree.dir("apps.csv");
    assert!(write_export_file(Path::new(&folder), b"x").is_err());
    assert!(write_export_file(Path::new("relative.csv"), b"x").is_err());
    assert!(!Path::new("relative.csv").exists());
}

#[test]
fn network_paths_refuse() {
    for path in [r"\\server\share\apps.csv", r"\\?\UNC\server\share\apps.csv"] {
        let err = write_export_file(Path::new(path), b"x").expect_err("network path");
        assert!(err_kind(&err).contains("network"), "{err:?} for {path}");
    }
}

#[test]
fn a_link_at_the_target_or_above_it_refuses_and_the_target_is_untouched() {
    let tree = TempTree::new();
    let target_dir = tree.dir("elsewhere");
    std::fs::write(tree.root.join("elsewhere").join("keep.txt"), b"keep").expect("seed");
    let link = tree.path("linked");
    if !make_junction(&link, &target_dir) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let through = Path::new(&link).join("apps.csv");
    assert!(write_export_file(&through, b"x").is_err());
    assert!(!Path::new(&link).join("apps.csv").exists());
    assert_eq!(
        std::fs::read(tree.root.join("elsewhere").join("keep.txt")).expect("read"),
        b"keep"
    );
    remove_junction(&link);

    let file_link = tree.path("file-link.csv");
    let real = tree.file("real.csv", "real");
    if !make_junction(&file_link, &real) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    assert!(write_export_file(Path::new(&file_link), b"x").is_err());
    assert_eq!(std::fs::read(&real).expect("read"), b"real".to_vec());
    remove_junction(&file_link);
}

#[test]
fn a_drive_root_or_a_missing_parent_refuses() {
    let tree = TempTree::new();
    assert!(write_export_file(Path::new(r"C:\"), b"x").is_err());
    assert!(write_export_file(&tree.root.join("no-such-folder").join("apps.csv"), b"x").is_err());
}

#[test]
fn a_file_open_in_another_program_is_refused_before_anything_is_written() {
    use std::os::windows::fs::OpenOptionsExt;
    let tree = TempTree::new();
    let path = tree.root.join("apps.csv");
    std::fs::write(&path, b"old whole file").expect("seed");
    // Excel lets others read an open file, but not write it.
    const FILE_SHARE_READ: u32 = 1;
    let held = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .share_mode(FILE_SHARE_READ)
        .open(&path)
        .expect("hold the file open");
    let err = write_export_file(&path, b"new").expect_err("the file is in use");
    assert_eq!(err.code, Some(32), "sharing violation: {err:?}");
    drop(held);
    assert_eq!(std::fs::read(&path).expect("read"), b"old whole file");
    assert_eq!(
        std::fs::read_dir(&tree.root).expect("list").count(),
        1,
        "no temporary file may be left behind"
    );
}
