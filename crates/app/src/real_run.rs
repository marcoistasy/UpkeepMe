//! The real Run view (step 4g, part 2): the reviewed
//! `Approved` list, run on one new thread.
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
//! Production passes no run factory, so Run stays off. Only
//! tests pass one, with a pretend `Outside`.

use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};

use apps::uninstall::queue::{Controls, Event, Request};
use apps::uninstall::{Approved, Outside, Style};
use slint::{CloseRequestResponse, ComponentHandle, invoke_from_event_loop};
use upkeepme_core::app::App;

use crate::MainWindow;
use crate::RunCommand;
use crate::RunItem;
use crate::RunRowState;
use crate::RunStatus;
use crate::outcome_words;
use crate::real_review::{display_name, reason_text, size_text, window_id};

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

struct Row {
    app: App,
    approved: Approved,
    state: RunRowState,
    word: String,
    detail: String,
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
    },
    Panicked {
        generation: u64,
    },
    /// A "try with its own window" review found nothing to run.
    ReviewFailed {
        generation: u64,
        index: usize,
        detail: String,
    },
}

struct Job {
    index: usize,
    app: App,
    /// `Some` for the reviewed list; `None` re-reviews with
    /// `style` on the run's thread.
    approved: Option<Approved>,
    style: Style,
}

pub struct RealRun {
    factory: Option<RunFactory>,
    state: Mutex<RunState>,
    /// Deliveries queued when no event loop is running
    /// (headless tests). The UI thread drains them in order
    /// with the generation check, as the event loop would.
    pending: Mutex<VecDeque<Delivery>>,
}

impl RealRun {
    pub fn new(factory: Option<RunFactory>) -> Arc<Self> {
        Arc::new(Self {
            factory,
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
            }),
            pending: Mutex::new(VecDeque::new()),
        })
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
            state.rows = items
                .iter()
                .map(|(app, approved)| Row {
                    app: app.clone(),
                    approved: approved.clone(),
                    state: RunRowState::Waiting,
                    word: String::new(),
                    detail: String::new(),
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
                approved: Some(approved),
                style: Style::Quiet,
            })
            .collect();
        self.push(window);
        window.set_run_shown(true);
        window.set_review_shown(false);
        self.spawn(window, factory, controls, generation, jobs);
        true
    }

    /// The footer and row buttons. Only the `Controls` are
    /// called; no row is changed here. Try with its own
    /// window is the one exception: after a run it reviews
    /// that one app again, with its own window.
    pub fn command(self: &Arc<Self>, window: &MainWindow, command: RunCommand, row: i32) {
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
            RunCommand::TryWindow => self.try_window(window, row),
        }
    }

    fn active_controls(&self) -> Option<Arc<Controls>> {
        let state = lock(&self.state);
        state.active.then(|| state.controls.clone()).flatten()
    }

    fn try_window(self: &Arc<Self>, window: &MainWindow, row: i32) {
        let Some(factory) = self.factory.clone() else {
            return;
        };
        let Some(index) = usize::try_from(row).ok() else {
            return;
        };
        let (generation, app) = {
            let mut state = lock(&self.state);
            if state.active {
                return;
            }
            let Some(target) = state.rows.get(index) else {
                return;
            };
            if target.state != RunRowState::Failed {
                return;
            }
            let app = target.app.clone();
            state.generation += 1;
            state.active = true;
            state.controls = Some(Arc::new(Controls::default()));
            state.paused = false;
            state.pause_asked = false;
            state.stopping = false;
            state.close_warned = false;
            state.panicked = false;
            state.rows[index].state = RunRowState::Waiting;
            state.rows[index].word = String::new();
            state.rows[index].detail = String::new();
            (state.generation, app)
        };
        let Some(controls) = lock(&self.state).controls.clone() else {
            return;
        };
        self.push(window);
        self.spawn(
            window,
            factory,
            controls,
            generation,
            vec![Job {
                index,
                app,
                approved: None,
                style: Style::OwnWindow,
            }],
        );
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
            Delivery::Finished { generation } => {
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
            }
            Delivery::ReviewFailed {
                generation,
                index,
                detail,
            } => {
                let mut state = lock(&self.state);
                if state.generation != generation {
                    return;
                }
                state.active = false;
                state.controls = None;
                if let Some(row) = state.rows.get_mut(index) {
                    row.state = RunRowState::Failed;
                    row.word = String::new();
                    row.detail = detail;
                }
                drop(state);
                self.push(window);
            }
        }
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
                Ok(ThreadOutcome::Completed) => {
                    send(&run, &weak, Delivery::Finished { generation })
                }
                Ok(ThreadOutcome::ReviewFailed { index, detail }) => send(
                    &run,
                    &weak,
                    Delivery::ReviewFailed {
                        generation,
                        index,
                        detail,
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
                // Never while a run is going, even for a row
                // that has already finished.
                can_try_window: !state.active && row.state == RunRowState::Failed,
            })
            .collect();
        let status = status(&state);
        drop(state);
        crate::demo::sync_runs(window, rows);
        window.set_run_status(status);
    }
}

enum ThreadOutcome {
    Completed,
    ReviewFailed { index: usize, detail: String },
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
    let mut approved: Vec<Approved> = Vec::new();
    for job in &jobs {
        match &job.approved {
            Some(approved_app) => approved.push(approved_app.clone()),
            None => match Approved::review(&job.app, job.style, false, outside.as_ref()) {
                Ok(approved_app) => approved.push(approved_app),
                Err(reason) => {
                    return ThreadOutcome::ReviewFailed {
                        index: job.index,
                        detail: reason_text(&reason),
                    };
                }
            },
        }
    }
    let indices: Vec<usize> = jobs.iter().map(|job| job.index).collect();
    apps::uninstall::queue::run(
        &approved,
        outside.as_ref(),
        &controls,
        &mut |queue_index, event| {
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
    ThreadOutcome::Completed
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

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
