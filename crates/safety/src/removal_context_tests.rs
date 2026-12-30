//! Tests for the step 2d fix, part 2: the removal door
//! rebuilt around [`RemovalContext`]. Each test here pins one
//! of the fix points: one context built from the real PC or
//! (test-only) from fakes, protected forms built once per
//! context, the owner stated as an enum, the owner check for a
//! recycle running after the walk, the purpose stored in a
//! [`ValidatedTree`], partial-failure reporting, and
//! cancellation in the walk and the removal.

use crate::exclusions::ExclusionState;
use crate::removal::{
    OwnerCheck, OwnerGuard, RemovalContext, RemovalError, RemovalKind, remove_item,
    remove_validated_tree, validate_tree,
};
use crate::test_support::{self, TempTree};
use crate::{Purpose, RefusalReason, SystemLocations};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Owner {
    running: Option<bool>,
}

impl OwnerCheck for Owner {
    fn owner_running(&self) -> Option<bool> {
        self.running
    }
}

#[test]
fn removal_context_from_real_builds_from_the_real_pc_and_exclusion_file() {
    let tree = TempTree::new();
    let missing_file = tree.path("no-such-exclusions.txt");
    assert!(
        RemovalContext::from_real(Path::new(&missing_file)).is_ok(),
        "a missing exclusion file means no user patterns, on the real PC"
    );
}

#[test]
fn test_context_rejects_a_location_that_is_not_there() {
    let mut locations = test_support::fake_locations();
    locations.system_root.clear();
    assert!(RemovalContext::for_test(locations, test_support::no_exclusions()).is_err());
}

#[test]
fn one_context_serves_many_removals() {
    let tree = TempTree::new();
    let ctx = test_support::test_context();
    for name in ["one.txt", "two.txt", "three.txt"] {
        let file = tree.file(name, "data");
        test_support::remove(&ctx, &file, RemovalKind::DeletePermanently)
            .expect("remove with the shared context");
        assert!(!tree.exists(name));
    }
    let root = tree.dir("tree");
    tree.file(r"tree\inside.txt", "inside");
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate");
    remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false)
        .expect("remove validated tree with the shared context");
    assert!(!tree.exists("tree"));
}

#[test]
fn recycle_runs_the_owner_check_after_the_walk() {
    // A directory with an excluded child and a running owner:
    // the walk (and its exclusion refusal) must win over the
    // owner check. Before the fix the owner was checked first.
    let tree = TempTree::new();
    let root = tree.dir("tree");
    let excluded = tree.file(r"tree\excluded.txt", "excluded");
    let ctx = test_support::context_with_exclusions(ExclusionState::from_patterns(vec![excluded]));
    let running = Owner {
        running: Some(true),
    };
    assert_eq!(
        remove_item(
            &ctx,
            &root,
            RemovalKind::Recycle,
            Purpose::Other,
            OwnerGuard::Check(&running),
            &|| false
        ),
        Err(RemovalError::Refused(RefusalReason::Excluded))
    );
    assert!(tree.exists("tree"));
    // The allowed case: no exclusion, running owner still blocks.
    let plain = test_support::test_context();
    let clear_tree = TempTree::new();
    let dir = clear_tree.dir("tree");
    clear_tree.file(r"tree\inside.txt", "inside");
    assert_eq!(
        remove_item(
            &plain,
            &dir,
            RemovalKind::Recycle,
            Purpose::Other,
            OwnerGuard::Check(&running),
            &|| false
        ),
        Err(RemovalError::OwnerRunning { path: dir.clone() })
    );
    assert!(clear_tree.exists("tree"));
}

#[test]
fn a_validated_tree_remembers_its_purpose() {
    // A Teams WebView cache leaf is allowed only while cleaning
    // (the Packages exception). Validating it under Cleaning
    // and removing it must still use Cleaning, even though
    // `remove_validated_tree` takes no purpose of its own.
    let tree = TempTree::new();
    let local_appdata = tree.dir(r"AppData\Local");
    let leaf = tree.file(
        r"AppData\Local\Packages\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView\Profile 1\Cache\file.txt",
        "cache",
    );
    let locations = SystemLocations {
        system_root: r"D:\SysRoot".to_owned(),
        windir: r"D:\WinDir".to_owned(),
        program_files: r"D:\Program Files".to_owned(),
        program_files_x86: r"D:\Program Files (x86)".to_owned(),
        program_data: r"D:\ProgramData".to_owned(),
        user_profile: tree.path("User"),
        local_appdata,
        appdata: tree.path(r"AppData\Roaming"),
    };
    let ctx = test_support::context_with_locations(locations);
    assert_eq!(
        validate_tree(&ctx, &leaf, Purpose::Other, &|| false),
        Err(RemovalError::Refused(RefusalReason::Packages))
    );
    let validated =
        validate_tree(&ctx, &leaf, Purpose::Cleaning, &|| false).expect("validate while cleaning");
    assert_eq!(validated.purpose(), Purpose::Cleaning);
    remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false)
        .expect("removal uses the stored Cleaning purpose");
    assert!(!Path::new(&leaf).exists());
}

#[test]
fn partial_failure_reports_the_first_entry_that_went_and_the_one_it_stopped_at() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    let deep = tree.file(r"tree\deep\child.txt", "original");
    let short = tree.file(r"tree\x.txt", "original");
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate tree");
    // Swap the shorter entry: removal goes deepest first, so
    // `deep\child.txt` is removed and `x.txt` stops the run.
    std::fs::remove_file(&short).expect("remove original short entry");
    tree.file(r"tree\x.txt", "replacement");
    assert_eq!(
        remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &|| false),
        Err(RemovalError::PartialFailure {
            // Entries: deep\child.txt, deep, x.txt, plus the root.
            removed: 1,
            total: 4,
            bytes_removed: Some(8),
            stopped_at: short.clone(),
            cause: Box::new(RemovalError::Changed {
                path: short.clone()
            }),
        })
    );
    assert!(!Path::new(&deep).exists(), "the deeper entry was removed");
    assert_eq!(
        std::fs::read_to_string(&short).expect("replacement survives"),
        "replacement"
    );
    assert!(tree.exists("tree"));
}

#[test]
fn a_cancelled_walk_removes_nothing() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    tree.file(r"tree\inside.txt", "inside");
    assert_eq!(
        validate_tree(
            &test_support::test_context(),
            &root,
            Purpose::Other,
            &|| true
        ),
        Err(RemovalError::Cancelled { path: root.clone() })
    );
    assert!(tree.exists(r"tree\inside.txt"));
}

#[test]
fn a_cancelled_removal_stops_partway_and_reports_progress() {
    let tree = TempTree::new();
    let root = tree.dir("tree");
    let deep = tree.file(r"tree\deep\child.txt", "deep");
    let short = tree.file(r"tree\x.txt", "short");
    let ctx = test_support::test_context();
    let validated = validate_tree(&ctx, &root, Purpose::Other, &|| false).expect("validate tree");
    // Cancel on the third check: the initial check and the
    // first (deepest) entry pass, the second entry is stopped.
    let calls = AtomicUsize::new(0);
    let cancel = || calls.fetch_add(1, Ordering::Relaxed) >= 2;
    assert_eq!(
        remove_validated_tree(&ctx, &validated, OwnerGuard::NoOwner, &cancel),
        Err(RemovalError::PartialFailure {
            // Entries: deep\child.txt, deep, x.txt, plus the root.
            removed: 1,
            total: 4,
            bytes_removed: Some(4),
            stopped_at: short.clone(),
            cause: Box::new(RemovalError::Cancelled {
                path: short.clone()
            }),
        })
    );
    assert!(!Path::new(&deep).exists(), "the first entry was removed");
    assert_eq!(
        std::fs::read_to_string(&short).expect("short survives"),
        "short"
    );
    assert!(tree.exists("tree"));
}
