//! What the list pages share: building rows, keeping the Slint model in
//! step without losing its scroll position, ticks with Shift ranges, and
//! the wording of the scan states. Demo and real pages can both use it.

use std::collections::BTreeSet;

use slint::{Model, VecModel};

use crate::{IconName, ListEvent, ListItem, PageCommand, PageView, RowControl, RowKind, ScanView};
use crate::{basket::TrayItem, demo_state::DemoState};

/// A row with nothing in it, for `..blank(id)`.
pub fn blank(id: i32) -> ListItem {
    ListItem {
        id,
        kind: RowKind::Item,
        control: RowControl::None,
        icon: IconName::None,
        ..Default::default()
    }
}

pub fn count(number: usize, one: &str, many: &str) -> String {
    format!("{number} {}", if number == 1 { one } else { many })
}

/// Makes `model` equal to `rows`, touching only rows that differ. The
/// list keeps its place, unlike with a new model.
pub fn sync(model: &VecModel<ListItem>, rows: Vec<ListItem>) {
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

/// Ticked ids. A Shift range starts at the anchor and is worked out again
/// from the earlier ticks at each step, so it can shrink as well as grow.
#[derive(Default)]
pub struct Picks {
    ticked: BTreeSet<i32>,
    anchor: Option<i32>,
    before_range: Option<BTreeSet<i32>>,
}

impl Picks {
    pub fn has(&self, id: i32) -> bool {
        self.ticked.contains(&id)
    }

    pub fn ids(&self) -> impl Iterator<Item = i32> + '_ {
        self.ticked.iter().copied()
    }

    pub fn count(&self) -> usize {
        self.ticked.len()
    }

    pub fn moved_to(&mut self, id: i32) {
        self.anchor = Some(id);
        self.before_range = None;
    }

    pub fn set(&mut self, id: i32, on: bool) {
        self.before_range = None;
        if on {
            self.ticked.insert(id);
        } else {
            self.ticked.remove(&id);
        }
    }

    pub fn toggle(&mut self, id: i32) {
        self.set(id, !self.has(id));
    }

    pub fn clear(&mut self) {
        self.before_range = None;
        self.ticked.clear();
    }

    /// Ticks from the anchor to `to`. `order` is what the list shows, as
    /// ids with whether each can be ticked.
    pub fn range(&mut self, to: i32, order: &[(i32, bool)]) {
        let place = |id: i32| order.iter().position(|(other, _)| *other == id);
        let Some(end) = place(to) else { return };
        let start = self.anchor.and_then(place).unwrap_or(end);
        self.anchor = Some(order[start].0);
        let before = self
            .before_range
            .get_or_insert_with(|| self.ticked.clone())
            .clone();
        self.ticked = before;
        for (id, tickable) in &order[start.min(end)..=start.max(end)] {
            if *tickable {
                self.ticked.insert(*id);
            }
        }
    }
}

/// -1 for some, 0 for none, 1 for all, as the tick box takes it.
pub fn partial(ticked: usize, of: usize) -> i32 {
    if ticked == 0 {
        0
    } else if ticked == of {
        1
    } else {
        -1
    }
}

/// How far a pretend scan has got. Results fill in over about two
/// seconds, so the scanning state can be seen and stopped.
pub struct Scan {
    pub state: DemoState,
    step: u32,
    running: bool,
}

const SCAN_STEPS: u32 = 20;

impl Scan {
    pub fn new(state: DemoState) -> Self {
        Self {
            state,
            step: if state == DemoState::Scanning {
                SCAN_STEPS / 3
            } else {
                SCAN_STEPS
            },
            running: false,
        }
    }

    pub fn start(&mut self) {
        self.state = DemoState::Scanning;
        self.step = 0;
        self.running = true;
    }

    /// The user pressed Stop: keep what was found so far.
    pub fn stop(&mut self) {
        self.running = false;
        self.state = DemoState::Stopped;
    }

    pub fn finish(&mut self) {
        self.running = false;
        self.step = SCAN_STEPS;
        self.state = DemoState::Results;
    }

    /// Returns true when there is something new to show.
    pub fn tick(&mut self) -> bool {
        if self.running {
            self.step += 1;
            if self.step >= SCAN_STEPS {
                self.finish();
            }
        }
        self.running || self.step == SCAN_STEPS && self.state == DemoState::Scanning
    }

    pub fn is_running(&self) -> bool {
        self.running
    }

    pub fn progress(&self) -> f32 {
        self.step as f32 / SCAN_STEPS as f32
    }

    /// How many of `total` findings to show by now.
    pub fn found(&self, total: usize) -> usize {
        match self.state {
            DemoState::Empty | DemoState::Failed => 0,
            _ => total * self.step as usize / SCAN_STEPS as usize,
        }
    }
}

/// The words one page uses for its scan states.
pub struct ScanWords {
    pub looking: &'static str,
    pub empty: (&'static str, &'static str),
    pub no_match: &'static str,
    pub partial: (&'static str, &'static str),
    pub failed: (&'static str, &'static str),
    pub admin: (&'static str, &'static str),
}

pub fn scan_view(scan: &Scan, words: &ScanWords, rows: usize, searching: bool) -> ScanView {
    let view = |state, title: &str, message: &str, action: &str| ScanView {
        state,
        title: title.into(),
        message: message.into(),
        action: action.into(),
        progress: scan.progress(),
    };
    match scan.state {
        DemoState::Scanning => view(0, words.looking, "", "Stop"),
        DemoState::Empty => view(2, words.empty.0, words.empty.1, "Scan again"),
        DemoState::Failed => view(5, words.failed.0, words.failed.1, "Scan again"),
        _ if searching && rows == 0 => view(
            3,
            words.no_match,
            "Try a different search, or clear it.",
            "Clear search",
        ),
        DemoState::Partial => view(4, words.partial.0, words.partial.1, "Scan again"),
        DemoState::Stopped => view(
            4,
            "Stopped early",
            "This is what was found before you stopped.",
            "Scan again",
        ),
        DemoState::Admin => view(6, words.admin.0, words.admin.1, "Restart as administrator"),
        DemoState::Results => view(1, "", "", ""),
    }
}

/// A page made of one list. The wiring in `demo.rs` calls these and then
/// pushes whatever changed to the window.
pub trait ListPage {
    fn rows(&self) -> Vec<ListItem>;
    fn view(&self, rows: &[ListItem]) -> PageView;
    fn list_event(&mut self, event: ListEvent, id: i32);
    fn command(&mut self, command: PageCommand);
    /// One step of a timer. True when the page has to be drawn again.
    fn tick(&mut self) -> bool;
    fn search(&self) -> &str;
    fn set_search(&mut self, text: String);
    fn set_tab(&mut self, _tab: i32) {}
    fn focused(&self) -> Option<i32>;
    fn set_focused(&mut self, id: i32);
    /// What this page has put in the tray.
    fn tray_items(&self) -> Vec<TrayItem> {
        Vec::new()
    }
    fn untick(&mut self, _id: i32) {}
    fn clear_ticks(&mut self) {}
    /// Called for each tray item a run has dealt with.
    fn removed(&mut self, _id: i32) {}
}

pub fn matches(query: &str, texts: &[&str]) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || texts
            .iter()
            .any(|text| text.to_lowercase().contains(&query))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_can_shrink_and_keeps_earlier_ticks() {
        let order: Vec<(i32, bool)> = (0..8).map(|id| (id, id != 4)).collect();
        let mut picks = Picks::default();
        picks.toggle(0);
        picks.moved_to(2);
        picks.range(5, &order);
        assert_eq!(picks.ids().collect::<Vec<_>>(), [0, 2, 3, 5]);
        picks.range(3, &order);
        assert_eq!(picks.ids().collect::<Vec<_>>(), [0, 2, 3]);
    }

    #[test]
    fn sync_changes_only_what_differs() {
        let model = VecModel::from(vec![blank(1), blank(2), blank(3)]);
        sync(&model, vec![blank(1), blank(9)]);
        let ids: Vec<i32> = model.iter().map(|row| row.id).collect();
        assert_eq!(ids, [1, 9]);
    }
}
