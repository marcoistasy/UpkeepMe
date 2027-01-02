//! Prefetch files: Windows' small records of programs
//! that ran.
//!
//! Behaviour port of `PrefetchScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Drive/PrefetchScanner.cs`
//! (BCU, Apache-2.0). The search takes the names of the
//! app's `.exe` files from the facts step 5d kept in an
//! [`AppSnapshot`] (`SortedExecutables` in BCU), and
//! reads the Prefetch folder only through
//! [`LeftoverFileSystem`] (step 5e). The caller passes
//! the Windows folder's `Prefetch` folder.
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. Only entries ending in `.pf` (case-insensitively)
//!    are considered. The program name is the file name
//!    up to the *last* `-`; when there is no `-`, or the
//!    part before it does not end in `.exe`
//!    (case-insensitively), the entry is ignored, so
//!    `ACME.EXE-BACKUP-123.pf` is not a record for
//!    `Acme.exe`. Files are taken from the top level
//!    only.
//! 2. The target's executable names are their file
//!    names, lowercased. A hit is a Prefetch file whose
//!    program name equals one of them. Hits come in the
//!    target's executable order, not the folder's order.
//!    A file that matches twice (a duplicated executable
//!    name) is listed once.
//! 3. Each hit gets `ExplicitConnection` (4). When
//!    another app also has an executable with the same
//!    file name, case-insensitively, it also gets
//!    `UsedBySimilarNamedApp` (-2).
//! 4. A Prefetch folder that is not there lists nothing;
//!    one that could not be read is a problem, not an
//!    empty result. BCU swallowed both; the Phase 5
//!    rules forbid reporting a failed read as empty.
//! 5. Every hit is listed with `tickable` cleared: the
//!    Prefetch folder is by definition inside the Windows
//!    folder, which `safety` refuses to remove.
//!
//! An unknown or empty executable list lists nothing:
//! the snapshot's "unknown" is not a failed read of the
//! Prefetch folder, and there is no name to match on.

use crate::{EntryKind, LeftoverFileSystem, ReadOutcome, ScanProblem};
use std::path::Path;
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one prefetch search found: the leftovers, and
/// one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PrefetchSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find Prefetch files for `target` in `prefetch_dir`.
/// `others` supply the shared-program-name penalty.
pub fn find_prefetch(
    fs: &dyn LeftoverFileSystem,
    prefetch_dir: &str,
    target: &AppSnapshot,
    others: &[AppSnapshot],
) -> PrefetchSearchResult {
    let Some(executables) = target.executables.as_known() else {
        return PrefetchSearchResult::default();
    };
    let target_names: Vec<String> = executables
        .iter()
        .filter_map(|name| file_name(name))
        .filter(|name| !name.is_empty())
        .map(|name| name.to_lowercase())
        .collect();
    if target_names.is_empty() {
        return PrefetchSearchResult::default();
    }
    let entries = match fs.list_folder(prefetch_dir) {
        ReadOutcome::Found(entries) => entries,
        ReadOutcome::NotThere => return PrefetchSearchResult::default(),
        ReadOutcome::Unreadable { reason } => {
            return PrefetchSearchResult {
                leftovers: Vec::new(),
                problems: vec![ScanProblem::new("files", prefetch_dir.to_owned(), reason)],
            };
        }
    };
    // Program name (lowercased) to every file for it, in
    // the order the folder listing gave them.
    let mut by_program: Vec<(String, Vec<String>)> = Vec::new();
    for entry in entries {
        if entry.kind != EntryKind::File || !entry.name.to_lowercase().ends_with(".pf") {
            continue;
        }
        let Some(program) = program_name(&entry.name) else {
            continue;
        };
        match by_program.iter_mut().find(|(name, _)| *name == program) {
            Some((_, paths)) => paths.push(entry.path),
            None => by_program.push((program, vec![entry.path])),
        }
    }
    let used_by_others: Vec<String> = others
        .iter()
        .filter(|other| other.app.id != target.app.id)
        .filter_map(|other| other.executables.as_known())
        .flat_map(|names| names.iter().filter_map(|name| file_name(name)))
        .filter(|name| !name.is_empty())
        .map(|name| name.to_lowercase())
        .collect();
    let mut leftovers: Vec<Leftover> = Vec::new();
    for name in &target_names {
        let Some((_, paths)) = by_program.iter().find(|(program, _)| program == name) else {
            continue;
        };
        for path in paths {
            if leftovers.iter().any(|leftover| leftover.location == *path) {
                continue;
            }
            let mut reasons = vec![ConfidenceReason::ExplicitConnection];
            if used_by_others.contains(name) {
                reasons.push(ConfidenceReason::UsedBySimilarNamedApp);
            }
            let mut leftover = Leftover::new(
                LeftoverKind::File,
                path.clone(),
                target.app.id.clone(),
                reasons,
            );
            // Inside the Windows folder: `safety`
            // refuses it, so there is no tick box.
            leftover.set_tickable(false);
            leftovers.push(leftover);
        }
    }
    PrefetchSearchResult {
        leftovers,
        problems: Vec::new(),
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

/// BCU's `Select` over a Prefetch file name: the part
/// before the last `-`, lowercased, when it ends in
/// `.exe`; otherwise `None`.
fn program_name(file_name: &str) -> Option<String> {
    let cut = file_name.rfind('-')?;
    let prefix = &file_name[..cut];
    if prefix.to_lowercase().ends_with(".exe") {
        Some(prefix.to_lowercase())
    } else {
        None
    }
}
