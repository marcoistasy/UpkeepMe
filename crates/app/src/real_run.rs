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
//! Production passes a run factory when uninstalling is on
//! (on by default). Tests pass one with a pretend `Outside`.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::PathBuf;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use apps::uninstall::queue::{Controls, Event, QueueEnd, Request};
use apps::uninstall::result::Outcome;
use apps::uninstall::{Approved, Outside};
use slint::{CloseRequestResponse, ComponentHandle};
use upkeepme_core::app::App;

use crate::MainWindow;
use crate::RunCommand;
use crate::RunRowState;
use crate::real_apps::RealApps;
use crate::real_review::window_id;

mod events;
mod finished;
mod jobs;

use finished::can_try_window;
use jobs::{ThreadOutcome, run_jobs, send};

#[cfg(test)]
pub(crate) use finished::queue_end_text;
#[cfg(test)]
pub(crate) use jobs::log_action;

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
    /// The Finished leftover list for this run, in found
    /// order. Empty until the search fills it after the run,
    /// so Finished shows no leftovers before then.
    leftovers: crate::finished_leftovers::FinishedLeftovers,
    /// A Remove is under way: the button stays off until
    /// its results come back.
    leftover_removing: bool,
    /// The run generation a Remove belongs to, so results
    /// from an older run do not rewrite a newer list.
    removal_generation: u64,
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
        leftovers: crate::finished_leftovers::FinishedLeftovers,
    },
    LeftoversRemoved {
        generation: u64,
        results: Vec<crate::leftover_remove::LeftoverRemovalResult>,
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
    /// Whether `Feature::Leftovers` is on for this start.
    /// Only the Finished leftover button's enabled state
    /// reads it.
    leftovers_on: bool,
    /// The step 5l search. The real one reads this PC;
    /// tests substitute a canned one.
    search: Mutex<std::sync::Arc<dyn crate::leftover_search::LeftoverSearchRun>>,
    /// The step 5p capture. The real one reads this PC;
    /// tests substitute a recording one.
    capture: Mutex<std::sync::Arc<dyn crate::leftover_capture::LeftoverCapture>>,
    /// The step 5p/5q removal. The real one uses the
    /// `safety` and helper doors; tests substitute a
    /// recording one.
    remover: Mutex<std::sync::Arc<dyn crate::leftover_remove::LeftoverRemover>>,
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
        leftovers_on: bool,
    ) -> Arc<Self> {
        Arc::new(Self {
            factory: factory.clone(),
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
                leftovers: crate::finished_leftovers::FinishedLeftovers::empty(leftovers_on),
                leftover_removing: false,
                removal_generation: 0,
            }),
            leftovers_on,
            search: Mutex::new(std::sync::Arc::new(
                crate::leftover_search::RealLeftoverSearch,
            )),
            capture: Mutex::new(std::sync::Arc::new(
                crate::leftover_capture::RealLeftoverCapture,
            )),
            remover: Mutex::new(match &factory {
                Some(factory) => std::sync::Arc::new(
                    crate::leftover_remove::RealLeftoverRemover::new(factory.clone()),
                ),
                None => std::sync::Arc::new(crate::leftover_remove::NoopLeftoverRemover),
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

    /// Tests only: substitute a canned leftover search.
    #[cfg(test)]
    pub(crate) fn set_search_for_test(
        &self,
        search: std::sync::Arc<dyn crate::leftover_search::LeftoverSearchRun>,
    ) {
        *lock(&self.search) = search;
    }

    /// Tests only: substitute a recording leftover capture.
    #[cfg(test)]
    pub(crate) fn set_capture_for_test(
        &self,
        capture: std::sync::Arc<dyn crate::leftover_capture::LeftoverCapture>,
    ) {
        *lock(&self.capture) = capture;
    }

    /// Tests only: substitute a recording leftover remover.
    #[cfg(test)]
    pub(crate) fn set_remover_for_test(
        &self,
        remover: std::sync::Arc<dyn crate::leftover_remove::LeftoverRemover>,
    ) {
        *lock(&self.remover) = remover;
    }

    pub(super) fn leftovers_on(&self) -> bool {
        self.leftovers_on
    }

    /// Search for the removed apps' leftovers and capture
    /// them as shown, for the run thread after a run.
    /// Without `Feature::Leftovers`, an empty list.
    pub(super) fn search_leftovers(
        &self,
        targets: &[apps::leftovers::AppSnapshot],
    ) -> crate::finished_leftovers::FinishedLeftovers {
        if !self.leftovers_on {
            return crate::finished_leftovers::FinishedLeftovers::empty(self.leftovers_on);
        }
        let all: Vec<apps::leftovers::AppSnapshot> = self
            .apps
            .as_ref()
            .and_then(Weak::upgrade)
            .map(|apps| {
                apps.all_live()
                    .iter()
                    .map(crate::leftover_search::light_snapshot)
                    .collect()
            })
            .unwrap_or_default();
        let (leftovers, unreadable) = lock(&self.search).run(targets, &all);
        let mut list = crate::finished_leftovers::FinishedLeftovers::from_leftovers_with_keys(
            &leftovers,
            self.leftovers_on,
            unreadable,
            &crate::leftover_search::uninstall_keys_for(targets),
        );
        list.capture_all(lock(&self.capture).as_ref());
        list
    }

    pub fn has_factory(&self) -> bool {
        self.factory.is_some()
    }

    pub fn is_active(&self) -> bool {
        lock(&self.state).active
    }

    /// Tests only: whether a leftover removal is under way.
    #[cfg(test)]
    pub(crate) fn is_removing_for_test(&self) -> bool {
        lock(&self.state).leftover_removing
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
            state.leftover_removing = false;
            state.leftovers =
                crate::finished_leftovers::FinishedLeftovers::empty(self.leftovers_on);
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
}

impl RealRun {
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
}

impl RealRun {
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
                Ok(ThreadOutcome::Completed {
                    end,
                    log_lost,
                    leftovers,
                }) => send(
                    &run,
                    &weak,
                    Delivery::Finished {
                        generation,
                        end,
                        log_lost,
                        leftovers,
                    },
                ),
                Err(_) => send(&run, &weak, Delivery::Panicked { generation }),
            }
        });
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
