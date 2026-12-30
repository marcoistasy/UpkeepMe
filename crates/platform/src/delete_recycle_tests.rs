//! Tests for `delete_entry` and `recycle`. Ported cases from Mole's
//! `tests/Core.Tests.ps1` ("Never deletes a folder recursively",
//! "Removes an empty read-only folder", "Fails on an entry that is
//! already gone") and `tests/Recycle.Tests.ps1`. All work inside a
//! fresh temporary directory; recycling is exercised on the real
//! Recycle Bin only for entries the test created.

use crate::delete_entry::delete_entry;
use crate::file_identity::{FileIdentity, snapshot};
use crate::recycle::recycle;
use crate::test_support::{TempTree, make_junction, remove_junction};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_READONLY, SetFileAttributesW};
use windows::core::PCWSTR;

/// Set the read-only attribute, the one the wrapper clears.
fn set_read_only(path: &str) {
    let buffer: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // unsafe: SetFileAttributesW sets the read-only bit for `path`.
    // The buffer outlives the call.
    let ok =
        unsafe { SetFileAttributesW(PCWSTR::from_raw(buffer.as_ptr()), FILE_ATTRIBUTE_READONLY) };
    assert!(ok.is_ok(), "set read-only attribute on {path}");
}

/// The leaf identity a snapshot binds for `path` (allow a leaf link).
fn expected_identity(path: &str) -> FileIdentity {
    snapshot(path, true)
        .expect("snapshot for expected identity")
        .entries
        .last()
        .expect("snapshot has a leaf")
        .identity
        .clone()
}

#[test]
fn delete_entry_removes_plain_file() {
    let tree = TempTree::new();
    let file = tree.file("plain.txt", "data");
    delete_entry(&file, &expected_identity(&file)).expect("delete plain file");
    assert!(!tree.exists("plain.txt"));
}

#[test]
fn delete_entry_refuses_a_file_swapped_for_another_of_the_same_name() {
    // The identity is bound first; the file at the path is then
    // replaced by a different file of the same name. Deleting with
    // the old identity must refuse and the replacement must stay.
    let tree = TempTree::new();
    let file = tree.file("swapped.txt", "original");
    let expected = expected_identity(&file);
    std::fs::remove_file(&file).expect("remove original");
    tree.file("swapped.txt", "replacement");
    assert_ne!(
        expected_identity(&file),
        expected,
        "replacement must bind a different identity"
    );
    assert!(
        delete_entry(&file, &expected).is_err(),
        "delete with a stale identity must be refused"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("replacement survives"),
        "replacement"
    );
    // The same path with its current identity deletes cleanly.
    delete_entry(&file, &expected_identity(&file)).expect("delete current file");
    assert!(!tree.exists("swapped.txt"));
}

#[test]
fn delete_entry_removes_empty_directory() {
    let tree = TempTree::new();
    let dir = tree.dir("empty-dir");
    delete_entry(&dir, &expected_identity(&dir)).expect("delete empty directory");
    assert!(!tree.exists("empty-dir"));
}

#[test]
fn delete_entry_refuses_nonempty_directory_and_keeps_it() {
    // Port of 'Never deletes a folder recursively when it gained
    // entries after the walk': the children must survive.
    let tree = TempTree::new();
    let dir = tree.dir("grown");
    tree.file("grown\\late.txt", "x");
    assert!(
        delete_entry(&dir, &expected_identity(&dir)).is_err(),
        "non-empty directory must be refused"
    );
    assert!(tree.exists("grown\\late.txt"), "child must survive");
}

#[test]
fn delete_entry_fails_on_missing_entry() {
    // Port of 'Fails on an entry that is already gone'.
    let tree = TempTree::new();
    assert!(
        delete_entry(
            &format!(r"{}\gone-{}", tree.root(), std::process::id()),
            &FileIdentity {
                volume: 0,
                file_id: [0; 16]
            },
        )
        .is_err()
    );
}

#[test]
fn delete_entry_fails_while_a_file_is_locked_exclusively() {
    // A handle opened with no share modes locks the file against
    // any other open, including the DELETE open delete_entry
    // makes. The delete must fail and keep the file; once the
    // handle closes, the same delete succeeds.
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_MODE, OPEN_EXISTING,
    };
    use windows::core::PCWSTR;
    let tree = TempTree::new();
    let file = tree.file("locked.txt", "data");
    let buffer: Vec<u16> = format!(r"\\?\{}", file)
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let handle = unsafe {
        CreateFileW(
            PCWSTR::from_raw(buffer.as_ptr()),
            windows::Win32::Foundation::GENERIC_READ.0,
            FILE_SHARE_MODE(0),
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    }
    .expect("open file exclusively");
    let expected = expected_identity(&file);
    assert!(
        delete_entry(&file, &expected).is_err(),
        "delete of a locked file must fail"
    );
    let handle: HANDLE = handle;
    unsafe {
        let _ = windows::Win32::Foundation::CloseHandle(handle);
    }
    assert_eq!(
        std::fs::read_to_string(&file).expect("locked file survives"),
        "data"
    );
    delete_entry(&file, &expected_identity(&file)).expect("delete after the lock is released");
    assert!(!tree.exists("locked.txt"));
}

#[test]
fn delete_entry_removes_read_only_file_and_empty_read_only_folder() {
    // Port of 'Removes an empty read-only folder' and the read-only
    // file cases.
    let tree = TempTree::new();
    let file = tree.file("ro.txt", "data");
    set_read_only(&file);
    delete_entry(&file, &expected_identity(&file)).expect("delete read-only file");
    assert!(!tree.exists("ro.txt"));

    let dir = tree.dir("ro-dir");
    set_read_only(&dir);
    delete_entry(&dir, &expected_identity(&dir)).expect("delete read-only empty directory");
    assert!(!tree.exists("ro-dir"));
}

#[test]
fn delete_entry_removes_only_the_link() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file("target\\keep.txt", "keep");
    let link = format!(r"{}\link", tree.root());
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    delete_entry(&link, &expected_identity(&link)).expect("delete the link itself");
    assert!(!std::path::Path::new(&link).exists(), "link is gone");
    assert!(tree.exists("target\\keep.txt"), "target contents survive");
}

/// Recycle `path` with a fresh snapshot (leaf links refused, as
/// `safety` recycles), returning the recycled path `recycle` reports.
fn recycle_with_snapshot(path: &str) -> Result<String, crate::error::PlatformError> {
    let snap = snapshot(path, false)?;
    recycle(path, &snap)
}

#[test]
fn recycle_moves_plain_file_and_returns_its_recycled_path_with_same_contents() {
    let tree = TempTree::new();
    let file = tree.file("recycled.txt", "data");
    let recycled = recycle_with_snapshot(&file).expect("recycle plain file");
    assert!(!tree.exists("recycled.txt"), "source is gone");
    assert_eq!(
        std::fs::read_to_string(&recycled).expect("recycled file exists at returned path"),
        "data"
    );
}

#[test]
fn recycle_moves_empty_directory() {
    let tree = TempTree::new();
    let dir = tree.dir("recycled-dir");
    let recycled = recycle_with_snapshot(&dir).expect("recycle empty directory");
    assert!(!tree.exists("recycled-dir"), "source is gone");
    assert!(
        std::path::Path::new(&recycled).is_dir(),
        "recycled path is a directory: {recycled}"
    );
}

#[test]
fn recycle_refuses_missing_entry_and_leaves_it_absent() {
    let tree = TempTree::new();
    let missing = format!(r"{}\no-such-file.txt", tree.root());
    assert!(
        recycle_with_snapshot(&missing).is_err(),
        "recycling a missing entry must fail"
    );
}

#[test]
fn recycle_refuses_when_snapshot_no_longer_matches() {
    // Bind a snapshot, then swap the file for another of the same
    // name. Rechecking just before RecycleItem must refuse and the
    // replacement must stay.
    let tree = TempTree::new();
    let file = tree.file("swap-recycle.txt", "original");
    let snap = snapshot(&file, false).expect("snapshot");
    std::fs::remove_file(&file).expect("remove original");
    tree.file("swap-recycle.txt", "replacement");
    assert!(
        recycle(&file, &snap).is_err(),
        "stale snapshot must refuse the recycle"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("replacement survives"),
        "replacement"
    );
}

#[test]
fn recycle_refuses_snapshot_taken_for_a_different_path() {
    let tree = TempTree::new();
    let file = tree.file("recycled.txt", "data");
    let other = tree.file("other.txt", "other");
    let snap = snapshot(&other, false).expect("snapshot of the other file");
    assert_ne!(snap.path, file);
    assert!(
        recycle(&file, &snap).is_err(),
        "a snapshot for another path must refuse the recycle"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("file survives"),
        "data"
    );
    assert!(tree.exists("other.txt"), "other file survives too");
}

#[test]
fn recycle_refuses_snapshot_with_allow_leaf_link() {
    let tree = TempTree::new();
    let file = tree.file("leaf-link-snapshot.txt", "data");
    let snap = snapshot(&file, true).expect("snapshot allowing a leaf link");
    assert!(snap.allow_leaf_link());
    assert!(
        recycle(&file, &snap).is_err(),
        "recycling with allow_leaf_link set must be refused"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("file survives"),
        "data"
    );
}

#[test]
fn recycle_refuses_link_and_keeps_target() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file("target\\keep.txt", "keep");
    let link = format!(r"{}\link", tree.root());
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    assert!(
        recycle_with_snapshot(&link).is_err(),
        "recycling a link must be refused"
    );
    assert!(std::path::Path::new(&link).exists(), "link stays");
    assert!(tree.exists("target\\keep.txt"), "target contents survive");
    remove_junction(&link);
}

#[test]
fn recycle_refuses_empty_and_relative() {
    assert!(recycle_with_snapshot("").is_err());
    assert!(recycle_with_snapshot(r"relative\file.txt").is_err());
}

#[test]
fn delete_entry_trailing_dot_spelling_leaves_foo_untouched() {
    // `foo` and `foo.` created through `\\?\` are distinct entries.
    // Asking to delete the `foo.` spelling must not touch `foo`:
    // normalize refuses a trailing-dot segment, so the delete fails
    // before any open, and both folders stay.
    let tree = TempTree::new();
    let foo = tree.dir("foo");
    let foo_dot = format!(r"{}\foo.", tree.root());
    let extended = format!(r"\\?\{}", foo_dot);
    if std::fs::create_dir(&extended).is_err() {
        eprintln!("SKIPPED: volume does not allow a trailing-dot name via \\\\?\\");
        return;
    }
    let dotted = format!(r"{}\foo.", tree.root());
    assert!(
        delete_entry(&dotted, &expected_identity(&foo)).is_err(),
        "trailing-dot spelling must be refused"
    );
    assert!(tree.exists("foo"), "foo is untouched");
    assert!(
        std::path::Path::new(&extended).exists(),
        "foo. is untouched too"
    );
    // Clean up the distinctly-named folder through its \\?\ spelling.
    let _ = std::fs::remove_dir(&extended);
    let _ = foo;
}
