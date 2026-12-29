//! Demo-mode controller for the Review sheet (Phase 1, step 4b).
//! Owns the tray's non-app items and builds the Review models from
//! the Apps controller's selection. Demo data only: every value
//! comes from upkeepme_core::demo. Nothing here reads the registry,
//! touches files or starts processes.

use upkeepme_core::demo::{DemoApp, demo_review_extras, format_size};

use crate::{AppsController, MainWindow, ReviewItem};
use slint::{ModelRc, VecModel};

pub struct ReviewController {
    // The non-app tray items, mirroring the five extras of the
    // Review reference picture. Removing one here removes it from
    // the tray; the next refresh rebuilds the models without it.
    extras: Vec<upkeepme_core::demo::DemoReviewItem>,
}

impl ReviewController {
    pub fn new() -> Self {
        Self {
            extras: demo_review_extras(),
        }
    }

    fn removal_method(app: &DemoApp) -> &'static str {
        if app.locked {
            "Locked"
        } else if app.source == "Steam" {
            "Handled by Steam"
        } else if app.quiet {
            "Quietly"
        } else {
            "Opens its own window"
        }
    }

    fn warning(app: &DemoApp, apps: &[DemoApp], selected: &[bool]) -> String {
        if app.source == "Steam" {
            "Steam will ask you to confirm".to_string()
        } else if app.running {
            "Open now. Save your work and close it first".to_string()
        } else if app.locked {
            "Locked".to_string()
        } else if app.needs_admin {
            "Needs administrator rights".to_string()
        } else {
            // Another selected app from the same publisher: name it,
            // as the reference picture does ("like PrintHub").
            let other = apps
                .iter()
                .zip(selected.iter())
                .find(|(o, sel)| **sel && o.publisher == app.publisher && o.name != app.name)
                .map(|(o, _)| o.name.clone());
            return other
                .map(|name| format!("Also from {}, like {}", app.publisher.as_str(), name))
                .unwrap_or_default();
        }
    }

    pub fn refresh(&self, apps: &AppsController, window: &MainWindow) {
        let all = apps.apps();
        let selected = apps.selected();
        let mut uninstall: Vec<ReviewItem> = Vec::new();
        let mut uninstall_total = 0u64;
        for (index, app) in all.iter().enumerate() {
            if !selected[index] {
                continue;
            }
            uninstall_total += app.size_bytes;
            uninstall.push(ReviewItem {
                name: app.name.clone().into(),
                size: format_size(app.size_bytes).into(),
                method: Self::removal_method(app).into(),
                warning: Self::warning(app, all, selected).into(),
                icon_letter: app.icon_letter.clone().into(),
                app: true,
                id: index as i32,
            });
        }

        let mut recycle: Vec<ReviewItem> = Vec::new();
        let mut permanent: Vec<ReviewItem> = Vec::new();
        let mut recycle_total = 0u64;
        let mut permanent_total = 0u64;
        for (index, item) in self.extras.iter().enumerate() {
            let record = ReviewItem {
                name: item.name.clone().into(),
                size: format_size(item.size_bytes).into(),
                method: item.detail.clone().into(),
                warning: String::new().into(),
                icon_letter: item.icon_letter.clone().into(),
                app: false,
                // Extras use ids below zero so they never collide
                // with app indices when removing.
                id: -(index as i32) - 1,
            };
            if item.kind == 0 {
                recycle_total += item.size_bytes;
                recycle.push(record);
            } else {
                permanent_total += item.size_bytes;
                permanent.push(record);
            }
        }

        let apps_count = uninstall.len();
        let extras_count = recycle.len() + permanent.len();
        let total_bytes = uninstall_total + recycle_total + permanent_total;

        // The button names the action: what goes, how many, and
        // the size of what is not an app. Never "OK" or "Continue".
        let run_label = if apps_count == 0 && extras_count == 0 {
            "Nothing to do".to_string()
        } else if extras_count == 0 {
            format!("Uninstall {apps_count} apps")
        } else if apps_count == 0 {
            format!(
                "Remove {} items, {}",
                extras_count,
                format_size(recycle_total + permanent_total)
            )
        } else {
            format!(
                "Uninstall {apps_count} apps and remove {extras_count} items"
            )
        };

        window.set_uninstall_items(ModelRc::new(VecModel::from(uninstall)));
        window.set_recycle_items(ModelRc::new(VecModel::from(recycle)));
        window.set_permanent_items(ModelRc::new(VecModel::from(permanent)));
        window.set_review_total(format_size(total_bytes).into());
        window.set_review_uninstall_total(format_size(uninstall_total).into());
        window.set_review_recycle_total(format_size(recycle_total).into());
        window.set_review_permanent_total(format_size(permanent_total).into());
        window.set_review_run_label(run_label.into());
    }

    pub fn on_remove(&mut self, id: i32, apps: &mut AppsController, window: &MainWindow) {
        if id < 0 {
            // Extra item: drop it from the extras list.
            let position = (-id - 1) as usize;
            if position < self.extras.len() {
                self.extras.remove(position);
            }
        } else {
            apps.deselect(id as usize);
        }
        apps.refresh(window);
        self.refresh(apps, window);
    }

    /// (files to recycle, caches to delete) among the extras, so
    /// the tray breakdown can say "6 apps, 3 caches, 2 files".
    pub fn extra_kind_counts(&self) -> (usize, usize) {
        let files = self.extras.iter().filter(|item| item.kind == 0).count();
        (files, self.extras.len() - files)
    }

    /// The tray's Clear empties the whole tray, apps and extras.
    pub fn clear_extras(&mut self) {
        self.extras.clear();
    }

    pub fn extra_count(&self) -> usize {
        self.extras.len()
    }

    pub fn extra_size_bytes(&self) -> u64 {
        self.extras.iter().map(|item| item.size_bytes).sum()
    }

    pub fn on_open(&self, apps: &AppsController, window: &MainWindow) {
        self.refresh(apps, window);
        window.set_review_shown(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removal_method_matches_the_page() {
        let apps = upkeepme_core::demo::demo_apps();
        assert_eq!(ReviewController::removal_method(&apps[0]), "Handled by Steam");
        assert_eq!(ReviewController::removal_method(&apps[3]), "Locked");
        assert!(matches!(
            ReviewController::removal_method(&apps[1]),
            "Quietly" | "Opens its own window"
        ));
    }
}
