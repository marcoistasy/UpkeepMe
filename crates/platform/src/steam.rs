//! Read-only Steam discovery: the install folder from
//! the registry, every library from `libraryfolders.vdf`,
//! and each game from its `appmanifest_*.acf`.
//!
//! Behaviour port of `SteamInstallation` and
//! `SteamApplicationInfo` in `ref/bcu/source/SteamHelper/`
//! and of `SteamFactory` in
//! `ref/bcu/source/UninstallTools/Factory/SteamFactory.cs`
//! (BCU, Apache-2.0): `InstallPath` under
//! `SOFTWARE\Valve\Steam` then `SOFTWARE\WOW6432Node\Valve\Steam`,
//! falling back to the `steam` shell-open command; both
//! `config\libraryfolders.vdf` and `SteamApps\libraryfolders.vdf`;
//! `name`, `SizeOnDisk` and `installdir` from the manifest,
//! with the install folder under `common\` only when it
//! exists, and the name falling back to `installdir`.
//! BCU runs the `SteamHelper` process; this reads the
//! files the helper reads instead.
//!
//! Nothing here starts Steam, runs `choco` or any other
//! program, or writes anything. A library whose folder is
//! not there (a disconnected drive) is a problem in the
//! result, not a failure: the other libraries still list.
//! The Steam client's own folder is never measured, because
//! it contains the games; `apps` gives it BCU's fixed
//! 700 MiB estimate.

use crate::error::PlatformError;
use crate::registry_apps::{RegistryHive, open_key, read_string_value};
use std::path::{Path, PathBuf};
use windows::Win32::System::Registry::KEY_READ;

/// One Steam game, as read from its appmanifest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamGameRecord {
    pub app_id: u32,
    /// The manifest `name`, falling back to `installdir`,
    /// as BCU does. `None` when the manifest has neither.
    pub name: Option<String>,
    /// The manifest `SizeOnDisk`, in bytes, when it parses
    /// as a number.
    pub size_on_disk: Option<u64>,
    /// `<steamapps>\common\<installdir>`, only when that
    /// folder exists.
    pub install_dir: Option<String>,
}

/// What a Steam enumeration found. `steam_root` is `None`
/// when Steam is not installed, which is an empty result
/// with no problem. `problems` carries one entry per
/// library or manifest that could not be read; the games
/// that did read are still in `games`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamEnumeration {
    pub steam_root: Option<String>,
    pub games: Vec<SteamGameRecord>,
    pub problems: Vec<PlatformError>,
}

/// The raw fields of one `appmanifest_*.acf`, as written.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SteamManifest {
    pub name: Option<String>,
    pub size_on_disk: Option<String>,
    pub installdir: Option<String>,
}

/// Find the Steam install folder through the registry:
/// `InstallPath` under `SOFTWARE\Valve\Steam`, then the
/// `WOW6432Node` spelling, then the directory of the
/// `steam` shell-open command. `Ok(None)` when no key
/// gives a folder that exists; a key that exists but whose
/// value cannot be read is an error, so "installed but
/// unreadable" is not mistaken for "not installed".
pub fn steam_install_path() -> Result<Option<String>, PlatformError> {
    for key_path in [r"SOFTWARE\Valve\Steam", r"SOFTWARE\WOW6432Node\Valve\Steam"] {
        let target = format!(r"HKEY_LOCAL_MACHINE\{key_path}");
        if let Some(key) = open_key(RegistryHive::LocalMachine, key_path, KEY_READ, &target)?
            && let Some(value) = read_string_value(&key, Some("InstallPath"), &target)?
            && !value.trim().is_empty()
            && Path::new(value.trim()).is_dir()
        {
            return Ok(Some(value.trim().to_owned()));
        }
    }
    // Fallback: the directory of the executable named by
    // the `steam` shell-open command's default value.
    let target = r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes\steam\Shell\Open\Command";
    if let Some(key) = open_key(RegistryHive::LocalMachine, target, KEY_READ, target)?
        && let Some(command) = read_string_value(&key, None, target)?
        && let Some(parent) = first_command_token(&command).and_then(|token| {
            Path::new(&token)
                .parent()
                .filter(|parent| !parent.as_os_str().is_empty())
                .map(|parent| parent.to_path_buf())
        })
        && parent.is_dir()
    {
        return Ok(Some(parent.to_string_lossy().into_owned()));
    }
    Ok(None)
}

/// The first executable named by a command line: the
/// quoted token, or the first whitespace-separated word.
fn first_command_token(command: &str) -> Option<String> {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        let end = rest.find('"').unwrap_or(rest.len());
        Some(rest[..end].to_owned())
    } else {
        command.split_whitespace().next().map(str::to_owned)
    }
}

/// Enumerate Steam games. No Steam install folder means
/// no games and no problem; an install folder gives the
/// games from every library that can be read, plus a
/// problem per library or manifest that could not.
pub fn enumerate_steam() -> Result<SteamEnumeration, PlatformError> {
    let Some(root) = steam_install_path()? else {
        return Ok(SteamEnumeration::default());
    };
    Ok(enumerate_steam_games(&root))
}

/// Read every game under `steam_root`, from the default
/// `steamapps` folder and every `libraryfolders.vdf` in
/// `config\` and `SteamApps\`. A missing or unreadable
/// library or manifest becomes a problem; the rest still
/// list.
pub fn enumerate_steam_games(steam_root: &str) -> SteamEnumeration {
    let root = Path::new(steam_root);
    let mut libraries: Vec<PathBuf> = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    let mut push_library = |candidate: PathBuf| {
        let key = candidate.to_string_lossy().to_lowercase();
        if !seen.contains(&key) {
            seen.push(key);
            libraries.push(candidate);
        }
    };
    push_library(root.join("steamapps"));
    let mut problems: Vec<PlatformError> = Vec::new();
    for relative in [
        r"config\libraryfolders.vdf",
        r"SteamApps\libraryfolders.vdf",
    ] {
        let vdf_path = root.join(relative);
        let Ok(text) = std::fs::read_to_string(&vdf_path) else {
            // A missing vdf is normal (only one spelling
            // exists on most installs); any other read
            // failure is a problem for that file only.
            // `read_to_string` does not report the cause,
            // so a present-but-unreadable file is found
            // by the existence check below.
            if vdf_path.exists() {
                problems.push(PlatformError::new(
                    "read Steam libraryfolders",
                    vdf_path.to_string_lossy().to_owned(),
                ));
            }
            continue;
        };
        for library_root in parse_libraryfolders_vdf(&text) {
            push_library(Path::new(&library_root).join("steamapps"));
        }
    }
    let mut games = Vec::new();
    for (index, library) in libraries.iter().enumerate() {
        // The default `steamapps` folder is not a problem
        // when it does not exist yet (a fresh install);
        // a library named in `libraryfolders.vdf` that is
        // not there is a disconnected drive and is one.
        games.extend(read_library(library, index > 0, &mut problems));
    }
    // Deterministic order, as BCU lists by AppId.
    games.sort_by_key(|game| game.app_id);
    SteamEnumeration {
        steam_root: Some(steam_root.to_owned()),
        games,
        problems,
    }
}

fn read_library(
    library: &Path,
    required: bool,
    problems: &mut Vec<PlatformError>,
) -> Vec<SteamGameRecord> {
    if !library.is_dir() {
        if required {
            problems.push(PlatformError::new(
                "read Steam library",
                library.to_string_lossy().into_owned(),
            ));
        }
        return Vec::new();
    }
    let Ok(entries) = std::fs::read_dir(library) else {
        problems.push(PlatformError::new(
            "read Steam library",
            library.to_string_lossy().into_owned(),
        ));
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .and_then(|name| name.to_str())
                .is_some_and(is_appmanifest_name)
        })
        .collect();
    files.sort();
    let mut games = Vec::new();
    for file in files {
        let Some(app_id) = appmanifest_app_id(&file) else {
            continue;
        };
        match read_game_manifest(&file, app_id, library) {
            Ok((game, problem)) => {
                games.push(game);
                if let Some(problem) = problem {
                    problems.push(problem);
                }
            }
            Err(err) => problems.push(err),
        }
    }
    games
}

fn is_appmanifest_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    lower.starts_with("appmanifest_") && lower.ends_with(".acf")
}

fn appmanifest_app_id(file: &Path) -> Option<u32> {
    let name = file.file_name()?.to_str()?;
    let digits = name.get("appmanifest_".len()..name.len().checked_sub(4)?)?;
    (!digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()))
        .then(|| digits.parse::<u32>().ok())
        .flatten()
}

fn read_game_manifest(
    file: &Path,
    app_id: u32,
    steamapps: &Path,
) -> Result<(SteamGameRecord, Option<PlatformError>), PlatformError> {
    let target = file.to_string_lossy().to_owned();
    let text = std::fs::read_to_string(file)
        .map_err(|_| PlatformError::new("read Steam game manifest", target.clone()))?;
    let manifest = parse_appmanifest(&text);
    // A bad size is a problem for that field only: the
    // game still lists, with its size unknown.
    let (size_on_disk, size_problem) = match manifest.size_on_disk.as_deref() {
        Some(raw) => match raw.trim().parse::<u64>() {
            Ok(bytes) => (Some(bytes), None),
            Err(_) => (
                None,
                Some(PlatformError::new("read Steam game size", target.clone())),
            ),
        },
        None => (None, None),
    };
    let install_dir = manifest.installdir.as_deref().and_then(|installdir| {
        if installdir.trim().is_empty() {
            return None;
        }
        let candidate = steamapps.join("common").join(installdir);
        candidate
            .is_dir()
            .then(|| candidate.to_string_lossy().into_owned())
    });
    // BCU falls back to the installdir name when the
    // manifest has no name, whether or not the folder
    // exists.
    let name = manifest.name.or_else(|| {
        manifest
            .installdir
            .filter(|installdir| !installdir.trim().is_empty())
    });
    Ok((
        SteamGameRecord {
            app_id,
            name,
            size_on_disk,
            install_dir,
        },
        size_problem,
    ))
}

/// The `path` entries of a `libraryfolders.vdf` text, in
/// file order. Port of `SteamInstallation`'s line split:
/// a line must split into exactly two non-blank quoted
/// pieces, and only the `path` piece matters; the
/// double backslashes of the file become single ones.
pub fn parse_libraryfolders_vdf(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let pieces: Vec<&str> = line
            .split('"')
            .map(str::trim)
            .filter(|piece| !piece.is_empty())
            .collect();
        if pieces.len() == 2 && pieces[0].eq_ignore_ascii_case("path") {
            out.push(pieces[1].replace(r"\\", r"\"));
        }
    }
    out
}

/// The `name`, `SizeOnDisk` and `installdir` of an
/// `appmanifest_*.acf` text, as written. Port of
/// `SteamApplicationInfo.GetManifestValue`: the first
/// line carrying the quoted key, case-insensitively,
/// and the quoted value that follows it. An empty
/// value is no value.
pub fn parse_appmanifest(text: &str) -> SteamManifest {
    SteamManifest {
        name: manifest_value(text, "name"),
        size_on_disk: manifest_value(text, "SizeOnDisk"),
        installdir: manifest_value(text, "installdir"),
    }
}

fn manifest_value(text: &str, key: &str) -> Option<String> {
    let quoted = format!("\"{key}\"");
    for line in text.lines() {
        let Some(at) = line.to_lowercase().find(&quoted.to_lowercase()) else {
            continue;
        };
        let after_key = &line[at + quoted.len()..];
        let Some(first_quote) = after_key.find('"') else {
            return None;
        };
        let value_start = first_quote + 1;
        let Some(end) = after_key[value_start..].find('"') else {
            return None;
        };
        let value = after_key[value_start..value_start + end].trim();
        return (!value.is_empty()).then(|| value.to_owned());
    }
    None
}
