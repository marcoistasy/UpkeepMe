//! The run thread: jobs, the operation log and delivery back to the window.

use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use apps::uninstall::Approved;
use apps::uninstall::queue::{Controls, Event, QueueEnd};
use apps::uninstall::result::Outcome;
use safety::{LogAction, OperationLog, OperationRecord, now_utc};
use slint::invoke_from_event_loop;
use upkeepme_core::app::App;

use crate::real_review::display_name;
use crate::{MainWindow, RunRowState, outcome_words};

use super::lock;
use super::{Delivery, Job, RealRun, RunFactory};

pub(super) enum ThreadOutcome {
    Completed {
        end: QueueEnd,
        log_lost: bool,
        /// The leftover list for Finished, searched and
        /// captured after the run. Empty when
        /// `Feature::Leftovers` is off or nothing was removed.
        leftovers: crate::finished_leftovers::FinishedLeftovers,
    },
}

pub(super) fn run_jobs(
    owner: &Arc<RealRun>,
    weak: &slint::Weak<MainWindow>,
    factory: RunFactory,
    controls: Arc<Controls>,
    generation: u64,
    jobs: Vec<Job>,
    window_id: isize,
) -> ThreadOutcome {
    let outside = factory(window_id);
    let approved: Vec<Approved> = jobs.iter().map(|job| job.approved.clone()).collect();
    let indices: Vec<usize> = jobs.iter().map(|job| job.index).collect();
    // One log for the whole run, built here on the run's
    // thread. `None` when no file can be named: then every
    // record is lost, and Finished says so.
    let log = if forced_no_log_file(owner) {
        None
    } else {
        owner.log_path.clone().or_else(safety::operation_log_path)
    };
    let log = log
        .map(|path| OperationLog::new(path, format!("run-{}-{}", run_stamp(), std::process::id())));
    // Note every app before the run, while it is still
    // there to ask (step 5d), so the leftover search
    // after the run can use what was noted. Only when
    // leftovers are on: the note is for the search alone.
    let before_run: Vec<apps::leftovers::AppSnapshot> = if owner.leftovers_on() {
        crate::leftover_search::capture_targets(
            &jobs.iter().map(|job| job.app.clone()).collect::<Vec<_>>(),
        )
    } else {
        Vec::new()
    };
    let mut finished: Vec<Option<Outcome>> = vec![None; approved.len()];
    let end = apps::uninstall::queue::run(
        &approved,
        outside.as_ref(),
        &controls,
        &mut |queue_index, event| {
            if let Event::Finished(outcome) = &event
                && let Some(slot) = finished.get_mut(queue_index)
            {
                *slot = Some(outcome.clone());
            }
            // Write first, as the app starts and as it
            // finishes, then tell the window. A failed
            // write is ignored here: the outcome is already
            // decided, and the lost count is reported on
            // Finished. The `started` record goes before the
            // uninstaller runs, so closing the app mid-run
            // still leaves a trace of the start.
            if let Some(job) = jobs.get(queue_index)
                && let Some(log) = &log
            {
                match event {
                    Event::Started => {
                        let _ = log.append(&started_record(log.run_id(), &job.app));
                    }
                    Event::Finished(ref outcome) => {
                        let _ = log.append(&log_record(log.run_id(), &job.app, outcome));
                    }
                    _ => {}
                }
            }
            if let Some(index) = indices.get(queue_index).copied() {
                send(
                    owner,
                    weak,
                    Delivery::Event {
                        generation,
                        index,
                        event,
                    },
                );
            }
        },
    );
    // Search only for apps that were removed, and only
    // their snapshots: an app that may still run is
    // never searched for leftovers (step 5 rule 2).
    let leftovers = if owner.leftovers_on() {
        let removed: Vec<apps::leftovers::AppSnapshot> = before_run
            .iter()
            .zip(&finished)
            .filter_map(|(snapshot, outcome)| {
                outcome
                    .as_ref()
                    .is_some_and(Outcome::is_removed)
                    .then_some(snapshot.clone())
            })
            .collect();
        owner.search_leftovers(&removed)
    } else {
        crate::finished_leftovers::FinishedLeftovers::empty(false)
    };
    ThreadOutcome::Completed {
        end,
        // No file named means nothing was written, which is
        // a lost log, not a quiet one.
        log_lost: log.is_none() || log.as_ref().is_some_and(|log| log.lost_records() > 0),
        leftovers,
    }
}

#[cfg(test)]
fn forced_no_log_file(owner: &RealRun) -> bool {
    owner.no_log_file.load(Ordering::SeqCst)
}

#[cfg(not(test))]
fn forced_no_log_file(_owner: &RealRun) -> bool {
    false
}

/// A `SystemTime` stamp for a run ID, in milliseconds.
/// Zero when the clock will not say: the ID still names the
/// process, and records do not depend on it.
fn run_stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |duration| duration.as_millis())
}

/// One log record for one app that is about to start.
/// Same shape as [`log_record`], but no outcome yet: the
/// detail is the app's name alone, and the size is known
/// or unknown.
fn started_record(run_id: &str, app: &App) -> OperationRecord {
    OperationRecord::new(
        now_utc(),
        run_id,
        LogAction::Started,
        app.id.clone(),
        app.size.as_known().map(|size| size.bytes),
        0,
        1,
        display_name(app),
    )
}

/// One log record for one finished app, from its outcome
/// words. The path field holds the app's ID; the detail
/// holds its name and words; the size is known or unknown;
/// removed apps are 1 of 1, every other app 0 of 1.
fn log_record(run_id: &str, app: &App, outcome: &Outcome) -> OperationRecord {
    let words = outcome_words::words(outcome);
    let removed = outcome.is_removed();
    let detail = [display_name(app), words.word.clone(), words.detail.clone()]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(": ");
    OperationRecord::new(
        now_utc(),
        run_id,
        log_action(outcome),
        app.id.clone(),
        app.size.as_known().map(|size| size.bytes),
        usize::from(removed),
        1,
        detail,
    )
}

/// Uninstalled when the app is gone, Failed for a failed
/// row, Skipped for every other outcome.
pub(crate) fn log_action(outcome: &Outcome) -> LogAction {
    if outcome.is_removed() {
        LogAction::Uninstalled
    } else if outcome_words::words(outcome).state == RunRowState::Failed {
        LogAction::Failed
    } else {
        LogAction::Skipped
    }
}

pub(super) fn send(run: &Arc<RealRun>, weak: &slint::Weak<MainWindow>, delivery: Delivery) {
    let deliver = {
        let run = Arc::clone(run);
        let weak = weak.clone();
        let delivery = delivery.clone();
        move || {
            if let Some(window) = weak.upgrade() {
                run.apply(&window, delivery);
            }
        }
    };
    if invoke_from_event_loop(deliver).is_err() {
        // No event loop is running (headless tests). Queue it;
        // `apply_pending` drains it in order.
        lock(&run.pending).push_back(delivery);
    }
}
