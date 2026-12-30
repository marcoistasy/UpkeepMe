//! Tests for the step 2d removal door (PLAN section 7, rules
//! 6, 8, 9, 11 and 12). Every test works inside a fresh
//! temporary directory it created, with fake system locations
//! through a test-only [`RemovalContext`], so no protected
//! folder is touched. Deletion through the door is the point
//! of these tests; cleanup of the temp root at the end uses
//! the same temporary folders only.

use crate::exclusions::ExclusionState;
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

#[test]
fn delete_plain_file_removes_it_and_reports_one_entry() {
    let tree = TempTree::new();
    let file = tree.file("plain.txt", "data");
    let outcome = remove(
        &test_support::test_context(),
        &file,
        RemovalKind::DeletePermanently,
    )
    .expect("delete plain file");
    assert_eq!(outcome.kind, RemovalKind::DeletePermanently);
    assert_eq!(outcome.entries_removed, 1);
    assert_eq!(outcome.recycled_to, None);
    assert!(!tree.exists("plain.txt"));
}

#[test]
fn delete_missing_path_fails() {
    let tree = TempTree::new();
    let missing = tree.path("gone.txt");
    assert!(
        remove(
            &test_support::test_context(),
            &missing,
            RemovalKind::DeletePermanently
        )
        .is_err()
    );
    assert!(!Path::new(&missing).exists());
}

#[test]
fn delete_refuses_a_protected_path_before_touching_anything() {
    // The allowed case is the plain-file delete above; here the
    // protected tree refuses before any identity read happens.
    assert_eq!(
        remove(
            &test_support::test_context(),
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
    let ctx =
        test_support::context_with_exclusions(ExclusionState::from_patterns(vec![file.clone()]));
    assert_eq!(
        remove(&ctx, &file, RemovalKind::DeletePermanently),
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
    let outcome = remove(
        &test_support::test_context(),
        &root,
        RemovalKind::DeletePermanently,
    )
    .expect("delete tree");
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
    let ctx = test_support::context_with_exclusions(ExclusionState::from_patterns(vec![
        excluded.clone(),
    ]));
    assert!(remove(&ctx, &root, RemovalKind::DeletePermanently).is_err());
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
    if !test_support::make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false)
        .expect("validate tree with a junction child");
    // The link is one leaf entry; the target's file is not listed.
    assert_eq!(validated.entries().len(), 2);
    assert!(
        validated
            .entries()
            .iter()
            .any(|entry| entry.path == link && !entry.is_directory)
    );
    assert!(
        validated
            .entries()
            .iter()
            .all(|entry| !entry.path.ends_with(r"target\keep.txt"))
    );
    remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false)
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
    if !test_support::make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    remove(
        &test_support::test_context(),
        &link,
        RemovalKind::DeletePermanently,
    )
    .expect("delete the link itself");
    assert!(!Path::new(&link).exists(), "link is gone");
    assert!(tree.exists(r"target\keep.txt"), "target contents survive");
}

#[test]
fn a_file_through_a_junction_parent_is_refused_but_the_real_spelling_deletes() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    let real = tree.file(r"target\inner.txt", "inner");
    let link = tree.path("link");
    if !test_support::make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let through_link = format!(r"{link}\inner.txt");
    assert!(
        remove(
            &test_support::test_context(),
            &through_link,
            RemovalKind::DeletePermanently
        )
        .is_err(),
        "a parent link must refuse"
    );
    assert!(tree.exists(r"target\inner.txt"));
    remove(
        &test_support::test_context(),
        &real,
        RemovalKind::DeletePermanently,
    )
    .expect("delete via real spelling");
    assert!(!tree.exists(r"target\inner.txt"));
    test_support::remove_junction(&link);
}

#[test]
fn a_child_swapped_after_validation_reports_partial_failure() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    let child = tree.file(r"tree\child.txt", "original");
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate tree");
    std::fs::remove_file(&child).expect("remove original child");
    tree.file(r"tree\child.txt", "replacement");
    assert_eq!(
        remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false),
        Err(RemovalError::PartialFailure {
            removed: 0,
            total: 2,
            bytes_removed: Some(0),
            stopped_at: child.clone(),
            cause: Box::new(RemovalError::Changed {
                path: child.clone()
            }),
        })
    );
    assert_eq!(
        std::fs::read_to_string(&child).expect("replacement survives"),
        "replacement"
    );
    assert!(tree.exists("tree"));
}

#[test]
fn a_folder_that_gained_a_file_after_the_walk_reports_partial_failure() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    tree.file(r"tree\walked.txt", "walked");
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate tree");
    let late = tree.file(r"tree\late.txt", "late");
    match remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false) {
        Err(RemovalError::PartialFailure {
            removed,
            total,
            bytes_removed,
            stopped_at,
            cause,
        }) => {
            // The walked file went; the root, now non-empty, did not.
            assert_eq!(removed, 1);
            assert_eq!(total, 2);
            assert_eq!(bytes_removed, Some(6));
            assert_eq!(stopped_at, root);
            assert!(
                matches!(*cause, RemovalError::Platform(_)),
                "root delete must fail as a platform error, got {cause:?}"
            );
        }
        other => panic!("expected partial failure, got {other:?}"),
    }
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
    let ctx = test_support::test_context();
    let running = Owner {
        running: Some(true),
    };
    assert_eq!(
        remove_item(
            &ctx,
            &file,
            RemovalKind::DeletePermanently,
            Purpose::Other,
            OwnerGuard::Check(&running),
            &|| false
        ),
        Err(RemovalError::PartialFailure {
            removed: 0,
            total: 1,
            bytes_removed: Some(0),
            stopped_at: file.clone(),
            cause: Box::new(RemovalError::OwnerRunning { path: file.clone() }),
        })
    );
    let unknown = Owner { running: None };
    assert_eq!(
        remove_item(
            &ctx,
            &file,
            RemovalKind::DeletePermanently,
            Purpose::Other,
            OwnerGuard::Check(&unknown),
            &|| false
        ),
        Err(RemovalError::PartialFailure {
            removed: 0,
            total: 1,
            bytes_removed: Some(0),
            stopped_at: file.clone(),
            cause: Box::new(RemovalError::OwnerRunning { path: file.clone() }),
        })
    );
    assert!(tree.exists("cache.bin"));
    let clear = Owner {
        running: Some(false),
    };
    remove_item(
        &ctx,
        &file,
        RemovalKind::DeletePermanently,
        Purpose::Other,
        OwnerGuard::Check(&clear),
        &|| false,
    )
    .expect("delete once the owner is clear");
    assert!(!tree.exists("cache.bin"));
}

#[test]
fn a_failed_recycle_call_keeps_the_item_and_never_deletes_it_instead() {
    // The recycle call itself fails after every check passes.
    // The door must report the failure and keep the file: no
    // fallback to permanent deletion (rule 12). The failing
    // stub stands in for `platform::recycle`, which no test
    // can make fail deterministically on a real drive.
    let tree = TempTree::new();
    let file = tree.file("keep.txt", "data");
    let failing = |path: &str, _snapshot: &platform::PathSnapshot| {
        Err(platform::PlatformError::with_code("recycle", path, 5))
    };
    let result = crate::removal_impl::remove_recycle_inner(
        &test_support::test_context(),
        &file,
        Purpose::Other,
        OwnerGuard::NoOwner,
        &|| false,
        &failing,
    );
    assert!(
        matches!(result, Err(RemovalError::Platform(_))),
        "a failed recycle call must surface as an error, got {result:?}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("file survives a failed recycle"),
        "data"
    );
}

#[test]
fn recycle_plain_file_returns_its_recycled_path_with_same_contents() {
    let tree = TempTree::new();
    let file = tree.file("recycled.txt", "data");
    let outcome = remove(&test_support::test_context(), &file, RemovalKind::Recycle)
        .expect("recycle plain file");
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
    let outcome = remove(&test_support::test_context(), &root, RemovalKind::Recycle)
        .expect("recycle directory");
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
    if !test_support::make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    assert!(remove(&test_support::test_context(), &link, RemovalKind::Recycle).is_err());
    assert!(Path::new(&link).exists(), "link stays");
    assert!(tree.exists(r"target\keep.txt"), "target contents survive");
    test_support::remove_junction(&link);
}
