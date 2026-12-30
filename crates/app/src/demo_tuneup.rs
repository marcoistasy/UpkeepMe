//! Demo controller for the Tune-up page. Tasks are pretend: pressing Run
//! waits a moment and shows a fixed result. No command is started.

use upkeepme_core::demo_care::{DemoTask, demo_tasks};

use crate::rows::{ListPage, Picks, blank, count, partial};
use crate::{ListEvent, ListItem, PageCommand, PageView, RowControl, RowKind, ScanView, Tone};

const CHECKS: i32 = 100;
const CHANGES: i32 = 101;
/// Timer steps one pretend task takes.
const RUN_TICKS: u32 = 15;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Progress {
    Idle,
    Queued,
    Running(u32),
    Finished,
}

pub struct TuneUpPage {
    tasks: Vec<DemoTask>,
    progress: Vec<Progress>,
    picks: Picks,
    focused: Option<i32>,
}

impl TuneUpPage {
    pub fn new() -> Self {
        let tasks = demo_tasks();
        Self {
            progress: vec![Progress::Idle; tasks.len()],
            tasks,
            picks: Picks::default(),
            focused: None,
        }
    }

    fn section(&self, changes: bool) -> impl Iterator<Item = (i32, &DemoTask)> {
        self.tasks
            .iter()
            .enumerate()
            .filter(move |(_, task)| task.changes == changes)
            .map(|(index, task)| (index as i32, task))
    }

    fn heading(&self, id: i32, title: &str, detail: &str, changes: bool) -> ListItem {
        let ticked = self
            .section(changes)
            .filter(|(id, _)| self.picks.has(*id))
            .count();
        ListItem {
            kind: RowKind::Heading,
            control: RowControl::Tick,
            title: title.into(),
            subtitle: detail.into(),
            checked: partial(ticked, self.section(changes).count()),
            ..blank(id)
        }
    }

    fn row(&self, id: i32, task: &DemoTask) -> ListItem {
        let progress = self.progress[id as usize];
        let finished = progress == Progress::Finished;
        let mut subtitle = if finished {
            task.result.to_string()
        } else {
            task.does.to_string()
        };
        if task.needs_admin && !finished {
            subtitle.push_str(" Needs administrator rights.");
        }
        let (status, tone) = match progress {
            Progress::Idle => (task.last_ran, Tone::Normal),
            Progress::Queued => ("Waiting", Tone::Normal),
            Progress::Running(_) => ("Running", Tone::Attention),
            Progress::Finished => ("Just now", Tone::Good),
        };
        ListItem {
            control: RowControl::Tick,
            depth: 1,
            title: task.name.into(),
            subtitle: subtitle.into(),
            middle: if task.slow {
                format!("Slow, {}", task.takes)
            } else {
                task.takes.to_string()
            }
            .into(),
            status: status.into(),
            tone,
            checked: i32::from(self.picks.has(id)),
            action: match progress {
                Progress::Idle | Progress::Finished => "Run",
                _ => "",
            }
            .into(),
            ..blank(id)
        }
    }

    fn queue(&mut self, id: i32) {
        if let Some(progress) = self.progress.get_mut(id as usize)
            && matches!(progress, Progress::Idle | Progress::Finished)
        {
            *progress = Progress::Queued;
        }
    }

    /// A section's tick leaves the slow task alone: that one is only ever
    /// ticked by hand.
    fn toggle_section(&mut self, changes: bool) {
        let all: Vec<(i32, bool)> = self
            .section(changes)
            .map(|(id, task)| (id, task.slow))
            .collect();
        let on = !all.iter().all(|(id, slow)| *slow || self.picks.has(*id));
        for (id, slow) in all {
            if !(on && slow) {
                self.picks.set(id, on);
            }
        }
    }

    fn is_busy(&self) -> bool {
        self.progress
            .iter()
            .any(|progress| matches!(progress, Progress::Queued | Progress::Running(_)))
    }
}

impl ListPage for TuneUpPage {
    fn rows(&self) -> Vec<ListItem> {
        let mut rows = vec![self.heading(
            CHECKS,
            "Checks",
            "These only read information. They change nothing",
            false,
        )];
        rows.extend(self.section(false).map(|(id, task)| self.row(id, task)));
        rows.push(self.heading(CHANGES, "Tasks", "These change something in Windows", true));
        rows.extend(self.section(true).map(|(id, task)| self.row(id, task)));
        rows
    }

    fn view(&self, _rows: &[ListItem]) -> PageView {
        let ticked = self.picks.count();
        PageView {
            scan: ScanView {
                state: 1,
                ..Default::default()
            },
            summary: if ticked == 0 {
                "Nothing here deletes your files".to_string()
            } else {
                count(ticked, "task selected", "tasks selected")
            }
            .into(),
            primary: "Run selected".into(),
            primary_enabled: ticked > 0 && !self.is_busy(),
            ..Default::default()
        }
    }

    fn list_event(&mut self, event: ListEvent, id: i32) {
        match event {
            ListEvent::Moved => self.set_focused(id),
            ListEvent::Toggle | ListEvent::Clicked if id >= CHECKS => {
                self.toggle_section(id == CHANGES);
            }
            ListEvent::Toggle | ListEvent::Clicked => self.picks.toggle(id),
            ListEvent::Range => {
                self.focused = Some(id);
                let order: Vec<(i32, bool)> = self
                    .rows()
                    .iter()
                    .map(|row| {
                        let slow = self.tasks.get(row.id as usize).is_some_and(|t| t.slow);
                        (row.id, row.kind == RowKind::Item && !slow)
                    })
                    .collect();
                self.picks.range(id, &order);
            }
            ListEvent::All => {
                for id in 0..self.tasks.len() {
                    if !self.tasks[id].slow {
                        self.picks.set(id as i32, true);
                    }
                }
            }
            ListEvent::Action => self.queue(id),
            _ => {}
        }
    }

    fn command(&mut self, command: PageCommand) {
        if command == PageCommand::Primary {
            for id in self.picks.ids().collect::<Vec<_>>() {
                self.queue(id);
            }
            self.picks.clear();
        }
    }

    /// Tasks go one at a time, in list order.
    fn tick(&mut self) -> bool {
        let busy = self.is_busy();
        let running = self
            .progress
            .iter()
            .position(|progress| matches!(progress, Progress::Running(_)));
        if let Some(at) = running {
            self.progress[at] = match self.progress[at] {
                Progress::Running(ticks) if ticks < RUN_TICKS => Progress::Running(ticks + 1),
                _ => Progress::Finished,
            };
        } else if let Some(at) = self.progress.iter().position(|p| *p == Progress::Queued) {
            self.progress[at] = Progress::Running(0);
        }
        busy
    }

    fn search(&self) -> &str {
        ""
    }

    fn set_search(&mut self, _text: String) {}

    fn focused(&self) -> Option<i32> {
        self.focused
    }

    fn set_focused(&mut self, id: i32) {
        self.focused = Some(id);
        self.picks.moved_to(id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slow_task_joins_only_when_ticked_by_hand() {
        let mut page = TuneUpPage::new();
        let slow = page.tasks.iter().position(|task| task.slow).unwrap() as i32;
        page.list_event(ListEvent::All, -1);
        page.list_event(ListEvent::Toggle, CHANGES);
        page.list_event(ListEvent::Toggle, CHANGES);
        assert!(!page.picks.has(slow));
        page.list_event(ListEvent::Moved, CHECKS);
        page.list_event(ListEvent::Range, slow);
        assert!(!page.picks.has(slow));
        page.list_event(ListEvent::Toggle, slow);
        assert!(page.picks.has(slow));
        page.command(PageCommand::Primary);
        assert!(page.progress[slow as usize] == Progress::Queued);
    }
}
