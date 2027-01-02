//! Tests for the FirewallRules leftover search in
//! `leftovers::firewall`, against a pretend registry.
//! No real registry key is read.

use crate::fakes::FakeRegistrySearchSource;
use crate::leftovers::AppSnapshot;
use crate::leftovers::firewall::find_firewall_rules;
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

fn kp(subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

const FIREWALL_RULES: &str =
    r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules";

fn snapshot(install: Option<&str>) -> AppSnapshot {
    let mut app = App::from_registry_key(
        key("{ONE}"),
        KnownOrUnknown::known("Acme Editor".to_owned()),
    );
    if let Some(folder) = install {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    AppSnapshot {
        app,
        registry_keys: vec![key("{ONE}")],
        package_names: Vec::new(),
        install_folder: install
            .map(|folder| KnownOrUnknown::known(folder.to_owned()))
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: KnownOrUnknown::unknown("not read"),
    }
}

fn text(value: &str) -> RegistryValue {
    RegistryValue {
        value_type: RegistryValueType::Sz,
        data: RegistryValueData::Text(value.to_owned()),
    }
}

fn locations(result: &crate::leftovers::firewall::FirewallRuleSearchResult) -> Vec<&str> {
    result
        .leftovers
        .iter()
        .map(|leftover| leftover.location.as_str())
        .collect()
}

fn no_env(_name: &str) -> Option<String> {
    None
}

#[test]
fn a_rule_for_a_program_in_the_install_folder_is_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(FIREWALL_RULES),
        Some("TCP Query User{11111111-1111-1111-1111-111111111111}"),
        text(r"|OnId=|App=C:\Apps\Acme\acme.exe|Protocol=6|"),
    );
    let result = find_firewall_rules(&source, &snapshot(Some(r"C:\Apps\Acme")), &no_env);
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(
        locations(&result),
        vec![
            r"HKEY_LOCAL_MACHINE\SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules\TCP Query User{11111111-1111-1111-1111-111111111111}"
        ]
    );
    assert_eq!(result.leftovers[0].kind, LeftoverKind::RegistryValue);
    assert_eq!(
        result.leftovers[0].reasons,
        vec![ConfidenceReason::ExplicitConnection]
    );
}

#[test]
fn an_environment_variable_in_the_program_path_is_expanded() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(FIREWALL_RULES),
        Some("Rule1"),
        text(r"|App=%ACME_ROOT%\acme.exe|"),
    );
    let lookup = |name: &str| {
        if name.eq_ignore_ascii_case("ACME_ROOT") {
            Some(r"C:\Apps\Acme".to_owned())
        } else {
            None
        }
    };
    let result = find_firewall_rules(&source, &snapshot(Some(r"C:\Apps\Acme")), &lookup);
    assert_eq!(result.leftovers.len(), 1);
}

#[test]
fn a_rule_for_another_app_is_not_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(FIREWALL_RULES),
        Some("Rule1"),
        text(r"|App=C:\Apps\Other\other.exe|"),
    );
    let result = find_firewall_rules(&source, &snapshot(Some(r"C:\Apps\Acme")), &no_env);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_rule_in_a_sibling_folder_is_not_listed() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(FIREWALL_RULES),
        Some("Rule1"),
        text(r"|App=C:\Apps\Acme2\acme.exe|"),
    );
    let result = find_firewall_rules(&source, &snapshot(Some(r"C:\Apps\Acme")), &no_env);
    assert!(result.leftovers.is_empty());
}

#[test]
fn a_value_without_a_parseable_app_field_is_not_listed() {
    let source = FakeRegistrySearchSource::new()
        .with_value(
            &kp(FIREWALL_RULES),
            Some("NoMarker"),
            text(r"just some text with no marker"),
        )
        .with_value(
            &kp(FIREWALL_RULES),
            Some("EmptyApp"),
            text(r"|App=|Protocol=6|"),
        )
        .with_value(
            &kp(FIREWALL_RULES),
            Some("NoClosingPipe"),
            text(r"|App=C:\Apps\Acme\acme.exe"),
        )
        .with_value(
            &kp(FIREWALL_RULES),
            Some("NotText"),
            RegistryValue {
                value_type: RegistryValueType::Dword,
                data: RegistryValueData::Number(42),
            },
        );
    let result = find_firewall_rules(&source, &snapshot(Some(r"C:\Apps\Acme")), &no_env);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unknown_install_folder_searches_nothing() {
    let source = FakeRegistrySearchSource::new().with_value(
        &kp(FIREWALL_RULES),
        Some("Rule1"),
        text(r"|App=C:\Apps\Acme\acme.exe|"),
    );
    let result = find_firewall_rules(&source, &snapshot(None), &no_env);
    assert!(result.leftovers.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn an_unreadable_key_is_a_problem() {
    let source = FakeRegistrySearchSource::new().with_unreadable_key(&kp(FIREWALL_RULES));
    let result = find_firewall_rules(&source, &snapshot(Some(r"C:\Apps\Acme")), &no_env);
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
}

#[test]
fn an_unreadable_value_is_a_problem_and_the_others_still_run() {
    let source = FakeRegistrySearchSource::new()
        .with_value(
            &kp(FIREWALL_RULES),
            Some("Good"),
            text(r"|App=C:\Apps\Acme\acme.exe|"),
        )
        .with_value(
            &kp(FIREWALL_RULES),
            Some("Bad"),
            text(r"|App=C:\Apps\Acme\acme.exe|"),
        )
        .with_unreadable_value(&kp(FIREWALL_RULES), Some("Bad"));
    let result = find_firewall_rules(&source, &snapshot(Some(r"C:\Apps\Acme")), &no_env);
    assert_eq!(result.leftovers.len(), 1);
    assert!(result.leftovers[0].location.ends_with(r"\Good"));
    assert_eq!(result.problems.len(), 1);
}
