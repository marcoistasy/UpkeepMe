//! The Apps list, shared by the demo and the real page.
//!
//! Search, sort, filter and selection live here, once. Demo and real
//! apps both turn into [`Entry`] rows and run through the same code, so
//! the two pages cannot drift apart. The model never touches Slint: a
//! controller feeds it the window's switches and pushes the visible
//! [`Entry`] indices back. Identity is by row ID, never by position, so
//! an update that adds, removes or re-sorts rows keeps the ticks, the
//! focused row and the open details on the same app.

use std::collections::{HashMap, HashSet};

use crate::rows::matches;

/// One row in the model's own terms, before it becomes a Slint record.
/// `id` is the stable identity a tick, cursor or details view holds:
/// the demo's index, or the real scan's app ID.
pub struct Entry {
    pub id: String,
    pub name: String,
    pub publisher: String,
    /// `Option` because a failed read is unknown, never a made-up
    /// date or size.
    pub size: Option<u64>,
    /// Year, month and day as one number. `None` is unknown, never
    /// "long ago".
    pub installed_key: Option<i32>,
    /// The displayed date, already worded ("14 Mar 2025", "Unknown").
    pub installed: String,
    pub source: Source,
    pub locked: bool,
    pub tickable: bool,
    pub quiet: bool,
    pub unused_folder: bool,
    /// A system component. The system filter shows only system
    /// apps (and, on the real page, updates).
    pub system: bool,
    /// Hidden until the system filter is on. The real page sets
    /// this for updates and system components; the demo never
    /// hides a row by default.
    pub hidden_by_default: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    Registry,
    Store,
    Steam,
    Scoop,
    Chocolatey,
    Folder,
    Feature,
}

/// The filter switches the page keeps in Slint, read once per
/// [`List::visible`] call instead of once per row.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Filters {
    pub store: bool,
    pub steam: bool,
    pub registry: bool,
    pub unregistered: bool,
    pub large: bool,
    pub small: bool,
    pub recent: bool,
    pub old: bool,
    pub unused_folders: bool,
    pub system: bool,
    pub quiet: bool,
}

pub const LARGE_BYTES: u64 = 1_000_000_000;
/// "Installed since 2024": the same cut the demo used.
pub const RECENT_KEY: i32 = 20_240_101;

pub struct List {
    entries: Vec<Entry>,
    by_id: HashMap<String, usize>,
    selected: HashSet<String>,
    sort_key: i32,
    sort_direction: i32,
    cursor: Option<String>,
    anchor: Option<String>,
    /// The app whose details are open.
    details: Option<String>,
    /// The ticks as they were before the current Shift range began.
    /// Each step of the range starts again from these, so going back
    /// unticks rows and earlier ticks are kept. `None` between ranges.
    range_base: Option<HashSet<String>>,
}

impl List {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            by_id: HashMap::new(),
            selected: HashSet::new(),
            sort_key: 0,
            sort_direction: -1,
            cursor: None,
            anchor: None,
            details: None,
            range_base: None,
        }
    }

    /// Replaces every row with `entries`. Ticks, cursor and anchor
    /// survive by ID: a tick on a row that is still there stays put,
    /// and a row that has gone takes its tick with it.
    pub fn set_rows(&mut self, entries: Vec<Entry>) {
        self.by_id = entries
            .iter()
            .enumerate()
            .map(|(index, entry)| (entry.id.clone(), index))
            .collect();
        self.entries = entries;
        self.selected.retain(|id| self.by_id.contains_key(id));
        if self
            .cursor
            .as_deref()
            .is_none_or(|id| !self.by_id.contains_key(id))
        {
            self.cursor = None;
        }
        if self
            .anchor
            .as_deref()
            .is_none_or(|id| !self.by_id.contains_key(id))
        {
            self.anchor = None;
        }
    }

    pub fn sort_key(&self) -> i32 {
        self.sort_key
    }

    pub fn sort_direction(&self) -> i32 {
        self.sort_direction
    }

    pub fn is_selected(&self, id: &str) -> bool {
        self.selected.contains(id)
    }

    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    pub fn selected_ids(&self) -> impl Iterator<Item = &str> + '_ {
        self.selected.iter().map(String::as_str)
    }

    pub fn entry(&self, id: &str) -> Option<&Entry> {
        self.by_id
            .get(id)
            .and_then(|&index| self.entries.get(index))
    }

    /// How many entries the page can show: hidden ones count only
    /// while their filter is on.
    pub fn countable(&self, system: bool) -> usize {
        self.entries
            .iter()
            .filter(|entry| system || !entry.hidden_by_default)
            .count()
    }

    pub fn entry_at(&self, index: usize) -> Option<&Entry> {
        self.entries.get(index)
    }

    /// The visible entries, as indices into `entries`. An unknown size
    /// or date sorts last in both directions, and a row hidden by default (an
    /// update or a system component) only appears when its filter is on.
    pub fn visible(&self, query: &str, filters: &Filters) -> Vec<usize> {
        let mut indices: Vec<usize> = self
            .entries
            .iter()
            .enumerate()
            .filter(|(_, entry)| self.matches(entry, query, filters))
            .map(|(index, _)| index)
            .collect();
        indices.sort_by(|&a, &b| {
            let (entry_a, entry_b) = (&self.entries[a], &self.entries[b]);
            match self.sort_key {
                1 => known_first(
                    entry_a.installed_key,
                    entry_b.installed_key,
                    self.sort_direction,
                ),
                2 => {
                    let cmp = entry_a
                        .name
                        .to_lowercase()
                        .cmp(&entry_b.name.to_lowercase());
                    if self.sort_direction >= 0 {
                        cmp
                    } else {
                        cmp.reverse()
                    }
                }
                _ => known_first(entry_a.size, entry_b.size, self.sort_direction),
            }
        });
        indices
    }

    fn matches(&self, entry: &Entry, query: &str, filters: &Filters) -> bool {
        if !matches(query, &[entry.name.as_str(), entry.publisher.as_str()]) {
            return false;
        }
        if filters.store && entry.source != Source::Store {
            return false;
        }
        if filters.steam && entry.source != Source::Steam {
            return false;
        }
        if filters.registry && entry.source != Source::Registry {
            return false;
        }
        if filters.unregistered && entry.source != Source::Folder {
            return false;
        }
        if filters.large && entry.size.is_none_or(|size| size < LARGE_BYTES) {
            return false;
        }
        if filters.small && entry.size.is_none_or(|size| size >= LARGE_BYTES) {
            return false;
        }
        if filters.recent && entry.installed_key.is_none_or(|key| key < RECENT_KEY) {
            return false;
        }
        if filters.old && entry.installed_key.is_none_or(|key| key >= RECENT_KEY) {
            return false;
        }
        if filters.unused_folders && !entry.unused_folder {
            return false;
        }
        if filters.system && !entry.system {
            return false;
        }
        if filters.quiet && !entry.quiet {
            return false;
        }
        if entry.hidden_by_default && !filters.system {
            return false;
        }
        true
    }

    pub fn sort_by(&mut self, key: i32) {
        self.range_base = None;
        if self.sort_key == key {
            self.sort_direction = -self.sort_direction;
        } else {
            self.sort_key = key;
            self.sort_direction = -1;
        }
    }

    pub fn set_selected(&mut self, id: &str, on: bool) {
        if !self.entry(id).is_some_and(|entry| entry.tickable) {
            return;
        }
        self.range_base = None;
        if on {
            self.selected.insert(id.to_owned());
        } else {
            self.selected.remove(id);
        }
    }

    pub fn toggle(&mut self, id: &str) {
        let on = !self.is_selected(id);
        self.set_selected(id, on);
    }

    pub fn clear(&mut self) {
        self.range_base = None;
        self.selected.clear();
    }

    pub fn select_all(&mut self, visible: &[usize]) {
        self.range_base = None;
        for &index in visible {
            if let Some(entry) = self.entries.get(index)
                && entry.tickable
            {
                self.selected.insert(entry.id.clone());
            }
        }
    }

    /// The header tick box's state for `visible`: 1 when every
    /// tickable visible row is ticked, -1 when some are, 0 when
    /// none are. Rows that cannot be ticked (locked or saved)
    /// never count, and neither do ticks on rows the filter
    /// hides, so the box reaches 1 exactly when a click should
    /// deselect instead of select again. With no tickable
    /// visible row the state is 0, not a vacuous 1.
    pub fn select_all_state(&self, visible: &[usize]) -> i32 {
        let mut tickable = 0;
        let mut ticked = 0;
        for &index in visible {
            if let Some(entry) = self.entries.get(index)
                && entry.tickable
            {
                tickable += 1;
                if self.selected.contains(&entry.id) {
                    ticked += 1;
                }
            }
        }
        if tickable > 0 && ticked == tickable {
            1
        } else if ticked > 0 {
            -1
        } else {
            0
        }
    }

    pub fn invert(&mut self, visible: &[usize]) {
        self.range_base = None;
        for &index in visible {
            if let Some(entry) = self.entries.get(index)
                && entry.tickable
            {
                if self.selected.contains(&entry.id) {
                    self.selected.remove(&entry.id);
                } else {
                    self.selected.insert(entry.id.clone());
                }
            }
        }
    }

    /// Ticks from the anchor to `to`, on top of what was ticked before
    /// the range began. `visible` is the current visible list, as entry
    /// indices; a range cannot start from a row the filter hides.
    pub fn range(&mut self, to: usize, visible: &[usize]) {
        let Some(target) = visible.get(to) else {
            return;
        };
        let end = to.min(visible.len() - 1);
        let start = self
            .anchor
            .as_ref()
            .and_then(|id| {
                visible
                    .iter()
                    .position(|&index| self.entries[index].id == *id)
            })
            .unwrap_or(end);
        self.anchor = Some(self.entries[visible[start]].id.clone());
        self.cursor = Some(self.entries[*target].id.clone());
        let base = self
            .range_base
            .get_or_insert_with(|| self.selected.clone())
            .clone();
        self.selected = base;
        for &index in &visible[start.min(end)..=start.max(end)] {
            if self.entries[index].tickable {
                self.selected.insert(self.entries[index].id.clone());
            }
        }
    }

    /// The focused row in the current visible list, by position. The
    /// focus stays on the same app after sorting or filtering: if that
    /// app is still visible, its position is found by ID; if it is
    /// hidden, the focus moves to the first row.
    pub fn cursor_position(&self, visible: &[usize]) -> (i32, i32) {
        let Some(position) =
            Self::resolve_cursor_position(self.cursor.as_deref(), visible, &self.entries)
        else {
            return (-1, -1);
        };
        (position as i32, visible[position] as i32)
    }

    /// Remembers which app's details are open, by ID, so the panel
    /// follows the app and not its place in the list.
    pub fn open_details(&mut self, position: usize, visible: &[usize]) {
        self.details = visible
            .get(position)
            .map(|&index| self.entries[index].id.clone());
    }

    pub fn close_details(&mut self) {
        self.details = None;
    }

    /// Where the app with open details is now, or -1 when it is not
    /// in the visible list.
    pub fn details_position(&self, visible: &[usize]) -> i32 {
        self.details
            .as_deref()
            .and_then(|id| {
                visible
                    .iter()
                    .position(|&index| self.entries[index].id == id)
            })
            .map_or(-1, |position| position as i32)
    }

    /// Moves the focus to the visible row at `position`, and makes it
    /// the anchor for a Shift range. Returns the entry's ID, or `None`
    /// when the position is out of range.
    pub fn move_cursor(&mut self, position: usize, visible: &[usize]) -> Option<String> {
        let &index = visible.get(position)?;
        let id = self.entries[index].id.clone();
        self.cursor = Some(id.clone());
        self.anchor = Some(id.clone());
        self.range_base = None;
        Some(id)
    }

    /// The position of the focused entry in the visible list, or 0
    /// when the entry is hidden or there is no focus yet, or `None`
    /// when the list is empty.
    pub fn resolve_cursor_position(
        focused: Option<&str>,
        visible: &[usize],
        entries: &[Entry],
    ) -> Option<usize> {
        if visible.is_empty() {
            return None;
        }
        Some(
            focused
                .and_then(|id| visible.iter().position(|&index| entries[index].id == id))
                .unwrap_or(0),
        )
    }
}

/// Compares two values that may be unknown. An unknown one comes last
/// in both directions, so only two known ones are ever reversed.
fn known_first<T: Ord>(a: Option<T>, b: Option<T>, direction: i32) -> std::cmp::Ordering {
    match (a, b) {
        (Some(a), Some(b)) if direction >= 0 => a.cmp(&b),
        (Some(a), Some(b)) => b.cmp(&a),
        (Some(_), None) => std::cmp::Ordering::Less,
        (None, Some(_)) => std::cmp::Ordering::Greater,
        (None, None) => std::cmp::Ordering::Equal,
    }
}

/// "14 Mar 2025" to a year-month-day key, or `None` for anything else.
pub fn parse_date(installed: &str) -> Option<i32> {
    let mut words = installed.split(' ');
    let day: i32 = words.next()?.parse().ok()?;
    let name = words.next()?;
    let month = MONTHS.iter().position(|&month| month == name)? + 1;
    let year: i32 = words.next()?.parse().ok()?;
    Some(year * 10_000 + month as i32 * 100 + day)
}

const MONTHS: [&str; 12] = [
    "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
];

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, name: &str, size: Option<u64>, key: i32) -> Entry {
        Entry {
            id: id.to_owned(),
            name: name.to_owned(),
            publisher: "Publisher".to_owned(),
            size,
            installed_key: (key != 0).then_some(key),
            installed: "1 Jan 2025".to_owned(),
            source: Source::Registry,
            locked: false,
            tickable: true,
            quiet: true,
            system: false,
            unused_folder: false,
            hidden_by_default: false,
        }
    }

    fn list() -> List {
        let mut list = List::new();
        list.set_rows(vec![
            entry("a", "Alpha", Some(2_000_000_000), 2025_0101),
            entry("b", "Beta", None, 0),
            entry("c", "Cee", Some(100), 2024_0101),
        ]);
        list
    }

    #[test]
    fn parse_date_uses_year_month_day() {
        assert_eq!(parse_date("14 Mar 2025"), Some(2025_0314));
        assert_eq!(parse_date("2 Sep 2025"), Some(2025_0902));
        assert_eq!(parse_date("Unknown"), None);
        assert_eq!(parse_date(""), None);
    }

    #[test]
    fn cursor_position_follows_the_same_app_after_sorting() {
        let mut list = list();
        let visible = vec![0, 2, 1];
        list.cursor = Some("c".to_owned());
        assert_eq!(list.cursor_position(&visible), (1, 2));
        assert_eq!(
            List::resolve_cursor_position(Some("c"), &visible, &list.entries),
            Some(1)
        );
    }

    #[test]
    fn cursor_position_moves_to_first_row_when_app_is_hidden() {
        let list = list();
        let visible = vec![0, 2, 1];
        assert_eq!(
            List::resolve_cursor_position(Some("nope"), &visible, &list.entries),
            Some(0)
        );
        assert_eq!(
            List::resolve_cursor_position(None, &visible, &list.entries),
            Some(0)
        );
    }

    #[test]
    fn cursor_position_is_none_for_an_empty_list() {
        let list = list();
        assert_eq!(
            List::resolve_cursor_position(Some("a"), &[], &list.entries),
            None
        );
        assert_eq!(
            List::resolve_cursor_position(None, &[], &list.entries),
            None
        );
    }

    #[test]
    fn unknown_size_sorts_last_in_both_directions() {
        let mut list = list();
        let visible = list.visible("", &Filters::default());
        assert_eq!(
            visible
                .iter()
                .map(|&i| list.entries[i].id.clone())
                .collect::<Vec<_>>(),
            ["a", "c", "b"],
            "largest first, unknown last"
        );
        list.sort_by(0);
        let visible = list.visible("", &Filters::default());
        assert_eq!(
            visible
                .iter()
                .map(|&i| list.entries[i].id.clone())
                .collect::<Vec<_>>(),
            ["c", "a", "b"],
            "smallest first, unknown still last"
        );
    }

    #[test]
    fn ticks_survive_a_row_reorder_by_id() {
        let mut list = list();
        list.set_selected("b", true);
        list.set_rows(vec![
            entry("c", "Cee", Some(100), 2024_0101),
            entry("b", "Beta", None, 0),
            entry("a", "Alpha", Some(2_000_000_000), 2025_0101),
        ]);
        assert!(list.is_selected("b"));
        assert_eq!(list.selected_count(), 1);
    }

    #[test]
    fn ticks_drop_when_the_row_goes() {
        let mut list = list();
        list.set_selected("a", true);
        list.set_rows(vec![entry("b", "Beta", None, 0)]);
        assert_eq!(list.selected_count(), 0);
    }

    #[test]
    fn locked_rows_never_tick() {
        let mut locked = entry("x", "Xray", Some(1), 0);
        locked.locked = true;
        locked.tickable = false;
        let mut list = List::new();
        list.set_rows(vec![locked]);
        list.set_selected("x", true);
        assert!(!list.is_selected("x"));
        list.toggle("x");
        assert!(!list.is_selected("x"));
    }

    #[test]
    fn a_range_can_shrink_and_keeps_earlier_ticks() {
        let mut list = List::new();
        let mut entries: Vec<Entry> = (0..8)
            .map(|i| entry(&format!("{i}"), "App", Some(1), 0))
            .collect();
        entries[4].tickable = false;
        list.set_rows(entries);
        let visible: Vec<usize> = (0..8).collect();
        list.set_selected("0", true);
        list.move_cursor(2, &visible);
        list.range(5, &visible);
        assert_eq!(
            list.selected_ids().collect::<HashSet<_>>(),
            HashSet::from(["0", "2", "3", "5"])
        );
        list.range(3, &visible);
        assert_eq!(
            list.selected_ids().collect::<HashSet<_>>(),
            HashSet::from(["0", "2", "3"])
        );
    }

    #[test]
    fn hidden_by_default_rows_only_show_with_the_system_filter() {
        let mut hidden = entry("h", "Hidden", Some(1), 0);
        hidden.hidden_by_default = true;
        hidden.system = true;
        let mut list = List::new();
        list.set_rows(vec![entry("a", "Alpha", Some(1), 0), hidden]);
        let ids = |visible: Vec<usize>| {
            visible
                .iter()
                .map(|&index| list.entries[index].id.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(list.visible("", &Filters::default())), ["a"]);
        let filters = Filters {
            system: true,
            ..Default::default()
        };
        assert_eq!(ids(list.visible("", &filters)), ["h"]);
    }

    #[test]
    fn select_all_state_is_one_when_every_tickable_visible_row_is_ticked() {
        let mut locked = entry("l", "Locked", Some(1), 0);
        locked.locked = true;
        locked.tickable = false;
        let mut list = List::new();
        list.set_rows(vec![
            entry("a", "Alpha", Some(1), 0),
            entry("b", "Beta", Some(1), 0),
            locked,
        ]);
        let visible = vec![0, 1, 2];
        assert_eq!(list.select_all_state(&visible), 0);
        list.set_selected("a", true);
        assert_eq!(list.select_all_state(&visible), -1);
        // The locked row can never be ticked, so it must not keep
        // the header stuck on partial: all tickable rows ticked
        // is the fully selected state.
        list.set_selected("b", true);
        assert_eq!(list.select_all_state(&visible), 1);
    }

    #[test]
    fn select_all_state_ignores_selections_hidden_by_the_filter() {
        let mut list = list();
        list.set_selected("a", true);
        list.set_selected("b", true);
        // Only "c" is visible: the two hidden ticks must not make
        // the header look fully selected, as comparing the total
        // selected count with the visible row count would.
        assert_eq!(list.select_all_state(&[2]), 0);
        list.set_selected("c", true);
        assert_eq!(list.select_all_state(&[2]), 1);
        assert_eq!(list.select_all_state(&[0, 1, 2]), 1);
        list.set_selected("c", false);
        assert_eq!(list.select_all_state(&[0, 1, 2]), -1);
    }

    #[test]
    fn select_all_state_is_zero_when_no_visible_row_is_tickable() {
        let mut locked = entry("l", "Locked", Some(1), 0);
        locked.locked = true;
        locked.tickable = false;
        let mut list = List::new();
        list.set_rows(vec![locked]);
        assert_eq!(list.select_all_state(&[0]), 0);
        assert_eq!(list.select_all_state(&[]), 0);
    }

    #[test]
    fn sort_twice_reverses_once() {
        let mut list = list();
        list.sort_by(2);
        assert_eq!((list.sort_key(), list.sort_direction()), (2, -1));
        list.sort_by(2);
        assert_eq!((list.sort_key(), list.sort_direction()), (2, 1));
    }
}
