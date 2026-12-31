//! Tests for the Windows Features scan in
//! [`crate::scan_features`]: enabled features only,
//! BCU's display-name fallback and Dism commands, and a
//! failed WMI query as one problem.

use crate::fakes::FakeFeatureSource;
use crate::{ScanProblem, WindowsFeature, scan_features};
use upkeepme_core::app::{AppSource, KnownOrUnknown, UninstallerType};

fn feature(name: &str, display: Option<&str>, installed: bool) -> WindowsFeature {
    WindowsFeature {
        feature_name: name.to_owned(),
        display_name: display.map(str::to_owned),
        installed,
        version: None,
    }
}

#[test]
fn only_enabled_features_are_listed_with_dism_commands() {
    let result = scan_features(&FakeFeatureSource::with_features(vec![
        feature("NetFx4", Some("Microsoft .NET Framework"), true),
        feature("TelnetClient", Some("Telnet Client"), false),
        feature("MediaPlayer", None, true),
    ]));
    assert!(result.problems.is_empty());
    assert_eq!(result.apps.len(), 2);

    let net = &result.apps[0];
    assert_eq!(net.id, "WindowsFeature_NetFx4");
    assert_eq!(net.rating_id.as_deref(), Some("WindowsFeature_NetFx4"));
    assert_eq!(net.source, AppSource::WindowsFeature);
    assert_eq!(net.uninstaller_type, UninstallerType::WindowsFeature);
    assert_eq!(
        net.name,
        KnownOrUnknown::known("Microsoft .NET Framework".to_owned())
    );
    assert_eq!(
        net.publisher,
        KnownOrUnknown::known("Microsoft Corporation".to_owned())
    );
    assert_eq!(
        net.uninstall_command,
        KnownOrUnknown::known(
            r#"Dism.exe /norestart /online /disable-feature /featurename="NetFx4""#.to_owned()
        )
    );
    assert_eq!(
        net.quiet_command,
        KnownOrUnknown::known(
            r#"Dism.exe /norestart /quiet /online /disable-feature /featurename="NetFx4""#
                .to_owned()
        )
    );

    // No caption: BCU falls back to the feature name.
    assert_eq!(
        result.apps[1].name,
        KnownOrUnknown::known("MediaPlayer".to_owned())
    );
}

#[test]
fn a_failed_feature_query_is_one_problem_not_an_empty_success() {
    let source = FakeFeatureSource::with_features(Vec::new())
        .listing_error("the Win32_OptionalFeature query could not be run");
    let result = scan_features(&source);
    assert!(result.apps.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "features");
    assert!(result.problems[0].reason.contains("could not be run"));
}

#[test]
fn a_feature_listing_error_problem_keeps_source_and_target() {
    let problem = ScanProblem::new("features", "Win32_OptionalFeature", "timed out");
    assert_eq!(problem.source, "features");
    assert_eq!(problem.target, "Win32_OptionalFeature");
}
