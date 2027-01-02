//! Read-only counts of the real uninstall registry
//! and the real Store list, before and after merging
//! duplicates. Only counts are printed: no app name is
//! written anywhere.

use crate::directory::{
    RegisteredAppLocation, directories_to_scan, first_level_diagnostics, scan_directories,
    stock_roots_from_env,
};
use crate::{
    HiddenStoreReason, PlatformChocolateySource, PlatformFeatureSource, PlatformRegistrySource,
    PlatformScoopSource, PlatformSteamSource, PlatformStoreSource, scan_chocolatey, scan_features,
    scan_registry, scan_scoop, scan_steam, scan_store,
};
use std::time::Instant;
use upkeepme_core::merge::{merge_into_base, merge_registry_entries};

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
fn real_steam_counts() {
    // Read-only. Counts only, never app names.
    let start = Instant::now();
    let scanned = scan_steam(&PlatformSteamSource);
    println!(
        "real Steam scan took {:?}: apps {} (client {}), problems {}",
        start.elapsed(),
        scanned.apps.len(),
        scanned.apps.iter().filter(|app| app.id == "Steam").count(),
        scanned.problems.len()
    );
    // Steam may or may not be installed on this PC: either
    // way the scan completes and a not-installed result is
    // empty with no problem.
    if scanned.apps.iter().all(|app| app.id != "Steam") {
        assert!(
            scanned.apps.is_empty() && scanned.problems.is_empty(),
            "no Steam client means not installed: no games, no problems"
        );
    }
}

#[test]
fn real_scoop_counts() {
    // Read-only. Counts only, never app names.
    let start = Instant::now();
    let scanned = scan_scoop(&PlatformScoopSource);
    println!(
        "real Scoop scan took {:?}: apps {}, problems {}",
        start.elapsed(),
        scanned.apps.len(),
        scanned.problems.len()
    );
    // Scoop may or may not be installed on this PC.
    if scanned.apps.is_empty() {
        assert!(
            scanned.problems.is_empty(),
            "not installed means no apps and no problems"
        );
    }
}

#[test]
fn real_chocolatey_counts() {
    // Read-only. Counts only, never package names.
    let start = Instant::now();
    let scanned = scan_chocolatey(&PlatformChocolateySource);
    println!(
        "real Chocolatey scan took {:?}: apps {}, problems {}",
        start.elapsed(),
        scanned.apps.len(),
        scanned.problems.len()
    );
    // Chocolatey may or may not be installed on this PC.
    if scanned.apps.is_empty() {
        assert!(
            scanned.problems.is_empty(),
            "not installed means no apps and no problems"
        );
    }
}

#[test]
fn real_windows_features_counts() {
    // Read-only. Counts only, never feature names.
    // The scan must complete and list the enabled
    // features, or report one problem for a failed
    // query; never hang and never pretend there are
    // no features.
    let start = Instant::now();
    let scanned = scan_features(&PlatformFeatureSource);
    println!(
        "real Windows Features scan took {:?}: apps {}, problems {}",
        start.elapsed(),
        scanned.apps.len(),
        scanned.problems.len()
    );
    assert!(
        !scanned.apps.is_empty() || !scanned.problems.is_empty(),
        "an empty result with no problem is not a success"
    );
    if scanned.problems.is_empty() {
        assert!(!scanned.apps.is_empty(), "enabled features list");
    }
}

#[test]
fn real_directory_scan_counts() {
    // Read-only. Counts only, never folder names.
    let start = Instant::now();
    let registry = scan_registry(&PlatformRegistrySource);
    let registered: Vec<RegisteredAppLocation> = registry
        .apps
        .iter()
        .map(|app| RegisteredAppLocation {
            install_folder: app.install_folder.as_known().cloned(),
            uninstall_command: app.uninstall_command.as_known().cloned(),
            icon_source: app.icon_source.as_known().cloned(),
        })
        .collect();
    let stock = stock_roots_from_env(&|name| std::env::var(name).ok());
    let drives = platform::logical_drives().unwrap_or_default();
    let roots = directories_to_scan(&stock, &registered, &drives);
    let diagnostics = first_level_diagnostics(
        &roots,
        &registered,
        crate::engine::real::own_folder().as_deref(),
    );
    let scanned = scan_directories(
        &roots,
        &registered,
        crate::engine::real::own_folder().as_deref(),
        &|| false,
    );
    println!(
        "real directory scan took {:?}: roots {}, apps {}, problems {}",
        start.elapsed(),
        roots.len(),
        scanned.apps.len(),
        scanned.problems.len()
    );
    println!(
        "real directory first level: looked at {}, skipped link {}, skipped registered {}, skipped system {}, unreadable roots {}",
        diagnostics.looked_at,
        diagnostics.skipped_link,
        diagnostics.skipped_registered,
        diagnostics.skipped_system,
        diagnostics.unreadable_roots
    );
    assert!(
        scanned.apps.iter().all(|app| app.not_registered),
        "every directory app is marked not registered"
    );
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

fn windows_root() -> Option<String> {
    std::env::var("SystemRoot")
        .or_else(|_| std::env::var("SYSTEMROOT"))
        .ok()
}

#[test]
fn real_store_counts_and_merge_with_registry() {
    // Read-only. Counts only, never app names.
    let start = Instant::now();
    let store = scan_store(&PlatformStoreSource::new(), windows_root().as_deref());
    let elapsed = start.elapsed();
    println!(
        "real Store scan took {elapsed:?}: listed {}, hidden {}, protected {}, never unlock {}, cannot tell {}, problems {}",
        store.apps.len(),
        store.hidden.len(),
        store.apps.iter().filter(|app| app.protected).count(),
        store
            .apps
            .iter()
            .filter(|app| app.protected_never_unlock)
            .count(),
        store
            .apps
            .iter()
            .filter(|app| app.external_content_unknown)
            .count(),
        store.problems.len(),
    );
    for reason in [
        HiddenStoreReason::Unavailable,
        HiddenStoreReason::Framework,
        HiddenStoreReason::ResourcePackage,
        HiddenStoreReason::Bundle,
        HiddenStoreReason::SystemSignature,
        HiddenStoreReason::MicrosoftWindowsName,
        HiddenStoreReason::InWindowsFolder,
        HiddenStoreReason::ExternalContent,
    ] {
        println!(
            "real Store hidden by {reason:?}: {}",
            store
                .hidden
                .iter()
                .filter(|hidden| hidden.reason == reason)
                .count()
        );
    }
    // A listed app never shows an ms-resource: name or
    // publisher, and no name or publisher contains a
    // control character or is over 256 characters.
    let clean_text = |text: &String| {
        !text.chars().any(char::is_control)
            && text.chars().count() <= 256
            && !text
                .get(.."ms-resource:".len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ms-resource:"))
    };
    assert!(
        store.apps.iter().all(|app| {
            app.name.as_known().is_none_or(clean_text)
                && app.publisher.as_known().is_none_or(clean_text)
        }),
        "no listed Store name or publisher has a control character, is over 256 characters or shows ms-resource: text"
    );
    assert!(
        store
            .apps
            .iter()
            .filter(|app| app.protected_never_unlock)
            .all(|app| app.protected),
        "never-unlock apps are protected"
    );

    let registry = scan_registry(&PlatformRegistrySource);
    let registry_count = registry.apps.len();
    let store_count = store.apps.len();
    let merged = merge_into_base(merge_registry_entries(registry.apps), store.apps);
    let merged_with_registry = merged
        .iter()
        .filter(|app| !app.registry_keys.is_empty() && !app.package_names.is_empty())
        .count();
    println!(
        "real merge with registry: total {}, merged with a registry app {}",
        merged.len(),
        merged_with_registry
    );
    assert!(
        merged.len() <= registry_count + store_count,
        "merging must not add apps"
    );
}
