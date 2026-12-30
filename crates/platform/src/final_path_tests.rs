//! Tests for `final_path` and `is_link`. Ported cases from Mole's
//! `tests/Core.Tests.ps1` (`Resolve-SafePath` 8.3 and junction cases)
//! and `lib/core/base.ps1` `Resolve-MoleExistingPathInfo`. All work
//! inside a fresh temporary directory.

use crate::final_path::{ResolvedPath, final_path, is_link, resolve_safe};
use crate::test_support::{TempTree, make_junction, remove_junction, short_names_available};

/// The final spelling of `path`, for comparing final-to-final.
/// `std::env::temp_dir()` can hand back a short (`MARCOI~1`) spelling
/// while `GetFinalPathNameByHandle` returns the long one; the
/// wrapper is right either way, so tests must not compare the two
/// spellings directly.
fn final_of(path: &str) -> String {
    match final_path(path).expect("resolve expected path") {
        ResolvedPath::Resolved(resolved) => resolved,
        other => panic!("expected a resolved path, got {other:?}"),
    }
}

#[test]
fn final_path_resolves_plain_path_to_itself() {
    let tree = TempTree::new();
    let dir = tree.dir(r"a\b");
    assert_eq!(final_path(&dir), Ok(ResolvedPath::Resolved(final_of(&dir))));
    // The final spelling is the long one, not the short form the
    // temp directory was handed back in.
    assert!(!final_of(&dir).contains('~'), "final path must be long");
}

#[test]
fn final_path_reports_missing_as_not_found() {
    let tree = TempTree::new();
    let missing = format!(r"{}\no-such-dir", tree.root());
    assert_eq!(final_path(&missing), Ok(ResolvedPath::NotFound));
    // `resolve_safe` keeps the lexical answer for a missing path,
    // so planning for a candidate still works.
    assert_eq!(resolve_safe(&missing), Ok(missing.clone()));
}

#[test]
fn final_path_through_junction_reaches_target() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    tree.file("target\\keep.txt", "keep");
    let link = format!(r"{}\link", tree.root());
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let resolved = final_path(&link).expect("resolve through junction");
    assert_eq!(resolved, ResolvedPath::Resolved(final_of(&target)));
    assert_eq!(resolve_safe(&link), Ok(final_of(&target)));
    // The typed spelling and the final path differ here: that is
    // exactly what `safety` must judge in both spellings.
    assert_ne!(link, target);
    remove_junction(&link);
}

#[test]
fn is_link_true_for_junction_false_for_plain_and_missing() {
    let tree = TempTree::new();
    let target = tree.dir("target");
    let link = format!(r"{}\link", tree.root());
    assert_eq!(is_link(&target), Ok(false), "plain directory is not a link");
    assert_eq!(
        is_link(&format!(r"{}\no-such", tree.root())),
        Ok(false),
        "a missing path is not a link"
    );
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    assert_eq!(is_link(&link), Ok(true), "a junction is a link");
    remove_junction(&link);
}

#[test]
fn final_path_refuses_empty_and_relative() {
    assert!(final_path("").is_err());
    assert!(final_path(r"relative\path").is_err());
}

#[test]
fn final_path_via_short_name_reaches_long_name() {
    // Port of Core.Tests 'Should protect the 8.3 short-name spelling
    // of a protected tree'. Skipped, never passed, when this volume
    // does not create 8.3 names.
    let tree = TempTree::new();
    if !short_names_available(&tree) {
        eprintln!("SKIPPED: volume does not create 8.3 short names");
        return;
    }
    let long = tree.dir("LongNamed Directory With Spaces");
    let parent = long
        .rfind('\\')
        .map_or(long.clone(), |i| long[..=i].to_owned());
    let short = format!("{parent}LONGNA~1");
    let resolved = final_path(&short).expect("resolve short name");
    assert_eq!(resolved, ResolvedPath::Resolved(final_of(&long)));
}
