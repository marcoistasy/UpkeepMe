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
//! `RealApps::start` passes one only when `Feature::Uninstall`
//! is on (by default or with `--try uninstall`), so without it
//! the Review button stays disabled and `review_run` refuses.
//! Only tests pass a run factory, with a pretend PC. A
//! failed source keeps the other rows
//! and is named in plain words, a cancelled scan keeps the rows
//! found so far and says the list is incomplete, and unknown
//! sizes are left out of the totals. Export writes the visible
//! live rows through `safety`, and says when it is incomplete.

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use apps::engine::cache::CachedApp;
use apps::engine::{ScanEngine, ScanOutcome, ScanUpdate, SourceState, UpdateSink};
use slint::{
    ComponentHandle, Image, Model, ModelRc, Rgba8Pixel, SharedPixelBuffer, VecModel,
    invoke_from_event_loop,
};
use upkeepme_core::app::{App, AppSource};
use upkeepme_core::demo::format_size;

use crate::AppRecord;
use crate::MainWindow;
use crate::allowed::{Feature, is_on};
use crate::apps_model::{Filters, List};
use crate::export::{self, DialogOutcome, ExportFormat, SaveDialog};
use crate::real_review::OutsideFactory;
use crate::real_run::RunFactory;
use crate::records::{entry_from_app, entry_from_cached, pixels_from, record};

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
    /// factory is passed only when uninstalling is on for
    /// this start (`tried` from `--try`).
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
    /// factory, so Run stays off.
    #[cfg(test)]
    pub fn with_engine_and_dialog_and_factory(
        window: &MainWindow,
        engine: ScanEngine,
        dialog: Arc<dyn SaveDialog>,
        factory: Option<OutsideFactory>,
    ) -> Arc<Self> {
        Self::with_engine_and_dialog_and_factories(window, engine, dialog, factory, None, None)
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

    /// Export the visible live rows. Does nothing while the
    /// scan is still running, and nothing at all when the
    /// dialog is cancelled. A failed source or a stopped
    /// scan makes the saved note say the export is
    /// incomplete.
    pub fn on_export(&self, window: &MainWindow) {
        let (apps, incomplete) = {
            let state = lock(&self.state);
            let Some(outcome) = state.outcome else {
                return;
            };
            let visible = state
                .list
                .visible(window.get_search_text().as_str(), &filters(window));
            let visible_ids: Vec<&str> = visible
                .iter()
                .filter_map(|&index| state.list.entry_at(index).map(|entry| entry.id.as_str()))
                .collect();
            let apps: Vec<App> = export::live_in_order(&state.live, &visible_ids)
                .into_iter()
                .cloned()
                .collect();
            let incomplete = if outcome == ScanOutcome::Cancelled {
                Some("The scan was stopped early, so the export is incomplete.".to_owned())
            } else {
                let failed: Vec<AppSource> = state
                    .sources
                    .iter()
                    .filter(|(_, state)| matches!(state, SourceState::Failed(_)))
                    .map(|(source, _)| *source)
                    .collect();
                if failed.is_empty() {
                    None
                } else {
                    Some(format!(
                        "Some sources did not answer ({}), so the export is incomplete.",
                        source_names(&failed)
                    ))
                }
            };
            (apps, incomplete)
        };
        match self
            .dialog
            .choose(window, ExportFormat::Csv.default_file_name())
        {
            DialogOutcome::Cancelled => {}
            DialogOutcome::Failed => {
                window.set_export_note("The save dialog could not open. Try again.".into());
            }
            DialogOutcome::Chosen { path, format } => {
                let bytes = export::render(format, &apps);
                match safety::write_export_file(&path, &bytes) {
                    Ok(()) => {
                        let count = apps.len();
                        let mut note =
                            format!("Saved {count} {}.", if count == 1 { "app" } else { "apps" });
                        if let Some(incomplete) = incomplete {
                            note.push(' ');
                            note.push_str(&incomplete);
                        }
                        window.set_export_note(note.into());
                    }
                    Err(err) => {
                        window.set_export_note(export::write_failure_note(&err).into());
                    }
                }
            }
        }
    }

    /// Starts a new scan. The engine's `start` cancels any
    /// running scan and bumps the generation, so queued
    /// updates from the old scan are dropped by the delivery
    /// check. The sink is the same one `start_scan` installs.
    pub fn rescan(self: &Arc<Self>, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        // It was about the last scan's list.
        window.set_export_note("".into());
        {
            let mut state = lock(&self.state);
            // Hold on to every row on the page, by ID, until its
            // source settles in the new scan. That includes rows
            // still held from an earlier scan, when this one
            // starts before the last had finished.
            state.previous = display_apps(&state);
            state.sources = Vec::new();
            state.outcome = None;
        }
        self.engine
            .start(sink_for(window.as_weak(), Arc::clone(self)));
        self.refresh(window, true);
    }

    /// Stops the running scan. The engine sends one last update
    /// with the rows found so far. Test-only: the page has no
    /// cancel button yet, and `Drop` cancels for the real app.
    #[cfg(test)]
    pub fn cancel(&self) {
        self.engine.cancel();
    }

    /// The UI-thread delivery, as the event loop runs it:
    /// drop any update whose generation is not the newest.
    pub fn apply_checked(&self, window: &MainWindow, update: &ScanUpdate) {
        if update.generation == self.engine.generation() {
            self.apply(window, update);
        }
    }

    /// Drains updates queued by the sink's no-event-loop
    /// fallback, applying each with the generation check. Only
    /// the headless tests call this; the real app's sink
    /// delivers through the event loop.
    #[cfg(test)]
    pub fn apply_pending(&self, window: &MainWindow) {
        let updates: VecDeque<ScanUpdate> = {
            let mut pending = lock(&self.pending);
            std::mem::take(&mut *pending)
        };
        for update in updates {
            self.apply_checked(window, &update);
        }
    }

    fn apply(&self, window: &MainWindow, update: &ScanUpdate) {
        let mut state = lock(&self.state);
        if state.live_generation != Some(update.generation) {
            // The first update of a new scan: its list starts
            // empty and grows as sources merge, whatever the
            // previous scan showed.
            state.live_generation = Some(update.generation);
            state.live = Vec::new();
            state.cached = Vec::new();
        }
        if let Some(apps) = &update.apps {
            state.live = (**apps).clone();
        }
        if let Some(cached) = &update.cached {
            state.cached = (**cached).clone();
        }
        for (id, icon) in &update.icons {
            state.icons.insert(id.clone(), pixels_from(icon));
        }
        if !update.sources.is_empty() {
            state.sources = update.sources.clone();
        }
        if update.outcome.is_some() {
            state.outcome = update.outcome;
            // The scan is finished: an app that is not in its
            // list is really gone, and takes its tick with it.
            state.previous.clear();
        }
        state.seen = true;
        // The new scan's rows first, in the engine's order,
        // then the previous scan's rows it has not replaced yet
        // (by ID), then saved rows the live list does not have
        // yet. A new row replaces the previous and saved rows
        // of the same ID.
        let display = display_apps(&state);
        let mut entries: Vec<crate::apps_model::Entry> =
            display.iter().map(entry_from_app).collect();
        for row in &state.cached {
            if !display.iter().any(|app| app.id == row.id) {
                entries.push(entry_from_cached(row));
            }
        }
        state.list.set_rows(entries);
        drop(state);
        self.refresh(window, false);
        // A ticked app may have gone, or its size arrived.
        self.push_tray(window);
    }

    /// The visible rows and the page's counters. `touch` asks
    /// the list to show the focused row again, as the demo
    /// refresh does; engine updates pass `false`, so rows
    /// arriving while scrolling never move the view.
    fn refresh(&self, window: &MainWindow, touch: bool) {
        let mut state = lock(&self.state);
        let query = window.get_search_text().to_string();
        let filters = filters(window);
        let visible = state.list.visible(&query, &filters);
        let (position, id) = state.list.cursor_position(&visible);
        let details = state.list.details_position(&visible);
        if touch && details < 0 {
            // The user's own search, filter or sort hid the
            // app. A scan may only be between two updates.
            state.list.close_details();
        }
        let display = display_apps(&state);
        let rows: Vec<AppRecord> = visible
            .iter()
            .filter_map(|&index| state.list.entry_at(index).map(|entry| (index, entry)))
            .map(|(index, entry)| {
                let live = display.iter().find(|app| app.id == entry.id);
                let cached = state.cached.iter().find(|row| row.id == entry.id);
                let icon = state.icons.get(&entry.id).cloned().map(Image::from_rgba8);
                record(
                    entry,
                    live,
                    cached,
                    icon,
                    state.list.is_selected(&entry.id),
                    index as i32,
                )
            })
            .collect();
        let count = state.list.selected_count();
        let summary = if count == 0 {
            String::new()
        } else {
            format!("{count} selected, {}", selected_total_text(&state))
        };
        let shown: Vec<&str> = visible
            .iter()
            .filter_map(|&index| state.list.entry_at(index).map(|entry| entry.id.as_str()))
            .collect();
        let hidden = state
            .list
            .selected_ids()
            .filter(|id| !shown.contains(id))
            .count();
        let (scan_state, scan_message) = scan_view(&state, visible.len());
        let total = state.list.countable(filters.system);
        let scan_finished = state.outcome.is_some();
        let select_all_state = state.list.select_all_state(&visible);
        drop(state);
        window.set_cursor_index(position);
        window.set_cursor_id(id);
        window.set_total_count(total as i32);
        window.set_selected_summary(summary.into());
        window.set_selected_count(count as i32);
        window.set_select_all_state(select_all_state);
        window.set_hidden_count(hidden as i32);
        window.set_filter_active(filters != Filters::default());
        // Export stays disabled until the scan finishes.
        window.set_export_enabled(scan_finished);
        window.set_scan_state(scan_state);
        window.set_scan_message(scan_message.into());
        push_rows(window, rows);
        window.set_details_index(details);
        if touch {
            window.set_scroll_request(window.get_scroll_request().wrapping_add(1));
        }
        window.set_apps_figure(if total == 0 {
            "".into()
        } else {
            total.to_string().into()
        });
    }

    // ---- The page's callbacks ----

    pub fn on_filter_changed(&self, window: &MainWindow) {
        self.refresh(window, true);
    }

    pub fn on_search_changed(&self, window: &MainWindow) {
        self.refresh(window, true);
    }

    pub fn on_sort_requested(&self, key: i32, window: &MainWindow) {
        {
            let mut state = lock(&self.state);
            state.list.sort_by(key);
        }
        let state = lock(&self.state);
        window.set_sort_key(state.list.sort_key());
        window.set_sort_direction(state.list.sort_direction());
        drop(state);
        self.refresh(window, true);
    }

    pub fn on_cursor_moved(&self, visible_index: i32, window: &MainWindow) {
        {
            let mut state = lock(&self.state);
            let visible = state
                .list
                .visible(window.get_search_text().as_str(), &filters(window));
            state
                .list
                .move_cursor(visible_index.max(0) as usize, &visible);
        }
        // The page sets the cursor itself in the UI flow; when
        // the callback comes directly (tests), push it now.
        self.refresh(window, false);
    }

    pub fn on_toggle(&self, visible_index: i32, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        let Some(&index) = visible.get(visible_index.max(0) as usize) else {
            return;
        };
        let id = state.list.entry_at(index).unwrap().id.clone();
        state
            .list
            .move_cursor(visible_index.max(0) as usize, &visible);
        state.list.toggle(&id);
        drop(state);
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_range(&self, to: i32, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        state.list.range(to.max(0) as usize, &visible);
        drop(state);
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_select_all(&self, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        state.list.select_all(&visible);
        drop(state);
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_invert(&self, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        state.list.invert(&visible);
        drop(state);
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_clear(&self, window: &MainWindow) {
        if self.run_active() {
            return;
        }
        {
            let mut state = lock(&self.state);
            state.list.clear();
        }
        self.refresh(window, false);
        self.push_tray(window);
    }

    pub fn on_details_opened(&self, visible_index: i32, window: &MainWindow) {
        let mut state = lock(&self.state);
        let visible = state
            .list
            .visible(window.get_search_text().as_str(), &filters(window));
        state
            .list
            .open_details(visible_index.max(0) as usize, &visible);
    }

    pub fn on_details_closed(&self) {
        lock(&self.state).list.close_details();
    }

    /// Locks are shown and respected, but cannot be changed
    /// yet, so the button says so instead of doing nothing.
    pub fn on_lock(&self, _visible_index: i32, window: &MainWindow) {
        window.set_details_note("Locking and unlocking arrive in the next phase.".into());
    }

    pub fn on_folder(&self, _visible_index: i32, window: &MainWindow) {
        window.set_details_note("Opening install folders arrives in the next phase.".into());
    }

    /// The tray counts real apps, and sets the Review
    /// button to its disabled placeholder: with no run
    /// factory the sheet keeps it disabled, and with one
    /// the sheet re-pushes its own totals and label when
    /// it is checked. The restore point stays hidden.
    pub fn push_tray(&self, window: &MainWindow) {
        let state = lock(&self.state);
        let count = state.list.selected_count();
        let size = selected_total_text(&state);
        drop(state);
        if window.get_review_shown() {
            // The Review sheet is open: a scan update may
            // change only the tray, never the sheet's rows,
            // totals or Run button.
            if count == 0 {
                window.set_tray_mode(false);
            } else {
                window.set_tray_count_text(count.to_string().into());
                window.set_tray_size_text(size.clone().into());
                window.set_tray_breakdown_text(
                    format!("{count} {}", if count == 1 { "app" } else { "apps" }).into(),
                );
                window.set_tray_mode(true);
            }
            return;
        }
        window.set_review_run_enabled(false);
        window.set_review_restore_point_shown(false);
        if count == 0 {
            window.set_tray_mode(false);
            window.set_uninstall_items(ModelRc::new(VecModel::default()));
            window.set_review_uninstall_total("".into());
            window.set_review_total("".into());
            window.set_review_run_label("".into());
        } else {
            window.set_tray_count_text(count.to_string().into());
            window.set_tray_size_text(size.clone().into());
            window.set_tray_breakdown_text(
                format!("{count} {}", if count == 1 { "app" } else { "apps" }).into(),
            );
            window.set_tray_mode(true);
            window.set_review_uninstall_total(size.clone().into());
            window.set_review_total(size.into());
            window.set_review_run_label(crate::real_review::RUN_LABEL.into());
        }
    }

    /// Used only when no Review sheet exists, so Run does
    /// nothing rather than start a run unchecked.
    pub fn review_run(&self, _window: &MainWindow) {}

    /// Clears the ticks, as the tray's Clear button does.
    pub fn clear_ticks(&self, window: &MainWindow) {
        self.on_clear(window);
    }

    /// Sets the "not ready" state for every page but Apps.
    /// Demo mode never calls this.
    pub fn mark_pages_not_ready(&self, window: &MainWindow) {
        window.set_home_view(crate::HomeView {
            headline: "Not ready yet".into(),
            detail: "This page arrives in the next phase. The Apps page works.".into(),
            score: "".into(),
            reasons: ModelRc::new(VecModel::default()),
            waiting: "".into(),
        });
        window.set_settings_ready(false);
        window.set_suggestions(ModelRc::new(VecModel::default()));
        window.set_readings(ModelRc::new(VecModel::default()));
        window.set_processes(ModelRc::new(VecModel::default()));
        window.set_page_view(crate::PageView {
            scan: crate::ScanView {
                state: 5,
                title: "Not ready yet".into(),
                message: "This page arrives in the next phase.".into(),
                action: "".into(),
                progress: 0.0,
            },
            summary: "".into(),
            note: "".into(),
            placeholder: "".into(),
            primary: "".into(),
            primary_enabled: false,
            notice: "".into(),
            notice_action: "".into(),
        });
    }
}

/// Connects the real Apps page to the window, the way
/// `demo::wire_apps` does for the demo. Ticking pushes the
/// tray; Review goes to `real_review` when a factory was
/// supplied, and otherwise opens with Run refusing.
pub fn wire(window: &MainWindow, apps: Arc<RealApps>) {
    macro_rules! on {
        ($event:ident, |$a:ident, $w:ident $(, $argument:ident)*| $body:expr) => {{
            let apps_ref = Arc::clone(&apps);
            let weak = window.as_weak();
            window.$event(move |$($argument),*| {
                if let Some($w) = weak.upgrade() {
                    let $w = &$w;
                    let $a = &*apps_ref;
                    $body;
                }
            });
        }};
    }

    // `rescan` takes the `Arc` (it has to hand one to the
    // sink), so it is wired directly, not through `on!`.
    {
        let apps_ref = Arc::clone(&apps);
        let weak = window.as_weak();
        window.on_rescan_requested(move || {
            if let Some(window) = weak.upgrade() {
                apps_ref.rescan(&window);
            }
        });
    }

    on!(on_export_requested, |a, w| a.on_export(w));
    on!(on_filter_changed, |a, w| a.on_filter_changed(w));
    on!(on_search_changed, |a, w, _text| a.on_search_changed(w));
    on!(on_sort_requested, |a, w, key| a.on_sort_requested(key, w));
    on!(on_cursor_moved, |a, w, at| {
        w.set_details_note("".into());
        a.on_cursor_moved(at, w);
    });
    on!(on_details_requested, |a, w, at| a.on_details_opened(at, w));
    on!(on_details_closed, |a, _w| a.on_details_closed());
    on!(on_admin_required, |a, w| a.on_lock(-1, w));
    on!(on_folder_requested, |a, w, at| a.on_folder(at, w));
    on!(on_toggle_requested, |a, w, at| a.on_toggle(at, w));
    on!(on_range_requested, |a, w, to| a.on_range(to, w));
    on!(on_select_all_requested, |a, w| a.on_select_all(w));
    on!(on_invert_requested, |a, w| a.on_invert(w));
    on!(on_clear_requested, |a, w| a.on_clear(w));
    on!(on_lock_requested, |a, w, at| a.on_lock(at, w));
    on!(on_review_requested, |a, w| {
        if let Some(review) = a.review() {
            if w.get_tray_mode() {
                review.open(w);
            }
        } else if w.get_tray_mode() {
            a.push_tray(w);
            w.set_review_shown(true);
            w.set_tray_list_shown(false);
        }
    });
    on!(on_review_run_requested, |a, w| {
        if let Some(review) = a.review() {
            review.run(w);
        } else {
            a.review_run(w);
        }
    });
    on!(on_tray_cleared, |a, w| a.clear_ticks(w));
    on!(on_remove_review_item, |a, w, id| {
        if let Some(review) = a.review() {
            review.remove(w, id);
        } else {
            a.push_tray(w);
        }
    });
    on!(on_run_command, |a, w, command, row| {
        a.on_run_command(w, command, row);
    });
    on!(on_finished_command, |a, w, command, row| {
        a.on_finished_command(w, command, row);
    });
    // Closing during a run is kept open once, with a warning;
    // a second close closes the app.
    {
        let apps_ref = Arc::clone(&apps);
        let weak = window.as_weak();
        window.window().on_close_requested(move || {
            if let Some(window) = weak.upgrade() {
                apps_ref.on_close_requested(&window)
            } else {
                slint::CloseRequestResponse::HideWindow
            }
        });
    }
}

/// The sink handed to the engine: hand every update to the UI
/// thread with `slint::invoke_from_event_loop`. The headless
/// testing backend has no event-loop proxy, so a delivery made
/// from the test thread falls back to running inline instead
/// of failing: the generation check, the work the rule exists
/// for, still runs. In the real app the sink runs on a worker
/// thread and the fallback never triggers.
fn sink_for(weak: slint::Weak<MainWindow>, apps: Arc<RealApps>) -> UpdateSink {
    Arc::new(move |update| {
        let update = update.clone();
        let deliver = {
            let weak = weak.clone();
            let apps = Arc::clone(&apps);
            let update = update.clone();
            move || {
                let Some(window) = weak.upgrade() else {
                    return;
                };
                apps.apply_checked(&window, &update);
            }
        };
        if invoke_from_event_loop(deliver).is_err() {
            // No event loop is running (headless tests). Queue
            // the update; `apply_pending` drains it on the UI
            // thread with the generation check.
            lock(&apps.pending).push_back(update);
        }
    })
}

impl Drop for RealApps {
    fn drop(&mut self) {
        self.engine.cancel();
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

// The page's scan states (`AppsPage` in `ui/apps.slint`).
const LOOKING: i32 = 0;
const NOTHING_FOUND: i32 = 2;
const NO_MATCH: i32 = 3;

/// The state the page shows: `(scan_state, message)`. The
/// page's built-in wording is replaced by the message when
/// one is set.
fn scan_view(state: &AppsState, shown: usize) -> (i32, String) {
    let any = !state.live.is_empty() || !state.previous.is_empty() || !state.cached.is_empty();
    if !state.seen || (!any && state.outcome.is_none()) {
        return (LOOKING, String::new());
    }
    // A stopped scan keeps the rows it found, and says the
    // list is incomplete, whether or not any row is shown.
    if state.outcome == Some(ScanOutcome::Cancelled) {
        return (
            4,
            "Stopped early. The list is incomplete: this is what was found before you stopped."
                .to_owned(),
        );
    }
    let failed: Vec<AppSource> = state
        .sources
        .iter()
        .filter(|(_, state)| matches!(state, SourceState::Failed(_)))
        .map(|(source, _)| *source)
        .collect();
    if !any && !failed.is_empty() {
        return (
            5,
            format!(
                "UpkeepMe could not read the list of apps. {} did not answer.",
                source_names(&failed)
            ),
        );
    }
    if !failed.is_empty() {
        return (
            4,
            format!(
                "Some results are missing: {} did not answer. Everything else is listed.",
                source_names(&failed)
            ),
        );
    }
    if any && shown == 0 {
        return (NO_MATCH, String::new());
    }
    if shown == 0 {
        return (
            NOTHING_FOUND,
            "No apps found. Check the scan sources in Settings, then scan again.".to_owned(),
        );
    }
    (1, String::new())
}

fn source_names(failed: &[AppSource]) -> String {
    failed
        .iter()
        .map(|source| source_name(*source))
        .collect::<Vec<_>>()
        .join(", ")
}

fn source_name(source: AppSource) -> &'static str {
    match source {
        AppSource::Registry => "the registry",
        AppSource::Store => "the Store",
        AppSource::Steam => "Steam",
        AppSource::Scoop => "Scoop",
        AppSource::Chocolatey => "Chocolatey",
        AppSource::WindowsFeature => "Windows Features",
        AppSource::Unregistered => "the folder scan",
    }
}

fn filters(window: &MainWindow) -> Filters {
    Filters {
        store: window.get_filter_store(),
        steam: window.get_filter_steam(),
        registry: window.get_filter_registry(),
        unregistered: window.get_filter_unregistered(),
        large: window.get_filter_large(),
        small: window.get_filter_small(),
        recent: window.get_filter_recent(),
        old: window.get_filter_old(),
        unused_folders: window.get_filter_unused_folders(),
        system: window.get_filter_system(),
        quiet: window.get_filter_quiet(),
    }
}

/// The new scan's rows, then the previous scan's rows whose
/// source has not settled yet. The live row of an ID wins
/// over the previous one.
fn display_apps(state: &AppsState) -> Vec<App> {
    let mut apps = state.live.clone();
    for app in &state.previous {
        if !apps.iter().any(|shown| shown.id == app.id) && source_still_waiting(state, app.source) {
            apps.push(app.clone());
        }
    }
    apps
}

/// Before the new scan's first update there is no source list
/// yet, so every previous row is kept. After that, a row is
/// kept only while its own source is still `Waiting`.
fn source_still_waiting(state: &AppsState, source: AppSource) -> bool {
    state
        .sources
        .iter()
        .find(|(name, _)| *name == source)
        .is_none_or(|(_, state)| matches!(state, SourceState::Waiting))
}

struct SelectedTotal {
    bytes: u64,
    known: usize,
    unknown: usize,
}

/// The ticked rows' sizes, by ID. An unknown size is left out
/// of the sum, never counted as zero.
fn selected_total(state: &AppsState) -> SelectedTotal {
    let mut total = SelectedTotal {
        bytes: 0,
        known: 0,
        unknown: 0,
    };
    for id in state.list.selected_ids() {
        match state.list.entry(id).and_then(|entry| entry.size) {
            Some(bytes) => {
                total.bytes += bytes;
                total.known += 1;
            }
            None => total.unknown += 1,
        }
    }
    total
}

/// The wording for the selected total, used by the summary
/// line and the tray alike. When every ticked size is
/// unknown it says so instead of a made-up "0 B"; when some
/// sizes are unknown the sum is shown and the total is said
/// to be incomplete.
fn selected_total_text(state: &AppsState) -> String {
    let total = selected_total(state);
    if total.known == 0 && total.unknown > 0 {
        "Size unknown".to_owned()
    } else if total.unknown > 0 {
        format!("{} (total incomplete)", format_size(total.bytes))
    } else {
        format_size(total.bytes)
    }
}

/// Pushes the visible rows in place, so the list keeps its
/// scroll position while rows arrive. The model lives in the
/// window and is only reached on the UI thread.
fn push_rows(window: &MainWindow, rows: Vec<AppRecord>) {
    let apps = window.get_apps();
    let Some(model) = apps.as_any().downcast_ref::<VecModel<AppRecord>>() else {
        return;
    };
    while model.row_count() > rows.len() {
        model.remove(model.row_count() - 1);
    }
    for (position, row) in rows.into_iter().enumerate() {
        match model.row_data(position) {
            Some(old) if old == row => {}
            Some(_) => model.set_row_data(position, row),
            None => model.push(row),
        }
    }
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
