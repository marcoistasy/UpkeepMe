//! Read-only Scoop discovery from the files Scoop
//! itself writes: the `apps\<name>\current\` folders.
//!
//! Behaviour port of `ScoopFactory` in
//! `ref/bcu/source/UninstallTools/Factory/ScoopFactory.cs`
//! (BCU, Apache-2.0): the user root from `SCOOP` or
//! `<profile>\scoop`, the global root from
//! `SCOOP_GLOBAL` or `ProgramData\scoop`, a shim
//! (`scoop.cmd` / `scoop.ps1` in `PATH`) moving the
//! user root, and `config.json` overrides from
//! `<root>\config.json` then
//! `<profile>\.config\scoop\config.json` (`root_path`,
//! `global_path`, environment-expanded). BCU runs
//! PowerShell to run `scoop export` and reads
//! `manifest.json` / `install.json` per app; this reads
//! the same folders without starting a program, taking
//! the version and homepage from `manifest.json` and
//! listing an app whose manifest is missing or damaged
//! (with a problem) instead of dropping it.
//!
//! Scoop is installed when `<user root>\shims\scoop.ps1`
//! exists. Without it the result is empty with no
//! problem, as BCU's `GetScoopInfo` returns false.
//! Nothing here starts Scoop, PowerShell or any other
//! program, and nothing is written.

use crate::error::PlatformError;
use crate::json::{JsonValue, parse_json};
use std::path::{Path, PathBuf};

/// One Scoop app, as read from its `current` folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoopAppRecord {
    pub name: String,
    pub version: Option<String>,
    pub global: bool,
    pub homepage: Option<String>,
    pub install_dir: Option<String>,
}

/// What a Scoop enumeration found. `installed` is false
/// when no `shims\scoop.ps1` exists: then `apps` is
/// empty and `problems` is empty, not a failure.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScoopEnumeration {
    pub installed: bool,
    pub user_root: Option<String>,
    pub global_root: Option<String>,
    pub apps: Vec<ScoopAppRecord>,
    pub problems: Vec<PlatformError>,
}

/// Enumerate Scoop from the real environment.
pub fn enumerate_scoop() -> ScoopEnumeration {
    let env_value = |name: &str| std::env::var(name).ok();
    let path_entries = std::env::var("PATH")
        .map(|path| {
            std::env::split_paths(&path)
                .map(|entry| entry.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    enumerate_scoop_from(
        &std::env::var("USERPROFILE").unwrap_or_default(),
        std::env::var("ProgramData").ok().as_deref(),
        std::env::var("SCOOP").ok().as_deref(),
        std::env::var("SCOOP_GLOBAL").ok().as_deref(),
        &path_entries,
        &env_value,
    )
}

/// Enumerate Scoop from supplied roots and environment
/// values, so tests never touch the real process
/// environment. `expand` resolves `%NAME%` references
/// in `config.json` paths.
pub fn enumerate_scoop_from(
    user_profile: &str,
    program_data: Option<&str>,
    scoop_env: Option<&str>,
    scoop_global_env: Option<&str>,
    path_entries: &[String],
    expand: &dyn Fn(&str) -> Option<String>,
) -> ScoopEnumeration {
    let mut user_root = non_blank(scoop_env).unwrap_or_else(|| join_str(user_profile, "scoop"));
    let mut global_root: Option<String> = non_blank(scoop_global_env).or_else(|| {
        program_data.and_then(|data| non_blank(Some(data)).map(|data| join_str(&data, "scoop")))
    });
    if let Some(root) = root_from_shim(path_entries) {
        user_root = root;
    }
    let mut problems: Vec<PlatformError> = Vec::new();
    if let Some((root_path, global_path)) =
        config_overrides(&user_root, user_profile, expand, &mut problems)
    {
        if let Some(root_path) = root_path {
            user_root = root_path;
        }
        if let Some(global_path) = global_path {
            global_root = Some(global_path);
        }
    }
    let script = Path::new(&user_root).join(r"shims\scoop.ps1");
    if !script.is_file() {
        // Not installed: BCU's GetScoopInfo returns false
        // and any config problem found above is not
        // reported for a source that is not there.
        return ScoopEnumeration::default();
    }
    let mut apps = Vec::new();
    let mut seen_roots: Vec<String> = Vec::new();
    for (root, global) in [
        (Some(user_root.clone()), false),
        (global_root.clone(), true),
    ] {
        let Some(root) = root else { continue };
        let key = root.to_lowercase();
        if seen_roots.contains(&key) {
            continue;
        }
        seen_roots.push(key);
        apps.extend(read_root_apps(&root, global, &mut problems));
    }
    apps.sort_by_key(|app| app.name.to_lowercase());
    ScoopEnumeration {
        installed: true,
        user_root: Some(user_root),
        global_root,
        apps,
        problems,
    }
}

fn non_blank(value: Option<&str>) -> Option<String> {
    value
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn join_str(base: &str, part: &str) -> String {
    Path::new(base).join(part).to_string_lossy().into_owned()
}

/// The Scoop root implied by a `scoop.cmd` / `scoop.ps1`
/// in `PATH`: the parent of its `shims` folder, when
/// that folder holds `scoop.ps1`. Port of BCU's
/// `TrySetScoopRootFromShim`, without starting anything.
fn root_from_shim(path_entries: &[String]) -> Option<String> {
    for executable in ["scoop.cmd", "scoop.ps1"] {
        // A missing `scoop.cmd` must not stop the search:
        // `scoop.ps1` is tried next.
        let Some(found) = path_entries.iter().find_map(|entry| {
            let candidate = Path::new(entry).join(executable);
            candidate.is_file().then_some(candidate)
        }) else {
            continue;
        };
        let Some(shims) = found.parent() else {
            continue;
        };
        let Some(root) = shims.parent() else {
            continue;
        };
        let script = if executable.eq_ignore_ascii_case("scoop.ps1") {
            found.to_path_buf()
        } else {
            shims.join("scoop.ps1")
        };
        if script.is_file() {
            return Some(root.to_string_lossy().into_owned());
        }
    }
    None
}

/// The first parseable `config.json` that exists, in BCU's
/// order (`<user root>\config.json`, then
/// `<profile>\.config\scoop\config.json`), returning its
/// expanded `root_path` and `global_path`. A file that
/// exists but cannot be read or parsed is a problem and
/// the next candidate is tried, as BCU falls through.
fn config_overrides(
    user_root: &str,
    user_profile: &str,
    expand: &dyn Fn(&str) -> Option<String>,
    problems: &mut Vec<PlatformError>,
) -> Option<(Option<String>, Option<String>)> {
    let candidates = [
        Path::new(user_root).join("config.json"),
        Path::new(user_profile).join(r".config\scoop\config.json"),
    ];
    let mut tried: Vec<String> = Vec::new();
    for candidate in candidates {
        let key = candidate.to_string_lossy().to_lowercase();
        if tried.contains(&key) {
            continue;
        }
        tried.push(key);
        if !candidate.is_file() {
            continue;
        }
        let target = candidate.to_string_lossy().into_owned();
        let text = match std::fs::read_to_string(&candidate) {
            Ok(text) => text,
            Err(_) => {
                problems.push(PlatformError::new("read Scoop config", target));
                continue;
            }
        };
        let parsed = match parse_json(&text) {
            Ok(parsed) => parsed,
            Err(reason) => {
                problems.push(PlatformError::new(
                    "read Scoop config",
                    format!("{target} ({reason})"),
                ));
                continue;
            }
        };
        let root_path = parsed
            .get("root_path")
            .and_then(JsonValue::as_str)
            .map(|value| expand_env_with(value, expand))
            .and_then(|value| non_blank(Some(&value)));
        let global_path = parsed
            .get("global_path")
            .and_then(JsonValue::as_str)
            .map(|value| expand_env_with(value, expand))
            .and_then(|value| non_blank(Some(&value)));
        return Some((root_path, global_path));
    }
    None
}

pub(crate) fn expand_env_with(text: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let Some(end) = rest[start + 1..].find('%') else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..start]);
        let name = &rest[start + 1..start + 1 + end];
        match lookup(name) {
            Some(value) => out.push_str(&value),
            // Only the `%NAME%` itself is kept as
            // written; the prefix before it was
            // already pushed above.
            None => out.push_str(&rest[start..start + 1 + end + 1]),
        }
        rest = &rest[start + 1 + end + 1..];
    }
    out.push_str(rest);
    out
}

fn read_root_apps(
    root: &str,
    global: bool,
    problems: &mut Vec<PlatformError>,
) -> Vec<ScoopAppRecord> {
    let apps_dir = Path::new(root).join("apps");
    if !apps_dir.is_dir() {
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(&apps_dir) else {
        problems.push(PlatformError::new(
            "read Scoop apps",
            apps_dir.to_string_lossy().into_owned(),
        ));
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = Vec::new();
    for entry in entries.flatten() {
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        // `DirEntry::metadata` follows links; a link to a
        // folder is still a folder on disk, but Scoop
        // app folders are real directories, so skip
        // entries whose own type is a link.
        if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
            continue;
        }
        if metadata.is_dir() {
            dirs.push(entry.path());
        }
    }
    dirs.sort();
    dirs.into_iter()
        .filter_map(|dir| {
            let name = dir.file_name()?.to_str()?.to_owned();
            // `scoop export` does not list Scoop itself
            // as an app; Scoop has its own entry.
            if name.eq_ignore_ascii_case("scoop") {
                return None;
            }
            let manifest = dir.join("current").join("manifest.json");
            let mut version = None;
            let mut homepage = None;
            if manifest.is_file() {
                match std::fs::read_to_string(&manifest) {
                    Ok(text) => match parse_json(&text) {
                        Ok(parsed) => {
                            version = parsed
                                .get("version")
                                .and_then(JsonValue::as_str)
                                .map(str::to_owned);
                            homepage = parsed
                                .get("homepage")
                                .and_then(JsonValue::as_str)
                                .map(str::to_owned);
                        }
                        Err(reason) => problems.push(PlatformError::new(
                            "read Scoop manifest",
                            format!("{} ({reason})", manifest.to_string_lossy()),
                        )),
                    },
                    Err(_) => problems.push(PlatformError::new(
                        "read Scoop manifest",
                        manifest.to_string_lossy().into_owned(),
                    )),
                }
            }
            Some(ScoopAppRecord {
                name,
                version,
                global,
                homepage,
                install_dir: Some(dir.to_string_lossy().into_owned()),
            })
        })
        .collect()
}
