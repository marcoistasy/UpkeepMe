//! Where the folder scan may look.

use crate::directory::{RegisteredAppLocation, directories_to_scan, scan_directories};
use crate::directory_roots::{can_hold_other_apps, is_system_name, long_spelling};

fn at(folder: &str) -> RegisteredAppLocation {
    RegisteredAppLocation {
        install_folder: Some(folder.to_owned()),
        uninstall_command: None,
        icon_source: None,
    }
}

fn allowed(parent: &str, registered: &[&str]) -> bool {
    let stock = [
        r"C:\Program Files".to_owned(),
        r"C:\Program Files (x86)".to_owned(),
    ];
    let registered: Vec<RegisteredAppLocation> =
        registered.iter().map(|folder| at(folder)).collect();
    can_hold_other_apps(parent, &stock, &registered)
}

#[test]
fn a_whole_drive_or_a_network_folder_is_never_searched() {
    for parent in [r"C:\", "C:", r"D:\", r"\\server\apps"] {
        assert!(!allowed(parent, &[]), "{parent}");
    }
    assert!(allowed(r"D:\Tools", &[]));
}

#[test]
fn windows_and_shared_folders_are_never_searched() {
    for parent in [
        r"C:\Program Files (x86)\Windows Kits\10\Kit\Tools",
        r"C:\Program Files\Acme\Installer2",
        r"C:\Program Files\Common Files\Acme",
        r"C:\ProgramData\Package Cache",
        r"C:\Windows\System32",
        r"D:\Common Files\Acme",
    ] {
        assert!(!allowed(parent, &[]), "{parent}");
    }
    assert!(allowed(r"C:\Program Files\Acme", &[]));
    assert!(allowed(r"C:\Users\Sam\Desktop\Tools", &[]));
    assert!(allowed(r"C:\Users\Sam\AppData\Local\Temp\Tools", &[]));
    assert!(is_system_name("hyper-v") && is_system_name("Windows Kits"));
    assert!(!is_system_name("Acme"));
}

#[test]
fn an_installed_apps_own_folder_is_never_searched() {
    let suite = r#""C:\PROGRAM FILES\ACME\""#;
    assert!(!allowed(r"C:\Program Files\Acme\Client", &[suite]));
    assert!(!allowed(r"C:\Program Files\Acme", &[suite]));
    assert!(allowed(r"C:\Program Files\Acme Two", &[suite]));
    // An app that claims all of Program Files, or a drive.
    for wide in [r"C:\Program Files", r"C:\"] {
        assert!(allowed(r"C:\Program Files\Acme", &[wide]), "{wide}");
    }
}

#[test]
fn steams_game_folder_is_still_searched() {
    let steam = r"C:\Program Files (x86)\Steam";
    let games = r"C:\Program Files (x86)\Steam\steamapps\common";
    assert!(allowed(games, &[steam]));
}

#[test]
fn the_parts_of_an_installed_suite_are_not_listed() {
    // One large app at `Suite`, with two parts of its own
    // registered inside it, and a third that is not.
    let base = std::env::temp_dir().join(format!("upkeepme-roots-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    for part in [
        r"Suite\Client\One",
        r"Suite\Client\Two",
        r"Suite\Client\Three",
        "Loose",
    ] {
        let folder = base.join(part);
        std::fs::create_dir_all(&folder).expect("make a test folder");
        std::fs::write(folder.join("run.exe"), b"MZ").expect("write a file");
    }
    let path = |part: &str| base.join(part).to_string_lossy().into_owned();
    let registered = [
        at(&path("Suite")),
        at(&path(r"Suite\Client\One")),
        at(&path(r"Suite\Client\Two")),
    ];
    let roots = directories_to_scan(&[path("")], &registered, &[]);
    let found = scan_directories(&roots, &registered, None, &|| false);
    let names: Vec<&str> = found
        .apps
        .iter()
        .filter_map(|app| app.name.as_known().map(String::as_str))
        .collect();
    assert_eq!(names, ["Loose"]);
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_folder_without_short_names_keeps_its_spelling() {
    assert_eq!(long_spelling(r"C:\Acme".to_owned()), r"C:\Acme");
    let gone = r"C:\NOSUCH~1\Acme";
    assert_eq!(long_spelling(gone.to_owned()), gone);
}
