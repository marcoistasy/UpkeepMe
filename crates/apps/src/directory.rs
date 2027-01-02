//! Unregistered apps on disk: program folders that no
//! registry entry, package or other source claims.
//!
//! Behaviour port of `DirectoryFactory`,
//! `AppExecutablesSearcher` and `FactoryThreadedHelpers`
//! in `ref/bcu/source/UninstallTools/Factory/` (BCU,
//! Apache-2.0): both Program Files folders and the
//! user's `Programs` folders, plus extra roots from
//! a parent folder shared by two or more registered
//! apps and from good program-folder names at the
//! root of fixed drives (network drives are never
//! scanned, removable drives are skipped by default);
//! folders already used by a registered app, by its
//! uninstaller or its icon are skipped; no more than
//! two levels deep; a folder with more than 40
//! programs is skipped; `bin`-style folders report
//! their parent, language folders (`xx-XX`) are
//! skipped, short folder names are held back, and
//! `7z.exe` is not a program. Junctions and symbolic
//! links are never entered.
//!
//! Two BCU bugs are not copied, both recorded in
//! `docs/PARITY.md`: folders are compared by whole
//! path parts (BCU's `Contains`, so `C:\Games\Foo`
//! also skips `C:\Games\Foobar`), and `IsKnownFolder`
//! recursion is approximated by the shared and system
//! folder lists from `safety`.
//!
//! "Not registered" is a mark on the app, not a
//! decision: whether such a folder may be recycled
//! is decided by `safety` in Phase 5, and this scan
//! never calls `check_program_folder`. The scan is
//! cancellable: a cancelled scan returns what it
//! found so far, with no problem.

use crate::directory_roots::{can_hold_other_apps, is_system_name, long_spelling};
use crate::path_is_at_or_below;
use crate::{ScanProblem, ScanResult};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use upkeepme_core::app::{App, AppSource, KnownOrUnknown};
use upkeepme_core::merge::uninstaller_directory;

/// The maximum number of programs in a folder that
/// still counts as one app. BCU skips a folder with
/// more than 40 executables.
pub const MAX_PROGRAMS_PER_FOLDER: usize = 40;

/// The deepest level scanned below a root: roots are
/// level 0, their children level 1, grandchildren
/// level 2. Anything deeper is not looked at.
pub const MAX_LEVEL: usize = 2;

/// Folder names at a drive root that look like program
/// folders, ported from `DirectoryFactory`.
pub const GOOD_DRIVE_ROOT_NAMES: &[&str] = &[
    "Apps",
    "App",
    "Applications",
    "Programs",
    "Games",
    "Game",
    "Portable",
    "PortableApplications",
    "PortablePrograms",
    "PortableGames",
    "PortableApps",
    "LiberKey",
];

/// What one registered app uses, for deciding which
/// folders are already taken. Any field may be
/// unknown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegisteredAppLocation {
    pub install_folder: Option<String>,
    pub uninstall_command: Option<String>,
    pub icon_source: Option<String>,
}

/// The folders to scan: the stock roots, a parent
/// folder shared by two or more registered apps
/// (see [`can_hold_other_apps`]), and good
/// program-folder names at the root of fixed drives.
/// Missing roots are dropped, and duplicates are
/// removed case-insensitively.
pub fn directories_to_scan(
    stock_roots: &[String],
    registered: &[RegisteredAppLocation],
    drives: &[platform::LogicalDrive],
) -> Vec<String> {
    let mut roots: Vec<String> = Vec::new();
    let push = |candidate: String, roots: &mut Vec<String>| {
        if candidate.is_empty()
            || !Path::new(&candidate).is_dir()
            || roots
                .iter()
                .any(|root| root.eq_ignore_ascii_case(&candidate))
        {
            return;
        }
        roots.push(candidate);
    };
    for root in stock_roots {
        push(root.clone(), &mut roots);
    }
    // A parent folder shared by two or more registered
    // apps: a custom program-files location.
    let mut parents: Vec<(String, usize)> = Vec::new();
    for app in registered {
        let Some(folder) = app
            .install_folder
            .as_deref()
            .filter(|f| !f.trim().is_empty())
        else {
            continue;
        };
        let Some(parent) = Path::new(folder).parent() else {
            continue;
        };
        let parent = parent.to_string_lossy().into_owned();
        if !can_hold_other_apps(&parent, stock_roots, registered) {
            continue;
        }
        if let Some(entry) = parents
            .iter_mut()
            .find(|(existing, _)| existing.eq_ignore_ascii_case(&parent))
        {
            entry.1 += 1;
        } else {
            parents.push((parent, 1));
        }
    }
    for (parent, count) in parents {
        if count >= 2 {
            push(parent, &mut roots);
        }
    }
    // Good program-folder names at a fixed drive's
    // root. Network and removable drives are skipped
    // by default.
    for drive in drives {
        if drive.kind != platform::DriveKind::Fixed {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(&drive.root) else {
            continue;
        };
        let mut children: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.is_dir())
            .collect();
        children.sort();
        for child in children {
            if child
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| {
                    GOOD_DRIVE_ROOT_NAMES
                        .iter()
                        .any(|good| good.eq_ignore_ascii_case(name))
                })
            {
                push(child.to_string_lossy().into_owned(), &mut roots);
            }
        }
    }
    roots
}

/// The stock roots BCU's `GetProgramFilesDirectories`
/// returns: both Program Files folders, then the
/// `Programs` folders under AppData, LocalAppData
/// and CommonAppData. Missing environment values
/// drop their root rather than guessing.
pub fn stock_roots_from_env(env: &dyn Fn(&str) -> Option<String>) -> Vec<String> {
    let mut roots = Vec::new();
    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(root) = env(variable).filter(|value| !value.trim().is_empty()) {
            roots.push(root);
        }
    }
    for variable in ["APPDATA", "LOCALAPPDATA", "ProgramData"] {
        if let Some(base) = env(variable).filter(|value| !value.trim().is_empty()) {
            roots.push(
                Path::new(base.trim())
                    .join("Programs")
                    .to_string_lossy()
                    .into_owned(),
            );
        }
    }
    roots
}

/// Scan `roots` for unregistered apps, skipping the
/// folders `registered` apps already use. `own_folder`
/// is the folder `upkeepme.exe` runs from, or `None` when
/// it is unknown: it is never listed as an app. `cancel`
/// is checked before each folder; a cancelled scan
/// returns what was found so far and no problem.
/// One unreadable folder is a problem in the result;
/// the rest still scan. Entries are marked
/// `not_registered` and carry no uninstaller: callers
/// merge them last, through `merge_into_base`.
pub fn scan_directories(
    roots: &[String],
    registered: &[RegisteredAppLocation],
    own_folder: Option<&str>,
    cancel: &dyn Fn() -> bool,
) -> ScanResult {
    let mut result = ScanResult::default();
    let mut dirs_to_skip = skip_folders(registered, roots);
    add_own_folder_skip(&mut dirs_to_skip, own_folder);
    for root in roots {
        if cancel() {
            return result;
        }
        let Ok(entries) = std::fs::read_dir(root) else {
            result.problems.push(ScanProblem::new(
                "files",
                root.clone(),
                "program folder could not be read",
            ));
            continue;
        };
        let mut children: Vec<PathBuf> = Vec::new();
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
                continue;
            }
            let path = entry.path();
            if path.is_dir() {
                children.push(path);
            }
        }
        children.sort();
        for child in children {
            scan_folder(&child, 1, &dirs_to_skip, cancel, &mut result);
            if cancel() {
                return result;
            }
        }
    }
    drop_repeated(&mut result);
    result
}

/// A vendor folder that several apps share is a root of its own
/// and may also be inside another root, so what it holds is seen
/// twice. The entry that knows its vendor is kept.
fn drop_repeated(result: &mut ScanResult) {
    let mut kept: Vec<App> = Vec::new();
    for app in result.apps.drain(..) {
        match kept
            .iter_mut()
            .find(|other| other.id.eq_ignore_ascii_case(&app.id))
        {
            Some(other) if !other.publisher.is_known() => *other = app,
            Some(_) => {}
            None => kept.push(app),
        }
    }
    result.apps = kept;
    let mut problems: Vec<ScanProblem> = Vec::new();
    for problem in result.problems.drain(..) {
        if !problems.contains(&problem) {
            problems.push(problem);
        }
    }
    result.problems = problems;
}

/// First-level folder counts for one real scan, with
/// no names: how many first-level folders were looked
/// at, and how many were skipped for each reason.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FirstLevelDiagnostics {
    pub looked_at: usize,
    pub skipped_link: usize,
    pub skipped_registered: usize,
    pub skipped_system: usize,
    pub unreadable_roots: usize,
}

/// Count the first-level folders of `roots`, by the
/// same rules `scan_directories` applies before it
/// looks inside one: links, folders at or below a
/// registered app's folder, the folder `upkeepme.exe`
/// runs from, and system folders are skipped; the
/// rest are looked at. `own_folder` is that folder,
/// or `None` when it is unknown.
pub fn first_level_diagnostics(
    roots: &[String],
    registered: &[RegisteredAppLocation],
    own_folder: Option<&str>,
) -> FirstLevelDiagnostics {
    let mut diagnostics = FirstLevelDiagnostics::default();
    let mut dirs_to_skip = skip_folders(registered, roots);
    add_own_folder_skip(&mut dirs_to_skip, own_folder);
    for root in roots {
        let Ok(entries) = std::fs::read_dir(root) else {
            diagnostics.unreadable_roots += 1;
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_symlink()) {
                diagnostics.skipped_link += 1;
                continue;
            }
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let path_text = path.to_string_lossy().into_owned();
            let long_text = if path_text.contains('~') {
                long_spelling(path_text.clone())
            } else {
                path_text.clone()
            };
            if dirs_to_skip.iter().any(|skip| {
                path_is_at_or_below(&path_text, skip) || path_is_at_or_below(&long_text, skip)
            }) {
                diagnostics.skipped_registered += 1;
            } else if is_system_folder(&path) {
                diagnostics.skipped_system += 1;
            } else {
                diagnostics.looked_at += 1;
            }
        }
    }
    diagnostics
}

/// Add the folder `upkeepme.exe` runs from to the skip
/// list, in both spellings when it has short names.
/// A root that is the own folder itself is left as-is:
/// the scan then finds nothing inside it, because the
/// folder is in the skip list.
fn add_own_folder_skip(dirs_to_skip: &mut Vec<String>, own_folder: Option<&str>) {
    let Some(own_folder) = own_folder.filter(|folder| !folder.trim().is_empty()) else {
        return;
    };
    let long = long_spelling(own_folder.to_owned());
    for spelling in [own_folder, &long] {
        if !dirs_to_skip
            .iter()
            .any(|existing| existing.eq_ignore_ascii_case(spelling))
        {
            dirs_to_skip.push(spelling.to_owned());
        }
    }
}

/// Every folder a registered app uses: its install
/// folder, the directory of its uninstaller, and the
/// directory of its icon. A candidate that is a scan
/// root or above one is dropped, porting BCU's guard
/// in `GetDirectoriesToSkip`: otherwise an app whose
/// install folder is `C:\Program Files` (or `C:\`)
/// would skip every folder the scan looks at.
fn skip_folders(registered: &[RegisteredAppLocation], roots: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |candidate: String| {
        // Both spellings: the scan compares with whichever one
        // its root was given in, and `%TEMP%` can be short too.
        let long = long_spelling(candidate.clone());
        let spellings = |path: &str| {
            if path.contains('~') {
                vec![path.to_owned(), long_spelling(path.to_owned())]
            } else {
                vec![path.to_owned()]
            }
        };
        for candidate in [candidate, long] {
            if !candidate.trim().is_empty()
                && !roots.iter().any(|root| {
                    spellings(root)
                        .iter()
                        .any(|root| path_is_at_or_below(root, &candidate))
                })
                && !out
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(&candidate))
            {
                out.push(candidate);
            }
        }
    };
    for app in registered {
        if let Some(folder) = &app.install_folder {
            push(folder.trim().to_owned());
        }
        if let Some(directory) = app
            .uninstall_command
            .as_deref()
            .and_then(|command| uninstaller_directory(Some(command)))
        {
            push(directory);
        }
        if let Some(directory) = app.icon_source.as_deref().and_then(icon_directory) {
            push(directory);
        }
    }
    out
}

/// The directory of an icon value, as written in a
/// `DisplayIcon` value: a quoted path, or an unquoted
/// path taken whole (it may contain spaces), with a
/// trailing `,index` such as `,0` or `,-101` removed
/// and `%NAME%` variables expanded. Cutting an
/// unquoted path at the first space would make
/// `C:\Program Files\Foo\foo.exe,0` look like `C:\`.
fn icon_directory(icon: &str) -> Option<String> {
    icon_directory_with_env(icon, &|name| std::env::var(name).ok())
}

pub(crate) fn icon_directory_with_env(
    icon: &str,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    let icon = icon.trim();
    if icon.is_empty() {
        return None;
    }
    let raw = if let Some(rest) = icon.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").to_owned()
    } else {
        icon.to_owned()
    };
    let path = expand_icon_variables(&strip_icon_index(&raw), lookup);
    Path::new(&path)
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .map(|parent| parent.to_string_lossy().into_owned())
}

/// Drop a trailing `,index` (`-?\d+`, allowing spaces
/// after the comma) from an icon path, when present.
fn strip_icon_index(path: &str) -> String {
    let Some(comma) = path.rfind(',') else {
        return path.to_owned();
    };
    let suffix = path[comma + 1..].trim();
    let digits = suffix.strip_prefix('-').unwrap_or(suffix);
    if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
        path[..comma].to_owned()
    } else {
        path.to_owned()
    }
}

/// Expand `%NAME%` references with `lookup`; an
/// unknown name is left as written.
pub(crate) fn expand_icon_variables(path: &str, lookup: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = path;
    while let Some(start) = rest.find('%') {
        let Some(end) = rest[start + 1..].find('%') else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..start]);
        let name = &rest[start + 1..start + 1 + end];
        match lookup(name) {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[start..start + 1 + end + 1]),
        }
        rest = &rest[start + 1 + end + 1..];
    }
    out.push_str(rest);
    out
}

fn scan_folder(
    dir: &Path,
    level: usize,
    dirs_to_skip: &[String],
    cancel: &dyn Fn() -> bool,
    result: &mut ScanResult,
) {
    if cancel() || level > MAX_LEVEL {
        return;
    }
    let path_text = dir.to_string_lossy().into_owned();
    // The path is built from the root as given, which may
    // hold short names anywhere in it (the user profile is
    // often `MARCOI~1`), while the skip list holds the long
    // spelling. Check both spellings of this folder too.
    let long_text = if path_text.contains('~') {
        long_spelling(path_text.clone())
    } else {
        path_text.clone()
    };
    if dirs_to_skip
        .iter()
        .any(|skip| path_is_at_or_below(&path_text, skip) || path_is_at_or_below(&long_text, skip))
        || is_system_folder(dir)
    {
        return;
    }
    let scan = match scan_directory(dir, result) {
        Ok(scan) => scan,
        Err(problem) => {
            result.problems.push(problem);
            return;
        }
    };
    if scan.executables.len() > MAX_PROGRAMS_PER_FOLDER {
        return;
    }
    if scan.executables.is_empty() && scan.bin_subdirs.is_empty() {
        for child in &scan.other_subdirs {
            if cancel() {
                return;
            }
            scan_folder(child, level + 1, dirs_to_skip, cancel, result);
        }
        return;
    }
    if !scan.executables.is_empty() {
        result.apps.push(app_from_folder(dir, level));
    }
}

/// A folder that is not an app: a `Windows...` name,
/// or a shared, container or not-an-app name from
/// `safety`'s lists.
fn is_system_folder(dir: &Path) -> bool {
    let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    is_system_name(name)
}

pub(crate) struct DirectoryScan {
    pub(crate) executables: Vec<PathBuf>,
    bin_subdirs: Vec<PathBuf>,
    other_subdirs: Vec<PathBuf>,
}

/// One folder's top-level programs and subfolders,
/// porting `AppExecutablesSearcher.ScanDirectory`:
/// `*.exe` at the top level and in `bin`-style
/// subfolders; language folders (`xx-XX`) skipped;
/// short names held back until the folder proves to
/// have no programs; `7z.exe` removed.
pub(crate) fn scan_directory(
    dir: &Path,
    result: &mut ScanResult,
) -> Result<DirectoryScan, ScanProblem> {
    let mut scan = DirectoryScan {
        executables: Vec::new(),
        bin_subdirs: Vec::new(),
        other_subdirs: Vec::new(),
    };
    let entries = std::fs::read_dir(dir).map_err(|_| {
        ScanProblem::new(
            "files",
            dir.to_string_lossy().into_owned(),
            "folder could not be read",
        )
    })?;
    let mut children: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    children.sort();
    for path in children {
        let Ok(file_type) = std::fs::symlink_metadata(&path).map(|metadata| metadata.file_type())
        else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_file() && is_exe(&path) {
            scan.executables.push(path);
        }
    }
    let mut maybe_subdirs: Vec<PathBuf> = Vec::new();
    // No-follow metadata: a junction or symbolic link
    // is never a subfolder to descend into, including
    // one named `bin`.
    for child in std::fs::read_dir(dir)
        .map_err(|_| {
            ScanProblem::new(
                "files",
                dir.to_string_lossy().into_owned(),
                "folder could not be read",
            )
        })?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            std::fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_dir())
        })
    {
        let Some(name) = child.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if is_binary_name(name) {
            scan.bin_subdirs.push(child.clone());
            let Ok(exes) = std::fs::read_dir(&child) else {
                result.problems.push(ScanProblem::new(
                    "files",
                    child.to_string_lossy().into_owned(),
                    "bin folder could not be read",
                ));
                continue;
            };
            for exe in exes.flatten().map(|entry| entry.path()) {
                // No-follow metadata, as above: a link
                // inside a bin folder is not a program.
                if std::fs::symlink_metadata(&exe)
                    .is_ok_and(|metadata| metadata.file_type().is_file())
                    && is_exe(&exe)
                {
                    scan.executables.push(exe);
                }
            }
        } else if name.len() == 5 && name.as_bytes().get(2) == Some(&b'-') {
            // An ISO language code such as `en-US`.
            continue;
        } else if name.len() > 3 {
            scan.other_subdirs.push(child);
        } else {
            maybe_subdirs.push(child);
        }
    }
    if scan.executables.is_empty() && scan.bin_subdirs.is_empty() {
        scan.other_subdirs.extend(maybe_subdirs);
    }
    scan.executables.retain(|path| {
        !path
            .file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("7z.exe"))
    });
    Ok(scan)
}

fn is_exe(path: &Path) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
}

fn app_from_folder(dir: &Path, level: usize) -> App {
    let name = dir.file_name().and_then(|name| name.to_str()).unwrap_or("");
    let (install_folder, display_name, publisher) = if level > 0 && is_binary_name(name) {
        let parent = dir.parent();
        (
            parent.map(|parent| parent.to_string_lossy().into_owned()),
            parent
                .and_then(|parent| parent.file_name())
                .and_then(|leaf| leaf.to_str())
                .map(str::to_owned),
            None,
        )
    } else {
        (
            Some(dir.to_string_lossy().into_owned()),
            Some(name.to_owned()),
            if level > 1 {
                // Level 1 is a direct child of a scan
                // root: the parent is the root itself,
                // not a publisher. Only deeper folders
                // take their publisher from the parent.
                dir.parent()
                    .and_then(|parent| parent.file_name())
                    .and_then(|leaf| leaf.to_str())
                    .map(str::to_owned)
            } else {
                None
            },
        )
    };
    let install_folder = install_folder.unwrap_or_else(|| dir.to_string_lossy().into_owned());
    let mut app = App::from_source(
        AppSource::Unregistered,
        &install_folder,
        display_name
            .filter(|display| !display.trim().is_empty())
            .map(KnownOrUnknown::known)
            .unwrap_or_else(|| KnownOrUnknown::unknown("folder has no name")),
    );
    app.install_folder = KnownOrUnknown::known(install_folder);
    app.publisher = match publisher {
        Some(publisher) if !publisher.trim().is_empty() => {
            KnownOrUnknown::known(publisher.trim().to_owned())
        }
        _ => KnownOrUnknown::unknown("folder has no parent name"),
    };
    app.install_date = std::fs::metadata(dir)
        .and_then(|metadata| metadata.created())
        .ok()
        .and_then(platform::local_day)
        .map_or_else(
            || KnownOrUnknown::unknown("folder creation time could not be read"),
            KnownOrUnknown::known,
        );
    app.not_registered = true;
    app
}

fn binary_names() -> &'static [String] {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    NAMES.get_or_init(|| {
        let postfixes = [
            "arm64", "aarch64", "32", "64", "x32", "x64", "x86", "x86-64", "ia32", "ia64", "ia-32",
            "ia-64",
        ];
        let connectors = ["-", "_", " ", "."];
        let prefixes = [
            "bin",
            "binaries",
            "program",
            "client",
            "app",
            "application",
            "win",
            "win7",
            "win8",
            "win81",
            "win10",
        ];
        let mut names: Vec<String> = prefixes.iter().map(|prefix| prefix.to_string()).collect();
        for postfix in postfixes {
            names.push(postfix.to_owned());
            for connector in connectors {
                names.push(format!("{connector}{postfix}"));
            }
        }
        for prefix in prefixes {
            for postfix in postfixes {
                names.push(format!("{prefix}{postfix}"));
            }
        }
        names
    })
}

/// Whether `name` is a bin-style folder: an exact
/// listed name, or a listed name followed by a
/// separator (`-`, `_`, space or `.`) or a digit, as
/// BCU's `StartsWithAny` matches by beginning.
/// `WinRAR` and `AppName` only start with a bin word
/// and a letter, so they stay normal folders.
fn is_binary_name(name: &str) -> bool {
    let lower = name.to_lowercase();
    binary_names().iter().any(|candidate| {
        let candidate = candidate.to_lowercase();
        lower == candidate
            || lower.strip_prefix(&candidate).is_some_and(|rest| {
                rest.chars().next().is_some_and(|next| {
                    matches!(next, '-' | '_' | ' ' | '.') || next.is_ascii_digit()
                })
            })
    })
}
