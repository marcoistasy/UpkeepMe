//! Real Run tests, over a pretend `Outside`.
//!
//! The scan is fake, the Review factory and the Run factory
//! both return a pretend PC, and no program is started. The
//! pretend clock advances only when the run waits, so half an
//! hour passes at once. The run is driven through the real
//! `MainWindow`: tick, Review, Run, then the row states the
//! events produce.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use apps::engine::{ScanEngine, ScanInputs};
use apps::types::{ScanResult, StoreManifest, StorePackage};
use apps::uninstall::NoLaunch;
use apps::uninstall::command::{Files, Registered};
use apps::uninstall::helper::Line;
use apps::uninstall::one_app::{
    EntryRead, Family, FeatureRead, Look, Outside, PackageRead, StartFailure,
};
use apps::uninstall::queue::Event;
use apps::uninstall::result::Outcome;
use i_slint_backend_testing::{init_no_event_loop, mock_elapsed_time};
use platform::Received;
use slint::{ComponentHandle, Model, platform::WindowEvent};
use upkeepme_core::app::{
    App, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView,
};

use crate::MainWindow;
use crate::RunCommand;
use crate::RunRowState;
use crate::export;
use crate::outcome_words::words as outcome_words_for;
use crate::real_apps::RealApps;
use crate::real_review::RealReview;
use crate::real_review::{OutsideFactory, RUN_LABEL};
use crate::real_run::{CLOSE_MESSAGE, RunFactory};
use crate::real_tests::{found, inputs, quick_limits, row_names, rows};

pub(crate) const SECOND: Duration = Duration::from_secs(1);
pub(crate) const NEVER: Duration = Duration::from_secs(1_000_000);

// ---- A door a pretend start waits behind ----

#[derive(Default)]
pub(crate) struct Door {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Door {
    pub(crate) fn open(&self) {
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

// ---- What a pretend uninstaller does ----

#[derive(Clone, Default)]
pub(crate) struct Act {
    pub(crate) ends: Duration,
    pub(crate) code: u32,
    pub(crate) removes: Vec<(String, Duration)>,
    pub(crate) start_failure: Option<StartFailure>,
    pub(crate) prompt_failure: Option<StartFailure>,
    pub(crate) idle: bool,
    pub(crate) end_fails: bool,
    pub(crate) panic: bool,
    pub(crate) fail_once: bool,
}

pub(crate) fn act(code: u32, removes: &[(&str, Duration)]) -> Act {
    Act {
        ends: SECOND,
        code,
        removes: removes
            .iter()
            .map(|(name, after)| (name.to_string(), *after))
            .collect(),
        ..Act::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum HelperKind {
    #[default]
    PromptDeclined,
    NeedsAdministrator,
    NeedsOwnPrompt,
    ClosedLine,
    /// The helper answers Done, as if it removed the app.
    DoneLine,
}

struct DoneLine {
    calls: Mutex<usize>,
}

impl Line for DoneLine {
    fn send(&self, _message: &str) -> Result<(), String> {
        Ok(())
    }

    fn receive(&self, _limit: Option<Duration>) -> Received {
        let mut calls = self.calls.lock().unwrap();
        *calls += 1;
        if *calls < 2 {
            Received::Nothing
        } else {
            Received::Message("done\t1\tremoved".to_owned())
        }
    }
}

struct ClosedLine;

impl Line for ClosedLine {
    fn send(&self, _message: &str) -> Result<(), String> {
        Err("closed".to_owned())
    }

    fn receive(&self, _limit: Option<Duration>) -> Received {
        Received::Closed
    }
}

pub(crate) struct PcState {
    entries: Mutex<HashMap<String, EntryRead>>,
    packages: Mutex<HashMap<String, PackageRead>>,
    feature: Mutex<FeatureRead>,
    acts: Mutex<HashMap<String, Act>>,
    started: Mutex<Vec<String>>,
    end_calls: Mutex<usize>,
    clock: Mutex<Duration>,
    pending_removals: Mutex<Vec<(String, Duration)>>,
    read_counts: Mutex<HashMap<String, usize>>,
    second_read: Mutex<HashMap<String, EntryRead>>,
    installer_busy_until: Mutex<Duration>,
    helper_kind: Mutex<HelperKind>,
    factory_calls: Mutex<usize>,
    attempts: Mutex<HashMap<String, usize>>,
    gate: Mutex<Option<Arc<Door>>>,
    /// A gate for `read_entry` only, holding the first read
    /// after it is set, so a check can be held while the
    /// sheet is closed or superseded. Later reads pass.
    review_gate: Mutex<Option<Arc<Door>>>,
    review_gate_used: Mutex<bool>,
    review_reads: Mutex<usize>,
}

impl Default for PcState {
    fn default() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            packages: Mutex::new(HashMap::new()),
            feature: Mutex::new(FeatureRead::On),
            acts: Mutex::new(HashMap::new()),
            started: Mutex::new(Vec::new()),
            end_calls: Mutex::new(0),
            clock: Mutex::new(Duration::ZERO),
            pending_removals: Mutex::new(Vec::new()),
            read_counts: Mutex::new(HashMap::new()),
            second_read: Mutex::new(HashMap::new()),
            installer_busy_until: Mutex::new(Duration::ZERO),
            helper_kind: Mutex::new(HelperKind::PromptDeclined),
            factory_calls: Mutex::new(0),
            attempts: Mutex::new(HashMap::new()),
            gate: Mutex::new(None),
            review_gate: Mutex::new(None),
            review_gate_used: Mutex::new(false),
            review_reads: Mutex::new(0),
        }
    }
}

impl PcState {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            feature: Mutex::new(FeatureRead::On),
            helper_kind: Mutex::new(HelperKind::PromptDeclined),
            ..Self::default()
        })
    }

    pub(crate) fn with_entry(self: &Arc<Self>, subkey: &str, read: EntryRead) -> Arc<Self> {
        self.entries.lock().unwrap().insert(subkey.to_owned(), read);
        Arc::clone(self)
    }

    pub(crate) fn with_command(self: &Arc<Self>, subkey: &str, command: &str) -> Arc<Self> {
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

    pub(crate) fn with_second_read(self: &Arc<Self>, subkey: &str, read: EntryRead) -> Arc<Self> {
        self.second_read
            .lock()
            .unwrap()
            .insert(subkey.to_owned(), read);
        Arc::clone(self)
    }

    pub(crate) fn with_act(self: &Arc<Self>, name: &str, act: Act) -> Arc<Self> {
        self.acts.lock().unwrap().insert(name.to_lowercase(), act);
        Arc::clone(self)
    }

    pub(crate) fn with_package(self: &Arc<Self>, full_name: &str) -> Arc<Self> {
        self.packages.lock().unwrap().insert(
            full_name.to_owned(),
            PackageRead::Present(Box::new(store_package(full_name))),
        );
        Arc::clone(self)
    }

    pub(crate) fn with_gate(self: &Arc<Self>, gate: Arc<Door>) -> Arc<Self> {
        *self.gate.lock().unwrap() = Some(gate);
        Arc::clone(self)
    }

    pub(crate) fn with_review_gate(self: &Arc<Self>, gate: Arc<Door>) -> Arc<Self> {
        *self.review_gate.lock().unwrap() = Some(gate);
        Arc::clone(self)
    }

    pub(crate) fn review_reads(&self) -> usize {
        *self.review_reads.lock().unwrap()
    }

    pub(crate) fn with_helper(self: &Arc<Self>, kind: HelperKind) -> Arc<Self> {
        *self.helper_kind.lock().unwrap() = kind;
        Arc::clone(self)
    }

    pub(crate) fn busy_for(self: &Arc<Self>, until: Duration) -> Arc<Self> {
        *self.installer_busy_until.lock().unwrap() = until;
        Arc::clone(self)
    }

    pub(crate) fn started(&self) -> Vec<String> {
        self.started.lock().unwrap().clone()
    }

    pub(crate) fn end_calls(&self) -> usize {
        *self.end_calls.lock().unwrap()
    }

    fn advance(&self, time: Duration) {
        let now = {
            let mut clock = self.clock.lock().unwrap();
            *clock += time;
            *clock
        };
        std::thread::sleep(Duration::from_millis(1));
        let due: Vec<String> = self
            .pending_removals
            .lock()
            .unwrap()
            .extract_if(.., |(_, at)| *at <= now)
            .map(|(name, _)| name)
            .collect();
        for name in due {
            if name == "the feature" {
                *self.feature.lock().unwrap() = FeatureRead::Off;
            } else if self.packages.lock().unwrap().remove(&name).is_some() {
            } else {
                self.entries.lock().unwrap().remove(&name);
            }
        }
    }

    fn begin(self: &Arc<Self>, name: &str, act: Act) -> Result<Box<dyn Family>, StartFailure> {
        if act.panic {
            panic!("pretend panic");
        }
        let attempt = {
            let mut attempts = self.attempts.lock().unwrap();
            let count = attempts.entry(name.to_lowercase()).or_insert(0);
            let attempt = *count;
            *count += 1;
            attempt
        };
        if act.fail_once && attempt == 0 {
            return Err(StartFailure::Other {
                reason: "pretend".to_owned(),
                code: Some(42),
            });
        }
        let now = *self.clock.lock().unwrap();
        for (name, after) in &act.removes {
            self.pending_removals
                .lock()
                .unwrap()
                .push((name.clone(), now + *after));
        }
        Ok(Box::new(Pretend {
            act,
            since: now,
            pc: Arc::clone(self),
        }))
    }
}

struct Pretend {
    act: Act,
    since: Duration,
    pc: Arc<PcState>,
}

impl Family for Pretend {
    fn look(&mut self) -> Result<Look, String> {
        let elapsed = (*self.pc.clock.lock().unwrap()).saturating_sub(self.since);
        if elapsed < self.act.ends {
            Ok(Look {
                running: 1,
                exit_code: None,
                used: Some(if self.act.idle {
                    (Duration::ZERO, 0)
                } else {
                    (elapsed, elapsed.as_secs() * 1_000_000)
                }),
                sees_children: true,
            })
        } else {
            Ok(Look {
                running: 0,
                exit_code: Some(self.act.code),
                used: None,
                sees_children: true,
            })
        }
    }

    fn end(&mut self) -> Result<(), String> {
        *self.pc.end_calls.lock().unwrap() += 1;
        if self.act.end_fails {
            Err("pretend refusal".to_owned())
        } else {
            Ok(())
        }
    }
}

#[derive(Default)]
struct FakeFiles {
    files: std::collections::HashSet<String>,
}

impl FakeFiles {
    fn with(files: &[&str]) -> Self {
        let mut set: std::collections::HashSet<String> =
            files.iter().map(|file| file.to_lowercase()).collect();
        set.insert(r"C:\Windows\System32\msiexec.exe".to_lowercase());
        set.insert(r"C:\Windows\System32\Dism.exe".to_lowercase());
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

struct FakeOutside {
    pc: Arc<PcState>,
    files: FakeFiles,
}

impl Outside for FakeOutside {
    fn read_entry(&self, key: &RegistryKeyRef) -> EntryRead {
        let count = {
            let mut counts = self.pc.read_counts.lock().unwrap();
            let count = counts.entry(key.subkey.clone()).or_insert(0);
            *count += 1;
            *count
        };
        let result = if count >= 2
            && let Some(read) = self.pc.second_read.lock().unwrap().get(&key.subkey)
        {
            read.clone()
        } else {
            self.pc
                .entries
                .lock()
                .unwrap()
                .get(&key.subkey)
                .cloned()
                .unwrap_or(EntryRead::Gone)
        };
        *self.pc.review_reads.lock().unwrap() += 1;
        let gate = {
            let mut used = self.pc.review_gate_used.lock().unwrap();
            let gate = self.pc.review_gate.lock().unwrap().clone();
            if *used || gate.is_none() {
                None
            } else {
                *used = true;
                gate
            }
        };
        if let Some(gate) = gate {
            gate.wait();
        }
        result
    }

    fn read_package(&self, full_name: &str) -> PackageRead {
        self.pc
            .packages
            .lock()
            .unwrap()
            .get(full_name)
            .cloned()
            .unwrap_or(PackageRead::Gone { names: Vec::new() })
    }

    fn read_feature(&self, _name: &str) -> FeatureRead {
        self.pc.feature.lock().unwrap().clone()
    }

    fn files(&self) -> &dyn Files {
        &self.files
    }

    fn installer_busy(&self) -> bool {
        *self.pc.clock.lock().unwrap() < *self.pc.installer_busy_until.lock().unwrap()
    }

    fn start(&self, launch: &apps::uninstall::Launch) -> Result<Box<dyn Family>, StartFailure> {
        if let Some(gate) = self.pc.gate.lock().unwrap().clone() {
            gate.wait();
        }
        self.pc.started.lock().unwrap().push(launch.program.clone());
        let name = launch.program.split('\\').nth(1).unwrap_or("other");
        let act = self
            .pc
            .acts
            .lock()
            .unwrap()
            .get(&name.to_lowercase())
            .cloned()
            .ok_or_else(|| StartFailure::Other {
                reason: "no pretend act".to_owned(),
                code: None,
            })?;
        if let Some(failure) = &act.start_failure {
            return Err(failure.clone());
        }
        self.pc.begin(name, act)
    }

    fn start_with_prompt(
        &self,
        launch: &apps::uninstall::Launch,
    ) -> Result<Box<dyn Family>, StartFailure> {
        self.pc
            .started
            .lock()
            .unwrap()
            .push(format!("prompt {}", launch.program));
        let name = launch.program.split('\\').nth(1).unwrap_or("other");
        let act = self
            .pc
            .acts
            .lock()
            .unwrap()
            .get(&name.to_lowercase())
            .cloned()
            .ok_or_else(|| StartFailure::Other {
                reason: "no pretend act".to_owned(),
                code: None,
            })?;
        if let Some(failure) = &act.prompt_failure {
            return Err(failure.clone());
        }
        self.pc.begin(name, act)
    }

    fn helper(&self) -> Result<Arc<dyn Line>, StartFailure> {
        match *self.pc.helper_kind.lock().unwrap() {
            HelperKind::PromptDeclined => Err(StartFailure::PromptDeclined),
            HelperKind::NeedsAdministrator => Err(StartFailure::NeedsAdministrator),
            HelperKind::NeedsOwnPrompt => Err(StartFailure::NeedsOwnPrompt),
            HelperKind::ClosedLine => Ok(Arc::new(ClosedLine)),
            HelperKind::DoneLine => Ok(Arc::new(DoneLine {
                calls: Mutex::new(0),
            })),
        }
    }

    fn remove_package(&self, full_name: &str) -> Result<Box<dyn Family>, StartFailure> {
        self.pc
            .started
            .lock()
            .unwrap()
            .push(format!("remove {full_name}"));
        let act = self
            .pc
            .acts
            .lock()
            .unwrap()
            .get("store")
            .cloned()
            .ok_or_else(|| StartFailure::Other {
                reason: "no pretend act".to_owned(),
                code: None,
            })?;
        self.pc.begin("store", act)
    }

    fn now(&self) -> Duration {
        *self.pc.clock.lock().unwrap()
    }

    fn wait(&self, time: Duration) {
        self.pc.advance(time);
    }
}

fn fake_files() -> FakeFiles {
    FakeFiles::with(&[
        r"C:\a\un.exe",
        r"C:\b\un.exe",
        r"C:\c\un.exe",
        r"C:\d\un.exe",
        r"C:\steam\steam.exe",
    ])
}

fn make_outside(pc: Arc<PcState>) -> Box<dyn Outside> {
    Box::new(FakeOutside {
        pc,
        files: fake_files(),
    }) as Box<dyn Outside>
}

fn review_factory(pc: Arc<PcState>) -> OutsideFactory {
    Arc::new(move |_window: isize| make_outside(Arc::clone(&pc)))
}

fn run_factory(pc: Arc<PcState>) -> RunFactory {
    Arc::new(move |_window: isize| {
        *pc.factory_calls.lock().unwrap() += 1;
        make_outside(Arc::clone(&pc))
    })
}

fn delayed_run_factory(pc: Arc<PcState>, delay: Duration) -> RunFactory {
    Arc::new(move |_window: isize| {
        std::thread::sleep(delay);
        *pc.factory_calls.lock().unwrap() += 1;
        make_outside(Arc::clone(&pc))
    })
}

fn store_package(full_name: &str) -> StorePackage {
    StorePackage {
        package_name: full_name.to_owned(),
        short_name: full_name.split('_').next().unwrap_or("").to_owned(),
        display_name: None,
        resolved_display_name: None,
        publisher: None,
        display_version: None,
        install_location: Some(format!(r"C:\Program Files\WindowsApps\{full_name}")),
        icon_source: None,
        uninstall_command: None,
        is_framework: false,
        is_resource_package: false,
        is_bundle: false,
        signature_system: false,
        status_unavailable: false,
        manifest: StoreManifest::Removable,
    }
}

// ---- Apps and starting ----

pub(crate) fn registry_app(subkey: &str, name: &str, hive: RegistryHive) -> App {
    App::from_registry_key(
        RegistryKeyRef {
            hive,
            view: RegistryView::View64,
            subkey: subkey.to_owned(),
        },
        KnownOrUnknown::known(name.to_owned()),
    )
}

fn scan_inputs(registry: Vec<App>, store: Vec<App>, features: Vec<App>) -> ScanInputs {
    let mut found_inputs = inputs();
    found_inputs.registry = found(registry);
    found_inputs.store = found(store);
    found_inputs.steam = found(Vec::new());
    found_inputs.scoop = found(Vec::new());
    found_inputs.chocolatey = found(Vec::new());
    found_inputs.features = found(features);
    found_inputs.folders = Arc::new(|_, _| ScanResult::default());
    found_inputs
}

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

pub(crate) struct Setup {
    pub(crate) window: MainWindow,
    pub(crate) real: Arc<RealApps>,
    pub(crate) review: Arc<RealReview>,
    pub(crate) pc: Arc<PcState>,
    pub(crate) log_path: std::path::PathBuf,
}

static LOG_COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A fresh temporary folder for this test's log, never the
/// removals' real file.
pub(crate) fn temp_log_path() -> std::path::PathBuf {
    let number = LOG_COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let dir = std::env::temp_dir().join(format!(
        "upkeepme-4g-{}-{}-{}",
        std::process::id(),
        stamp,
        number
    ));
    std::fs::create_dir_all(&dir).expect("the log folder is created");
    dir.join("operations.log")
}

/// A log path that can never be written: a directory sits
/// where the file should go, so every append is refused.
pub(crate) fn unwritable_log_path() -> std::path::PathBuf {
    let path = temp_log_path();
    std::fs::create_dir(&path).expect("a directory blocks the log file");
    path
}

fn start_with(
    registry: Vec<App>,
    store: Vec<App>,
    features: Vec<App>,
    pc: Arc<PcState>,
    run: Option<RunFactory>,
) -> Setup {
    start_with_log(registry, store, features, pc, run, temp_log_path())
}

fn start_with_log(
    registry: Vec<App>,
    store: Vec<App>,
    features: Vec<App>,
    pc: Arc<PcState>,
    run: Option<RunFactory>,
    log_path: std::path::PathBuf,
) -> Setup {
    let window = window();
    let engine = ScanEngine::new(scan_inputs(registry, store, features), quick_limits());
    let real = RealApps::with_engine_and_dialog_and_factories(
        &window,
        engine,
        export::default_dialog(),
        Some(review_factory(Arc::clone(&pc))),
        run,
        Some(log_path.clone()),
    );
    crate::real_apps::wire(&window, real.clone());
    let review = real.review().expect("a factory was supplied");
    Setup {
        window,
        real,
        review,
        pc,
        log_path,
    }
}

pub(crate) fn start_setup(
    registry: Vec<App>,
    store: Vec<App>,
    features: Vec<App>,
    pc: Arc<PcState>,
) -> Setup {
    let run = run_factory(Arc::clone(&pc));
    start_with(registry, store, features, pc, Some(run))
}

pub(crate) fn drain(setup: &Setup) {
    setup.real.apply_pending(&setup.window);
    setup.review.apply_pending(&setup.window);
    setup.review.run_controller().apply_pending(&setup.window);
}

fn wait_rows(setup: &Setup, count: usize) {
    for _ in 0..4000 {
        drain(setup);
        if rows(&setup.window).len() == count {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    panic!("never happened: {count} rows");
}

fn tick(setup: &Setup, name: &str) {
    let at = row_names(&setup.window)
        .iter()
        .position(|row| row == name)
        .unwrap_or_else(|| panic!("{name} is listed")) as i32;
    setup.window.invoke_toggle_requested(at);
}

fn open_review(setup: &Setup) {
    setup.window.invoke_review_requested();
    for _ in 0..4000 {
        drain(setup);
        if !setup.window.get_review_checking() && setup.window.get_uninstall_items().row_count() > 0
        {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    panic!("never happened: the checked sheet");
}

/// Ticks the names, opens Review and starts the run.
pub(crate) fn start_run(setup: &Setup, names: &[&str]) {
    for _ in 0..4000 {
        drain(setup);
        if names
            .iter()
            .all(|name| row_names(&setup.window).contains(&name.to_string()))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    for name in names {
        tick(setup, name);
    }
    open_review(setup);
    setup.window.invoke_review_run_requested();
    assert!(setup.window.get_run_shown(), "the run view opens");
}

pub(crate) fn wait_run(setup: &Setup, what: &str, done: impl Fn(&MainWindow) -> bool) {
    for _ in 0..4000 {
        drain(setup);
        if done(&setup.window) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    panic!("never happened: {what}");
}

pub(crate) fn wait_finished(setup: &Setup) {
    wait_run(setup, "the run to finish", |_window| {
        !setup.review.run_active()
    });
}

fn run_items(window: &MainWindow) -> Vec<crate::RunItem> {
    window.get_run_items().iter().collect()
}

pub(crate) fn run_item(window: &MainWindow, name: &str) -> crate::RunItem {
    run_items(window)
        .into_iter()
        .find(|item| item.name == name)
        .unwrap_or_else(|| panic!("{name} is in the run"))
}

fn assert_row(window: &MainWindow, name: &str, state: RunRowState, word: &str, detail: &str) {
    let item = run_item(window, name);
    assert_eq!(item.state, state, "{name} state");
    assert_eq!(item.word.as_str(), word, "{name} word");
    assert_eq!(item.detail.as_str(), detail, "{name} detail");
}

fn one_app_pc(subkey: &str, command: &str, act: Act) -> Arc<PcState> {
    PcState::new()
        .with_command(subkey, command)
        .with_act(subkey, act)
}

pub(crate) fn one_app_setup(
    subkey: &str,
    name: &str,
    hive: RegistryHive,
    command: &str,
    act: Act,
) -> Setup {
    let pc = one_app_pc(subkey, command, act);
    let apps = vec![registry_app(subkey, name, hive)];
    start_setup(apps, Vec::new(), Vec::new(), pc)
}

// ---- Outcome words ----

#[test]
fn every_outcome_has_its_words() {
    let check = |outcome: Outcome, state: RunRowState, word: &str, detail: &str| {
        let words = outcome_words_for(&outcome);
        assert_eq!(
            (words.state, words.word.as_str(), words.detail.as_str()),
            (state, word, detail),
            "{outcome:?}"
        );
    };
    check(
        Outcome::Removed {
            restart_needed: false,
        },
        RunRowState::Done,
        "",
        "",
    );
    check(
        Outcome::Removed {
            restart_needed: true,
        },
        RunRowState::Done,
        "",
        "Restart Windows to finish",
    );
    check(
        Outcome::RemovedWithAnother,
        RunRowState::Done,
        "",
        "Removed together with another app",
    );
    check(
        Outcome::NoLongerRegistered,
        RunRowState::Skipped,
        "Not found",
        "It was already gone from Windows' list",
    );
    check(
        Outcome::ChangedSinceReview,
        RunRowState::Skipped,
        "",
        "It changed after you reviewed it. Scan and review it again",
    );
    check(
        Outcome::Unreadable {
            reason: "denied".to_owned(),
        },
        RunRowState::Failed,
        "",
        "Windows could not read its entry: denied.",
    );
    check(
        Outcome::CannotStart(NoLaunch::NoCommand),
        RunRowState::Failed,
        "",
        "This app has no uninstall command, so UpkeepMe can't remove it.",
    );
    check(
        Outcome::CannotStart(NoLaunch::ProgramMissing {
            command: r"C:\Missing\un.exe".to_owned(),
        }),
        RunRowState::Failed,
        "",
        "Its uninstall program is not there, so UpkeepMe can't remove it.",
    );
    check(
        Outcome::CannotStart(NoLaunch::Refused {
            command: r"\\server\un.exe".to_owned(),
            reason: "it is on the network".into(),
        }),
        RunRowState::Failed,
        "",
        "This uninstall command can't be started safely: it is on the network.",
    );
    check(
        Outcome::StartFailed {
            reason: "pretend".to_owned(),
            code: Some(42),
        },
        RunRowState::Failed,
        "",
        "Windows could not start it: pretend (error 42).",
    );
    check(
        Outcome::StartFailed {
            reason: "pretend".to_owned(),
            code: None,
        },
        RunRowState::Failed,
        "",
        "Windows could not start it: pretend.",
    );
    check(
        Outcome::NeedsAdministrator,
        RunRowState::Skipped,
        "",
        "It needs administrator rights",
    );
    check(
        Outcome::NeedsOwnPrompt,
        RunRowState::Skipped,
        "",
        "It needs administrator rights",
    );
    check(
        Outcome::PromptDeclined,
        RunRowState::Skipped,
        "",
        "You said no to the administrator prompt",
    );
    check(
        Outcome::HelperLost,
        RunRowState::Failed,
        "Unknown",
        "The administrator helper closed. Its uninstaller may still be running",
    );
    check(
        Outcome::RestartToFinish,
        RunRowState::Skipped,
        "Restart needed",
        "Restart Windows to finish removing it",
    );
    check(
        Outcome::Cancelled,
        RunRowState::Skipped,
        "Cancelled",
        "Its uninstaller was cancelled",
    );
    check(
        Outcome::AnotherInstallRunning,
        RunRowState::Skipped,
        "",
        "Another installation was still running",
    );
    check(
        Outcome::Failed { code: 5 },
        RunRowState::Failed,
        "",
        "Its uninstaller ended with error 5.",
    );
    check(
        Outcome::StillInstalled,
        RunRowState::Failed,
        "",
        "Its uninstaller ended, but the app is still installed",
    );
    check(
        Outcome::SteamDidNotFinish,
        RunRowState::Skipped,
        "Unknown",
        "Steam had not finished. It may still be removing it",
    );
    check(
        Outcome::Skipped,
        RunRowState::Skipped,
        "",
        "You went on. Its uninstaller may still be running",
    );
    check(
        Outcome::Ended,
        RunRowState::Failed,
        "Ended",
        "You ended its uninstaller. The app may be partly removed",
    );
    check(
        Outcome::TookTooLong,
        RunRowState::Failed,
        "Unknown",
        "Still running after half an hour. UpkeepMe left it running",
    );
    check(Outcome::NotStarted, RunRowState::Skipped, "Not started", "");
}

// ---- Runs ----

#[test]
fn a_removed_app_shows_done_with_the_restart_detail() {
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act(3010, &[("a", SECOND)]),
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Done,
        "",
        "Restart Windows to finish",
    );
    assert_eq!(
        *setup.pc.factory_calls.lock().unwrap(),
        1,
        "one Outside for the whole run"
    );
}

#[test]
fn one_outside_makes_the_whole_run_in_order() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta"]);
    wait_finished(&setup);
    assert_eq!(setup.pc.started(), [r"C:\a\un.exe", r"C:\b\un.exe"]);
    assert_eq!(*setup.pc.factory_calls.lock().unwrap(), 1);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
    assert_row(&setup.window, "Beta", RunRowState::Done, "", "");
}

#[test]
fn an_app_removed_with_another_is_done() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND), ("b", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta"]);
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
    assert_row(
        &setup.window,
        "Beta",
        RunRowState::Done,
        "",
        "Removed together with another app",
    );
    assert_eq!(setup.pc.started().len(), 1, "the second was not started");
}

#[test]
fn no_longer_registered_is_skipped_as_not_found() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_second_read("a", EntryRead::Gone)
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "Not found",
        "It was already gone from Windows' list",
    );
    assert!(setup.pc.started().is_empty());
}

#[test]
fn changed_since_review_is_skipped() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_second_read(
            "a",
            EntryRead::Present(Registered {
                key_name: "a".to_owned(),
                name: Some("a".to_owned()),
                uninstall: Some(r"C:\b\un.exe".to_owned()),
                ..Registered::default()
            }),
        )
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "It changed after you reviewed it. Scan and review it again",
    );
    assert!(setup.pc.started().is_empty());
}

#[test]
fn unreadable_is_failed_with_the_reason() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_second_read("a", EntryRead::Unreadable("denied".to_owned()))
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "",
        "Windows could not read its entry: denied.",
    );
    assert!(setup.pc.started().is_empty());
}

#[test]
fn cannot_start_uses_the_review_words() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_second_read(
            "a",
            EntryRead::Present(Registered {
                key_name: "a".to_owned(),
                name: Some("a".to_owned()),
                uninstall: Some(r"C:\Missing\un.exe".to_owned()),
                ..Registered::default()
            }),
        )
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "",
        "Its uninstall program is not there, so UpkeepMe can't remove it.",
    );
}

#[test]
fn start_failed_carries_the_reason_and_code() {
    let mut act = act(0, &[("a", SECOND)]);
    act.start_failure = Some(StartFailure::Other {
        reason: "pretend".to_owned(),
        code: Some(42),
    });
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "",
        "Windows could not start it: pretend (error 42).",
    );
}

#[test]
fn exit_codes_map_to_their_rows() {
    for (code, state, word, detail) in [
        (
            3010,
            RunRowState::Skipped,
            "Restart needed",
            "Restart Windows to finish removing it",
        ),
        (
            1602,
            RunRowState::Skipped,
            "Cancelled",
            "Its uninstaller was cancelled",
        ),
        (
            1618,
            RunRowState::Skipped,
            "",
            "Another installation was still running",
        ),
        (
            5,
            RunRowState::Failed,
            "",
            "Its uninstaller ended with error 5.",
        ),
        (
            0,
            RunRowState::Failed,
            "",
            "Its uninstaller ended, but the app is still installed",
        ),
    ] {
        let setup = one_app_setup(
            "a",
            "Alpha",
            RegistryHive::CurrentUser,
            r"C:\a\un.exe /S",
            act(code, &[]),
        );
        start_run(&setup, &["Alpha"]);
        wait_finished(&setup);
        assert_row(&setup.window, "Alpha", state, word, detail);
    }
}

#[test]
fn needs_administrator_prompt_declined_and_needs_own_prompt_are_skipped() {
    // Helper says no rights at once.
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_helper(HelperKind::NeedsAdministrator);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::LocalMachine)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "It needs administrator rights",
    );

    // Direct start needs rights, the prompt says no.
    let mut prompt_act = act(0, &[("a", SECOND)]);
    prompt_act.start_failure = Some(StartFailure::NeedsAdministrator);
    prompt_act.prompt_failure = Some(StartFailure::PromptDeclined);
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        prompt_act,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "You said no to the administrator prompt",
    );

    // The helper leaves it to the prompt, which also refuses to
    // start it as NeedsOwnPrompt.
    let mut act = act(0, &[("a", SECOND)]);
    act.prompt_failure = Some(StartFailure::NeedsOwnPrompt);
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act)
        .with_helper(HelperKind::NeedsOwnPrompt);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::LocalMachine)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "It needs administrator rights",
    );
}

#[test]
fn helper_lost_is_failed_and_unknown() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_helper(HelperKind::ClosedLine);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::LocalMachine)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "Unknown",
        "The administrator helper closed. Its uninstaller may still be running",
    );
}

#[test]
fn skip_reaches_the_controls_and_skips_the_app() {
    let mut act = act(0, &[]);
    act.ends = NEVER;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Alpha to be removing", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    setup.window.invoke_run_command(RunCommand::Skip, 0);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "You went on. Its uninstaller may still be running",
    );
    assert_eq!(setup.pc.end_calls(), 0);
}

#[test]
fn end_reaches_the_controls_and_ends_the_app() {
    let mut act = act(0, &[]);
    act.ends = NEVER;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Alpha to be removing", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    setup.window.invoke_run_command(RunCommand::End, 0);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "Ended",
        "You ended its uninstaller. The app may be partly removed",
    );
    assert_eq!(setup.pc.end_calls(), 1);
}

#[test]
fn stop_leaves_everything_not_started() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let window = window();
    let engine = ScanEngine::new(
        scan_inputs(
            vec![
                registry_app("a", "Alpha", RegistryHive::CurrentUser),
                registry_app("b", "Beta", RegistryHive::CurrentUser),
            ],
            Vec::new(),
            Vec::new(),
        ),
        quick_limits(),
    );
    let real = RealApps::with_engine_and_dialog_and_factories(
        &window,
        engine,
        export::default_dialog(),
        Some(review_factory(Arc::clone(&pc))),
        Some(delayed_run_factory(
            Arc::clone(&pc),
            Duration::from_millis(200),
        )),
        Some(temp_log_path()),
    );
    crate::real_apps::wire(&window, real.clone());
    let review = real.review().expect("a factory was supplied");
    let setup = Setup {
        window,
        real,
        review,
        pc,
        log_path: temp_log_path(),
    };
    wait_rows(&setup, 2);
    tick(&setup, "Alpha");
    tick(&setup, "Beta");
    open_review(&setup);
    setup.window.invoke_review_run_requested();
    assert!(setup.window.get_run_shown());
    setup.window.invoke_run_command(RunCommand::Stop, -1);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "Not started",
        "",
    );
    assert_row(
        &setup.window,
        "Beta",
        RunRowState::Skipped,
        "Not started",
        "",
    );
    assert!(setup.pc.started().is_empty());
}

#[test]
fn pause_waits_before_an_app_and_resume_goes_on() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let window = window();
    let engine = ScanEngine::new(
        scan_inputs(
            vec![
                registry_app("a", "Alpha", RegistryHive::CurrentUser),
                registry_app("b", "Beta", RegistryHive::CurrentUser),
            ],
            Vec::new(),
            Vec::new(),
        ),
        quick_limits(),
    );
    let real = RealApps::with_engine_and_dialog_and_factories(
        &window,
        engine,
        export::default_dialog(),
        Some(review_factory(Arc::clone(&pc))),
        Some(delayed_run_factory(
            Arc::clone(&pc),
            Duration::from_millis(200),
        )),
        Some(temp_log_path()),
    );
    crate::real_apps::wire(&window, real.clone());
    let review = real.review().expect("a factory was supplied");
    let setup = Setup {
        window,
        real,
        review,
        pc,
        log_path: temp_log_path(),
    };
    wait_rows(&setup, 2);
    tick(&setup, "Alpha");
    tick(&setup, "Beta");
    open_review(&setup);
    setup.window.invoke_review_run_requested();
    setup.window.invoke_run_command(RunCommand::Pause, -1);
    wait_run(&setup, "the run to pause", |window| {
        window.get_run_status().paused
    });
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Waiting,
        "paused before the first app"
    );
    setup.window.invoke_run_command(RunCommand::Pause, -1);
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
    assert_row(&setup.window, "Beta", RunRowState::Done, "", "");
}

#[test]
fn waiting_for_installer_shows_its_detail() {
    let pc = PcState::new()
        .with_command("a", "MsiExec.exe /X{12345678-9ABC-DEF0-1234-56789ABCDEF0}")
        .with_act("windows", act(0, &[("a", SECOND)]))
        .busy_for(Duration::from_secs(3 * 60));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "waiting for another installation", |window| {
        run_item(window, "Alpha").detail.as_str() == "Waiting for another installation to finish."
    });
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Removing
    );
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn looks_stuck_shows_its_words_and_keep_waiting_clears_it() {
    let mut act = act(0, &[("a", Duration::from_secs(90))]);
    act.idle = true;
    act.ends = Duration::from_secs(90);
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Alpha to look stuck", |window| {
        run_item(window, "Alpha").state == RunRowState::Stuck
    });
    assert_eq!(
        run_item(&setup.window, "Alpha").detail.as_str(),
        "It has been idle for a while. It may be waiting for an answer in its own window."
    );
    setup.window.invoke_run_command(RunCommand::KeepWaiting, 0);
    wait_run(&setup, "Alpha to go on", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    assert_eq!(run_item(&setup.window, "Alpha").detail.as_str(), "");
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn could_not_end_says_windows_would_not_end_it() {
    let mut act = act(0, &[]);
    act.idle = true;
    act.ends = NEVER;
    act.end_fails = true;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Alpha to look stuck", |window| {
        run_item(window, "Alpha").state == RunRowState::Stuck
    });
    setup.window.invoke_run_command(RunCommand::End, 0);
    wait_run(&setup, "could not end", |window| {
        run_item(window, "Alpha").detail.as_str() == "Windows would not end it."
    });
    setup.window.invoke_run_command(RunCommand::Skip, 0);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "You went on. Its uninstaller may still be running",
    );
}

const PLAYER: &str = "Acme.Player_1.2.3.0_x64__8wekyb3d8bbwe";

#[test]
fn store_apps_cannot_be_ended() {
    let mut act = act(0, &[(PLAYER, Duration::from_secs(10))]);
    act.ends = Duration::from_secs(10);
    let pc = PcState::new().with_package(PLAYER).with_act("store", act);
    let setup = start_setup(
        Vec::new(),
        vec![App::from_package(
            PLAYER,
            KnownOrUnknown::known("Player".to_owned()),
        )],
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Player"]);
    wait_run(&setup, "Player to be removing", |window| {
        run_item(window, "Player").state == RunRowState::Removing
    });
    let item = run_item(&setup.window, "Player");
    assert!(item.can_skip, "Store apps can be skipped");
    assert!(!item.can_end, "Store apps cannot be ended");
    wait_finished(&setup);
    assert_row(&setup.window, "Player", RunRowState::Done, "", "");
}

#[test]
fn windows_features_cannot_be_skipped() {
    // Features go through the helper, so the pretend helper
    // answers Done. The row's flags come from the reviewed app.
    let pc = PcState::new().with_helper(HelperKind::DoneLine);
    let setup = start_setup(
        Vec::new(),
        Vec::new(),
        vec![App::from_source(
            AppSource::WindowsFeature,
            "WindowsFeature_TestFeature",
            KnownOrUnknown::known("Test Feature".to_owned()),
        )],
        pc,
    );
    start_run(&setup, &["Test Feature"]);
    wait_finished(&setup);
    let item = run_item(&setup.window, "Test Feature");
    assert!(!item.can_skip, "features cannot be skipped");
    assert!(item.can_end, "features can be ended");
    assert_row(&setup.window, "Test Feature", RunRowState::Done, "", "");
}

#[test]
fn an_msi_app_cannot_be_skipped() {
    let mut act = act(0, &[("a", Duration::from_secs(10))]);
    act.ends = Duration::from_secs(10);
    let pc = PcState::new()
        .with_command("a", "MsiExec.exe /X{12345678-9ABC-DEF0-1234-56789ABCDEF0}")
        .with_act("windows", act);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Alpha to be removing", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    let item = run_item(&setup.window, "Alpha");
    assert!(!item.can_skip, "MSI apps cannot be skipped");
    assert!(item.can_end);
    wait_finished(&setup);
}

#[test]
fn steam_that_never_finishes_is_skipped_as_unknown() {
    let pc = PcState::new()
        .with_command("a", r#""C:\steam\steam.exe" steam://uninstall/440"#)
        .with_act("steam", act(0, &[]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "Unknown",
        "Steam had not finished. It may still be removing it",
    );
}

#[test]
fn took_too_long_is_failed_as_unknown() {
    let mut act = act(0, &[]);
    act.ends = NEVER;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "Unknown",
        "Still running after half an hour. UpkeepMe left it running",
    );
}

#[test]
fn a_panic_stops_the_run_and_the_last_app_is_unknown() {
    let mut act = act(0, &[("a", SECOND)]);
    act.panic = true;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "the run to stop", |window| {
        run_item(window, "Alpha").state == RunRowState::Failed
            && window.get_run_status().title.as_str() == "Run stopped"
    });
    assert_eq!(run_item(&setup.window, "Alpha").word.as_str(), "Unknown");
    assert!(
        run_item(&setup.window, "Alpha")
            .detail
            .as_str()
            .contains("run stopped"),
        "the view says the run stopped"
    );
    assert!(!setup.review.run_active());
    assert!(
        run_items(&setup.window)
            .iter()
            .all(|item| item.state != RunRowState::Removing),
        "no row stays on Removing"
    );
}

#[test]
fn an_old_runs_event_is_dropped() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_gate(Arc::clone(&gate));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    let run = setup.review.run_controller();
    // Generation 0 is an older run: it must not change the row.
    run.deliver_event_for_test(
        &setup.window,
        0,
        0,
        Event::Finished(Outcome::Removed {
            restart_needed: false,
        }),
    );
    assert_eq!(run_item(&setup.window, "Alpha").state, RunRowState::Waiting);
    // The current run is generation 1.
    run.deliver_event_for_test(&setup.window, 1, 0, Event::Started);
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Removing
    );
    gate.open();
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn no_run_starts_when_the_run_factory_is_none() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_with(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
        None,
    );
    wait_rows(&setup, 1);
    tick(&setup, "Alpha");
    open_review(&setup);
    assert_eq!(setup.window.get_review_run_label().as_str(), RUN_LABEL);
    assert!(!setup.window.get_review_run_enabled());
    setup.window.invoke_review_run_requested();
    assert!(!setup.window.get_run_shown());
    assert!(setup.pc.started().is_empty());
}

#[test]
fn during_a_run_rescan_ticking_and_a_second_run_do_nothing() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_gate(Arc::clone(&gate));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    assert!(setup.review.run_active());
    // Wait until the first run's thread has called its factory
    // and is blocked starting the app.
    for _ in 0..4000 {
        if *setup.pc.factory_calls.lock().unwrap() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let selected = setup.window.get_selected_count();
    setup.window.invoke_rescan_requested();
    setup.window.invoke_toggle_requested(0);
    setup.window.invoke_review_run_requested();
    drain(&setup);
    assert_eq!(setup.window.get_selected_count(), selected);
    assert_eq!(
        *setup.pc.factory_calls.lock().unwrap(),
        1,
        "only the first run started"
    );
    assert!(setup.review.run_active());
    gate.open();
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn closing_twice_keeps_the_window_once_then_closes() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_gate(Arc::clone(&gate));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    assert!(setup.review.run_active());
    setup
        .window
        .window()
        .dispatch_event(WindowEvent::CloseRequested);
    assert!(
        setup.window.window().is_visible(),
        "first close keeps it open"
    );
    assert_eq!(setup.window.get_run_status().note.as_str(), CLOSE_MESSAGE);
    setup
        .window
        .window()
        .dispatch_event(WindowEvent::CloseRequested);
    assert!(!setup.window.window().is_visible(), "second close closes");
    assert_eq!(setup.pc.end_calls(), 0, "no app was asked to end");
}

fn finished_items(window: &MainWindow) -> Vec<crate::FailureItem> {
    window.get_finished_failures().iter().collect()
}

fn wait_finished_shown(setup: &Setup) {
    wait_run(setup, "Finished to show", |window| {
        window.get_finished_shown()
    });
}

fn sized_app(subkey: &str, name: &str, hive: RegistryHive, bytes: Option<u64>) -> App {
    let mut app = registry_app(subkey, name, hive);
    if let Some(bytes) = bytes {
        app.size = upkeepme_core::app::KnownOrUnknown::known(upkeepme_core::app::SizeValue {
            bytes,
            source: upkeepme_core::app::SizeSource::Registry,
        });
    }
    app
}

fn read_log_records(setup: &Setup) -> safety::LogRead {
    safety::read_log(std::path::Path::new(&setup.log_path)).expect("read the run log")
}

#[test]
fn try_with_its_own_window_shows_the_review_sheet_with_only_that_app() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(run_item(&setup.window, "Alpha").state, RunRowState::Failed);
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].can_try_window, "StillInstalled and quiet");
    assert!(!setup.window.get_run_shown());
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::TryWindow, 0);
    wait_run(&setup, "the try-window sheet", |window| {
        window.get_review_shown()
            && !window.get_review_checking()
            && window.get_uninstall_items().row_count() == 1
    });
    assert!(!setup.review.run_active(), "it never starts by itself");
    assert_eq!(setup.pc.started().len(), 1, "nothing was started yet");
    let items: Vec<crate::ReviewItem> = setup.window.get_uninstall_items().iter().collect();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name.as_str(), "Alpha");
    assert_eq!(items[0].method.as_str(), "Opens its own window");
    assert!(setup.window.get_review_run_enabled());
    // The second attempt removes the entry.
    setup.pc.with_act("a", act(0, &[("a", SECOND)]));
    setup.window.invoke_review_run_requested();
    wait_finished_shown(&setup);
    assert_eq!(run_item(&setup.window, "Alpha").state, RunRowState::Done);
    assert_eq!(setup.pc.started().len(), 2);
}

fn wait_review_reads(setup: &Setup, at_least: usize) {
    for _ in 0..4000 {
        drain(setup);
        if setup.pc.review_reads() >= at_least {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    panic!("never happened: {at_least} review reads");
}

#[test]
fn a_scan_while_review_is_open_changes_only_the_tray() {
    // Alpha is approved (2 KB); Beta is gone, so the sheet's
    // total counts Alpha only. A scan update must not rewrite
    // the sheet from the ticked selection (5 KB, Run off).
    let pc = PcState::new().with_command("a", r"C:\a\un.exe /S");
    let setup = start_setup(
        vec![
            sized_app("a", "Alpha", RegistryHive::CurrentUser, Some(2_000)),
            sized_app("b", "Beta", RegistryHive::CurrentUser, Some(3_000)),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    wait_rows(&setup, 2);
    tick(&setup, "Alpha");
    tick(&setup, "Beta");
    open_review(&setup);
    let items_before: Vec<crate::ReviewItem> = setup.window.get_uninstall_items().iter().collect();
    assert_eq!(items_before.len(), 2, "both apps are on the sheet");
    assert_eq!(setup.window.get_review_total().as_str(), "2 KB");
    assert_eq!(setup.window.get_review_uninstall_total().as_str(), "2 KB");
    assert_eq!(
        setup.window.get_review_run_label().as_str(),
        "Uninstall 1 app"
    );
    assert!(setup.window.get_review_run_enabled());
    let generation_before = setup.real.scan_generation();
    setup.window.invoke_rescan_requested();
    // The fake scan answers at once; give its updates time to
    // be delivered, then the sheet must still be the same.
    for _ in 0..200 {
        drain(&setup);
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    assert!(
        setup.real.scan_generation() > generation_before,
        "the rescan started"
    );
    assert!(setup.window.get_review_shown());
    assert_eq!(
        setup
            .window
            .get_uninstall_items()
            .iter()
            .collect::<Vec<_>>(),
        items_before,
        "the rows are unchanged by the scan"
    );
    assert_eq!(setup.window.get_review_total().as_str(), "2 KB");
    assert_eq!(setup.window.get_review_uninstall_total().as_str(), "2 KB");
    assert_eq!(
        setup.window.get_review_run_label().as_str(),
        "Uninstall 1 app"
    );
    assert!(setup.window.get_review_run_enabled());
}

#[test]
fn a_try_answer_for_an_older_check_is_dropped() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let baseline = setup.pc.review_reads();
    setup.pc.with_review_gate(Arc::clone(&gate));
    // First check: reads the approved entry, then holds.
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::TryWindow, 0);
    wait_review_reads(&setup, baseline + 1);
    // The entry goes, so the second check reads a different
    // answer and passes the gate.
    setup.pc.with_entry("a", EntryRead::Gone);
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::TryWindow, 0);
    wait_run(&setup, "the newer try check", |window| {
        window.get_review_shown()
            && !window.get_review_checking()
            && window.get_uninstall_items().row_count() == 1
    });
    let items: Vec<crate::ReviewItem> = setup.window.get_uninstall_items().iter().collect();
    assert_eq!(items.len(), 1);
    assert!(items[0].method.is_empty(), "the newer check is unapproved");
    assert_eq!(
        items[0].warning.as_str(),
        "This app is no longer on this PC."
    );
    gate.open();
    for _ in 0..200 {
        drain(&setup);
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    let items: Vec<crate::ReviewItem> = setup.window.get_uninstall_items().iter().collect();
    assert_eq!(items.len(), 1, "the older answer did not replace the sheet");
    assert!(
        items[0].method.is_empty(),
        "the older answer did not approve the app again"
    );
    assert_eq!(
        items[0].warning.as_str(),
        "This app is no longer on this PC."
    );
}

#[test]
fn a_try_answer_that_arrives_after_the_sheet_is_closed_is_dropped() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let baseline = setup.pc.review_reads();
    setup.pc.with_review_gate(Arc::clone(&gate));
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::TryWindow, 0);
    wait_review_reads(&setup, baseline + 1);
    assert!(setup.window.get_review_shown());
    assert!(setup.window.get_review_checking());
    // Closing the sheet sets review-shown off, as the Slint
    // close-requested handler does.
    setup.window.set_review_shown(false);
    gate.open();
    for _ in 0..200 {
        drain(&setup);
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    assert!(
        !setup.window.get_review_shown(),
        "the late try answer did not reopen the sheet"
    );
    assert_eq!(setup.window.get_uninstall_items().row_count(), 0);
    assert!(!setup.window.get_review_checking());
}

#[test]
fn run_button_says_nothing_here_when_a_run_factory_has_no_approved_app() {
    // No entry for Alpha, so the sheet has one unapproved app
    // and a run factory is supplied.
    let pc = PcState::new();
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    wait_rows(&setup, 1);
    tick(&setup, "Alpha");
    open_review(&setup);
    assert_eq!(setup.window.get_uninstall_items().row_count(), 1);
    assert_eq!(
        setup.window.get_review_run_label().as_str(),
        "Nothing here can be uninstalled"
    );
    assert!(!setup.window.get_review_run_enabled());
}

#[test]
fn a_run_with_no_log_file_to_name_is_said_to_be_lost_on_finished() {
    let pc = one_app_pc("a", r"C:\a\un.exe /S", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    // No file can be named for the log: every record is lost.
    setup.review.run_controller().force_no_log_file();
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Done,
        "no log file does not change the app's result"
    );
    assert!(
        setup
            .window
            .get_finished_status()
            .space_note
            .contains("Some of this run could not be written to the log.")
    );
}

#[test]
fn finished_counts_only_removed_and_lists_every_other_app_with_its_words() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_command("c", r"C:\c\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND), ("b", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]))
        .with_act("c", act(5, &[]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
            registry_app("c", "Gamma", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta", "Gamma"]);
    wait_finished_shown(&setup);
    let status = setup.window.get_finished_status();
    assert_eq!(status.summary.as_str(), "Removed 2 apps");
    assert!(status.space_note.contains("2 sizes were unknown"));
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1, "only Gamma was not removed");
    assert_eq!(failures[0].name.as_str(), "Gamma");
    assert_eq!(
        failures[0].detail.as_str(),
        "Its uninstaller ended with error 5."
    );
    assert!(
        failures[0].can_try_window,
        "Failed, quiet, not Store/Feature/Steam"
    );
    assert_eq!(setup.window.get_finished_leftovers().row_count(), 0);
}

#[test]
fn finished_says_about_freed_from_known_sizes_and_counts_unknown() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let setup = start_setup(
        vec![
            sized_app("a", "Alpha", RegistryHive::CurrentUser, Some(2_000)),
            sized_app("b", "Beta", RegistryHive::CurrentUser, None),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta"]);
    wait_finished_shown(&setup);
    let status = setup.window.get_finished_status();
    assert_eq!(
        status.summary.as_str(),
        "Removed 2 apps and about 2 KB freed"
    );
    assert!(status.space_note.contains("1 size was unknown"));
    assert!(
        status
            .footer_note
            .contains("Looking for leftovers arrives in the next phase.")
    );
    assert_eq!(
        status.leftovers_note.as_str(),
        "Looking for leftovers arrives in the next phase."
    );
    assert_eq!(status.remove_label.as_str(), "");
    assert_eq!(setup.window.get_finished_leftovers().row_count(), 0);
}

#[test]
fn finished_says_you_stopped_the_run_and_lists_not_started_apps() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let factory = delayed_run_factory(Arc::clone(&pc), Duration::from_millis(200));
    let setup = start_with(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
        Some(factory),
    );
    let generation_before = setup.real.scan_generation();
    start_run(&setup, &["Alpha", "Beta"]);
    setup.window.invoke_run_command(RunCommand::Stop, -1);
    wait_finished_shown(&setup);
    assert!(setup.pc.started().is_empty());
    let status = setup.window.get_finished_status();
    assert_eq!(status.summary.as_str(), "Nothing was removed");
    assert!(status.space_note.contains("You stopped the run."));
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 2);
    assert_eq!(
        failures[0].detail.as_str(),
        "Not started",
        "every other app is listed with its words"
    );
    assert!(
        setup.real.scan_generation() > generation_before,
        "a new scan started when the run ended"
    );
}

#[test]
fn finished_says_the_run_stopped_when_an_uninstaller_took_too_long() {
    let mut act = act(0, &[]);
    act.ends = NEVER;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let status = setup.window.get_finished_status();
    assert!(
        status
            .space_note
            .contains("The run stopped, because an uninstaller is still running.")
    );
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(
        failures[0]
            .detail
            .contains("Still running after half an hour")
    );
    assert!(!failures[0].can_try_window, "TookTooLong is not Failed");
}

#[test]
fn finished_says_the_helper_closed_when_it_was_lost() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_helper(HelperKind::ClosedLine);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::LocalMachine)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let status = setup.window.get_finished_status();
    assert!(status.space_note.contains(
        "The run stopped, because the administrator helper closed. An uninstaller may still be running."
    ));
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].detail.contains("administrator helper closed"));
    assert!(!failures[0].can_try_window, "HelperLost is not Failed");
}

#[test]
fn a_store_failure_is_not_offered_its_own_window() {
    let pc = PcState::new()
        .with_package(PLAYER)
        .with_act("store", act(5, &[]));
    let setup = start_setup(
        Vec::new(),
        vec![App::from_package(
            PLAYER,
            KnownOrUnknown::known("Player".to_owned()),
        )],
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Player"]);
    wait_finished_shown(&setup);
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(
        failures[0].detail.contains("error 5"),
        "the Store failure is still listed"
    );
    assert!(!failures[0].can_try_window, "Store apps are never offered");
}

#[test]
fn the_log_writes_one_record_for_each_finished_app() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(5, &[]));
    let setup = start_setup(
        vec![
            sized_app("a", "Alpha", RegistryHive::CurrentUser, Some(2_000)),
            sized_app("b", "Beta", RegistryHive::CurrentUser, None),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta"]);
    wait_finished_shown(&setup);
    let read = read_log_records(&setup);
    assert_eq!(read.damaged_lines, 0);
    assert_eq!(read.records.len(), 2);
    let removed = &read.records[0];
    assert_eq!(removed.action, safety::LogAction::Uninstalled);
    assert!(
        removed.path.ends_with(r"\Uninstall\a"),
        "the path field holds the app's ID: {}",
        removed.path
    );
    assert_eq!(removed.size, Some(2_000));
    assert_eq!((removed.entries_removed, removed.entries_total), (1, 1));
    assert!(removed.detail.contains("Alpha"));
    let failed = &read.records[1];
    assert_eq!(failed.action, safety::LogAction::Failed);
    assert!(
        failed.path.ends_with(r"\Uninstall\b"),
        "the path field holds the app's ID: {}",
        failed.path
    );
    assert_eq!(failed.size, None, "an unknown size stays unknown");
    assert_eq!((failed.entries_removed, failed.entries_total), (0, 1));
    assert!(failed.detail.contains("Beta"));
    assert!(
        failed
            .detail
            .contains("Its uninstaller ended with error 5.")
    );
}

#[test]
fn the_log_writes_skipped_for_apps_that_never_started() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let factory = delayed_run_factory(Arc::clone(&pc), Duration::from_millis(200));
    let setup = start_with(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
        Some(factory),
    );
    start_run(&setup, &["Alpha", "Beta"]);
    setup.window.invoke_run_command(RunCommand::Stop, -1);
    wait_finished_shown(&setup);
    let read = read_log_records(&setup);
    assert_eq!(read.records.len(), 2);
    assert!(
        read.records
            .iter()
            .all(|record| record.action == safety::LogAction::Skipped),
        "NotStarted is a skip, not a failure"
    );
    assert!(
        read.records
            .iter()
            .all(|record| (record.entries_removed, record.entries_total) == (0, 1))
    );
    assert!(read.records[0].detail.contains("Alpha"));
    assert!(read.records[0].detail.contains("Not started"));
}

#[test]
fn a_log_that_cannot_be_written_never_changes_a_result_and_is_said_on_finished() {
    let pc = one_app_pc("a", r"C:\a\un.exe /S", act(0, &[("a", SECOND)]));
    let factory = run_factory(Arc::clone(&pc));
    let setup = start_with_log(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
        Some(factory),
        unwritable_log_path(),
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Done,
        "a lost record does not change the app's result"
    );
    assert!(
        setup
            .window
            .get_finished_status()
            .space_note
            .contains("Some of this run could not be written to the log.")
    );
    assert!(
        safety::read_log(std::path::Path::new(&setup.log_path)).is_err(),
        "the log path is a directory, so nothing was written"
    );
}

#[test]
fn a_panic_shows_finished_and_scans_again() {
    let mut act = act(0, &[("a", SECOND)]);
    act.panic = true;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    let generation_before = setup.real.scan_generation();
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(
        setup.window.get_finished_status().space_note.as_str(),
        "The run stopped unexpectedly."
    );
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].detail.contains("run stopped"));
    assert!(
        setup.real.scan_generation() > generation_before,
        "the run ends with a new scan whatever the result"
    );
}

#[test]
fn only_removed_apps_have_their_ticks_cleared() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(5, &[]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    let generation_before = setup.real.scan_generation();
    start_run(&setup, &["Alpha", "Beta"]);
    assert_eq!(setup.window.get_selected_count(), 2);
    wait_finished_shown(&setup);
    assert_eq!(
        setup.window.get_selected_count(),
        1,
        "only the removed Alpha loses its tick"
    );
    assert!(
        setup.real.scan_generation() > generation_before,
        "rows are left to the new scan, not taken away by hand"
    );
    wait_run(&setup, "the new scan to list the rows", |window| {
        row_names(window).len() == 2
    });
}

#[test]
fn queue_end_text_says_why_each_kind_of_end_happened() {
    use crate::real_run::queue_end_text;
    use apps::uninstall::queue::QueueEnd;
    assert_eq!(queue_end_text(QueueEnd::Done), "");
    assert_eq!(queue_end_text(QueueEnd::Stopped), "You stopped the run.");
    assert_eq!(
        queue_end_text(QueueEnd::TookTooLong),
        "The run stopped, because an uninstaller is still running."
    );
    assert_eq!(
        queue_end_text(QueueEnd::HelperLost),
        "The run stopped, because the administrator helper closed. An uninstaller may still be running."
    );
}

#[test]
fn log_action_maps_removed_failed_and_the_rest() {
    use crate::real_run::log_action;
    assert_eq!(
        log_action(&Outcome::Removed {
            restart_needed: false
        }),
        safety::LogAction::Uninstalled
    );
    assert_eq!(
        log_action(&Outcome::RemovedWithAnother),
        safety::LogAction::Uninstalled
    );
    assert_eq!(
        log_action(&Outcome::Failed { code: 5 }),
        safety::LogAction::Failed
    );
    assert_eq!(
        log_action(&Outcome::StillInstalled),
        safety::LogAction::Failed
    );
    assert_eq!(log_action(&Outcome::Skipped), safety::LogAction::Skipped);
    assert_eq!(log_action(&Outcome::NotStarted), safety::LogAction::Skipped);
    assert_eq!(
        log_action(&Outcome::PromptDeclined),
        safety::LogAction::Skipped
    );
}

#[test]
fn this_pc_for_window_only_in_real_apps() {
    let needle = ["ThisPc::for", "_window"].concat();
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let allowed = dir.join("real_apps.rs");
    let mut checked = 0;
    for entry in walkdir(&dir) {
        checked += 1;
        if entry == allowed {
            continue;
        }
        let text = std::fs::read_to_string(&entry).expect("source file");
        assert!(
            !text.contains(&needle),
            "{} must not build a ThisPc for a window; only real_apps.rs may",
            entry.display()
        );
    }
    assert!(checked > 0);
    // The one place that may build it is `run_factory_for` in
    // real_apps.rs, reached from `RealApps::start` only when
    // Feature::Uninstall is on.
    let real = std::fs::read_to_string(&allowed).expect("real_apps");
    assert!(real.contains(&needle), "real_apps.rs builds the run PC");
    assert!(
        real.contains("fn run_factory_for"),
        "the choice is a small function"
    );
    let start = &real[real.find("pub fn start").expect("start")..];
    let start = &start[..start.find("\n    }").expect("start ends")];
    assert!(
        start.contains("with_engine_and_dialog_and_factories"),
        "start uses the two-factory constructor"
    );
    assert!(
        start.contains("run_factory_for(is_on(Feature::Uninstall"),
        "start passes a run factory only when uninstalling is on: {start}"
    );
}

fn walkdir(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    for entry in std::fs::read_dir(dir).expect("source folder") {
        let path = entry.expect("entry").path();
        if path.is_dir() {
            out.extend(walkdir(&path));
        } else if path.extension().is_some_and(|ext| ext == "rs") {
            out.push(path);
        }
    }
    out
}
