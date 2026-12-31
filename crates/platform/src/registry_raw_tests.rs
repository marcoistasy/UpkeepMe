//! Tests for the raw registry entry reader in
//! [`crate::registry_raw`]: the pure derivation helpers
//! (protected names, flags, updates, uninstaller type, hidden
//! values) and one read-only test of the real uninstall roots.

use crate::registry_apps::{RegistryHive, RegistryView};
use crate::registry_raw::{
    PROTECTED_APPS, RawValue, build_entry_from_reader, decode_value, detect_uninstaller_type,
    expand_expand_sz, first_nonempty_text, fuzzy_name_match, is_protected, is_protected_app_name,
    is_update, list_uninstall_keys, parse_flag, read_raw_uninstall_entry, wildcard_match,
};
use upkeepme_core::app::UninstallerType;

#[test]
fn the_protected_app_list_has_twelve_patterns_and_matches_like_powershell() {
    // Mole's `$script:ProtectedApps` in `ref/mole/bin/uninstall.ps1`,
    // in order. PowerShell `-like` is case-insensitive and `*` and
    // `?` are wildcards; the list is shown in full here so a
    // dropped or edited pattern fails this test.
    assert_eq!(
        PROTECTED_APPS,
        [
            "Microsoft Windows",
            "Windows Feature Experience Pack",
            "Microsoft Edge",
            "Microsoft Edge WebView2",
            "Windows Security",
            "Microsoft Visual C++ *",
            "Microsoft .NET *",
            ".NET Desktop Runtime*",
            "Microsoft Update Health Tools",
            "NVIDIA Graphics Driver*",
            "AMD Software*",
            "Intel*Driver*",
        ]
    );
    for name in [
        "Microsoft Windows",
        "Windows Feature Experience Pack",
        "Microsoft Edge",
        "Microsoft Edge WebView2",
        "Windows Security",
        "Microsoft Visual C++ Redistributable - x64",
        "Microsoft .NET Host Process",
        ".NET Desktop Runtime 8.0.0",
        "Microsoft Update Health Tools",
        "NVIDIA Graphics Driver 531.79",
        "AMD Software: Adrenalin Edition",
        "Intel(R) Graphics Driver",
        "microsoft edge",
    ] {
        assert!(is_protected_app_name(name), "{name} must be protected");
    }
    for name in [
        "Microsoft Visual C++", // the pattern needs the space and suffix
        "Microsoft Edge WebView",
        "Visual C++ Redistributable",
        "Intel Corporation",
        "AMD Ryzen",
        "Contoso Widgets",
        "",
    ] {
        assert!(!is_protected_app_name(name), "{name} must not be protected");
    }
}

#[test]
fn wildcard_match_is_powershell_like_case_insensitive_and_anchored() {
    assert!(wildcard_match("*", ""));
    assert!(wildcard_match("*", "anything at all"));
    assert!(wildcard_match("a?c", "abc"));
    assert!(!wildcard_match("a?c", "ac"));
    assert!(!wildcard_match("a?c", "abbc"));
    assert!(wildcard_match("Intel*Driver*", "intel graphics driver 1.0"));
    assert!(!wildcard_match("Intel*Driver*", "Driver for Intel"));
    assert!(wildcard_match("Microsoft Edge", "microsoft EDGE"));
    assert!(!wildcard_match("Microsoft Edge", "Microsoft Edge WebView2"));
    assert!(wildcard_match("a.c", "a.c"));
    assert!(!wildcard_match("a.c", "abc"));
}

#[test]
fn a_flag_accepts_numbers_and_text_and_missing_means_false() {
    assert!(!parse_flag(None));
    assert!(!parse_flag(Some(&RawValue::Number(0))));
    assert!(parse_flag(Some(&RawValue::Number(1))));
    assert!(parse_flag(Some(&RawValue::Number(5))));
    assert!(!parse_flag(Some(&RawValue::Text("0".to_owned()))));
    assert!(parse_flag(Some(&RawValue::Text(" 1 ".to_owned()))));
    assert!(parse_flag(Some(&RawValue::Text("-2".to_owned()))));
    assert!(parse_flag(Some(&RawValue::Text("true".to_owned()))));
    assert!(!parse_flag(Some(&RawValue::Text("False".to_owned()))));
    // Other text is not a number: Mole's TryParse fails and
    // returns false, and we do the same rather than guessing.
    assert!(!parse_flag(Some(&RawValue::Text("yes".to_owned()))));
    assert!(!parse_flag(Some(&RawValue::Text("".to_owned()))));
}

#[test]
fn an_update_is_parent_release_type_or_a_kb_default() {
    assert!(is_update(Some("Parent"), None, None));
    assert!(!is_update(Some("   "), None, None));
    assert!(!is_update(Some(""), None, None));
    assert!(!is_update(None, None, None));
    assert!(is_update(None, Some("Security Update"), None));
    assert!(is_update(None, Some("Hotfix"), None));
    assert!(is_update(None, Some("security update"), None));
    assert!(!is_update(None, Some("Service Pack"), None));
    assert!(is_update(None, None, Some("KB123456")));
    assert!(!is_update(None, None, Some("KB12")));
    assert!(!is_update(None, None, Some("KB12345x")));
    // BCU's rule is ordinal: a lower-case prefix is not `KB`.
    assert!(!is_update(None, None, Some("kb123456")));
    assert!(!is_update(None, None, Some("KB")));
    assert!(!is_update(None, None, Some("")));
}

#[test]
fn fuzzy_name_match_never_panics_inside_a_multi_byte_character() {
    // Regression: `value_name[..wanted.len()]` panicked when
    // `wanted.len()` split a multi-byte character.
    assert!(!fuzzy_name_match("ABCDEFGHIJKLé日xyz", "UninstallString"));
    assert!(!fuzzy_name_match("Café", "UninstallString"));
    assert!(!fuzzy_name_match("日本語アプリ", "UninstallString"));
    assert!(!fuzzy_name_match("Zoé", "QuietUninstallString"));
    assert!(fuzzy_name_match("UninstallString_Café", "UninstallString"));
    assert!(fuzzy_name_match(
        "UninstallString_日本語",
        "UninstallString"
    ));
    assert!(fuzzy_name_match(
        "UninstallString_Яндекс",
        "UninstallString"
    ));
}

#[test]
fn protected_means_no_remove_or_a_protected_name_only() {
    // System components and updates keep their own flags;
    // they are not protected by that alone.
    assert!(is_protected(true, false));
    assert!(is_protected(false, true));
    assert!(is_protected(true, true));
    assert!(!is_protected(false, false));
}

#[test]
fn the_uninstaller_type_comes_from_the_registry_only() {
    // WindowsInstaller first, as in BCU's GetUninstallerType.
    assert_eq!(
        detect_uninstaller_type(
            true,
            &["Inno Setup: App".to_owned()],
            "Steam App 1",
            Some(r"C:\x\un.exe")
        ),
        UninstallerType::Msiexec
    );
    // A value name carrying "Inno Setup:".
    assert_eq!(
        detect_uninstaller_type(
            false,
            &["DisplayName".to_owned(), "Inno Setup: App".to_owned()],
            "Acme",
            Some(r"C:\x\unins000.exe")
        ),
        UninstallerType::InnoSetup
    );
    // A Steam subkey.
    assert_eq!(
        detect_uninstaller_type(false, &[], "Steam App 730", None),
        UninstallerType::Steam
    );
    // A Steam uninstall URL in the command.
    assert_eq!(
        detect_uninstaller_type(
            false,
            &[],
            "Acme",
            Some(r#""C:\Steam\steam.exe" steam://uninstall/730"#)
        ),
        UninstallerType::Steam
    );
    // msiexec and Package Cache forms.
    assert_eq!(
        detect_uninstaller_type(false, &[], "{GUID}", Some(r"MsiExec.exe /X{GUID}")),
        UninstallerType::Msiexec
    );
    assert_eq!(
        detect_uninstaller_type(
            false,
            &[],
            "Acme",
            Some(
                r"C:\ProgramData\Package Cache\{33d1fd90-4274-48a1-9bc1-97e33d9c2d6f}\vcredist_x86.exe /uninstall"
            )
        ),
        UninstallerType::Msiexec
    );
    assert_eq!(
        detect_uninstaller_type(false, &[], "Acme", Some(r"C:\x\setup.msi")),
        UninstallerType::Msiexec
    );
    // A "Nullsoft" marker visible in the command itself. The
    // file scan BCU and Mole use is a later step: this reader
    // never opens the uninstaller file.
    assert_eq!(
        detect_uninstaller_type(false, &[], "Acme", Some(r"C:\x\Nullsoft\uninst.exe")),
        UninstallerType::Nsis
    );
    // Anything else is unknown, not a guess.
    assert_eq!(
        detect_uninstaller_type(false, &[], "Acme", Some(r"C:\x\uninstall.exe")),
        UninstallerType::Unknown
    );
    assert_eq!(
        detect_uninstaller_type(false, &[], "Acme", None),
        UninstallerType::Unknown
    );
}

#[test]
fn hidden_values_match_by_prefix_and_the_first_nonempty_one_wins() {
    assert!(fuzzy_name_match(
        "UninstallString_hidden",
        "UninstallString"
    ));
    assert!(fuzzy_name_match("UNINSTALLSTRING_2", "UninstallString"));
    assert!(fuzzy_name_match(
        "QuietUninstallString_hidden",
        "QuietUninstallString"
    ));
    assert!(!fuzzy_name_match(
        "QuietUninstallString_hidden",
        "UninstallString"
    ));
    assert!(!fuzzy_name_match("UninstallString", "QuietUninstallString"));
    assert!(!fuzzy_name_match("Other", "UninstallString"));
    assert_eq!(
        first_nonempty_text(&[
            RawValue::Text(String::new()),
            RawValue::Text(r"C:\x\hidden.exe".to_owned()),
            RawValue::Text(r"C:\x\other.exe".to_owned()),
        ]),
        Some(r"C:\x\hidden.exe".to_owned())
    );
    assert_eq!(first_nonempty_text(&[]), None);
    assert_eq!(first_nonempty_text(&[RawValue::Text(String::new())]), None);
    assert_eq!(
        first_nonempty_text(&[RawValue::Number(42)]),
        Some("42".to_owned())
    );
}

fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

fn fake_key() -> crate::registry_apps::UninstallKey {
    crate::registry_apps::UninstallKey {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: "Acme".to_owned(),
    }
}

#[test]
fn expand_sz_values_are_expanded_but_plain_strings_are_not() {
    let expanded = decode_value(
        windows::Win32::System::Registry::REG_EXPAND_SZ,
        &utf16_bytes(r"%ProgramFiles%\Acme"),
        "test",
        Some("InstallLocation"),
    )
    .expect("expand_sz value decodes");
    assert_eq!(
        expanded,
        RawValue::Text(format!(
            "{}\\Acme",
            std::env::var("ProgramFiles").expect("ProgramFiles is set")
        ))
    );
    let plain = decode_value(
        windows::Win32::System::Registry::REG_SZ,
        &utf16_bytes(r"%ProgramFiles%\Acme"),
        "test",
        Some("InstallLocation"),
    )
    .expect("plain string decodes");
    assert_eq!(plain, RawValue::Text(r"%ProgramFiles%\Acme".to_owned()));
    // An unknown variable is left as written, as .NET does.
    assert_eq!(
        expand_expand_sz(r"%DefinitelyNotARealVariable123%\x"),
        r"%DefinitelyNotARealVariable123%\x"
    );
}

#[test]
fn one_bad_value_makes_only_that_field_unknown_and_the_entry_stays() {
    // DisplayName is an unsupported type; everything else
    // reads fine. The entry must still be built, with a
    // problem naming DisplayName.
    let reader = |name: Option<&str>| -> Result<Option<RawValue>, crate::PlatformError> {
        Ok(match name {
            Some("DisplayName") => Some(RawValue::Text("Acme".to_owned())),
            Some("Publisher") => Some(RawValue::Text("Acme Corp".to_owned())),
            Some("UninstallString") => Some(RawValue::Text(r"C:\Apps\Acme\un.exe".to_owned())),
            _ => None,
        })
    };
    // Simulate the unsupported value at the reader level:
    // the read itself fails for DisplayName.
    let bad_reader = |name: Option<&str>| -> Result<Option<RawValue>, crate::PlatformError> {
        if name == Some("DisplayName") {
            return Err(crate::PlatformError::new(
                "read registry value",
                r"test\DisplayName (unsupported value type)",
            ));
        }
        reader(name)
    };
    let entry = build_entry_from_reader(fake_key(), Vec::new(), &bad_reader);
    assert_eq!(entry.display_name, None);
    assert_eq!(entry.publisher.as_deref(), Some("Acme Corp"));
    assert_eq!(
        entry.uninstall_string.as_deref(),
        Some(r"C:\Apps\Acme\un.exe")
    );
    assert_eq!(entry.problems.len(), 1);
    assert_eq!(entry.problems[0].field, "DisplayName");
}

#[test]
fn an_unreadable_no_remove_counts_as_protected_and_a_problem() {
    let reader = |name: Option<&str>| -> Result<Option<RawValue>, crate::PlatformError> {
        match name {
            Some("DisplayName") => Ok(Some(RawValue::Text("Acme".to_owned()))),
            Some("NoRemove") => Err(crate::PlatformError::new(
                "read registry value",
                r"test\NoRemove (unsupported value type)",
            )),
            Some("UninstallString") => Ok(Some(RawValue::Text(r"C:\x\un.exe".to_owned()))),
            _ => Ok(None),
        }
    };
    let entry = build_entry_from_reader(fake_key(), Vec::new(), &reader);
    assert!(entry.no_remove_unreadable);
    assert_eq!(entry.no_remove, None);
    assert!(entry.protected, "unreadable NoRemove counts as protected");
    assert!(
        entry
            .problems
            .iter()
            .any(|problem| problem.field == "NoRemove"),
        "problems: {:?}",
        entry.problems
    );
}

#[test]
fn an_unreadable_system_component_is_a_problem_not_a_crash() {
    let reader = |name: Option<&str>| -> Result<Option<RawValue>, crate::PlatformError> {
        match name {
            Some("DisplayName") => Ok(Some(RawValue::Text("Acme".to_owned()))),
            Some("SystemComponent") => Err(crate::PlatformError::new(
                "read registry value",
                r"test\SystemComponent (unsupported value type)",
            )),
            Some("UninstallString") => Ok(Some(RawValue::Text(r"C:\x\un.exe".to_owned()))),
            _ => Ok(None),
        }
    };
    let entry = build_entry_from_reader(fake_key(), Vec::new(), &reader);
    assert_eq!(entry.system_component, None);
    assert!(!entry.protected, "system component alone is not protected");
    assert!(
        entry
            .problems
            .iter()
            .any(|problem| problem.field == "SystemComponent"),
        "problems: {:?}",
        entry.problems
    );
}

#[test]
fn real_registry_scan_prints_counts_per_location_and_marks_flags() {
    // Read-only. The numbers depend on this PC, so the test
    // asserts only invariants that must hold for any PC: every
    // listed key is read or reported as a problem, and the
    // per-location counts add up to the total. The counts
    // themselves are printed for the report.
    let (keys, key_problems) = list_uninstall_keys();
    for err in &key_problems {
        println!("LOCATION PROBLEM {err}");
    }
    let mut per_location: Vec<((RegistryHive, RegistryView), usize)> = Vec::new();
    let mut read = 0usize;
    let mut problems = 0usize;
    let mut updates = 0usize;
    let mut system_components = 0usize;
    let mut protected = 0usize;
    for key in &keys {
        let entry = match read_raw_uninstall_entry(key) {
            Ok(entry) => entry,
            Err(err) => {
                problems += 1;
                println!("PROBLEM {}: {err}", key.full_path());
                continue;
            }
        };
        read += 1;
        updates += usize::from(entry.is_update);
        system_components += usize::from(entry.system_component == Some(true));
        protected += usize::from(entry.protected);
    }
    for hive in [RegistryHive::LocalMachine, RegistryHive::CurrentUser] {
        for view in [RegistryView::View64, RegistryView::View32] {
            let count = keys
                .iter()
                .filter(|key| key.hive == hive && key.view == view)
                .count();
            per_location.push(((hive, view), count));
            println!(
                "real uninstall keys {hive:?} {view:?}: {count}",
                hive = hive,
                view = view
            );
        }
    }
    println!(
        "real uninstall scan: {} keys, {} read, {} problems, {} updates, {} system components, {} protected",
        keys.len(),
        read,
        problems,
        updates,
        system_components,
        protected
    );
    assert_eq!(
        read + problems,
        keys.len(),
        "every key is read or a problem"
    );
    let total: usize = per_location.iter().map(|(_, count)| count).sum();
    assert_eq!(total, keys.len(), "per-location counts add up");
}
