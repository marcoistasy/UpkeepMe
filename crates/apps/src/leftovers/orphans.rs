//! Old folders in Program Files that belong to no
//! installed app.
//!
//! Behaviour port of `ProgramFilesOrphans` in
//! `ref/bcu/source/UninstallTools/Junk/ProgramFilesOrphans.cs`,
//! of `GetProgramFilesDirectories`, `IsSystemDirectory`,
//! `IsKnownFolder` and `QuestionableDirectoryNames` in
//! `ref/bcu/source/UninstallTools/UninstallToolsGlobalConfig.cs`,
//! and of `IsExectuable` in
//! `ref/bcu/source/KlocTools/Tools/WindowsTools.cs` (BCU,
//! Apache-2.0).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. `FindJunk(target)` yields nothing: this search is
//!    not a per-removed-app search. Only `FindAllJunk`
//!    is ported, as [`find_program_files_orphans`], and it
//!    starts only when a caller asks for it. It is not
//!    part of `standard_searches`.
//! 2. The starting folders are the program-files folders
//!    (both Program Files folders, then the `Programs`
//!    folders under AppData, LocalAppData and
//!    ProgramData). A root that is not there is ignored;
//!    a root that could not be read is a problem, not an
//!    empty result.
//! 3. Each root is visited at level 0. For each
//!    subfolder, in order: a system folder (the system
//!    attribute, a path below the Windows or Downloads
//!    folder, or a blacklisted name) is skipped with its
//!    whole subtree; a known folder is skipped; a folder
//!    an installed app installs into or below is skipped.
//! 4. The rating looks at every file below the folder and
//!    at the files directly in it. Immediate files give
//!    `ExecutablesArePresent` when any file below is
//!    executable, else `FilesArePresent`. No files at all
//!    gives `IsEmptyFolder`. Otherwise the same
//!    executable-or-files record is given, and, only when
//!    `level < 1`, the name is not questionable and the
//!    name is not still used, the search recurses into
//!    the folder at `level + 1`. A folder with immediate
//!    files is never entered.
//! 5. Then, in order: `PublisherIsStillUsed` when the
//!    folder's name contains an installed app's publisher
//!    (longer than 3 characters), `ProgramNameIsStillUsed`
//!    when it contains an installed app's name (longer
//!    than 3), `QuestionableDirectoryName` when it
//!    contains a questionable name, `ManyFilesArePresent`
//!    when there are more than 100 files below it, the
//!    unnamed depth record of `level * -2`, and
//!    `FolderHasNoSubdirectories` when it has no
//!    subfolders. Every non-skipped folder is listed,
//!    however low its total: a score is not a permission.
//! 6. The search reads only through
//!    [`LeftoverFileSystem`] (step 5e), so a pretend file
//!    system answers it in tests. A folder whose files
//!    could not be counted is a problem with its reason
//!    and is not rated: unknown, never empty.
//!
//! Stricter than BCU, as with the other leftover
//! searches:
//!
//! - Links are neither files nor subfolders and are
//!   never entered (BCU entered junctions).
//! - Install locations are compared by whole path parts,
//!   in both directions: a folder at or below an app's
//!   install folder, or holding one, is skipped (BCU
//!   used a text `Contains` in one direction only).
//! - An installed app's uninstaller location is not kept
//!   on [`App`], so only its install folder is used for
//!   limit 3; the safety gate below is the authority.
//! - A nested read that fails does not abort the whole
//!   parent listing, as BCU's single `catch` did: the
//!   folder is reported as a problem and its siblings
//!   still rate.
//!
//! Found items are marked `orphan` with an empty app
//! ID: they belong to no installed app. The caller gates
//! them with `safety::check_program_folder` and
//! `ProgramFolderClaim::Orphan` (step 5s), which marks a
//! folder `safety` refuses untickable; this search
//! itself never gates and never ticks anything.

use crate::path_is_at_or_below;
use crate::{DirectoryEntry, EntryKind, LeftoverFileSystem, ReadOutcome, ScanProblem};
use upkeepme_core::app::{App, KnownOrUnknown};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::folders::{
    DIRECTORY_NAME_BLACKLIST, DriveFolderExclusions, QUESTIONABLE_DIRECTORY_NAMES,
};
use super::orphan_executables::is_executable_extension;

/// What one orphan search found: the folders, and one
/// problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrphanSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find Program Files folders that belong to no
/// installed app, under `roots`, against `apps`. Reads
/// only through `fs`. See the module documentation for
/// the limits ported from BCU.
pub fn find_program_files_orphans(
    fs: &dyn LeftoverFileSystem,
    roots: &[String],
    apps: &[App],
    exclusions: &DriveFolderExclusions,
) -> OrphanSearchResult {
    let mut context = Context {
        fs,
        exclusions,
        install_locations: known_values(apps, |app| &app.install_folder),
        names: long_values(apps, |app| &app.name),
        publishers: long_values(apps, |app| &app.publisher),
        problems: Vec::new(),
    };
    let mut leftovers = Vec::new();
    for root in dedup_roots(roots) {
        match fs.entry_kind(&root) {
            ReadOutcome::Found(EntryKind::Directory) => {
                leftovers.extend(visit(&mut context, &root, 0));
            }
            ReadOutcome::Found(_) | ReadOutcome::NotThere => {}
            ReadOutcome::Unreadable { reason } => {
                context
                    .problems
                    .push(ScanProblem::new("files", root, reason));
            }
        }
    }
    OrphanSearchResult {
        leftovers,
        problems: context.problems,
    }
}

struct Context<'a> {
    fs: &'a dyn LeftoverFileSystem,
    exclusions: &'a DriveFolderExclusions,
    install_locations: Vec<&'a str>,
    names: Vec<&'a str>,
    publishers: Vec<&'a str>,
    problems: Vec<ScanProblem>,
}

/// The known, non-empty, trimmed values of `field` over
/// `apps`.
fn known_values<'a, F>(apps: &'a [App], field: F) -> Vec<&'a str>
where
    F: Fn(&'a App) -> &'a KnownOrUnknown<String>,
{
    apps.iter()
        .filter_map(|app| field(app).as_known())
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .collect()
}

/// [`known_values`] but only values longer than 3
/// characters, as BCU's `Setup` keeps only names and
/// publishers with `Length > 3`.
fn long_values<'a, F>(apps: &'a [App], field: F) -> Vec<&'a str>
where
    F: Fn(&'a App) -> &'a KnownOrUnknown<String>,
{
    known_values(apps, field)
        .into_iter()
        .filter(|value| value.chars().count() > 3)
        .collect()
}

/// Rate every subfolder of `directory` at `level`.
fn visit(context: &mut Context<'_>, directory: &str, level: i32) -> Vec<Leftover> {
    let entries = match context.fs.list_folder(directory) {
        ReadOutcome::Found(entries) => entries,
        ReadOutcome::NotThere => return Vec::new(),
        ReadOutcome::Unreadable { reason } => {
            context
                .problems
                .push(ScanProblem::new("files", directory.to_owned(), reason));
            return Vec::new();
        }
    };
    let mut results = Vec::new();
    for entry in &entries {
        if entry.kind != EntryKind::Directory {
            continue;
        }
        if is_system_directory(entry, context.exclusions)
            || is_known_folder(&entry.path, context.exclusions)
            || uses_install_location(&entry.path, &context.install_locations)
        {
            continue;
        }
        let Some(rated) = rate(context, entry, level) else {
            continue;
        };
        results.push(rated.leftover);
        if rated.recurse {
            results.extend(visit(context, &entry.path, level + 1));
        }
    }
    results
}

struct Rated {
    leftover: Leftover,
    recurse: bool,
}

/// Rate one subfolder, counting its files first. `None`
/// when the files could not be counted: a problem is
/// recorded and the folder is not rated as empty.
fn rate(context: &mut Context<'_>, entry: &DirectoryEntry, level: i32) -> Option<Rated> {
    let files = count_files(context, &entry.path)?;
    let primary = if files.has_executable {
        ConfidenceReason::ExecutablesArePresent
    } else {
        ConfidenceReason::FilesArePresent
    };
    let (primary, recurse) = if files.immediate_files > 0 {
        (primary, false)
    } else if files.count == 0 {
        (ConfidenceReason::IsEmptyFolder, false)
    } else {
        (
            primary,
            level < 1
                && !is_questionable(&entry.name)
                && !contains_any(&entry.name, &context.names),
        )
    };
    let mut reasons = vec![primary];
    if contains_any(&entry.name, &context.publishers) {
        reasons.push(ConfidenceReason::PublisherIsStillUsed);
    }
    if contains_any(&entry.name, &context.names) {
        reasons.push(ConfidenceReason::ProgramNameIsStillUsed);
    }
    if is_questionable(&entry.name) {
        reasons.push(ConfidenceReason::QuestionableDirectoryName);
    }
    if files.count > 100 {
        reasons.push(ConfidenceReason::ManyFilesArePresent);
    }
    if files.subdirectories == 0 {
        reasons.push(ConfidenceReason::FolderHasNoSubdirectories);
    }
    let mut leftover = Leftover::new(LeftoverKind::Folder, entry.path.clone(), "", reasons);
    leftover.set_unnamed_score(level * -2);
    leftover.orphan = true;
    Some(Rated { leftover, recurse })
}

/// The files below `root`: how many in all, how many
/// directly in `root`, how many subfolders `root` has,
/// and whether any file is executable. `None`, with a
/// problem recorded, when a listing could not be read.
/// Links are not entered and not counted.
fn count_files(context: &mut Context<'_>, root: &str) -> Option<FileCount> {
    let mut count = FileCount::default();
    let mut visited: Vec<String> = Vec::new();
    let mut stack: Vec<(String, bool)> = vec![(root.to_owned(), true)];
    while let Some((path, is_root)) = stack.pop() {
        if visited.iter().any(|seen| seen.eq_ignore_ascii_case(&path)) {
            continue;
        }
        visited.push(path.clone());
        let entries = match context.fs.list_folder(&path) {
            ReadOutcome::Found(entries) => entries,
            ReadOutcome::NotThere => {
                context.problems.push(ScanProblem::new(
                    "files",
                    path.to_owned(),
                    "folder is not there".to_owned(),
                ));
                return None;
            }
            ReadOutcome::Unreadable { reason } => {
                context
                    .problems
                    .push(ScanProblem::new("files", path.to_owned(), reason));
                return None;
            }
        };
        for entry in &entries {
            match entry.kind {
                EntryKind::File => {
                    count.count += 1;
                    if is_root {
                        count.immediate_files += 1;
                    }
                    if is_executable_extension(&entry.name) {
                        count.has_executable = true;
                    }
                }
                EntryKind::Directory => {
                    if is_root {
                        count.subdirectories += 1;
                    }
                    stack.push((entry.path.clone(), false));
                }
                EntryKind::Link | EntryKind::Other => {}
            }
        }
    }
    Some(count)
}

#[derive(Debug, Default)]
struct FileCount {
    count: usize,
    immediate_files: usize,
    subdirectories: usize,
    has_executable: bool,
}

/// BCU's `IsSystemDirectory`: the system attribute, a
/// path below the Windows or Downloads folder, or a
/// blacklisted name.
fn is_system_directory(entry: &DirectoryEntry, exclusions: &DriveFolderExclusions) -> bool {
    entry.system
        || exclusions
            .windows_directory
            .as_deref()
            .is_some_and(|windows| starts_with_ci(&entry.path, windows))
        || exclusions
            .downloads_directory
            .as_deref()
            .is_some_and(|downloads| starts_with_ci(&entry.path, downloads))
        || DIRECTORY_NAME_BLACKLIST
            .iter()
            .any(|listed| listed.eq_ignore_ascii_case(&entry.name))
}

/// Whether `text` begins with `prefix`, case-insensitively.
fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len() && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// BCU's `IsKnownFolder`: the whole path equals a known
/// folder, case-insensitively, ignoring surrounding
/// quotes, spaces and separators.
fn is_known_folder(path: &str, exclusions: &DriveFolderExclusions) -> bool {
    exclusions
        .known_folders
        .iter()
        .any(|known| paths_equal(known, path))
}

/// `PathTools.PathsEqual`: trim quotes, spaces and
/// separators from both ends, then compare
/// case-insensitively. Empty paths never equal.
fn paths_equal(first: &str, second: &str) -> bool {
    let first = first.trim_matches(['"', ' ', '\\', '/']);
    let second = second.trim_matches(['"', ' ', '\\', '/']);
    !first.is_empty() && first.eq_ignore_ascii_case(second)
}

/// Whether `path` is at or below an install location,
/// or holds one, by whole path parts.
fn uses_install_location(path: &str, install_locations: &[&str]) -> bool {
    install_locations
        .iter()
        .any(|location| path_is_at_or_below(path, location) || path_is_at_or_below(location, path))
}

/// Whether `name` contains any of `needles`, as a
/// substring, ignoring case (BCU's `ContainsAny`).
fn contains_any(name: &str, needles: &[&str]) -> bool {
    needles
        .iter()
        .any(|needle| !needle.is_empty() && name.to_lowercase().contains(&needle.to_lowercase()))
}

/// Whether `name` contains a questionable directory
/// name, as a substring, ignoring case.
fn is_questionable(name: &str) -> bool {
    contains_any(name, QUESTIONABLE_DIRECTORY_NAMES)
}

/// The roots with duplicates dropped case-insensitively,
/// keeping the first spelling of each.
fn dedup_roots(roots: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for root in roots {
        if !kept.iter().any(|seen| paths_equal(seen, root)) {
            kept.push(root.clone());
        }
    }
    kept
}
