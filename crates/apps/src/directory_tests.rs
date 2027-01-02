//! Tests for the unregistered-app directory scan:
//! depth, the 40-program limit, `bin`-style and
//! language folders, `7z.exe`, junctions, whole-segment
//! skip comparisons, shared-parent and drive-root extra
//! roots, cancellation and unreadable folders. All
//! inside a temporary folder tree the test creates.

use crate::directory::{RegisteredAppLocation, directories_to_scan, scan_directories};
use crate::scan_registry;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempTree {
    root: PathBuf,
}

impl TempTree {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // The process ID matters when each test runs in its own
        // process: the counter then starts at 0 every time.
        let process = std::process::id();
        let root = std::env::temp_dir().join(format!("upkeepme-3f-{stamp}-{process}-{n}"));
        std::fs::create_dir_all(&root).expect("create temp tree root");
        Self { root }
    }

    fn path(&self, parts: &str) -> String {
        self.root
            .join(parts)
            .to_str()
            .expect("temp path")
            .to_owned()
    }

    fn dir(&self, parts: &str) -> String {
        let path = self.root.join(parts);
        std::fs::create_dir_all(&path).expect("create temp directory");
        self.path(parts)
    }

    fn file(&self, parts: &str, contents: &str) -> String {
        let path = self.root.join(parts);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent directory");
        }
        std::fs::write(&path, contents).expect("write temp file");
        self.path(parts)
    }

    fn exe(&self, parts: &str) -> String {
        self.file(parts, "exe")
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn never_cancel() -> impl Fn() -> bool {
    || false
}

fn names(result: &crate::ScanResult) -> Vec<String> {
    let mut names: Vec<String> = result
        .apps
        .iter()
        .filter_map(|app| app.name.as_known().cloned())
        .collect();
    names.sort();
    names
}

fn app_at(folder: &str) -> RegisteredAppLocation {
    RegisteredAppLocation {
        install_folder: Some(folder.to_owned()),
        uninstall_command: None,
        icon_source: None,
    }
}

fn app_with_icon(icon: String) -> RegisteredAppLocation {
    RegisteredAppLocation {
        install_folder: None,
        uninstall_command: None,
        icon_source: Some(icon),
    }
}

#[test]
fn a_folder_with_executables_becomes_a_not_registered_app() {
    let tree = TempTree::new();
    tree.exe(r"PF\Acme\acme.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert!(result.problems.is_empty());
    assert_eq!(names(&result), vec!["Acme".to_owned()]);
    let app = &result.apps[0];
    assert!(app.not_registered);
    assert_eq!(app.source, upkeepme_core::app::AppSource::Unregistered);
    assert_eq!(app.id, tree.path(r"PF\Acme"));
    assert_eq!(
        app.install_folder,
        upkeepme_core::app::KnownOrUnknown::known(tree.path(r"PF\Acme"))
    );
    // The parent is the scan root, so there is no
    // publisher: the publisher comes from the parent
    // folder only when that parent is not a scan root.
    assert!(!app.publisher.is_known());
    // Install date comes from the folder's creation time.
    assert!(app.install_date.is_known());
}

#[test]
fn the_folder_upkeepme_runs_from_is_never_listed() {
    // The app itself sits in a program folder with an exe, and
    // its own folder is a scan root. It is passed in as a
    // folder to leave out, and its children are not listed.
    let tree = TempTree::new();
    tree.exe(r"PF\UpkeepMe\upkeepme.exe");
    tree.exe(r"PF\UpkeepMe\upkeepme-helper.exe");
    tree.exe(r"PF\Acme\acme.exe");
    let own = tree.path(r"PF\UpkeepMe");
    let result = scan_directories(&[tree.path(r"PF")], &[], Some(&own), &never_cancel());
    assert_eq!(names(&result), vec!["Acme".to_owned()]);
}

#[test]
fn a_look_inside_own_folder_is_never_listed() {
    // The own folder is not itself an app: a helper exe in
    // it does not make a row even when the own folder is
    // passed as a root of its own.
    let tree = TempTree::new();
    tree.exe(r"PF\UpkeepMe\upkeepme-helper.exe");
    let own = tree.path(r"PF\UpkeepMe");
    let result = scan_directories(std::slice::from_ref(&own), &[], Some(&own), &never_cancel());
    assert!(result.apps.is_empty(), "{:?}", result.apps.len());
}

#[test]
fn a_level_two_folder_takes_its_publisher_from_its_parent() {
    let tree = TempTree::new();
    tree.exe(r"PF\Vendor\DeepApp\deep.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert_eq!(result.apps.len(), 1);
    assert_eq!(
        result.apps[0].publisher,
        upkeepme_core::app::KnownOrUnknown::known("Vendor".to_owned())
    );
}

#[test]
fn a_bin_style_name_with_a_separator_is_named_after_its_parent() {
    let tree = TempTree::new();
    tree.exe(r"PF\Squirrel\app-1.2.3\x.exe");
    tree.exe(r"PF\Tool\app2\tool.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert_eq!(
        names(&result),
        vec!["Squirrel".to_owned(), "Tool".to_owned()]
    );
    let squirrel = result
        .apps
        .iter()
        .find(|app| app.name.as_known() == Some(&"Squirrel".to_owned()))
        .expect("Squirrel app");
    assert_eq!(
        squirrel.install_folder,
        upkeepme_core::app::KnownOrUnknown::known(tree.path(r"PF\Squirrel"))
    );
}

#[test]
fn names_that_only_start_with_a_bin_word_are_normal_folders() {
    let tree = TempTree::new();
    tree.exe(r"PF\WinRAR\winrar.exe");
    tree.exe(r"PF\AppName\app.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert_eq!(
        names(&result),
        vec!["AppName".to_owned(), "WinRAR".to_owned()],
        "WinRAR and AppName are not bin-style folders"
    );
}

#[test]
fn exactly_forty_programs_list_but_forty_one_do_not() {
    let tree = TempTree::new();
    for i in 0..40 {
        tree.exe(&format!(r"PF\Forty\app{i}.exe"));
    }
    for i in 0..41 {
        tree.exe(&format!(r"PF\FortyOne\app{i}.exe"));
    }
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert!(result.problems.is_empty());
    assert_eq!(names(&result), vec!["Forty".to_owned()]);
}

#[test]
fn level_two_folders_are_scanned_but_level_three_are_not() {
    let tree = TempTree::new();
    tree.exe(r"PF\Vendor\DeepApp\deep.exe");
    tree.exe(r"PF\Vendor\TooDeep\Inner\inner.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert_eq!(names(&result), vec!["DeepApp".to_owned()]);
}

#[test]
fn a_folder_named_bin_reports_its_parent_as_the_app() {
    let tree = TempTree::new();
    tree.exe(r"PF\Vendor\bin\vendor.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert_eq!(result.apps.len(), 1);
    assert_eq!(
        result.apps[0].name,
        upkeepme_core::app::KnownOrUnknown::known("Vendor".to_owned())
    );
    assert_eq!(
        result.apps[0].install_folder,
        upkeepme_core::app::KnownOrUnknown::known(tree.path(r"PF\Vendor"))
    );
}

#[test]
fn a_bin_subfolder_reports_its_parent_as_the_app() {
    let tree = TempTree::new();
    tree.exe(r"PF\Tool\bin\tool.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert_eq!(result.apps.len(), 1);
    assert_eq!(
        result.apps[0].name,
        upkeepme_core::app::KnownOrUnknown::known("Tool".to_owned())
    );
    assert_eq!(
        result.apps[0].install_folder,
        upkeepme_core::app::KnownOrUnknown::known(tree.path(r"PF\Tool"))
    );
}

#[test]
fn language_folders_and_7z_are_not_counted_as_programs() {
    let tree = TempTree::new();
    // `en-US` holds an executable, but language folders
    // are skipped, so the parent has no programs of its
    // own and the scan looks one level deeper instead.
    tree.exe(r"PF\LangApp\en-US\lang.exe");
    tree.exe(r"PF\Only7z\7z.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert!(
        result.apps.is_empty(),
        "no app from a language folder or a lone 7z.exe"
    );
}

#[test]
fn a_folder_registered_under_foo_does_not_skip_foobar() {
    let tree = TempTree::new();
    tree.exe(r"PF\Foo\foo.exe");
    tree.exe(r"PF\Foobar\foobar.exe");
    let registered = vec![app_at(tree.path(r"PF\Foo").as_str())];
    let result = scan_directories(&[tree.path(r"PF")], &registered, None, &never_cancel());
    assert_eq!(names(&result), vec!["Foobar".to_owned()]);
}

#[test]
fn an_icon_with_a_trailing_index_skips_its_folder_not_the_first_word() {
    let tree = TempTree::new();
    tree.exe(r"PF\Foo\foo.exe");
    tree.exe(r"PF\Other\other.exe");
    let icon = format!("{}\\foo.exe,0", tree.path(r"PF\Foo"));
    let result = scan_directories(
        &[tree.path(r"PF")],
        &[app_with_icon(icon)],
        None,
        &never_cancel(),
    );
    assert_eq!(names(&result), vec!["Other".to_owned()]);
}

#[test]
fn quoted_and_unquoted_icons_with_spaces_and_indexes_skip_their_folders() {
    let tree = TempTree::new();
    tree.exe(r"PF\Foo Bar\foo.exe");
    tree.exe(r"PF\Baz Qux\baz.exe");
    tree.exe(r"PF\Other\other.exe");
    let quoted = format!("\"{}\\foo.exe\",0", tree.path(r"PF\Foo Bar"));
    let unquoted = format!("{}\\baz.exe,-101", tree.path(r"PF\Baz Qux"));
    let result = scan_directories(
        &[tree.path(r"PF")],
        &[app_with_icon(quoted), app_with_icon(unquoted)],
        None,
        &never_cancel(),
    );
    assert_eq!(names(&result), vec!["Other".to_owned()]);
}

#[test]
fn icon_directory_expands_variables_before_taking_the_parent() {
    let lookup = |name: &str| match name {
        "PFROOT" => Some(r"C:\Program Files".to_owned()),
        _ => None,
    };
    assert_eq!(
        crate::directory::icon_directory_with_env(r"%PFROOT%\Foo\foo.exe,0", &lookup),
        Some(r"C:\Program Files\Foo".to_owned())
    );
    assert_eq!(
        crate::directory::icon_directory_with_env(r#""%PFROOT%\Foo\foo.exe,-101""#, &lookup),
        Some(r"C:\Program Files\Foo".to_owned())
    );
    assert_eq!(
        crate::directory::icon_directory_with_env(r"%UNKNOWN%\Foo\foo.exe,0", &lookup),
        Some(r"%UNKNOWN%\Foo".to_owned()),
        "an unknown variable is left as written"
    );
}

#[test]
fn an_install_folder_equal_to_a_scan_root_does_not_skip_everything() {
    let tree = TempTree::new();
    tree.exe(r"PF\Acme\acme.exe");
    tree.exe(r"PF\Other\other.exe");
    let registered = vec![app_at(tree.path(r"PF").as_str())];
    let result = scan_directories(&[tree.path(r"PF")], &registered, None, &never_cancel());
    assert_eq!(
        names(&result),
        vec!["Acme".to_owned(), "Other".to_owned()],
        "a scan root is never skipped, like BCU's guard in GetDirectoriesToSkip"
    );
}

#[test]
fn an_install_folder_above_a_scan_root_does_not_skip_everything() {
    let tree = TempTree::new();
    tree.exe(r"PF\Acme\acme.exe");
    let registered = vec![app_at(tree.root.to_str().expect("temp path"))];
    let result = scan_directories(&[tree.path(r"PF")], &registered, None, &never_cancel());
    assert_eq!(names(&result), vec!["Acme".to_owned()]);
}

#[test]
fn a_registered_uninstaller_directory_is_skipped() {
    let tree = TempTree::new();
    tree.exe(r"PF\Registered\reg.exe");
    let registered = vec![RegisteredAppLocation {
        install_folder: None,
        uninstall_command: Some(format!(r#""{}\un.exe""#, tree.path(r"PF\Registered"))),
        icon_source: None,
    }];
    let result = scan_directories(&[tree.path(r"PF")], &registered, None, &never_cancel());
    assert!(result.apps.is_empty());
}

#[test]
fn junctions_are_not_entered() {
    let tree = TempTree::new();
    tree.exe(r"Target\Hidden\hidden.exe");
    tree.dir(r"PF");
    let link = tree.path(r"PF\Linked");
    let target = tree.path(r"Target");
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", &link, &target])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    assert!(
        status.is_ok_and(|status| status.success()),
        "junction creation must succeed for this test"
    );
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert!(
        result.apps.is_empty(),
        "the app behind the junction must not be listed"
    );
}

fn make_junction(link: &str, target: &str) {
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", link, target])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    assert!(
        status.is_ok_and(|status| status.success()),
        "junction creation must succeed for this test"
    );
}

#[test]
fn a_junction_at_level_two_is_not_entered() {
    let tree = TempTree::new();
    tree.exe(r"Target\hidden.exe");
    tree.dir(r"PF\Vendor");
    make_junction(&tree.path(r"PF\Vendor\Linked"), &tree.path("Target"));
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert!(
        result.apps.is_empty(),
        "the app behind the level-2 junction must not be listed"
    );
}

#[test]
fn a_junction_used_as_a_bin_folder_is_not_entered() {
    let tree = TempTree::new();
    tree.exe(r"Target\tool.exe");
    tree.dir(r"PF\Tool");
    make_junction(&tree.path(r"PF\Tool\bin"), &tree.path("Target"));
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert!(
        result.apps.is_empty(),
        "executables behind a junction named bin must not be listed"
    );
}

#[test]
fn a_junction_inside_a_bin_folder_is_not_entered() {
    let tree = TempTree::new();
    tree.exe(r"Target\hidden.exe");
    tree.dir(r"PF\Tool\bin");
    make_junction(&tree.path(r"PF\Tool\bin\Linked"), &tree.path("Target"));
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert!(
        result.apps.is_empty(),
        "executables behind a junction inside bin must not be listed"
    );
}

#[test]
fn an_unreadable_root_is_a_problem_not_an_empty_success() {
    let tree = TempTree::new();
    let file_root = tree.file("not-a-folder.txt", "x");
    let result = scan_directories(&[file_root], &[], None, &never_cancel());
    assert!(result.apps.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "files");
}

#[test]
fn an_unreadable_folder_is_a_problem_and_the_others_still_list() {
    let tree = TempTree::new();
    tree.exe(r"PF\Locked\locked.exe");
    tree.exe(r"PF\Open\open.exe");
    let locked = tree.path(r"PF\Locked");
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "tester".to_owned());
    let deny = std::process::Command::new("icacls")
        .args([&locked, "/deny", &format!("{user}:(D)")])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    if !deny.is_ok_and(|status| status.success()) || std::fs::read_dir(&locked).is_ok() {
        // The machine would not deny the read: the
        // root-is-a-file test covers the same error
        // path, so skip instead of passing vacuously.
        let _ = std::process::Command::new("icacls")
            .args([&locked, "/reset"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
        println!("icacls denial unavailable; skipping unreadable-folder test");
        return;
    }
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    let _ = std::process::Command::new("icacls")
        .args([&locked, "/reset"])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    assert_eq!(names(&result), vec!["Open".to_owned()]);
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "files");
    assert!(result.problems[0].target.contains("Locked"));
}

#[test]
fn cancellation_stops_the_scan_before_it_starts() {
    let tree = TempTree::new();
    tree.exe(r"PF\Acme\acme.exe");
    let result = scan_directories(&[tree.path(r"PF")], &[], None, &|| true);
    assert!(result.apps.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn shared_parent_folders_become_extra_roots_but_common_files_do_not() {
    let tree = TempTree::new();
    tree.dir(r"Extra\One");
    tree.dir(r"Extra\Two");
    tree.dir(r"Extra\Common Files\Shared");
    let registered = vec![
        app_at(tree.path(r"Extra\One\Acme").as_str()),
        app_at(tree.path(r"Extra\One\Beta").as_str()),
        app_at(tree.path(r"Extra\Common Files\Shared\Acme").as_str()),
        app_at(tree.path(r"Extra\Common Files\Shared\Beta").as_str()),
    ];
    let roots = directories_to_scan(&[tree.path(r"PF")], &registered, &[]);
    assert!(
        roots.iter().any(|root| root == &tree.path(r"Extra\One")),
        "a parent shared by two apps is an extra root"
    );
    assert!(
        !roots.iter().any(|root| root.contains("Common Files")),
        "Common Files parents are excluded"
    );
}

#[test]
fn good_name_drive_roots_are_added_only_for_fixed_drives() {
    let tree = TempTree::new();
    tree.dir(r"Drive\Games");
    tree.dir(r"Net\Games");
    let drives = vec![
        platform::LogicalDrive {
            root: tree.path(r"Drive").as_str().to_owned(),
            kind: platform::DriveKind::Fixed,
        },
        platform::LogicalDrive {
            root: tree.path(r"Net").as_str().to_owned(),
            kind: platform::DriveKind::Network,
        },
    ];
    let roots = directories_to_scan(&[], &[], &drives);
    assert!(
        roots.iter().any(|root| root == &tree.path(r"Drive\Games")),
        "a Games folder on a fixed drive is an extra root"
    );
    assert!(
        !roots.iter().any(|root| root.contains("Net")),
        "network drives are never scanned"
    );
}

#[test]
fn unregistered_apps_merge_last_into_a_registered_app() {
    let tree = TempTree::new();
    tree.exe(r"PF\Acme\acme.exe");
    let entry = crate::RegistryEntry {
        key: upkeepme_core::app::RegistryKeyRef {
            hive: upkeepme_core::app::RegistryHive::LocalMachine,
            view: upkeepme_core::app::RegistryView::View64,
            subkey: "{ACME}".to_owned(),
        },
        display_name: Some("Acme".to_owned()),
        publisher: Some("Acme Corp".to_owned()),
        display_version: None,
        estimated_size: None,
        install_date: None,
        install_location: Some(tree.path(r"PF\Acme")),
        display_icon: None,
        uninstall_string: Some(tree.path(r"PF\Acme").replace('\\', "/")),
        quiet_uninstall_string: None,
        modify_path: None,
        about_url: None,
        system_component: Some(false),
        is_update: Some(false),
        protected: Some(false),
        uninstaller_type: upkeepme_core::app::UninstallerType::Unknown,
        field_problems: Vec::new(),
    };
    let registry = scan_registry(&crate::fakes::FakeRegistrySource::with_entries(vec![entry]));
    let folders = scan_directories(&[tree.path(r"PF")], &[], None, &never_cancel());
    assert_eq!(folders.apps.len(), 1, "the folder is found on its own");
    assert!(folders.apps[0].not_registered);
    // Merged last, the folder fills the registered app
    // and never replaces it.
    let merged = upkeepme_core::merge::merge_into_base(
        upkeepme_core::merge::merge_registry_entries(registry.apps),
        folders.apps,
    );
    assert_eq!(merged.len(), 1, "one app after merging, not two");
    assert!(!merged[0].not_registered, "the registered app wins");
    assert_eq!(merged[0].source, upkeepme_core::app::AppSource::Registry);
}

#[test]
fn a_junction_that_points_at_its_own_parent_is_not_entered() {
    let tree = TempTree::new();
    tree.exe(r"PF\Acme\acme.exe");
    tree.dir(r"PF\Vendor");
    // PF\Loop points back at PF itself, and
    // PF\Vendor\Loop points back at PF\Vendor.
    make_junction(&tree.path(r"PF\Loop"), &tree.path("PF"));
    make_junction(&tree.path(r"PF\Vendor\Loop"), &tree.path(r"PF\Vendor"));
    let result = scan_directories(&[tree.path("PF")], &[], None, &never_cancel());
    assert_eq!(names(&result), vec!["Acme".to_owned()]);
    assert!(result.problems.is_empty());
}

#[test]
fn a_registered_app_written_with_a_short_name_is_skipped() {
    let tree = TempTree::new();
    // A long-named root, so its short spelling exists.
    let long_root = tree.dir("LongNamed Directory With Spaces");
    let parent = long_root
        .rfind('\\')
        .map_or(long_root.clone(), |i| long_root[..=i].to_owned());
    let short_root = format!("{parent}LONGNA~1");
    if !std::path::Path::new(&short_root).exists() {
        eprintln!("SKIPPED: volume does not create 8.3 short names");
        return;
    }
    tree.exe(r"LongNamed Directory With Spaces\Acme\acme.exe");
    tree.exe(r"LongNamed Directory With Spaces\Other\other.exe");
    // The scan root is given in its long spelling, the
    // registered app in its short spelling.
    let short_acme = format!("{short_root}\\ACME");
    let result = scan_directories(&[long_root], &[app_at(&short_acme)], None, &never_cancel());
    assert_eq!(names(&result), vec!["Other".to_owned()]);
}

#[test]
fn a_scan_root_written_with_a_short_name_still_skips() {
    let tree = TempTree::new();
    let long_root = tree.dir("LongNamed Directory With Spaces");
    let parent = long_root
        .rfind('\\')
        .map_or(long_root.clone(), |i| long_root[..=i].to_owned());
    let short_root = format!("{parent}LONGNA~1");
    if !std::path::Path::new(&short_root).exists() {
        eprintln!("SKIPPED: volume does not create 8.3 short names");
        return;
    }
    tree.exe(r"LongNamed Directory With Spaces\Acme\acme.exe");
    tree.exe(r"LongNamed Directory With Spaces\Other\other.exe");
    // The scan root is given in its short spelling, the
    // registered app in its long spelling: the child paths
    // the scan builds are short, so the skip list must
    // catch them in the short spelling too.
    let long_acme = format!("{long_root}\\Acme");
    let result = scan_directories(&[short_root], &[app_at(&long_acme)], None, &never_cancel());
    assert_eq!(names(&result), vec!["Other".to_owned()]);
}

#[test]
fn two_apps_installed_directly_on_the_drive_root_are_not_an_extra_root() {
    // Two registered apps whose parent is C:\ itself must
    // not make the whole drive a scan root (fake locations
    // only: no real C:\ folder is scanned).
    let registered = vec![app_at(r"C:\One"), app_at(r"C:\Two")];
    let roots = directories_to_scan(&[], &registered, &[]);
    assert!(
        roots.is_empty(),
        "the drive root is never a root: {roots:?}"
    );
}

#[test]
fn a_fixed_drive_root_that_cannot_be_read_is_skipped_quietly() {
    let tree = TempTree::new();
    tree.dir(r"Drive\Games");
    let missing = tree.path(r"Missing");
    let file_root = tree.file("not-a-folder.txt", "x");
    let drives = vec![
        platform::LogicalDrive {
            root: missing,
            kind: platform::DriveKind::Fixed,
        },
        platform::LogicalDrive {
            root: file_root,
            kind: platform::DriveKind::Fixed,
        },
        platform::LogicalDrive {
            root: tree.path("Drive").to_owned(),
            kind: platform::DriveKind::Fixed,
        },
    ];
    let roots = directories_to_scan(&[], &[], &drives);
    assert_eq!(roots, vec![tree.path(r"Drive\Games")]);
}

#[test]
fn a_folder_with_a_right_to_left_name_is_listed() {
    let tree = TempTree::new();
    tree.exe(r"PF\תיקייה\app.exe");
    let result = scan_directories(&[tree.path("PF")], &[], None, &never_cancel());
    assert_eq!(names(&result), vec!["תיקייה".to_owned()]);
}

#[test]
fn an_uppercase_exe_extension_counts_as_a_program() {
    let tree = TempTree::new();
    tree.exe(r"PF\Upper\APP.EXE");
    let result = scan_directories(&[tree.path("PF")], &[], None, &never_cancel());
    assert_eq!(names(&result), vec!["Upper".to_owned()]);
}

#[test]
fn a_root_inside_another_root_does_not_list_its_folders_twice() {
    let tree = TempTree::new();
    tree.exe(r"Programs\Vendor\Product\product.exe");
    let roots = [tree.path("Programs"), tree.path(r"Programs\Vendor")];
    for roots in [roots.clone(), [roots[1].clone(), roots[0].clone()]] {
        let result = scan_directories(&roots, &[], None, &never_cancel());
        assert_eq!(names(&result), ["Product"]);
        assert_eq!(
            result.apps[0].publisher.as_known().map(String::as_str),
            Some("Vendor"),
            "the one that knows its vendor is kept"
        );
    }
}
