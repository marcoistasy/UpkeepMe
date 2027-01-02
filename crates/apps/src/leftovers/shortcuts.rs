//! Dead shortcuts: `.lnk` files whose target is gone
//! with the app.
//!
//! Behaviour port of `ShortcutJunk` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Misc/ShortcutJunk.cs`
//! and of `GenerateConfidence` in
//! `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceGenerators.cs`
//! (BCU, Apache-2.0), using the ports of those records
//! from steps 5b and 5a. The search takes the facts
//! step 5d kept in an [`AppSnapshot`] — the install
//! folder and the uninstaller's path are read from it,
//! never re-scanned — and reads only through
//! [`LeftoverFileSystem`] and [`ShortcutSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. The `.lnk` files are collected first, from the
//!    roots the caller supplies: the Start Menu folders
//!    (BCU's `CSIDL_PROGRAMS` and
//!    `CSIDL_COMMON_PROGRAMS`) recursively, and the
//!    Desktop folders (`CSIDL_DESKTOPDIRECTORY` and
//!    `CSIDL_COMMON_DESKTOPDIRECTORY`) at the top level
//!    only. The same file found through two roots is
//!    collected once, and links are never entered.
//! 2. A shortcut whose target cannot be read, is not
//!    there, is empty, or lies in the Windows folder is
//!    dropped. A target that could not be read is also
//!    reported as a problem, so the gap stays visible
//!    instead of reading as "no shortcuts". BCU
//!    swallowed the read failure; the Phase 5 rules
//!    forbid reporting a failed read as empty.
//! 3. A shortcut counts only when its target is at or
//!    below the app's own install folder, or is the
//!    uninstaller's file itself, compared by whole path
//!    parts. BCU tested a plain substring (`Contains`),
//!    so `C:\Apps\Acme2` matched `C:\Apps\Acme`; Phase 5
//!    rule 4 forbids that, and this step's rule 2 says
//!    "only". BCU's third branch — a target inside the
//!    uninstaller's folder — and its Steam branch — a
//!    target mentioning the app's numeric ID and
//!    "steam" — are not ported, for the same reason:
//!    neither is the app's own folder or its uninstaller.
//! 4. Each kept shortcut gets `ExplicitConnection` (4).
//!    When another app's install folder or uninstaller
//!    is the same place, it also gets
//!    `DirectoryStillUsed` (-7), as BCU's
//!    `GetLinksPointingToLocation` adds it when the
//!    target is not safe. Then the shortcut's own name
//!    is rated with `generate_confidence_for_name` at
//!    level 0 (BCU's two-argument `GenerateConfidence`);
//!    a name that does not match adds nothing, and the
//!    shortcut stays listed on the `ExplicitConnection`
//!    alone, as in BCU, whose "remove if confidence is
//!    empty" pass can never drop a shortcut that already
//!    has one.
//! 5. A shortcut file that itself sits in the Windows
//!    folder, when the caller supplied one, is listed
//!    with `tickable` cleared: `safety` refuses paths
//!    in that folder. Without a Windows folder there is
//!    nothing to judge, so the item stays tickable here
//!    and is judged again before any removal.
//!
//! Stricter than BCU, and required by this step:
//! - the whole-path comparisons above (limit 3);
//! - an unreadable root is a problem, not an empty
//!   collection (limit 2's counterpart in `Setup`).
//!
//! BCU's check that a target is outside UpkeepMe's own
//! app location is not ported: the snapshot keeps no
//! such location.

use crate::path_is_at_or_below;
use crate::{EntryKind, LeftoverFileSystem, ReadOutcome, ScanProblem, ShortcutSource};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};
use upkeepme_core::name_match::generate_confidence_for_name;

use super::before::AppSnapshot;

/// One folder to collect `.lnk` files from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutRoot {
    pub path: String,
    /// Search subfolders as well, as BCU does for the
    /// Start Menu folders. Desktop roots are top-level
    /// only.
    pub recursive: bool,
}

/// What one shortcut search found: the leftovers, and
/// one problem per root or shortcut that could not be
/// read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShortcutSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find dead shortcuts for `target` under `roots`.
/// `others` supply the still-used penalty. `windows_directory`,
/// when supplied, excludes targets inside it and clears
/// the tick box for shortcut files inside it.
pub fn find_shortcuts(
    fs: &dyn LeftoverFileSystem,
    shortcuts: &dyn ShortcutSource,
    roots: &[ShortcutRoot],
    target: &AppSnapshot,
    others: &[AppSnapshot],
    windows_directory: Option<&str>,
) -> ShortcutSearchResult {
    let mut collector = Collector {
        fs,
        shortcuts,
        windows_directory,
        collected: Vec::new(),
        seen: Vec::new(),
        problems: Vec::new(),
    };
    for root in roots {
        collector.collect_root(root);
    }
    let problems = collector.problems;
    let collected = collector.collected;
    let Some(install_folder) = known_trimmed(&target.install_folder) else {
        return ShortcutSearchResult {
            leftovers: Vec::new(),
            problems,
        };
    };
    let uninstaller_path = known_trimmed(&target.uninstaller_path);
    let (name, publisher) = display_name_and_publisher(&target.app);
    let mut leftovers = Vec::new();
    for (link, target_path) in collected {
        let in_install_folder = path_is_at_or_below(&target_path, &install_folder);
        let at_uninstaller = uninstaller_path
            .as_deref()
            .is_some_and(|uninstaller| paths_equal(&target_path, uninstaller));
        if !in_install_folder && !at_uninstaller {
            continue;
        }
        let mut reasons = vec![ConfidenceReason::ExplicitConnection];
        if still_used(target, others, in_install_folder, at_uninstaller) {
            reasons.push(ConfidenceReason::DirectoryStillUsed);
        }
        let mut leftover = Leftover::new(LeftoverKind::File, link, target.app.id.clone(), reasons);
        let records =
            generate_confidence_for_name(shortcut_stem(&leftover.location), name, publisher);
        for record in &records {
            if let Some(reason) = record.reason {
                leftover.add_reason(reason);
            }
        }
        leftover.set_unnamed_score(
            records
                .iter()
                .filter(|record| record.reason.is_none())
                .map(|record| record.change)
                .sum(),
        );
        if under_windows(&leftover.location, windows_directory) {
            leftover.set_tickable(false);
        }
        leftovers.push(leftover);
    }
    ShortcutSearchResult {
        leftovers,
        problems,
    }
}

/// The `.lnk` files collected so far, as `(link,
/// target)` pairs, keeping only the first spelling of
/// each file.
struct Collector<'a> {
    fs: &'a dyn LeftoverFileSystem,
    shortcuts: &'a dyn ShortcutSource,
    windows_directory: Option<&'a str>,
    collected: Vec<(String, String)>,
    seen: Vec<String>,
    problems: Vec<ScanProblem>,
}

impl Collector<'_> {
    fn collect_root(&mut self, root: &ShortcutRoot) {
        self.collect_folder(&root.path, root.recursive);
    }

    fn collect_folder(&mut self, folder: &str, recursive: bool) {
        let entries = match self.fs.list_folder(folder) {
            ReadOutcome::Found(entries) => entries,
            ReadOutcome::NotThere => return,
            ReadOutcome::Unreadable { reason } => {
                self.problems
                    .push(ScanProblem::new("files", folder.to_owned(), reason));
                return;
            }
        };
        for entry in entries {
            if entry.kind == EntryKind::Directory {
                if recursive {
                    self.collect_folder(&entry.path, recursive);
                }
                continue;
            }
            if entry.kind != EntryKind::File || !entry.name.to_lowercase().ends_with(".lnk") {
                continue;
            }
            if self.seen.iter().any(|kept| paths_equal(kept, &entry.path)) {
                continue;
            }
            self.seen.push(entry.path.clone());
            match self.shortcuts.resolve(&entry.path) {
                ReadOutcome::Found(target) => {
                    if target.trim().is_empty() || under_windows(&target, self.windows_directory) {
                        continue;
                    }
                    self.collected.push((entry.path, target));
                }
                ReadOutcome::NotThere => {}
                ReadOutcome::Unreadable { reason } => {
                    self.problems
                        .push(ScanProblem::new("files", entry.path.clone(), reason));
                }
            }
        }
    }
}

/// Whether another app claims the same install folder or
/// the same uninstaller file as the branch that matched,
/// as BCU's `GetLinksPointingToLocation` tests the
/// selector value for equality against the other
/// uninstallers.
fn still_used(
    target: &AppSnapshot,
    others: &[AppSnapshot],
    in_install_folder: bool,
    at_uninstaller: bool,
) -> bool {
    others
        .iter()
        .filter(|other| other.app.id != target.app.id)
        .any(|other| {
            (in_install_folder
                && known_trimmed(&target.install_folder)
                    .zip(known_trimmed(&other.install_folder))
                    .is_some_and(|(mine, theirs)| paths_equal(&mine, &theirs)))
                || (at_uninstaller
                    && known_trimmed(&target.uninstaller_path)
                        .zip(known_trimmed(&other.uninstaller_path))
                        .is_some_and(|(mine, theirs)| paths_equal(&mine, &theirs)))
        })
}

/// The display name and publisher as trimmed text, or
/// empty when unknown: `generate_confidence_for_name`
/// then matches nothing, and the explicit connection
/// alone carries the item, as in BCU.
fn display_name_and_publisher(app: &upkeepme_core::app::App) -> (&str, &str) {
    let name = app
        .name
        .as_known()
        .map(|value: &String| value.trim())
        .unwrap_or("");
    let publisher = app
        .publisher
        .as_known()
        .map(|value: &String| value.trim())
        .unwrap_or("");
    (name, publisher)
}

/// The known value, trimmed, when it is non-empty.
fn known_trimmed(value: &upkeepme_core::app::KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Whether `path` is at or below the Windows directory,
/// when the caller supplied it.
fn under_windows(path: &str, windows_directory: Option<&str>) -> bool {
    windows_directory.is_some_and(|windows| path_is_at_or_below(path, windows))
}

/// `PathTools.PathsEqual`: trim quotes, spaces and
/// separators from both ends, then compare
/// case-insensitively. Empty paths never equal.
fn paths_equal(first: &str, second: &str) -> bool {
    let first = first.trim_matches(['"', ' ', '\\', '/']);
    let second = second.trim_matches(['"', ' ', '\\', '/']);
    !first.is_empty() && first.eq_ignore_ascii_case(second)
}

/// The shortcut's file name without its extension, as
/// BCU's `Path.GetFileNameWithoutExtension`.
fn shortcut_stem(path: &str) -> &str {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}
