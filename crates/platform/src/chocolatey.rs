//! Read-only Chocolatey discovery from `.nuspec`
//! files in Chocolatey's `lib` folder.
//!
//! Behaviour port of `ChocolateyFactory` in
//! `ref/bcu/source/UninstallTools/Factory/ChocolateyFactory.cs`
//! (BCU, Apache-2.0): `choco.exe` is located, the
//! package list is read, and each package becomes an
//! entry with the `Choco <id>` rating id and the
//! `choco uninstall <id> -y -r` command, with the
//! Chocolatey install itself listed with the folder
//! above a trailing `bin`. BCU runs `choco` three
//! times (`--version`, then `list --detail`) and
//! parses its console output; this reads the
//! `.nuspec` files the packages leave behind instead,
//! never starting `choco` or any other program.
//!
//! The executable is found in `PATH`, then in the
//! usual `ProgramData\chocolatey\bin` and
//! `ProgramData\chocolatey` locations. No executable
//! means not installed: an empty result with no
//! problem. An executable with no `lib` folder, or a
//! damaged `.nuspec`, is a problem while the packages
//! that did read still list. Duplicate package ids
//! keep the higher version.

use crate::error::PlatformError;
use std::path::{Path, PathBuf};

/// One Chocolatey package, as read from its `.nuspec`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChocolateyAppRecord {
    pub id: String,
    pub title: Option<String>,
    pub version: Option<String>,
    pub authors: Option<String>,
    pub summary: Option<String>,
    pub description: Option<String>,
    pub project_url: Option<String>,
    /// The install root, for Chocolatey itself only.
    pub install_dir: Option<String>,
    pub is_itself: bool,
}

/// What a Chocolatey enumeration found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChocolateyEnumeration {
    pub installed: bool,
    pub executable: Option<String>,
    pub apps: Vec<ChocolateyAppRecord>,
    pub problems: Vec<PlatformError>,
}

/// Enumerate Chocolatey from the real environment.
pub fn enumerate_chocolatey() -> ChocolateyEnumeration {
    let path_entries = std::env::var("PATH")
        .map(|path| {
            std::env::split_paths(&path)
                .map(|entry| entry.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    enumerate_chocolatey_from(
        None,
        std::env::var("ProgramData").ok().as_deref(),
        std::env::var("LOCALAPPDATA").ok().as_deref(),
        &path_entries,
    )
}

/// Enumerate Chocolatey from supplied locations, so
/// tests never touch the real process environment.
/// `explicit_executable` overrides the search.
pub fn enumerate_chocolatey_from(
    explicit_executable: Option<&str>,
    program_data: Option<&str>,
    local_appdata: Option<&str>,
    path_entries: &[String],
) -> ChocolateyEnumeration {
    let Some(executable) = explicit_executable
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
        .or_else(|| find_executable(program_data, local_appdata, path_entries))
    else {
        return ChocolateyEnumeration::default();
    };
    let Some(install_root) = install_root_of(&executable) else {
        return ChocolateyEnumeration {
            installed: true,
            executable: Some(executable.clone()),
            apps: Vec::new(),
            problems: vec![PlatformError::new(
                "read Chocolatey install folder",
                executable,
            )],
        };
    };
    let mut problems: Vec<PlatformError> = Vec::new();
    let mut apps = vec![ChocolateyAppRecord {
        id: "chocolatey".to_owned(),
        title: Some("Chocolatey".to_owned()),
        version: None,
        authors: None,
        summary: None,
        description: None,
        project_url: None,
        install_dir: Some(install_root.to_string_lossy().into_owned()),
        is_itself: true,
    }];
    let lib_dir = install_root.join("lib");
    if !lib_dir.is_dir() {
        problems.push(PlatformError::new(
            "read Chocolatey packages",
            lib_dir.to_string_lossy().into_owned(),
        ));
    } else {
        for record in read_lib_packages(&lib_dir, &mut problems) {
            upsert_package(&mut apps, record);
        }
    }
    apps.sort_by_key(|app| app.id.to_lowercase());
    ChocolateyEnumeration {
        installed: true,
        executable: Some(executable),
        apps,
        problems,
    }
}

fn find_executable(
    program_data: Option<&str>,
    local_appdata: Option<&str>,
    path_entries: &[String],
) -> Option<String> {
    for entry in path_entries {
        let candidate = Path::new(entry).join("choco.exe");
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().into_owned());
        }
    }
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(program_data) = program_data {
        candidates.push(Path::new(program_data).join(r"chocolatey\bin\choco.exe"));
        candidates.push(Path::new(program_data).join(r"chocolatey\choco.exe"));
    }
    if let Some(local_appdata) = local_appdata {
        candidates.push(Path::new(local_appdata).join(r"Programs\Chocolatey\bin\choco.exe"));
    }
    candidates
        .into_iter()
        .find(|candidate| candidate.is_file())
        .map(|candidate| candidate.to_string_lossy().into_owned())
}

/// The install root above `choco.exe`: the parent of
/// the `bin` folder when `choco.exe` sits in one, else
/// `choco.exe`'s own folder. Port of BCU's
/// `GetChocoInstallLocation`.
fn install_root_of(executable: &str) -> Option<PathBuf> {
    let dir = Path::new(executable).parent()?;
    if dir
        .file_name()
        .is_some_and(|name| name.eq_ignore_ascii_case("bin"))
    {
        dir.parent().map(Path::to_path_buf)
    } else {
        Some(dir.to_path_buf())
    }
}

fn upsert_package(apps: &mut Vec<ChocolateyAppRecord>, record: ChocolateyAppRecord) {
    if let Some(existing) = apps
        .iter_mut()
        .find(|app| app.id.eq_ignore_ascii_case(&record.id))
    {
        if existing.is_itself {
            // `lib\chocolatey\chocolatey.nuspec` is
            // Chocolatey itself, not a second package:
            // merge it into the main entry, keeping its
            // version and install root.
            if version_is_higher(record.version.as_deref(), existing.version.as_deref()) {
                let install_dir = record.install_dir.clone().or(existing.install_dir.clone());
                *existing = record;
                existing.is_itself = true;
                existing.install_dir = install_dir;
            }
        } else if version_is_higher(record.version.as_deref(), existing.version.as_deref()) {
            *existing = record;
        }
    } else {
        apps.push(record);
    }
}

/// Whether `candidate` is a higher version than
/// `current`: numeric components in order, then the
/// written spelling. A missing version never wins.
fn version_is_higher(candidate: Option<&str>, current: Option<&str>) -> bool {
    let Some(candidate) = candidate else {
        return false;
    };
    let Some(current) = current else {
        return true;
    };
    fn parts(version: &str) -> Vec<u64> {
        version
            .split(['.', '-'])
            .map(|part| part.parse::<u64>().unwrap_or(0))
            .collect()
    }
    let candidate_parts = parts(candidate);
    let current_parts = parts(current);
    for index in 0..candidate_parts.len().max(current_parts.len()) {
        let candidate_part = candidate_parts.get(index).copied().unwrap_or(0);
        let current_part = current_parts.get(index).copied().unwrap_or(0);
        if candidate_part != current_part {
            return candidate_part > current_part;
        }
    }
    candidate > current
}

/// Every `.nuspec` under `lib_dir`, up to two levels
/// below it, one record each. A file that cannot be
/// read or has no package `id` is a problem; the rest
/// still list. Links are never followed.
fn read_lib_packages(
    lib_dir: &Path,
    problems: &mut Vec<PlatformError>,
) -> Vec<ChocolateyAppRecord> {
    let mut files: Vec<PathBuf> = Vec::new();
    let mut stack: Vec<(PathBuf, usize)> = vec![(lib_dir.to_path_buf(), 0)];
    while let Some((dir, depth)) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            problems.push(PlatformError::new(
                "read Chocolatey packages",
                dir.to_string_lossy().into_owned(),
            ));
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() {
                if depth < 2 {
                    stack.push((path, depth + 1));
                }
            } else if kind.is_file()
                && path
                    .extension()
                    .is_some_and(|extension| extension.eq_ignore_ascii_case("nuspec"))
            {
                files.push(path);
            }
        }
    }
    files.sort();
    let mut records = Vec::new();
    for file in files {
        let target = file.to_string_lossy().into_owned();
        let Ok(text) = std::fs::read_to_string(&file) else {
            problems.push(PlatformError::new("read Chocolatey package", target));
            continue;
        };
        match parse_nuspec(&text) {
            Some(record) => records.push(record),
            None => problems.push(PlatformError::new(
                "read Chocolatey package",
                format!("{target} (no package id)"),
            )),
        }
    }
    records
}

/// The `<metadata>` fields of a `.nuspec` text, by
/// local name. `None` when there is no `<metadata>`
/// section or no non-empty `<id>`.
pub fn parse_nuspec(text: &str) -> Option<ChocolateyAppRecord> {
    let inner = metadata_inner(text)?;
    let id = child_text(inner, "id")?;
    Some(ChocolateyAppRecord {
        id,
        title: child_text(inner, "title"),
        version: child_text(inner, "version"),
        authors: child_text(inner, "authors"),
        summary: child_text(inner, "summary"),
        description: child_text(inner, "description"),
        project_url: child_text(inner, "projectUrl"),
        install_dir: None,
        is_itself: false,
    })
}

fn metadata_inner(text: &str) -> Option<&str> {
    let mut rest = text;
    while let Some(tag) = next_tag(rest) {
        if tag.name == "metadata" && !tag.closing && !tag.self_closing {
            let after = &rest[tag.end..];
            let close = find_close_tag(after, "metadata")?;
            return Some(&after[..close.0]);
        }
        rest = &rest[tag.end..];
    }
    None
}

fn child_text(inner: &str, name: &str) -> Option<String> {
    let mut rest = inner;
    while let Some(tag) = next_tag(rest) {
        if tag.name == name && !tag.closing {
            if tag.self_closing {
                return None;
            }
            let after = &rest[tag.end..];
            let close = find_close_tag(after, name)?;
            let value = decode_entities(after[..close.0].trim());
            return (!value.is_empty()).then_some(value);
        }
        rest = &rest[tag.end..];
    }
    None
}

struct Tag {
    name: String,
    closing: bool,
    self_closing: bool,
    /// Byte offset of the `<`, from the start of the
    /// text `next_tag` was given.
    start: usize,
    /// Byte offset just past the `>`.
    end: usize,
}

fn next_tag(text: &str) -> Option<Tag> {
    let mut pos = 0;
    loop {
        let open = pos + text[pos..].find('<')?;
        if text[open..].starts_with("<!--") {
            let close = open + text[open..].find("-->")? + 3;
            pos = close;
            continue;
        }
        if text[open..].starts_with("<?") || text[open..].starts_with("<!") {
            let close = open + text[open..].find('>')? + 1;
            pos = close;
            continue;
        }
        let close = open + text[open..].find('>')?;
        let inside = text[open + 1..close].trim();
        let closing = inside.starts_with('/');
        let body = inside.strip_prefix('/').unwrap_or(inside).trim();
        let self_closing = body.ends_with('/');
        let name = body
            .split([' ', '/', '\t', '\r', '\n'])
            .next()
            .unwrap_or("")
            .trim_start_matches('/')
            .rsplit(':')
            .next()
            .unwrap_or("")
            .trim_end_matches('/')
            .to_owned();
        if name.is_empty() {
            pos = close + 1;
            continue;
        }
        return Some(Tag {
            name,
            closing,
            self_closing,
            start: open,
            end: close + 1,
        });
    }
}

fn find_close_tag(text: &str, name: &str) -> Option<(usize, usize)> {
    let mut rest = text;
    let mut offset = 0;
    while let Some(tag) = next_tag(rest) {
        if tag.closing && tag.name == name {
            return Some((offset + tag.start, offset + tag.end));
        }
        offset += tag.end;
        rest = &rest[tag.end..];
    }
    None
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let Some(semi) = after.find(';') else {
            out.push('&');
            out.push_str(after);
            return out;
        };
        let entity = &after[..semi];
        let decoded = match entity {
            "amp" => Some("&".to_owned()),
            "lt" => Some("<".to_owned()),
            "gt" => Some(">".to_owned()),
            "quot" => Some("\"".to_owned()),
            "apos" => Some("'".to_owned()),
            _ => entity.strip_prefix('#').and_then(|digits| {
                let value = if let Some(hex) = digits.strip_prefix('x') {
                    u32::from_str_radix(hex, 16).ok()
                } else {
                    digits.parse::<u32>().ok()
                };
                value.and_then(char::from_u32).map(|c| c.to_string())
            }),
        };
        match decoded {
            Some(value) => out.push_str(&value),
            None => {
                out.push('&');
                out.push_str(entity);
                out.push(';');
            }
        }
        rest = &after[semi + 1..];
    }
    out.push_str(rest);
    out
}
