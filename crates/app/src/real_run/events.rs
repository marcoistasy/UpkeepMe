//! Run-view events: delivery, row updates, the pushed rows and status.

use crate::real_review::{display_name, size_text};
use crate::{MainWindow, RunItem, RunRowState, RunStatus, outcome_words};
use apps::uninstall::queue::Event;

use super::finished::queue_end_text;
use super::lock;
use super::{
    CLOSE_MESSAGE, COULD_NOT_END_DETAIL, Delivery, PANIC_DETAIL, PANIC_END_TEXT, RunState,
    STUCK_DETAIL, WAITING_DETAIL,
};

impl super::RealRun {
    /// The UI-thread delivery. Events from an older run are
    /// dropped here, by generation.
    pub(super) fn apply(&self, window: &MainWindow, delivery: Delivery) {
        match delivery {
            Delivery::Event {
                generation,
                index,
                event,
            } => self.apply_event(window, generation, index, event),
            Delivery::Finished {
                generation,
                end,
                log_lost,
                leftovers,
            } => {
                let removed: Vec<String> = {
                    let mut state = lock(&self.state);
                    if state.generation != generation {
                        return;
                    }
                    state.active = false;
                    state.controls = None;
                    state.paused = false;
                    state.pause_asked = false;
                    state.close_warned = false;
                    state.leftover_removing = false;
                    state.leftovers = leftovers;
                    drop(state);
                    self.push(window);
                    self.push_finished(window, queue_end_text(end), log_lost)
                };
                self.rescan_after_run(window, removed);
            }
            Delivery::LeftoversRemoved {
                generation,
                results,
            } => {
                let mut state = lock(&self.state);
                if state.generation != generation {
                    return;
                }
                state.leftover_removing = false;
                state.leftovers.apply_removal(&results);
                drop(state);
                self.push_finished(window, String::new(), false);
            }
            Delivery::Panicked { generation } => {
                let mut state = lock(&self.state);
                if state.generation != generation {
                    return;
                }
                state.active = false;
                state.controls = None;
                state.paused = false;
                state.pause_asked = false;
                state.close_warned = false;
                state.panicked = true;
                let target = state
                    .rows
                    .iter()
                    .position(|row| matches!(row.state, RunRowState::Removing | RunRowState::Stuck))
                    .or_else(|| {
                        state
                            .rows
                            .iter()
                            .position(|row| row.state == RunRowState::Waiting)
                    })
                    .or_else(|| state.rows.len().checked_sub(1));
                if let Some(index) = target
                    && let Some(row) = state.rows.get_mut(index)
                {
                    row.state = RunRowState::Failed;
                    row.word = "Unknown".to_owned();
                    row.detail = PANIC_DETAIL.to_owned();
                }
                drop(state);
                self.push(window);
                let removed = self.push_finished(window, PANIC_END_TEXT.to_owned(), false);
                self.rescan_after_run(window, removed);
            }
        }
    }

    pub(super) fn apply_event(
        &self,
        window: &MainWindow,
        generation: u64,
        index: usize,
        event: Event,
    ) {
        let mut state = lock(&self.state);
        // A late event from a run that has already ended must
        // not rewrite the Finished row: only an active run's
        // events change rows.
        if !state.active || state.generation != generation {
            return;
        }
        let Some(row) = state.rows.get_mut(index) else {
            return;
        };
        match event {
            Event::Started => {
                row.state = RunRowState::Removing;
                row.word = String::new();
                row.detail = String::new();
            }
            Event::Paused => {
                state.paused = true;
                state.pause_asked = false;
            }
            Event::WaitingForInstaller => {
                row.state = RunRowState::Removing;
                row.word = String::new();
                row.detail = WAITING_DETAIL.to_owned();
            }
            Event::LooksStuck(stuck) => {
                row.state = if stuck {
                    RunRowState::Stuck
                } else {
                    RunRowState::Removing
                };
                row.word = String::new();
                row.detail = if stuck {
                    STUCK_DETAIL.to_owned()
                } else {
                    String::new()
                };
            }
            Event::CouldNotEnd => {
                row.detail = COULD_NOT_END_DETAIL.to_owned();
            }
            Event::Finished(outcome) => {
                let words = outcome_words::words(&outcome);
                row.state = words.state;
                row.word = words.word;
                row.detail = words.detail;
                row.outcome = Some(outcome);
            }
        }
        drop(state);
        self.push(window);
    }

    pub(super) fn push(&self, window: &MainWindow) {
        let state = lock(&self.state);
        let rows: Vec<RunItem> = state
            .rows
            .iter()
            .map(|row| RunItem {
                name: display_name(&row.app).into(),
                size: size_text(&row.app).into(),
                icon_letter: display_name(&row.app)
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_string()
                    .into(),
                icon: crate::IconName::None,
                state: row.state,
                detail: row.detail.as_str().into(),
                word: row.word.as_str().into(),
                can_skip: row.approved.can_be_skipped(),
                can_end: row.approved.can_be_ended(),
                // The Run view never offers this: Finished
                // carries it, with its own eligibility.
                can_try_window: false,
            })
            .collect();
        let status = status(&state);
        drop(state);
        crate::demo::sync_runs(window, rows);
        window.set_run_status(status);
    }
}

fn status(state: &RunState) -> RunStatus {
    let total = state.rows.len();
    let count = |state_wanted: RunRowState| {
        state
            .rows
            .iter()
            .filter(|row| row.state == state_wanted)
            .count()
    };
    let (done, failed, skipped) = (
        count(RunRowState::Done),
        count(RunRowState::Failed),
        count(RunRowState::Skipped),
    );
    let settled = done + failed + skipped;
    let counts = [(done, "done"), (failed, "failed"), (skipped, "skipped")]
        .into_iter()
        .filter(|(number, _)| *number > 0)
        .map(|(number, word)| format!("{number} {word}"))
        .collect::<Vec<_>>()
        .join(", ");
    let title = if state.panicked {
        "Run stopped".to_owned()
    } else if state.paused {
        format!(
            "Paused before item {} of {}",
            (settled + 1).min(total.max(1)),
            total
        )
    } else if state.active {
        format!(
            "Removing item {} of {}",
            (settled + 1).min(total.max(1)),
            total
        )
    } else if total > 0 && settled == total {
        "Run finished".to_owned()
    } else {
        format!(
            "Removing item {} of {}",
            (settled + 1).min(total.max(1)),
            total
        )
    };
    let note = if state.panicked {
        "The run stopped unexpectedly."
    } else if state.close_warned {
        CLOSE_MESSAGE
    } else if state.stopping {
        "Stopping after this item. The rest stay as they are."
    } else if state.pause_asked {
        "Pausing after this item."
    } else {
        ""
    };
    RunStatus {
        title: title.into(),
        counts: counts.into(),
        progress: settled as f32 / total.max(1) as f32,
        note: note.into(),
        paused: state.paused,
        pause_asked: state.pause_asked,
        stopping: state.stopping,
    }
}
