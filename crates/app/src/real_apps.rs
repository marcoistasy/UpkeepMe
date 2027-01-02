//! The real Apps page (Step 3h, part 1): `ScanEngine` updates
//! become the rows the page shows.
//!
//! The engine runs on its own thread. Its sink only hands the
//! update to the UI thread with `slint::invoke_from_event_loop`;
//! the delivery re-checks the update's generation against
//! `ScanEngine::generation`, so an update queued before a new
//! scan started is dropped there (step 3g, decision 5). The
//! headless testing backend has no event-loop proxy, so a
//! delivery made from the test thread falls back to running
//! inline instead of failing: the generation check, the work
//! the rule exists for, still runs. In the real app the sink
//! runs on a worker thread and the fallback never triggers.
//!
//! Everything the user sees is decided from the updates. A
//! live row replaces a saved row of the same ID, and the saved
//! row's tick box stays disabled until then. Search, sort,
//! filter and selection are the shared `apps_model::List`, the
//! same one the demo page uses. The visible rows live in one
//! `VecModel` installed once, updated in place, so rows,
//! sizes and icons arriving never reset the scroll position.
//!
//! Ticking works, and `real_review` checks the ticked live
//! apps. A run starts only when a run factory was supplied:
//! `RealApps::start` passes one when `Feature::Uninstall` is
//! on (on by default), so without a factory the Review
//! button stays disabled and `review_run` refuses. Tests
//! pass a run factory with a pretend PC. A
//! failed source keeps the other rows
//! and is named in plain words, a cancelled scan keeps the rows
//! found so far and says the list is incomplete, and unknown
//! sizes are left out of the totals. Export writes the visible
//! live rows through `safety`, and says when it is incomplete.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use apps::engine::cache::CachedApp;
use apps::engine::{ScanEngine, ScanOutcome, ScanUpdate, SourceState};
use slint::{ComponentHandle, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel};
use upkeepme_core::app::{App, AppSource};

use crate::MainWindow;
use crate::allowed::{Feature, is_on};
use crate::apps_model::List;
use crate::export::{self, SaveDialog};
use crate::real_review::OutsideFactory;
use crate::real_run::RunFactory;

mod exporting;
mod page;
mod scan;
mod tray;
mod wire;

pub use wire::wire;

use scan::{LOOKING, sink_for};

pub struct RealApps {
    engine: Arc<ScanEngine>,
    window: slint::Weak<MainWindow>,
    dialog: Arc<dyn SaveDialog>,
    state: Mutex<AppsState>,
    /// The Review sheet (step 4g, part 1), when a factory was
    /// supplied. `None` for the test constructors that build
    /// no factory; the sheet then keeps its old behaviour.
    review: Mutex<Option<Arc<crate::real_review::RealReview>>>,
    /// Updates the sink queued when no event loop is running
    /// (headless tests). The UI thread drains them with the
    /// generation check, as the event loop would.
    pending: Mutex<VecDeque<ScanUpdate>>,
}

struct AppsState {
    /// The shared list. `entries` are live rows first, then
    /// saved rows whose source has not answered yet.
    list: List,
    /// Live rows, in the engine's order, for the record
    /// builder. A linear lookup is fine at this size. These are
    /// only the rows the current scan has merged so far.
    live: Vec<App>,
    /// The rows the previous scan showed. A row is kept, by ID,
    /// only while its own source has not settled in the new
    /// scan, so a tick, focus or open details on an app whose
    /// source has not answered yet is not lost mid-rescan.
    /// Once its source settles, or the new scan reports its
    /// outcome, a row the new scan did not find is gone and
    /// takes its tick with it.
    previous: Vec<App>,
    /// The generation `live` belongs to. The first update of a
    /// new scan resets `live` and `cached`, so a new scan that
    /// merges nothing does not keep showing the old rows as if
    /// they were its own.
    live_generation: Option<u64>,
    /// Saved rows, in the engine's order.
    cached: Vec<CachedApp>,
    /// Icons that have arrived, by app ID. `slint::Image` is
    /// not `Send`, so the pixels are kept and shared with the
    /// image each row gets.
    icons: HashMap<String, SharedPixelBuffer<Rgba8Pixel>>,
    sources: Vec<(AppSource, SourceState)>,
    outcome: Option<ScanOutcome>,
    /// Whether any update has been seen yet.
    seen: bool,
}

impl RealApps {
    /// Builds the engine that reads this PC and starts the
    /// first scan. Only ever called without `--demo`. This
    /// is the only place that supplies the real Review
    /// factory: the one that makes `ThisPc::new()`. The run
    /// factory is passed when uninstalling is on for this
    /// start (`tried` from `--try`; on by default).
    pub fn start(window: &MainWindow, tried: &[Feature]) -> Arc<Self> {
        let factory: OutsideFactory = Arc::new(|_window: isize| {
            Box::new(apps::uninstall::real::ThisPc::new()) as Box<dyn apps::uninstall::Outside>
        });
        let run_factory = run_factory_for(is_on(Feature::Uninstall, tried));
        Self::with_engine_and_dialog_and_factories(
            window,
            ScanEngine::for_this_pc(),
            export::default_dialog(),
            Some(factory),
            run_factory,
            None,
            is_on(Feature::Leftovers, tried),
        )
    }

    /// Builds the real page over an engine with fake inputs,
    /// for tests. The engine and the wiring are the same
    /// ones the app uses; only the inputs are invented.
    #[cfg(test)]
    pub fn with_engine(window: &MainWindow, engine: ScanEngine) -> Arc<Self> {
        Self::with_engine_and_dialog(window, engine, export::default_dialog())
    }

    /// Builds the real page with a dialog of the caller's
    /// choosing, for export tests. The dialog never opens a
    /// real prompt in tests.
    #[cfg(test)]
    pub fn with_engine_and_dialog(
        window: &MainWindow,
        engine: ScanEngine,
        dialog: Arc<dyn SaveDialog>,
    ) -> Arc<Self> {
        Self::with_engine_and_dialog_and_factory(window, engine, dialog, None)
    }

    /// Builds the real page with a Review factory of the
    /// caller's choosing, for Review tests. The factory is
    /// called only on the Review worker thread. No run
    /// factory, so Run stays disabled here.
    #[cfg(test)]
    pub fn with_engine_and_dialog_and_factory(
        window: &MainWindow,
        engine: ScanEngine,
        dialog: Arc<dyn SaveDialog>,
        factory: Option<OutsideFactory>,
    ) -> Arc<Self> {
        Self::with_engine_and_dialog_and_factories(
            window, engine, dialog, factory, None, None, false,
        )
    }

    /// Builds the real page with both factories, for Run
    /// tests. Each factory is called only on its own worker
    /// thread. `log_path` is where a run's operation-log
    /// records go; `None` uses the removals' file. Tests
    /// pass a fresh temporary folder.
    pub fn with_engine_and_dialog_and_factories(
        window: &MainWindow,
        engine: ScanEngine,
        dialog: Arc<dyn SaveDialog>,
        factory: Option<OutsideFactory>,
        run_factory: Option<RunFactory>,
        log_path: Option<std::path::PathBuf>,
        leftovers_on: bool,
    ) -> Arc<Self> {
        // One model, installed once, updated in place. `VecModel`
        // is not `Send`, so it lives in the window and `refresh`
        // reaches it on the UI thread, never across threads.
        window.set_apps(ModelRc::new(VecModel::default()));
        window.set_scan_state(LOOKING);
        window.set_total_count(0);
        window.set_export_enabled(false);
        let apps = Arc::new(Self {
            engine: Arc::new(engine),
            window: window.as_weak(),
            dialog,
            state: Mutex::new(AppsState {
                list: List::new(),
                live: Vec::new(),
                previous: Vec::new(),
                live_generation: None,
                cached: Vec::new(),
                icons: HashMap::new(),
                sources: Vec::new(),
                outcome: None,
                seen: false,
            }),
            review: Mutex::new(None),
            pending: Mutex::new(VecDeque::new()),
        });
        if let Some(factory) = factory {
            let review = crate::real_review::RealReview::new(
                Arc::clone(&apps),
                factory,
                run_factory,
                log_path,
                leftovers_on,
            );
            *lock(&apps.review) = Some(review);
        }
        apps.start_scan();
        apps
    }

    /// The Review sheet, when a factory was supplied.
    pub(crate) fn review(&self) -> Option<Arc<crate::real_review::RealReview>> {
        lock(&self.review).clone()
    }

    pub(crate) fn window_weak(&self) -> slint::Weak<MainWindow> {
        self.window.clone()
    }

    /// Whether a run is going. During a run, Rescan and
    /// ticking do nothing, and a second Run does nothing.
    pub fn run_active(&self) -> bool {
        self.review().is_some_and(|review| review.run_active())
    }

    /// The current scan's generation. Tests use it to prove
    /// a rescan started.
    #[cfg(test)]
    pub(crate) fn scan_generation(&self) -> u64 {
        self.engine.generation()
    }

    pub fn on_run_command(&self, window: &MainWindow, command: crate::RunCommand, row: i32) {
        if let Some(review) = self.review() {
            review.on_run_command(window, command, row);
        }
    }

    pub fn on_finished_command(
        &self,
        window: &MainWindow,
        command: crate::FinishedCommand,
        row: i32,
    ) {
        if let Some(review) = self.review() {
            review.on_finished_command(window, command, row);
        }
    }

    pub fn on_close_requested(&self, window: &MainWindow) -> slint::CloseRequestResponse {
        match self.review() {
            Some(review) => review.on_close_requested(window),
            None => slint::CloseRequestResponse::HideWindow,
        }
    }

    /// The ticked live apps, with the generation they belong
    /// to. Saved and previous-scan rows are not live, so they
    /// are never checked by the Review sheet.
    pub(crate) fn ticked_live(&self) -> (u64, Vec<App>) {
        let state = lock(&self.state);
        let selected: std::collections::HashSet<&str> = state.list.selected_ids().collect();
        let apps: Vec<App> = state
            .live
            .iter()
            .filter(|app| selected.contains(app.id.as_str()))
            .cloned()
            .collect();
        (self.engine.generation(), apps)
    }

    /// Every live row of the current scan, for the
    /// leftover search's `all` list after a run.
    pub(crate) fn all_live(&self) -> Vec<App> {
        lock(&self.state).live.clone()
    }

    /// Unticks one app by ID, refreshing the page and tray.
    pub(crate) fn untick(&self, window: &MainWindow, id: &str) {
        {
            let mut state = lock(&self.state);
            state.list.set_selected(id, false);
        }
        self.refresh(window, false);
        self.push_tray(window);
    }

    fn start_scan(self: &Arc<Self>) {
        self.engine
            .start(sink_for(self.window.clone(), Arc::clone(self)));
    }
}

/// The run factory for `RealApps::start`: one that makes a
/// `ThisPc` for the run's window when uninstalling is on,
/// and `None` when it is off. Building the factory starts
/// nothing; it is called only on the run's thread.
fn run_factory_for(uninstall_on: bool) -> Option<RunFactory> {
    if !uninstall_on {
        return None;
    }
    Some(Arc::new(|window: isize| {
        Box::new(apps::uninstall::real::ThisPc::for_window(window))
            as Box<dyn apps::uninstall::Outside>
    }))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_factory_only_when_uninstall_is_on() {
        // Neither answer starts anything: the factory is only
        // built, never called here.
        assert!(run_factory_for(true).is_some());
        assert!(run_factory_for(false).is_none());
    }
}
