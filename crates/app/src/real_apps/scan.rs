//! Scan delivery: applying engine updates, the page refresh,
//! and the scan-state wording.

#[cfg(test)]
use std::collections::VecDeque;
use std::sync::Arc;

use apps::engine::{ScanOutcome, ScanUpdate, SourceState, UpdateSink};
use slint::{ComponentHandle, Image, Model, VecModel, invoke_from_event_loop};
use upkeepme_core::app::{App, AppSource};
use upkeepme_core::demo::format_size;

use crate::AppRecord;
use crate::MainWindow;
use crate::apps_model::Filters;
use crate::records::{entry_from_app, entry_from_cached, pixels_from, record};

use super::lock;
use super::{AppsState, RealApps};

impl super::RealApps {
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

    pub(super) fn apply(&self, window: &MainWindow, update: &ScanUpdate) {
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
    pub(super) fn refresh(&self, window: &MainWindow, touch: bool) {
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
}

/// The sink handed to the engine: hand every update to the UI
/// thread with `slint::invoke_from_event_loop`. The headless
/// testing backend has no event-loop proxy, so a delivery made
/// from the test thread falls back to running inline instead
/// of failing: the generation check, the work the rule exists
/// for, still runs. In the real app the sink runs on a worker
/// thread and the fallback never triggers.
pub(super) fn sink_for(weak: slint::Weak<MainWindow>, apps: Arc<RealApps>) -> UpdateSink {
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

// The page's scan states (`AppsPage` in `ui/apps.slint`).
pub(super) const LOOKING: i32 = 0;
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

pub(super) fn source_names(failed: &[AppSource]) -> String {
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

pub(super) fn filters(window: &MainWindow) -> Filters {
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
pub(super) fn selected_total_text(state: &AppsState) -> String {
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
