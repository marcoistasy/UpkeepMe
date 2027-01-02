//! Heap-leak diagnoses left for the app's programs.
//!
//! Behaviour port of `HeapLeakDetectionScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/HeapLeakDetectionScanner.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. The subkeys of
//!    `SOFTWARE\Microsoft\RADAR\HeapLeakDetection\DiagnosedApplications`
//!    on the machine are looked up by file name, case-
//!    insensitively, keeping the spelling stored in the
//!    registry. A key that is not there lists nothing; a
//!    key that could not be read is a problem.
//! 2. With no known executables (BCU's `SortedExecutables`
//!    is null or empty, as noted in step 5d) nothing is
//!    listed.
//! 3. Each executable is matched by its file name only
//!    (`Path.GetFileName`), so a snapshot entry that is
//!    a full path and one that is a bare name behave
//!    alike. An entry with no file name (blank, or
//!    ending in a separator) never matches.
//! 4. A match is listed once, under the stored spelling
//!    of the subkey, with `ExplicitConnection` (4).

use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, ScanProblem};
use std::collections::HashMap;
use upkeepme_core::app::{RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one HeapLeakDetection search found: the
/// leftovers, and one problem per place that could not
/// be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HeapLeakDetectionSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the DiagnosedApplications keys naming one of
/// the target's executables.
pub fn find_heap_leak_detection(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
) -> HeapLeakDetectionSearchResult {
    let Some(executables) = target.executables.as_known() else {
        return HeapLeakDetectionSearchResult::default();
    };
    if executables.is_empty() {
        return HeapLeakDetectionSearchResult::default();
    }
    let key = RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: r"SOFTWARE\Microsoft\RADAR\HeapLeakDetection\DiagnosedApplications".to_owned(),
    };
    let names = match source.subkeys(&key) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return HeapLeakDetectionSearchResult::default(),
        ReadOutcome::Unreadable { reason } => {
            return HeapLeakDetectionSearchResult {
                leftovers: Vec::new(),
                problems: vec![ScanProblem::new("registry", key.full_path(), reason)],
            };
        }
    };
    let mut lookup: HashMap<String, String> = HashMap::new();
    for name in names {
        lookup
            .entry(name.to_lowercase())
            .or_insert_with(|| name.to_owned());
    }
    let mut leftovers = Vec::new();
    let mut seen: Vec<String> = Vec::new();
    for executable in executables {
        let Some(file_name) = file_name(executable) else {
            continue;
        };
        let Some(stored) = lookup.get(&file_name.to_lowercase()) else {
            continue;
        };
        if seen
            .iter()
            .any(|seen_name| seen_name.eq_ignore_ascii_case(stored))
        {
            continue;
        }
        seen.push(stored.clone());
        leftovers.push(Leftover::new(
            LeftoverKind::RegistryKey,
            format!("{}\\{stored}", key.full_path()),
            target.app.id.clone(),
            [ConfidenceReason::ExplicitConnection],
        ));
    }
    HeapLeakDetectionSearchResult {
        leftovers,
        problems: Vec::new(),
    }
}

/// The file name of a path, or `None` when the path has
/// no file name, as `Path.GetFileName` returns an empty
/// string there.
fn file_name(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let name = trimmed.rsplit(['\\', '/']).next().unwrap_or("");
    (!name.is_empty()).then_some(name)
}
