//! Tests for duplicate merging in [`crate::merge`]: Mole's
//! within-registry rules, BCU's between-lists scoring, the
//! Mole folder veto, fill-only merging and order freedom.

use crate::app::{
    App, AppArchitecture, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView,
    SizeSource, SizeValue, UninstallerType,
};
use crate::merge::{
    are_related, merge_into_base, merge_registry_entries, paths_equal, registry_entries_match,
    related_score, strip_string_from_version_number, uninstaller_directory,
};
use std::time::{Duration, Instant, UNIX_EPOCH};

fn key(view: RegistryView, subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view,
        subkey: subkey.to_owned(),
    }
}

fn known<T>(value: T) -> KnownOrUnknown<T> {
    KnownOrUnknown::known(value)
}

fn unknown<T>() -> KnownOrUnknown<T> {
    KnownOrUnknown::unknown("not read")
}

/// A registry app with the fields a test cares about; the
/// rest stay unknown.
fn app(
    view: RegistryView,
    subkey: &str,
    name: Option<&str>,
    publisher: Option<&str>,
    version: Option<&str>,
    folder: Option<&str>,
    command: Option<&str>,
) -> App {
    let mut app = App::from_registry_key(
        key(view, subkey),
        name.map_or_else(unknown, |text| known(text.to_owned())),
    );
    if let Some(publisher) = publisher {
        app.publisher = known(publisher.to_owned());
    }
    if let Some(version) = version {
        app.version = known(version.to_owned());
    }
    if let Some(folder) = folder {
        app.install_folder = known(folder.to_owned());
    }
    if let Some(command) = command {
        app.uninstall_command = known(command.to_owned());
    }
    app
}

fn with_size(app: &mut App, bytes: u64) -> &mut App {
    app.size = known(SizeValue {
        bytes,
        source: SizeSource::Registry,
    });
    app
}

fn with_date(app: &mut App, seconds: i64) -> &mut App {
    app.install_date = known(if seconds >= 0 {
        UNIX_EPOCH + Duration::from_secs(seconds as u64)
    } else {
        UNIX_EPOCH - Duration::from_secs((-seconds) as u64)
    });
    app
}

/// A package (Store-style) app, as a later factory would
/// produce it.
fn package(package_name: &str, name: &str, folder: Option<&str>) -> App {
    let mut app = App::from_package(package_name, known(name.to_owned()));
    if let Some(folder) = folder {
        app.install_folder = known(folder.to_owned());
    }
    app
}

/// A folder on disk with no registry entry, as step 3f
/// would produce it: no registry keys, no package names,
/// its folder is its ID.
fn unregistered_folder(name: &str, folder: &str) -> App {
    let mut app = App::from_package("Folder.Package_1.0.0.0_x64__folder", known(name.to_owned()));
    app.id = folder.to_owned();
    app.source = AppSource::Unregistered;
    app.install_folder = known(folder.to_owned());
    app.not_registered = true;
    app.current_user_only = false;
    app.package_names = Vec::new();
    app.uninstaller_type = UninstallerType::SimpleDelete;
    app.architecture = AppArchitecture::Unknown {
        reason: "not detected yet".to_owned(),
    };
    app
}

#[test]
fn strip_string_from_version_number_removes_trailing_versions() {
    assert_eq!(strip_string_from_version_number("MyApp 1.023.1"), "MyApp");
    assert_eq!(
        strip_string_from_version_number("Acme Editor 2.0"),
        "Acme Editor"
    );
    assert_eq!(strip_string_from_version_number("Acme (x64)"), "Acme");
    assert_eq!(strip_string_from_version_number("Acme v2"), "Acme");
    assert_eq!(strip_string_from_version_number("Acme CE"), "Acme");
    assert_eq!(strip_string_from_version_number("Acme"), "Acme");
    assert_eq!(strip_string_from_version_number("  "), "");
}

#[test]
fn strip_string_from_version_number_handles_non_english_names() {
    // Regression: the version stripping cut strings at byte
    // positions, panicking inside a multi-byte character.
    assert_eq!(strip_string_from_version_number("Café"), "Café");
    assert_eq!(strip_string_from_version_number("Café 1.0"), "Café");
    assert_eq!(strip_string_from_version_number("Café CE"), "Café");
    assert_eq!(strip_string_from_version_number("Café Helper"), "Café");
    assert_eq!(strip_string_from_version_number("Яндекс"), "Яндекс");
    assert_eq!(strip_string_from_version_number("Яндекс 2"), "Яндекс");
    assert_eq!(
        strip_string_from_version_number("日本語アプリ"),
        "日本語アプリ"
    );
    assert_eq!(
        strip_string_from_version_number("日本語アプリ 3.1"),
        "日本語アプリ"
    );
    assert_eq!(strip_string_from_version_number("Notepad™"), "Notepad™");
    assert_eq!(strip_string_from_version_number("Notepad™ 5.0"), "Notepad™");
    assert_eq!(strip_string_from_version_number("Zoé 2.0"), "Zoé");
    assert_eq!(strip_string_from_version_number("Zoé v"), "Zoé");
    assert_eq!(
        strip_string_from_version_number("Название продукта"),
        "Название продукта"
    );
    assert_eq!(
        strip_string_from_version_number("Название продукта 1.0"),
        "Название продукта"
    );
    // A two-byte suffix check must not split a three-byte
    // character at the end of the name either.
    assert_eq!(strip_string_from_version_number("Zoé日"), "Zoé日");
}

#[test]
fn a_full_merge_with_non_english_names_works() {
    let first = app(
        RegistryView::View64,
        "{CAFE}",
        Some("Café"),
        Some("Zoé"),
        Some("1.0"),
        Some(r"C:\Apps\Café"),
        Some(r"C:\Apps\Café\un.exe"),
    );
    let second = app(
        RegistryView::View32,
        "{CAFE32}",
        Some("Café"),
        Some("Zoé"),
        Some("1.0"),
        Some(r"C:\Apps\Café"),
        Some(r"C:\Apps\Café\un.exe"),
    );
    let merged = merge_registry_entries(vec![first, second]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].registry_keys.len(), 2);
    assert_eq!(merged[0].name.as_known().map(String::as_str), Some("Café"));
    assert_eq!(
        merged[0].publisher.as_known().map(String::as_str),
        Some("Zoé")
    );

    // A value named in Russian merges the same way.
    let russian = merge_registry_entries(vec![
        app(
            RegistryView::View64,
            "{RUS}",
            Some("Продукт"),
            Some("Название продукта"),
            Some("1.0"),
            Some(r"C:\Apps\Продукт"),
            None,
        ),
        app(
            RegistryView::View32,
            "{RUS32}",
            Some("Продукт"),
            Some("Название продукта"),
            Some("1.0"),
            Some(r"C:\Apps\Продукт"),
            None,
        ),
    ]);
    assert_eq!(russian.len(), 1);
    assert_eq!(russian[0].registry_keys.len(), 2);
    assert_eq!(
        russian[0].publisher.as_known().map(String::as_str),
        Some("Название продукта")
    );

    // And through the BCU scoring path, where trimmed names
    // are computed from non-English display names.
    let base = app(
        RegistryView::View64,
        "{ZOE}",
        Some("Zoë Editor"),
        Some("Яндекс Софт"),
        Some("2.0"),
        None,
        None,
    );
    let incoming = app(
        RegistryView::View64,
        "{ZOE2}",
        Some("Zoë Editor 2.0"),
        Some("Яндекс Софт"),
        Some("2.0"),
        None,
        None,
    );
    assert!(are_related(&base, &incoming));
    assert_eq!(merge_into_base(vec![base], vec![incoming]).len(), 1);
}

#[test]
fn uninstaller_directory_returns_the_full_directory_including_spaced_paths() {
    assert_eq!(
        uninstaller_directory(Some(r#""C:\Games\Foo\un.exe" /S"#)),
        Some(r"C:\Games\Foo".to_owned())
    );
    assert_eq!(
        uninstaller_directory(Some(r"C:\Games\Foo\un.exe /S")),
        Some(r"C:\Games\Foo".to_owned())
    );
    assert_eq!(
        uninstaller_directory(Some(r"C:\Games\Foo Bar\un.exe /S")),
        Some(r"C:\Games\Foo Bar".to_owned())
    );
    assert_eq!(
        uninstaller_directory(Some(r"C:\Games\Foobar\un.exe")),
        Some(r"C:\Games\Foobar".to_owned())
    );
    assert_eq!(uninstaller_directory(Some("un.exe")), None);
    assert_eq!(uninstaller_directory(None), None);
}

#[test]
fn orphan_folder_checks_compare_whole_path_parts() {
    let orphan = |folder: &str| {
        let mut entry = package("Contoso.Game_1.0.0.0_x64__abc", "Game", Some(folder));
        entry.not_registered = true;
        entry
    };
    let base_with = |command: &str| {
        app(
            RegistryView::View64,
            "{GAME}",
            Some("Game"),
            None,
            None,
            None,
            Some(command),
        )
    };
    // Exact folder, quoted or not.
    assert_eq!(
        related_score(&base_with(r"C:\Games\Foo\un.exe"), &orphan(r"C:\Games\Foo")),
        Some(100)
    );
    assert_eq!(
        related_score(
            &base_with(r#""C:\Games\Foo\un.exe" /S"#),
            &orphan(r"C:\Games\Foo")
        ),
        Some(100)
    );
    // A folder that is only a prefix of a longer name
    // must not match.
    assert_ne!(
        related_score(
            &base_with(r"C:\Games\Foobar\un.exe"),
            &orphan(r"C:\Games\Foo")
        ),
        Some(100)
    );
    assert_ne!(
        related_score(
            &base_with(r#""C:\Games\Foobar\un.exe" /S"#),
            &orphan(r"C:\Games\Foo")
        ),
        Some(100)
    );
    // A spaced folder, unquoted, matches its full path.
    assert_eq!(
        related_score(
            &base_with(r"C:\Games\Foo Bar\un.exe /S"),
            &orphan(r"C:\Games\Foo Bar")
        ),
        Some(100)
    );
    assert_eq!(
        merge_into_base(
            vec![base_with(r"C:\Games\Foo Bar\un.exe /S")],
            vec![orphan(r"C:\Games\Foo Bar")],
        )
        .len(),
        1
    );
    assert_eq!(
        merge_into_base(
            vec![base_with(r"C:\Games\Foobar\un.exe")],
            vec![orphan(r"C:\Games\Foo")],
        )
        .len(),
        2
    );
}

#[test]
fn paths_equal_ignores_case_and_trimming_but_not_empty() {
    assert!(paths_equal(Some(r"C:\Apps\Acme"), Some(r"c:\apps\acme\")));
    assert!(paths_equal(
        Some(r#""C:\Apps\Acme""#),
        Some(r"C:\Apps\Acme")
    ));
    assert!(!paths_equal(Some(r"C:\Apps\Acme"), Some(r"C:\Apps\Other")));
    assert!(!paths_equal(None, None));
    assert!(!paths_equal(Some(""), Some("")));
    assert!(!paths_equal(Some(r"C:\Apps\Acme"), None));
}

#[test]
fn registry_merge_by_folder_and_name() {
    let first = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un.exe"),
    );
    let second = app(
        RegistryView::View32,
        "{TWO}",
        Some("ACME"),
        Some("Other Publisher"),
        Some("2.0.0"),
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un2.exe"),
    );
    assert!(registry_entries_match(&first, &second));
    let merged = merge_registry_entries(vec![first, second]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].registry_keys.len(), 2);
}

#[test]
fn registry_merge_requires_the_name_with_the_folder() {
    let first = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        Some(r"C:\Apps\Acme"),
        None,
    );
    let second = app(
        RegistryView::View64,
        "{TWO}",
        Some("Different"),
        None,
        None,
        Some(r"C:\Apps\Acme"),
        None,
    );
    assert!(!registry_entries_match(&first, &second));
    assert_eq!(merge_registry_entries(vec![first, second]).len(), 2);
}

#[test]
fn registry_merge_by_uninstall_command_when_a_folder_is_missing() {
    let first = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un.exe"),
    );
    let second = app(
        RegistryView::View32,
        "{TWO}",
        Some("Acme (32-bit)"),
        None,
        None,
        None,
        Some(r"c:\apps\acme\UN.EXE"),
    );
    assert!(registry_entries_match(&first, &second));
    assert_eq!(merge_registry_entries(vec![first, second]).len(), 1);
}

#[test]
fn two_different_folders_never_merge_by_command() {
    let first = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\un.exe"),
    );
    let second = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme"),
        None,
        None,
        Some(r"D:\Other\Acme"),
        Some(r"C:\Apps\un.exe"),
    );
    assert!(!registry_entries_match(&first, &second));
    assert_eq!(merge_registry_entries(vec![first, second]).len(), 2);
}

#[test]
fn registry_merge_by_name_version_and_publisher() {
    let first = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un.exe"),
    );
    let second = app(
        RegistryView::View32,
        "{TWO}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        None,
        Some(r"D:\Elsewhere\un.exe"),
    );
    assert!(registry_entries_match(&first, &second));
    assert_eq!(merge_registry_entries(vec![first, second]).len(), 1);
}

#[test]
fn registry_merge_by_name_version_and_publisher_needs_all_three() {
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        None,
    );
    let wrong_publisher = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme"),
        Some("Other Corp"),
        Some("1.0.0"),
        None,
        None,
    );
    assert!(!registry_entries_match(&base, &wrong_publisher));
    let wrong_version = app(
        RegistryView::View64,
        "{THREE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("2.0.0"),
        None,
        None,
    );
    assert!(!registry_entries_match(&base, &wrong_version));
    // Missing version or publisher is not a match: empty
    // is not equal.
    let missing = app(
        RegistryView::View64,
        "{FOUR}",
        Some("Acme"),
        None,
        None,
        None,
        None,
    );
    assert!(!registry_entries_match(&base, &missing));
    assert_eq!(
        merge_registry_entries(vec![
            app(
                RegistryView::View64,
                "{ONE}",
                Some("Acme"),
                Some("Acme Corp"),
                Some("1.0.0"),
                Some(r"C:\Apps\Acme"),
                None,
            ),
            app(
                RegistryView::View64,
                "{TWO}",
                Some("Acme"),
                Some("Other Corp"),
                Some("1.0.0"),
                None,
                None,
            ),
        ])
        .len(),
        2
    );
}

#[test]
fn the_same_app_in_32_and_64_bit_merges_and_keeps_both_keys() {
    let first = app(
        RegistryView::View64,
        "{GUID}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Program Files\Acme"),
        Some(r"C:\Program Files\Acme\un.exe"),
    );
    let second = app(
        RegistryView::View32,
        "{GUID}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Program Files\Acme"),
        Some(r"C:\Program Files\Acme\un.exe"),
    );
    let merged = merge_registry_entries(vec![first, second]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].registry_keys.len(), 2);
    assert!(
        merged[0]
            .registry_keys
            .iter()
            .any(|key| key.view == RegistryView::View64)
    );
    assert!(
        merged[0]
            .registry_keys
            .iter()
            .any(|key| key.view == RegistryView::View32)
    );
}

#[test]
fn the_richer_entry_wins_but_only_fills_missing_details() {
    let mut poor = app(
        RegistryView::View64,
        "{POOR}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        None,
        None,
    );
    poor.quiet_command = known(r"C:\Apps\Acme\un.exe /S".to_owned());
    let mut rich = app(
        RegistryView::View64,
        "{RICH}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        None,
    );
    with_size(&mut rich, 4096);
    let merged = merge_registry_entries(vec![poor, rich]);
    assert_eq!(merged.len(), 1);
    let merged = &merged[0];
    assert_eq!(
        merged.id,
        r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{RICH}"
    );
    assert_eq!(merged.install_folder, known(r"C:\Apps\Acme".to_owned()));
    assert_eq!(
        merged.size,
        known(SizeValue {
            bytes: 4096,
            source: SizeSource::Registry
        })
    );
    assert_eq!(merged.version, known("1.0.0".to_owned()));
    assert_eq!(merged.publisher, known("Acme Corp".to_owned()));
    assert_eq!(
        merged.quiet_command,
        known(r"C:\Apps\Acme\un.exe /S".to_owned())
    );
    assert_eq!(merged.registry_keys.len(), 2);
}

#[test]
fn a_folder_counts_more_than_a_size_for_richness() {
    // Folder only (4) beats size only (2): the folder entry
    // is kept, and only fills its missing size.
    let folder_only = app(
        RegistryView::View64,
        "{FOLDER}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        None,
    );
    let mut size_only = app(
        RegistryView::View64,
        "{SIZE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        None,
        None,
    );
    with_size(&mut size_only, 4096);
    let merged = merge_registry_entries(vec![size_only, folder_only]);
    assert_eq!(merged.len(), 1);
    assert_eq!(
        merged[0].id,
        r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{FOLDER}"
    );
    assert_eq!(merged[0].install_folder, known(r"C:\Apps\Acme".to_owned()));
    assert_eq!(
        merged[0].size,
        known(SizeValue {
            bytes: 4096,
            source: SizeSource::Registry
        })
    );
}

#[test]
fn empty_strings_are_not_equal_folders_or_commands() {
    let first = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        Some(""),
        Some(""),
    );
    let second = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme"),
        None,
        None,
        Some(""),
        Some(""),
    );
    assert!(!registry_entries_match(&first, &second));
    assert_eq!(merge_registry_entries(vec![first, second]).len(), 2);
}

#[test]
fn a_merged_entry_is_protected_if_either_one_was() {
    let mut first = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un.exe"),
    );
    first.protected = true;
    let second = app(
        RegistryView::View32,
        "{TWO}",
        Some("Acme"),
        None,
        None,
        None,
        Some(r"C:\Apps\Acme\un.exe"),
    );
    let merged = merge_registry_entries(vec![first, second]);
    assert_eq!(merged.len(), 1);
    assert!(merged[0].protected);
}

#[test]
fn a_visible_installer_entry_keeps_its_place_over_a_hidden_msi_entry() {
    // The hidden entry is richer (folder plus size), so a
    // richness-only choice would keep it. A visible entry
    // merging with a system component or update is always
    // the one kept, in both input orders; the result is a
    // system component or update only if both were, and is
    // protected if either one was.
    let make_visible = || {
        let mut entry = app(
            RegistryView::View64,
            "{VISIBLE}",
            Some("Acme"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme"),
            Some(r"C:\Apps\Acme\setup.exe"),
        );
        entry.uninstaller_type = UninstallerType::Unknown;
        entry
    };
    let make_hidden = || {
        let mut entry = app(
            RegistryView::View32,
            "{HIDDEN}",
            Some("Acme"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme"),
            Some(r"MsiExec.exe /X{ABC123}"),
        );
        entry.uninstaller_type = UninstallerType::Msiexec;
        entry.system_component = true;
        entry.protected = true;
        with_size(&mut entry, 4096);
        entry
    };
    for merged in [
        merge_registry_entries(vec![make_visible(), make_hidden()]),
        merge_registry_entries(vec![make_hidden(), make_visible()]),
    ] {
        assert_eq!(merged.len(), 1);
        let merged = &merged[0];
        assert!(
            merged.id.contains("{VISIBLE}"),
            "visible entry must be kept, got {}",
            merged.id
        );
        assert!(!merged.system_component);
        assert!(!merged.is_update);
        assert!(merged.protected, "protected if either one was");
        assert_eq!(merged.registry_keys.len(), 2);
    }
}

#[test]
fn system_and_update_flags_survive_only_when_both_entries_had_them() {
    let make = |subkey: &str, system: bool, update: bool| {
        let mut entry = app(
            RegistryView::View64,
            subkey,
            Some("Acme"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme"),
            None,
        );
        entry.system_component = system;
        entry.is_update = update;
        entry
    };
    let both_system =
        merge_registry_entries(vec![make("{A}", true, false), make("{B}", true, false)]);
    assert!(both_system[0].system_component && !both_system[0].is_update);
    let both_update =
        merge_registry_entries(vec![make("{A}", false, true), make("{B}", false, true)]);
    assert!(both_update[0].is_update && !both_update[0].system_component);
    // Mixed: one system component, one update. Both
    // entries are hidden, so the result stays hidden and
    // keeps both flags.
    let mixed = merge_registry_entries(vec![make("{A}", true, false), make("{B}", false, true)]);
    assert!(mixed[0].system_component && mixed[0].is_update);
    // Visible with an update.
    let visible_and_update =
        merge_registry_entries(vec![make("{A}", false, false), make("{B}", false, true)]);
    assert!(!visible_and_update[0].system_component && !visible_and_update[0].is_update);
}

#[test]
fn unregistered_folder_never_replaces_a_hidden_system_component() {
    // A hidden system component merging with its own
    // folder on disk: the folder must only fill missing
    // details. The registered entry keeps its ID, source
    // and system flag, and stays hidden, in both orders.
    let make_registered = || {
        let mut entry = app(
            RegistryView::View64,
            "{SYS}",
            Some("Acme Tools"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme Tools"),
            Some(r"C:\Apps\Acme Tools\un.exe"),
        );
        entry.system_component = true;
        entry
    };
    let make_folder = || {
        let mut folder = unregistered_folder("Acme Tools", r"C:\Apps\Acme Tools");
        folder.size = known(SizeValue {
            bytes: 4096,
            source: SizeSource::Measured,
        });
        folder
    };
    let registered_id = make_registered().id;
    for merged in [
        merge_into_base(vec![make_registered()], vec![make_folder()]),
        merge_into_base(vec![make_folder()], vec![make_registered()]),
    ] {
        assert_eq!(merged.len(), 1);
        let merged = &merged[0];
        assert_eq!(merged.id, registered_id, "registered entry keeps its ID");
        assert_eq!(merged.source, AppSource::Registry);
        assert!(merged.system_component, "hidden entry stays hidden");
        assert!(!merged.is_update);
        assert!(!merged.not_registered);
        assert_eq!(merged.registry_keys.len(), 1);
        assert!(merged.package_names.is_empty());
        assert_eq!(
            merged.uninstall_command,
            known(r"C:\Apps\Acme Tools\un.exe".to_owned())
        );
        // The folder only fills what was missing: its size.
        assert_eq!(
            merged.size,
            known(SizeValue {
                bytes: 4096,
                source: SizeSource::Measured
            })
        );
    }
}

#[test]
fn unregistered_folder_never_replaces_a_visible_registered_entry() {
    let make_registered = || {
        app(
            RegistryView::View64,
            "{VIS}",
            Some("Acme Tools"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme Tools"),
            Some(r"C:\Apps\Acme Tools\un.exe"),
        )
    };
    let registered_id = make_registered().id;
    for merged in [
        merge_into_base(
            vec![make_registered()],
            vec![unregistered_folder("Acme Tools", r"C:\Apps\Acme Tools")],
        ),
        merge_into_base(
            vec![unregistered_folder("Acme Tools", r"C:\Apps\Acme Tools")],
            vec![make_registered()],
        ),
    ] {
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].id, registered_id);
        assert_eq!(merged[0].source, AppSource::Registry);
        assert!(!merged[0].not_registered);
        assert_eq!(merged[0].registry_keys.len(), 1);
    }
}

#[test]
fn both_hidden_entries_keep_both_flags_even_when_they_differ() {
    let make_registry = |subkey: &str, system: bool, update: bool| {
        let mut entry = app(
            RegistryView::View64,
            subkey,
            Some("Acme"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme"),
            None,
        );
        entry.system_component = system;
        entry.is_update = update;
        entry
    };
    // Within the registry list: system + update keeps both.
    let mixed = merge_registry_entries(vec![
        make_registry("{A}", true, false),
        make_registry("{B}", false, true),
    ]);
    assert_eq!(mixed.len(), 1);
    assert!(mixed[0].system_component && mixed[0].is_update);
    // One entry with both flags, one with only system.
    let both_and_system = merge_registry_entries(vec![
        make_registry("{A}", true, true),
        make_registry("{B}", true, false),
    ]);
    assert!(both_and_system[0].system_component && both_and_system[0].is_update);
    // Between lists, in both orders.
    for merged in [
        merge_into_base(
            vec![make_registry("{A}", true, false)],
            vec![make_registry("{B}", false, true)],
        ),
        merge_into_base(
            vec![make_registry("{A}", false, true)],
            vec![make_registry("{B}", true, false)],
        ),
    ] {
        assert_eq!(merged.len(), 1);
        assert!(
            merged[0].system_component && merged[0].is_update,
            "both hidden entries keep both flags: {merged:?}"
        );
    }
}

#[test]
fn a_visible_registered_or_store_entry_makes_a_hidden_merge_visible() {
    let registered = |subkey: &str| {
        app(
            RegistryView::View64,
            subkey,
            Some("Acme"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme"),
            None,
        )
    };
    let make_hidden = || {
        let mut entry = registered("{HIDDEN}");
        entry.system_component = true;
        entry
    };
    let store_id = "Contoso.Acme_1.0.0.0_x64__abc";
    for visible in [
        registered("{VISIBLE}"),
        package(store_id, "Acme", Some(r"C:\Apps\Acme")),
    ] {
        for (first, second) in [
            (make_hidden(), visible.clone()),
            (visible.clone(), make_hidden()),
        ] {
            // The first list may already be on screen, so its
            // row keeps its ID, whichever entry's details win.
            let first_id = first.id.clone();
            let merged = merge_into_base(vec![first], vec![second]);
            assert_eq!(merged.len(), 1);
            assert!(!merged[0].system_component && !merged[0].is_update);
            assert_eq!(merged[0].id, first_id);
            assert_eq!(merged[0].source, visible.source);
        }
    }
}

#[test]
fn empty_folders_and_empty_commands_do_not_make_entries_equal() {
    let first = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        None,
        None,
    );
    let second = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        None,
        None,
    );
    assert!(!registry_entries_match(&first, &second));
    assert_eq!(merge_registry_entries(vec![first, second]).len(), 2);
}

#[test]
fn between_lists_a_shared_folder_scores_100_and_merges() {
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un.exe"),
    );
    let incoming = package(
        "Contoso.Acme_1.0.0.0_x64__abc",
        "Something Else",
        Some(r"C:\Apps\Acme"),
    );
    assert_eq!(related_score(&base, &incoming), Some(100));
    let merged = merge_into_base(vec![base], vec![incoming]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].registry_keys.len(), 1);
    assert_eq!(
        merged[0].package_names,
        vec!["Contoso.Acme_1.0.0.0_x64__abc".to_owned()]
    );
}

#[test]
fn the_mole_folder_veto_beats_a_shared_command_between_lists() {
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\un.exe"),
    );
    let incoming = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"D:\Other\Acme"),
        Some(r"C:\Apps\un.exe"),
    );
    assert_eq!(related_score(&base, &incoming), None);
    assert!(!are_related(&base, &incoming));
    assert_eq!(merge_into_base(vec![base], vec![incoming]).len(), 2);
}

#[test]
fn a_score_of_exactly_one_is_a_match() {
    // Rating differs (-5), both 64-bit (+3), dates unknown
    // (-1), version identical (+5), publisher identical (+5),
    // names shorter than five characters (-2 and -2), and the
    // incoming folder's one-letter name (-2): exactly 1.
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        None,
        None,
    );
    let incoming = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\A"),
        None,
    );
    assert_eq!(related_score(&base, &incoming), Some(1));
    assert!(are_related(&base, &incoming));
    assert_eq!(merge_into_base(vec![base], vec![incoming]).len(), 1);
}

#[test]
fn a_shared_rating_id_can_merge_otherwise_unrelated_entries() {
    // Both sides carry the same registry key name (BCU's
    // RatingId fallback); every other scored field is
    // unknown, so the score is rating +10, both 64-bit
    // +3, dates -1, names -2, trimmed names -2 and
    // folder name -2: 6.
    let base = app(
        RegistryView::View64,
        "Steam App 730",
        None,
        None,
        None,
        None,
        None,
    );
    let incoming = app(
        RegistryView::View64,
        "Steam App 730",
        None,
        None,
        None,
        None,
        None,
    );
    assert_eq!(related_score(&base, &incoming), Some(6));
    assert!(are_related(&base, &incoming));
    assert_eq!(merge_into_base(vec![base], vec![incoming]).len(), 1);

    let different = app(
        RegistryView::View64,
        "Steam App 440",
        None,
        None,
        None,
        None,
        None,
    );
    let base = app(
        RegistryView::View64,
        "Steam App 730",
        None,
        None,
        None,
        None,
        None,
    );
    assert_eq!(related_score(&base, &different), Some(-9));
    assert_eq!(merge_into_base(vec![base], vec![different]).len(), 2);
}

#[test]
fn an_explicit_rating_id_is_used_before_the_registry_key_name() {
    // Both entries carry BCU's factory-set RatingId
    // ("Steam App 730") while their registry keys
    // differ, so the rating row must score +10, not
    // the -5 a key-name mismatch would give.
    let mut base = app(RegistryView::View64, "{ONE}", None, None, None, None, None);
    base.rating_id = Some("Steam App 730".to_owned());
    let mut incoming = app(RegistryView::View64, "{TWO}", None, None, None, None, None);
    incoming.rating_id = Some("Steam App 730".to_owned());
    assert_eq!(related_score(&base, &incoming), Some(6));
    assert_eq!(merge_into_base(vec![base], vec![incoming]).len(), 1);

    // A different RatingId scores the mismatch, as a
    // different key name would.
    let mut base = app(RegistryView::View64, "{ONE}", None, None, None, None, None);
    base.rating_id = Some("Scoop acme".to_owned());
    let mut incoming = app(RegistryView::View64, "{TWO}", None, None, None, None, None);
    incoming.rating_id = Some("Choco acme".to_owned());
    assert_eq!(related_score(&base, &incoming), Some(-9));

    // And a missing RatingId still falls back to the
    // registry key name, as before.
    let base = app(
        RegistryView::View64,
        "Steam App 730",
        None,
        None,
        None,
        None,
        None,
    );
    let incoming = app(
        RegistryView::View64,
        "Steam App 730",
        None,
        None,
        None,
        None,
        None,
    );
    assert_eq!(related_score(&base, &incoming), Some(6));
}

#[test]
fn merging_fills_a_missing_rating_id() {
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        Some(r"C:\Apps\Acme"),
        None,
    );
    let mut incoming = package(
        "Contoso.Acme_1.0.0.0_x64__abc",
        "Acme",
        Some(r"C:\Apps\Acme"),
    );
    incoming.rating_id = Some("WindowsFeature_Acme".to_owned());
    let merged = merge_into_base(vec![base], vec![incoming]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].rating_id, Some("WindowsFeature_Acme".to_owned()));
}

#[test]
fn a_trimmed_name_can_merge_entries_with_a_version_in_the_name() {
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme Editor"),
        Some("Acme Corp"),
        None,
        None,
        None,
    );
    let incoming = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme Editor 2.0"),
        Some("Acme Corp"),
        None,
        None,
        None,
    );
    assert!(are_related(&base, &incoming));
    assert_eq!(merge_into_base(vec![base], vec![incoming]).len(), 1);
}

#[test]
fn two_different_apps_with_similar_names_do_not_merge() {
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme Tools"),
        None,
        None,
        None,
        None,
    );
    let incoming = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme Photos"),
        None,
        None,
        None,
        None,
    );
    assert!(!are_related(&base, &incoming));
    assert_eq!(merge_into_base(vec![base], vec![incoming]).len(), 2);
}

#[test]
fn version_and_publisher_scores_tip_a_match() {
    // Identical name (+8), version differs (-2), publisher
    // identical (+5), both 64-bit (+3), different key names
    // (-5), dates unknown (-1), folder name unknown (-2): 6.
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme Tools"),
        Some("Acme Corp"),
        Some("1.0.0"),
        None,
        None,
    );
    let incoming = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme Tools"),
        Some("Acme Corp"),
        Some("2.0.0"),
        None,
        None,
    );
    assert_eq!(related_score(&base, &incoming), Some(6));

    // Publisher differs too (-5 instead of +5): -4, no match.
    let incoming = app(
        RegistryView::View64,
        "{THREE}",
        Some("Acme Tools"),
        Some("Other Corp"),
        Some("2.0.0"),
        None,
        None,
    );
    assert_eq!(related_score(&base, &incoming), Some(-4));
    assert_eq!(merge_into_base(vec![base], vec![incoming]).len(), 2);
}

#[test]
fn an_orphan_merges_when_the_base_command_points_inside_its_folder() {
    let mut base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        None,
        Some(r"C:\Apps\Acme\uninstall.exe /quiet"),
    );
    base.uninstaller_type = UninstallerType::Unknown;
    let mut orphan = package(
        "Contoso.Acme_1.0.0.0_x64__abc",
        "Acme",
        Some(r"C:\Apps\Acme"),
    );
    orphan.not_registered = true;
    orphan.uninstall_command = unknown();
    assert_eq!(related_score(&base, &orphan), Some(100));
    assert_eq!(merge_into_base(vec![base], vec![orphan]).len(), 1);
}

#[test]
fn between_lists_the_highest_score_wins_and_only_one_entry_merges() {
    let mut base_folder = app(
        RegistryView::View64,
        "{ZZZ}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        None,
    );
    base_folder.uninstaller_type = UninstallerType::Msiexec;
    let base_name = app(
        RegistryView::View64,
        "{AAA}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        None,
        None,
    );
    let incoming = package(
        "Contoso.Acme_1.0.0.0_x64__abc",
        "Acme",
        Some(r"C:\Apps\Acme"),
    );
    let merged = merge_into_base(vec![base_name, base_folder], vec![incoming]);
    assert_eq!(merged.len(), 2);
    let folder_entry = merged
        .iter()
        .find(|entry| entry.id.contains("{ZZZ}"))
        .expect("folder entry kept");
    assert_eq!(
        folder_entry.package_names,
        vec!["Contoso.Acme_1.0.0.0_x64__abc".to_owned()]
    );
    let name_entry = merged
        .iter()
        .find(|entry| entry.id.contains("{AAA}"))
        .expect("name entry kept");
    assert!(name_entry.package_names.is_empty());
}

#[test]
fn command_sets_move_together_and_only_when_the_kept_entry_has_no_command() {
    // Kept entry has an uninstall command: none of the
    // donor's command set, type included, may leak in.
    let mut base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un.exe"),
    );
    base.quiet_command = known(r"C:\Apps\Acme\un.exe /S".to_owned());
    base.modify_command = known(r"C:\Apps\Acme\un.exe /M".to_owned());
    let mut incoming = package(
        "Contoso.Acme_1.0.0.0_x64__abc",
        "Acme",
        Some(r"C:\Apps\Acme"),
    );
    incoming.uninstall_command = known(r"C:\Other\other.exe".to_owned());
    incoming.quiet_command = known(r"C:\Other\other.exe /quiet".to_owned());
    incoming.modify_command = known(r"C:\Other\other.exe /change".to_owned());
    incoming.uninstaller_type = UninstallerType::Msiexec;
    let merged = merge_into_base(vec![base], vec![incoming]);
    assert_eq!(
        merged[0].uninstall_command,
        known(r"C:\Apps\Acme\un.exe".to_owned())
    );
    assert_eq!(
        merged[0].quiet_command,
        known(r"C:\Apps\Acme\un.exe /S".to_owned())
    );
    assert_eq!(
        merged[0].modify_command,
        known(r"C:\Apps\Acme\un.exe /M".to_owned())
    );
    // The MergeResults rule: an incoming type is ignored
    // when the matched entry can already be uninstalled.
    assert_eq!(merged[0].uninstaller_type, UninstallerType::Unknown);

    // Kept entry has no uninstall command at all: the
    // donor's whole set moves, even over a quiet command
    // and modify command the kept entry already had.
    let mut base = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme"),
        None,
        None,
        Some(r"C:\Apps\Acme"),
        None,
    );
    base.quiet_command = known(r"C:\Apps\Acme\stale.exe /S".to_owned());
    base.modify_command = known(r"C:\Apps\Acme\stale.exe /M".to_owned());
    let mut incoming = package(
        "Contoso.Acme_1.0.0.0_x64__def",
        "Acme",
        Some(r"C:\Apps\Acme"),
    );
    incoming.uninstall_command = known(r"C:\Apps\Acme\un.exe".to_owned());
    incoming.quiet_command = known(r"C:\Apps\Acme\un.exe /S".to_owned());
    incoming.modify_command = known(r"C:\Apps\Acme\un.exe /M".to_owned());
    incoming.uninstaller_type = UninstallerType::InnoSetup;
    let merged = merge_into_base(vec![base], vec![incoming]);
    assert_eq!(
        merged[0].uninstall_command,
        known(r"C:\Apps\Acme\un.exe".to_owned())
    );
    assert_eq!(
        merged[0].quiet_command,
        known(r"C:\Apps\Acme\un.exe /S".to_owned())
    );
    assert_eq!(
        merged[0].modify_command,
        known(r"C:\Apps\Acme\un.exe /M".to_owned())
    );
    assert_eq!(merged[0].uninstaller_type, UninstallerType::InnoSetup);
}

#[test]
fn a_richer_registry_entry_with_no_command_takes_the_donor_command_set() {
    // The richer entry (folder plus size) has no uninstall
    // command; the poorer entry's whole set must move as
    // one, not field by field.
    let mut rich = app(
        RegistryView::View64,
        "{RICH}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        None,
    );
    with_size(&mut rich, 4096);
    rich.quiet_command = known(r"C:\Apps\Acme\stale.exe /S".to_owned());
    let mut poor = app(
        RegistryView::View64,
        "{POOR}",
        Some("Acme"),
        Some("Acme Corp"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un.exe"),
    );
    poor.quiet_command = known(r"C:\Apps\Acme\un.exe /quiet".to_owned());
    poor.modify_command = known(r"C:\Apps\Acme\un.exe /change".to_owned());
    poor.uninstaller_type = UninstallerType::Nsis;
    let rich_id = rich.id.clone();
    let merged = merge_registry_entries(vec![poor, rich]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].id, rich_id);
    assert_eq!(
        merged[0].uninstall_command,
        known(r"C:\Apps\Acme\un.exe".to_owned())
    );
    assert_eq!(
        merged[0].quiet_command,
        known(r"C:\Apps\Acme\un.exe /quiet".to_owned())
    );
    assert_eq!(
        merged[0].modify_command,
        known(r"C:\Apps\Acme\un.exe /change".to_owned())
    );
    assert_eq!(merged[0].uninstaller_type, UninstallerType::Nsis);
}

#[test]
fn merging_never_overwrites_a_known_value() {
    let mut base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        Some("Acme"),
        Some("1.0.0"),
        Some(r"C:\Apps\Acme"),
        Some(r"C:\Apps\Acme\un.exe"),
    );
    base.uninstaller_type = UninstallerType::Msiexec;
    let mut incoming = package(
        "Contoso.Acme_1.0.0.0_x64__abc",
        "Acme",
        Some(r"C:\Apps\Acme"),
    );
    incoming.publisher = known("Acme Corp".to_owned());
    incoming.version = known("9.9.9".to_owned());
    incoming.uninstaller_type = UninstallerType::Nsis;
    let merged = merge_into_base(vec![base], vec![incoming]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].publisher, known("Acme".to_owned()));
    assert_eq!(merged[0].version, known("1.0.0".to_owned()));
    assert_eq!(merged[0].uninstaller_type, UninstallerType::Msiexec);
}

#[test]
fn a_known_uninstaller_type_fills_an_unknown_one() {
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme"),
        None,
        None,
        Some(r"C:\Apps\Acme"),
        None,
    );
    let mut incoming = package(
        "Contoso.Acme_1.0.0.0_x64__abc",
        "Acme",
        Some(r"C:\Apps\Acme"),
    );
    incoming.uninstaller_type = UninstallerType::Msiexec;
    let merged = merge_into_base(vec![base], vec![incoming]);
    assert_eq!(merged[0].uninstaller_type, UninstallerType::Msiexec);
}

#[test]
fn install_dates_close_together_score_but_far_apart_are_unsure() {
    let mut base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme Tools"),
        None,
        None,
        None,
        None,
    );
    with_date(&mut base, 1_736_803_200);
    let mut same_day = app(
        RegistryView::View64,
        "{TWO}",
        Some("Acme Tools"),
        None,
        None,
        None,
        None,
    );
    with_date(&mut same_day, 1_736_803_200);
    // Rating mismatch (-5), name +8, both 64-bit (+3),
    // dates +5, trimmed row skipped (name matched),
    // folder name unknown -2: 9.
    assert_eq!(related_score(&base, &same_day), Some(9));

    let mut far = app(
        RegistryView::View64,
        "{THREE}",
        Some("Acme Tools"),
        None,
        None,
        None,
        None,
    );
    with_date(&mut far, 1_736_803_200 + 90 * 86_400);
    // Dates beyond 40 hours are unsure (-1):
    // -5 + 8 + 3 - 1 - 2 = 3.
    assert_eq!(related_score(&base, &far), Some(3));
}

#[test]
fn architecture_mismatch_and_match_score_as_bcu() {
    let base = app(
        RegistryView::View64,
        "{ONE}",
        Some("Acme Tools"),
        None,
        None,
        None,
        None,
    );
    assert_eq!(base.architecture, AppArchitecture::X64);
    let other = app(
        RegistryView::View32,
        "{TWO}",
        Some("Acme Tools"),
        None,
        None,
        None,
        None,
    );
    assert_eq!(other.architecture, AppArchitecture::X86);
    // Rating mismatch (-5), name +8, 64-bit mismatch (-5),
    // dates -1, folder name unknown (-2): -5.
    assert_eq!(related_score(&base, &other), Some(-5));
}

#[test]
fn shuffled_input_gives_the_same_result() {
    let entries = vec![
        app(
            RegistryView::View64,
            "{A1}",
            Some("Acme"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme"),
            Some(r"C:\Apps\Acme\un.exe"),
        ),
        app(
            RegistryView::View32,
            "{A2}",
            Some("Acme"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme"),
            Some(r"C:\Apps\Acme\un.exe"),
        ),
        app(
            RegistryView::View64,
            "{B}",
            Some("Beta"),
            Some("Beta Ltd"),
            Some("2.0"),
            Some(r"C:\Apps\Beta"),
            None,
        ),
        app(
            RegistryView::View64,
            "{C}",
            Some("Gamma"),
            None,
            None,
            None,
            None,
        ),
        app(
            RegistryView::View64,
            "{D}",
            Some("Delta"),
            None,
            None,
            Some(r"D:\Delta"),
            None,
        ),
    ];
    let expected = merge_registry_entries(entries.clone());
    assert_eq!(expected.len(), 4);
    let mut reversed = entries.clone();
    reversed.reverse();
    assert_eq!(merge_registry_entries(reversed), expected);
    let mut rotated = entries.clone();
    rotated.rotate_left(2);
    assert_eq!(merge_registry_entries(rotated), expected);

    let base = vec![
        app(
            RegistryView::View64,
            "{A1}",
            Some("Acme"),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Acme"),
            None,
        ),
        app(
            RegistryView::View64,
            "{B}",
            Some("Beta"),
            Some("Beta Ltd"),
            Some("2.0"),
            Some(r"C:\Apps\Beta"),
            None,
        ),
    ];
    let incoming = vec![
        package(
            "Contoso.Acme_1.0.0.0_x64__abc",
            "Acme",
            Some(r"C:\Apps\Acme"),
        ),
        package(
            "Contoso.Beta_2.0.0.0_x64__def",
            "Beta",
            Some(r"C:\Apps\Beta"),
        ),
    ];
    let expected = merge_into_base(base.clone(), incoming.clone());
    assert_eq!(expected.len(), 2);
    let mut base_shuffled = base.clone();
    base_shuffled.reverse();
    let mut incoming_shuffled = incoming.clone();
    incoming_shuffled.reverse();
    assert_eq!(merge_into_base(base_shuffled, incoming_shuffled), expected);
}

/// A tiny xorshift PRNG for the randomised merge test, so
/// no new dependency is needed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.0 = value;
        value.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }

    fn chance(&mut self, percent: u64) -> bool {
        self.next() % 100 < percent
    }

    fn pick<'a, T>(&mut self, choices: &'a [T]) -> &'a T {
        &choices[self.below(choices.len())]
    }
}

#[allow(clippy::type_complexity)]
#[test]
fn randomised_merging_never_panics_and_keeps_its_invariants() {
    // 2,000 lists of entries with mixed scripts, missing
    // fields, hidden entries and shared folders. Every
    // generated entry carries a `set{n}` marker in each
    // command field, so a merged command set that mixed
    // two entries is visible.
    let names = [
        "Café",
        "Café 2.0",
        "Яндекс",
        "Яндекс 3.1",
        "日本語アプリ",
        "日本語アプリ 1.0",
        "Notepad™",
        "Zoé",
        "Zoé 2.0",
        "Acme Tools",
        "Acme Tools Pro",
        "Beta",
        "Gamma 1.2",
    ];
    let publishers = ["Acme Corp", "Zoé", "Яндекс Софт", "Contoso"];
    let versions = ["1.0", "2.0", "1.0.0", "3.1"];
    let shared_folders = [
        r"C:\Apps\Café",
        r"C:\Apps\Яндекс",
        r"C:\Apps\日本語アプリ",
        r"C:\Apps\Acme Tools",
        r"C:\Program Files\Acme Tools Pro",
        r"C:\Apps\Beta",
    ];
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut counter: u64 = 0;
    for _ in 0..2000 {
        let size = 2 + rng.below(8);
        let mut entries: Vec<App> = Vec::new();
        // (subkey, folder, system_component, is_update,
        // protected_never_unlock, external_content_unknown)
        let mut owners: Vec<(String, Option<String>, bool, bool, bool, bool)> = Vec::new();
        for _ in 0..size {
            counter += 1;
            let subkey = format!("{{R{counter}}}");
            let mut entry = app(
                if rng.chance(50) {
                    RegistryView::View64
                } else {
                    RegistryView::View32
                },
                &subkey,
                if rng.chance(15) {
                    None
                } else {
                    Some(rng.pick(&names))
                },
                if rng.chance(20) {
                    None
                } else {
                    Some(rng.pick(&publishers))
                },
                if rng.chance(20) {
                    None
                } else {
                    Some(rng.pick(&versions))
                },
                None,
                None,
            );
            let folder: Option<String> = if rng.chance(20) {
                None
            } else if rng.chance(60) {
                Some((*rng.pick(&shared_folders)).to_owned())
            } else {
                Some(format!(r"C:\Apps\Unique{counter}"))
            };
            if let Some(folder) = &folder {
                entry.install_folder = known(folder.clone());
            }
            // Flags are recorded only after they are drawn,
            // below, so the tuple is pushed after them.
            // One command set per entry, marked with its
            // own number in every field that is present.
            let marker = format!("set{counter}");
            if rng.chance(70) {
                entry.uninstall_command = known(format!(r"C:\Apps\{marker}\un.exe").to_owned());
                if rng.chance(70) {
                    entry.quiet_command =
                        known(format!(r"C:\Apps\{marker}\un.exe /quiet").to_owned());
                }
                if rng.chance(70) {
                    entry.modify_command =
                        known(format!(r"C:\Apps\{marker}\un.exe /change").to_owned());
                }
                entry.uninstaller_type = match rng.below(4) {
                    0 => UninstallerType::Msiexec,
                    1 => UninstallerType::Nsis,
                    2 => UninstallerType::InnoSetup,
                    _ => UninstallerType::Unknown,
                };
            }
            if rng.chance(30) {
                entry.size = known(SizeValue {
                    bytes: 1024 * counter,
                    source: SizeSource::Registry,
                });
            }
            entry.system_component = rng.chance(15);
            entry.is_update = rng.chance(15);
            entry.protected = rng.chance(20);
            entry.protected_never_unlock = rng.chance(20);
            entry.external_content_unknown = rng.chance(20);
            owners.push((
                subkey,
                folder,
                entry.system_component,
                entry.is_update,
                entry.protected_never_unlock,
                entry.external_content_unknown,
            ));
            entries.push(entry);
        }

        let expected = merge_registry_entries(entries.clone());
        // Shuffling (reversed and PRNG-shuffled) must
        // give the same result.
        let mut reversed = entries.clone();
        reversed.reverse();
        assert_eq!(merge_registry_entries(reversed), expected);
        let mut shuffled = entries.clone();
        for index in (1..shuffled.len()).rev() {
            shuffled.swap(index, rng.below(index + 1));
        }
        assert_eq!(merge_registry_entries(shuffled), expected);
        // Split into two lists for the between-lists
        // merge too, shuffled independently.
        let (mut base, mut incoming): (Vec<App>, Vec<App>) = (Vec::new(), Vec::new());
        for (index, entry) in entries.iter().cloned().enumerate() {
            if index % 2 == 0 {
                base.push(entry);
            } else {
                incoming.push(entry);
            }
        }
        // Unregistered folders go only in the second list,
        // against a base entry whose folder is unique, so
        // the folder can only merge with that one entry.
        let registry_ids: Vec<String> = entries.iter().map(|entry| entry.id.clone()).collect();
        let mut folder_templates: Vec<(String, String, bool, bool)> = Vec::new();
        for (index, entry) in entries.iter().enumerate() {
            if index % 2 != 0 || !rng.chance(25) {
                continue;
            }
            let Some(folder) = entry.install_folder.as_known().cloned() else {
                continue;
            };
            if owners
                .iter()
                .filter(|(_, other, ..)| other.as_deref() == Some(folder.as_str()))
                .count()
                != 1
            {
                continue;
            }
            let name = entry
                .name
                .as_known()
                .cloned()
                .unwrap_or_else(|| "Folder App".to_owned());
            incoming.push(unregistered_folder(&name, &folder));
            folder_templates.push((
                entry.registry_keys[0].subkey.clone(),
                entry.id.clone(),
                entry.system_component,
                entry.is_update,
            ));
        }
        let expected_between = merge_into_base(base.clone(), incoming.clone());
        let mut base_shuffled = base.clone();
        base_shuffled.reverse();
        let mut incoming_shuffled = incoming.clone();
        incoming_shuffled.reverse();
        assert_eq!(
            merge_into_base(base_shuffled, incoming_shuffled),
            expected_between
        );

        for merged in expected.iter().chain(&expected_between) {
            // No registry key is lost or duplicated.
            let mut keys: Vec<String> = merged
                .registry_keys
                .iter()
                .map(|key| key.subkey.clone())
                .collect();
            keys.sort();
            keys.dedup();
            assert_eq!(
                keys.len(),
                merged.registry_keys.len(),
                "duplicate registry keys in a merged app"
            );
            // Two different known folders never end up in
            // one app: every contributing entry had the
            // same folder or none.
            let mut folders: Vec<String> = merged
                .registry_keys
                .iter()
                .filter_map(|key| {
                    owners
                        .iter()
                        .find(|(subkey, ..)| subkey == &key.subkey)
                        .and_then(|(_, folder, ..)| folder.clone())
                })
                .collect();
            folders.sort();
            folders.dedup();
            assert!(
                folders.len() <= 1,
                "merged app {merged:?} holds folders {folders:?}"
            );
            // A command set never mixes two entries.
            let mut markers: Vec<String> = Vec::new();
            for field in [
                &merged.uninstall_command,
                &merged.quiet_command,
                &merged.modify_command,
            ] {
                if let Some(text) = field.as_known() {
                    for word in text.split(['\\', ' ', '/']) {
                        if word.starts_with("set") {
                            markers.push(word.to_owned());
                        }
                    }
                }
            }
            markers.sort();
            markers.dedup();
            assert!(
                markers.len() <= 1,
                "merged app mixes command sets {markers:?}: {merged:?}"
            );
            // Hidden flags: when every registry contributor
            // is hidden, both flags are kept (OR); as soon
            // as one contributor is visible, both are
            // cleared. Unregistered folders in the second
            // list never change this: they only fill in.
            if !merged.registry_keys.is_empty() {
                let contributors: Vec<&(String, Option<String>, bool, bool, bool, bool)> = merged
                    .registry_keys
                    .iter()
                    .filter_map(|key| owners.iter().find(|(subkey, ..)| subkey == &key.subkey))
                    .collect();
                if contributors.len() == merged.registry_keys.len() {
                    // Both Store-only flags are ORs: any
                    // contributor's flag survives the merge.
                    assert_eq!(
                        merged.protected_never_unlock,
                        contributors.iter().any(|(_, _, _, _, never, _)| *never),
                        "never-unlock must survive from any contributor: {merged:?}"
                    );
                    assert_eq!(
                        merged.external_content_unknown,
                        contributors.iter().any(|(_, _, _, _, _, unknown)| *unknown),
                        "external_content_unknown must survive from any contributor: {merged:?}"
                    );
                    if contributors
                        .iter()
                        .all(|(_, _, system, update, ..)| *system || *update)
                    {
                        assert_eq!(
                            merged.system_component,
                            contributors.iter().any(|(_, _, system, _, _, _)| *system),
                            "both hidden: system flag must be kept: {merged:?}"
                        );
                        assert_eq!(
                            merged.is_update,
                            contributors.iter().any(|(_, _, _, update, _, _)| *update),
                            "both hidden: update flag must be kept: {merged:?}"
                        );
                    } else {
                        assert_eq!(
                            merged.system_component,
                            contributors.iter().all(|(_, _, system, _, _, _)| *system),
                            "a visible contributor clears the system flag: {merged:?}"
                        );
                        assert_eq!(
                            merged.is_update,
                            contributors.iter().all(|(_, _, _, update, _, _)| *update),
                            "a visible contributor clears the update flag: {merged:?}"
                        );
                    }
                }
            }
        }
        let mut all_keys: Vec<String> = expected
            .iter()
            .flat_map(|app| app.registry_keys.iter().map(|key| key.subkey.clone()))
            .collect();
        let mut input_keys: Vec<String> =
            owners.iter().map(|(subkey, ..)| subkey.clone()).collect();
        all_keys.sort();
        input_keys.sort();
        assert_eq!(all_keys, input_keys, "no registry key is lost");
        // Unregistered folders in the second list never
        // become the representative of a merged app: every
        // app with registry keys keeps a registered ID and
        // source. A folder's own template, when it merged
        // with nothing else, keeps its flags exactly.
        for merged in &expected_between {
            if !merged.registry_keys.is_empty() {
                assert_eq!(merged.source, AppSource::Registry, "{merged:?}");
                assert!(!merged.not_registered, "{merged:?}");
                assert!(
                    registry_ids.contains(&merged.id),
                    "merged app {merged:?} kept a non-registered ID"
                );
            }
        }
        for (subkey, id, system, update) in &folder_templates {
            let Some(merged) = expected_between
                .iter()
                .find(|merged| merged.registry_keys.iter().any(|key| &key.subkey == subkey))
            else {
                continue;
            };
            if merged.registry_keys.len() == 1 {
                assert_eq!(&merged.id, id, "folder replaced its registered entry");
                assert_eq!(merged.source, AppSource::Registry);
                assert_eq!(merged.system_component, *system);
                assert_eq!(merged.is_update, *update);
            }
        }
    }
}

#[test]
fn protected_never_unlock_and_external_content_unknown_survive_a_merge_from_either_side() {
    // Decision, recorded in `merge.rs`: both flags are
    // kept when either entry had them (OR), like
    // `protected`. A never-unlock Store package must
    // stay locked when it merges, and a manifest that
    // could not be read stays "cannot tell" when it
    // merges with an entry whose manifest was read
    // fine: the other entry's `false` is not evidence
    // about this package's manifest.
    let base = package("Acme.App_1.0.0.0_x64__abc", "Acme", Some(r"C:\Apps\Acme"));
    let mut donor = package("Acme.App_1.0.0.0_x64__abc", "Acme", Some(r"C:\Apps\Acme"));
    donor.protected_never_unlock = true;
    donor.external_content_unknown = true;
    let merged = merge_into_base(vec![base], vec![donor]);
    assert_eq!(merged.len(), 1);
    assert!(
        merged[0].protected_never_unlock,
        "donor's never-unlock flag survives"
    );
    assert!(
        merged[0].external_content_unknown,
        "donor's cannot-tell flag survives"
    );

    let mut base = package("Acme.App_1.0.0.0_x64__abc", "Acme", Some(r"C:\Apps\Acme"));
    let donor = package("Acme.App_1.0.0.0_x64__abc", "Acme", Some(r"C:\Apps\Acme"));
    base.protected_never_unlock = true;
    base.external_content_unknown = true;
    let merged = merge_into_base(vec![base], vec![donor]);
    assert_eq!(merged.len(), 1);
    assert!(
        merged[0].protected_never_unlock,
        "base's never-unlock flag survives"
    );
    assert!(
        merged[0].external_content_unknown,
        "base's cannot-tell flag survives"
    );
}

#[test]
fn empty_lists_merge_to_empty() {
    assert!(merge_registry_entries(Vec::new()).is_empty());
    assert!(merge_into_base(Vec::new(), Vec::new()).is_empty());
}

#[test]
fn merging_a_thousand_entries_stays_fast() {
    let mut entries = Vec::new();
    for i in 0..1000 {
        entries.push(app(
            RegistryView::View64,
            &format!("{{APP{i}}}"),
            Some(&format!("App {i}")),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(&format!(r"C:\Apps\App{i}")),
            Some(&format!(r"C:\Apps\App{i}\un.exe")),
        ));
    }
    let start = Instant::now();
    let merged = merge_registry_entries(entries);
    let registry_elapsed = start.elapsed();
    assert_eq!(merged.len(), 1000);

    let mut incoming = Vec::new();
    for i in 0..1000 {
        incoming.push(package(
            &format!("Contoso.App{i}_1.0.0.0_x64__abc"),
            &format!("App {i}"),
            Some(&format!(r"C:\Apps\App{i}")),
        ));
    }
    let start = Instant::now();
    let merged = merge_into_base(merged, incoming);
    let between_elapsed = start.elapsed();
    assert_eq!(merged.len(), 1000);
    println!(
        "merging 1000 registry entries took {registry_elapsed:?}, merging 1000 more took {between_elapsed:?}"
    );
    assert!(
        registry_elapsed < Duration::from_secs(10),
        "registry merge too slow: {registry_elapsed:?}"
    );
    assert!(
        between_elapsed < Duration::from_secs(10),
        "between-lists merge too slow: {between_elapsed:?}"
    );
}

#[test]
fn a_name_taken_over_during_a_merge_is_the_one_compared_next() {
    // The visible entry replaces the hidden one's name. The
    // next entry matches only that new name, and only once
    // both are trimmed of their version numbers.
    let entry = |id: &str, name: &str, folder: Option<&str>| {
        let mut entry = package(id, name, folder);
        entry.publisher = KnownOrUnknown::known("Acme Corp".to_owned());
        entry.version = KnownOrUnknown::known("12.345.6789".to_owned());
        entry
    };
    let folder = Some(r"C:\Apps\Acme");
    let mut hidden = entry("a.hidden_1_x64__p", "Runtime Support", folder);
    hidden.system_component = true;
    let visible = entry("b.visible_1_x64__p", "Acme Studio", folder);
    let last = entry("c.last_1_x64__p", "Acme Studio 12.345.6789", None);
    let alone = merge_into_base(vec![hidden.clone()], vec![last.clone()]);
    let after = merge_into_base(vec![visible.clone()], vec![last.clone()]);
    let together = merge_into_base(vec![hidden], vec![visible, last]);
    assert_eq!((alone.len(), after.len()), (2, 1), "the case needs both");
    assert_eq!(together.len(), 1);
}

// ---- Step 3i, item 4: try to break it ----

#[test]
fn five_thousand_entries_merge_without_losing_any() {
    let mut entries = Vec::new();
    for i in 0..5000 {
        entries.push(app(
            RegistryView::View64,
            &format!("{{APP{i}}}"),
            Some(&format!("App {i}")),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(&format!(r"C:\Apps\App{i}")),
            Some(&format!(r"C:\Apps\App{i}\un.exe")),
        ));
    }
    let start = Instant::now();
    let merged = merge_registry_entries(entries);
    let registry_elapsed = start.elapsed();
    assert_eq!(merged.len(), 5000);
    let mut incoming = Vec::new();
    for i in 0..5000 {
        incoming.push(package(
            &format!("Contoso.App{i}_1.0.0.0_x64__abc"),
            &format!("App {i}"),
            Some(&format!(r"C:\Apps\App{i}")),
        ));
    }
    let start = Instant::now();
    let merged = merge_into_base(merged, incoming);
    let between_elapsed = start.elapsed();
    assert_eq!(merged.len(), 5000);
    println!(
        "merging 5000 registry entries took {registry_elapsed:?}, \
         merging 5000 more took {between_elapsed:?}"
    );
    assert!(
        registry_elapsed < Duration::from_secs(10),
        "registry merge too slow: {registry_elapsed:?}"
    );
    assert!(
        between_elapsed < Duration::from_secs(10),
        "between-lists merge too slow: {between_elapsed:?}"
    );
}

#[test]
fn two_apps_installed_directly_on_the_drive_root_stay_separate() {
    // A drive root names no app: two different apps that both
    // report `C:\` must not merge on that alone.
    let first = package("Acme.One_1.0.0.0_x64__abc", "Alpha", Some(r"C:\"));
    let second = package("Contoso.Two_1.0.0.0_x64__abc", "Beta", Some(r"C:\"));
    let merged = merge_into_base(vec![first], vec![second]);
    assert_eq!(merged.len(), 2, "distinct apps on C:\\ are two apps");
    // The same app reported twice at the drive root, with the
    // same name, version and publisher, still merges.
    let mut one = package("Acme.One_1.0.0.0_x64__abc", "Alpha", Some(r"C:\"));
    one.publisher = known("Acme Corp".to_owned());
    one.version = known("1.0.0".to_owned());
    let mut two = package("Contoso.One_1.0.0.0_x64__abc", "Alpha", Some(r"C:\"));
    two.publisher = known("Acme Corp".to_owned());
    two.version = known("1.0.0".to_owned());
    assert_eq!(merge_into_base(vec![one], vec![two]).len(), 1);
}

#[test]
fn a_ten_thousand_character_name_does_not_break_merging() {
    let long_a = format!("{} A", "A".repeat(9_999));
    let long_b = format!("{} B", "B".repeat(9_999));
    let mut first = package("Acme.Long_1.0.0.0_x64__abc", &long_a, Some(r"C:\Apps\Long"));
    first.publisher = known("Acme Corp".to_owned());
    first.version = known("1.0.0".to_owned());
    let mut same = package(
        "Contoso.Long_1.0.0.0_x64__abc",
        &long_a,
        Some(r"C:\Apps\Long"),
    );
    same.publisher = known("Acme Corp".to_owned());
    same.version = known("1.0.0".to_owned());
    assert_eq!(merge_into_base(vec![first], vec![same]).len(), 1);
    // A different folder: the Mole veto keeps them apart
    // even though the names are long. (A shared folder
    // scores 100 in BCU's table, whatever the name; see
    // `between_lists_a_shared_folder_scores_100_and_merges`.)
    let mut other = package(
        "Contoso.Long_1.0.0.0_x64__abc",
        &long_b,
        Some(r"C:\Apps\Other"),
    );
    other.publisher = known("Acme Corp".to_owned());
    other.version = known("1.0.0".to_owned());
    let first = package("Acme.Long_1.0.0.0_x64__abc", &long_a, Some(r"C:\Apps\Long"));
    assert_eq!(merge_into_base(vec![first], vec![other]).len(), 2);
    // Registry rule on the same long name, no scoring involved.
    let registry = merge_registry_entries(vec![
        app(
            RegistryView::View64,
            "{LONG1}",
            Some(&long_a),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Long"),
            Some(r"C:\Apps\Long\un.exe"),
        ),
        app(
            RegistryView::View32,
            "{LONG2}",
            Some(&long_a),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Long"),
            Some(r"C:\Apps\Long\un.exe"),
        ),
    ]);
    assert_eq!(registry.len(), 1);
}

#[test]
fn right_to_left_names_merge_and_stay_apart() {
    // Hebrew and Arabic names: byte-slicing would panic on
    // these, and case folding must not mangle them.
    let hebrew = "אפליקציה";
    let arabic = "تطبيق";
    let mut first = package("Acme.Heb_1.0.0.0_x64__abc", hebrew, Some(r"C:\Apps\Heb"));
    first.publisher = known("Acme Corp".to_owned());
    first.version = known("1.0.0".to_owned());
    let mut same = package("Contoso.Heb_1.0.0.0_x64__abc", hebrew, Some(r"C:\Apps\Heb"));
    same.publisher = known("Acme Corp".to_owned());
    same.version = known("1.0.0".to_owned());
    assert_eq!(merge_into_base(vec![first], vec![same]).len(), 1);
    let mut other = package("Contoso.Ara_1.0.0.0_x64__abc", arabic, Some(r"C:\Apps\Ara"));
    other.publisher = known("Acme Corp".to_owned());
    other.version = known("1.0.0".to_owned());
    let first = package("Acme.Heb_1.0.0.0_x64__abc", hebrew, Some(r"C:\Apps\Heb"));
    assert_eq!(merge_into_base(vec![first], vec![other]).len(), 2);
    // Trailing version numbers come off RTL names as well.
    assert_eq!(
        strip_string_from_version_number(&format!("{hebrew} 2.0")),
        hebrew
    );
    // Within the registry list too.
    let registry = merge_registry_entries(vec![
        app(
            RegistryView::View64,
            "{RTL1}",
            Some(arabic),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Ara"),
            Some(r"C:\Apps\Ara\un.exe"),
        ),
        app(
            RegistryView::View32,
            "{RTL2}",
            Some(arabic),
            Some("Acme Corp"),
            Some("1.0.0"),
            Some(r"C:\Apps\Ara"),
            Some(r"C:\Apps\Ara\un.exe"),
        ),
    ]);
    assert_eq!(registry.len(), 1);
}

#[test]
fn install_folders_in_different_spellings_merge_but_empty_ones_do_not() {
    let first = package(
        "Acme.One_1.0.0.0_x64__abc",
        "Alpha",
        Some(r#""c:/apps/acme/""#),
    );
    let second = package(
        "Contoso.One_1.0.0.0_x64__abc",
        "Alpha",
        Some(r"C:\Apps\Acme"),
    );
    assert_eq!(merge_into_base(vec![first], vec![second]).len(), 1);
    // Two entries with no folder at all must not merge on
    // "the same empty folder".
    let first = package("Acme.One_1.0.0.0_x64__abc", "Alpha", Some(""));
    let second = package("Contoso.Two_1.0.0.0_x64__abc", "Beta", Some(""));
    assert_eq!(merge_into_base(vec![first], vec![second]).len(), 2);
}

#[test]
fn stray_spaces_do_not_hide_a_match_from_the_index() {
    let entry = |key: &str, name: &str, version: &str, publisher: &str, folder| {
        app(
            RegistryView::View64,
            key,
            Some(name),
            Some(publisher),
            Some(version),
            folder,
            None,
        )
    };
    let folder = Some(r"C:\Apps\Acme");
    for (first, second) in [
        // By folder and name.
        (
            entry("{ONE}", "Acme", "1.0", "Acme Corp", folder),
            entry("{TWO}", " acme ", "2.0", "Other", folder),
        ),
        // By name, version and publisher.
        (
            entry("{ONE}", "Acme", "1.0", "Acme Corp", None),
            entry("{TWO}", "Acme ", " 1.0", "ACME Corp ", None),
        ),
    ] {
        assert!(registry_entries_match(&first, &second));
        assert_eq!(merge_registry_entries(vec![first, second]).len(), 1);
    }
}
