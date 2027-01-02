//! Re-reviewing one app with its own window.

use std::sync::Arc;

use apps::uninstall::{Approved, Style};
use slint::{ModelRc, VecModel, invoke_from_event_loop};
use upkeepme_core::app::App;

use crate::MainWindow;

use super::lock;
use super::text::{reason_text, window_id};
use super::{CHECKING_LABEL, Held, TryDelivery};

impl super::RealReview {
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
        window.set_review_run_label(CHECKING_LABEL.into());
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
    pub(super) fn deliver_try(&self, window: &MainWindow, delivery: TryDelivery) {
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
}
