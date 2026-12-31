//! Tests for the pure part of the Windows Features
//! reading: the `InstallState` mapping from
//! `WmiQueries.GetWindowsFeatures` (BCU, Apache-2.0).
//! The live WMI query is covered by the read-only
//! `real_windows_features_list_completes_within_the_limit`
//! test below.

use crate::features::{
    FEATURE_QUERY_TIMEOUT, WBEM_NAMESPACE, feature_from_state, list_windows_features,
};
use std::time::Instant;

#[test]
fn install_state_1_is_enabled_and_2_is_disabled() {
    let enabled = feature_from_state(Some("NetFx4"), Some("Microsoft .NET Framework"), Some(1));
    assert!(enabled.as_ref().is_some_and(|feature| feature.enabled));
    assert_eq!(
        enabled
            .as_ref()
            .map(|feature| feature.feature_name.as_str()),
        Some("NetFx4")
    );
    assert_eq!(
        enabled.and_then(|feature| feature.display_name),
        Some("Microsoft .NET Framework".to_owned())
    );
    let disabled = feature_from_state(Some("TelnetClient"), None, Some(2));
    assert!(disabled.as_ref().is_some_and(|feature| !feature.enabled));
    assert_eq!(disabled.and_then(|feature| feature.display_name), None);
}

#[test]
fn wbem_locator_and_namespace_are_the_windows_crate_values() {
    // `WbemLocator` from
    // windows-0.62.2/src/Windows/Win32/System/Wmi/mod.rs.
    assert_eq!(
        windows::Win32::System::Wmi::WbemLocator,
        windows::core::GUID::from_u128(0x4590_f811_1d3a_11d0_891f_00aa_004b_2e24),
        "4590F811-1D3A-11D0-891F-00AA004B2E24"
    );
    assert_eq!(WBEM_NAMESPACE, r"ROOT\CIMV2");
}

#[test]
fn any_other_install_state_or_a_missing_name_is_skipped() {
    // BCU drops an entry whose InstallState is neither 1
    // nor 2, and an entry with no feature name.
    assert!(feature_from_state(Some("X"), None, Some(0)).is_none());
    assert!(feature_from_state(Some("X"), None, Some(3)).is_none());
    assert!(feature_from_state(Some("X"), None, None).is_none());
    assert!(feature_from_state(None, Some("Caption"), Some(1)).is_none());
    assert!(feature_from_state(Some(""), Some("Caption"), Some(1)).is_none());
}

#[test]
fn real_windows_features_list_completes_within_the_limit() {
    // Read-only. Counts only, never feature names.
    // The test proves the query is bounded and lists
    // features; a failed query is a problem, not an
    // empty list, and is reported by the caller.
    let start = Instant::now();
    let result = list_windows_features();
    let elapsed = start.elapsed();
    println!(
        "real Windows Features query took {elapsed:?} (limit {FEATURE_QUERY_TIMEOUT:?}): {}",
        match &result {
            Ok(features) => format!(
                "{} features, {} enabled",
                features.len(),
                features.iter().filter(|feature| feature.enabled).count()
            ),
            Err(err) => format!("problem: {err}"),
        }
    );
    assert!(
        elapsed <= FEATURE_QUERY_TIMEOUT + std::time::Duration::from_secs(5),
        "the query must not outlast its limit"
    );
    match result {
        Ok(features) => {
            assert!(!features.is_empty(), "a real PC has optional features")
        }
        Err(err) => panic!("the WMI query must list features, not fail: {err}"),
    }
}
