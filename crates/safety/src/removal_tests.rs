//! Tests for the step 2d removal door (PLAN section 7, rules
//! 6, 8, 9, 11 and 12). Every test works inside a fresh
//! temporary directory it created, with fake system locations,
//! so no protected folder is touched. Deletion through the door
//! is the point of these tests; cleanup of the temp root at the
//! end uses the same temporary folders only.

use crate::exclusions::ExclusionState;
use crate::removal::{
    OwnerCheck, RemovalError, RemovalKind, remove_item, remove_validated_tree, validate_tree,
};
use crate::{Purpose, RefusalReason, SystemLocations};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh directory under `%TEMP%`, removed on drop.
struct TempTree {
    root: PathBuf,
}

impl TempTree {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root = std::env::temp_dir().join(format!("upkeepme-2d-{stamp}-{n}"));
        std::fs::create_dir_all(&root).expect("create temp tree root");
        Self { root }
    }

    fn path(&self, parts: &str) -> String {
        self.root
            .join(parts)
            .to_str()
            .expect("temp path is valid UTF-16")
            .to_owned()
    }

    fn dir(&self, parts: &str) -> String {
        let path = self.root.join(parts);
        std::fs::create_dir_all(&path).expect("create temp directory");
        self.path(parts)
    }

    fn file(&self, parts: &str, contents: &str) -> String {
        let path = self.root.join(parts);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent directory");
        }
        std::fs::write(&path, contents).expect("write temp file");
        self.path(parts)
    }

    fn exists(&self, parts: &str) -> bool {
        self.root.join(parts).exists()
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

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

fn no_exclusions() -> ExclusionState {
    ExclusionState::from_patterns(Vec::new())
}

fn remove(path: &str, kind: RemovalKind) -> Result<crate::removal::RemovalOutcome, RemovalError> {
    remove_item(
        path,
        kind,
        Purpose::Other,
        &fake_locations(),
        &no_exclusions(),
        None,
    )
}

fn make_junction(link: &str, target: &str) -> bool {
    std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", link, target])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

fn remove_junction(link: &str) {
    let _ = std::process::Command::new("cmd")
        .args(["/c", "rmdir", link])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

struct Owner {
    running: Option<bool>,
}

impl OwnerCheck for Owner {
    fn owner_running(&self) -> Option<bool> {
        self.running
    }
}

#[test]
fn delete_plain_file_removes_it_and_reports_one_entry() {
    let tree = TempTree::new();
    let file = tree.file("plain.txt", "data");
    let outcome = remove(&file, RemovalKind::DeletePermanently).expect("delete plain file");
    assert_eq!(outcome.kind, RemovalKind::DeletePermanently);
    assert_eq!(outcome.entries_removed, 1);
    assert_eq!(outcome.recycled_to, None);
    assert!(!tree.exists("plain.txt"));
}

#[test]
fn delete_missing_path_fails() {
    let tree = TempTree::new();
    let missing = tree.path("gone.txt");
    assert!(remove(&missing, RemovalKind::DeletePermanently).is_err());
    assert!(!Path::new(&missing).exists());
}

#[test]
fn delete_refuses_a_protected_path_before_touching_anything() {
    // The allowed case is the plain-file delete above; here the
    // protected tree refuses before any identity read happens.
    assert_eq!(
        remove(
            r"D:\Program Files\SomeApp\file.exe",
            RemovalKind::DeletePermanently
        ),
        Err(RemovalError::Refused(RefusalReason::ProtectedTree))
    );
}

#[test]
fn delete_refuses_an_excluded_file_and_keeps_it() {
    let tree = TempTree::new();
    let file = tree.file("keep.txt", "data");
    let exclusions = ExclusionState::from_patterns(vec![file.clone()]);
    assert_eq!(
        remove_item(
            &file,
            RemovalKind::DeletePermanently,
            Purpose::Other,
            &fake_locations(),
            &exclusions,
            None,
        ),
        Err(RemovalError::Refused(RefusalReason::Excluded))
    );
    assert_eq!(std::fs::read_to_string(&file).expect("kept"), "data");
}

#[test]
fn delete_nested_tree_removes_every_entry_and_the_root() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    tree.file(r"tree\top.txt", "top");
    tree.file(r"tree\a\mid.txt", "mid");
    tree.file(r"tree\a\b\deep.txt", "deep");
    let outcome = remove(&root, RemovalKind::DeletePermanently).expect("delete tree");
    // Five entries plus the root itself.
    assert_eq!(outcome.entries_removed, 6);
    assert!(!tree.exists("tree"));
}

#[test]
fn a_tree_with_an_excluded_child_is_refused_before_any_deletion() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    let kept = tree.file(r"tree\kept.txt", "kept");
    let excluded = tree.file(r"tree\excluded.txt", "excluded");
    let exclusions = ExclusionState::from_patterns(vec![excluded.clone()]);
    assert!(
        remove_item(
            &root,
            RemovalKind::DeletePermanently,
            Purpose::Other,
            &fake_locations(),
            &exclusions,
            None,
        )
        .is_err()
    );
    assert!(tree.exists("tree"));
    assert_eq!(std::fs::read_to_string(&kept).expect("kept file"), "kept");
    assert_eq!(
        std::fs::read_to_string(&excluded).expect("excluded file"),
        "excluded"
    );
}

#[test]
fn validate_tree_does_not_walk_into_a_junction_child() {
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
    let validated = validate_tree(&root, Purpose::Other, &fake_locations(), &no_exclusions())
        .expect("validate tree with a junction child");
    // The link is one leaf entry; the target's file is not listed.
    assert_eq!(validated.entries.len(), 2);
    assert!(
        validated
            .entries
            .iter()
            .any(|entry| entry.path == link && !entry.is_directory)
    );
    assert!(
        validated
            .entries
            .iter()
            .all(|entry| !entry.path.ends_with(r"target\keep.txt"))
    );
    remove_validated_tree(
        &validated,
        Purpose::Other,
        &fake_locations(),
        &no_exclusions(),
        None,
    )
    .expect("remove validated tree");
    assert!(!tree.exists("tree"));
    assert!(tree.exists(r"target\keep.txt"), "target contents survive");
}

#[test]
fn a_leaf_junction_is_removed_as_only_the_link() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file(r"target\keep.txt", "keep");
    let link = tree.path("link");
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    remove(&link, RemovalKind::DeletePermanently).expect("delete the link itself");
    assert!(!Path::new(&link).exists(), "link is gone");
    assert!(tree.exists(r"target\keep.txt"), "target contents survive");
}

#[test]
fn a_file_through_a_junction_parent_is_refused_but_the_real_spelling_deletes() {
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
        remove(&through_link, RemovalKind::DeletePermanently).is_err(),
        "a parent link must refuse"
    );
    assert!(tree.exists(r"target\inner.txt"));
    remove(&real, RemovalKind::DeletePermanently).expect("delete via real spelling");
    assert!(!tree.exists(r"target\inner.txt"));
    remove_junction(&link);
}

#[test]
fn a_child_swapped_after_validation_refuses_the_removal() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    let child = tree.file(r"tree\child.txt", "original");
    let validated = validate_tree(&root, Purpose::Other, &fake_locations(), &no_exclusions())
        .expect("validate tree");
    std::fs::remove_file(&child).expect("remove original child");
    tree.file(r"tree\child.txt", "replacement");
    assert_eq!(
        remove_validated_tree(
            &validated,
            Purpose::Other,
            &fake_locations(),
            &no_exclusions(),
            None
        ),
        Err(RemovalError::Changed {
            path: child.clone()
        })
    );
    assert_eq!(
        std::fs::read_to_string(&child).expect("replacement survives"),
        "replacement"
    );
    assert!(tree.exists("tree"));
}

#[test]
fn a_folder_that_gained_a_file_after_the_walk_fails_and_stays() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    tree.file(r"tree\walked.txt", "walked");
    let validated = validate_tree(&root, Purpose::Other, &fake_locations(), &no_exclusions())
        .expect("validate tree");
    let late = tree.file(r"tree\late.txt", "late");
    assert!(
        remove_validated_tree(
            &validated,
            Purpose::Other,
            &fake_locations(),
            &no_exclusions(),
            None
        )
        .is_err(),
        "the root must fail: it is no longer empty"
    );
    assert!(tree.exists("tree"), "the root stays");
    assert_eq!(
        std::fs::read_to_string(&late).expect("late file survives"),
        "late"
    );
}

#[test]
fn owner_running_or_unknown_blocks_removal_until_it_is_clear() {
    let tree = TempTree::new();
    let file = tree.file("cache.bin", "data");
    let running = Owner {
        running: Some(true),
    };
    assert_eq!(
        remove_item(
            &file,
            RemovalKind::DeletePermanently,
            Purpose::Other,
            &fake_locations(),
            &no_exclusions(),
            Some(&running),
        ),
        Err(RemovalError::OwnerRunning { path: file.clone() })
    );
    let unknown = Owner { running: None };
    assert_eq!(
        remove_item(
            &file,
            RemovalKind::DeletePermanently,
            Purpose::Other,
            &fake_locations(),
            &no_exclusions(),
            Some(&unknown),
        ),
        Err(RemovalError::OwnerRunning { path: file.clone() })
    );
    assert!(tree.exists("cache.bin"));
    let clear = Owner {
        running: Some(false),
    };
    remove_item(
        &file,
        RemovalKind::DeletePermanently,
        Purpose::Other,
        &fake_locations(),
        &no_exclusions(),
        Some(&clear),
    )
    .expect("delete once the owner is clear");
    assert!(!tree.exists("cache.bin"));
}

#[test]
fn recycle_plain_file_returns_its_recycled_path_with_same_contents() {
    let tree = TempTree::new();
    let file = tree.file("recycled.txt", "data");
    let outcome = remove(&file, RemovalKind::Recycle).expect("recycle plain file");
    assert_eq!(outcome.kind, RemovalKind::Recycle);
    assert_eq!(outcome.entries_removed, 1);
    let recycled = outcome.recycled_to.expect("recycled path reported");
    assert!(!tree.exists("recycled.txt"), "source is gone");
    assert_eq!(
        std::fs::read_to_string(&recycled).expect("recycled file exists"),
        "data"
    );
}

#[test]
fn recycle_directory_moves_it_as_a_whole() {
    let tree = TempTree::new();
    let root = tree.dir("recycled-dir");
    tree.file(r"recycled-dir\inside.txt", "inside");
    let outcome = remove(&root, RemovalKind::Recycle).expect("recycle directory");
    let recycled = outcome.recycled_to.expect("recycled path reported");
    assert!(!tree.exists("recycled-dir"), "source is gone");
    assert!(
        Path::new(&recycled).is_dir(),
        "recycled path is a directory"
    );
}

#[test]
fn a_failed_recycle_keeps_the_item_and_never_deletes_it_instead() {
    // Recycling a link is refused by the door. If a failed recycle
    // fell back to permanent deletion, the link would be gone.
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file(r"target\keep.txt", "keep");
    let link = tree.path("link");
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    assert!(remove(&link, RemovalKind::Recycle).is_err());
    assert!(Path::new(&link).exists(), "link stays");
    assert!(tree.exists(r"target\keep.txt"), "target contents survive");
    remove_junction(&link);
}
