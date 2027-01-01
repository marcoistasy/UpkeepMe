//! The real Run view (step 4g, part 2) and the Finished
//! screen (part 3): the reviewed `Approved` list, run on one
//! new thread.
//!
//! The thread makes one `Outside` from its factory, with the
//! window's handle, and calls `queue::run` with that one
//! `Outside` for the whole run. Every `Event` is sent back to
//! the window's thread through `invoke_from_event_loop`, in
//! order, and numbered with its run: an event from an older
//! run is dropped when it arrives. The `Controls` are shared
//! with the thread; Pause, Stop, Keep waiting, Skip and End
//! only call `Controls`. They never change a row: only an
//! `Event` changes a row.
//!
//! As each app finishes, the run's thread writes one record
//! to the operation log through `safety`, in the same file
//! the removals use. A record that could not be written
//! never changes the app's result; Finished says so instead.
//! When `queue::run` returns, Finished is shown and a new
//! scan starts, whatever the result: the scan, not this
//! module, decides which rows are still there, and only
//! removed apps are unticked.
//!
//! Production passes a run factory only when uninstalling is
//! on (by default or with `--try uninstall`). Only tests
//! pass one with a pretend `Outside`.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{SystemTime, UNIX_EPOCH};

use apps::uninstall::command::{How, Installer};
use apps::uninstall::queue::{Controls, Event, QueueEnd, Request};
use apps::uninstall::result::Outcome;
use apps::uninstall::{Approved, Outside};
use safety::{LogAction, OperationLog, OperationRecord, now_utc};
use slint::{CloseRequestResponse, ComponentHandle, ModelRc, VecModel, invoke_from_event_loop};
use upkeepme_core::app::App;
use upkeepme_core::demo::format_size;

use crate::FailureItem;
use crate::FinishedStatus;
use crate::MainWindow;
use crate::RunCommand;
use crate::RunItem;
use crate::RunRowState;
use crate::RunStatus;
use crate::outcome_words;
use crate::real_apps::RealApps;
use crate::real_review::{display_name, size_text, window_id};

/// Makes an `Outside`, given the window's handle (0 when it
/// cannot be read). Called only on the run's thread, once.
pub type RunFactory = Arc<dyn Fn(isize) -> Box<dyn Outside> + Send + Sync>;

pub const CLOSE_MESSAGE: &str =
    "An app is still being removed. Close again to leave its uninstaller running.";
const STUCK_DETAIL: &str =
    "It has been idle for a while. It may be waiting for an answer in its own window.";
const WAITING_DETAIL: &str = "Waiting for another installation to finish.";
const COULD_NOT_END_DETAIL: &str = "Windows would not end it.";
const PANIC_DETAIL: &str = "The run stopped unexpectedly. This app's state is unknown.";
const PANIC_END_TEXT: &str = "The run stopped unexpectedly.";
const LEFTOVERS_TEXT: &str = "Looking for leftovers arrives in the next phase.";
const LOG_LOST_TEXT: &str = "Some of this run could not be written to the log.";

struct Row {
    app: App,
    approved: Approved,
    state: RunRowState,
    word: String,
    detail: String,
    /// The outcome `Event::Finished` carried, when it has
    /// arrived. Finished counts and logs from this, not from
    /// the row's state alone.
    outcome: Option<Outcome>,
}

struct RunState {
    generation: u64,
    active: bool,
    controls: Option<Arc<Controls>>,
    rows: Vec<Row>,
    paused: bool,
    pause_asked: bool,
    stopping: bool,
    close_warned: bool,
    panicked: bool,
    /// Row indexes of the Finished list, in run order. The
    /// Finished "Try with its own window" button names one
    /// of these, not a run row.
    finished_rows: Vec<usize>,
}

#[derive(Clone)]
enum Delivery {
    Event {
        generation: u64,
        index: usize,
        event: Event,
    },
    Finished {
        generation: u64,
        end: QueueEnd,
        log_lost: bool,
    },
    Panicked {
        generation: u64,
    },
}

struct Job {
    index: usize,
    app: App,
    approved: Approved,
}

pub struct RealRun {
    factory: Option<RunFactory>,
    /// Where the operation log goes. `None` uses
    /// `safety::operation_log_path()` at run time, the same
    /// file the removals use; tests pass a fresh temporary
    /// folder instead.
    log_path: Option<PathBuf>,
    /// The Apps page, only to untick removed apps and start
    /// the post-run scan. Weak: `RealReview` already holds
    /// the `Arc`, and the run must not keep the page alive.
    apps: Option<Weak<RealApps>>,
    state: Mutex<RunState>,
    /// Deliveries queued when no event loop is running
    /// (headless tests). The UI thread drains them in order
    /// with the generation check, as the event loop would.
    pending: Mutex<VecDeque<Delivery>>,
    /// Tests only: name no log file at all, so `run_jobs`
    /// writes nothing and the run is said to be lost on
    /// Finished. Production never sets this.
    #[cfg(test)]
    no_log_file: AtomicBool,
}

impl RealRun {
    pub fn new(
        factory: Option<RunFactory>,
        log_path: Option<PathBuf>,
        apps: Option<Weak<RealApps>>,
    ) -> Arc<Self> {
        Arc::new(Self {
            factory,
            log_path,
            apps,
            state: Mutex::new(RunState {
                generation: 0,
                active: false,
                controls: None,
                rows: Vec::new(),
                paused: false,
                pause_asked: false,
                stopping: false,
                close_warned: false,
                panicked: false,
                finished_rows: Vec::new(),
            }),
            pending: Mutex::new(VecDeque::new()),
            #[cfg(test)]
            no_log_file: AtomicBool::new(false),
        })
    }

    /// Tests only: pretend no log file can be named.
    #[cfg(test)]
    pub(crate) fn force_no_log_file(&self) {
        self.no_log_file.store(true, Ordering::SeqCst);
    }

    pub fn has_factory(&self) -> bool {
        self.factory.is_some()
    }

    pub fn is_active(&self) -> bool {
        lock(&self.state).active
    }

    /// Starts the reviewed list. Returns false, and does
    /// nothing, when there is no run factory, nothing to run,
    /// or a run is already going.
    pub fn start(self: &Arc<Self>, window: &MainWindow, items: Vec<(App, Approved)>) -> bool {
        let Some(factory) = self.factory.clone() else {
            return false;
        };
        if items.is_empty() {
            return false;
        }
        let generation = {
            let mut state = lock(&self.state);
            if state.active {
                return false;
            }
            state.generation += 1;
            state.active = true;
            state.controls = Some(Arc::new(Controls::default()));
            state.paused = false;
            state.pause_asked = false;
            state.stopping = false;
            state.close_warned = false;
            state.panicked = false;
            state.finished_rows = Vec::new();
            state.rows = items
                .iter()
                .map(|(app, approved)| Row {
                    app: app.clone(),
                    approved: approved.clone(),
                    state: RunRowState::Waiting,
                    word: String::new(),
                    detail: String::new(),
                    outcome: None,
                })
                .collect();
            state.generation
        };
        let Some(controls) = lock(&self.state).controls.clone() else {
            return false;
        };
        let jobs: Vec<Job> = items
            .into_iter()
            .enumerate()
            .map(|(index, (app, approved))| Job {
                index,
                app,
                approved,
            })
            .collect();
        self.push(window);
        window.set_run_shown(true);
        window.set_review_shown(false);
        self.spawn(window, factory, controls, generation, jobs);
        true
    }

    /// The footer and row buttons. Only the `Controls` are
    /// called; no row is changed here. "Try with its own
    /// window" is not a Run-view button any more: Finished
    /// carries it, and `RealReview` re-reviews the one app
    /// and shows the Review sheet with only it.
    pub fn command(self: &Arc<Self>, window: &MainWindow, command: RunCommand, _row: i32) {
        match command {
            RunCommand::Pause => {
                let Some(controls) = self.active_controls() else {
                    return;
                };
                let mut state = lock(&self.state);
                if state.paused {
                    controls.pause(false);
                    state.paused = false;
                    state.pause_asked = false;
                } else if state.pause_asked {
                    controls.pause(false);
                    state.pause_asked = false;
                } else {
                    controls.pause(true);
                    state.pause_asked = true;
                }
                drop(state);
                self.push(window);
            }
            RunCommand::Stop => {
                let Some(controls) = self.active_controls() else {
                    return;
                };
                controls.stop();
                lock(&self.state).stopping = true;
                self.push(window);
            }
            RunCommand::KeepWaiting => {
                if let Some(controls) = self.active_controls() {
                    controls.ask(Request::KeepWaiting);
                }
            }
            RunCommand::Skip => {
                if let Some(controls) = self.active_controls() {
                    controls.ask(Request::Skip);
                }
            }
            RunCommand::End => {
                if let Some(controls) = self.active_controls() {
                    controls.ask(Request::End);
                }
            }
            // Finished, not the Run view, offers this now.
            RunCommand::TryWindow => {}
        }
    }

    fn active_controls(&self) -> Option<Arc<Controls>> {
        let state = lock(&self.state);
        state.active.then(|| state.controls.clone()).flatten()
    }

    /// The app behind a Finished "Try with its own window"
    /// button, when that app is eligible. The index names a
    /// Finished failure, not a run row.
    pub fn finished_failure_app(&self, failure_index: i32) -> Option<App> {
        let state = lock(&self.state);
        let row_index = *state
            .finished_rows
            .get(usize::try_from(failure_index).ok()?)?;
        let row = state.rows.get(row_index)?;
        can_try_window(row).then(|| row.app.clone())
    }

    /// First close during a run keeps the window open once
    /// and says why; a second close closes the app. No app is
    /// asked to end.
    pub fn on_close_requested(&self, window: &MainWindow) -> CloseRequestResponse {
        let first = {
            let mut state = lock(&self.state);
            if !state.active {
                return CloseRequestResponse::HideWindow;
            }
            if state.close_warned {
                state.close_warned = false;
                return CloseRequestResponse::HideWindow;
            }
            state.close_warned = true;
            true
        };
        if first {
            self.push(window);
            CloseRequestResponse::KeepWindowShown
        } else {
            CloseRequestResponse::HideWindow
        }
    }

    /// Drains deliveries queued by the no-event-loop fallback,
    /// in order. Only the headless tests call this.
    #[cfg(test)]
    pub fn apply_pending(&self, window: &MainWindow) {
        let deliveries: VecDeque<Delivery> = {
            let mut pending = lock(&self.pending);
            std::mem::take(&mut *pending)
        };
        for delivery in deliveries {
            self.apply(window, delivery);
        }
    }

    /// The UI-thread delivery. Events from an older run are
    /// dropped here, by generation.
    fn apply(&self, window: &MainWindow, delivery: Delivery) {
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
                    drop(state);
                    self.push(window);
                    self.push_finished(window, queue_end_text(end), log_lost)
                };
                self.rescan_after_run(window, removed);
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

    /// Shows Finished from the rows as they stand, and
    /// returns the removed apps' IDs for the rescan. No
    /// leftovers are shown: that is Phase 5.
    fn push_finished(&self, window: &MainWindow, end_text: String, log_lost: bool) -> Vec<String> {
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
    fn rescan_after_run(&self, window: &MainWindow, removed: Vec<String>) {
        let Some(apps) = self.apps.as_ref().and_then(Weak::upgrade) else {
            return;
        };
        for id in removed {
            apps.untick(window, &id);
        }
        apps.rescan(window);
    }

    #[cfg(test)]
    pub(crate) fn deliver_event_for_test(
        &self,
        window: &MainWindow,
        generation: u64,
        index: usize,
        event: Event,
    ) {
        self.apply_event(window, generation, index, event);
    }

    fn apply_event(&self, window: &MainWindow, generation: u64, index: usize, event: Event) {
        let mut state = lock(&self.state);
        if state.generation != generation {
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

    fn spawn(
        self: &Arc<Self>,
        window: &MainWindow,
        factory: RunFactory,
        controls: Arc<Controls>,
        generation: u64,
        jobs: Vec<Job>,
    ) {
        let run = Arc::clone(self);
        let weak = window.as_weak();
        let window_id = window_id(window);
        std::thread::spawn(move || {
            let outcome = catch_unwind(AssertUnwindSafe(|| {
                run_jobs(&run, &weak, factory, controls, generation, jobs, window_id)
            }));
            match outcome {
                Ok(ThreadOutcome::Completed { end, log_lost }) => send(
                    &run,
                    &weak,
                    Delivery::Finished {
                        generation,
                        end,
                        log_lost,
                    },
                ),
                Err(_) => send(&run, &weak, Delivery::Panicked { generation }),
            }
        });
    }

    fn push(&self, window: &MainWindow) {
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

enum ThreadOutcome {
    Completed { end: QueueEnd, log_lost: bool },
}

fn run_jobs(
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
    let end = apps::uninstall::queue::run(
        &approved,
        outside.as_ref(),
        &controls,
        &mut |queue_index, event| {
            // Write first, as the app finishes, then tell the
            // window. A failed write is ignored here: the
            // outcome is already decided, and the lost count
            // is reported on Finished.
            if let Event::Finished(outcome) = &event
                && let Some(job) = jobs.get(queue_index)
                && let Some(log) = &log
            {
                let _ = log.append(&log_record(log.run_id(), &job.app, outcome));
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
    ThreadOutcome::Completed {
        end,
        // No file named means nothing was written, which is
        // a lost log, not a quiet one.
        log_lost: log.is_none() || log.as_ref().is_some_and(|log| log.lost_records() > 0),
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

fn send(run: &Arc<RealRun>, weak: &slint::Weak<MainWindow>, delivery: Delivery) {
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
fn can_try_window(row: &Row) -> bool {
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

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
