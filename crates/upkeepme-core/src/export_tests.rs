//! Tests for the pure CSV and JSON export of the app list.
//!
//! The functions under test take `&[App]` and return bytes or
//! text: no file, no dialog and no Windows call, so every case
//! below runs on any machine. Unknown values are empty in CSV
//! and `null` in JSON, never `0` or an empty string standing in
//! for a failed read.

use std::time::{Duration, UNIX_EPOCH};

use crate::app::{
    App, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource,
    SizeValue,
};
use crate::export::{to_csv, to_json};

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn full_app() -> App {
    let mut app = App::from_registry_key(key("{ONE}"), KnownOrUnknown::known("Acme, Inc.".into()));
    app.publisher = KnownOrUnknown::known("Acme \"Tools\"".into());
    app.version = KnownOrUnknown::known("2.0".into());
    app.size = KnownOrUnknown::known(SizeValue {
        bytes: 1_048_576,
        source: SizeSource::Registry,
    });
    // 14 Mar 2025, 00:00 UTC.
    app.install_date = KnownOrUnknown::known(UNIX_EPOCH + Duration::from_secs(1_741_910_400));
    app.install_folder = KnownOrUnknown::known(r"C:\Program Files\Acme".into());
    app.uninstall_command = KnownOrUnknown::known(r"C:\Program Files\Acme\un.exe /S".into());
    app.package_names.push("Acme.App_1.0.0.0_x64__pub".into());
    app
}

fn csv_text(bytes: &[u8]) -> String {
    String::from_utf8(bytes.to_vec()).expect("CSV is UTF-8")
}

fn row(bytes: &[u8], line: usize) -> String {
    csv_text(bytes).lines().nth(line).expect("a row").to_owned()
}

#[test]
fn csv_starts_with_a_bom_and_a_header_and_one_row_per_app() {
    let out = to_csv(&[full_app()]);
    assert_eq!(&out[..3], &[0xEF, 0xBB, 0xBF], "UTF-8 byte order mark");
    assert_eq!(
        row(&out, 0).trim_start_matches('\u{feff}'),
        "name,publisher,version,size_bytes,size_source,install_date,source,install_folder,uninstall_command,registry_keys,package_names"
    );
    assert_eq!(
        row(&out, 1),
        r#""Acme, Inc.","Acme ""Tools""",2.0,1048576,registry,2025-03-14,registry,C:\Program Files\Acme,C:\Program Files\Acme\un.exe /S,HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{ONE},Acme.App_1.0.0.0_x64__pub"#
    );
    let empty = to_csv(&[]);
    assert_eq!(csv_text(&empty).lines().count(), 1, "header only");
}

#[test]
fn csv_quotes_commas_quotes_and_line_breaks() {
    let mut app = full_app();
    app.name = KnownOrUnknown::known("Line\nBreak".into());
    app.publisher = KnownOrUnknown::known("With, comma".into());
    app.version = KnownOrUnknown::known("He said \"hi\"".into());
    let text = csv_text(&to_csv(&[app]));
    assert!(
        text.contains(
            r#""Line
Break""#
        ),
        "a line break is quoted: {text:?}"
    );
    assert!(
        text.contains(r#""With, comma""#),
        "a comma is quoted: {text:?}"
    );
    assert!(
        text.contains(r#""He said ""hi"""#),
        "quotes double: {text:?}"
    );
}

#[test]
fn csv_neutralises_each_formula_leading_character() {
    for (value, expected) in [
        ("=1+1", "'=1+1"),
        ("+1+1", "'+1+1"),
        ("-1+1", "'-1+1"),
        ("@SUM(1)", "'@SUM(1)"),
        ("\ttabbed", "'\ttabbed"),
        ("\rcarriage", "'\rcarriage"),
    ] {
        let mut app = full_app();
        app.name = KnownOrUnknown::known(value.into());
        let text = csv_text(&to_csv(&[app]));
        let first = text.lines().nth(1).expect("the row");
        assert!(
            first.starts_with(&format!("\"{expected}\"")) || first.starts_with(expected),
            "value {value:?} must not run as a formula: {first:?}"
        );
        assert!(
            !first.starts_with(value),
            "the raw leading character stays in place: {first:?}"
        );
    }
}

#[test]
fn csv_unknown_values_are_empty_never_zero() {
    let app = App::from_registry_key(key("{ONE}"), KnownOrUnknown::unknown("no name"));
    let text = csv_text(&to_csv(&[app]));
    // Only the source and the registry key are known for a
    // bare key; every unread field is empty, never a `0`.
    assert_eq!(
        text.lines().nth(1).expect("the row"),
        ",,,,,,registry,,,HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{ONE},"
    );
}

#[test]
fn csv_keeps_japanese_and_right_to_left_names() {
    let mut app = full_app();
    app.name =
        KnownOrUnknown::known("\u{65e5}\u{672c}\u{8a9e}\u{30a8}\u{30d}\u{30ec}\u{30fc}".into());
    app.publisher = KnownOrUnknown::known("\u{05e9}\u{05dc}\u{05d5}\u{05dd}".into());
    let text = csv_text(&to_csv(&[app]));
    assert!(text.contains("\u{65e5}\u{672c}\u{8a9e}\u{30a8}\u{30d}\u{30ec}\u{30fc}"));
    assert!(text.contains("\u{05e9}\u{05dc}\u{05d5}\u{05dd}"));
}

#[test]
fn json_keeps_known_values_and_nulls_for_unknowns() {
    let out = to_json(&[full_app()]);
    assert!(out.contains(r#""name": "Acme, Inc.""#), "{out}");
    assert!(out.contains(r#""size_bytes": 1048576"#), "{out}");
    assert!(out.contains(r#""size_source": "registry""#), "{out}");
    assert!(out.contains(r#""install_date": "2025-03-14""#), "{out}");
    assert!(out.contains(r#""source": "registry""#), "{out}");
    assert!(out.contains(r#""registry_keys": ["HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{ONE}"]"#), "{out}");
    assert!(
        out.contains(r#""package_names": ["Acme.App_1.0.0.0_x64__pub"]"#),
        "{out}"
    );
    let unknown = to_json(&[App::from_registry_key(
        key("{ONE}"),
        KnownOrUnknown::unknown("no name"),
    )]);
    assert!(unknown.contains(r#""name": null"#), "{unknown}");
    assert!(unknown.contains(r#""publisher": null"#), "{unknown}");
    assert!(unknown.contains(r#""version": null"#), "{unknown}");
    assert!(unknown.contains(r#""size_bytes": null"#), "{unknown}");
    assert!(unknown.contains(r#""size_source": null"#), "{unknown}");
    assert!(unknown.contains(r#""install_date": null"#), "{unknown}");
    assert!(unknown.contains(r#""install_folder": null"#), "{unknown}");
    assert!(
        unknown.contains(r#""uninstall_command": null"#),
        "{unknown}"
    );
    assert!(!unknown.contains(": 0"), "unknown is never 0: {unknown}");
    assert!(unknown.contains(r#""registry_keys": ["HKEY_LOCAL_MACHINE\\SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\{ONE}"]"#), "{unknown}");
    assert!(unknown.contains(r#""package_names": []"#), "{unknown}");
}

#[test]
fn json_escapes_quotes_backslashes_and_controls_and_keeps_unicode() {
    let mut app = full_app();
    app.name = KnownOrUnknown::known("Quote \" backslash \\ tab\t".into());
    app.publisher = KnownOrUnknown::known("\u{65e5}\u{672c}\u{8a9e}".into());
    let out = to_json(&[app]);
    assert!(
        out.contains(r#""name": "Quote \" backslash \\ tab\t""#),
        "{out}"
    );
    assert!(
        out.contains("\u{65e5}\u{672c}\u{8a9e}"),
        "unicode stays raw: {out}"
    );
    assert!(!out.contains("\\u65e5"), "no unicode escaping: {out}");
}

#[test]
fn both_formats_list_each_app_once_in_the_order_given() {
    let first = App::from_source(
        AppSource::Steam,
        "steam-1",
        KnownOrUnknown::known("First".into()),
    );
    let second = App::from_source(
        AppSource::Store,
        "store.pkg",
        KnownOrUnknown::known("Second".into()),
    );
    let csv = csv_text(&to_csv(&[first.clone(), second.clone()]));
    assert!(csv.find("First").unwrap() < csv.find("Second").unwrap());
    let json = to_json(&[first, second]);
    assert!(json.find("First").unwrap() < json.find("Second").unwrap());
    assert_eq!(csv.lines().count(), 3);
}

#[test]
fn size_sources_and_sources_have_stable_names() {
    let mut measured = full_app();
    measured.size = KnownOrUnknown::known(SizeValue {
        bytes: 10,
        source: SizeSource::Measured,
    });
    assert!(csv_text(&to_csv(&[measured])).contains(",10,measured,"));
    let mut estimated = full_app();
    estimated.size = KnownOrUnknown::known(SizeValue {
        bytes: 10,
        source: SizeSource::Estimated,
    });
    assert!(csv_text(&to_csv(&[estimated])).contains(",10,estimated,"));
    let feature = App::from_source(
        AppSource::WindowsFeature,
        "feature.x",
        KnownOrUnknown::known("Feature".into()),
    );
    assert!(csv_text(&to_csv(&[feature])).contains(",windows-feature,"));
}
