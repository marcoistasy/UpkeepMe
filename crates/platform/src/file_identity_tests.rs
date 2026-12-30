//! Tests for `file_identity`: the whole ancestor chain, link rules
//! and the recheck. Ported cases from Mole's `tests/
//! CleanupBoundary.Tests.ps1` ("Tree walk snapshots") and
//! `lib/core/file_ops.ps1` `Get-MolePathSnapshot`. Every test works
//! inside a fresh temporary directory it created.

use crate::file_identity::{snapshot, snapshot_still_matches};
use crate::test_support::{TempTree, make_junction, remove_junction};

#[test]
fn snapshot_binds_every_component_root_first() {
    let tree = TempTree::new();
    let deep = tree.dir(r"a\b\c");
    let snap = snapshot(&deep, false).expect("snapshot of a plain tree");
    assert_eq!(snap.path, deep);
    assert!(!snap.allow_leaf_link());
    // Root first, leaf last, one entry per component. The first
    // entry is the drive root itself, `X:\`.
    assert_eq!(snap.entries.first().unwrap().path, &tree.root()[..3]);
    assert_eq!(snap.entries.last().unwrap().path, deep);
    assert!(snap.entries.len() >= 3);
    // Identities are distinct for distinct components.
    let ids: std::collections::HashSet<_> = snap.entries.iter().map(|e| &e.identity).collect();
    assert_eq!(ids.len(), snap.entries.len());
}

#[test]
fn snapshot_refuses_missing_and_relative_and_empty() {
    let tree = TempTree::new();
    let missing = format!(r"{}\no-such-dir", tree.root());
    assert!(
        snapshot(&missing, false).is_err(),
        "missing path must refuse"
    );
    assert!(snapshot(r"relative\path", false).is_err());
    assert!(snapshot("", false).is_err());
    assert!(snapshot("   ", false).is_err());
    // UNC is refused: Mole's snapshot accepts only `^[A-Za-z]:\`.
    assert!(snapshot(r"\\server\share\path", false).is_err());
}

#[test]
fn snapshot_still_matches_unchanged_tree() {
    let tree = TempTree::new();
    let deep = tree.dir(r"a\b\c");
    let snap = snapshot(&deep, false).expect("snapshot");
    assert!(snapshot_still_matches(&snap));
}

#[test]
fn snapshot_refuses_when_directory_is_replaced() {
    // Port of CleanupBoundary 'Fails the recheck when a directory is
    // replaced after the walk': rename the parent, rebuild it, and
    // the recheck must fail because the identity changed.
    let tree = TempTree::new();
    tree.dir(r"a\b\c");
    tree.file(r"a\b\c\deep.txt", "x");
    let target = format!(r"{}\a\b\c\deep.txt", tree.root());
    let snap = snapshot(&target, false).expect("snapshot of leaf file");
    assert!(snapshot_still_matches(&snap), "unchanged first");
    std::fs::rename(
        format!(r"{}\a\b", tree.root()),
        format!(r"{}\a\b-old", tree.root()),
    )
    .expect("rename parent away");
    tree.dir(r"a\b\c");
    tree.file(r"a\b\c\deep.txt", "x");
    assert!(
        !snapshot_still_matches(&snap),
        "replaced directory must fail the recheck"
    );
}

#[test]
fn snapshot_refuses_leaf_link_unless_allowed() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file("target\\keep.txt", "keep");
    let link = format!(r"{}\link", tree.root());
    if !make_junction(&link, &target) {
        // Skip, not a pass: this machine cannot make junctions.
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    // Refused without the leaf-link flag (the recycle rule).
    assert!(
        snapshot(&link, false).is_err(),
        "leaf link must refuse without the flag"
    );
    // Allowed with it (the deletion rule).
    let snap = snapshot(&link, true).expect("leaf link allowed with the flag");
    assert!(snap.allow_leaf_link());
    // And the target's identity is not what the leaf binds to: the
    // leaf binds the link itself.
    assert_ne!(
        snap.entries.last().unwrap().identity,
        snapshot(&target, false)
            .unwrap()
            .entries
            .last()
            .unwrap()
            .identity,
        "a leaf link must bind the link, not its target"
    );
    remove_junction(&link);
}

#[test]
fn snapshot_refuses_link_in_parent_chain() {
    // A junction in the parent chain must refuse even with the leaf
    // flag set: the walk must never follow one.
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file("target\\inner\\file.txt", "x");
    let link = format!(r"{}\link", tree.root());
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let through_link = format!(r"{}\link\inner\file.txt", tree.root());
    assert!(
        snapshot(&through_link, true).is_err(),
        "link in the parent chain must refuse"
    );
    // The same file through its real spelling is allowed.
    assert!(snapshot(&format!(r"{}\target\inner\file.txt", tree.root()), false).is_ok());
    remove_junction(&link);
}
