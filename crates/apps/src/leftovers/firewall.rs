//! Firewall rules left for the app's programs.
//!
//! Behaviour port of `FirewallRuleScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/FirewallRuleScanner.cs`
//! and of `TryGetValueNames` and `GetStringSafe` in
//! `ref/bcu/source/KlocTools/Extensions/RegistryKeyExtensions.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. An unknown or blank install folder lists nothing.
//! 2. The values under
//!    `SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules`
//!    on the machine are firewall rules written as
//!    `|...|App=<program path>|...|`. Only text values
//!    are read: BCU's `GetStringSafe` returns the
//!    value's text up to the first NUL character, and
//!    a non-text value can never carry an `|App=` field.
//!    A value that is not there, or that cannot be
//!    parsed, is skipped, never a problem.
//! 3. The `|App=` field is found case-insensitively;
//!    the field ends at the next `|` and must be
//!    non-empty. A value with no marker, no closing
//!    `|` or an empty field lists nothing.
//! 4. The program path is expanded with `%NAME%`
//!    environment variables through the `env_lookup`
//!    the caller supplies (BCU called
//!    `Environment.ExpandEnvironmentVariables`); an
//!    unknown variable is left as written.
//! 5. The rule counts only when the expanded program
//!    path is inside the app's own folder, by whole
//!    path parts (Phase 5 rule 4; BCU's plain
//!    `StartsWith` also matched a sibling such as
//!    `C:\Apps\Acme2`). The listed item is the
//!    registry value, with `ExplicitConnection` (4).
//! 6. A key that is not there lists nothing; a key or
//!    a value that could not be read is a problem,
//!    and the other values are still read.

use crate::directory::expand_icon_variables;
use crate::path_is_at_or_below;
use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, RegistryValueData, ScanProblem};
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one FirewallRules search found: the leftovers,
/// and one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FirewallRuleSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the firewall rules naming a program inside the
/// target's install folder. `env_lookup` resolves
/// `%NAME%` variables in a rule's program path, as
/// BCU's `Environment.ExpandEnvironmentVariables` did.
pub fn find_firewall_rules(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
    env_lookup: &dyn Fn(&str) -> Option<String>,
) -> FirewallRuleSearchResult {
    let Some(install_folder) = known_trimmed(&target.install_folder) else {
        return FirewallRuleSearchResult::default();
    };
    let key = RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules"
            .to_owned(),
    };
    let names = match source.value_names(&key) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return FirewallRuleSearchResult::default(),
        ReadOutcome::Unreadable { reason } => {
            return FirewallRuleSearchResult {
                leftovers: Vec::new(),
                problems: vec![ScanProblem::new("registry", key.full_path(), reason)],
            };
        }
    };
    let mut result = FirewallRuleSearchResult::default();
    for value_name in names {
        let value = match source.read_value(&key, Some(&value_name)) {
            ReadOutcome::Found(value) => value,
            ReadOutcome::NotThere => continue,
            ReadOutcome::Unreadable { reason } => {
                result.problems.push(ScanProblem::new(
                    "registry",
                    value_location(&key.full_path(), &value_name),
                    reason,
                ));
                continue;
            }
        };
        let RegistryValueData::Text(text) = value.data else {
            continue;
        };
        let Some(program_path) = firewall_app_path(&text) else {
            continue;
        };
        let expanded = expand_icon_variables(&program_path, env_lookup);
        if path_is_at_or_below(&expanded, &install_folder) {
            result.leftovers.push(Leftover::new(
                LeftoverKind::RegistryValue,
                value_location(&key.full_path(), &value_name),
                target.app.id.clone(),
                [ConfidenceReason::ExplicitConnection],
            ));
        }
    }
    result
}

/// The `|App=` field of a firewall rule value, up to
/// the first NUL character as BCU's `GetStringSafe`
/// reads it: `None` when the marker is missing, the
/// field is empty, or there is no closing `|`.
fn firewall_app_path(text: &str) -> Option<String> {
    let text = text.split('\0').next().unwrap_or("");
    let start = text.to_ascii_lowercase().find("|app=")? + "|app=".len();
    if start >= text.len() {
        return None;
    }
    let end = text[start..].find('|')? + start;
    if end <= start {
        return None;
    }
    Some(text[start..end].to_owned())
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
