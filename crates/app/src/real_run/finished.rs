//! The Finished screen: headline, failure list and the post-run scan.

use std::sync::{Arc, Weak};

use apps::uninstall::command::{How, Installer};
use apps::uninstall::queue::QueueEnd;
use apps::uninstall::result::Outcome;
use slint::{ComponentHandle, ModelRc, VecModel};
use upkeepme_core::demo::format_size;

use crate::finished_leftovers::FinishedLeftovers;
use crate::real_review::display_name;
use crate::{FailureItem, FinishedCommand, FinishedStatus, MainWindow, RunRowState, outcome_words};

use super::lock;
use super::{LOG_LOST_TEXT, Row};

impl super::RealRun {
    /// Shows Finished from the rows as they stand, and
    /// returns the removed apps' IDs for the rescan. The
    /// leftover list is the shared `FinishedLeftovers` in
    /// state: empty until a search fills it, so Finished
    /// shows no leftovers until then.
    pub(super) fn push_finished(
        &self,
        window: &MainWindow,
        end_text: String,
        log_lost: bool,
    ) -> Vec<String> {
        let (status, failures, leftovers, removed) = {
            let mut state = lock(&self.state);
            let finished_rows: Vec<usize> = state
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| is_finished_failure(row))
                .map(|(index, _)| index)
                .collect();
            let removed: Vec<String> = state
                .rows
                .iter()
                .filter(|row| row.outcome.as_ref().is_some_and(Outcome::is_removed))
                .map(|row| row.app.id.clone())
                .collect();
            state.finished_rows = finished_rows.clone();
            (
                finished_status(
                    &state.rows,
                    &end_text,
                    log_lost,
                    &state.leftovers,
                    state.leftover_removing,
                ),
                finished_rows
                    .iter()
                    .filter_map(|&index| state.rows.get(index))
                    .map(failure_item)
                    .collect::<Vec<FailureItem>>(),
                state.leftovers.visible_rows(),
                removed,
            )
        };
        window.set_finished_status(status);
        window.set_finished_failures(ModelRc::new(VecModel::from(failures)));
        window.set_finished_leftovers(ModelRc::new(VecModel::from(leftovers)));
        window.set_finished_shown(true);
        window.set_run_shown(false);
        removed
    }

    /// A leftover row's tick, expand or "Show uncertain
    /// items" command: change only the leftover state, then
    /// push Finished again from the rows as they stand.
    /// Remove starts the second, separate removal step.
    pub(crate) fn on_finished_leftovers_command(
        self: &Arc<Self>,
        window: &MainWindow,
        command: FinishedCommand,
        row: i32,
    ) {
        match command {
            FinishedCommand::Remove => self.remove_leftovers(window),
            _ => {
                let mut state = lock(&self.state);
                match command {
                    FinishedCommand::Toggle => state.leftovers.toggle_visible(row),
                    FinishedCommand::Expand => state.leftovers.expand_visible(row),
                    FinishedCommand::ShowUncertain => state.leftovers.toggle_uncertain(),
                    _ => {}
                }
                drop(state);
                self.push_finished(window, String::new(), false);
            }
        }
    }

    /// Removes the ticked, tickable leftovers through the
    /// `safety` and helper doors, on a thread: a helper
    /// prompt waits for the user. Finished is pushed again
    /// when the results come back.
    fn remove_leftovers(self: &Arc<Self>, window: &MainWindow) {
        if !self.leftovers_on {
            return;
        }
        let (items, generation) = {
            let mut state = lock(&self.state);
            if state.leftover_removing {
                return;
            }
            let items = state.leftovers.selected_items();
            if items.is_empty() {
                return;
            }
            state.leftover_removing = true;
            state.removal_generation = state.generation;
            (items, state.generation)
        };
        self.push_finished(window, String::new(), false);
        let run = Arc::clone(self);
        let weak = window.as_weak();
        let window_id = crate::real_review::window_id(window);
        std::thread::spawn(move || {
            let remover = lock(&run.remover);
            let results = remover.remove(window_id, &items);
            drop(remover);
            super::jobs::send(
                &run,
                &weak,
                super::Delivery::LeftoversRemoved {
                    generation,
                    results,
                },
            );
        });
    }

    /// Tests only: put a found list into state, as a search
    /// would, and show Finished with it.
    #[cfg(test)]
    pub(crate) fn show_finished_leftovers_for_test(
        &self,
        window: &MainWindow,
        leftovers: Vec<upkeepme_core::leftovers::Leftover>,
        unreadable: bool,
    ) {
        let mut state = lock(&self.state);
        state.leftover_removing = false;
        state.leftovers =
            FinishedLeftovers::from_leftovers(&leftovers, self.leftovers_on, unreadable);
        drop(state);
        self.push_finished(window, String::new(), false);
    }

    /// Unticks only the removed apps, then scans again.
    /// The rows themselves are left to the scan: an app
    /// that is still there stays ticked and listed.
    pub(super) fn rescan_after_run(&self, window: &MainWindow, removed: Vec<String>) {
        let Some(apps) = self.apps.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        for id in removed {
            apps.untick(window, &id);
        }
        apps.rescan(window);
    }
}

/// Why the run ended, in plain words. `Done` needs no
/// sentence: the summary already says what happened.
pub(crate) fn queue_end_text(end: QueueEnd) -> String {
    match end {
        QueueEnd::Done => String::new(),
        QueueEnd::Stopped => "You stopped the run.".to_owned(),
        QueueEnd::TookTooLong => {
            "The run stopped, because an uninstaller is still running.".to_owned()
        }
        QueueEnd::HelperLost => "The run stopped, because the administrator helper closed. An uninstaller may still be running.".to_owned(),
    }
}

/// A row belongs on the Finished list when it finished and
/// was not removed. A panicked row, which never got an
/// outcome, counts too when it is shown as Failed.
fn is_finished_failure(row: &Row) -> bool {
    match &row.outcome {
        Some(outcome) => !outcome.is_removed(),
        None => row.state == RunRowState::Failed,
    }
}

/// "Try with its own window" only after `Failed` or
/// `StillInstalled`, only when the reviewed app would go
/// quietly, and never for Store, Feature or Steam apps.
pub(super) fn can_try_window(row: &Row) -> bool {
    matches!(
        row.outcome,
        Some(Outcome::Failed { .. } | Outcome::StillInstalled)
    ) && row.approved.how() == How::Quietly
        && !matches!(
            row.approved.installer(),
            Installer::Store | Installer::Feature | Installer::Steam
        )
}

fn failure_item(row: &Row) -> FailureItem {
    let words = row.outcome.as_ref().map(outcome_words::words);
    let detail = match &words {
        Some(words) => [words.word.clone(), words.detail.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(": "),
        // A panicked row has no outcome; its word and detail
        // were set when the run stopped.
        None => [row.word.clone(), row.detail.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(": "),
    };
    FailureItem {
        name: display_name(&row.app).into(),
        detail: detail.into(),
        can_try_window: can_try_window(row),
    }
}

/// The Finished headline and note. Only removed apps
/// count, and the freed amount is an "about" over the
/// removed apps whose size is known; unknown sizes are
/// counted, never added as zero.
fn finished_status(
    rows: &[Row],
    end_text: &str,
    log_lost: bool,
    leftovers: &FinishedLeftovers,
    removing: bool,
) -> FinishedStatus {
    let removed: Vec<&Row> = rows
        .iter()
        .filter(|row| row.outcome.as_ref().is_some_and(Outcome::is_removed))
        .collect();
    let mut known_bytes = 0_u64;
    let mut known = 0_usize;
    let mut unknown = 0_usize;
    for row in &removed {
        match row.app.size.as_known() {
            Some(size) => {
                known_bytes += size.bytes;
                known += 1;
            }
            None => unknown += 1,
        }
    }
    let summary = if removed.is_empty() {
        "Nothing was removed".to_owned()
    } else if known == 0 {
        format!(
            "Removed {} {}",
            removed.len(),
            if removed.len() == 1 { "app" } else { "apps" }
        )
    } else {
        format!(
            "Removed {} {} and about {} freed",
            removed.len(),
            if removed.len() == 1 { "app" } else { "apps" },
            format_size(known_bytes)
        )
    };
    let mut notes: Vec<String> = Vec::new();
    if !end_text.is_empty() {
        notes.push(end_text.to_owned());
    }
    if unknown > 0 {
        notes.push(format!(
            "{} {} unknown, so the freed amount is not exact.",
            unknown,
            if unknown == 1 {
                "size was"
            } else {
                "sizes were"
            }
        ));
    }
    if log_lost {
        notes.push(LOG_LOST_TEXT.to_owned());
    }
    let has_registry = leftovers.items.iter().any(|item| {
        matches!(
            item.kind,
            upkeepme_core::leftovers::LeftoverKind::RegistryKey
                | upkeepme_core::leftovers::LeftoverKind::RegistryValue
        )
    });
    FinishedStatus {
        summary: summary.into(),
        space_note: notes.join(" ").into(),
        leftovers_title: if leftovers.items.is_empty() {
            String::new()
        } else {
            format!(
                "These apps left {} behind",
                crate::rows::count(leftovers.items.len(), "thing", "things")
            )
        }
        .into(),
        leftovers_note: if leftovers.items.is_empty() {
            String::new()
        } else {
            leftovers.note()
        }
        .into(),
        footer_note: if leftovers.items.is_empty() {
            String::new()
        } else if has_registry {
            "Folders go to the Recycle Bin. The registry key is backed up first.".to_owned()
        } else {
            "Folders go to the Recycle Bin.".to_owned()
        }
        .into(),
        remove_label: leftovers.remove_label().into(),
        show_uncertain: leftovers.show_uncertain,
        has_uncertain: leftovers.has_uncertain(),
        remove_enabled: !removing && leftovers.remove_enabled(),
    }
}
