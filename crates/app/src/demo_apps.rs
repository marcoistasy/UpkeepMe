//! Demo-mode controller for the Apps page (Phase 1, step 4a).
//! Owns the 1,000-app model, filtering, sorting and selection, and
//! pushes the visible rows to the Slint page. Demo data only: every
//! value comes from upkeepme_core::demo. Nothing here reads the
//! registry, touches files or starts processes.

use upkeepme_core::demo::{DemoApp, demo_apps, format_size};

use crate::{AppRecord, MainWindow};
use slint::ModelRc;
use slint::VecModel;

pub struct AppsController {
    apps: Vec<DemoApp>,
    selected: Vec<bool>,
    sort_key: i32,
    sort_direction: i32,
    // The app the keyboard focus sits on, by index into `apps` (not
    // by position in the visible list, which changes with sorting
    // and filtering). -1 means the focus has never been placed.
    cursor_app: Option<usize>,
    // The anchor for Shift+arrow range selection, in visible-list
    // positions. Kept in sync with the cursor on every plain move.
    anchor: Option<usize>,
}

impl AppsController {
    pub fn new() -> Self {
        Self {
            apps: demo_apps(),
            selected: vec![false; 1000],
            sort_key: 0,
            sort_direction: -1,
            cursor_app: None,
            anchor: None,
        }
    }

    pub fn apps(&self) -> &[DemoApp] {
        &self.apps
    }

    pub fn selected(&self) -> &[bool] {
        &self.selected
    }

    pub fn deselect(&mut self, index: usize) {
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
        let mut indices: Vec<usize> = self
            .apps
            .iter()
            .enumerate()
            .filter(|(_, app)| self.matches(app, &query, window))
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

    fn matches(&self, app: &DemoApp, query: &str, window: &MainWindow) -> bool {
        if !query.is_empty()
            && !app.name.to_lowercase().starts_with(query)
            && !app.publisher.to_lowercase().starts_with(query)
        {
            return false;
        }
        if window.get_filter_store() && app.source != "Store" {
            return false;
        }
        if window.get_filter_steam() && app.source != "Steam" {
            return false;
        }
        if window.get_filter_registry() && app.source != "Registry" {
            return false;
        }
        if window.get_filter_unregistered() && app.source != "Folder" {
            return false;
        }
        if window.get_filter_large() && app.size_bytes < 1_000_000_000 {
            return false;
        }
        if window.get_filter_small() && app.size_bytes >= 1_000_000_000 {
            return false;
        }
        if window.get_filter_recent() && parse_date(&app.installed) < 20_240_101 {
            return false;
        }
        if window.get_filter_old() && parse_date(&app.installed) >= 20_240_101 {
            return false;
        }
        if window.get_filter_unused_folders() && !app.unused_folder {
            return false;
        }
        if window.get_filter_system() && !app.system {
            return false;
        }
        if window.get_filter_quiet() && !app.quiet {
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
            tag: app.tag.clone().into(),
            source: app.source.clone().into(),
            folder: format!("C:\\Program Files\\{}", app.name).into(),
            removal: removal.into(),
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
    fn cursor_position(&self, window: &MainWindow) -> (i32, i32) {
        let visible = self.visible(window);
        let Some(position) = resolve_cursor_position(self.cursor_app, &visible) else {
            return (-1, -1);
        };
        (position as i32, visible[position] as i32)
    }

    pub fn refresh(&self, window: &MainWindow) {
        let indices = self.visible(window);
        let records: Vec<AppRecord> = indices
            .iter()
            .map(|&index| {
                let mut record = Self::record(&self.apps[index], self.selected[index]);
                record.id = index as i32;
                record
            })
            .collect();
        let (position, id) = self.cursor_position(window);
        window.set_cursor_index(position);
        window.set_cursor_id(id);
        window.set_total_count(self.apps.len() as i32);
        window.set_apps(ModelRc::new(VecModel::from(records)));
        // Scroll after the model swap, and reset first so the
        // `changed scroll-cursor` handler fires even when the
        // position is unchanged in the new list.
        window.set_scroll_cursor(-1);
        window.set_scroll_cursor(position);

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
        window.set_has_hidden_selection(self.has_hidden_selection(window));
    }

    fn has_hidden_selection(&self, window: &MainWindow) -> bool {
        let visible: Vec<usize> = self.visible(window);
        self.selected
            .iter()
            .enumerate()
            .filter(|(_, s)| **s)
            .any(|(index, _)| !visible.contains(&index))
    }

    pub fn on_search_changed(&mut self, window: &MainWindow) {
        self.refresh(window);
    }

    pub fn on_filter_changed(&mut self, window: &MainWindow) {
        self.refresh(window);
    }

    pub fn on_sort_requested(&mut self, key: i32, window: &MainWindow) {
        if self.sort_key == key {
            self.sort_direction = -self.sort_direction;
        } else {
            self.sort_key = key;
            self.sort_direction = -1;
        }
        window.set_sort_direction(self.sort_direction);
        self.refresh(window);
    }

    pub fn on_rescan_requested(&mut self, window: &MainWindow) {
        // Demo mode: a rescan reloads the same deterministic data.
        window.set_scan_state(0);
        window.set_scan_message("Scanning for apps...".into());
        window.set_scan_state(1);
        window.set_scan_message(String::new().into());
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
        self.anchor = Some(visible_index as usize);
        let slot = &mut self.selected[app_index];
        *slot = !*slot;
        self.refresh(window);
    }

    pub fn on_range(&mut self, from: i32, to: i32, window: &MainWindow) {
        let visible = self.visible(window);
        let (from, to) = (from.max(0) as usize, to.max(0) as usize);
        let (low, high) = (from.min(to), from.max(to));
        if let Some(&target) = visible.get(to) {
            self.cursor_app = Some(target);
        }
        let value = if low < visible.len() {
            !self.selected[visible[low]]
        } else {
            true
        };
        for &index in &visible[low..=high.min(visible.len().saturating_sub(1))] {
            if !self.apps[index].locked {
                self.selected[index] = value;
            }
        }
        self.refresh(window);
    }

    pub fn on_select_all(&mut self, window: &MainWindow) {
        for index in self.visible(window) {
            if !self.apps[index].locked {
                self.selected[index] = true;
            }
        }
        self.refresh(window);
    }

    pub fn on_invert(&mut self, window: &MainWindow) {
        for index in self.visible(window) {
            if !self.apps[index].locked {
                self.selected[index] = !self.selected[index];
            }
        }
        self.refresh(window);
    }

    pub fn on_clear(&mut self, window: &MainWindow) {
        self.selected.fill(false);
        window.set_tray_mode(false);
        self.refresh(window);
    }

    pub fn on_cursor_moved(&mut self, visible_index: i32, window: &MainWindow) {
        // The page reports positions in the visible (filtered) list.
        let visible = self.visible(window);
        let Some(&app_index) = visible.get(visible_index as usize) else {
            return;
        };
        self.cursor_app = Some(app_index);
        self.anchor = Some(visible_index as usize);
    }

    pub fn on_details(&self, _index: i32, _window: &MainWindow) {
        // The page shows the panel from its own state; Rust has
        // nothing to compute for a demo.
    }

    pub fn on_details_closed(&self, _window: &MainWindow) {}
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
