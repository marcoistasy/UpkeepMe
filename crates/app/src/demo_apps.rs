//! Demo-mode controller for the Apps page (Phase 1, step 4a).
//! Owns the 1,000-app model, filtering, sorting and selection, and
//! pushes the visible rows to the Slint page. Demo data only: every
//! value comes from upkeepme_core::demo. Nothing here reads the
//! registry, touches files or starts processes.

use upkeepme_core::demo::{DemoApp, demo_apps, format_size};

use crate::demo_state::DemoState;
use crate::rows::matches;
use crate::{AppRecord, MainWindow};
use slint::Model;
use slint::ModelRc;
use slint::VecModel;

/// The Filter menu switches, read once per `visible` call
/// instead of once per app.
struct Filters {
    store: bool,
    steam: bool,
    registry: bool,
    unregistered: bool,
    large: bool,
    small: bool,
    recent: bool,
    old: bool,
    unused_folders: bool,
    system: bool,
    quiet: bool,
}

pub struct AppsController {
    apps: Vec<DemoApp>,
    selected: Vec<bool>,
    sort_key: i32,
    sort_direction: i32,
    // The app the keyboard focus sits on, by index into `apps` (not
    // by position in the visible list, which changes with sorting
    // and filtering). -1 means the focus has never been placed.
    cursor_app: Option<usize>,
    // Where a Shift range starts, by index into `apps`. Every plain
    // move, tick or click sets it to that row.
    anchor: Option<usize>,
    // The ticks as they were before the current Shift range began.
    // Each step of the range starts again from these, so going back
    // unticks rows and earlier ticks are kept. `None` between ranges.
    range_base: Option<Vec<bool>>,
    // Apps a demo run has uninstalled. Their places in `apps` stay, so
    // every other index keeps its meaning.
    gone: Vec<bool>,
    // `--demo-state`: which scan state the page opens in.
    state: DemoState,
    // Base records for every app, built on first use. A record
    // depends only on the app, so a refresh stamps the current
    // tick onto a clone instead of reformatting every row.
    base_records: Option<Vec<AppRecord>>,
}

impl AppsController {
    pub fn new(state: DemoState) -> Self {
        Self {
            state,
            gone: vec![false; 1000],
            apps: demo_apps(),
            selected: vec![false; 1000],
            sort_key: 0,
            sort_direction: -1,
            cursor_app: None,
            anchor: None,
            range_base: None,
            base_records: None,
        }
    }

    pub fn apps(&self) -> &[DemoApp] {
        &self.apps
    }

    pub fn selected(&self) -> &[bool] {
        &self.selected
    }

    pub fn deselect(&mut self, index: usize) {
        self.range_base = None;
        if let Some(slot) = self.selected.get_mut(index) {
            *slot = false;
        }
    }

    pub fn selected_count(&self) -> usize {
        self.selected.iter().filter(|&&s| s).count()
    }

    pub fn selected_size_bytes(&self) -> u64 {
        self.apps
            .iter()
            .zip(self.selected.iter())
            .filter(|(_, s)| **s)
            .map(|(app, _)| app.size_bytes)
            .sum()
    }

    pub fn visible(&self, window: &MainWindow) -> Vec<usize> {
        let query = window.get_search_text().to_string().to_lowercase();
        // Read the filter switches once, not once per app.
        let filters = Filters {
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
        };
        let mut indices: Vec<usize> = self
            .apps
            .iter()
            .enumerate()
            .take(self.found())
            .filter(|(index, app)| {
                let unread = self.state == DemoState::Partial && app.source == "Steam";
                !self.gone[*index] && !unread && self.matches(app, &query, &filters)
            })
            .map(|(index, _)| index)
            .collect();
        indices.sort_by(|&a, &b| {
            let (app_a, app_b) = (&self.apps[a], &self.apps[b]);
            let cmp = match self.sort_key {
                1 => parse_date(&app_a.installed).cmp(&parse_date(&app_b.installed)),
                2 => app_a.name.to_lowercase().cmp(&app_b.name.to_lowercase()),
                _ => app_a.size_bytes.cmp(&app_b.size_bytes),
            };
            if self.sort_direction >= 0 {
                cmp
            } else {
                cmp.reverse()
            }
        });
        indices
    }

    fn matches(&self, app: &DemoApp, query: &str, filters: &Filters) -> bool {
        if !matches(query, &[&app.name, &app.publisher]) {
            return false;
        }
        if filters.store && app.source != "Store" {
            return false;
        }
        if filters.steam && app.source != "Steam" {
            return false;
        }
        if filters.registry && app.source != "Registry" {
            return false;
        }
        if filters.unregistered && app.source != "Folder" {
            return false;
        }
        if filters.large && app.size_bytes < 1_000_000_000 {
            return false;
        }
        if filters.small && app.size_bytes >= 1_000_000_000 {
            return false;
        }
        if filters.recent && parse_date(&app.installed) < 20_240_101 {
            return false;
        }
        if filters.old && parse_date(&app.installed) >= 20_240_101 {
            return false;
        }
        if filters.unused_folders && !app.unused_folder {
            return false;
        }
        if filters.system && !app.system {
            return false;
        }
        if filters.quiet && !app.quiet {
            return false;
        }
        true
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
            icon_letter: app.icon_letter.clone().into(),
            selected,
        }
    }

    // The focused row in the current visible list, by position.
    // The focus stays on the same app after sorting or filtering:
    // if that app is still visible, its position is found by app
    // identity; if it is hidden, the focus moves to the first row.
    // Slint 1.19 has no loops, so this Rust resolution is the only
    // place that rule is applied.
    fn cursor_position(&self, visible: &[usize]) -> (i32, i32) {
        let Some(position) = resolve_cursor_position(self.cursor_app, visible) else {
            return (-1, -1);
        };
        (position as i32, visible[position] as i32)
    }

    pub fn refresh(&mut self, window: &MainWindow) {
        let indices = self.visible(window);
        // The base records depend only on the app, not on the
        // search or the ticks, so build them once and stamp
        // the current tick on the visible ones. The lock
        // toggle drops the cache, as it changes an app.
        let base = self.base_records.get_or_insert_with(|| {
            self.apps
                .iter()
                .enumerate()
                .map(|(index, app)| {
                    let mut record = Self::record(app, false);
                    record.id = index as i32;
                    record
                })
                .collect()
        });
        let records: Vec<AppRecord> = indices
            .iter()
            .map(|&index| {
                let mut record = base[index].clone();
                record.selected = self.selected[index];
                record
            })
            .collect();
        let (position, id) = self.cursor_position(&indices);
        window.set_cursor_index(position);
        window.set_cursor_id(id);
        window.set_total_count(self.installed() as i32);
        window.set_scan_state(self.scan_state(indices.len()));
        window.set_apps(ModelRc::new(VecModel::from(records)));
        // The new list starts at the top; ask it to show the focused
        // row again.
        window.set_scroll_request(window.get_scroll_request().wrapping_add(1));
        self.refresh_summary(window, &indices);
    }

    /// Updates only the ticks, in place. The list keeps its rows and
    /// its scroll position, unlike `refresh`, which replaces it.
    fn refresh_ticks(&self, window: &MainWindow) {
        let rows = window.get_apps();
        for (position, mut row) in rows.iter().enumerate() {
            let selected = self.selected[row.id as usize];
            if row.selected != selected {
                row.selected = selected;
                rows.set_row_data(position, row);
            }
        }
        self.refresh_summary(window, &self.visible(window));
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
        window.set_hidden_count(self.hidden_selection(visible) as i32);
    }

    fn hidden_selection(&self, visible: &[usize]) -> usize {
        let mut shown = vec![false; self.apps.len()];
        for &index in visible {
            shown[index] = true;
        }
        self.ticked().filter(|(index, _)| !shown[*index]).count()
    }

    /// How many apps the pretend scan has found.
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

    pub fn installed(&self) -> usize {
        let found = self.gone.iter().take(self.found());
        found.filter(|gone| !**gone).count()
    }

    pub fn unused_folders(&self) -> usize {
        let left = |index: &usize| !self.gone[*index] && self.apps[*index].unused_folder;
        (0..self.apps.len()).filter(left).count()
    }

    pub fn ticked(&self) -> impl Iterator<Item = (usize, &DemoApp)> {
        self.apps
            .iter()
            .enumerate()
            .filter(|(index, _)| self.selected[*index])
    }

    /// A demo run uninstalled this app.
    pub fn removed(&mut self, index: usize) {
        self.deselect(index);
        self.gone[index] = true;
    }

    /// Restart as administrator, which the demo only pretends to do.
    pub fn on_admin(&mut self, window: &MainWindow) {
        self.state = DemoState::Results;
        self.refresh(window);
    }

    /// Lock or unlock one app from its details. A locked app cannot stay
    /// ticked.
    pub fn on_lock(&mut self, visible_index: i32, window: &MainWindow) {
        let Some(&index) = self.visible(window).get(visible_index as usize) else {
            return;
        };
        self.apps[index].locked = !self.apps[index].locked;
        self.base_records = None;
        if self.apps[index].locked {
            self.deselect(index);
        }
        self.cursor_app = Some(index);
        self.refresh(window);
    }

    pub fn on_search_changed(&mut self, window: &MainWindow) {
        self.range_base = None;
        self.refresh(window);
    }

    pub fn on_filter_changed(&mut self, window: &MainWindow) {
        self.range_base = None;
        self.refresh(window);
    }

    pub fn on_sort_requested(&mut self, key: i32, window: &MainWindow) {
        self.range_base = None;
        if self.sort_key == key {
            self.sort_direction = -self.sort_direction;
        } else {
            self.sort_key = key;
            self.sort_direction = -1;
        }
        window.set_sort_key(self.sort_key);
        window.set_sort_direction(self.sort_direction);
        self.refresh(window);
    }

    pub fn on_rescan_requested(&mut self, window: &MainWindow) {
        // Demo mode: a rescan finds the same invented apps again.
        self.state = DemoState::Results;
        self.refresh(window);
    }

    pub fn on_toggle(&mut self, visible_index: i32, window: &MainWindow) {
        // The page reports positions in the visible (filtered) list.
        let visible = self.visible(window);
        let Some(&app_index) = visible.get(visible_index as usize) else {
            return;
        };
        if self.apps[app_index].locked {
            return;
        }
        self.cursor_app = Some(app_index);
        self.anchor = Some(app_index);
        self.range_base = None;
        let slot = &mut self.selected[app_index];
        *slot = !*slot;
        self.refresh_ticks(window);
    }

    /// Ticks every row from the anchor to `to`, on top of what was
    /// ticked before the range began.
    pub fn on_range(&mut self, to: i32, window: &MainWindow) {
        let visible = self.visible(window);
        let Some(&target) = visible.get(to.max(0) as usize) else {
            return;
        };
        let to = to.max(0) as usize;
        // An anchor hidden by a filter cannot start a range.
        let from = self
            .anchor
            .and_then(|app| visible.iter().position(|&index| index == app))
            .unwrap_or(to);
        self.anchor = Some(visible[from]);
        self.cursor_app = Some(target);
        let base = self
            .range_base
            .get_or_insert_with(|| self.selected.clone())
            .clone();
        self.selected = base;
        for &index in &visible[from.min(to)..=from.max(to)] {
            if !self.apps[index].locked {
                self.selected[index] = true;
            }
        }
        self.refresh_ticks(window);
    }

    pub fn on_select_all(&mut self, window: &MainWindow) {
        self.range_base = None;
        for index in self.visible(window) {
            if !self.apps[index].locked {
                self.selected[index] = true;
            }
        }
        self.refresh_ticks(window);
    }

    pub fn on_invert(&mut self, window: &MainWindow) {
        self.range_base = None;
        for index in self.visible(window) {
            if !self.apps[index].locked {
                self.selected[index] = !self.selected[index];
            }
        }
        self.refresh_ticks(window);
    }

    pub fn on_clear(&mut self, window: &MainWindow) {
        self.range_base = None;
        self.selected.fill(false);
        self.refresh_ticks(window);
    }

    pub fn on_cursor_moved(&mut self, visible_index: i32, window: &MainWindow) {
        // The page reports positions in the visible (filtered) list.
        let visible = self.visible(window);
        let Some(&app_index) = visible.get(visible_index as usize) else {
            return;
        };
        self.cursor_app = Some(app_index);
        self.anchor = Some(app_index);
        self.range_base = None;
    }
}

/// The position of the focused app in the visible list, or 0 when
/// the app is hidden or there is no focus yet, or `None` when the
/// list is empty. Used by `AppsController::cursor_position`.
fn resolve_cursor_position(focused: Option<usize>, visible: &[usize]) -> Option<usize> {
    if visible.is_empty() {
        return None;
    }
    Some(
        focused
            .and_then(|app| visible.iter().position(|&index| index == app))
            .unwrap_or(0),
    )
}

fn parse_date(installed: &str) -> i32 {
    let Some(year) = installed
        .rsplit_once(' ')
        .and_then(|(_, y)| y.parse::<i32>().ok())
    else {
        return 0;
    };
    let Some(month) = installed
        .split(' ')
        .nth(1)
        .and_then(|m| MONTHS.iter().position(|&x| x == m).map(|p| p + 1))
    else {
        return 0;
    };
    let Some(day) = installed
        .split(' ')
        .next()
        .and_then(|d| d.parse::<i32>().ok())
    else {
        return 0;
    };
    year * 10_000 + month as i32 * 100 + day
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_date_uses_year_month_day() {
        assert_eq!(parse_date("14 Mar 2025"), 2025_0314);
        assert_eq!(parse_date("2 Sep 2025"), 2025_0902);
        assert_eq!(parse_date("Unknown"), 0);
        assert_eq!(parse_date(""), 0);
    }

    // The cursor keeps its app across sorting: after re-sorting the
    // visible list, the same app is still focused, at its new
    // position. The resolver above is the logic that
    // `cursor_position` applies.
    #[test]
    fn cursor_position_follows_the_same_app_after_sorting() {
        let sorted = vec![10, 30, 20];
        assert_eq!(resolve_cursor_position(Some(30), &sorted), Some(1));
        assert_eq!(resolve_cursor_position(Some(20), &sorted), Some(2));
        assert_eq!(resolve_cursor_position(Some(10), &sorted), Some(0));
    }

    #[test]
    fn cursor_position_moves_to_first_row_when_app_is_hidden() {
        let sorted = vec![10, 30, 20];
        assert_eq!(resolve_cursor_position(Some(99), &sorted), Some(0));
        assert_eq!(resolve_cursor_position(None, &sorted), Some(0));
    }

    #[test]
    fn cursor_position_is_none_for_an_empty_list() {
        assert_eq!(resolve_cursor_position(Some(30), &[]), None);
        assert_eq!(resolve_cursor_position(None, &[]), None);
    }

    #[test]
    fn format_size_matches_the_page() {
        assert_eq!(format_size(21_400_000_000), "21.4 GB");
        assert_eq!(format_size(964_000_000), "964 MB");
    }
}
