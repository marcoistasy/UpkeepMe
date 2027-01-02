//! Tests for the before-a-run snapshot, against a pretend
//! PC: a fake executable listing, plus one real listing
//! over a temporary folder tree a test created. No real app
//! is read.

use crate::leftovers::{ExecutableFiles, RealExecutableFiles, capture_before_run};
use crate::{ScanProblem, leftovers::capture_before_run_with_limit};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn key(hive: RegistryHive, view: RegistryView, subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive,
        view,
        subkey: subkey.to_owned(),
    }
}

fn app_with(name: &str, folder: Option<&str>, command: Option<&str>) -> App {
    let mut app = App::from_registry_key(
        key(RegistryHive::LocalMachine, RegistryView::View64, "{ACME}"),
        KnownOrUnknown::known(name.to_owned()),
    );
    if let Some(folder) = folder {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    if let Some(command) = command {
        app.uninstall_command = KnownOrUnknown::known(command.to_owned());
    }
    app
}

enum FakeOutcome {
    Names(Vec<String>),
    Unreadable(&'static str),
    Slow { names: Vec<String>, delay: Duration },
}

/// A pretend PC's executable listing: answers from what the
/// test put in, records every folder it was asked about.
struct FakeExecutableFiles {
    outcomes: HashMap<String, FakeOutcome>,
    calls: Mutex<Vec<String>>,
}

impl FakeExecutableFiles {
    fn new() -> Self {
        Self {
            outcomes: HashMap::new(),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn names(mut self, folder: &str, names: Vec<&str>) -> Self {
        self.outcomes.insert(
            folder.to_owned(),
            FakeOutcome::Names(names.into_iter().map(str::to_owned).collect()),
        );
        self
    }

    fn unreadable(mut self, folder: &str, reason: &'static str) -> Self {
        self.outcomes
            .insert(folder.to_owned(), FakeOutcome::Unreadable(reason));
        self
    }

    fn slow(mut self, folder: &str, names: Vec<&str>, delay: Duration) -> Self {
        self.outcomes.insert(
            folder.to_owned(),
            FakeOutcome::Slow {
                names: names.into_iter().map(str::to_owned).collect(),
                delay,
            },
        );
        self
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("calls lock").clone()
    }
}

impl ExecutableFiles for FakeExecutableFiles {
    fn list(&self, folder: &Path) -> Result<Vec<String>, ScanProblem> {
        let folder = folder.to_string_lossy().into_owned();
        self.calls.lock().expect("calls lock").push(folder.clone());
        match self.outcomes.get(&folder) {
            Some(FakeOutcome::Names(names)) => Ok(names.clone()),
            Some(FakeOutcome::Unreadable(reason)) => {
                Err(ScanProblem::new("files", folder, reason.to_owned()))
            }
            Some(FakeOutcome::Slow { names, delay }) => {
                std::thread::sleep(*delay);
                Ok(names.clone())
            }
            None => Err(ScanProblem::new(
                "files",
                folder,
                "pretend folder was not set up",
            )),
        }
    }
}

#[test]
fn keeps_the_record_keys_packages_folder_uninstaller_and_executables() {
    let mut app = app_with(
        "Acme",
        Some(r"C:\Apps\Acme"),
        Some(r#""C:\Apps\Acme\unins000.exe" /SILENT"#),
    );
    app.registry_keys.push(key(
        RegistryHive::CurrentUser,
        RegistryView::View32,
        "{ACME}",
    ));
    app.package_names
        .push("Acme.App_1.0.0.0_x64__publisher".to_owned());
    let files = FakeExecutableFiles::new().names(
        r"C:\Apps\Acme",
        vec!["unins000.exe", "helper.exe", "Acme.exe"],
    );
    let snapshot = capture_before_run(&[app.clone()], Arc::new(files));
    assert_eq!(snapshot.apps.len(), 1);
    let kept = &snapshot.apps[0];
    assert_eq!(kept.app, app);
    assert_eq!(kept.registry_keys, app.registry_keys);
    assert_eq!(kept.registry_keys.len(), 2);
    assert_eq!(kept.package_names, app.package_names);
    assert_eq!(
        kept.install_folder,
        KnownOrUnknown::known(r"C:\Apps\Acme".to_owned())
    );
    assert_eq!(
        kept.uninstaller_path,
        KnownOrUnknown::known(r"C:\Apps\Acme\unins000.exe".to_owned())
    );
    // Sorted like BCU's SortedExecutables: the closest name
    // first, the uninstaller last.
    assert_eq!(
        kept.executables,
        KnownOrUnknown::known(vec![
            "Acme.exe".to_owned(),
            "helper.exe".to_owned(),
            "unins000.exe".to_owned(),
        ])
    );
}

#[test]
fn the_snapshot_is_a_copy_not_a_view_of_the_app() {
    let mut app = app_with("Acme", Some(r"C:\Apps\Acme"), None);
    app.package_names.push("Acme.App_1".to_owned());
    let files = FakeExecutableFiles::new().names(r"C:\Apps\Acme", vec!["Acme.exe"]);
    let snapshot = capture_before_run(&[app.clone()], Arc::new(files));
    app.name = KnownOrUnknown::known("Changed".to_owned());
    app.install_folder = KnownOrUnknown::unknown("gone");
    app.registry_keys.clear();
    app.package_names.clear();
    let kept = &snapshot.apps[0];
    assert_eq!(kept.app.name, KnownOrUnknown::known("Acme".to_owned()));
    assert_eq!(
        kept.install_folder,
        KnownOrUnknown::known(r"C:\Apps\Acme".to_owned())
    );
    assert_eq!(kept.registry_keys.len(), 1);
    assert_eq!(kept.package_names, vec!["Acme.App_1".to_owned()]);
}

#[test]
fn an_unknown_install_folder_is_unknown_executables_and_is_not_asked() {
    let mut app = app_with("Acme", None, None);
    app.install_folder = KnownOrUnknown::unknown("InstallLocation value is missing");
    let files = Arc::new(FakeExecutableFiles::new());
    let snapshot = capture_before_run(&[app], files.clone() as Arc<dyn ExecutableFiles>);
    assert!(files.calls().is_empty(), "no folder was read");
    let kept = &snapshot.apps[0];
    assert!(!kept.install_folder.is_known());
    match &kept.executables {
        KnownOrUnknown::Unknown { reason } => {
            assert!(
                reason.contains("install folder"),
                "reason should name the install folder: {reason}"
            );
        }
        KnownOrUnknown::Known(names) => {
            panic!("unknown folder gave known executables: {names:?}")
        }
    }
}

#[test]
fn an_unreadable_folder_is_unknown_not_empty_and_others_still_keep_theirs() {
    let locked = app_with("Locked", Some(r"C:\Apps\Locked"), None);
    let open = app_with("Open", Some(r"C:\Apps\Open"), None);
    let files = FakeExecutableFiles::new()
        .unreadable(r"C:\Apps\Locked", "folder could not be read")
        .names(r"C:\Apps\Open", vec!["Open.exe"]);
    let snapshot = capture_before_run(&[locked, open], Arc::new(files));
    assert_eq!(snapshot.apps.len(), 2);
    match &snapshot.apps[0].executables {
        KnownOrUnknown::Unknown { reason } => {
            assert!(reason.contains("could not be read"), "{reason}");
        }
        KnownOrUnknown::Known(names) => panic!("unreadable folder gave {names:?}, not unknown"),
    }
    assert_eq!(
        snapshot.apps[1].executables,
        KnownOrUnknown::known(vec!["Open.exe".to_owned()])
    );
}

#[test]
fn a_read_folder_with_no_executables_is_known_empty() {
    let app = app_with("Empty", Some(r"C:\Apps\Empty"), None);
    let files = FakeExecutableFiles::new().names(r"C:\Apps\Empty", vec![]);
    let snapshot = capture_before_run(&[app], Arc::new(files));
    assert_eq!(
        snapshot.apps[0].executables,
        KnownOrUnknown::known(Vec::<String>::new())
    );
}

#[test]
fn the_uninstaller_path_comes_from_the_command_without_its_switches() {
    let cases: Vec<(&str, KnownOrUnknown<String>)> = vec![
        (
            r#""C:\Program Files\Acme Tool\unins000.exe" /SILENT"#,
            KnownOrUnknown::known(r"C:\Program Files\Acme Tool\unins000.exe".to_owned()),
        ),
        (
            r"C:\Program Files\Acme Tool\un.exe /S",
            KnownOrUnknown::known(r"C:\Program Files\Acme Tool\un.exe".to_owned()),
        ),
        (
            "winget uninstall Acme",
            KnownOrUnknown::unknown("names no path"),
        ),
    ];
    for (command, expected) in cases {
        let app = app_with("Acme", Some(r"C:\Apps\Acme"), Some(command));
        let files = FakeExecutableFiles::new().names(r"C:\Apps\Acme", vec![]);
        let snapshot = capture_before_run(&[app], Arc::new(files));
        assert_eq!(
            snapshot.apps[0].uninstaller_path, expected,
            "command {command:?}"
        );
    }
    // No command at all is unknown, not an empty path.
    let app = app_with("Acme", Some(r"C:\Apps\Acme"), None);
    let files = FakeExecutableFiles::new().names(r"C:\Apps\Acme", vec![]);
    let snapshot = capture_before_run(&[app], Arc::new(files));
    assert!(!snapshot.apps[0].uninstaller_path.is_known());
}

#[test]
fn sorting_puts_report_crash_and_uninstaller_names_behind_the_app() {
    let app = app_with("Acme", Some("F"), None);
    let files = FakeExecutableFiles::new().names(
        "F",
        vec!["crash.exe", "Acme.exe", "unins123.exe", "uninstall.exe"],
    );
    let snapshot = capture_before_run(&[app], Arc::new(files));
    let names = snapshot.apps[0].executables.as_known().expect("known");
    assert_eq!(names[0], "Acme.exe");
    // `unins123.exe` carries only the small `unins` penalty,
    // `crash.exe` the larger crash penalty, and `uninstall.exe`
    // the uninstaller penalty.
    assert_eq!(names[1..], ["unins123.exe", "crash.exe", "uninstall.exe"]);
}

#[test]
fn the_executable_limit_is_five_seconds() {
    assert_eq!(
        crate::leftovers::before::EXECUTABLE_LIMIT,
        Duration::from_secs(5)
    );
}

#[test]
fn a_slow_folder_times_out_as_unknown_with_a_short_limit() {
    let app = app_with("Slow", Some("F"), None);
    let files = FakeExecutableFiles::new().slow("F", vec!["Slow.exe"], Duration::from_millis(600));
    let started = std::time::Instant::now();
    let snapshot =
        capture_before_run_with_limit(&[app], Arc::new(files), Duration::from_millis(50));
    assert!(
        started.elapsed() < Duration::from_millis(500),
        "capture waited for the slow folder"
    );
    match &snapshot.apps[0].executables {
        KnownOrUnknown::Unknown { reason } => {
            assert!(reason.contains("timed out"), "{reason}");
        }
        KnownOrUnknown::Known(names) => panic!("slow folder gave {names:?}, not unknown"),
    }
}

struct TempTree {
    root: PathBuf,
}

impl TempTree {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("upkeepme-5d-{}-{}-{n}", stamp, std::process::id()));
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

    fn exe(&self, parts: &str) {
        let path = self.root.join(parts);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent directory");
        }
        std::fs::write(&path, "exe").expect("write temp file");
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn the_real_listing_uses_the_directory_search_on_a_temp_pc() {
    let tree = TempTree::new();
    tree.exe(r"PF\Acme\Acme.exe");
    tree.exe(r"PF\Acme\bin\tool.exe");
    tree.exe(r"PF\Acme\en-US\lang.exe");
    tree.exe(r"PF\Acme\7z.exe");
    tree.exe(r"PF\Acme\other\other.exe");
    let app = app_with("Acme", Some(&tree.path(r"PF\Acme")), None);
    let snapshot = capture_before_run(&[app], Arc::new(RealExecutableFiles));
    let names = snapshot.apps[0].executables.as_known().expect("known");
    let mut sorted = names.clone();
    sorted.sort();
    // Top level and bin only: the language folder, 7z.exe and
    // the plain subfolder are not programs of the app.
    assert_eq!(sorted, vec!["Acme.exe".to_owned(), "tool.exe".to_owned()]);
}

#[test]
fn the_real_listing_does_not_enter_a_junction_named_bin() {
    let tree = TempTree::new();
    tree.exe(r"Target\hidden.exe");
    tree.exe(r"PF\Linked\main.exe");
    tree.dir(r"PF\Linked");
    let link = tree.path(r"PF\Linked\bin");
    let target = tree.path("Target");
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", &link, &target])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    assert!(
        status.is_ok_and(|status| status.success()),
        "junction creation must succeed for this test"
    );
    let app = app_with("Linked", Some(&tree.path(r"PF\Linked")), None);
    let snapshot = capture_before_run(&[app], Arc::new(RealExecutableFiles));
    assert_eq!(
        snapshot.apps[0].executables,
        KnownOrUnknown::known(vec!["main.exe".to_owned()])
    );
}

#[test]
fn the_real_listing_of_a_file_as_a_folder_is_unknown() {
    let tree = TempTree::new();
    tree.exe("not-a-folder.exe");
    let app = app_with("Acme", Some(&tree.path("not-a-folder.exe")), None);
    let snapshot = capture_before_run(&[app], Arc::new(RealExecutableFiles));
    assert!(!snapshot.apps[0].executables.is_known());
}
