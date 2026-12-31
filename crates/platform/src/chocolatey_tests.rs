//! Tests for the Chocolatey enumeration from `.nuspec`
//! files: deduplication by package id, a damaged
//! nuspec, a missing `lib` folder, and the
//! not-installed case. All inside a temporary folder.

use crate::chocolatey::enumerate_chocolatey_from;
use crate::test_support::TempTree;
use std::path::PathBuf;

fn joined(tree: &TempTree, parts: &str) -> PathBuf {
    std::path::Path::new(tree.root()).join(parts)
}

fn as_str(path: &std::path::Path) -> String {
    path.to_str().expect("temp path").to_owned()
}

fn nuspec(id: &str, version: &str, title: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><package><metadata><id>{id}</id><version>{version}</version><title>{title}</title><authors>Acme</authors><summary>Does things.</summary><projectUrl>https://example.invalid/{id}</projectUrl></metadata></package>"
    )
}

fn enumerate(tree: &TempTree) -> crate::chocolatey::ChocolateyEnumeration {
    let program_data = as_str(&joined(tree, "ProgramData"));
    enumerate_chocolatey_from(None, Some(&program_data), None, &[])
}

#[test]
fn packages_are_read_from_nuspec_files_and_deduplicated_by_id() {
    let tree = TempTree::new();
    tree.file(r"ProgramData\chocolatey\bin\choco.exe", "");
    tree.file(
        r"ProgramData\chocolatey\lib\acme\acme.nuspec",
        &nuspec("acme", "1.0", "Acme"),
    );
    // A newer copy of the same package wins over the old.
    tree.file(
        r"ProgramData\chocolatey\lib\acme\2.0\acme.nuspec",
        &nuspec("acme", "2.0", "Acme App"),
    );
    tree.file(
        r"ProgramData\chocolatey\lib\beta\Beta.nuspec",
        &nuspec("beta", "0.1", "Beta"),
    );
    let result = enumerate(&tree);
    assert!(result.installed);
    assert_eq!(result.problems.len(), 0, "{:?}", result.problems);
    let packages: Vec<_> = result.apps.iter().filter(|app| !app.is_itself).collect();
    assert_eq!(packages.len(), 2);
    let acme = packages.iter().find(|app| app.id == "acme").expect("acme");
    assert_eq!(acme.version.as_deref(), Some("2.0"));
    assert_eq!(acme.title.as_deref(), Some("Acme App"));
    assert_eq!(
        acme.project_url.as_deref(),
        Some("https://example.invalid/acme")
    );
    // Chocolatey itself is listed, with its install root.
    let itself = result
        .apps
        .iter()
        .find(|app| app.is_itself)
        .expect("chocolatey itself");
    assert_eq!(itself.id, "chocolatey");
    assert_eq!(
        itself.install_dir.as_deref(),
        Some(as_str(&joined(&tree, r"ProgramData\chocolatey")).as_str())
    );
}

#[test]
fn the_chocolatey_nuspec_merges_into_chocolatey_itself_keeping_its_version() {
    let tree = TempTree::new();
    tree.file(r"ProgramData\chocolatey\bin\choco.exe", "");
    tree.file(
        r"ProgramData\chocolatey\lib\chocolatey\chocolatey.nuspec",
        &nuspec("chocolatey", "1.4.0", "Chocolatey"),
    );
    let result = enumerate(&tree);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    let itself: Vec<_> = result
        .apps
        .iter()
        .filter(|app| app.id.eq_ignore_ascii_case("chocolatey"))
        .collect();
    assert_eq!(itself.len(), 1, "no second entry for Chocolatey itself");
    assert!(itself[0].is_itself);
    assert_eq!(itself[0].version.as_deref(), Some("1.4.0"));
    assert_eq!(
        itself[0].install_dir.as_deref(),
        Some(as_str(&joined(&tree, r"ProgramData\chocolatey")).as_str())
    );
}

#[test]
fn a_damaged_nuspec_is_a_problem_and_the_other_packages_still_list() {
    let tree = TempTree::new();
    tree.file(r"ProgramData\chocolatey\bin\choco.exe", "");
    tree.file(
        r"ProgramData\chocolatey\lib\acme\acme.nuspec",
        &nuspec("acme", "1.0", "Acme"),
    );
    tree.file(
        r"ProgramData\chocolatey\lib\noid\no-id.nuspec",
        "<package><metadata><version>1</version></metadata></package>",
    );
    tree.file(
        r"ProgramData\chocolatey\lib\broken\broken.nuspec",
        "not xml at all",
    );
    let result = enumerate(&tree);
    assert_eq!(result.apps.iter().filter(|app| !app.is_itself).count(), 1);
    assert_eq!(result.problems.len(), 2);
    assert!(
        result
            .problems
            .iter()
            .any(|problem| problem.target.contains("no-id.nuspec"))
    );
    assert!(
        result
            .problems
            .iter()
            .any(|problem| problem.target.contains("broken.nuspec"))
    );
}

#[test]
fn no_choco_executable_means_not_installed_with_no_problem() {
    let tree = TempTree::new();
    tree.file(
        r"ProgramData\chocolatey\lib\acme\acme.nuspec",
        &nuspec("acme", "1.0", "Acme"),
    );
    let result = enumerate(&tree);
    assert!(!result.installed);
    assert!(result.apps.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_missing_lib_folder_is_a_problem_but_chocolatey_itself_still_lists() {
    let tree = TempTree::new();
    tree.file(r"ProgramData\chocolatey\bin\choco.exe", "");
    let result = enumerate(&tree);
    assert!(result.installed);
    assert_eq!(result.apps.len(), 1);
    assert!(result.apps[0].is_itself);
    assert_eq!(result.problems.len(), 1);
    assert!(result.problems[0].target.contains(r"chocolatey\lib"));
}
