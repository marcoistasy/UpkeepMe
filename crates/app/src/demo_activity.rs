//! Demo controller for the Activity page: past runs by day, and the runs
//! made in this demo session. Kept in memory; no log is written.

use std::collections::BTreeSet;

use upkeepme_core::demo::format_size;
use upkeepme_core::demo_care::{Outcome, RunRecord, RunRecordItem, demo_runs};

use crate::demo_state::DemoState;
use crate::rows::{ListPage, blank, count, matches};
use crate::{ListEvent, ListItem, PageCommand, PageView, RowKind, ScanView, Tone};

const DAYS: i32 = 10_000;
const ITEMS: i32 = 100;

pub struct ActivityPage {
    // Oldest first, so a new run never changes the ids of the others.
    runs: Vec<RunRecord>,
    open: BTreeSet<i32>,
    search: String,
    focused: Option<i32>,
    notice: String,
}

impl ActivityPage {
    pub fn new(state: DemoState) -> Self {
        let mut runs = if state == DemoState::Empty {
            Vec::new()
        } else {
            demo_runs()
        };
        runs.reverse();
        let newest = runs.len() as i32;
        Self {
            runs,
            open: BTreeSet::from([newest]),
            search: String::new(),
            focused: None,
            notice: String::new(),
        }
    }

    /// Adds a finished run at the top, opened.
    pub fn add(&mut self, run: RunRecord) {
        self.runs.push(run);
        self.open = BTreeSet::from([self.runs.len() as i32]);
        self.focused = None;
    }

    fn run_row(&self, id: i32, run: &RunRecord, open: bool) -> ListItem {
        let failed = run
            .items
            .iter()
            .filter(|item| item.outcome == Outcome::Failed)
            .count();
        ListItem {
            title: run.title.as_str().into(),
            middle: run.time.as_str().into(),
            status: if failed > 0 {
                count(failed, "failed", "failed")
            } else {
                "Finished".to_string()
            }
            .into(),
            tone: if failed > 0 { Tone::Bad } else { Tone::Good },
            size: match run.freed() {
                0 => "0 MB".to_string(),
                freed => format_size(freed),
            }
            .into(),
            openable: true,
            open,
            ..blank(id)
        }
    }

    fn item_row(id: i32, item: &RunRecordItem) -> ListItem {
        let (status, tone, action) = match item.outcome {
            Outcome::Uninstalled => ("Uninstalled", Tone::Good, ""),
            Outcome::Deleted => ("Deleted", Tone::Good, ""),
            Outcome::InRecycleBin => ("In Recycle Bin", Tone::Normal, "Open Recycle Bin"),
            Outcome::InHoldingFolder => ("In holding folder", Tone::Normal, "Show held files"),
            Outcome::BackedUp => ("Removed", Tone::Good, "Show backup"),
            Outcome::Skipped => ("Skipped", Tone::Attention, ""),
            Outcome::Failed => ("Failed", Tone::Bad, ""),
        };
        // Only space that is free now counts as freed.
        let freed = matches!(item.outcome, Outcome::Uninstalled | Outcome::Deleted);
        ListItem {
            depth: 2,
            title: item.name.as_str().into(),
            subtitle: item.detail.as_str().into(),
            status: status.into(),
            tone,
            size: match item.size {
                Some(size) if freed => format_size(size),
                _ => String::new(),
            }
            .into(),
            action: action.into(),
            ..blank(id)
        }
    }

    fn item(&self, id: i32) -> Option<&RunRecordItem> {
        let run = self.runs.get(usize::try_from(id / ITEMS - 1).ok()?)?;
        run.items.get((id % ITEMS) as usize)
    }

    /// Whether this row's button leads to the Installers tab.
    pub fn leads_to_held_files(&self, id: i32) -> bool {
        self.item(id)
            .is_some_and(|item| item.outcome == Outcome::InHoldingFolder)
    }

    fn set_open(&mut self, id: i32, want: Option<bool>) {
        if (1..=self.runs.len() as i32).contains(&id) {
            if want.unwrap_or(!self.open.contains(&id)) {
                self.open.insert(id);
            } else {
                self.open.remove(&id);
            }
        }
    }
}

impl ListPage for ActivityPage {
    fn rows(&self) -> Vec<ListItem> {
        let mut rows = Vec::new();
        let mut day = "";
        for (index, run) in self.runs.iter().enumerate().rev() {
            // Runs are numbered from 1; their items follow at 100 apart.
            let id = index as i32 + 1;
            let hits: Vec<usize> = (0..run.items.len())
                .filter(|&at| matches(&self.search, &[&run.items[at].name, &run.items[at].detail]))
                .collect();
            let searching = !self.search.trim().is_empty();
            if hits.is_empty() && !matches(&self.search, &[&run.title, &run.day]) {
                continue;
            }
            if run.day != day {
                day = &run.day;
                rows.push(ListItem {
                    kind: RowKind::Heading,
                    title: day.into(),
                    ..blank(DAYS + index as i32)
                });
            }
            let open = self.open.contains(&id) || searching && !hits.is_empty();
            rows.push(self.run_row(id, run, open));
            if open {
                rows.extend(
                    hits.into_iter()
                        .map(|at| Self::item_row(id * ITEMS + at as i32, &run.items[at])),
                );
            }
        }
        rows
    }

    fn view(&self, rows: &[ListItem]) -> PageView {
        let scan = |state, title: &str, message: &str, action: &str| ScanView {
            state,
            title: title.into(),
            message: message.into(),
            action: action.into(),
            progress: 0.0,
        };
        PageView {
            scan: if self.runs.is_empty() {
                scan(
                    2,
                    "Nothing here yet",
                    "Every run is listed here with what it removed and how much space it freed.",
                    "",
                )
            } else if rows.is_empty() {
                scan(
                    3,
                    "No runs match",
                    "Try a different search, or clear it.",
                    "Clear search",
                )
            } else {
                scan(1, "", "", "")
            },
            placeholder: "Search activity".into(),
            notice: self.notice.as_str().into(),
            ..Default::default()
        }
    }

    fn list_event(&mut self, event: ListEvent, id: i32) {
        match event {
            ListEvent::Moved => self.focused = Some(id),
            ListEvent::Clicked | ListEvent::Open | ListEvent::Toggle => self.set_open(id, None),
            ListEvent::Expand => self.set_open(id, Some(true)),
            ListEvent::Collapse => self.set_open(id, Some(false)),
            ListEvent::Action => {
                self.notice = "The demo does not open other windows".to_string();
            }
            _ => {}
        }
    }

    fn command(&mut self, command: PageCommand) {
        if command == PageCommand::ScanAction {
            self.search.clear();
        }
    }

    fn tick(&mut self) -> bool {
        false
    }

    fn search(&self) -> &str {
        &self.search
    }

    fn set_search(&mut self, text: String) {
        self.search = text;
    }

    fn focused(&self) -> Option<i32> {
        self.focused
    }

    fn set_focused(&mut self, id: i32) {
        self.focused = Some(id);
    }
}
