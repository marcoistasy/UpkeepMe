//! Tests for the Software registry-key leftover search in
//! `leftovers::registry`, against a pretend registry. No
//! real registry key is read.

use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::registry::{KEY_BLACKLIST, find_software_registry_keys, software_roots};
use crate::{RegistryKeyPath, RegistryValue, RegistryValueData, RegistryValueType};
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, LeftoverKind};

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn kp(hive: RegistryHive, subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

const LM: RegistryHive = RegistryHive::LocalMachine;
const CU: RegistryHive = RegistryHive::CurrentUser;

fn snapshot(id: &str, name: &str, publisher: &str, install: Option<&str>) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known(name.to_owned()));
    app.publisher = KnownOrUnknown::known(publisher.to_owned());
    if let Some(folder) = install {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    AppSnapshot {
        app,
        registry_keys: vec![key(id)],
        package_names: Vec::new(),
        install_folder: install
            .map(|folder| KnownOrUnknown::known(folder.to_owned()))
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: KnownOrUnknown::unknown("not read"),
    }
}

fn target() -> AppSnapshot {
    snapshot("{ONE}", "Acme Editor", "Acme Inc", Some(r"C:\Apps\Acme"))
}

fn text(value: &str) -> RegistryValue {
    RegistryValue {
        value_type: RegistryValueType::Sz,
        data: RegistryValueData::Text(value.to_owned()),
    }
}

fn number(value: u64) -> RegistryValue {
    RegistryValue {
        value_type: RegistryValueType::Dword,
        data: RegistryValueData::Number(value),
    }
}

fn search(
    source: FakeRegistrySearchSource,
    target: &AppSnapshot,
    others: &[AppSnapshot],
    include_32_bit: bool,
) -> crate::leftovers::registry::SoftwareRegistryResult {
    find_software_registry_keys(&source, target, others, include_32_bit)
}

fn locations(result: &crate::leftovers::registry::SoftwareRegistryResult) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

#[test]
fn software_roots_follow_bcu_order_and_the_32_bit_gate() {
    assert_eq!(
        software_roots(false),
        vec![
            kp(LM, r"SOFTWARE"),
            kp(CU, r"SOFTWARE"),
            kp(CU, r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE"),
            kp(LM, r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE"),
        ]
    );
    assert_eq!(
        software_roots(true),
        vec![
            kp(LM, r"SOFTWARE"),
            kp(CU, r"SOFTWARE"),
            kp(CU, r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE"),
            kp(LM, r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE"),
            kp(LM, r"SOFTWARE\Wow6432Node"),
            kp(CU, r"SOFTWARE\Wow6432Node"),
            kp(
                CU,
                r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node"
            ),
            kp(
                LM,
                r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node"
            ),
        ]
    );
}

#[test]
fn a_perfect_match_in_the_machine_software_root_is_found() {
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor"]);
    let target = target();
    let result = search(source, &target, &[], true);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Acme Editor"]
    );
    let leftover = &result.leftovers[0];
    assert_eq!(leftover.kind, LeftoverKind::RegistryKey);
    assert_eq!(leftover.app_id, target.app.id);
    assert_eq!(
        leftover.reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
    assert_eq!(leftover.unnamed_score, 2);
    assert_eq!(leftover.raw_score(), 4);
    assert!(leftover.tickable);
}

#[test]
fn a_name_that_does_not_match_is_not_found() {
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Unrelated Thing"]);
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
    assert!(result.problems.is_empty());
}

#[test]
fn key_blacklist_is_bcu_s_list_in_order() {
    assert_eq!(
        KEY_BLACKLIST,
        &[
            "Microsoft",
            "Wow6432Node",
            "Windows",
            "Classes",
            "Clients",
            "RegisteredApplications",
        ]
    );
}

#[test]
fn a_key_under_registered_applications_is_not_reached() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["RegisteredApplications"])
        .with_subkeys(
            &kp(LM, r"SOFTWARE\RegisteredApplications"),
            vec!["Acme Editor"],
        );
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_key_under_a_publisher_folder_gets_company_name_match() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Globex"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Globex"), vec!["Acme Editor"]);
    let target = snapshot("{ONE}", "Acme Editor", "Globex Inc", Some(r"C:\Apps\Acme"));
    let result = search(source, &target, &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Globex\Acme Editor"]
    );
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::CompanyNameMatch,
        ]
    );
    assert_eq!(result.leftovers[0].unnamed_score, 0);
}

#[test]
fn a_key_under_an_unrelated_folder_gets_no_company_name_match() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Other"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Other"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Other\Acme Editor"]
    );
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch]
    );
}

#[test]
fn a_key_at_the_deepest_level_is_found_and_one_below_it_is_not() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Vendor"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Vendor"), vec!["Sub"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Vendor\Sub"), vec!["Acme Editor", "Deep"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Vendor\Sub\Deep"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Vendor\Sub\Acme Editor"]
    );
    assert_eq!(result.leftovers[0].unnamed_score, -2);
}

#[test]
fn an_install_dir_value_inside_the_install_folder_is_an_explicit_connection() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Apps\Acme\bin"));
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Zqx Settings"]
    );
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn an_install_dir_value_outside_the_install_folder_is_not() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Other\App"));
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn an_install_dir_value_equal_to_the_install_folder_is_an_explicit_connection() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("installdir"), text(r"C:\Apps\Acme"));
    let result = search(source, &target(), &[], true);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_sibling_of_the_install_folder_is_not_an_explicit_connection() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Apps\Acme2\bin"));
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn an_exe_path_value_in_the_install_folder_is_an_explicit_connection() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(
            &key_path,
            Some("Executable"),
            text(r"C:\Apps\Acme\acme.exe"),
        );
    let result = search(source, &target(), &[], true);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn an_exe_path_value_naming_the_folder_itself_is_not() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("exe64"), text(r"C:\Apps\Acme"));
    let result = search(source, &target(), &[], true);
    // BCU checks the value's folder for an exe path, and
    // `C:\Apps` is not inside the install folder.
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn an_exe_or_dir_value_inside_the_install_folder_is_an_explicit_connection() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("Path"), text(r"C:\Apps\Acme"));
    let result = search(source, &target(), &[], true);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn an_exe_or_dir_value_outside_the_install_folder_is_not() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("AppPath"), text(r"C:\Other\acme.exe"));
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn any_other_value_inside_the_install_folder_is_an_explicit_connection() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("InstallPath"), text(r"C:\Apps\Acme\data"));
    let result = search(source, &target(), &[], true);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn the_default_value_inside_the_install_folder_is_an_explicit_connection() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, None, text(r"C:\Apps\Acme\data"));
    let result = search(source, &target(), &[], true);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_number_value_is_not_an_explicit_connection() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("InstallDir"), number(42));
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_key_under_microsoft_is_not_reached() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Microsoft"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Microsoft"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_key_under_classes_windows_or_clients_is_not_reached() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Classes", "Windows", "Clients"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Classes"), vec!["Acme Editor"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Windows"), vec!["Acme Editor"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Clients"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn the_wow6432node_key_under_software_is_not_listed() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Wow6432Node"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Wow6432Node"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], false);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn the_wow6432node_root_is_searched_when_32_bit_roots_are_on() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE\Wow6432Node"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Wow6432Node\Acme Editor"]
    );
}

#[test]
fn the_wow6432node_root_is_not_searched_when_32_bit_roots_are_off() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE\Wow6432Node"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], false);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn the_same_relative_key_in_the_64_and_32_bit_roots_is_listed_once_each() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Wow6432Node"), vec!["Acme Editor"])
        .with_subkeys(&kp(CU, r"SOFTWARE"), vec!["Acme Editor"])
        .with_subkeys(&kp(CU, r"SOFTWARE\Wow6432Node"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Acme Editor",
            r"HKEY_CURRENT_USER\SOFTWARE\Acme Editor",
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Wow6432Node\Acme Editor",
            r"HKEY_CURRENT_USER\SOFTWARE\Wow6432Node\Acme Editor",
        ]
    );
}

#[test]
fn a_key_in_a_virtual_store_root_is_found() {
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(CU, r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE"),
        vec!["Acme Editor"],
    );
    let result = search(source, &target(), &[], false);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_CURRENT_USER\SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Acme Editor"]
    );
}

#[test]
fn a_virtual_store_wow_root_is_searched_only_with_32_bit_roots() {
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(
            LM,
            r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node",
        ),
        vec!["Acme Editor"],
    );
    assert!(search(source, &target(), &[], false).leftovers.is_empty());
    let source = FakeRegistrySearchSource::new().with_subkeys(
        &kp(
            LM,
            r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node",
        ),
        vec!["Acme Editor"],
    );
    assert_eq!(
        locations(&search(source, &target(), &[], true)),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node\Acme Editor"
        ]
    );
}

#[test]
fn a_policies_key_itself_is_never_listed() {
    let key_path = kp(LM, r"SOFTWARE\Policies");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Policies"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Apps\Acme"));
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_key_under_policies_is_still_listed() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Policies"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Policies"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Policies\Acme Editor"]
    );
}

#[test]
fn a_software_key_itself_is_never_listed() {
    let key_path = kp(LM, r"SOFTWARE\Software");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Software"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Apps\Acme"));
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_registered_applications_key_itself_is_never_listed() {
    let key_path = kp(LM, r"SOFTWARE\RegisteredApplications");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["RegisteredApplications"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Apps\Acme"));
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_publisher_key_itself_is_never_listed() {
    let source = FakeRegistrySearchSource::new().with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Adobe"]);
    let target = snapshot("{ONE}", "Adobe Reader", "Adobe", Some(r"C:\Apps\Acme"));
    // `Adobe` matches `Adobe Reader` by containment, so
    // BCU would list it; a publisher's key holds other
    // products and must not be listed.
    let result = search(source, &target, &[], true);
    assert!(result.leftovers.is_empty(), "{:?}", result.leftovers);
}

#[test]
fn a_key_named_as_both_app_and_publisher_is_listed() {
    // When the publisher is the app's own name there is no
    // publisher folder holding other products: the key is
    // the product's own key, so it is listed, and no
    // company-name penalty applies.
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Pad"]);
    let target = snapshot("{ONE}", "Acme Pad", "Acme Pad", Some(r"C:\Apps\Acme"));
    let result = search(source, &target, &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Acme Pad"]
    );
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNamePerfectMatch],
        "no ItemNameEqualsCompanyName penalty when publisher equals the app name"
    );
}

#[test]
fn a_product_key_under_a_publisher_folder_is_listed() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Adobe"])
        .with_subkeys(&kp(LM, r"SOFTWARE\Adobe"), vec!["Adobe Reader"]);
    let target = snapshot("{ONE}", "Adobe Reader", "Adobe", Some(r"C:\Apps\Acme"));
    let result = search(source, &target, &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Adobe\Adobe Reader"]
    );
}

#[test]
fn a_related_key_in_another_root_is_added_with_the_source_confidence() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Apps\Acme"))
        .with_key(&kp(CU, r"SOFTWARE\Zqx Settings"));
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Zqx Settings",
            r"HKEY_CURRENT_USER\SOFTWARE\Zqx Settings",
        ]
    );
    assert_eq!(
        result.leftovers[1].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn no_related_key_is_added_when_the_mirror_does_not_exist() {
    let key_path = kp(LM, r"SOFTWARE\Zqx Settings");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Zqx Settings"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Apps\Acme"));
    let result = search(source, &target(), &[], true);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_related_key_that_was_found_gets_the_other_roots_confidence() {
    let key_path = kp(LM, r"SOFTWARE\Acme Editor");
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor"])
        .with_value(&key_path, Some("InstallDir"), text(r"C:\Apps\Acme"))
        .with_subkeys(&kp(CU, r"SOFTWARE"), vec!["Acme Editor"]);
    // Both keys are found by name. Only the machine key
    // has an explicit value, so the related pass merges
    // that confidence into the current-user key, which
    // was already found.
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Acme Editor",
            r"HKEY_CURRENT_USER\SOFTWARE\Acme Editor",
        ]
    );
    assert_eq!(
        result.leftovers[1].reasons,
        vec![
            ConfidenceReason::ProductNamePerfectMatch,
            ConfidenceReason::ExplicitConnection,
        ]
    );
}

#[test]
fn a_key_may_belong_to_a_similarly_named_app() {
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor"]);
    let target = snapshot(
        "{ONE}",
        "Acme Editor Pro",
        "Acme Inc",
        Some(r"C:\Apps\Acme"),
    );
    let other = snapshot(
        "{TWO}",
        "Acme Editor Deluxe",
        "Acme Inc",
        Some(r"C:\Apps\Other"),
    );
    let result = search(source, &target, &[other], true);
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![
            ConfidenceReason::ProductNameDodgyMatch,
            ConfidenceReason::UsedBySimilarNamedApp,
        ]
    );
}

#[test]
fn a_key_with_no_similarly_named_app_gets_no_penalty() {
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor"]);
    let target = snapshot(
        "{ONE}",
        "Acme Editor Pro",
        "Acme Inc",
        Some(r"C:\Apps\Acme"),
    );
    let other = snapshot("{TWO}", "Zed Tool", "Zed Inc", Some(r"C:\Apps\Other"));
    let result = search(source, &target, &[other], true);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ProductNameDodgyMatch]
    );
}

#[test]
fn an_unreadable_root_is_a_problem_and_the_next_root_is_still_searched() {
    let source = FakeRegistrySearchSource::new()
        .with_unreadable_key(&kp(LM, r"SOFTWARE"))
        .with_subkeys(&kp(CU, r"SOFTWARE"), vec!["Acme Editor"]);
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_CURRENT_USER\SOFTWARE\Acme Editor"]
    );
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "registry");
    assert_eq!(result.problems[0].target, r"HKEY_LOCAL_MACHINE\SOFTWARE");
}

#[test]
fn an_unreadable_key_is_still_listed_by_name_and_reported_once() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor"])
        .with_unreadable_key(&kp(LM, r"SOFTWARE\Acme Editor"));
    let result = search(source, &target(), &[], true);
    assert_eq!(
        locations(&result),
        vec![r"HKEY_LOCAL_MACHINE\SOFTWARE\Acme Editor"]
    );
    assert_eq!(result.problems.len(), 1);
    assert_eq!(
        result.problems[0].target,
        r"HKEY_LOCAL_MACHINE\SOFTWARE\Acme Editor"
    );
}

#[test]
fn duplicate_subkey_names_are_listed_once() {
    let source = FakeRegistrySearchSource::new()
        .with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor", "ACME EDITOR"]);
    let result = search(source, &target(), &[], true);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn an_unknown_app_name_is_a_problem_and_nothing_is_searched() {
    let mut target = App::from_registry_key(key("{ONE}"), KnownOrUnknown::unknown("not read"));
    target.publisher = KnownOrUnknown::known("Acme Inc".to_owned());
    target.install_folder = KnownOrUnknown::known(r"C:\Apps\Acme".to_owned());
    let snapshot = AppSnapshot {
        app: target,
        registry_keys: vec![key("{ONE}")],
        package_names: Vec::new(),
        install_folder: KnownOrUnknown::known(r"C:\Apps\Acme".to_owned()),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: KnownOrUnknown::unknown("not read"),
    };
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor"]);
    let result = search(source, &snapshot, &[], true);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn an_unknown_publisher_still_matches_on_the_name() {
    let mut target = target();
    target.app.publisher = KnownOrUnknown::unknown("publisher could not be read");
    let source =
        FakeRegistrySearchSource::new().with_subkeys(&kp(LM, r"SOFTWARE"), vec!["Acme Editor"]);
    let result = search(source, &target, &[], true);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_missing_root_lists_nothing_without_a_problem() {
    let source = FakeRegistrySearchSource::new();
    let result = search(source, &target(), &[], true);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}
