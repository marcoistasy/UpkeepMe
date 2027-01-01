//! Real Review sheet tests, over a pretend `Outside`.
//!
//! The scan is fake, as in `real_tests`, and the Review
//! factory returns a pretend PC: entries are read from a
//! map, no program is started, and `started` records every
//! start attempt so a test can prove Run started nothing.
//! The demo sources are never involved.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use apps::engine::{ScanEngine, ScanInputs, SourceFn};
use apps::types::ScanResult;
use apps::uninstall::command::{Files, NoLaunch, Registered};
use apps::uninstall::helper::Line;
use apps::uninstall::one_app::{
    Approved, EntryRead, Family, FeatureRead, NotApproved, Outside, PackageRead, StartFailure,
};
use apps::uninstall::{How, Style};
use i_slint_backend_testing::init_no_event_loop;
use slint::{ComponentHandle, Model};
use upkeepme_core::app::{
    App, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource,
    SizeValue,
};

use crate::MainWindow;
use crate::export;
use crate::real_apps::RealApps;
use crate::real_review::{OutsideFactory, method_text, no_launch_text, reason_text};
use crate::real_tests::{inputs, quick_limits, row_names, rows};

// ---- A door a pretend entry waits behind ----

#[derive(Default)]
struct Door {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Door {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.changed.wait(open).unwrap();
        }
    }
}

// ---- The pretend PC ----

#[derive(Default)]
struct FakeFiles {
    files: std::collections::HashSet<String>,
}

impl FakeFiles {
    fn with(files: &[&str]) -> Self {
        let mut set: std::collections::HashSet<String> =
            files.iter().map(|file| file.to_lowercase()).collect();
        set.insert(r"C:\Windows\System32\msiexec.exe".to_lowercase());
        Self { files: set }
    }
}

impl Files for FakeFiles {
    fn is_file(&self, path: &str) -> bool {
        self.files.contains(&path.to_lowercase())
    }

    fn has_nsis_mark(&self, _path: &str) -> bool {
        false
    }

    fn variable(&self, _name: &str) -> Option<String> {
        None
    }

    fn system_folder(&self) -> Option<String> {
        Some(r"C:\Windows\System32".to_owned())
    }
}

struct FakePc {
    entries: HashMap<String, EntryRead>,
    packages: HashMap<String, PackageRead>,
    feature: FeatureRead,
    gate: Option<Arc<Door>>,
    /// Shared between the pretend PCs of two checks: only the
    /// first read after the gate is set holds, so a second
    /// check can read a changed entry.
    gate_used: Arc<AtomicBool>,
    reads: AtomicUsize,
    started: Mutex<Vec<String>>,
}

impl FakePc {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            packages: HashMap::new(),
            feature: FeatureRead::On,
            gate: None,
            gate_used: Arc::new(AtomicBool::new(false)),
            reads: AtomicUsize::new(0),
            started: Mutex::new(Vec::new()),
        }
    }

    fn reads(&self) -> usize {
        self.reads.load(Ordering::SeqCst)
    }

    fn with_gate_used(mut self, gate_used: Arc<AtomicBool>) -> Self {
        self.gate_used = gate_used;
        self
    }

    fn with_entry(mut self, subkey: &str, read: EntryRead) -> Self {
        self.entries.insert(subkey.to_owned(), read);
        self
    }

    fn with_command(self, subkey: &str, command: &str) -> Self {
        self.with_entry(
            subkey,
            EntryRead::Present(Registered {
                key_name: subkey.to_owned(),
                name: Some(subkey.to_owned()),
                uninstall: Some(command.to_owned()),
                ..Registered::default()
            }),
        )
    }

    fn with_gate(mut self, gate: Arc<Door>) -> Self {
        self.gate = Some(gate);
        self
    }
}

struct FakeOutside {
    pc: Arc<FakePc>,
    files: FakeFiles,
}

impl Outside for FakeOutside {
    fn read_entry(&self, key: &RegistryKeyRef) -> EntryRead {
        let entry = self
            .pc
            .entries
            .get(&key.subkey)
            .cloned()
            .unwrap_or(EntryRead::Gone);
        self.pc.reads.fetch_add(1, Ordering::SeqCst);
        if let Some(gate) = &self.pc.gate
            && !self.pc.gate_used.swap(true, Ordering::SeqCst)
        {
            gate.wait();
        }
        entry
    }

    fn read_package(&self, full_name: &str) -> PackageRead {
        self.pc
            .packages
            .get(full_name)
            .cloned()
            .unwrap_or(PackageRead::Gone { names: Vec::new() })
    }

    fn read_feature(&self, _name: &str) -> FeatureRead {
        self.pc.feature.clone()
    }

    fn files(&self) -> &dyn Files {
        &self.files
    }

    fn installer_busy(&self) -> bool {
        false
    }

    fn start(&self, launch: &apps::uninstall::Launch) -> Result<Box<dyn Family>, StartFailure> {
        self.pc.started.lock().unwrap().push(launch.program.clone());
        Err(StartFailure::Other {
            reason: "pretend".to_owned(),
            code: None,
        })
    }

    fn start_with_prompt(
        &self,
        launch: &apps::uninstall::Launch,
    ) -> Result<Box<dyn Family>, StartFailure> {
        self.pc.started.lock().unwrap().push(launch.program.clone());
        Err(StartFailure::Other {
            reason: "pretend".to_owned(),
            code: None,
        })
    }

    fn helper(&self) -> Result<Arc<dyn Line>, StartFailure> {
        Err(StartFailure::PromptDeclined)
    }

    fn remove_package(&self, full_name: &str) -> Result<Box<dyn Family>, StartFailure> {
        self.pc.started.lock().unwrap().push(full_name.to_owned());
        Err(StartFailure::Other {
            reason: "pretend".to_owned(),
            code: None,
        })
    }

    fn now(&self) -> Duration {
        Duration::ZERO
    }

    fn wait(&self, _time: Duration) {}
}

fn pretend_factory(pc: Arc<FakePc>) -> OutsideFactory {
    Arc::new(move |_window: isize| {
        Box::new(FakeOutside {
            files: FakeFiles::with(&[
                r"C:\a\un.exe",
                r"C:\b\un.exe",
                r"C:\c\un.exe",
                r"C:\d\un.exe",
                r"C:\e\un.exe",
                r"C:\f\un.exe",
                r"C:\g\un.exe",
                r"C:\h\un.exe",
                r"C:\i\un.exe",
                r"C:\Windows\System32\Dism.exe",
            ]),
            pc: Arc::clone(&pc),
        }) as Box<dyn Outside>
    })
}

// ---- Apps ----

fn registry_app(subkey: &str, name: &str, hive: RegistryHive) -> App {
    App::from_registry_key(
        RegistryKeyRef {
            hive,
            view: RegistryView::View64,
            subkey: subkey.to_owned(),
        },
        KnownOrUnknown::known(name.to_owned()),
    )
}

fn sized(mut app: App, bytes: Option<u64>) -> App {
    if let Some(bytes) = bytes {
        app.size = KnownOrUnknown::known(SizeValue {
            bytes,
            source: SizeSource::Registry,
        });
    }
    app
}

fn entry(uninstall: Option<&str>) -> EntryRead {
    EntryRead::Present(Registered {
        key_name: "Acme".to_owned(),
        name: Some("Acme".to_owned()),
        uninstall: uninstall.map(str::to_owned),
        ..Registered::default()
    })
}

// ---- Starting the page with a pretend factory ----

fn window() -> MainWindow {
    thread_local!(static BACKEND: () = init_no_event_loop());
    BACKEND.with(|_| ());
    let window = MainWindow::new().expect("the window builds");
    window
        .window()
        .set_size(slint::LogicalSize::new(1180.0, 760.0));
    window.show().expect("the window shows");
    window
}

fn registry_only(apps: Vec<App>) -> ScanInputs {
    let mut found_inputs = inputs();
    found_inputs.registry = Arc::new(move |_: &apps::engine::Cancel| ScanResult {
        apps: apps.clone(),
        problems: Vec::new(),
    }) as SourceFn;
    found_inputs.store = Arc::new(|_| ScanResult::default());
    found_inputs.steam = Arc::new(|_| ScanResult::default());
    found_inputs.scoop = Arc::new(|_| ScanResult::default());
    found_inputs.chocolatey = Arc::new(|_| ScanResult::default());
    found_inputs.features = Arc::new(|_| ScanResult::default());
    found_inputs.folders = Arc::new(|_, _| ScanResult::default());
    found_inputs
}

fn start_review(
    apps: Vec<App>,
    pc: Arc<FakePc>,
) -> (
    MainWindow,
    Arc<RealApps>,
    Arc<crate::real_review::RealReview>,
) {
    let window = window();
    let engine = ScanEngine::new(registry_only(apps), quick_limits());
    let real = RealApps::with_engine_and_dialog_and_factory(
        &window,
        engine,
        export::default_dialog(),
        Some(pretend_factory(Arc::clone(&pc))),
    );
    crate::real_apps::wire(&window, real.clone());
    let review = real.review().expect("a factory was supplied");
    (window, real, review)
}

fn wait_rows(window: &MainWindow, apps: &Arc<RealApps>, count: usize) {
    for _ in 0..4000 {
        apps.apply_pending(window);
        if rows(window).len() == count {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(10));
    }
    panic!("never happened: {count} rows");
}

fn tick(window: &MainWindow, name: &str) {
    let at = row_names(window)
        .iter()
        .position(|row| row == name)
        .unwrap_or_else(|| panic!("{name} is listed")) as i32;
    window.invoke_toggle_requested(at);
}

fn wait_review(
    window: &MainWindow,
    apps: &Arc<RealApps>,
    review: &Arc<crate::real_review::RealReview>,
    what: &str,
    done: impl Fn(&MainWindow) -> bool,
) {
    for _ in 0..4000 {
        apps.apply_pending(window);
        review.apply_pending(window);
        if done(window) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(10));
    }
    panic!("never happened: {what}");
}

fn review_items(window: &MainWindow) -> Vec<crate::ReviewItem> {
    window.get_uninstall_items().iter().collect()
}

fn review_names(window: &MainWindow) -> Vec<String> {
    review_items(window)
        .iter()
        .map(|item| item.name.to_string())
        .collect()
}

// ---- Words ----

#[test]
fn every_reason_and_no_launch_has_plain_words() {
    assert_eq!(
        reason_text(&NotApproved::Locked),
        "This app is locked. Unlock it from its details first."
    );
    assert_eq!(
        reason_text(&NotApproved::NeverUnlocks),
        "This app can never be unlocked, so UpkeepMe can't remove it."
    );
    assert_eq!(
        reason_text(&NotApproved::NoEntry),
        "UpkeepMe can't find this app's uninstall entry, so it can't remove it."
    );
    assert_eq!(
        reason_text(&NotApproved::NotSupportedYet),
        "UpkeepMe can't remove this kind of app yet"
    );
    assert_eq!(
        reason_text(&NotApproved::Gone),
        "This app is no longer on this PC."
    );
    assert_eq!(
        reason_text(&NotApproved::Unreadable("denied".to_owned())),
        "UpkeepMe couldn't read this app's entry: denied."
    );
    assert_eq!(
        reason_text(&NotApproved::NoLaunch(NoLaunch::NoCommand)),
        "This app has no uninstall command, so UpkeepMe can't remove it."
    );
    assert_eq!(
        no_launch_text(&NoLaunch::ProgramMissing {
            command: r"C:\Missing\un.exe".to_owned()
        }),
        "Its uninstall program is not there, so UpkeepMe can't remove it."
    );
    assert_eq!(
        no_launch_text(&NoLaunch::Refused {
            command: r"\\server\un.exe".to_owned(),
            reason: "it is on the network".into(),
        }),
        "This uninstall command can't be started safely: it is on the network."
    );
    assert_eq!(
        reason_text(&NotApproved::NoLaunch(NoLaunch::Refused {
            command: "x".to_owned(),
            reason: "it is not a program".into(),
        })),
        "This uninstall command can't be started safely: it is not a program."
    );
    assert_eq!(method_text(How::Quietly), "Quietly");
    assert_eq!(method_text(How::OwnWindow), "Opens its own window");
    assert_eq!(method_text(How::HandledBySteam), "Handled by Steam");
}

#[test]
fn pretend_outside_gives_scoop_and_chocolatey_the_not_supported_word() {
    for source in [AppSource::Scoop, AppSource::Chocolatey] {
        let app = App::from_source(source, "Acme", KnownOrUnknown::known("Acme".to_owned()));
        assert_eq!(
            Approved::review(
                &app,
                Style::Quiet,
                false,
                &FakeOutside {
                    pc: Arc::new(FakePc::new()),
                    files: FakeFiles::with(&[]),
                }
            ),
            Err(NotApproved::NotSupportedYet),
            "{source:?}"
        );
    }
}

// ---- The sheet ----

#[test]
fn approved_apps_are_shown_in_run_order_with_methods_and_admin_warning() {
    // Quiet (current user) is listed first, but the window app
    // must come first in run order, and the machine-wide app
    // needs administrator rights.
    let pc = Arc::new(
        FakePc::new()
            .with_command("a", r"C:\a\un.exe /S")
            .with_command("b", r"C:\b\un.exe"),
    );
    let apps = vec![
        registry_app("a", "Quiet App", RegistryHive::CurrentUser),
        registry_app("b", "Window App", RegistryHive::LocalMachine),
    ];
    let (window, real, review) = start_review(apps, pc);
    wait_rows(&window, &real, 2);
    tick(&window, "Quiet App");
    tick(&window, "Window App");
    window.invoke_review_requested();
    assert!(window.get_review_checking(), "checking until done");
    wait_review(&window, &real, &review, "the checked sheet", |window| {
        !window.get_review_checking() && review_items(window).len() == 2
    });
    assert_eq!(review_names(&window), ["Window App", "Quiet App"]);
    let items = review_items(&window);
    assert_eq!(items[0].method.as_str(), "Opens its own window");
    assert_eq!(items[0].warning.as_str(), "Needs administrator rights");
    assert_eq!(items[1].method.as_str(), "Quietly");
    assert_eq!(items[1].warning.as_str(), "");
    assert_eq!(
        window.get_review_admin_note().as_str(),
        "Windows will ask for administrator rights. It may ask again for some apps."
    );
    assert_eq!(
        window.get_review_run_label().as_str(),
        "Uninstalling is not switched on yet"
    );
    assert!(!window.get_review_run_enabled());
    assert!(!window.get_review_restore_point_shown());
}

#[test]
fn not_approved_apps_stay_on_the_sheet_with_the_reason_as_warning() {
    let pc = Arc::new(
        FakePc::new()
            .with_entry(
                "locked",
                EntryRead::Present(Registered {
                    key_name: "locked".to_owned(),
                    name: Some("Locked".to_owned()),
                    uninstall: Some(r"C:\a\un.exe".to_owned()),
                    protected: true,
                    ..Registered::default()
                }),
            )
            .with_entry("never", entry(Some(r"C:\b\un.exe")))
            .with_entry("gone", EntryRead::Gone)
            .with_entry("unreadable", EntryRead::Unreadable("denied".to_owned()))
            .with_entry("nocommand", entry(None))
            .with_entry("missing", entry(Some(r"C:\Missing\un.exe")))
            .with_entry("refused", entry(Some(r"\\server\share\un.exe")))
            .with_entry("noentry", entry(Some(r"C:\c\un.exe"))),
    );
    let mut never = registry_app("never", "Never", RegistryHive::CurrentUser);
    never.protected_never_unlock = true;
    let mut no_entry = registry_app("noentry", "No Entry", RegistryHive::CurrentUser);
    no_entry.registry_keys = Vec::new();
    no_entry.id = "something else".to_owned();
    let apps = vec![
        registry_app("locked", "Locked App", RegistryHive::CurrentUser),
        never,
        registry_app("gone", "Gone App", RegistryHive::CurrentUser),
        registry_app("unreadable", "Unreadable App", RegistryHive::CurrentUser),
        registry_app("nocommand", "No Command App", RegistryHive::CurrentUser),
        registry_app("missing", "Missing App", RegistryHive::CurrentUser),
        registry_app("refused", "Refused App", RegistryHive::CurrentUser),
        no_entry,
    ];
    let (window, real, review) = start_review(apps, pc);
    wait_rows(&window, &real, 8);
    for name in [
        "Locked App",
        "Never",
        "Gone App",
        "Unreadable App",
        "No Command App",
        "Missing App",
        "Refused App",
        "No Entry",
    ] {
        tick(&window, name);
    }
    window.invoke_review_requested();
    wait_review(&window, &real, &review, "the unapproved sheet", |window| {
        !window.get_review_checking() && review_items(window).len() == 8
    });
    // Warnings follow their app, in whatever order the scan
    // listed them; check by name, not by position.
    let by_name: std::collections::HashMap<String, String> = review_items(&window)
        .iter()
        .map(|item| (item.name.to_string(), item.warning.to_string()))
        .collect();
    let expected: std::collections::HashMap<&str, &str> = [
        (
            "Locked App",
            "This app is locked. Unlock it from its details first.",
        ),
        (
            "Never",
            "This app can never be unlocked, so UpkeepMe can't remove it.",
        ),
        ("Gone App", "This app is no longer on this PC."),
        (
            "Unreadable App",
            "UpkeepMe couldn't read this app's entry: denied.",
        ),
        (
            "No Command App",
            "This app has no uninstall command, so UpkeepMe can't remove it.",
        ),
        (
            "Missing App",
            "Its uninstall program is not there, so UpkeepMe can't remove it.",
        ),
        (
            "Refused App",
            "This uninstall command can't be started safely: it is on the network.",
        ),
        (
            "No Entry",
            "UpkeepMe can't find this app's uninstall entry, so it can't remove it.",
        ),
    ]
    .into_iter()
    .collect();
    for (name, warning) in expected {
        assert_eq!(
            by_name.get(name).map(String::as_str),
            Some(warning),
            "{name}"
        );
    }
    assert!(
        review_items(&window)
            .iter()
            .all(|item| item.method.is_empty())
    );
    // Nothing was approved, so no total is claimed.
    assert_eq!(window.get_review_total().as_str(), "");
}

#[test]
fn totals_count_approved_apps_only_and_unknown_is_not_zero() {
    let pc = Arc::new(
        FakePc::new()
            .with_command("known", r"C:\a\un.exe /S")
            .with_command("unknown", r"C:\b\un.exe /S"),
    );
    let apps = vec![
        sized(
            registry_app("known", "Known", RegistryHive::CurrentUser),
            Some(2_000),
        ),
        sized(
            registry_app("unknown", "Unknown", RegistryHive::CurrentUser),
            None,
        ),
        // Not approved: its entry is gone, and its size must
        // not enter the total.
        sized(
            registry_app("huge", "Huge", RegistryHive::CurrentUser),
            Some(2_000_000_000),
        ),
    ];
    let (window, real, review) = start_review(apps, pc);
    wait_rows(&window, &real, 3);
    tick(&window, "Known");
    tick(&window, "Unknown");
    tick(&window, "Huge");
    window.invoke_review_requested();
    wait_review(&window, &real, &review, "the totals sheet", |window| {
        !window.get_review_checking() && review_items(window).len() == 3
    });
    assert_eq!(
        window.get_review_total().as_str(),
        "2 KB (total incomplete)"
    );
    assert_eq!(
        window.get_review_uninstall_total().as_str(),
        "2 KB (total incomplete)"
    );
    let items = review_items(&window);
    let unknown_only = items
        .iter()
        .find(|item| item.name == "Unknown")
        .expect("the unknown app");
    assert_eq!(unknown_only.size.as_str(), "Unknown");
}

#[test]
fn a_late_answer_is_dropped_when_the_ticks_change() {
    let gate = Arc::new(Door::default());
    let pc = Arc::new(
        FakePc::new()
            .with_command("a", r"C:\a\un.exe /S")
            .with_command("b", r"C:\b\un.exe /S")
            .with_gate(Arc::clone(&gate)),
    );
    let apps = vec![
        registry_app("a", "Alpha", RegistryHive::CurrentUser),
        registry_app("b", "Beta", RegistryHive::CurrentUser),
    ];
    let (window, real, review) = start_review(apps, pc);
    wait_rows(&window, &real, 2);
    tick(&window, "Alpha");
    tick(&window, "Beta");
    window.invoke_review_requested();
    assert!(window.get_review_checking());
    // Change the ticks while the worker is behind the gate.
    tick(&window, "Beta");
    assert_eq!(window.get_selected_count(), 1);
    gate.open();
    wait_review(
        &window,
        &real,
        &review,
        "the late answer to be dropped",
        |window| !window.get_review_checking(),
    );
    assert_eq!(
        review_items(&window),
        Vec::<crate::ReviewItem>::new(),
        "the late answer was dropped, not shown"
    );
    assert_eq!(window.get_selected_count(), 1);
}

#[test]
fn removing_an_item_unticks_its_app_and_recomputes_the_total() {
    let pc = Arc::new(
        FakePc::new()
            .with_command("a", r"C:\a\un.exe /S")
            .with_command("b", r"C:\b\un.exe /S"),
    );
    let apps = vec![
        sized(
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            Some(2_000),
        ),
        sized(
            registry_app("b", "Beta", RegistryHive::CurrentUser),
            Some(3_000),
        ),
    ];
    let (window, real, review) = start_review(apps, pc);
    wait_rows(&window, &real, 2);
    tick(&window, "Alpha");
    tick(&window, "Beta");
    window.invoke_review_requested();
    wait_review(&window, &real, &review, "the sheet", |window| {
        !window.get_review_checking() && review_items(window).len() == 2
    });
    assert_eq!(window.get_selected_count(), 2);
    // Run order puts the larger Beta first, so row 0 is Beta.
    assert_eq!(review_names(&window), ["Beta", "Alpha"]);
    window.invoke_remove_review_item(0);
    assert_eq!(window.get_selected_count(), 1);
    assert_eq!(review_names(&window), ["Alpha"]);
    assert_eq!(window.get_review_total().as_str(), "2 KB");
    let remaining = rows(&window)
        .into_iter()
        .find(|row| row.name == "Beta")
        .expect("Beta still listed");
    assert!(!remaining.selected);
}

#[test]
fn run_does_nothing_and_starts_nothing() {
    let pc = Arc::new(FakePc::new().with_command("a", r"C:\a\un.exe /S"));
    let apps = vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)];
    let (window, real, review) = start_review(apps, pc.clone());
    wait_rows(&window, &real, 1);
    tick(&window, "Alpha");
    window.invoke_review_requested();
    wait_review(&window, &real, &review, "the sheet", |window| {
        !window.get_review_checking() && review_items(window).len() == 1
    });
    window.invoke_review_run_requested();
    assert!(!window.get_run_shown());
    assert_eq!(review_names(&window), ["Alpha"]);
    assert_eq!(window.get_selected_count(), 1);
    assert!(pc.started.lock().unwrap().is_empty(), "nothing was started");
}

#[test]
fn scoop_and_chocolatey_are_not_tickable_and_select_all_skips_them() {
    let apps = vec![
        registry_app("a", "Alpha", RegistryHive::CurrentUser),
        App::from_source(
            AppSource::Scoop,
            "scoop acme",
            KnownOrUnknown::known("Scoop App".to_owned()),
        ),
        App::from_source(
            AppSource::Chocolatey,
            "choco acme",
            KnownOrUnknown::known("Choco App".to_owned()),
        ),
    ];
    let (window, real, _review) = start_review(apps, Arc::new(FakePc::new()));
    wait_rows(&window, &real, 3);
    let scoop = rows(&window)
        .into_iter()
        .find(|row| row.name == "Scoop App")
        .expect("the Scoop row");
    assert!(!scoop.enabled);
    assert_eq!(
        scoop.removal.as_str(),
        "UpkeepMe can't remove this kind of app yet"
    );
    window.invoke_select_all_requested();
    assert_eq!(window.get_selected_count(), 1, "only Alpha ticks");
    window.invoke_invert_requested();
    assert_eq!(window.get_selected_count(), 0, "invert unticks Alpha only");
    assert!(
        !rows(&window)
            .iter()
            .any(|row| row.name == "Scoop App" && row.selected),
        "the Scoop row stays unticked"
    );
}

#[test]
fn the_factory_is_called_on_the_worker_thread() {
    let seen = Arc::new(AtomicBool::new(false));
    let factory_thread = Arc::new(Mutex::new(None::<std::thread::ThreadId>));
    let factory: OutsideFactory = {
        let seen = Arc::clone(&seen);
        let factory_thread = Arc::clone(&factory_thread);
        Arc::new(move |_window: isize| {
            *factory_thread.lock().unwrap() = Some(std::thread::current().id());
            seen.store(true, Ordering::SeqCst);
            Box::new(FakeOutside {
                pc: Arc::new(FakePc::new()),
                files: FakeFiles::with(&[]),
            }) as Box<dyn Outside>
        })
    };
    let window = window();
    let engine = ScanEngine::new(
        registry_only(vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)]),
        quick_limits(),
    );
    let real = RealApps::with_engine_and_dialog_and_factory(
        &window,
        engine,
        export::default_dialog(),
        Some(factory),
    );
    crate::real_apps::wire(&window, real.clone());
    let review = real.review().expect("a factory was supplied");
    wait_rows(&window, &real, 1);
    let main_thread = std::thread::current().id();
    tick(&window, "Alpha");
    window.invoke_review_requested();
    wait_review(&window, &real, &review, "checking to finish", |window| {
        !window.get_review_checking()
    });
    assert!(seen.load(Ordering::SeqCst), "the factory was called");
    assert_ne!(
        *factory_thread.lock().unwrap(),
        Some(main_thread),
        "the factory runs on a worker thread, not the window's"
    );
}

#[test]
fn a_late_answer_from_an_older_open_is_dropped_when_a_newer_open_starts() {
    // First check: both apps approved, held after reading Alpha.
    // Second check: Alpha is gone. Only the second answer may
    // be shown, however late the first one arrives.
    let gate = Arc::new(Door::default());
    let gate_used = Arc::new(AtomicBool::new(false));
    let first_pc = Arc::new(
        FakePc::new()
            .with_command("a", r"C:\a\un.exe /S")
            .with_command("b", r"C:\b\un.exe /S")
            .with_gate(Arc::clone(&gate))
            .with_gate_used(Arc::clone(&gate_used)),
    );
    let second_pc = Arc::new(
        FakePc::new()
            .with_entry("a", EntryRead::Gone)
            .with_command("b", r"C:\b\un.exe /S")
            .with_gate(Arc::clone(&gate))
            .with_gate_used(Arc::clone(&gate_used)),
    );
    let calls = Arc::new(AtomicUsize::new(0));
    let factory: OutsideFactory = {
        let calls = Arc::clone(&calls);
        let first_pc = Arc::clone(&first_pc);
        let second_pc = Arc::clone(&second_pc);
        Arc::new(move |_window: isize| {
            let pc = if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                Arc::clone(&first_pc)
            } else {
                Arc::clone(&second_pc)
            };
            Box::new(FakeOutside {
                pc,
                files: FakeFiles::with(&[
                    r"C:\a\un.exe",
                    r"C:\b\un.exe",
                    r"C:\Windows\System32\Dism.exe",
                ]),
            }) as Box<dyn Outside>
        })
    };
    let window = window();
    let engine = ScanEngine::new(
        registry_only(vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ]),
        quick_limits(),
    );
    let real = RealApps::with_engine_and_dialog_and_factory(
        &window,
        engine,
        export::default_dialog(),
        Some(factory),
    );
    crate::real_apps::wire(&window, real.clone());
    let review = real.review().expect("a factory was supplied");
    wait_rows(&window, &real, 2);
    tick(&window, "Alpha");
    tick(&window, "Beta");
    window.invoke_review_requested();
    wait_review(
        &window,
        &real,
        &review,
        "the first check to hold",
        |_window| first_pc.reads() >= 1,
    );
    window.invoke_review_requested();
    wait_review(&window, &real, &review, "the newer open", |window| {
        !window.get_review_checking() && review_items(window).len() == 2
    });
    let alpha = review_items(&window)
        .into_iter()
        .find(|item| item.name.as_str() == "Alpha")
        .expect("Alpha is on the sheet");
    assert_eq!(
        alpha.warning.as_str(),
        "This app is no longer on this PC.",
        "the newer check is the one shown"
    );
    gate.open();
    for _ in 0..200 {
        real.apply_pending(&window);
        review.apply_pending(&window);
        std::thread::sleep(Duration::from_millis(5));
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(10));
    }
    let alpha = review_items(&window)
        .into_iter()
        .find(|item| item.name.as_str() == "Alpha")
        .expect("Alpha is still on the sheet");
    assert_eq!(
        alpha.warning.as_str(),
        "This app is no longer on this PC.",
        "the older answer did not replace the sheet"
    );
    assert_eq!(review_names(&window).len(), 2);
}

#[test]
fn approved_apps_lead_in_run_order_and_unapproved_follow_with_their_reasons() {
    // Ticked order is Quiet, Gone, Window. The approved apps
    // must be reordered to run order (Window first), and the
    // unapproved app must follow them, not stay in tick order.
    let pc = Arc::new(
        FakePc::new()
            .with_command("a", r"C:\a\un.exe /S")
            .with_command("b", r"C:\b\un.exe")
            .with_entry("gone", EntryRead::Gone),
    );
    let apps = vec![
        registry_app("a", "Quiet App", RegistryHive::CurrentUser),
        registry_app("gone", "Gone App", RegistryHive::CurrentUser),
        registry_app("b", "Window App", RegistryHive::LocalMachine),
    ];
    let (window, real, review) = start_review(apps, pc);
    wait_rows(&window, &real, 3);
    tick(&window, "Quiet App");
    tick(&window, "Gone App");
    tick(&window, "Window App");
    window.invoke_review_requested();
    wait_review(&window, &real, &review, "the mixed sheet", |window| {
        !window.get_review_checking() && review_items(window).len() == 3
    });
    assert_eq!(
        review_names(&window),
        ["Window App", "Quiet App", "Gone App"],
        "approved apps in run order, then the unapproved app"
    );
    let items = review_items(&window);
    assert_eq!(items[0].method.as_str(), "Opens its own window");
    assert_eq!(items[1].method.as_str(), "Quietly");
    assert_eq!(items[2].method.as_str(), "");
    assert_eq!(
        items[2].warning.as_str(),
        "This app is no longer on this PC."
    );
    // No run factory here, so Run stays off even with
    // approved apps on the sheet.
    assert_eq!(
        window.get_review_run_label().as_str(),
        "Uninstalling is not switched on yet"
    );
    assert!(!window.get_review_run_enabled());
}

#[test]
fn a_review_answer_that_arrives_after_the_sheet_is_closed_is_dropped() {
    let gate = Arc::new(Door::default());
    let pc = Arc::new(
        FakePc::new()
            .with_command("a", r"C:\a\un.exe /S")
            .with_gate(Arc::clone(&gate)),
    );
    let (window, real, review) = start_review(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Arc::clone(&pc),
    );
    wait_rows(&window, &real, 1);
    tick(&window, "Alpha");
    window.invoke_review_requested();
    for _ in 0..4000 {
        if pc.reads() >= 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(pc.reads(), 1, "the worker is held behind the gate");
    window.set_review_shown(false);
    gate.open();
    wait_review(
        &window,
        &real,
        &review,
        "the closed sheet to stay closed",
        |window| !window.get_review_checking(),
    );
    assert!(
        !window.get_review_shown(),
        "the late answer did not reopen it"
    );
    assert_eq!(review_items(&window).len(), 0);
}

#[test]
fn a_new_scan_while_review_is_checking_drops_the_old_answer() {
    let gate = Arc::new(Door::default());
    let pc = Arc::new(
        FakePc::new()
            .with_command("a", r"C:\a\un.exe /S")
            .with_gate(Arc::clone(&gate)),
    );
    let (window, real, review) = start_review(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Arc::clone(&pc),
    );
    wait_rows(&window, &real, 1);
    tick(&window, "Alpha");
    window.invoke_review_requested();
    for _ in 0..4000 {
        if pc.reads() >= 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(pc.reads(), 1, "the worker is held behind the gate");
    let generation_before = real.scan_generation();
    real.rescan(&window);
    assert!(
        real.scan_generation() > generation_before,
        "the rescan started"
    );
    // Untick while the old check is still held: the ticked set
    // the answer was checked for no longer stands.
    tick(&window, "Alpha");
    assert_eq!(
        window.get_selected_count(),
        0,
        "Alpha is unticked before the old answer arrives"
    );
    gate.open();
    wait_review(
        &window,
        &real,
        &review,
        "the old answer to be dropped",
        |window| !window.get_review_checking(),
    );
    assert!(
        review_items(&window).is_empty(),
        "the stale answer did not rebuild the sheet"
    );
    assert!(
        !window.get_review_run_enabled(),
        "Run stays off with no checked apps"
    );
}
