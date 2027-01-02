//! Starting a pretend scan and run through the real window.

use std::sync::Arc;
use std::time::Duration;

use apps::engine::{ScanEngine, ScanInputs};
use apps::types::ScanResult;
use i_slint_backend_testing::{init_no_event_loop, mock_elapsed_time};
use slint::{ComponentHandle, Model};
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};

use crate::MainWindow;
use crate::RunRowState;
use crate::export;
use crate::real_apps::RealApps;
use crate::real_review::RealReview;
use crate::real_run::RunFactory;
use crate::real_tests::{found, inputs, quick_limits, row_names, rows};

use super::fake_pc::Act;
use super::outside::{review_factory, run_factory};
use super::pretend_pc::PcState;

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

pub(crate) fn scan_inputs(registry: Vec<App>, store: Vec<App>, features: Vec<App>) -> ScanInputs {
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

pub(crate) fn window() -> MainWindow {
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

pub(crate) fn start_with(
    registry: Vec<App>,
    store: Vec<App>,
    features: Vec<App>,
    pc: Arc<PcState>,
    run: Option<RunFactory>,
) -> Setup {
    start_with_log(registry, store, features, pc, run, temp_log_path())
}

pub(crate) fn start_with_log(
    registry: Vec<App>,
    store: Vec<App>,
    features: Vec<App>,
    pc: Arc<PcState>,
    run: Option<RunFactory>,
    log_path: std::path::PathBuf,
) -> Setup {
    start_with_log_flag(registry, store, features, pc, run, log_path, false)
}

/// Like `start_with_log`, with `Feature::Leftovers` on,
/// for the step 5r search and removal tests.
pub(crate) fn start_with_leftovers(
    registry: Vec<App>,
    store: Vec<App>,
    features: Vec<App>,
    pc: Arc<PcState>,
    run: Option<RunFactory>,
    log_path: std::path::PathBuf,
) -> Setup {
    start_with_log_flag(registry, store, features, pc, run, log_path, true)
}

fn start_with_log_flag(
    registry: Vec<App>,
    store: Vec<App>,
    features: Vec<App>,
    pc: Arc<PcState>,
    run: Option<RunFactory>,
    log_path: std::path::PathBuf,
    leftovers_on: bool,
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
        leftovers_on,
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

pub(crate) fn wait_rows(setup: &Setup, count: usize) {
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

pub(crate) fn tick(setup: &Setup, name: &str) {
    let at = row_names(&setup.window)
        .iter()
        .position(|row| row == name)
        .unwrap_or_else(|| panic!("{name} is listed")) as i32;
    setup.window.invoke_toggle_requested(at);
}

pub(crate) fn open_review(setup: &Setup) {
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

pub(crate) fn run_items(window: &MainWindow) -> Vec<crate::RunItem> {
    window.get_run_items().iter().collect()
}

pub(crate) fn run_item(window: &MainWindow, name: &str) -> crate::RunItem {
    run_items(window)
        .into_iter()
        .find(|item| item.name == name)
        .unwrap_or_else(|| panic!("{name} is in the run"))
}

pub(crate) fn assert_row(
    window: &MainWindow,
    name: &str,
    state: RunRowState,
    word: &str,
    detail: &str,
) {
    let item = run_item(window, name);
    assert_eq!(item.state, state, "{name} state");
    assert_eq!(item.word.as_str(), word, "{name} word");
    assert_eq!(item.detail.as_str(), detail, "{name} detail");
}

pub(crate) fn one_app_pc(subkey: &str, command: &str, act: Act) -> Arc<PcState> {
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
