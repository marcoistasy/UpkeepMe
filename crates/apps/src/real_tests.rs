//! Read-only counts of the real uninstall registry,
//! before and after merging duplicates. Only counts are
//! printed: no app name is written anywhere.

use crate::{PlatformRegistrySource, scan_registry};
use upkeepme_core::merge::merge_registry_entries;

fn counts(apps: &[upkeepme_core::app::App]) -> (usize, usize, usize, usize, usize) {
    (
        apps.len(),
        apps.iter()
            .filter(|app| !app.system_component && !app.is_update)
            .count(),
        apps.iter().filter(|app| app.system_component).count(),
        apps.iter().filter(|app| app.is_update).count(),
        apps.iter().filter(|app| app.protected).count(),
    )
}

#[test]
fn real_registry_counts_before_and_after_merging() {
    let scanned = scan_registry(&PlatformRegistrySource);
    let before = counts(&scanned.apps);
    let merged = merge_registry_entries(scanned.apps);
    let after = counts(&merged);
    println!(
        "real registry before merging: total {}, visible {}, system {}, updates {}, protected {}, problems {}",
        before.0,
        before.1,
        before.2,
        before.3,
        before.4,
        scanned.problems.len()
    );
    println!(
        "real registry after merging: total {}, visible {}, system {}, updates {}, protected {}",
        after.0, after.1, after.2, after.3, after.4
    );
    assert!(after.0 <= before.0, "merging must not add apps");
    let kept_keys: usize = merged.iter().map(|app| app.registry_keys.len()).sum();
    assert_eq!(
        kept_keys, before.0,
        "every scanned registry key is kept after merging"
    );
}
