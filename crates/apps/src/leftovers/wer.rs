//! WER reports: Windows' small error records for
//! programs that crashed.
//!
//! Behaviour port of `WerScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Drive/WerScanner.cs`
//! (BCU, Apache-2.0). The search takes the names of the
//! app's `.exe` files from the facts step 5d kept in an
//! [`AppSnapshot`] (`SortedExecutables` in BCU), and
//! reads the report archives only through
//! [`LeftoverFileSystem`] (step 5e). The caller passes
//! the archives: `Microsoft\Windows\WER\ReportArchive`
//! and `ReportQueue` under both the common and the
//! current user's AppData folders.
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. The archives' immediate subfolders are the
//!    report folders. A subfolder is skipped when the
//!    last `AppCrash_` (case-insensitively) is at the
//!    start or not there, when the name between that
//!    label and the next `_` is one character or less
//!    (including when there is no next `_`), or when no
//!    target executable's file name starts with that
//!    name, case-insensitively.
//! 2. Each match gets `ExplicitConnection` (4) and is
//!    listed as a folder. BCU adds no penalty for a
//!    shared program name; this step's rule 3 requires
//!    one: when another app has an executable whose
//!    file name also starts with the report's program
//!    name, the item also gets
//!    `UsedBySimilarNamedApp` (-2), by the same prefix
//!    test BCU uses for the target.
//! 3. An archive that is not there lists nothing; one
//!    that could not be read is a problem, and the
//!    other archives are still searched. BCU read the
//!    archives once, at setup, and swallowed the
//!    failure; the Phase 5 rules forbid reporting a
//!    failed read as empty.
//! 4. A report folder that itself sits in the Windows
//!    folder, when the caller supplied one, is listed
//!    with `tickable` cleared: `safety` refuses paths
//!    in that folder.
//!
//! Files and links in an archive are not report
//! folders, and links are never entered. An unknown or
//! empty executable list lists nothing: the snapshot's
//! "unknown" is not a failed read of the archives, and
//! there is no name to match on.

use crate::path_is_at_or_below;
use crate::{EntryKind, LeftoverFileSystem, ReadOutcome, ScanProblem};
use std::path::Path;
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

const CRASH_LABEL: &str = "AppCrash_";

/// What one WER search found: the leftovers, and one
/// problem per archive that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WerSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find WER report folders for `target` in `archives`.
/// `others` supply the shared-program-name penalty.
/// `windows_directory`, when supplied, clears the tick
/// box for a report folder inside it.
pub fn find_wer_reports(
    fs: &dyn LeftoverFileSystem,
    archives: &[String],
    target: &AppSnapshot,
    others: &[AppSnapshot],
    windows_directory: Option<&str>,
) -> WerSearchResult {
    let Some(executables) = target.executables.as_known() else {
        return WerSearchResult::default();
    };
    let target_names: Vec<String> = executables
        .iter()
        .filter_map(|name| file_name(name))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    if target_names.is_empty() {
        return WerSearchResult::default();
    }
    let other_names: Vec<String> = others
        .iter()
        .filter(|other| other.app.id != target.app.id)
        .filter_map(|other| other.executables.as_known())
        .flat_map(|names| names.iter().filter_map(|name| file_name(name)))
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect();
    let mut leftovers = Vec::new();
    let mut problems = Vec::new();
    for archive in archives {
        let entries = match fs.list_folder(archive) {
            ReadOutcome::Found(entries) => entries,
            ReadOutcome::NotThere => continue,
            ReadOutcome::Unreadable { reason } => {
                problems.push(ScanProblem::new("files", archive.clone(), reason));
                continue;
            }
        };
        for entry in entries {
            if entry.kind != EntryKind::Directory {
                continue;
            }
            let Some(program) = report_program_name(&entry.path) else {
                continue;
            };
            if !target_names
                .iter()
                .any(|name| starts_with_ci(name, &program))
            {
                continue;
            }
            let mut reasons = vec![ConfidenceReason::ExplicitConnection];
            if other_names
                .iter()
                .any(|name| starts_with_ci(name, &program))
            {
                reasons.push(ConfidenceReason::UsedBySimilarNamedApp);
            }
            let mut leftover = Leftover::new(
                LeftoverKind::Folder,
                entry.path,
                target.app.id.clone(),
                reasons,
            );
            if windows_directory
                .is_some_and(|windows| path_is_at_or_below(&leftover.location, windows))
            {
                leftover.set_tickable(false);
            }
            leftovers.push(leftover);
        }
    }
    WerSearchResult {
        leftovers,
        problems,
    }
}

/// The file name of `name`, without any folder. The
/// snapshot already keeps bare file names; this only
/// guards a path that slipped in.
fn file_name(name: &str) -> Option<&str> {
    Path::new(name)
        .file_name()
        .and_then(|file_name| file_name.to_str())
}

/// BCU's `LastIndexOf` / `IndexOf` parse of a report
/// folder path: the text after the last `AppCrash_`
/// and before the next `_`, when that text is longer
/// than one character. The label match is
/// case-insensitive, and the start must not be 0.
fn report_program_name(path: &str) -> Option<String> {
    let index = last_index_ci(path, CRASH_LABEL)?;
    if index == 0 {
        return None;
    }
    let start = index + CRASH_LABEL.len();
    let end = path[start..].find('_')? + start;
    let program = &path[start..end];
    if program.chars().count() <= 1 {
        return None;
    }
    Some(program.to_owned())
}

/// Whether `text` starts with `prefix`, case-insensitively.
fn starts_with_ci(text: &str, prefix: &str) -> bool {
    text.len() >= prefix.len() && text[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// The last byte index of `needle` in `text`,
/// case-insensitively, or `None`.
fn last_index_ci(text: &str, needle: &str) -> Option<usize> {
    if needle.is_empty() || text.len() < needle.len() {
        return None;
    }
    (0..=text.len() - needle.len()).rev().find(|index| {
        text.is_char_boundary(*index)
            && text[*index..*index + needle.len()].eq_ignore_ascii_case(needle)
    })
}
