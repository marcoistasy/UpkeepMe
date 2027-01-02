//! Folders in AppData, ProgramData and Program Files
//! whose name matches an app's name.
//!
//! Behaviour port of `CommonDriveJunkScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Drive/CommonDriveJunkScanner.cs`,
//! of `JunkSearchDirs`, `QuestionableDirectoryNames`,
//! `DirectoryNameBlacklist`, `IsSystemDirectory` and
//! `IsKnownFolder` in
//! `ref/bcu/source/UninstallTools/UninstallToolsGlobalConfig.cs`,
//! and of `GetNameWithoutExtension` in
//! `ref/bcu/source/KlocTools/Extensions/IoExtensions.cs`
//! (BCU, Apache-2.0). The rating uses the ports of
//! `ConfidenceGenerators` and `JunkCreatorBase` from
//! steps 5b and 5c, so a folder's reasons come in
//! BCU's order: the match record, the depth record
//! (kept as [`Leftover::unnamed_score`]), the
//! company-name records, the questionable-name record,
//! still-used, all-subfolders-matched, and finally the
//! similar-name penalty for the level being visited.
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. The starting folders are `JunkSearchDirs` followed
//!    by the program-files folders, each only when it
//!    is a directory (BCU's `DirectoryInfo.Exists`), with
//!    duplicates dropped case-insensitively. A root that
//!    could not be read is a problem, not an empty
//!    result.
//! 2. Each root is visited at level 0. A folder's
//!    children are visited at one level deeper, but
//!    only while `level <= 1`: a folder at level 2 is
//!    rated and never entered, so the search goes three
//!    folders deep and no more.
//! 3. Files, entries of other kinds and links are
//!    neither rated nor entered. BCU entered junctions
//!    as directories; this port does not, as with the
//!    program search in step 5d.
//! 4. A system folder is skipped with its whole subtree:
//!    the system attribute, a path below the Windows
//!    directory or the Downloads folder (BCU's prefix
//!    test), or a name on `DirectoryNameBlacklist`.
//! 5. A known folder is not rated, but its children
//!    are still visited. A folder directly inside a
//!    known folder gets the
//!    `DirectlyInsideKnownFolder` record from step 5b.
//! 6. The name rated is the folder's name without its
//!    extension. A folder is listed only when at least
//!    one record is above 0, as BCU's
//!    `GenerateConfidence` gate requires: a dodgy match
//!    at level 1 or 2 (depth 0 or -2) is not listed
//!    unless another record is positive.
//! 7. A questionable name (see
//!    `QUESTIONABLE_DIRECTORY_NAMES`) adds its record
//!    only when the folder is listed. A folder another
//!    installed app installs into or below gets
//!    `DirectoryStillUsed`.
//! 8. After a listed folder's children are visited, when
//!    it has no files and every subfolder is itself a
//!    listed leftover, it gets `AllSubdirsMatched`. At
//!    level 2 there is no visit, so it never gets it.
//! 9. `TestForSimilarNames` runs once per level, on
//!    only the folders rated at that level, as in
//!    BCU's `added` list.
//! 10. A folder that could not be listed is a problem
//!     with its reason; the folders that were listed
//!     still come back, and a listed folder whose
//!     children could not be listed is still listed.
//!
//! The search reads only through
//! [`LeftoverFileSystem`] (step 5e), so a pretend
//! file system answers it in tests. The caller supplies
//! the starting folders' resolutions that are not
//! environment variables: the Start Menu folders
//! (`CSIDL_PROGRAMS` / `CSIDL_COMMON_PROGRAMS`, read
//! by Windows itself), the Windows and Downloads
//! folders, and the known-folder list, which BCU
//! builds from every `CSIDL` value. [`junk_search_roots`]
//! assembles the folders from those inputs in BCU's
//! order.

use crate::{DirectoryEntry, EntryKind, LeftoverFileSystem, ReadOutcome, ScanProblem};
use std::path::Path;
use upkeepme_core::app::App;
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};
use upkeepme_core::name_match::{generate_confidence, match_string_to_product_name};
use upkeepme_core::similar_names::{
    NamedLeftover, OtherApp, check_if_dir_is_still_used, other_install_locations,
    test_for_similar_names,
};

/// BCU's `QuestionableDirectoryNames` in
/// `UninstallToolsGlobalConfig`.
pub const QUESTIONABLE_DIRECTORY_NAMES: &[&str] = &[
    "install",
    "settings",
    "config",
    "configuration",
    "users",
    "data",
];

/// BCU's `DirectoryNameBlacklist` in
/// `UninstallToolsGlobalConfig`: folder names that are
/// never rated, whatever their parent.
pub const DIRECTORY_NAME_BLACKLIST: &[&str] = &[
    "Microsoft",
    "Microsoft Games",
    "Temp",
    "Programs",
    "Common",
    "Common Files",
    "Clients",
    "Downloads",
    "Desktop",
    "Internet Explorer",
    "Windows",
    "Windows NT",
    "Windows Photo Viewer",
    "Windows Mail",
    "Windows Defender",
    "Windows Media Player",
    "Uninstall Information",
    "Reference Assemblies",
    "InstallShield Installation Information",
    "Installer",
    "winsxs",
    "WindowsApps",
    "DirectX",
    "DirectXRedist",
];

/// The places this search leaves alone, supplied by the
/// caller (see the module documentation). A missing
/// Windows or Downloads folder disables only that
/// prefix check; it is not guessed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriveFolderExclusions {
    pub windows_directory: Option<String>,
    pub downloads_directory: Option<String>,
    /// Every known folder, as BCU's `KnownFolderList`:
    /// a folder whose whole path equals one of these is
    /// not rated, and a folder whose parent equals one
    /// gets `DirectlyInsideKnownFolder`.
    pub known_folders: Vec<String>,
}

/// What one drive-folder search found: the leftovers,
/// and one problem per folder that could not be read.
/// A search that found nothing and read nothing wrong
/// has both empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DriveFolderResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// BCU's `JunkSearchDirs` followed by
/// `GetAllProgramFiles`, in that order. `env` answers
/// environment variables (`APPDATA`, `ProgramData`,
/// `LOCALAPPDATA`, `ProgramFiles`,
/// `ProgramFiles(x86)`); `programs` and
/// `common_programs` are the Start Menu folders
/// (`CSIDL_PROGRAMS` and `CSIDL_COMMON_PROGRAMS`);
/// `custom_program_files` are the caller's extra
/// program-files folders, appended after the stock
/// ones only when there are any, as in BCU.
/// `LOCALAPPDATA\LocalLow` is added when it is a
/// directory, and the directories under
/// `LOCALAPPDATA\VirtualStore` when that folder lists.
/// Empty values are dropped. Duplicates are dropped
/// case-insensitively, keeping the first spelling.
/// This function reads only through `fs`, and only
/// for the `LocalLow` and `VirtualStore` checks.
pub fn junk_search_roots(
    env: &dyn Fn(&str) -> Option<String>,
    fs: &dyn LeftoverFileSystem,
    programs: Option<&str>,
    common_programs: Option<&str>,
    custom_program_files: &[String],
) -> Vec<String> {
    let mut roots: Vec<String> = Vec::new();
    let mut push = |candidate: Option<String>| {
        if let Some(value) = candidate.filter(|value| !value.trim().is_empty())
            && !roots.iter().any(|kept| paths_equal(kept, &value))
        {
            roots.push(value);
        }
    };
    push(programs.map(str::to_owned));
    push(common_programs.map(str::to_owned));
    push(env("APPDATA"));
    push(env("ProgramData"));
    let local_data = env("LOCALAPPDATA").filter(|value| !value.trim().is_empty());
    push(local_data.clone());
    if let Some(local) = &local_data {
        // BCU trims trailing separators and spaces off
        // the local data folder before taking its parent.
        let local = local.trim_end_matches(['\\', '/', ' ']);
        if let Some(parent) = Path::new(local).parent() {
            let low = parent.join("LocalLow").to_string_lossy().into_owned();
            if matches!(
                fs.entry_kind(&low),
                ReadOutcome::Found(EntryKind::Directory)
            ) {
                push(Some(low));
            }
        }
        let virtual_store = Path::new(local)
            .join("VirtualStore")
            .to_string_lossy()
            .into_owned();
        if let ReadOutcome::Found(entries) = fs.list_folder(&virtual_store) {
            for entry in entries
                .into_iter()
                .filter(|entry| entry.kind == EntryKind::Directory)
            {
                push(Some(entry.path));
            }
        }
    }
    push(env("ProgramFiles"));
    push(env("ProgramFiles(x86)"));
    if !custom_program_files.is_empty() {
        for custom in custom_program_files.iter().cloned() {
            push(Some(custom));
        }
    }
    roots
}

/// Find leftover folders for `target` under `roots`
/// (see [`junk_search_roots`]). `others` are the other
/// installed apps; any app whose ID matches the
/// target's is ignored, as BCU's `GetOtherUninstallers`
/// excludes the target itself. An app whose name
/// could not be read is a problem and nothing is
/// searched; an unknown publisher is treated as an
/// empty one. The search reads only through `fs`.
pub fn find_drive_folders(
    fs: &dyn LeftoverFileSystem,
    roots: &[String],
    target: &App,
    others: &[App],
    exclusions: &DriveFolderExclusions,
) -> DriveFolderResult {
    let Some(name) = target
        .name
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|name| !name.is_empty())
    else {
        return DriveFolderResult {
            leftovers: Vec::new(),
            problems: vec![ScanProblem::new(
                "files",
                target.id.clone(),
                "app name is unknown, so folder names cannot be matched",
            )],
        };
    };
    let publisher = target
        .publisher
        .as_known()
        .map(|value: &String| value.trim())
        .unwrap_or_default();
    let mut context = Context {
        fs,
        target,
        name,
        publisher,
        exclusions,
        other_apps: named_others(others, &target.id),
        // Every other app's install location, named or
        // not, as BCU's `GetOtherInstallLocations`
        // selects them; `other_install_locations` drops
        // the unknown and empty ones.
        other_locations: other_install_locations(
            &others
                .iter()
                .filter(|app| app.id != target.id)
                .map(|app| OtherApp {
                    display_name: app
                        .name
                        .as_known()
                        .map(|value: &String| value.trim())
                        .unwrap_or_default(),
                    install_location: app.install_folder.as_known().map(|folder| folder.trim()),
                })
                .collect::<Vec<_>>(),
        ),
        problems: Vec::new(),
    };
    let mut leftovers = Vec::new();
    for root in dedup_roots(roots) {
        match fs.entry_kind(&root) {
            ReadOutcome::Found(EntryKind::Directory) => {
                leftovers.extend(visit(&mut context, &root, 0).leftovers);
            }
            ReadOutcome::Found(_) => {}
            ReadOutcome::NotThere => {}
            ReadOutcome::Unreadable { reason } => {
                context
                    .problems
                    .push(ScanProblem::new("files", root, reason));
            }
        }
    }
    DriveFolderResult {
        leftovers,
        problems: context.problems,
    }
}

/// The other apps that have a name to compare, with
/// their install locations as known or `None` when
/// unknown. An app with no name cannot be a similar
/// name, and an unknown location is unknown, never
/// empty, as in step 5c.
fn named_others<'a>(others: &'a [App], target_id: &str) -> Vec<OtherApp<'a>> {
    others
        .iter()
        .filter(|app| app.id != target_id)
        .filter_map(|app| {
            app.name.as_known().map(|name| OtherApp {
                display_name: name.trim(),
                install_location: app.install_folder.as_known().map(|folder| folder.trim()),
            })
        })
        .filter(|app| !app.display_name.is_empty())
        .collect()
}

struct Context<'a> {
    fs: &'a dyn LeftoverFileSystem,
    target: &'a App,
    name: &'a str,
    publisher: &'a str,
    exclusions: &'a DriveFolderExclusions,
    other_apps: Vec<OtherApp<'a>>,
    other_locations: Vec<&'a str>,
    problems: Vec<ScanProblem>,
}

/// One visit's result: the leftovers rated below this
/// folder, and this folder's own listing, so the
/// parent can decide `AllSubdirsMatched` from the same
/// read BCU re-does with `GetFiles` / `GetDirectories`.
struct VisitOutcome {
    leftovers: Vec<Leftover>,
    entries: ReadOutcome<Vec<DirectoryEntry>>,
}

fn visit(context: &mut Context<'_>, directory: &str, level: i32) -> VisitOutcome {
    let entries = context.fs.list_folder(directory);
    if let ReadOutcome::Unreadable { reason } = &entries {
        context.problems.push(ScanProblem::new(
            "files",
            directory.to_owned(),
            reason.clone(),
        ));
        return VisitOutcome {
            leftovers: Vec::new(),
            entries,
        };
    }
    let ReadOutcome::Found(entries) = entries else {
        return VisitOutcome {
            leftovers: Vec::new(),
            entries: ReadOutcome::not_there(),
        };
    };

    let mut added: Vec<(String, Leftover)> = Vec::new();
    // BCU's `results` starts as `added` and each child's
    // results are concatenated after it, so this
    // level's folders come first; descendants are held
    // apart only so the `AllSubdirsMatched` check can
    // see them before the level's folders are returned.
    let mut descendants: Vec<Leftover> = Vec::new();
    for entry in &entries {
        if entry.kind != EntryKind::Directory {
            // Files, other kinds and links are neither
            // rated nor entered.
            continue;
        }
        if is_system_directory(entry, context.exclusions) {
            continue;
        }
        let mut node: Option<usize> = None;
        if !is_known_folder(&entry.path, context.exclusions)
            && let Some(mut leftover) = candidate(context, entry, directory, level)
        {
            if check_if_dir_is_still_used(&entry.path, &context.other_locations) {
                leftover.add_reason(ConfidenceReason::DirectoryStillUsed);
            }
            node = Some(added.len());
            added.push((item_name(&entry.name).to_owned(), leftover));
        }
        if level > 1 {
            continue;
        }
        let child = visit(context, &entry.path, level + 1);
        let child_leftovers = child.leftovers;
        if let Some(index) = node
            && let ReadOutcome::Found(child_entries) = &child.entries
            && !child_entries
                .iter()
                .any(|entry| entry.kind == EntryKind::File)
        {
            let subdirs: Vec<&DirectoryEntry> = child_entries
                .iter()
                .filter(|entry| matches!(entry.kind, EntryKind::Directory | EntryKind::Link))
                .collect();
            let all_matched = subdirs.is_empty()
                || subdirs.iter().all(|subdir| {
                    child_leftovers
                        .iter()
                        .any(|leftover| paths_equal(&leftover.location, &subdir.path))
                });
            if all_matched {
                added[index]
                    .1
                    .add_reason(ConfidenceReason::AllSubdirsMatched);
            }
        }
        descendants.extend(child_leftovers);
    }

    let mut named: Vec<NamedLeftover<'_>> = added
        .iter_mut()
        .map(|(name, leftover)| NamedLeftover {
            item_name: name,
            leftover,
        })
        .collect();
    test_for_similar_names(context.name, &context.other_apps, &mut named);
    let mut results: Vec<Leftover> = added.into_iter().map(|(_, leftover)| leftover).collect();
    results.extend(descendants);
    VisitOutcome {
        leftovers: results,
        entries: ReadOutcome::found(entries),
    }
}

/// Rate one folder against the target app, or `None`
/// when BCU's positive-record gate rejects it.
fn candidate(
    context: &Context<'_>,
    entry: &DirectoryEntry,
    parent_path: &str,
    level: i32,
) -> Option<Leftover> {
    let item = item_name(&entry.name);
    let similarity = match_string_to_product_name(context.name, context.publisher, item);
    let parent_is_known = is_known_folder(parent_path, context.exclusions);
    let records = generate_confidence(
        item,
        context.name,
        context.publisher,
        similarity,
        Some(parent_path),
        level,
        parent_is_known,
    );
    if !records.iter().any(|record| record.change > 0) {
        return None;
    }
    let mut leftover = Leftover::new(
        LeftoverKind::Folder,
        entry.path.clone(),
        context.target.id.clone(),
        records.iter().filter_map(|record| record.reason),
    );
    // The depth record has no reason; keep its total
    // separately, as in `Leftover::unnamed_score`.
    leftover.set_unnamed_score(
        records
            .iter()
            .filter(|record| record.reason.is_none())
            .map(|record| record.change)
            .sum(),
    );
    if QUESTIONABLE_DIRECTORY_NAMES
        .iter()
        .any(|listed| listed.eq_ignore_ascii_case(item))
    {
        leftover.add_reason(ConfidenceReason::QuestionableDirectoryName);
    }
    Some(leftover)
}

/// BCU's `IsSystemDirectory`: the system attribute,
/// below the Windows directory or the Downloads folder,
/// or a blacklisted name. The two prefix tests are
/// case-insensitive, as BCU's `OrdinalIgnoreCase`.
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

/// BCU's `IsKnownFolder`: the whole path equals a
/// known folder, case-insensitively, ignoring
/// surrounding quotes, spaces and separators.
fn is_known_folder(path: &str, exclusions: &DriveFolderExclusions) -> bool {
    exclusions
        .known_folders
        .iter()
        .any(|known| paths_equal(known, path))
}

/// BCU's `PathTools.PathsEqual`: trim quotes, spaces
/// and separators from both ends, then compare
/// case-insensitively. Empty paths never equal.
fn paths_equal(first: &str, second: &str) -> bool {
    let first = first.trim_matches(['"', ' ', '\\', '/']);
    let second = second.trim_matches(['"', ' ', '\\', '/']);
    !first.is_empty() && first.eq_ignore_ascii_case(second)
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

/// BCU's `GetNameWithoutExtension`:
/// `Path.GetFileNameWithoutExtension` on the entry's
/// name, so `archive.tar.gz` becomes `archive.tar`
/// and a leading dot is not an extension.
fn item_name(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}
