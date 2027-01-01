//! Delivering review answers and pushing the sheet.

use std::collections::HashSet;
#[cfg(test)]
use std::collections::VecDeque;

use apps::uninstall::queue::put_in_order;
use apps::uninstall::{Approved, NotApproved};
use slint::{ModelRc, VecModel};
use upkeepme_core::app::App;

use crate::{IconName, MainWindow, ReviewItem};

#[cfg(test)]
use super::TryDelivery;
use super::lock;
use super::text::{approved_total, display_name, method_text, reason_text, size_text};
use super::{ADMIN_NOTE, Delivery, Held};

impl super::RealReview {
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
    pub(super) fn deliver(&self, window: &MainWindow, delivery: Delivery) {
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
    pub(super) fn is_current_check(&self, check: u64) -> bool {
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

    pub(super) fn push_empty(&self, window: &MainWindow) {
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
    pub(super) fn push(&self, window: &MainWindow) {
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
