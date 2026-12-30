//! Rule 1: only `safety` may delete or recycle, through the
//! `platform` primitives. This test reads the other crates'
//! production source and fails if any of it calls a deletion or
//! recycle API directly. Test files (`*_tests.rs`, `*_test.rs`,
//! `tests/`) are excluded: they build fixtures in folders they
//! created. `platform` is scanned separately, confining its
//! deletion code to the three primitive files built in step 2a;
//! the `safety` door itself is allowed only the two platform
//! primitives it rechecks through.

use std::path::{Path, PathBuf};

/// Call shapes that delete or recycle, in any crate. Bare words
/// such as `recycle` are not included: they appear in ordinary
/// names. Every entry here is a call or an API import that a
/// caller would not need without deleting something.
const FORBIDDEN: &[&str] = &[
    "::remove_file",
    "::remove_dir",
    "::remove_dir_all",
    "remove_file(",
    "remove_dir(",
    "remove_dir_all(",
    "File::delete",
    "Directory::Delete",
    "SHFileOperation",
    "RecycleItem",
    "FileDisposition",
    "delete_entry(",
    "platform::delete_entry",
    "platform::recycle",
    "::recycle(",
    "Remove-Item",
    "RegDelete",
];

/// The `platform` files that implement the raw primitives. No
/// other `platform` production file may contain a deletion
/// call; `lib.rs` only re-exports the primitives.
const PLATFORM_PRIMITIVES: &[&str] = &["delete_entry.rs", "recycle.rs", "win32.rs"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Every forbidden token is a violation.
    Strict,
    /// `platform` primitive calls are the door's own; the rest
    /// of the forbidden list is a violation.
    Safety,
    /// Only the primitive files may contain forbidden tokens.
    Platform,
}

fn workspace_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root is two levels above crates/safety")
        .to_path_buf()
}

/// Production `.rs` files under `dir`, test files excluded.
fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.is_dir() {
            if name != "target" {
                collect_rs(&path, out);
            }
        } else if path.extension().is_some_and(|ext| ext == "rs")
            && !name.ends_with("_tests.rs")
            && !name.ends_with("_test.rs")
            && name != "tests.rs"
            && name != "test_support.rs"
        // test-only helper, cfg(test)
        {
            out.push(path);
        }
    }
}

/// Violations found in `crate_dir`, plus the files scanned, so a
/// test can prove the scan was not empty.
fn scan(crate_dir: &Path, mode: Mode) -> (Vec<PathBuf>, Vec<String>) {
    let mut files = Vec::new();
    collect_rs(crate_dir, &mut files);
    let mut violations = Vec::new();
    for file in &files {
        if mode == Mode::Platform
            && PLATFORM_PRIMITIVES
                .contains(&file.file_name().and_then(|n| n.to_str()).unwrap_or(""))
        {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap_or_else(|err| {
            panic!("rule 1 scan must be able to read {}: {err}", file.display())
        });
        for (index, raw_line) in text.lines().enumerate() {
            let line = if mode == Mode::Safety {
                raw_line
                    .replace("platform::delete_entry", "")
                    .replace("platform::recycle", "")
            } else {
                raw_line.to_owned()
            };
            for token in FORBIDDEN {
                if line.contains(token) {
                    violations.push(format!(
                        "{}:{}: contains deletion call `{token}`: {}",
                        file.display(),
                        index + 1,
                        line.trim()
                    ));
                }
            }
        }
    }
    (files, violations)
}

#[test]
fn only_safety_may_delete_or_recycle_in_the_other_crates() {
    for name in ["upkeepme-core", "apps", "care", "helper", "app"] {
        let (files, violations) = scan(&workspace_root().join("crates").join(name), Mode::Strict);
        assert!(
            !files.is_empty(),
            "rule 1 scan of {name} found no production files"
        );
        assert!(
            violations.is_empty(),
            "deletion calls in {name}:\n{}",
            violations.join("\n")
        );
    }
}

#[test]
fn safety_uses_only_platform_primitives_for_deletion() {
    let (files, violations) = scan(
        &workspace_root().join("crates").join("safety"),
        Mode::Safety,
    );
    assert!(
        files
            .iter()
            .any(|file| file.file_name().is_some_and(|n| n == "removal.rs")),
        "rule 1 scan of safety did not include removal.rs"
    );
    assert!(
        violations.is_empty(),
        "deletion calls in safety outside the platform primitives:\n{}",
        violations.join("\n")
    );
}

#[test]
fn platform_deletion_code_stays_inside_its_primitives() {
    let (files, violations) = scan(
        &workspace_root().join("crates").join("platform"),
        Mode::Platform,
    );
    for primitive in PLATFORM_PRIMITIVES {
        assert!(
            files.iter().any(|file| {
                file.file_name()
                    .is_some_and(|n| n.to_str() == Some(primitive))
            }),
            "rule 1 scan of platform did not include {primitive}"
        );
    }
    assert!(
        violations.is_empty(),
        "deletion calls in platform outside the primitives:\n{}",
        violations.join("\n")
    );
}
