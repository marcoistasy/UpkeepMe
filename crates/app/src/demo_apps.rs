//! Demo-mode controller for the Apps page (Phase 1, step 4a).
//! Owns the 1,000 invented apps and pushes the visible rows to
//! the Slint page. Demo data only: every value comes from
//! upkeepme_core::demo. Nothing here reads the registry, touches
//! files or starts processes.
//!
//! Search, sort, filter and selection live in the shared
//! `apps_model::List`, the same one the real page uses, so the
//! two cannot drift apart. This controller only translates
//! `DemoApp` rows into `Entry` rows and back.

use upkeepme_core::demo::{DemoApp, demo_apps, format_size};

use crate::AppRecord;
use crate::MainWindow;
use crate::apps_model::{Entry, Filters, List, Source, parse_date};
use crate::demo_state::DemoState;
use slint::{Model, ModelRc, VecModel};

pub struct AppsController {
    apps: Vec<DemoApp>,
    list: List,
    /// The demo state: which scan state the page opens in.
    state: DemoState,
    /// Apps a demo run has uninstalled. Their places in `apps`
    /// stay, so every other index keeps its meaning.
    gone: Vec<bool>,
    /// Base records for every app, built on first use. A record
    /// depends only on the app, so a refresh stamps the current
    /// tick onto a clone instead of reformatting every row.
    base_records: Option<Vec<AppRecord>>,
    /// The entry set must be rebuilt before the next refresh.
    /// Only the demo state, a removal and a lock change it.
    entries_dirty: bool,
}

impl AppsController {
    pub fn new(state: DemoState) -> Self {
        Self {
            state,
            gone: vec![false; 1000],
            apps: demo_apps(),
            list: List::new(),
            base_records: None,
            entries_dirty: true,
        }
    }

    pub fn apps(&self) -> &[DemoApp] {
        &self.apps
    }

    pub fn selected(&self) -> Vec<bool> {
        (0..self.apps.len())
            .map(|index| self.list.is_selected(&index.to_string()))
            .collect()
    }

    pub fn deselect(&mut self, index: usize) {
        self.list.set_selected(&index.to_string(), false);
    }

    pub fn selected_count(&self) -> usize {
        self.list.selected_count()
    }

    pub fn selected_size_bytes(&self) -> u64 {
        self.list
            .selected_ids()
            .filter_map(|id| id.parse::<usize>().ok())
            .filter_map(|index| self.apps.get(index))
            .map(|app| app.size_bytes)
            .sum()
    }

    /// Builds the shared list's entries for the current demo
    /// state, exactly as the old controller filtered them:
    /// gone apps out, Steam hidden in Partial, only the first
    /// `found()` in a pretend scan.
    fn build_entries(&self) -> Vec<Entry> {
        self.apps
            .iter()
            .enumerate()
            .take(self.found())
            .filter(|(index, app)| {
                let unread = self.state == DemoState::Partial && app.source == "Steam";
                !self.gone[*index] && !unread
            })
            .map(|(index, app)| entry(app, index))
            .collect()
    }

    fn sync_entries(&mut self) {
        if !self.entries_dirty {
            return;
        }
        self.entries_dirty = false;
        let entries = self.build_entries();
        self.list.set_rows(entries);
    }

    /// The visible apps, as indices into `apps`.
    pub fn visible(&self, window: &MainWindow) -> Vec<usize> {
        self.positions(window)
            .into_iter()
            .filter_map(|index| self.list.entry_at(index))
            .filter_map(|entry| entry.id.parse::<usize>().ok())
            .collect()
    }

    /// The visible entries, as positions in the shared list.
    /// The `List` methods take these, not app indices.
    fn positions(&self, window: &MainWindow) -> Vec<usize> {
        let query = window.get_search_text().to_string();
        self.list.visible(&query, &filters(window))
    }

    pub fn installed(&self) -> usize {
        self.apps
            .iter()
            .enumerate()
            .filter(|(index, _)| !self.gone[*index])
            .take(self.found())
            .count()
    }

    pub fn unused_folders(&self) -> usize {
        (0..self.apps.len())
            .filter(|&index| !self.gone[index] && self.apps[index].unused_folder)
            .count()
    }

    pub fn ticked(&self) -> impl Iterator<Item = (usize, &DemoApp)> {
        self.apps
            .iter()
            .enumerate()
            .filter(|(index, _)| self.list.is_selected(&index.to_string()))
    }

    /// A demo run uninstalled this app.
    pub fn removed(&mut self, index: usize) {
        self.deselect(index);
        self.gone[index] = true;
        self.entries_dirty = true;
    }

    /// Restart as administrator, which the demo only pretends to do.
    pub fn on_admin(&mut self, window: &MainWindow) {
        self.state = DemoState::Results;
        self.base_records = None;
        self.entries_dirty = true;
        self.refresh(window);
    }

    /// Lock or unlock one app from its details. A locked app cannot stay
    /// ticked.
    pub fn on_lock(&mut self, visible_index: i32, window: &MainWindow) {
        let visible = self.visible(window);
        let Some(&app_index) = visible.get(visible_index as usize) else {
            return;
        };
        self.apps[app_index].locked = !self.apps[app_index].locked;
        self.base_records = None;
        self.entries_dirty = true;
        self.sync_entries();
        if self.apps[app_index].locked {
            self.deselect(app_index);
        }
        let _ = self
            .list
            .move_cursor(visible_index as usize, &self.positions(window));
        self.refresh(window);
    }

    pub fn on_search_changed(&mut self, window: &MainWindow) {
        self.refresh(window);
    }

    pub fn on_filter_changed(&mut self, window: &MainWindow) {
        self.refresh(window);
    }

    pub fn on_sort_requested(&mut self, key: i32, window: &MainWindow) {
        self.list.sort_by(key);
        window.set_sort_key(self.list.sort_key());
        window.set_sort_direction(self.list.sort_direction());
        self.refresh(window);
    }

    /// Demo mode never opens a save dialog: export is not
    /// available here, and the note says so.
    pub fn on_export(&mut self, window: &MainWindow) {
        window.set_export_note("Export is not available in demo mode.".into());
    }

    pub fn on_rescan_requested(&mut self, window: &MainWindow) {
        // Demo mode: a rescan finds the same invented apps again.
        self.state = DemoState::Results;
        self.base_records = None;
        self.entries_dirty = true;
        self.refresh(window);
    }

    pub fn on_toggle(&mut self, visible_index: i32, window: &MainWindow) {
        let positions = self.positions(window);
        let Some(&position) = positions.get(visible_index as usize) else {
            return;
        };
        let Some(entry) = self.list.entry_at(position) else {
            return;
        };
        let id = entry.id.clone();
        let app_index: usize = id.parse().unwrap_or(usize::MAX);
        if self.apps.get(app_index).is_some_and(|app| app.locked) {
            return;
        }
        let _ = self.list.move_cursor(visible_index as usize, &positions);
        self.list.toggle(&id);
        self.refresh_ticks(window);
    }

    pub fn on_range(&mut self, to: i32, window: &MainWindow) {
        let positions = self.positions(window);
        self.list.range(to.max(0) as usize, &positions);
        self.refresh_ticks(window);
    }

    pub fn on_select_all(&mut self, window: &MainWindow) {
        let positions = self.positions(window);
        self.list.select_all(&positions);
        self.refresh_ticks(window);
    }

    pub fn on_invert(&mut self, window: &MainWindow) {
        let positions = self.positions(window);
        self.list.invert(&positions);
        self.refresh_ticks(window);
    }

    pub fn on_clear(&mut self, window: &MainWindow) {
        self.list.clear();
        self.refresh_ticks(window);
    }

    pub fn on_details_opened(&mut self, visible_index: i32, window: &MainWindow) {
        let positions = self.positions(window);
        self.list
            .open_details(visible_index.max(0) as usize, &positions);
    }

    pub fn on_details_closed(&mut self) {
        self.list.close_details();
    }

    pub fn on_cursor_moved(&mut self, visible_index: i32, window: &MainWindow) {
        let positions = self.positions(window);
        let _ = self
            .list
            .move_cursor(visible_index.max(0) as usize, &positions);
    }

    fn found(&self) -> usize {
        match self.state {
            DemoState::Empty | DemoState::Failed => 0,
            DemoState::Scanning => 13,
            _ => self.apps.len(),
        }
    }

    fn scan_state(&self, shown: usize) -> i32 {
        let state = self.state.apps_state();
        if shown == 0 && self.found() > 0 {
            3
        } else {
            state
        }
    }

    pub fn refresh(&mut self, window: &MainWindow) {
        let query = window.get_search_text().to_string();
        let filters = filters(window);
        self.sync_entries();
        let visible = self.list.visible(&query, &filters);
        let (position, id) = self.list.cursor_position(&visible);
        let base = self.base_records.get_or_insert_with(|| {
            self.apps
                .iter()
                .enumerate()
                .map(|(index, app)| {
                    let mut record = record(app, false);
                    record.id = index as i32;
                    record
                })
                .collect()
        });
        let records: Vec<AppRecord> = visible
            .iter()
            .filter_map(|&index| self.list.entry_at(index))
            .map(|entry| {
                let app_index: usize = entry.id.parse().unwrap_or(0);
                let mut record = base[app_index].clone();
                record.selected = self.list.is_selected(&entry.id);
                record
            })
            .collect();
        let details = self.list.details_position(&visible);
        if details < 0 {
            self.list.close_details();
        }
        window.set_cursor_index(position);
        window.set_cursor_id(id);
        window.set_total_count(self.installed() as i32);
        window.set_scan_state(self.scan_state(records.len()));
        window.set_apps(ModelRc::new(VecModel::from(records)));
        window.set_details_index(details);
        window.set_export_enabled(true);
        // The new list starts at the top; ask it to show the focused
        // row again.
        window.set_scroll_request(window.get_scroll_request().wrapping_add(1));
        self.refresh_summary(window, &visible);
    }

    /// Updates only the ticks, in place. The list keeps its rows and
    /// its scroll position, unlike `refresh`, which replaces it.
    fn refresh_ticks(&mut self, window: &MainWindow) {
        let rows = window.get_apps();
        for (position, mut row) in rows.iter().enumerate() {
            let selected = self.list.is_selected(&row.id.to_string());
            if row.selected != selected {
                row.selected = selected;
                rows.set_row_data(position, row);
            }
        }
        let positions = self.positions(window);
        self.refresh_summary(window, &positions);
    }

    fn refresh_summary(&self, window: &MainWindow, visible: &[usize]) {
        let count = self.selected_count();
        let summary = if count == 0 {
            String::new()
        } else {
            format!(
                "{count} selected, {}",
                format_size(self.selected_size_bytes())
            )
        };
        window.set_selected_summary(summary.into());
        window.set_selected_count(count as i32);
        window.set_select_all_state(self.list.select_all_state(visible));
        window.set_hidden_count(self.hidden_selection(visible) as i32);
    }

    fn hidden_selection(&self, visible: &[usize]) -> usize {
        let shown: Vec<&str> = visible
            .iter()
            .filter_map(|&index| self.list.entry_at(index).map(|entry| entry.id.as_str()))
            .collect();
        self.list
            .selected_ids()
            .filter(|id| !shown.contains(id))
            .count()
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

fn entry(app: &DemoApp, index: usize) -> Entry {
    Entry {
        id: index.to_string(),
        name: app.name.clone(),
        publisher: app.publisher.clone(),
        size: Some(app.size_bytes),
        installed_key: parse_date(&app.installed),
        installed: app.installed.clone(),
        source: match app.source.as_str() {
            "Store" => Source::Store,
            "Steam" => Source::Steam,
            "Scoop" => Source::Scoop,
            "Chocolatey" => Source::Chocolatey,
            "Folder" => Source::Folder,
            _ => Source::Registry,
        },
        locked: app.locked,
        tickable: !app.locked,
        quiet: app.quiet,
        system: app.system,
        unused_folder: app.unused_folder,
        hidden_by_default: false,
    }
}

fn record(app: &DemoApp, selected: bool) -> AppRecord {
    let removal = if app.locked {
        "Locked. Unlock from its details to change this."
    } else if app.source == "Steam" {
        "Handled by Steam"
    } else if app.quiet {
        "Quietly"
    } else {
        "Opens its own window"
    };
    AppRecord {
        id: 0,
        name: app.name.clone().into(),
        publisher: app.publisher.clone().into(),
        version: app.version.clone().into(),
        size: format_size(app.size_bytes).into(),
        installed: app.installed.clone().into(),
        tag: match (app.locked, app.tag.as_str()) {
            (true, _) => "Locked",
            (false, "Locked") => "",
            (false, tag) => tag,
        }
        .into(),
        source: app.source.clone().into(),
        folder: format!("C:\\Program Files\\{}", app.name).into(),
        removal: removal.into(),
        startup: if app.running {
            "Starts with Windows"
        } else {
            "Does not start with Windows"
        }
        .into(),
        locked: app.locked,
        quiet: app.quiet,
        enabled: !app.locked,
        icon_letter: app.icon_letter.clone().into(),
        icon: slint::Image::default(),
        selected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo_state::DemoState;

    #[test]
    fn format_size_matches_the_page() {
        assert_eq!(format_size(21_400_000_000), "21.4 GB");
        assert_eq!(format_size(964_000_000), "964 MB");
    }

    #[test]
    fn found_counts_the_demo_state() {
        let controller = AppsController::new(DemoState::Scanning);
        assert_eq!(controller.found(), 13);
        let controller = AppsController::new(DemoState::Empty);
        assert_eq!(controller.found(), 0);
        let controller = AppsController::new(DemoState::Results);
        assert_eq!(controller.found(), 1000);
    }
}
