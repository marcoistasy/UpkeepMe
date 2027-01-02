//! Rule 1: only `safety` may delete, recycle or delete a
//! registry item, through the `platform` primitives. This
//! test reads the other crates' production source and fails
//! if any of it calls a deletion or recycle API directly.
//! Test files (`*_tests.rs`, `*_test.rs`, `tests/`) are
//! excluded: they build fixtures in folders they created.
//! `platform` is scanned separately, confining its deletion
//! code to the primitive files built in step 2a and step 5o;
//! the `safety` door itself is allowed only the platform
//! primitives it rechecks through.

use std::borrow::Cow;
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
    "::rename",
    "rename(",
    "File::delete",
    "Directory::Delete",
    "SHFileOperation",
    "RecycleItem",
    "FileDisposition",
    "delete_entry(",
    "platform::delete_entry",
    "platform::delete_registry_value",
    "platform::delete_registry_subkey",
    "platform::recycle",
    "::recycle(",
    "Remove-Item",
    "RegDeleteValue",
    "RegDeleteKeyEx",
    "RegDeleteTree",
    "RegDelete",
    "RegSetValue",
    "RegCreateKey",
    "RegDeleteKey",
    // Overwriting writes and other file-mutating calls. The only
    // production use is the operation log in `op_log_write.rs`,
    // which the Safety scan exempts file-by-file below.
    "File::create",
    "fs::write(",
    "OpenOptions",
    "write_all(",
    "fs::copy(",
    "hard_link(",
    "set_permissions",
    "create_dir_all",
    // Test fixtures make and remove junctions with `mklink` /
    // `rmdir`; production code may not spawn them.
    "mklink",
    "\"rmdir\"",
    // Raw Win32 deletion entry points: no crate may call these
    // except through the `platform` primitives, which the
    // platform scan confines to its primitive files.
    "DeleteFile",
    "RemoveDirectory",
    "MoveFileEx",
    "MoveFile",
    "SetFileInformationByHandle",
    "SHDeleteKey",
];

/// The safety production files allowed to create, overwrite
/// or swap a file, and the write-side tokens each may use.
/// Every other safety production file must contain none.
///
/// - `op_log_write.rs` appends operation-log records with
///   `OpenOptions` (append, never truncate), creates the log's
///   parent directory after the safety check, and renames the
///   log to `.old` on rotation.
/// - `app_cache_file.rs` (step 3g) writes UpkeepMe's own
///   app-list cache. Both of its file names are fixed, and it
///   takes text, never a path.
/// - `export_file.rs` (step 3h) writes the one export the
///   user picked in the save dialog, to a temporary file
///   beside it and then swaps it in. It is the only writer
///   that takes a caller-chosen path, and it refuses links,
///   folders and network paths.
/// - `registry_backup.rs` (step 5n) creates the fixed
///   backups folder; the `.reg` file itself is written
///   through `write_export_file`.
const FILE_WRITERS: &[(&str, &[&str])] = &[
    ("op_log_write.rs", WRITER_TOKENS),
    ("app_cache_file.rs", WRITER_TOKENS),
    ("export_file.rs", WRITER_TOKENS),
    // Step 5n: creates the backups folder only; the file
    // itself goes through `write_export_file`.
    ("registry_backup.rs", &["create_dir_all"]),
];

const WRITER_TOKENS: &[&str] = &[
    "::rename",
    "rename(",
    "OpenOptions",
    "write_all(",
    "create_dir_all",
];

/// The `platform` files that implement the raw primitives. No
/// other `platform` production file may contain a deletion
/// call; `lib.rs` only re-exports the primitives.
///
/// `registry_test_fixture.rs` is exempted for a different
/// reason: it is compiled only with the `test-fixtures`
/// feature, which only `safety`'s dev-dependency enables,
/// and it creates and deletes only test keys under the
/// current user. No production caller uses it.
const PLATFORM_PRIMITIVES: &[&str] = &[
    "delete_entry.rs",
    "recycle.rs",
    "win32.rs",
    "registry_delete.rs",
    "registry_test_fixture.rs",
];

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

/// The forbidden token on `line`, if any. In Safety mode the
/// door's own `platform` primitives are stripped first, so
/// the door itself is not flagged for its own calls. A braced
/// `platform::{...}` import of a deletion primitive is a
/// violation in every mode except Safety's door calls: the
/// plain `platform::recycle` text would miss an import that
/// binds the primitive under a bare name.
fn violation_token(line: &str, mode: Mode) -> Option<&'static str> {
    let line = if mode == Mode::Safety {
        Cow::Owned(
            line.replace("platform::delete_entry", "")
                .replace("platform::delete_registry_value", "")
                .replace("platform::delete_registry_subkey", "")
                .replace("platform::recycle", ""),
        )
    } else {
        Cow::Borrowed(line)
    };
    for token in FORBIDDEN {
        if line.contains(token) {
            return Some(token);
        }
    }
    if line.contains("platform::{")
        && (line.contains("recycle")
            || line.contains("delete_entry")
            || line.contains("delete_registry"))
    {
        return Some("platform::{deletion-primitive}");
    }
    None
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
            if let Some(token) = violation_token(raw_line, mode) {
                let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if mode == Mode::Safety
                    && FILE_WRITERS
                        .iter()
                        .any(|(writer, tokens)| *writer == name && tokens.contains(&token))
                {
                    continue;
                }
                violations.push(format!(
                    "{}:{}: contains deletion call `{token}`: {}",
                    file.display(),
                    index + 1,
                    raw_line.trim()
                ));
            }
        }
    }
    (files, violations)
}

#[test]
fn rule_1_search_catches_win32_names_and_braced_platform_imports() {
    for token in [
        "DeleteFile",
        "RemoveDirectory",
        "MoveFile",
        "SetFileInformationByHandle",
        "SHDeleteKey",
    ] {
        assert!(
            FORBIDDEN.contains(&token),
            "rule 1 search must include {token}"
        );
        assert_eq!(
            violation_token(&format!("unsafe {{ {token}(handle) }}"), Mode::Strict),
            Some(token)
        );
    }
    assert_eq!(
        violation_token("use platform::{recycle, FileIdentity};", Mode::Strict),
        Some("platform::{deletion-primitive}")
    );
    assert_eq!(
        violation_token("use platform::{delete_entry};", Mode::Strict),
        Some("platform::{deletion-primitive}")
    );
    assert_eq!(
        violation_token("use platform::{delete_registry_value};", Mode::Strict),
        Some("platform::{deletion-primitive}")
    );
    assert_eq!(
        violation_token("use platform::{FileIdentity, PathSnapshot};", Mode::Strict),
        None
    );
    // Write-side and registry-write tokens are caught too.
    for (line, token) in [
        ("std::fs::rename(path, &old)", "::rename"),
        ("std::fs::write(path, bytes)", "fs::write("),
        ("File::create(path)", "File::create"),
        ("OpenOptions::new().create(true)", "OpenOptions"),
        ("std::fs::copy(a, b)", "fs::copy("),
        ("RegDeleteValueW(key, name)", "RegDeleteValue"),
        ("RegDeleteKeyExW(parent, leaf)", "RegDeleteKeyEx"),
        ("RegDeleteTreeW(hive, sub)", "RegDeleteTree"),
        ("RegSetValueW(key, name)", "RegSetValue"),
        ("RegCreateKeyExW(key, sub)", "RegCreateKey"),
        ("MoveFileExW(a, b)", "MoveFileEx"),
        ("std::fs::set_permissions(p, perms)", "set_permissions"),
        (r#"Command::new("cmd").args(["/c", "mklink"])"#, "mklink"),
    ] {
        assert_eq!(
            violation_token(line, Mode::Strict),
            Some(token),
            "line {line:?} must be caught as {token:?}"
        );
    }
    // The door's own qualified calls are allowed in Safety mode.
    assert_eq!(
        violation_token("platform::delete_entry(&path, leaf)?;", Mode::Safety),
        None
    );
    assert_eq!(
        violation_token("platform::recycle(&path, &snap)?;", Mode::Safety),
        None
    );
    assert_eq!(
        violation_token("platform::recycle(&path, &snap)?;", Mode::Strict),
        Some("platform::recycle")
    );
    assert_eq!(
        violation_token(
            "platform::delete_registry_value(&address, Some(\"Name\"))?;",
            Mode::Safety,
        ),
        None
    );
    assert_eq!(
        violation_token(
            "platform::delete_registry_subkey(&parent, &leaf)?;",
            Mode::Safety,
        ),
        None
    );
    assert_eq!(
        violation_token(
            "platform::delete_registry_value(&address, Some(\"Name\"))?;",
            Mode::Strict,
        ),
        Some("platform::delete_registry_value")
    );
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
        files
            .iter()
            .any(|file| file.file_name().is_some_and(|n| n == "registry_removal.rs")),
        "rule 1 scan of safety did not include registry_removal.rs"
    );
    assert!(
        violations.is_empty(),
        "deletion calls in safety outside the platform primitives:\n{}",
        violations.join("\n")
    );
}

#[test]
fn registry_deletion_stays_in_the_platform_primitive_and_the_safety_door() {
    // The registry primitives are forbidden everywhere
    // except the one platform file and the safety door,
    // which the scan above proves by name.
    for token in [
        "RegDeleteValue",
        "RegDeleteKeyEx",
        "RegDeleteTree",
        "platform::delete_registry_value",
        "platform::delete_registry_subkey",
    ] {
        assert!(
            FORBIDDEN.contains(&token),
            "rule 1 search must include {token}"
        );
    }
    let (files, violations) = scan(
        &workspace_root().join("crates").join("platform"),
        Mode::Platform,
    );
    assert!(
        files
            .iter()
            .any(|file| { file.file_name().is_some_and(|n| n == "registry_delete.rs") }),
        "rule 1 scan of platform did not include registry_delete.rs"
    );
    assert!(
        violations.is_empty(),
        "registry deletion calls in platform outside registry_delete.rs:\n{}",
        violations.join("\n")
    );
    // No other crate may name a registry deletion API.
    for name in ["upkeepme-core", "apps", "care", "helper", "app"] {
        let (files, violations) = scan(&workspace_root().join("crates").join(name), Mode::Strict);
        assert!(
            !files.is_empty(),
            "rule 1 scan of {name} found no production files"
        );
        assert!(
            violations.is_empty(),
            "registry deletion calls in {name}:\n{}",
            violations.join("\n")
        );
    }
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

#[test]
fn only_three_safety_files_swap_a_file_and_the_cache_takes_no_path() {
    let mut files = Vec::new();
    collect_rs(&workspace_root().join("crates/safety/src"), &mut files);
    let mut swapping: Vec<String> = files
        .iter()
        .filter(|file| {
            std::fs::read_to_string(file).is_ok_and(|text| text.contains("std::fs::rename("))
        })
        .filter_map(|file| Some(file.file_name()?.to_str()?.to_owned()))
        .collect();
    swapping.sort();
    assert_eq!(
        swapping,
        ["app_cache_file.rs", "export_file.rs", "op_log_write.rs"]
    );
    let cache =
        std::fs::read_to_string(workspace_root().join("crates/safety/src/app_cache_file.rs"))
            .expect("read the cache writer");
    assert_eq!(cache.matches("std::fs::rename(").count(), 1);
    assert_eq!(cache.matches("OpenOptions::new()").count(), 1);
    assert!(
        cache.contains("pub fn write(&self, text: &str)"),
        "the cache writer must take text only, never a path"
    );
    // The export writer is the only one that takes a
    // caller-chosen path, and it refuses network paths.
    let export = std::fs::read_to_string(workspace_root().join("crates/safety/src/export_file.rs"))
        .expect("read the export writer");
    assert_eq!(export.matches("std::fs::rename(").count(), 1);
    // One opens the temporary file. The other only asks whether
    // the target can be replaced, and never creates or empties it.
    assert_eq!(export.matches("OpenOptions::new()").count(), 2);
    assert_eq!(export.matches(".truncate(true)").count(), 1);
    assert!(export.contains("OpenOptions::new().write(true).open(&target)"));
    assert!(
        export.contains("pub fn write_export_file(path: &Path, bytes: &[u8])"),
        "the export writer takes the picked path and the bytes"
    );
    assert!(
        export.contains("network export path"),
        "the export writer refuses network paths"
    );
    assert!(
        FILE_WRITERS
            .iter()
            .any(|(writer, _)| *writer == "export_file.rs"),
        "the export writer is registered as a file writer"
    );
}
