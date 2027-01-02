//! Compatibility flags left for the app's programs.
//!
//! Behaviour port of `AppCompatFlagScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/AppCompatFlagScanner.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. An unknown or blank install folder lists nothing.
//! 2. The four places are `Layers` and
//!    `Compatibility Assistant\Store` under
//!    `SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags`
//!    on the machine, then the same two on the current
//!    user. A place that is not there lists nothing; a
//!    place that could not be read is a problem, and
//!    the other places are still read.
//! 3. A value name is listed when it is at or below the
//!    install folder, by whole path parts, with
//!    `ExplicitConnection` (4). BCU used a plain prefix
//!    test (`StartsWith`), which also matches a sibling
//!    such as `C:\Apps\Acme2`; Phase 5 rule 4 forbids
//!    that, so the whole-segment test is used instead.
//!    Only the value names are read: the values
//!    themselves are not.
//! 4. A registry value's location is its key's full
//!    path and the value name joined by `\` (the key
//!    path alone for the default value).

use crate::path_is_at_or_below;
use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, ScanProblem};
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one AppCompatFlags search found: the leftovers,
/// and one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppCompatFlagsSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the AppCompatFlags values naming a program in
/// the target's install folder.
pub fn find_appcompat_flags(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
) -> AppCompatFlagsSearchResult {
    let Some(install_folder) = known_trimmed(&target.install_folder) else {
        return AppCompatFlagsSearchResult::default();
    };
    let mut result = AppCompatFlagsSearchResult::default();
    for hive in [RegistryHive::LocalMachine, RegistryHive::CurrentUser] {
        for subkey in [r"Layers", r"Compatibility Assistant\Store"] {
            let key = RegistryKeyPath {
                hive,
                view: RegistryView::View64,
                subpath: format!(
                    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\{subkey}"
                ),
            };
            match source.value_names(&key) {
                ReadOutcome::Found(names) => {
                    for value_name in names {
                        if path_is_at_or_below(&value_name, &install_folder) {
                            result.leftovers.push(Leftover::new(
                                LeftoverKind::RegistryValue,
                                value_location(&key.full_path(), &value_name),
                                target.app.id.clone(),
                                [ConfidenceReason::ExplicitConnection],
                            ));
                        }
                    }
                }
                ReadOutcome::NotThere => {}
                ReadOutcome::Unreadable { reason } => {
                    result
                        .problems
                        .push(ScanProblem::new("registry", key.full_path(), reason));
                }
            }
        }
    }
    result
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
