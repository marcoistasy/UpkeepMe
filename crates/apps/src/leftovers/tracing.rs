//! Tracing keys left for the app.
//!
//! Behaviour port of `TracingScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/TracingScanner.cs`
//! and of `GenerateConfidence` and `TestForSimilarNames`
//! in
//! `ref/bcu/source/UninstallTools/Junk/Confidence/ConfidenceGenerators.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e) and reuses the
//! step 5b and 5c ports of those two.
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. The subkeys of `SOFTWARE\Microsoft\Tracing` on
//!    the machine are scanned. A key that is not there
//!    lists nothing; a key that could not be read is a
//!    problem.
//! 2. A subkey name is split at its last `_`: the part
//!    before it is rated, and a name with no `_`, or
//!    with `_` first, is skipped (BCU's `i <= 0`).
//! 3. The part before the last `_` is rated with
//!    `generate_confidence` at level 0, with the full
//!    key path as the parent path (BCU's call passes
//!    `Path.Combine(FullTracingKey, subKeyName)`), and
//!    the known-folder answer is false, as in step 5i.
//!    A key with no records lists nothing; otherwise
//!    its named records become the reasons and the
//!    unnamed depth record becomes
//!    [`Leftover::unnamed_score`].
//! 4. After the scan, `TestForSimilarNames` runs over
//!    all the keys found, with each key's full subkey
//!    name (BCU's `RegKeyName`), adding
//!    `UsedBySimilarNamedApp` (-2) as in step 5c.

use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, ScanProblem};
use upkeepme_core::app::{RegistryHive, RegistryView};
use upkeepme_core::leftovers::{Leftover, LeftoverKind};
use upkeepme_core::name_match::{generate_confidence, match_string_to_product_name};
use upkeepme_core::similar_names::{NamedLeftover, OtherApp, test_for_similar_names};

use super::before::AppSnapshot;

/// What one Tracing search found: the leftovers, and
/// one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TracingSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the Tracing keys whose name before the last
/// `_` matches the target. `others` supply the
/// similar-name penalty.
pub fn find_tracing(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
    others: &[AppSnapshot],
) -> TracingSearchResult {
    let parent = RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: r"SOFTWARE\Microsoft\Tracing".to_owned(),
    };
    let names = match source.subkeys(&parent) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return TracingSearchResult::default(),
        ReadOutcome::Unreadable { reason } => {
            return TracingSearchResult {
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
    let other_apps: Vec<OtherApp<'_>> = others
        .iter()
        .filter(|other| other.app.id != target.app.id)
        .filter_map(|other| {
            other.app.name.as_known().map(|other_name| OtherApp {
                display_name: other_name.trim(),
                install_location: other.install_folder.as_known().map(|folder| folder.trim()),
            })
        })
        .filter(|other| !other.display_name.is_empty())
        .collect();
    let mut leftovers = Vec::new();
    let mut item_names = Vec::new();
    for subkey_name in &names {
        let Some(index) = subkey_name.rfind('_') else {
            continue;
        };
        if index == 0 {
            continue;
        }
        let prefix = &subkey_name[..index];
        let location = format!("{}\\{subkey_name}", parent.full_path());
        let similarity = match_string_to_product_name(&name, &publisher, prefix);
        let records = generate_confidence(
            prefix,
            &name,
            &publisher,
            similarity,
            Some(&location),
            0,
            false,
        );
        if records.is_empty() {
            continue;
        }
        let mut leftover = Leftover::new(
            LeftoverKind::RegistryKey,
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
        leftovers.push(leftover);
        item_names.push(subkey_name.clone());
    }
    if !leftovers.is_empty() {
        let mut candidates: Vec<NamedLeftover<'_>> = item_names
            .iter()
            .zip(leftovers.iter_mut())
            .map(|(item_name, leftover)| NamedLeftover {
                item_name,
                leftover,
            })
            .collect();
        test_for_similar_names(&name, &other_apps, &mut candidates);
    }
    TracingSearchResult {
        leftovers,
        problems: Vec::new(),
    }
}
