//! The real Review sheet (step 4g, part 1): checking the ticked
//! live apps and showing what would happen. Nothing is
//! uninstalled here; the Run button starts the Run view in
//! `real_run` only when a run factory was supplied.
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

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use apps::uninstall::command::{How, NoLaunch};
use apps::uninstall::queue::put_in_order;
use apps::uninstall::{Approved, NotApproved, Outside, Style};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::{ComponentHandle, ModelRc, VecModel, invoke_from_event_loop};
use upkeepme_core::app::App;
use upkeepme_core::demo::format_size;

use crate::FinishedCommand;
use crate::IconName;
use crate::MainWindow;
use crate::ReviewItem;
use crate::real_apps::RealApps;
use crate::real_run::{RealRun, RunFactory};

/// Makes an `Outside`, given the window's handle (0 when it
/// cannot be read). Called only on the worker thread.
pub type OutsideFactory = Arc<dyn Fn(isize) -> Box<dyn Outside> + Send + Sync>;

pub const RUN_LABEL: &str = "Uninstalling is not switched on yet";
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
    ) -> Arc<Self> {
        let apps_weak = std::sync::Arc::downgrade(&apps);
        Arc::new(Self {
            apps,
            factory,
            run: RealRun::new(run_factory, log_path, Some(apps_weak)),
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
    fn run_button(&self, checking: bool, items: &[Held]) -> (String, bool) {
        if !self.run.has_factory() || checking {
            return (RUN_LABEL.to_owned(), false);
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
        window.set_review_run_label(RUN_LABEL.into());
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
    /// nothing, so there is no path from the sheet to an
    /// uninstaller. The reviewed `Approved` list is kept in
    /// the sheet's order and handed to the run as it stands.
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

    /// The Finished screen's buttons. There are no
    /// leftovers in part 3, so Toggle and Remove do
    /// nothing; Leave closes the screen; Try with its
    /// own window re-reviews the one app and shows the
    /// Review sheet with only it. It never starts by
    /// itself: the user still has to press Run.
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
            FinishedCommand::Leave => window.set_finished_shown(false),
            FinishedCommand::Toggle | FinishedCommand::Remove => {}
        }
    }

    /// Re-reviews one app with `Style::OwnWindow` on a
    /// worker thread, then shows the Review sheet with
    /// only that app, approved or with the reason.
    pub fn try_window(self: &Arc<Self>, window: &MainWindow, app: App) {
        if self.run.is_active() {
            return;
        }
        // Every check is numbered, as in `open`, so an answer
        // from an older check is dropped.
        let check = {
            let mut state = lock(&self.state);
            state.check += 1;
            state.check
        };
        {
            let mut state = lock(&self.state);
            state.items = Vec::new();
            state.checking = true;
        }
        window.set_uninstall_items(ModelRc::new(VecModel::default()));
        window.set_review_total("".into());
        window.set_review_uninstall_total("".into());
        window.set_review_admin_note("".into());
        window.set_review_run_label(RUN_LABEL.into());
        window.set_review_run_enabled(false);
        window.set_review_restore_point_shown(false);
        window.set_review_checking(true);
        window.set_review_shown(true);
        window.set_finished_shown(false);
        window.set_run_shown(false);
        window.set_tray_list_shown(false);

        let review = Arc::clone(self);
        let factory = Arc::clone(&self.factory);
        let weak = self.apps.window_weak();
        let window_id = window_id(window);
        std::thread::spawn(move || {
            // The factory and the review run here, on the
            // worker thread, never the window's.
            let outside = factory(window_id);
            let result = Approved::review(&app, Style::OwnWindow, false, outside.as_ref());
            let delivery = TryDelivery {
                check,
                app: app.clone(),
                result,
            };
            let deliver_review = Arc::clone(&review);
            let queued = delivery.clone();
            let deliver = move || {
                if let Some(window) = weak.upgrade() {
                    deliver_review.deliver_try(&window, delivery);
                }
            };
            if invoke_from_event_loop(deliver).is_err() {
                lock(&review.try_pending).push_back(queued);
            }
        });
    }

    /// The UI-thread delivery for a try-window answer.
    fn deliver_try(&self, window: &MainWindow, delivery: TryDelivery) {
        if !self.is_current_check(delivery.check) {
            // An older check's answer: the newest check owns
            // the sheet, so touch nothing.
            return;
        }
        if !window.get_review_shown() {
            // The sheet was closed while checking: drop the
            // answer instead of opening the sheet again.
            lock(&self.state).checking = false;
            window.set_review_checking(false);
            return;
        }
        let held = match delivery.result {
            Ok(approved) => Held {
                app: delivery.app,
                approved: Some(approved),
                reason: String::new(),
            },
            Err(reason) => Held {
                app: delivery.app,
                approved: None,
                reason: reason_text(&reason),
            },
        };
        {
            let mut state = lock(&self.state);
            state.items = vec![held];
            state.checking = false;
        }
        window.set_review_shown(true);
        self.push(window);
    }

    pub fn on_close_requested(&self, window: &MainWindow) -> slint::CloseRequestResponse {
        self.run.on_close_requested(window)
    }

    pub fn run_active(&self) -> bool {
        self.run.is_active()
    }

    /// Drains answers queued by the no-event-loop fallback,
    /// applying each with the freshness check. Only the
    /// headless tests call this.
    #[cfg(test)]
    pub fn apply_pending(&self, window: &MainWindow) {
        let deliveries: VecDeque<Delivery> = {
            let mut pending = lock(&self.pending);
            std::mem::take(&mut *pending)
        };
        for delivery in deliveries {
            self.deliver(window, delivery);
        }
        let tries: VecDeque<TryDelivery> = {
            let mut pending = lock(&self.try_pending);
            std::mem::take(&mut *pending)
        };
        for delivery in tries {
            self.deliver_try(window, delivery);
        }
    }

    /// The UI-thread delivery: drop a late answer, else build
    /// the sheet from it.
    fn deliver(&self, window: &MainWindow, delivery: Delivery) {
        if !self.is_current_check(delivery.check) {
            // An older check's answer: the newest check owns
            // the sheet, so touch nothing.
            return;
        }
        if !window.get_review_shown() {
            // The sheet was closed while checking: drop the
            // answer instead of showing it again.
            lock(&self.state).checking = false;
            window.set_review_checking(false);
            return;
        }
        if !self.is_fresh(&delivery) {
            lock(&self.state).checking = false;
            self.push(window);
            return;
        }
        let mut approved: Vec<(App, Approved)> = Vec::new();
        let mut unapproved: Vec<(App, NotApproved)> = Vec::new();
        for (app, result) in delivery.results {
            match result {
                Ok(approved_app) => approved.push((app, approved_app)),
                Err(reason) => unapproved.push((app, reason)),
            }
        }
        // The approved apps in run order; the unapproved stay
        // after them, in the order they were ticked.
        put_in_order(&mut approved);
        let mut items: Vec<Held> = approved
            .into_iter()
            .map(|(app, approved)| Held {
                app,
                approved: Some(approved),
                reason: String::new(),
            })
            .collect();
        items.extend(unapproved.into_iter().map(|(app, reason)| Held {
            app,
            approved: None,
            reason: reason_text(&reason),
        }));
        {
            let mut state = lock(&self.state);
            state.items = items;
            state.checking = false;
        }
        self.push(window);
    }

    /// Whether `check` is the newest check started by `open`
    /// or `try_window`.
    fn is_current_check(&self, check: u64) -> bool {
        lock(&self.state).check == check
    }

    fn is_fresh(&self, delivery: &Delivery) -> bool {
        let (generation, current) = self.apps.ticked_live();
        generation == delivery.generation
            && current
                .iter()
                .map(|app| app.id.as_str())
                .collect::<HashSet<_>>()
                == delivery.selected.iter().map(String::as_str).collect()
    }

    fn push_empty(&self, window: &MainWindow) {
        {
            let mut state = lock(&self.state);
            state.items = Vec::new();
            state.checking = false;
        }
        window.set_uninstall_items(ModelRc::new(VecModel::default()));
        window.set_review_total("".into());
        window.set_review_uninstall_total("".into());
        window.set_review_admin_note("".into());
        let (label, enabled) = self.run_button(false, &[]);
        window.set_review_run_label(label.into());
        window.set_review_run_enabled(enabled);
        window.set_review_restore_point_shown(false);
        window.set_review_checking(false);
        window.set_review_shown(true);
        window.set_tray_list_shown(false);
    }

    /// Pushes the sheet from the kept items. Totals count
    /// approved apps only; an unknown size is left out of the
    /// sum and said to be unknown, never counted as zero.
    fn push(&self, window: &MainWindow) {
        let items = {
            let state = lock(&self.state);
            state.items.clone()
        };
        let rows: Vec<ReviewItem> = items
            .iter()
            .enumerate()
            .map(|(index, held)| ReviewItem {
                name: display_name(&held.app).into(),
                size: size_text(&held.app).into(),
                method: match &held.approved {
                    Some(approved) => method_text(approved.how()).into(),
                    None => String::new().into(),
                },
                warning: match &held.approved {
                    Some(approved) if approved.needs_administrator() => {
                        "Needs administrator rights".into()
                    }
                    Some(_) => String::new().into(),
                    None => held.reason.clone().into(),
                },
                icon_letter: display_name(&held.app)
                    .chars()
                    .next()
                    .unwrap_or('?')
                    .to_string()
                    .into(),
                app: true,
                icon: IconName::None,
                id: index as i32,
            })
            .collect();
        let total = approved_total(&items);
        let any_admin = items.iter().any(|held| {
            held.approved
                .as_ref()
                .is_some_and(|approved| approved.needs_administrator())
        });
        window.set_uninstall_items(ModelRc::new(VecModel::from(rows)));
        window.set_recycle_items(ModelRc::new(VecModel::default()));
        window.set_holding_items(ModelRc::new(VecModel::default()));
        window.set_permanent_items(ModelRc::new(VecModel::default()));
        window.set_review_total(total.clone().into());
        window.set_review_uninstall_total(total.into());
        window.set_review_recycle_total("".into());
        window.set_review_holding_total("".into());
        window.set_review_permanent_total("".into());
        window.set_review_admin_note(if any_admin { ADMIN_NOTE } else { "" }.into());
        let checking = lock(&self.state).checking;
        let (label, enabled) = self.run_button(checking, &items);
        window.set_review_run_label(label.into());
        window.set_review_run_enabled(enabled);
        window.set_review_restore_point_shown(false);
        window.set_review_checking(checking);
    }
}

fn approved_total(items: &[Held]) -> String {
    let mut bytes = 0_u64;
    let mut known = 0_usize;
    let mut unknown = 0_usize;
    for held in items {
        if held.approved.is_none() {
            continue;
        }
        match held.app.size.as_known() {
            Some(size) => {
                bytes += size.bytes;
                known += 1;
            }
            None => unknown += 1,
        }
    }
    if known == 0 && unknown == 0 {
        return String::new();
    }
    if known == 0 {
        "Size unknown".to_owned()
    } else if unknown > 0 {
        format!("{} (total incomplete)", format_size(bytes))
    } else {
        format_size(bytes)
    }
}

pub(crate) fn display_name(app: &App) -> String {
    app.name
        .as_known()
        .cloned()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| app.id.clone())
}

pub(crate) fn size_text(app: &App) -> String {
    match app.size.as_known() {
        Some(size) => format_size(size.bytes),
        None => "Unknown".to_owned(),
    }
}

/// The words for how an approved app will go.
pub fn method_text(how: How) -> &'static str {
    match how {
        How::Quietly => "Quietly",
        How::OwnWindow => "Opens its own window",
        How::HandledBySteam => "Handled by Steam",
    }
}

/// Plain words for every reason an app was not approved.
/// Every variant is named; there is no catch-all.
pub fn reason_text(reason: &NotApproved) -> String {
    match reason {
        NotApproved::Locked => "This app is locked. Unlock it from its details first.".to_owned(),
        NotApproved::NeverUnlocks => {
            "This app can never be unlocked, so UpkeepMe can't remove it.".to_owned()
        }
        NotApproved::NoEntry => {
            "UpkeepMe can't find this app's uninstall entry, so it can't remove it.".to_owned()
        }
        NotApproved::NotSupportedYet => "UpkeepMe can't remove this kind of app yet".to_owned(),
        NotApproved::Gone => "This app is no longer on this PC.".to_owned(),
        NotApproved::Unreadable(reason) => {
            format!("UpkeepMe couldn't read this app's entry: {reason}.")
        }
        NotApproved::NoLaunch(no_launch) => no_launch_text(no_launch),
    }
}

/// Plain words for every way a command cannot be launched.
/// Every variant is named; there is no catch-all.
pub fn no_launch_text(no_launch: &NoLaunch) -> String {
    match no_launch {
        NoLaunch::NoCommand => {
            "This app has no uninstall command, so UpkeepMe can't remove it.".to_owned()
        }
        NoLaunch::ProgramMissing { .. } => {
            "Its uninstall program is not there, so UpkeepMe can't remove it.".to_owned()
        }
        NoLaunch::Refused { reason, .. } => {
            format!("This uninstall command can't be started safely: {reason}.")
        }
    }
}

pub(crate) fn window_id(window: &MainWindow) -> isize {
    let handle = window.window().window_handle();
    let Ok(raw) = handle.window_handle() else {
        return 0;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win32) => win32.hwnd.get(),
        _ => 0,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}
