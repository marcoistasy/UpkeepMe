//! Tests for finding missing folders and dates, and for the
//! folders that are not listed because an installed app owns
//! them. Every app here is invented.

use std::collections::BTreeSet;

use crate::engine::ownership;
use upkeepme_core::app::{
    App, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, UninstallerType,
};

use crate::engine::details::{
    find_details, folder_from_files, folder_from_uninstaller, product_code_without_folder,
};

fn belongs_to_an_installed_app(folder: &App, apps: &[App]) -> bool {
    ownership::belongs_to_an_installed_app(folder, apps, &BTreeSet::new())
}

const CODE: &str = "{12345678-9ABC-DEF0-1234-56789ABCDEF0}";

fn lookup(name: &str) -> Option<String> {
    Some(
        match name {
            "SystemRoot" => r"C:\Windows",
            "ProgramFiles" => r"C:\Program Files",
            "ProgramFiles(x86)" => r"C:\Program Files (x86)",
            "ProgramData" => r"C:\ProgramData",
            _ => return None,
        }
        .to_owned(),
    )
}

fn registered(key: &str, name: &str, folder: Option<&str>) -> App {
    let mut app = App::from_registry_key(
        RegistryKeyRef {
            hive: RegistryHive::LocalMachine,
            view: RegistryView::View64,
            subkey: key.to_owned(),
        },
        KnownOrUnknown::known(name.to_owned()),
    );
    if let Some(folder) = folder {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    app
}

fn loose(folder: &str) -> App {
    let name = folder.rsplit('\\').next().unwrap_or("").to_owned();
    let mut app = App::from_source(AppSource::Unregistered, folder, KnownOrUnknown::known(name));
    app.install_folder = KnownOrUnknown::known(folder.to_owned());
    app.not_registered = true;
    app
}

fn files(files: &[&str]) -> Option<String> {
    let files: Vec<String> = files.iter().map(|file| (*file).to_owned()).collect();
    folder_from_files(&files, &lookup)
}

#[test]
fn an_msi_folder_is_the_shortest_one_with_a_program_program_files_first() {
    assert_eq!(
        files(&[
            r"C:\Program Files\Acme\bin\tool.exe",
            r"C:\Program Files\Acme\Acme.EXE",
            r"C:\A\helper.exe",
        ])
        .as_deref(),
        Some(r"C:\Program Files\Acme")
    );
    assert_eq!(
        files(&[r"C:\Users\Sam\AppData\Local\Acme\acme.exe"]).as_deref(),
        Some(r"C:\Users\Sam\AppData\Local\Acme")
    );
}

#[test]
fn a_shared_or_system_folder_is_never_an_apps_folder() {
    for file in [
        r"C:\Windows\System32\acme.exe",
        r"C:\Program Files\acme.exe",
        r"C:\Program Files (x86)\acme.exe",
        r"C:\ProgramData\acme.exe",
        r"C:\acme.exe",
        r"C:\Program Files\Common Files\Acme\acme.exe",
        // No program at all: BCU would guess, this does not.
        r"C:\Program Files\Acme\readme.txt",
        r"C:\Program Files\Acme\é",
        "",
    ] {
        assert_eq!(files(&[file]), None, "{file}");
    }
}

#[test]
fn only_an_msi_entry_without_a_folder_is_looked_up() {
    let mut app = registered(CODE, "Acme", None);
    assert_eq!(product_code_without_folder(&app), None, "not an MSI");
    app.uninstaller_type = UninstallerType::Msiexec;
    assert_eq!(product_code_without_folder(&app), Some(CODE));
    app.install_folder = KnownOrUnknown::known(r"C:\Acme".to_owned());
    assert_eq!(product_code_without_folder(&app), None);
}

#[test]
fn an_nsis_or_inno_uninstaller_gives_its_folder_and_others_do_not() {
    let folder = |command: &str, kind| {
        let mut app = registered("a", "Acme", None);
        app.uninstall_command = KnownOrUnknown::known(command.to_owned());
        app.uninstaller_type = kind;
        folder_from_uninstaller(&app, &lookup)
    };
    let own = Some(r"C:\Program Files\Acme".to_owned());
    assert_eq!(
        folder(
            r#""C:\Program Files\Acme\Uninstall Acme.exe" /allusers"#,
            UninstallerType::Nsis
        ),
        own
    );
    assert_eq!(
        folder(
            r#""C:\Program Files\Acme\unins000.exe""#,
            UninstallerType::Unknown
        ),
        own
    );
    for other in [
        r#""C:\ProgramData\Package Cache\{1}\setup.exe" /uninstall"#,
        r#""C:\Users\Sam\.tools\bin\tool.exe" self uninstall"#,
        "MsiExec.exe /X{1}",
    ] {
        assert_eq!(folder(other, UninstallerType::Unknown), None, "{other}");
    }
}

#[test]
fn a_folder_that_holds_an_installed_app_is_not_unregistered() {
    let apps = [registered(
        "a",
        "Runtime 8.0",
        Some(r"C:\Program Files\run\shared\8.0"),
    )];
    assert!(belongs_to_an_installed_app(
        &loose(r"C:\Program Files\run"),
        &apps
    ));
    for other in [r"C:\Program Files\ru", r"C:\Program Files\run2"] {
        assert!(
            !belongs_to_an_installed_app(&loose(other), &apps),
            "{other}"
        );
    }
}

#[test]
fn an_updater_folder_belongs_to_its_app_only_while_that_is_installed() {
    let folder = loose(r"C:\Users\Sam\AppData\Local\acme-notes-updater");
    let app = registered(
        "a",
        "Acme Notes 1.30.29",
        Some(r"C:\Program Files\Acme Notes"),
    );
    assert!(belongs_to_an_installed_app(&folder, &[app]));
    let other = registered("a", "Acme", Some(r"C:\Program Files\Acme"));
    assert!(!belongs_to_an_installed_app(&folder, &[other]));
    assert!(!belongs_to_an_installed_app(&folder, &[]));
    assert!(!belongs_to_an_installed_app(
        &loose(r"C:\x\-updater"),
        &[registered("a", "", None)]
    ));
}

#[test]
fn a_vendor_and_product_folder_matches_only_an_app_without_a_folder() {
    let folder = loose(r"C:\Users\Sam\AppData\Local\Programs\Acme\Launcher");
    let mut app = registered("a", "Acme Launcher", None);
    assert!(belongs_to_an_installed_app(
        &folder,
        std::slice::from_ref(&app)
    ));
    app.install_folder = KnownOrUnknown::known(r"C:\Elsewhere".to_owned());
    assert!(!belongs_to_an_installed_app(
        &folder,
        std::slice::from_ref(&app)
    ));
    // Another folder nobody registered proves nothing.
    assert!(!belongs_to_an_installed_app(
        &folder,
        &[loose(r"C:\Acme Launcher")]
    ));
}

#[test]
fn a_real_folder_and_date_are_found_from_the_uninstaller() {
    let root = std::env::temp_dir().join(format!("upkeepme-details-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("make the test folder");
    let file = root.join("unins000.exe");
    std::fs::write(&file, b"MZ").expect("write a file");
    let mut app = registered("a", "Acme", None);
    app.uninstall_command = KnownOrUnknown::known(format!("\"{}\"", file.display()));
    let mut gone = registered("b", "Gone", None);
    gone.uninstall_command = KnownOrUnknown::known(r#""C:\No Such\unins000.exe""#.to_owned());
    let found = find_details(
        &[app.clone(), gone],
        &std::collections::HashMap::new(),
        &lookup,
        &|| false,
    );
    let details = &found[&app.id];
    assert_eq!(details.install_folder.as_deref(), root.to_str());
    let now = platform::local_day(std::time::SystemTime::now()).expect("today");
    let date = details.install_date.expect("a date");
    assert!(
        now.duration_since(date)
            .is_ok_and(|age| age.as_secs() <= 86_400)
    );
    assert_eq!(found.len(), 1, "nothing is guessed for a missing folder");
    let _ = std::fs::remove_dir_all(&root);
}

/// A folder one level inside a vendor's.
fn below_vendor(folder: &str) -> App {
    let mut app = loose(folder);
    let vendor = folder.rsplit('\\').nth(1).unwrap_or("").to_owned();
    app.publisher = KnownOrUnknown::known(vendor);
    app
}

#[test]
fn a_folder_with_an_installed_msi_apps_files_belongs_to_it() {
    let app = registered(CODE, "Acme Tools", None);
    let codes = ownership::all_product_codes(&[app.clone(), registered("Acme", "Acme", None)]);
    assert_eq!(codes, [CODE]);
    let files = [(
        CODE.to_owned(),
        vec![r"C:\Program Files\ACME\Kit\x64\part.dll".to_owned()],
    )]
    .into();
    let owned = ownership::folders_of(&files);
    let belongs = |folder: &str| {
        ownership::belongs_to_an_installed_app(&loose(folder), std::slice::from_ref(&app), &owned)
    };
    assert!(belongs(r"C:\Program Files\Acme\Kit"));
    assert!(belongs(r"C:\Program Files\Acme\Kit\x64"));
    // Beside it, and a name that only begins the same.
    assert!(!belongs(r"C:\Program Files\Acme\Other"));
    assert!(!belongs(r"C:\Program Files\Acme\Ki"));
}

#[test]
fn a_part_beside_its_app_belongs_to_it_only_inside_the_vendors_folder() {
    let apps = [registered(
        "a",
        "Acme Play",
        Some(r"C:\Program Files\Acme\Launcher\"),
    )];
    let part = |folder: &str| belongs_to_an_installed_app(&below_vendor(folder), &apps);
    assert!(part(r"C:\Program Files\Acme\Launcher Core"));
    assert!(part(r"C:\Program Files\Acme\launcher-helper"));
    assert!(!part(r"C:\Program Files\Acme\Launchers"));
    assert!(!part(r"C:\Program Files\Acme\Other"));
    // Directly below Program Files, `Paint Plus` is another app.
    let paint = [registered("b", "Paint", Some(r"C:\Program Files\Paint"))];
    let plus = loose(r"C:\Program Files\Paint Plus");
    assert!(!belongs_to_an_installed_app(&plus, &paint));
}

#[test]
fn unregistered_apps_do_not_own_folders() {
    // A folder above an unregistered folder is not thereby
    // part of an installed app: only registered entries own
    // folders. Only the installed-folder check could make
    // this candidate belong, via the unregistered entry.
    let candidate = loose(r"C:\Program Files\Acme");
    let unregistered = loose(r"C:\Program Files\Acme\Launcher");
    assert!(!belongs_to_an_installed_app(&candidate, &[unregistered]));
}

#[test]
fn an_unreadable_installer_list_lists_no_folder_and_reports_a_problem() {
    // Invented app and a temporary folder only: the Installer
    // list cannot be read, so the folder scan must list
    // nothing rather than guess which folders are parts of
    // installed apps.
    let base = std::env::temp_dir().join(format!("upkeepme-msi-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let app_folder = base.join("PF\\Acme");
    std::fs::create_dir_all(&app_folder).expect("make the app folder");
    std::fs::write(app_folder.join("acme.exe"), b"MZ").expect("write a file");
    let stock = vec![base.join("PF").to_string_lossy().into_owned()];
    let apps = vec![registered(CODE, "Acme Tools", None)];
    let result = crate::engine::real::scan_folders_with_roots(
        &apps,
        Err(platform::PlatformError::new(
            "read the component list",
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Microsoft\Windows\CurrentVersion\Installer",
        )),
        &|| false,
        &stock,
        &[],
        None,
    );
    assert!(result.apps.is_empty(), "no folder is listed");
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "folder");
    assert!(
        result.problems[0]
            .reason
            .contains("read the component list")
    );
    let _ = std::fs::remove_dir_all(&base);
}

#[test]
fn a_vendors_updater_belongs_to_its_installed_app() {
    let updater = below_vendor(r"C:\Program Files (x86)\Acme\Update");
    let browser = registered("a", "Browser", Some(r"C:\Program Files\Acme\Browser\App"));
    assert!(belongs_to_an_installed_app(&updater, &[browser]));
    let other = registered("b", "Other", Some(r"C:\Program Files\Other\App"));
    assert!(!belongs_to_an_installed_app(&updater, &[other]));
    assert!(!belongs_to_an_installed_app(&updater, &[]));
}
