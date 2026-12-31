//! Tests for the Store scan in [`crate::scan_store`]: hiding
//! rules, the manifest evidence, protected package names and
//! `ms-resource:` name resolution, all against a fake source.

use crate::fakes::FakeStoreSource;
use crate::{HiddenStoreReason, StoreManifest, StorePackage, scan_store};
use upkeepme_core::app::{AppSource, KnownOrUnknown};

fn package(
    short: &str,
    display_name: Option<&str>,
    resolved: Option<&str>,
    location: Option<&str>,
) -> StorePackage {
    StorePackage {
        package_name: format!("{short}_1.0.0.0_x64__publisher"),
        short_name: short.to_owned(),
        display_name: display_name.map(str::to_owned),
        resolved_display_name: resolved.map(str::to_owned),
        publisher: Some("Acme Corp".to_owned()),
        display_version: Some("1.0.0.0".to_owned()),
        install_location: location.map(str::to_owned),
        icon_source: None,
        uninstall_command: None,
        is_framework: false,
        is_resource_package: false,
        is_bundle: false,
        signature_system: false,
        status_unavailable: false,
        manifest: StoreManifest::Removable,
    }
}

fn scan(packages: Vec<StorePackage>) -> crate::StoreScanResult {
    scan_store(
        &FakeStoreSource::with_packages(packages),
        Some(r"C:\Windows"),
    )
}

#[test]
fn scan_store_lists_packages_and_keeps_the_full_package_name() {
    let result = scan(vec![
        package(
            "Acme.App",
            Some("Acme"),
            None,
            Some(r"C:\Program Files\WindowsApps\Acme.App"),
        ),
        package("Beta.App", Some("Beta"), None, Some(r"D:\Apps\Beta")),
    ]);
    assert!(result.problems.is_empty());
    assert!(result.hidden.is_empty());
    assert_eq!(result.apps.len(), 2);
    assert_eq!(result.apps[0].id, "Acme.App_1.0.0.0_x64__publisher");
    assert_eq!(
        result.apps[0].package_names,
        vec!["Acme.App_1.0.0.0_x64__publisher".to_owned()]
    );
    assert_eq!(result.apps[0].source, AppSource::Store);
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("Acme".to_owned())
    );
    assert_eq!(
        result.apps[0].install_folder,
        KnownOrUnknown::known(r"C:\Program Files\WindowsApps\Acme.App".to_owned())
    );
    assert_eq!(
        result.apps[0].version,
        KnownOrUnknown::known("1.0.0.0".to_owned())
    );
    // Size is unknown until step 3g measures it.
    assert!(!result.apps[0].size.is_known());
    assert!(result.apps[0].current_user_only);
    assert!(!result.apps[0].protected);
    assert!(!result.apps[0].protected_never_unlock);
    assert!(!result.apps[0].external_content_unknown);
}

#[test]
fn one_failing_store_package_becomes_a_problem_and_the_rest_still_list() {
    let source = FakeStoreSource::with_packages(vec![
        package("Acme.App", Some("Acme"), None, Some(r"C:\Apps\Acme")),
        package("Broken.App", Some("Broken"), None, Some(r"C:\Apps\Broken")),
        package("Beta.App", Some("Beta"), None, Some(r"C:\Apps\Beta")),
    ])
    .failing_package("Broken.App_1.0.0.0_x64__publisher");
    let result = scan_store(&source, Some(r"C:\Windows"));
    assert_eq!(result.apps.len(), 2);
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "store");
    assert_eq!(
        result.problems[0].target,
        "Broken.App_1.0.0.0_x64__publisher"
    );
}

#[test]
fn a_failed_package_name_list_is_one_problem_not_an_empty_success() {
    let source = FakeStoreSource::with_packages(Vec::new())
        .names_error("the package manager could not be opened");
    let result = scan_store(&source, Some(r"C:\Windows"));
    assert!(result.apps.is_empty());
    assert!(result.hidden.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert!(result.problems[0].reason.contains("could not be opened"));
}

#[test]
fn framework_resource_bundle_and_system_packages_are_hidden_by_reason() {
    let mut framework = package(
        "Acme.Framework",
        Some("Framework"),
        None,
        Some(r"C:\Apps\F"),
    );
    framework.is_framework = true;
    let mut resource = package(
        "Acme.Resources",
        Some("Resources"),
        None,
        Some(r"C:\Apps\R"),
    );
    resource.is_resource_package = true;
    let mut bundle = package("Acme.Bundle", Some("Bundle"), None, Some(r"C:\Apps\B"));
    bundle.is_bundle = true;
    let mut system = package("Acme.System", Some("System"), None, Some(r"C:\Apps\S"));
    system.signature_system = true;
    let mut unavailable = package(
        "Acme.Unavailable",
        Some("Unavailable"),
        None,
        Some(r"C:\Apps\U"),
    );
    unavailable.status_unavailable = true;
    let mut windows_name = package(
        "Microsoft.Windows.Foo",
        Some("Windows Foo"),
        None,
        Some(r"C:\Apps\W"),
    );
    windows_name.short_name = "Microsoft.Windows.Foo".to_owned();
    let result = scan(vec![
        framework,
        resource,
        bundle,
        system,
        unavailable,
        windows_name,
    ]);
    assert!(result.apps.is_empty());
    assert_eq!(
        result
            .hidden
            .iter()
            .map(|hidden| hidden.reason)
            .collect::<Vec<_>>(),
        vec![
            HiddenStoreReason::Framework,
            HiddenStoreReason::ResourcePackage,
            HiddenStoreReason::Bundle,
            HiddenStoreReason::SystemSignature,
            HiddenStoreReason::Unavailable,
            HiddenStoreReason::MicrosoftWindowsName,
        ]
    );
}

#[test]
fn packages_inside_the_windows_folder_are_hidden_but_siblings_are_not() {
    let mut inside = package(
        "Acme.Inside",
        Some("Inside"),
        None,
        Some(r"C:\Windows\System32\Acme"),
    );
    inside.install_location = Some(r"C:\Windows\System32\Acme".to_owned());
    let result = scan(vec![
        inside,
        package(
            "Acme.Apps",
            Some("Apps"),
            None,
            Some(r"C:\Program Files\WindowsApps\Acme"),
        ),
        package(
            "Acme.Windows2",
            Some("Windows2"),
            None,
            Some(r"C:\Windows2\Acme"),
        ),
        package("Acme.NoLocation", Some("NoLocation"), None, None),
    ]);
    assert_eq!(result.apps.len(), 3);
    assert_eq!(result.hidden.len(), 1);
    assert_eq!(result.hidden[0].reason, HiddenStoreReason::InWindowsFolder);
    assert_eq!(
        result.hidden[0].package_name,
        "Acme.Inside_1.0.0.0_x64__publisher"
    );
    // With no Windows folder known, the folder check cannot
    // fire and the package is listed.
    let result = scan_store(
        &FakeStoreSource::with_packages(vec![package(
            "Acme.Inside",
            Some("Inside"),
            None,
            Some(r"C:\Windows\System32\Acme"),
        )]),
        None,
    );
    assert_eq!(result.apps.len(), 1);
}

#[test]
fn photos_is_listed_although_its_name_looks_like_a_part_of_windows() {
    let folder = Some(r"C:\Program Files\WindowsApps\P");
    let photos = package("Microsoft.Windows.Photos", Some("Photos"), None, folder);
    let other = package("Microsoft.Windows.Other", Some("Other"), None, folder);
    let mut signed = photos.clone();
    signed.package_name = "Microsoft.Windows.Photos_2.0.0.0_x64__publisher".to_owned();
    signed.signature_system = true;
    let result = scan(vec![photos, other, signed]);
    assert_eq!(result.apps.len(), 1);
    assert!(!result.apps[0].protected);
    let reasons: Vec<_> = result.hidden.iter().map(|hidden| hidden.reason).collect();
    assert_eq!(
        reasons,
        [
            HiddenStoreReason::MicrosoftWindowsName,
            HiddenStoreReason::SystemSignature
        ]
    );
}

#[test]
fn external_content_manifest_hides_and_cannot_tell_keeps_with_a_mark() {
    let mut external = package("Acme.External", Some("External"), None, Some(r"C:\Apps\E"));
    external.manifest = StoreManifest::ExternalContent;
    let mut unknown = package("Acme.Unknown", Some("Unknown"), None, Some(r"C:\Apps\U"));
    unknown.manifest = StoreManifest::CannotTell;
    let result = scan(vec![external, unknown]);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(result.hidden.len(), 1);
    assert_eq!(result.hidden[0].reason, HiddenStoreReason::ExternalContent);
    assert_eq!(result.apps[0].id, "Acme.Unknown_1.0.0.0_x64__publisher");
    assert!(result.apps[0].external_content_unknown);
}

#[test]
fn protected_package_names_are_protected_and_never_unlock() {
    let names = [
        "Microsoft.WindowsStore",
        "Microsoft.StorePurchaseApp",
        "Microsoft.DesktopAppInstaller",
        "Microsoft.SecHealthUI",
        "Microsoft.GetHelp",
        "Microsoft.XboxGamingOverlay",
    ];
    let mut packages: Vec<StorePackage> = names
        .iter()
        .map(|name| {
            package(
                name,
                Some(name),
                None,
                Some(r"C:\Program Files\WindowsApps\Store"),
            )
        })
        .collect();
    // A protected name wins over a System signature: the
    // package is shown locked, not hidden.
    packages[0].signature_system = true;
    // A name that merely starts with a protected name is
    // an ordinary package.
    packages.push(package(
        "Microsoft.WindowsStore2",
        Some("Store 2"),
        None,
        Some(r"C:\Apps\Store2"),
    ));
    let result = scan(packages);
    assert!(result.hidden.is_empty());
    assert_eq!(result.apps.len(), 7);
    for app in &result.apps[..6] {
        assert!(app.protected, "protected: {}", app.id);
        assert!(app.protected_never_unlock, "never unlock: {}", app.id);
    }
    assert!(!result.apps[6].protected);
    assert!(!result.apps[6].protected_never_unlock);
}

#[test]
fn an_ms_resource_name_that_cannot_be_resolved_uses_the_package_name() {
    let result = scan(vec![package(
        "Acme.App",
        Some("ms-resource://Acme.App/resources/DisplayName"),
        None,
        Some(r"C:\Apps\Acme"),
    )]);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("Acme.App".to_owned()),
        "never show ms-resource: text"
    );
}

#[test]
fn the_icon_source_from_the_package_is_carried_on_the_app() {
    let mut pkg = package(
        "Acme.App",
        Some("Acme"),
        None,
        Some(r"C:\Program Files\WindowsApps\Acme.App"),
    );
    pkg.icon_source = Some(r"C:\Program Files\WindowsApps\Acme.App\Images\Logo.png".to_owned());
    let result = scan(vec![pkg]);
    assert_eq!(result.apps.len(), 1);
    assert_eq!(
        result.apps[0].icon_source,
        KnownOrUnknown::known(r"C:\Program Files\WindowsApps\Acme.App\Images\Logo.png".to_owned())
    );
}

#[test]
fn an_ms_resource_publisher_is_never_shown() {
    let mut pkg = package("Acme.App", Some("Acme"), None, Some(r"C:\Apps\Acme"));
    pkg.publisher = Some("ms-resource://Acme.App/resources/Publisher".to_owned());
    let result = scan(vec![pkg]);
    assert_eq!(result.apps.len(), 1);
    assert!(
        !result.apps[0].publisher.is_known(),
        "a publisher that is still ms-resource: text becomes unknown, never shown"
    );
}

#[test]
fn resolved_ms_resource_names_in_other_languages_are_used() {
    let result = scan(vec![
        package(
            "Acme.Francais",
            Some("ms-resource://Acme.Francais/resources/DisplayName"),
            Some("Café Éditeur"),
            Some(r"C:\Apps\Francais"),
        ),
        package(
            "Acme.Japanese",
            Some("ms-resource://Acme.Japanese/resources/DisplayName"),
            Some("日本語アプリ"),
            Some(r"C:\Apps\Japanese"),
        ),
        package(
            "Acme.Russian",
            Some("Яндекс"),
            None,
            Some(r"C:\Apps\Russian"),
        ),
    ]);
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("Café Éditeur".to_owned())
    );
    assert_eq!(
        result.apps[1].name,
        KnownOrUnknown::known("日本語アプリ".to_owned())
    );
    assert_eq!(
        result.apps[2].name,
        KnownOrUnknown::known("Яндекс".to_owned())
    );
}

#[test]
fn a_missing_display_name_falls_back_to_the_package_name() {
    let result = scan(vec![package("Acme.App", None, None, Some(r"C:\Apps\Acme"))]);
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("Acme.App".to_owned())
    );
}
