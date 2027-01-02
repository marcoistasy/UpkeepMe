//! Event Log sources left for the app.
//!
//! Behaviour port of `EventLogScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/EventLogScanner.cs`,
//! of `MatchStringToProductName` in
//! `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceGenerators.cs`
//! and of `SubPathIsInsideBasePath` in
//! `ref/bcu/source/KlocTools/Tools/PathTools.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e) and reuses the
//! step 5b port of the name match.
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. An unknown or blank install folder lists nothing.
//!    A name that does not match (see limit 2) is
//!    never listed, whatever its value says.
//! 2. The subkeys of
//!    `SYSTEM\CurrentControlSet\Services\EventLog\Application`
//!    on the machine are rated with
//!    `match_string_to_product_name`; only a result
//!    from 0 to 2 inclusive counts (BCU's `m >= 0 &&
//!    m < 3`). A key that is not there lists nothing; a
//!    key that could not be read is a problem, and the
//!    search stops there, as BCU's `using` block ends.
//! 3. A listed key needs a text `EventMessageFile`
//!    value whose folder is strictly below the app's
//!    install folder, by whole path parts: BCU passes
//!    `includeExactMatch: false`, so a program sitting
//!    directly in the install folder does not count.
//!    Only text values can match, as with `GetStringSafe`
//!    in step 5i. A value that is not there, that is
//!    not text, or that names no folder (a bare file
//!    name) lists nothing; a value that could not be
//!    read is a problem and the other subkeys are still
//!    read.
//! 4. A listed key gets `ProductNamePerfectMatch` (2),
//!    whatever the match result was (BCU's comment:
//!    "Already matched names above"), plus
//!    `DirectoryStillUsed` (-7) when another app's
//!    install folder strictly contains the message
//!    file's folder, by the same test as limit 3.

use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, RegistryValueData, ScanProblem};
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};
use upkeepme_core::name_match::match_string_to_product_name;

use super::before::AppSnapshot;

/// What one EventLog search found: the leftovers, and
/// one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventLogSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the EventLog application sources for `target`
/// whose `EventMessageFile` lies below its install
/// folder. `others` supply the still-used penalty.
pub fn find_event_log(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
    others: &[AppSnapshot],
) -> EventLogSearchResult {
    let Some(install_folder) = known_trimmed(&target.install_folder) else {
        return EventLogSearchResult::default();
    };
    let parent = RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: r"SYSTEM\CurrentControlSet\Services\EventLog\Application".to_owned(),
    };
    let names = match source.subkeys(&parent) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return EventLogSearchResult::default(),
        ReadOutcome::Unreadable { reason } => {
            return EventLogSearchResult {
                leftovers: Vec::new(),
                problems: vec![ScanProblem::new("registry", parent.full_path(), reason)],
            };
        }
    };
    let name = target
        .app
        .name
        .as_known()
        .map(|value: &String| value.trim())
        .unwrap_or_default()
        .to_owned();
    let publisher = target
        .app
        .publisher
        .as_known()
        .map(|value: &String| value.trim())
        .unwrap_or_default()
        .to_owned();
    let other_locations: Vec<String> = others
        .iter()
        .filter(|other| other.app.id != target.app.id)
        .filter_map(|other| known_trimmed(&other.install_folder))
        .collect();
    let mut result = EventLogSearchResult::default();
    for subkey_name in names {
        let similarity = match_string_to_product_name(&name, &publisher, &subkey_name);
        if !(0..3).contains(&similarity) {
            continue;
        }
        let key = child_key(&parent, &subkey_name);
        let value = match source.read_value(&key, Some("EventMessageFile")) {
            ReadOutcome::Found(value) => value,
            ReadOutcome::NotThere => continue,
            ReadOutcome::Unreadable { reason } => {
                result.problems.push(ScanProblem::new(
                    "registry",
                    value_location(&key.full_path(), "EventMessageFile"),
                    reason,
                ));
                continue;
            }
        };
        let RegistryValueData::Text(text) = value.data else {
            continue;
        };
        let Some(folder) = parent_of(&text) else {
            continue;
        };
        if !path_is_strictly_below(folder, &install_folder) {
            continue;
        }
        let mut reasons = vec![ConfidenceReason::ProductNamePerfectMatch];
        if other_locations
            .iter()
            .any(|location| path_is_strictly_below(folder, location))
        {
            reasons.push(ConfidenceReason::DirectoryStillUsed);
        }
        result.leftovers.push(Leftover::new(
            LeftoverKind::RegistryKey,
            key.full_path(),
            target.app.id.clone(),
            reasons,
        ));
    }
    result
}

fn child_key(parent: &RegistryKeyPath, name: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive: parent.hive,
        view: parent.view,
        subpath: format!("{}\\{name}", parent.subpath.trim_end_matches('\\')),
    }
}

/// Whether `path` is strictly below `prefix` (not the
/// prefix itself), comparing whole segments
/// case-insensitively.
fn path_is_strictly_below(path: &str, prefix: &str) -> bool {
    fn segments(value: &str) -> Vec<&str> {
        value
            .trim_matches(['\\', '/', '"', ' '])
            .split(['\\', '/'])
            .filter(|segment| !segment.is_empty())
            .collect()
    }
    let path = segments(path);
    let prefix = segments(prefix);
    !prefix.is_empty()
        && prefix.len() < path.len()
        && prefix
            .iter()
            .zip(&path)
            .all(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// The folder part of a filesystem path, or `None` for
/// a bare file name, as `Path.GetDirectoryName` returns
/// an empty string there.
fn parent_of(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let index = trimmed.rfind(['\\', '/'])?;
    (!trimmed[..index].is_empty()).then_some(&trimmed[..index])
}

/// A registry value's location: its key's full path
/// and the value name joined by `\` (the key path alone
/// for the default value).
fn value_location(key: &str, value_name: &str) -> String {
    if value_name.is_empty() {
        key.to_owned()
    } else {
        format!("{key}\\{value_name}")
    }
}

/// The known value, trimmed, when it is non-empty.
fn known_trimmed(value: &KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}
