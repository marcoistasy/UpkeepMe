//! The real Review sheet (step 4g, part 1): checking the ticked
//! live apps and showing what would happen. Nothing is
//! uninstalled here; the Run button starts the Run view in
//! `real_run`, and stays disabled only when no run factory
//! was supplied (in tests).
//!
//! Opening Review hands the ticked live apps and the scan
//! generation to a worker thread. Only that thread calls the
//! factory, and only that thread calls
//! `Approved::review(app, Style::Quiet, false, outside)`.
//! The window shows "Checking…" until the answer comes back
//! through `invoke_from_event_loop`, and the answer is dropped
//! when the generation or the set of ticked live apps has
//! changed meanwhile. Approved apps are shown in the order
//! `put_in_order` gives, with their `Approved` kept for part
//! 2; an app that is not approved stays on the sheet with the
//! reason as its warning, but is not in the run.
//!
//! The factory is the only way an `Outside` is made. The real
//! one, in `RealApps::start`, builds the real PC; tests pass
//! a pretend one.

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use apps::uninstall::{Approved, NotApproved, Outside, Style};
use slint::{ModelRc, VecModel, invoke_from_event_loop};
use upkeepme_core::app::App;

use crate::FinishedCommand;
use crate::MainWindow;
use crate::real_apps::RealApps;
use crate::real_run::{RealRun, RunFactory};

mod deliver;
mod text;
mod try_window;

pub(crate) use text::no_launch_text;
pub(crate) use text::{display_name, size_text, window_id};
#[cfg(test)]
pub(crate) use text::{method_text, reason_text};

/// Makes an `Outside`, given the window's handle (0 when it
/// cannot be read). Called only on the worker thread.
pub type OutsideFactory = Arc<dyn Fn(isize) -> Box<dyn Outside> + Send + Sync>;

pub const CHECKING_LABEL: &str = "Checking…";
pub const NO_FACTORY_LABEL: &str = "No run available";
const NOTHING_TO_UNINSTALL_LABEL: &str = "Nothing here can be uninstalled";
const ADMIN_NOTE: &str =
    "Windows will ask for administrator rights. It may ask again for some apps.";

pub struct RealReview {
    apps: Arc<RealApps>,
    factory: OutsideFactory,
    run: Arc<RealRun>,
    state: Mutex<ReviewState>,
    /// Answers queued when no event loop is running (headless
    /// tests). The UI thread drains them with the freshness
    /// check, as the event loop would.
    pending: Mutex<VecDeque<Delivery>>,
    /// "Try with its own window" answers queued the same
    /// way, for the one app that was re-reviewed.
    try_pending: Mutex<VecDeque<TryDelivery>>,
}

/// The answer to a Finished "Try with its own window" click:
/// one app re-reviewed with `Style::OwnWindow`.
#[derive(Clone)]
struct TryDelivery {
    /// The number of the check this answer belongs to. Only
    /// the newest check's answer may be shown.
    check: u64,
    app: App,
    result: Result<Approved, NotApproved>,
}

struct ReviewState {
    items: Vec<Held>,
    checking: bool,
    /// Number of the newest check started by `open` or
    /// `try_window`. Answers carry the number they were
    /// checked with, and an older number is dropped.
    check: u64,
}

#[derive(Clone)]
struct Held {
    app: App,
    approved: Option<Approved>,
    /// Plain words for an app that was not approved. Empty
    /// when the app was approved.
    reason: String,
}

#[derive(Clone)]
struct Delivery {
    /// The number of the check this answer belongs to. Only
    /// the newest check's answer may be shown.
    check: u64,
    generation: u64,
    selected: Vec<String>,
    results: Vec<(App, Result<Approved, NotApproved>)>,
}

impl RealReview {
    pub fn new(
        apps: Arc<RealApps>,
        factory: OutsideFactory,
        run_factory: Option<RunFactory>,
        log_path: Option<PathBuf>,
        leftovers_on: bool,
    ) -> Arc<Self> {
        let apps_weak = std::sync::Arc::downgrade(&apps);
        Arc::new(Self {
            apps,
            factory,
            run: RealRun::new(run_factory, log_path, Some(apps_weak), leftovers_on),
            state: Mutex::new(ReviewState {
                items: Vec::new(),
                checking: false,
                check: 0,
            }),
            pending: Mutex::new(VecDeque::new()),
            try_pending: Mutex::new(VecDeque::new()),
        })
    }

    /// The Run button's label and enabled state: only with a
    /// run factory, after checking, and with approved apps.
    /// While checking the button shows that it is checking;
    /// with no run factory (in tests) it shows that no run
    /// is available.
    fn run_button(&self, checking: bool, items: &[Held]) -> (String, bool) {
        if checking {
            return (CHECKING_LABEL.to_owned(), false);
        }
        if !self.run.has_factory() {
            return (NO_FACTORY_LABEL.to_owned(), false);
        }
        let count = items.iter().filter(|held| held.approved.is_some()).count();
        if count == 0 {
            // A run factory exists, so uninstalling is on: the
            // sheet simply has nothing that can be removed.
            return (NOTHING_TO_UNINSTALL_LABEL.to_owned(), false);
        }
        (
            format!(
                "Uninstall {} {}",
                count,
                if count == 1 { "app" } else { "apps" }
            ),
            true,
        )
    }

    /// Opens the sheet and checks the ticked live apps on a
    /// worker thread. The sheet shows "Checking…" until the
    /// answer is delivered.
    pub fn open(self: &Arc<Self>, window: &MainWindow) {
        // Every open is a new check, so answers from an older
        // check are dropped, even when this one checks nothing.
        let check = {
            let mut state = lock(&self.state);
            state.check += 1;
            state.check
        };
        let (generation, apps) = self.apps.ticked_live();
        if apps.is_empty() {
            // Nothing live to check: keep the sheet open with
            // no rows, rather than waiting on a worker.
            self.push_empty(window);
            return;
        }
        {
            let mut state = lock(&self.state);
            state.items = Vec::new();
            state.checking = true;
        }
        window.set_uninstall_items(ModelRc::new(VecModel::default()));
        window.set_review_total("".into());
        window.set_review_uninstall_total("".into());
        window.set_review_admin_note("".into());
        window.set_review_run_label(CHECKING_LABEL.into());
        window.set_review_run_enabled(false);
        window.set_review_restore_point_shown(false);
        window.set_review_checking(true);
        window.set_review_shown(true);
        window.set_tray_list_shown(false);

        let review = Arc::clone(self);
        let factory = Arc::clone(&self.factory);
        let weak = self.apps.window_weak();
        let window_id = window_id(window);
        std::thread::spawn(move || {
            // The factory, and every review, runs here, on the
            // worker thread, never the window's.
            let outside = factory(window_id);
            let results: Vec<(App, Result<Approved, NotApproved>)> = apps
                .iter()
                .map(|app| {
                    (
                        app.clone(),
                        Approved::review(app, Style::Quiet, false, outside.as_ref()),
                    )
                })
                .collect();
            let selected: Vec<String> = apps.iter().map(|app| app.id.clone()).collect();
            let delivery = Delivery {
                check,
                generation,
                selected,
                results,
            };
            let deliver_review = Arc::clone(&review);
            let queued = delivery.clone();
            let deliver = move || {
                if let Some(window) = weak.upgrade() {
                    deliver_review.deliver(&window, delivery);
                }
            };
            if invoke_from_event_loop(deliver).is_err() {
                // No event loop is running (headless tests).
                // Queue it; `apply_pending` drains it with the
                // same freshness check.
                lock(&review.pending).push_back(queued);
            }
        });
    }

    /// Removes one sheet item and unticks its app. The run
    /// keeps the other approved apps; the sheet is re-pushed
    /// from what is left, without checking again.
    pub fn remove(&self, window: &MainWindow, id: i32) {
        let app_id = {
            let mut state = lock(&self.state);
            if state.checking {
                return;
            }
            let Some(index) = usize::try_from(id)
                .ok()
                .filter(|index| state.items.get(*index).is_some())
            else {
                return;
            };
            state.items.remove(index).app.id
        };
        self.apps.untick(window, &app_id);
        self.push(window);
    }

    #[cfg(test)]
    pub(crate) fn run_controller(&self) -> Arc<RealRun> {
        Arc::clone(&self.run)
    }

    /// Starts the approved apps, when a run factory was
    /// supplied. With none, Run stays disabled and this does
    /// nothing. The reviewed `Approved` list is kept in the
    /// sheet's order and handed to the run as it stands.
    pub fn run(&self, window: &MainWindow) {
        let items: Vec<(App, Approved)> = lock(&self.state)
            .items
            .iter()
            .filter_map(|held| {
                held.approved
                    .as_ref()
                    .map(|approved| (held.app.clone(), approved.clone()))
            })
            .collect();
        self.run.start(window, items);
    }

    /// The run's buttons, the run's close rule and whether a
    /// run is going, for the window wiring.
    pub fn on_run_command(&self, window: &MainWindow, command: crate::RunCommand, row: i32) {
        self.run.command(window, command, row);
    }

    /// The Finished screen's buttons. Toggle, Expand and
    /// "Show uncertain items" change only the leftover
    /// list; Remove removes the ticked, tickable leftovers
    /// through the `safety` and helper doors. Leave
    /// closes the screen; Try with its own window
    /// re-reviews the one app and shows the Review sheet
    /// with only it. It never starts by itself: the user
    /// still has to press Run.
    pub fn on_finished_command(
        self: &Arc<Self>,
        window: &MainWindow,
        command: FinishedCommand,
        row: i32,
    ) {
        match command {
            FinishedCommand::TryWindow => {
                if let Some(app) = self.run.finished_failure_app(row) {
                    self.try_window(window, app);
                }
            }
            FinishedCommand::Toggle
            | FinishedCommand::Expand
            | FinishedCommand::ShowUncertain
            | FinishedCommand::Remove => {
                self.run.on_finished_leftovers_command(window, command, row);
            }
            FinishedCommand::Leave => window.set_finished_shown(false),
        }
    }
}

impl RealReview {
    pub fn on_close_requested(&self, window: &MainWindow) -> slint::CloseRequestResponse {
        self.run.on_close_requested(window)
    }

    pub fn run_active(&self) -> bool {
        self.run.is_active()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
