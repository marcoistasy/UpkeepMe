//! Debug-tracing keys left for the app's programs.
//!
//! Behaviour port of `DebugTracingScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/DebugTracingScanner.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. An unknown or blank install folder lists nothing.
//!    BCU also computes the part of the install folder
//!    below its root (`Path.GetPathRoot`) and lists
//!    nothing when the folder has no root or nothing
//!    below it; the computed part is never used after
//!    that guard, and this port keeps the guard only.
//! 2. With no known executables (BCU's `SortedExecutables`
//!    is null) nothing is listed.
//! 3. The subkeys of `SOFTWARE\Microsoft\Tracing` on the
//!    machine that end with `_RASAPI32` or `_RASMANCS`
//!    (ordinal, as BCU) are grouped by the part before
//!    their last `_`, in the order first seen. A key
//!    with no `_`, or with `_` first, has an empty or
//!    absent prefix and never matches.
//! 4. A group is listed when its prefix equals, case-
//!    insensitively, one of the executables' file names
//!    without extension (`Path.GetFileNameWithoutExtension`).
//!    Every key in the group is listed with
//!    `ExplicitConnection` (4).
//! 5. A key that is not there lists nothing; a key that
//!    could not be read is a problem.

use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, ScanProblem};
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one DebugTracing search found: the leftovers,
/// and one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DebugTracingSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the `_RASAPI32` and `_RASMANCS` Tracing keys
/// naming one of the target's executables.
pub fn find_debug_tracing(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
) -> DebugTracingSearchResult {
    let Some(install_folder) = known_trimmed(&target.install_folder) else {
        return DebugTracingSearchResult::default();
    };
    if unrooted_location(&install_folder).is_none() {
        return DebugTracingSearchResult::default();
    }
    let Some(executables) = target.executables.as_known() else {
        return DebugTracingSearchResult::default();
    };
    if executables.is_empty() {
        return DebugTracingSearchResult::default();
    }
    let key = RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: r"SOFTWARE\Microsoft\Tracing".to_owned(),
    };
    let names = match source.subkeys(&key) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return DebugTracingSearchResult::default(),
        ReadOutcome::Unreadable { reason } => {
            return DebugTracingSearchResult {
                leftovers: Vec::new(),
                problems: vec![ScanProblem::new("registry", key.full_path(), reason)],
            };
        }
    };
    let exe_stems: Vec<String> = executables
        .iter()
        .filter_map(|executable| file_stem(executable))
        .collect();
    // Group by the prefix before the last `_`, in the
    // order each prefix is first seen.
    let mut groups: Vec<(&str, Vec<&str>)> = Vec::new();
    for name in &names {
        if !(name.ends_with("_RASAPI32") || name.ends_with("_RASMANCS")) {
            continue;
        }
        let Some(index) = name.rfind('_') else {
            continue;
        };
        if index == 0 {
            continue;
        }
        let prefix = &name[..index];
        match groups
            .iter_mut()
            .find(|(group_prefix, _)| *group_prefix == prefix)
        {
            Some((_, members)) => members.push(name.as_str()),
            None => groups.push((prefix, vec![name.as_str()])),
        }
    }
    let mut leftovers = Vec::new();
    for (prefix, members) in groups {
        if !exe_stems
            .iter()
            .any(|stem| stem.eq_ignore_ascii_case(prefix))
        {
            continue;
        }
        for name in members {
            leftovers.push(Leftover::new(
                LeftoverKind::RegistryKey,
                format!("{}\\{name}", key.full_path()),
                target.app.id.clone(),
                [ConfidenceReason::ExplicitConnection],
            ));
        }
    }
    DebugTracingSearchResult {
        leftovers,
        problems: Vec::new(),
    }
}

/// The part of a Windows path below its root (the
/// drive root `C:\`, or the UNC root `\\server\share\`),
/// or `None` when the path has no root or nothing but
/// whitespace below it — BCU's guard in both scanners
/// that compute it.
fn unrooted_location(path: &str) -> Option<&str> {
    let rest = if path.len() >= 2
        && path.as_bytes()[1] == b':'
        && path.as_bytes()[0].is_ascii_alphabetic()
    {
        // A drive path: the root is `C:\` with a
        // separator, or `C:` without one.
        if path.len() >= 3 && matches!(path.as_bytes()[2], b'\\' | b'/') {
            &path[3..]
        } else {
            &path[2..]
        }
    } else if path.starts_with("\\\\") {
        let after_unc = path.strip_prefix("\\\\")?;
        // A UNC path: the root covers `\\server\share\`.
        let first = after_unc.find(['\\', '/'])?;
        let second = after_unc[first + 1..]
            .find(['\\', '/'])
            .map(|index| index + first + 1)?;
        &path[second + 1..]
    } else {
        return None;
    };
    (!rest.trim().is_empty()).then_some(rest)
}

/// The file name of a path without its last extension,
/// or `None` when the path has no file name, as
/// `Path.GetFileNameWithoutExtension` behaves.
fn file_stem(path: &str) -> Option<String> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let name = trimmed.rsplit(['\\', '/']).next().unwrap_or("");
    if name.is_empty() {
        return None;
    }
    let stem = match name.rfind('.') {
        Some(index) if index > 0 => &name[..index],
        _ => name,
    };
    (!stem.is_empty()).then(|| stem.to_owned())
}

/// The known value, trimmed, when it is non-empty.
fn known_trimmed(value: &KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}
