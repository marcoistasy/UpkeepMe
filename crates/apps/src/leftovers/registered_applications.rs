//! The apps Windows lists under
//! `Software\RegisteredApplications`.
//!
//! Behaviour port of `RegisteredApplicationsFinder` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/RegisteredApplicationsFinder.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e); the name rating
//! reuses the ports of `ConfidenceGenerators` from
//! step 5b.
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. Setup reads the values under
//!    `Software\RegisteredApplications` for the current
//!    user first, then the machine. Only text values
//!    that are not empty before trimming are kept; the
//!    value is then trimmed of `\`, space, `"` and `'`
//!    at both ends. A key that is not there contributes
//!    nothing; a key that could not be read is a
//!    problem, and the other hive is still read. A
//!    value that could not be read is a problem, and
//!    that entry is skipped.
//! 2. An entry is a Store entry when its value name is
//!    36 characters long and starts with `App`. The
//!    value, split by `\`, is scanned from the second
//!    last part backwards to index 8 for a part equal to
//!    `Packages`; the part after it is the app name, and
//!    the parts up to and including it form the app key.
//!    Without a `Packages` part there is no app name.
//! 3. For a Store app (`UninstallerType::StoreApp`) BCU
//!    throws when the entry has no rating ID; this port
//!    returns one problem and lists nothing. An entry
//!    whose app name equals the rating ID, case-
//!    insensitively, gives the value under
//!    `RegisteredApplications` and the app key itself,
//!    both with `ExplicitConnection` (4); the app key
//!    also gets `IsStoreApp` (-10).
//! 4. For every other app, Store entries are skipped and
//!    each remaining value name is rated by
//!    `GenerateConfidence` at level 0 with no parent
//!    path (step 5b's `generate_confidence_for_name`).
//!    With any record, the value under
//!    `RegisteredApplications` is listed with those
//!    reasons, and the unnamed depth record is kept as
//!    [`Leftover::unnamed_score`]. When the value
//!    itself ends with `\Capabilities` (ordinal, as BCU),
//!    the key the value points at is listed with the
//!    same reasons, and the owner key (that path without
//!    `\Capabilities`) is listed when its last part
//!    rates against the app name on its own.
//! 5. Stricter than BCU, and required by Phase 5 rule 8:
//!    a failed read is a problem with a reason, never a
//!    silently empty cache. One deliberate repair: BCU
//!    yields the Store app key as a bare subpath with
//!    no hive (`AppKey`); this port prefixes the hive
//!    the entry was read from, so the item names a real
//!    key.

use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, RegistryValueData, ScanProblem};
use upkeepme_core::app::{RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};
use upkeepme_core::name_match::{ConfidenceRecord, generate_confidence_for_name};

use super::before::AppSnapshot;

/// What one RegisteredApplications search found: the
/// leftovers, and one problem per place that could not
/// be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RegisteredApplicationsSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the RegisteredApplications entries for `target`.
/// Store apps match by rating ID; every other app
/// matches by the name rating in step 5b.
pub fn find_registered_applications(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
) -> RegisteredApplicationsSearchResult {
    let mut problems = Vec::new();
    let mut entries = Vec::new();
    for hive in [RegistryHive::CurrentUser, RegistryHive::LocalMachine] {
        entries.extend(load_entries(source, hive, &mut problems));
    }
    if target.app.uninstaller_type == upkeepme_core::app::UninstallerType::StoreApp {
        return store_entries(source, target, entries, problems);
    }
    let Some(name) = target
        .app
        .name
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|name| !name.is_empty())
    else {
        return RegisteredApplicationsSearchResult {
            leftovers: Vec::new(),
            problems,
        };
    };
    let publisher = target
        .app
        .publisher
        .as_known()
        .map(|value: &String| value.trim())
        .unwrap_or_default();
    let mut leftovers = Vec::new();
    for entry in &entries {
        if entry.app_name.is_some() {
            continue;
        }
        let records = generate_confidence_for_name(&entry.value_name, name, publisher);
        if records.is_empty() {
            continue;
        }
        leftovers.push(leftover_from_records(
            LeftoverKind::RegistryValue,
            value_location(&entry.reg_apps_full_path(), &entry.value_name),
            target,
            &records,
        ));
        if entry.target_subkey_path.ends_with(r"\Capabilities") {
            leftovers.push(leftover_from_records(
                LeftoverKind::RegistryKey,
                entry.target_full_path(),
                target,
                &records,
            ));
            let owner = &entry.target_full_path()
                [..entry.target_full_path().len() - r"\Capabilities".len()];
            let owner_records = generate_confidence_for_name(last_part(owner), name, publisher);
            if !owner_records.is_empty() {
                leftovers.push(leftover_from_records(
                    LeftoverKind::RegistryKey,
                    owner.to_owned(),
                    target,
                    &owner_records,
                ));
            }
        }
    }
    RegisteredApplicationsSearchResult {
        leftovers,
        problems,
    }
}

/// The Store branch: BCU throws when a Store entry has
/// no rating ID, so a missing one is one problem and
/// nothing is listed.
fn store_entries(
    _source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
    entries: Vec<Entry>,
    problems: Vec<ScanProblem>,
) -> RegisteredApplicationsSearchResult {
    let Some(rating_id) = target.app.rating_id.as_deref().filter(|id| !id.is_empty()) else {
        return RegisteredApplicationsSearchResult {
            leftovers: Vec::new(),
            problems: vec![ScanProblem::new(
                "registry",
                target.app.id.clone(),
                "Store app has no rating ID, so RegisteredApplications entries cannot be matched",
            )],
        };
    };
    let mut leftovers = Vec::new();
    for entry in &entries {
        let Some(app_name) = &entry.app_name else {
            continue;
        };
        if !app_name.eq_ignore_ascii_case(rating_id) {
            continue;
        }
        leftovers.push(Leftover::new(
            LeftoverKind::RegistryValue,
            value_location(&entry.reg_apps_full_path(), &entry.value_name),
            target.app.id.clone(),
            [ConfidenceReason::ExplicitConnection],
        ));
        leftovers.push(Leftover::new(
            LeftoverKind::RegistryKey,
            entry.app_key_full_path(),
            target.app.id.clone(),
            [
                ConfidenceReason::ExplicitConnection,
                ConfidenceReason::IsStoreApp,
            ],
        ));
    }
    RegisteredApplicationsSearchResult {
        leftovers,
        problems,
    }
}

/// One `RegisteredApplications` value, as BCU's
/// `RegAppEntry`: the value name, the hive it was read
/// from, the trimmed value, and the parsed Store app
/// name and key when the value name is a Store entry.
struct Entry {
    value_name: String,
    hive: RegistryHive,
    target_subkey_path: String,
    app_name: Option<String>,
    app_key: Option<String>,
}

impl Entry {
    fn reg_apps_path(&self) -> RegistryKeyPath {
        RegistryKeyPath {
            hive: self.hive,
            view: RegistryView::View64,
            subpath: r"Software\RegisteredApplications".to_owned(),
        }
    }

    fn reg_apps_full_path(&self) -> String {
        self.reg_apps_path().full_path()
    }

    fn target_full_path(&self) -> String {
        format!(
            "{}\\{}",
            self.reg_apps_path().hive_prefix(),
            self.target_subkey_path
        )
    }

    fn app_key_full_path(&self) -> String {
        format!(
            "{}\\{}",
            self.reg_apps_path().hive_prefix(),
            self.app_key.as_deref().unwrap_or_default()
        )
    }
}

/// The hive name only, for joining with a subpath that
/// already starts with a segment.
impl RegistryKeyPath {
    fn hive_prefix(&self) -> &'static str {
        match self.hive {
            RegistryHive::LocalMachine => "HKEY_LOCAL_MACHINE",
            RegistryHive::CurrentUser => "HKEY_CURRENT_USER",
        }
    }
}

/// Read one hive's `RegisteredApplications` values into
/// entries, recording one problem per place that could
/// not be read.
fn load_entries(
    source: &dyn RegistrySearchSource,
    hive: RegistryHive,
    problems: &mut Vec<ScanProblem>,
) -> Vec<Entry> {
    let key = RegistryKeyPath {
        hive,
        view: RegistryView::View64,
        subpath: r"Software\RegisteredApplications".to_owned(),
    };
    let names = match source.value_names(&key) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return Vec::new(),
        ReadOutcome::Unreadable { reason } => {
            problems.push(ScanProblem::new("registry", key.full_path(), reason));
            return Vec::new();
        }
    };
    let mut entries = Vec::new();
    for value_name in names {
        let value = match source.read_value(&key, Some(&value_name)) {
            ReadOutcome::Found(value) => value,
            ReadOutcome::NotThere => continue,
            ReadOutcome::Unreadable { reason } => {
                problems.push(ScanProblem::new(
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
        if text.is_empty() {
            continue;
        }
        entries.push(parse_entry(value_name, hive, trim_target(&text)));
    }
    entries
}

/// BCU's `RegAppEntry` parse: a Store entry is a
/// 36-character value name starting with `App`; its
/// target path is scanned from the second last part
/// backwards to index 8 for `Packages`.
fn parse_entry(value_name: String, hive: RegistryHive, target_subkey_path: String) -> Entry {
    let mut app_name = None;
    let mut app_key = None;
    if value_name.len() == 36 && value_name.starts_with("App") {
        let parts: Vec<&str> = target_subkey_path
            .split('\\')
            .filter(|part| !part.is_empty())
            .collect();
        for index in (8..parts.len().saturating_sub(1)).rev() {
            if parts[index] == "Packages" {
                app_name = Some(parts[index + 1].to_owned());
                app_key = Some(parts[..=index + 1].join("\\"));
                break;
            }
        }
    }
    Entry {
        value_name,
        hive,
        target_subkey_path,
        app_name,
        app_key,
    }
}

/// BCU's trim of the value: `\`, space, `"` and `'` at
/// both ends.
fn trim_target(text: &str) -> String {
    text.trim_matches(['\\', ' ', '"', '\'']).to_owned()
}

/// A leftover from a name rating: named records become
/// reasons, the unnamed ones (the depth record) become
/// the unnamed score, as in the Software-key search.
fn leftover_from_records(
    kind: LeftoverKind,
    location: String,
    target: &AppSnapshot,
    records: &[ConfidenceRecord],
) -> Leftover {
    let mut leftover = Leftover::new(
        kind,
        location,
        target.app.id.clone(),
        records.iter().filter_map(|record| record.reason),
    );
    leftover.set_unnamed_score(
        records
            .iter()
            .filter(|record| record.reason.is_none())
            .map(|record| record.change)
            .sum(),
    );
    leftover
}

/// A registry value's location: its key's full path
/// and the value name joined by `\` (the key path alone
/// for the default value). The `kind` distinguishes it
/// from a key with the same spelling.
fn value_location(key: &str, value_name: &str) -> String {
    if value_name.is_empty() {
        key.to_owned()
    } else {
        format!("{key}\\{value_name}")
    }
}

/// The last segment of a registry path.
fn last_part(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or("")
}
