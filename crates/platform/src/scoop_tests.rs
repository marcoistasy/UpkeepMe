//! Tests for the Scoop enumeration: roots from the
//! environment, the shim and `config.json` overrides,
//! user and global apps, and the not-installed case.
//! Everything inside a temporary folder tree; no
//! environment variable of the real process is touched.

use crate::scoop::{enumerate_scoop_from, expand_env_with};
use crate::test_support::TempTree;
use std::path::PathBuf;

fn joined(tree: &TempTree, parts: &str) -> PathBuf {
    std::path::Path::new(tree.root()).join(parts)
}

fn as_str(path: &std::path::Path) -> String {
    path.to_str().expect("temp path").to_owned()
}

fn no_env(_: &str) -> Option<String> {
    None
}

fn enumerate(tree: &TempTree) -> crate::scoop::ScoopEnumeration {
    let profile = joined(tree, "Profile");
    let program_data = joined(tree, "ProgramData");
    enumerate_scoop_from(
        &as_str(&profile),
        Some(&as_str(&program_data)),
        None,
        None,
        &[],
        &no_env,
    )
}

fn make_installed(tree: &TempTree, root: &str) {
    tree.file(&format!(r"{root}\shims\scoop.ps1"), "# scoop");
}

#[test]
fn user_and_global_apps_are_listed_from_manifests() {
    let tree = TempTree::new();
    make_installed(&tree, r"Profile\scoop");
    tree.file(
        r"Profile\scoop\apps\acme\current\manifest.json",
        r#"{"version": "1.2.3", "homepage": "https://example.invalid/acme"}"#,
    );
    tree.file(
        r"Profile\scoop\apps\beta\current\manifest.json",
        "{ not json",
    );
    make_installed(&tree, r"ProgramData\scoop");
    tree.file(
        r"ProgramData\scoop\apps\globalapp\current\manifest.json",
        r#"{"version": "2.0"}"#,
    );
    let result = enumerate(&tree);
    assert!(result.installed);
    assert_eq!(result.apps.len(), 3);
    let acme = result
        .apps
        .iter()
        .find(|app| app.name == "acme")
        .expect("acme");
    assert_eq!(acme.version.as_deref(), Some("1.2.3"));
    assert_eq!(
        acme.homepage.as_deref(),
        Some("https://example.invalid/acme")
    );
    assert!(!acme.global);
    assert_eq!(
        acme.install_dir.as_deref(),
        Some(as_str(&joined(&tree, r"Profile\scoop\apps\acme")).as_str())
    );
    // The bad manifest is a problem, but beta still lists.
    assert_eq!(
        result.apps.iter().filter(|app| app.name == "beta").count(),
        1
    );
    assert_eq!(result.problems.len(), 1);
    assert!(result.problems[0].target.contains("beta"));
    let global = result
        .apps
        .iter()
        .find(|app| app.name == "globalapp")
        .expect("globalapp");
    assert!(global.global);
}

#[test]
fn no_shim_script_means_not_installed_with_no_problem() {
    let tree = TempTree::new();
    tree.file(
        r"Profile\scoop\apps\acme\current\manifest.json",
        r#"{"version": "1"}"#,
    );
    let result = enumerate(&tree);
    assert!(!result.installed);
    assert!(result.apps.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_bad_config_is_a_problem_when_installed_but_apps_still_list() {
    let tree = TempTree::new();
    make_installed(&tree, r"Profile\scoop");
    tree.file(r"Profile\scoop\config.json", "{ broken");
    tree.file(
        r"Profile\scoop\apps\acme\current\manifest.json",
        r#"{"version": "1"}"#,
    );
    let result = enumerate(&tree);
    assert!(result.installed);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn the_scoop_environment_variable_overrides_the_default_root() {
    let tree = TempTree::new();
    make_installed(&tree, r"Custom\scoop");
    tree.file(
        r"Custom\scoop\apps\acme\current\manifest.json",
        r#"{"version": "9"}"#,
    );
    let profile = as_str(&joined(&tree, "Profile"));
    let program_data = as_str(&joined(&tree, "ProgramData"));
    let custom = as_str(&joined(&tree, r"Custom\scoop"));
    let result = enumerate_scoop_from(
        &profile,
        Some(&program_data),
        Some(&custom),
        None,
        &[],
        &no_env,
    );
    assert!(result.installed);
    assert_eq!(result.user_root.as_deref(), Some(custom.as_str()));
    assert_eq!(result.apps.len(), 1);
}

#[test]
fn config_json_root_path_overrides_the_environment_root() {
    let tree = TempTree::new();
    make_installed(&tree, r"Other\scoop");
    tree.file(
        r"Other\scoop\apps\acme\current\manifest.json",
        r#"{"version": "3"}"#,
    );
    // The default root has a script too, so config is
    // what moves the scan to `Other\scoop`.
    make_installed(&tree, r"Profile\scoop");
    let other = as_str(&joined(&tree, r"Other\scoop")).replace('\\', r"\\");
    tree.file(
        r"Profile\scoop\config.json",
        &format!(r#"{{"root_path": "{other}"}}"#),
    );
    let result = enumerate(&tree);
    assert!(result.installed);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(result.apps[0].version.as_deref(), Some("3"));
}

#[test]
fn an_app_folder_named_scoop_is_skipped_like_scoop_export() {
    let tree = TempTree::new();
    make_installed(&tree, r"Profile\scoop");
    tree.file(
        r"Profile\scoop\apps\scoop\current\manifest.json",
        r#"{"version": "9"}"#,
    );
    tree.file(
        r"Profile\scoop\apps\acme\current\manifest.json",
        r#"{"version": "1"}"#,
    );
    let result = enumerate(&tree);
    assert!(result.installed);
    assert_eq!(
        result.apps.iter().map(|app| app.name.as_str()).collect::<Vec<_>>(),
        vec!["acme"]
    );
    assert!(result.problems.is_empty());
}

#[test]
fn a_utf8_byte_order_mark_in_a_manifest_is_accepted() {
    let tree = TempTree::new();
    make_installed(&tree, r"Profile\scoop");
    tree.file(
        r"Profile\scoop\apps\acme\current\manifest.json",
        "\u{feff}{\"version\": \"1.2.3\"}",
    );
    let result = enumerate(&tree);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(result.apps[0].version.as_deref(), Some("1.2.3"));
    assert!(result.problems.is_empty());
}

#[test]
fn a_missing_scoop_cmd_shim_still_tries_scoop_ps1() {
    let tree = TempTree::new();
    make_installed(&tree, r"Custom\scoop");
    tree.file(
        r"Custom\scoop\apps\acme\current\manifest.json",
        r#"{"version": "7"}"#,
    );
    let profile = as_str(&joined(&tree, "Profile"));
    let program_data = as_str(&joined(&tree, "ProgramData"));
    let shims = as_str(&joined(&tree, r"Custom\scoop\shims"));
    let result = enumerate_scoop_from(
        &profile,
        Some(&program_data),
        None,
        None,
        &[shims],
        &no_env,
    );
    assert!(result.installed);
    assert_eq!(
        result.user_root.as_deref(),
        Some(as_str(&joined(&tree, r"Custom\scoop")).as_str())
    );
    assert_eq!(result.apps.len(), 1);
    assert_eq!(result.apps[0].version.as_deref(), Some("7"));
}

#[test]
fn expand_env_with_keeps_an_unknown_variable_as_written() {
    let lookup = |name: &str| match name {
        "HOME" => Some(r"C:\Users\tester".to_owned()),
        _ => None,
    };
    assert_eq!(
        expand_env_with(r"pre%UNKNOWN%post%HOME%end", &lookup),
        r"pre%UNKNOWN%postC:\Users\testerend"
    );
}

#[test]
fn the_profile_config_json_is_a_fallback_config() {
    let tree = TempTree::new();
    make_installed(&tree, r"Other\scoop");
    let other = as_str(&joined(&tree, r"Other\scoop")).replace('\\', r"\\");
    tree.file(
        r"Profile\.config\scoop\config.json",
        &format!(r#"{{"root_path": "{other}"}}"#),
    );
    let result = enumerate(&tree);
    assert!(
        result.installed,
        "config moved the root, so the shim is found"
    );
    assert_eq!(
        result.user_root.as_deref(),
        Some(other.replace(r"\\", r"\").as_str())
    );
}
