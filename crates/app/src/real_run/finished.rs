//! The Finished screen: headline, failure list and the post-run scan.

use std::sync::Weak;

use apps::uninstall::command::{How, Installer};
use apps::uninstall::queue::QueueEnd;
use apps::uninstall::result::Outcome;
use slint::{ModelRc, VecModel};
use upkeepme_core::demo::format_size;

use crate::real_review::display_name;
use crate::{FailureItem, FinishedStatus, MainWindow, RunRowState, outcome_words};

use super::lock;
use super::{LEFTOVERS_TEXT, LOG_LOST_TEXT, Row};

impl super::RealRun {
    /// Shows Finished from the rows as they stand, and
    /// returns the removed apps' IDs for the rescan. No
    /// leftovers are shown: that is Phase 5.
    pub(super) fn push_finished(
        &self,
        window: &MainWindow,
        end_text: String,
        log_lost: bool,
    ) -> Vec<String> {
        let (status, failures, removed) = {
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
                finished_status(&state.rows, &end_text, log_lost),
                finished_rows
                    .iter()
                    .filter_map(|&index| state.rows.get(index))
                    .map(failure_item)
                    .collect::<Vec<FailureItem>>(),
                removed,
            )
        };
        window.set_finished_status(status);
        window.set_finished_failures(ModelRc::new(VecModel::from(failures)));
        window.set_finished_leftovers(ModelRc::new(VecModel::default()));
        window.set_finished_shown(true);
        window.set_run_shown(false);
        removed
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
fn finished_status(rows: &[Row], end_text: &str, log_lost: bool) -> FinishedStatus {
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
    FinishedStatus {
        summary: summary.into(),
        space_note: notes.join(" ").into(),
        leftovers_title: "".into(),
        leftovers_note: LEFTOVERS_TEXT.into(),
        footer_note: LEFTOVERS_TEXT.into(),
        remove_label: "".into(),
    }
}
