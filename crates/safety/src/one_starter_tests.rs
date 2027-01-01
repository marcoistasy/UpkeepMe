//! Only one file in UpkeepMe may start a program:
//! `platform/src/process_family.rs`. Only one may ask it to:
//! `apps/src/uninstall/real.rs`. And only the run's `End` button
//! may end one. This reads the production source of every crate
//! and fails on anything else.

use std::path::{Path, PathBuf};

/// Every way to start a program, from the standard library,
/// Win32, the shell, WMI and COM.
const STARTS: &[&str] = &[
    "Command::new",
    "process::Command",
    "CreateProcess",
    "ShellExecute",
    "WinExec",
    "Win32_Process",
    "IShellDispatch",
];

const ENDS: &[&str] = &["TerminateProcess", "TerminateJobObject", "taskkill"];

fn sources(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(folder).expect("read a source folder") {
        let path = entry.expect("read an entry").path();
        let name = path.file_name().and_then(|name| name.to_str());
        let name = name.expect("a text name");
        if path.is_dir() {
            sources(&path, found);
        } else if name.ends_with(".rs") && !name.ends_with("_tests.rs") && name != "test_support.rs"
        {
            found.push(path);
        }
    }
}

/// The files, from `crates` down, whose code outside comments
/// holds one of `words`.
fn files_with(words: &[&str]) -> Vec<String> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("the crates folder");
    let mut all = Vec::new();
    sources(crates, &mut all);
    assert!(all.len() > 60, "the search looks in the right place");
    let mut with: Vec<String> = all
        .iter()
        .filter(|path| {
            let text = std::fs::read_to_string(path).expect("read a source file");
            text.lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .any(|line| words.iter().any(|word| line.contains(word)))
        })
        .map(|path| {
            let path = path.strip_prefix(crates).expect("inside crates");
            path.to_string_lossy().replace('\\', "/")
        })
        .collect();
    with.sort();
    with
}

#[test]
fn only_one_file_starts_or_ends_a_program() {
    let only = ["platform/src/process_family.rs"];
    assert_eq!(files_with(STARTS), only);
    assert_eq!(files_with(ENDS), only);
}

#[test]
fn only_the_uninstall_runner_asks_for_a_program_to_be_started() {
    assert_eq!(
        files_with(&["start_family"]),
        [
            "apps/src/uninstall/real.rs",
            "platform/src/lib.rs",
            "platform/src/process_family.rs",
        ]
    );
}

#[test]
fn only_one_file_removes_a_store_package() {
    assert_eq!(
        files_with(&["RemovePackage", "DeprovisionPackage", "Remove-Appx"])
            .into_iter()
            // The name of a choice, not a call.
            .filter(|file| !file.starts_with("apps/src/uninstall/"))
            .collect::<Vec<_>>(),
        ["platform/src/store_removal.rs"]
    );
    assert_eq!(
        files_with(&["start_store_removal"]),
        [
            "apps/src/uninstall/real.rs",
            "platform/src/lib.rs",
            "platform/src/store_removal.rs",
        ]
    );
}
