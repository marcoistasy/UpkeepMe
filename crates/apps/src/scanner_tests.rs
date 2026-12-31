use crate::fakes::{
    FakeClock, FakeFeatureSource, FakeFileSystem, FakeRegistrySource, FakeStoreSource,
};
use crate::{
    Clock, FileSystemSource, RegistryEntry, ScanProblem, ScanResult, StorePackageSource,
    WindowsFeature, WindowsFeatureSource, scan_registry,
};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource};

fn key(hive: RegistryHive, view: RegistryView, subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive,
        view,
        subkey: subkey.to_owned(),
    }
}

fn entry(
    key: RegistryKeyRef,
    display_name: Option<&str>,
    estimated_size: Option<&str>,
    install_date: Option<&str>,
) -> RegistryEntry {
    RegistryEntry {
        key,
        display_name: display_name.map(str::to_owned),
        publisher: Some("Acme".to_owned()),
        display_version: Some("1.2.3".to_owned()),
        estimated_size: estimated_size.map(str::to_owned),
        install_date: install_date.map(str::to_owned),
        install_location: Some(r"C:\Program Files\Acme".to_owned()),
        display_icon: Some(r"C:\Program Files\Acme\app.ico".to_owned()),
        uninstall_string: Some(r"C:\Program Files\Acme\un.exe".to_owned()),
        quiet_uninstall_string: None,
        modify_path: None,
        about_url: Some("https://example.invalid/acme".to_owned()),
        system_component: Some(false),
        is_update: Some(false),
        protected: Some(false),
        uninstaller_type: upkeepme_core::app::UninstallerType::Unknown,
        field_problems: Vec::new(),
    }
}

fn scan(entries: Vec<RegistryEntry>) -> ScanResult {
    scan_registry(&FakeRegistrySource::with_entries(entries))
}

#[test]
fn one_bad_registry_entry_does_not_lose_the_others() {
    let good = key(RegistryHive::LocalMachine, RegistryView::View64, "{GOOD}");
    let bad = key(RegistryHive::LocalMachine, RegistryView::View64, "{BAD}");
    let source = FakeRegistrySource::with_entries(vec![
        entry(
            good.clone(),
            Some("Good App"),
            Some("1024"),
            Some("20250114"),
        ),
        entry(bad.clone(), Some("Bad App"), None, None),
    ])
    .failing_key(&bad);
    let result = scan_registry(&source);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("Good App".to_owned())
    );
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "registry");
    assert_eq!(result.problems[0].target, bad.full_path());
}

#[test]
fn a_bad_field_is_a_problem_but_the_app_still_scans() {
    let mut raw = entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{FIELD}"),
        Some("Fielded"),
        Some("1024"),
        None,
    );
    raw.field_problems = vec!["DisplayName: unsupported value type".to_owned()];
    let result = scan(vec![raw]);
    assert_eq!(result.apps.len(), 1, "the app stays");
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("Fielded".to_owned())
    );
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "registry");
    assert!(result.problems[0].reason.contains("DisplayName"));
}

#[test]
fn an_unreadable_location_is_a_problem_but_the_others_still_scan() {
    // The fake key list reports one bad location alongside
    // the good keys: the good apps come through.
    let source = FakeRegistrySource::with_entries(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{GOOD}"),
        Some("Good App"),
        None,
        None,
    )])
    .location_problem("the 32-bit root could not be opened");
    let result = scan_registry(&source);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(result.problems.len(), 1);
    assert!(result.problems[0].reason.contains("32-bit root"));
}

#[test]
fn a_failed_key_list_is_one_problem_not_an_empty_success() {
    let source = FakeRegistrySource::new().keys_error("the uninstall root could not be opened");
    let result = scan_registry(&source);
    assert!(result.apps.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert!(result.problems[0].reason.contains("could not be opened"));
}

#[test]
fn estimated_size_is_kilobytes_from_the_registry_and_bad_values_are_unknown() {
    let result = scan(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{SIZE}"),
        Some("Sized"),
        Some("1024"),
        None,
    )]);
    let size = result.apps[0].size.as_known().expect("size must be known");
    assert_eq!(size.bytes, 1024 * 1024);
    assert_eq!(size.source, SizeSource::Registry);

    let result = scan(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{BAD}"),
        Some("Bad Size"),
        Some("not a number"),
        None,
    )]);
    assert!(
        !result.apps[0].size.is_known(),
        "a bad size is unknown, not zero"
    );
    let reason = match &result.apps[0].size {
        KnownOrUnknown::Unknown { reason } => reason.clone(),
        KnownOrUnknown::Known(_) => panic!("bad size must be unknown"),
    };
    assert!(reason.contains("not a number"), "reason: {reason}");

    let result = scan(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{NONE}"),
        Some("No Size"),
        None,
        None,
    )]);
    assert!(!result.apps[0].size.is_known());
}

#[test]
fn an_estimated_size_of_zero_is_unknown_not_zero_bytes() {
    let result = scan(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{ZERO}"),
        Some("Zero Size"),
        Some("0"),
        None,
    )]);
    assert!(
        !result.apps[0].size.is_known(),
        "EstimatedSize 0 is unknown, not 0 bytes"
    );
    let reason = match &result.apps[0].size {
        KnownOrUnknown::Unknown { reason } => reason.clone(),
        KnownOrUnknown::Known(_) => panic!("size 0 must be unknown"),
    };
    assert!(reason.contains('0'), "reason: {reason}");
}

#[test]
fn install_dates_read_yyyymmdd_then_yyyymmdd_swapped() {
    // 14 January 2025, 00:00 UTC: 1,736,812,800 seconds
    // since the epoch (1,735,689,600 for 1 January 2025,
    // plus 13 days).
    for raw in ["20250114", "20251401"] {
        let result = scan(vec![entry(
            key(RegistryHive::LocalMachine, RegistryView::View64, "{DATE}"),
            Some("Dated"),
            None,
            Some(raw),
        )]);
        let when = result.apps[0]
            .install_date
            .as_known()
            .expect("date must be known");
        assert_eq!(
            when.duration_since(UNIX_EPOCH)
                .expect("date is after the epoch"),
            Duration::from_secs(1_736_812_800),
            "raw date {raw}"
        );
    }
    let result = scan(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{DATE}"),
        Some("Undated"),
        None,
        Some("14/01/2025"),
    )]);
    assert!(
        !result.apps[0].install_date.is_known(),
        "a bad date is unknown, not the epoch"
    );
}

#[test]
fn a_missing_display_name_falls_back_to_the_registry_key_name() {
    // BCU's DisplayName getter: RegistryKeyName when no raw name.
    let result = scan(vec![entry(
        key(
            RegistryHive::LocalMachine,
            RegistryView::View64,
            "{FALLBACK}",
        ),
        None,
        None,
        None,
    )]);
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("{FALLBACK}".to_owned())
    );
}

#[test]
fn two_apps_with_the_same_name_keep_their_own_stable_ids() {
    let result = scan(vec![
        entry(
            key(RegistryHive::LocalMachine, RegistryView::View64, "{ONE}"),
            Some("Same Name"),
            None,
            None,
        ),
        entry(
            key(RegistryHive::CurrentUser, RegistryView::View32, "{TWO}"),
            Some("Same Name"),
            None,
            None,
        ),
    ]);
    assert_eq!(result.apps.len(), 2);
    assert_ne!(result.apps[0].id, result.apps[1].id);
    assert!(result.apps[0].id.contains("{ONE}"));
    assert!(result.apps[1].id.contains("{TWO}"));
    assert!(!result.apps[0].current_user_only);
    assert!(result.apps[1].current_user_only);
    assert_eq!(
        result.apps[0].architecture,
        upkeepme_core::app::AppArchitecture::X64
    );
    assert_eq!(
        result.apps[1].architecture,
        upkeepme_core::app::AppArchitecture::X86
    );
}

#[test]
fn text_fields_keep_their_values_and_blanks_become_unknown() {
    let mut raw = entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{TEXT}"),
        Some("Acme"),
        None,
        None,
    );
    raw.publisher = Some("   ".to_owned());
    raw.quiet_uninstall_string = Some(r"C:\Program Files\Acme\un.exe /S".to_owned());
    let result = scan(vec![raw]);
    assert_eq!(result.apps[0].publisher.as_known(), None);
    assert!(!result.apps[0].publisher.is_known());
    assert_eq!(
        result.apps[0].quiet_command,
        KnownOrUnknown::known(r"C:\Program Files\Acme\un.exe /S".to_owned())
    );
    assert_eq!(
        result.apps[0].install_folder,
        KnownOrUnknown::known(r"C:\Program Files\Acme".to_owned())
    );
}

#[test]
fn quotes_around_an_install_folder_are_removed() {
    let mut raw = entry(
        key(RegistryHive::CurrentUser, RegistryView::View64, "Touchy"),
        Some("Touchy"),
        None,
        None,
    );
    raw.install_location = Some(r#""C:\Apps\Touchy""#.to_owned());
    let result = scan(vec![raw]);
    assert_eq!(
        result.apps[0].install_folder,
        KnownOrUnknown::known(r"C:\Apps\Touchy".to_owned())
    );
}

#[test]
fn the_store_fake_returns_a_package_and_reports_a_failing_one() {
    let source = FakeStoreSource::with_packages(vec![crate::StorePackage {
        package_name: "Acme.App_1.0.0.0_x64__publisher".to_owned(),
        short_name: "Acme.App".to_owned(),
        display_name: Some("Acme".to_owned()),
        resolved_display_name: None,
        publisher: Some("Acme".to_owned()),
        display_version: Some("1.0.0.0".to_owned()),
        install_location: Some(r"C:\Program Files\WindowsApps\Acme.App".to_owned()),
        icon_source: None,
        uninstall_command: None,
        is_framework: false,
        is_resource_package: false,
        is_bundle: false,
        signature_system: false,
        status_unavailable: false,
        manifest: crate::StoreManifest::Removable,
    }])
    .failing_package("Broken.App_1.0.0.0_x64__publisher");
    let package = source
        .read_package("Acme.App_1.0.0.0_x64__publisher")
        .expect("package must read");
    assert_eq!(package.display_name.as_deref(), Some("Acme"));
    let err = source
        .read_package("Broken.App_1.0.0.0_x64__publisher")
        .expect_err("failing package must report a problem");
    assert_eq!(err.source, "store");
}

#[test]
fn the_feature_fake_returns_an_installed_feature() {
    let source = FakeFeatureSource::with_features(vec![WindowsFeature {
        feature_name: "AcmeFeature".to_owned(),
        display_name: Some("Acme Feature".to_owned()),
        installed: true,
        version: Some("2.0".to_owned()),
    }]);
    let features = source.listing().expect("features must read");
    assert_eq!(features.len(), 1);
    assert!(features[0].installed);
    assert_eq!(features[0].version.as_deref(), Some("2.0"));
}

#[test]
fn the_file_fake_answers_existence_and_measured_size() {
    let source = FakeFileSystem::new()
        .existing(r"C:\Program Files\Acme")
        .size_of(r"C:\Program Files\Acme", 42_000);
    assert!(
        source
            .exists(r"C:\Program Files\Acme")
            .expect("exists must answer")
    );
    assert!(
        !source
            .exists(r"C:\Program Files\Other")
            .expect("missing must answer")
    );
    assert_eq!(
        source
            .directory_size(r"C:\Program Files\Acme")
            .expect("size must answer"),
        42_000
    );
    assert!(source.directory_size(r"C:\Program Files\Other").is_err());
}

#[test]
fn the_clock_fake_returns_the_fixed_time_it_was_made_with() {
    let fixed = SystemTime::UNIX_EPOCH + Duration::from_secs(1_736_803_200);
    assert_eq!(FakeClock::at(fixed).now(), fixed);
}

#[test]
fn an_entry_with_no_name_no_publisher_and_no_command_is_dropped() {
    let mut raw = entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{EMPTY}"),
        None,
        None,
        None,
    );
    raw.publisher = None;
    raw.uninstall_string = None;
    raw.quiet_uninstall_string = None;
    let result = scan(vec![raw]);
    assert!(result.apps.is_empty(), "a bare key is dropped");
    assert!(result.problems.is_empty(), "dropping is not a problem");

    // A name alone keeps the entry, even with no command.
    let raw = entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{NAME}"),
        Some("Named Only"),
        None,
        None,
    );
    assert_eq!(scan(vec![raw]).apps.len(), 1);
}

#[test]
fn an_entry_with_no_name_but_a_publisher_or_command_is_labelled() {
    let mut raw = entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{PUB}"),
        None,
        None,
        None,
    );
    raw.uninstall_string = None;
    let result = scan(vec![raw]);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("{PUB}".to_owned())
    );

    let mut raw = entry(
        key(RegistryHive::CurrentUser, RegistryView::View32, "{CMD}"),
        None,
        None,
        None,
    );
    raw.publisher = None;
    let result = scan(vec![raw]);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("{CMD}".to_owned())
    );
}

#[test]
fn a_negative_size_wraps_as_an_unsigned_dword_kilobyte_count() {
    // A DWORD above the signed range reads back negative in
    // the references (Mole adds 2^32); text spellings of such
    // a value must read as the unsigned size, not as unknown
    // and never as zero.
    let result = scan(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{NEG}"),
        Some("Large"),
        Some("-2147483648"),
        None,
    )]);
    let size = result.apps[0].size.as_known().expect("size must be known");
    assert_eq!(size.bytes, 2_147_483_648 * 1024);

    let result = scan(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{NEG1}"),
        Some("Largest"),
        Some("-1"),
        None,
    )]);
    let size = result.apps[0].size.as_known().expect("size must be known");
    assert_eq!(size.bytes, 4_294_967_295 * 1024);

    // Below the signed DWORD range there is nothing to wrap.
    let result = scan(vec![entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{TOOBIG}"),
        Some("Too Negative"),
        Some("-2147483649"),
        None,
    )]);
    assert!(!result.apps[0].size.is_known());
}

#[test]
fn an_impossible_date_is_unknown_in_both_orders() {
    for raw in ["20251340", "20250230", "20250001"] {
        let result = scan(vec![entry(
            key(
                RegistryHive::LocalMachine,
                RegistryView::View64,
                "{BADDATE}",
            ),
            Some("Undated"),
            None,
            Some(raw),
        )]);
        assert!(
            !result.apps[0].install_date.is_known(),
            "raw date {raw} must be unknown"
        );
    }
}

#[test]
fn flags_and_uninstaller_type_from_the_entry_are_kept() {
    let mut raw = entry(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{FLAGS}"),
        Some("Flagged"),
        None,
        None,
    );
    raw.system_component = Some(true);
    raw.is_update = Some(true);
    raw.protected = Some(true);
    raw.uninstaller_type = upkeepme_core::app::UninstallerType::Msiexec;
    let result = scan(vec![raw]);
    assert!(result.apps[0].system_component);
    assert!(result.apps[0].is_update);
    assert!(result.apps[0].protected);
    assert_eq!(
        result.apps[0].uninstaller_type,
        upkeepme_core::app::UninstallerType::Msiexec
    );
}

#[test]
fn scan_problem_carries_source_target_and_reason() {
    let problem = ScanProblem::new(
        "registry",
        r"HKEY_LOCAL_MACHINE\...\Uninstall\{X}",
        "read failed",
    );
    assert_eq!(problem.source, "registry");
    assert_eq!(problem.target, r"HKEY_LOCAL_MACHINE\...\Uninstall\{X}");
    assert_eq!(problem.reason, "read failed");
}
