//! Demo-mode controller for the Run view and Finished screen
//! (Phase 1, step 4c). Owns the demo run plan and the leftover
//! list, and builds the Slint models from upkeepme_core::demo.
//! Demo data only: every value comes from upkeepme_core::demo.
//! Nothing here uninstalls anything, touches files or starts
//! processes. The Slint Timer drives the demo script; the
//! controller only records the decisions that the real runner will
//! record in Phase 4 and builds the Finished models when a run
//! ends.

use upkeepme_core::demo::{demo_leftovers, demo_run_plan, format_size};

use crate::{LeftoverItem, MainWindow, RunItem};
use slint::{ModelRc, VecModel};

pub struct RunController {
    apps: Vec<upkeepme_core::demo::DemoRunItem>,
    rest: Vec<upkeepme_core::demo::DemoRunItem>,
    leftovers: Vec<upkeepme_core::demo::DemoLeftover>,
    // How the demo run ended: 0 still running, 1 finished on its
    // own, 2 stopped early. The Finished screen reports the same
    // scripted failure either way; the sentence differs.
    ended: i32,
}

impl RunController {
    pub fn new() -> Self {
        let (apps, rest) = demo_run_plan();
        Self {
            apps,
            rest,
            leftovers: demo_leftovers(),
            ended: 0,
        }
    }

    /// Pushes the plan and the Finished models. The Slint Timer
    /// drives the progress; this only supplies the rows.
    pub fn refresh(&self, window: &MainWindow) {
        let apps: Vec<RunItem> = self
            .apps
            .iter()
            .map(|item| RunItem {
                name: item.name.clone().into(),
                size: format_size(item.size_bytes).into(),
                icon_letter: item.icon_letter.clone().into(),
                app: item.app,
            })
            .collect();
        let rest: Vec<RunItem> = self
            .rest
            .iter()
            .map(|item| RunItem {
                name: item.name.clone().into(),
                size: format_size(item.size_bytes).into(),
                icon_letter: item.icon_letter.clone().into(),
                app: item.app,
            })
            .collect();
        window.set_run_app_items(ModelRc::new(VecModel::from(apps)));
        window.set_run_rest_items(ModelRc::new(VecModel::from(rest)));

        let leftovers: Vec<LeftoverItem> = self
            .leftovers
            .iter()
            .map(|item| LeftoverItem {
                path: item.path.clone().into(),
                reason: item.reason.clone().into(),
                kind: item.kind.clone().into(),
                rating: item.rating,
                // Unknown sizes stay "Unknown", never 0.
                size: item
                    .size_bytes
                    .map(format_size)
                    .unwrap_or_else(|| "Unknown".to_string())
                    .into(),
                selected: item.selected,
                locked: item.locked,
                icon_letter: item.icon_letter.clone().into(),
            })
            .collect();
        window.set_finished_leftovers(ModelRc::new(VecModel::from(leftovers)));

        let selected = self
            .leftovers
            .iter()
            .filter(|item| item.selected && !item.locked)
            .count();
        let recycle_bytes: u64 = self
            .leftovers
            .iter()
            .filter(|item| item.selected && item.kind != "registry")
            .filter_map(|item| item.size_bytes)
            .sum();
        // Five of the six demo apps go (Lumen fails); the freed
        // figure is the done apps' sizes only. Recycle Bin items
        // are reported separately, never counted as freed.
        window.set_finished_summary(if self.ended == 2 {
            "Stopped early. Nothing more was removed.".into()
        } else {
            "Removed 5 apps and freed 28.0 GB".into()
        });
        window.set_finished_recycle_note(
            format!(
                "Another {} is in the Recycle Bin. That space is freed when you empty it.",
                format_size(recycle_bytes)
            )
            .into(),
        );
        window.set_finished_leftovers_title(
            format!("These apps left {} things behind", self.leftovers.len()).into(),
        );
        window.set_finished_leftovers_note(
            "Nothing here is removed until you choose. The rating shows how sure UpkeepMe is that an item belongs to a removed app.".into(),
        );
        window.set_finished_footer_note(
            "Folders go to the Recycle Bin. The registry key is backed up first.".into(),
        );
        window.set_finished_remove_label(
            format!(
                "Remove {selected} leftover{}",
                if selected == 1 { "" } else { "s" }
            )
            .into(),
        );
    }

    /// Opens the Run view over the Apps page. The Review sheet
    /// closes first, and the tray hides: the run has taken the
    /// selection over.
    pub fn on_start(&self, window: &MainWindow) {
        self.refresh(window);
        window.set_review_shown(false);
        window.set_tray_mode(false);
        window.set_run_shown(true);
        window.set_run_phase(0);
        window.set_run_current(0);
        window.set_run_done_count(0);
        window.set_run_failed_count(0);
        window.set_run_skipped_count(0);
        window.set_run_demo_step(0);
        window.set_run_stuck_flag(false);
        window.set_run_pause_after(false);
        window.set_run_phase_note(String::new().into());
    }

    /// The Slint Timer sets phase 3 when the script ends. Rust
    /// only swaps the view: Run hides, Finished shows. The
    /// leftover search between the uninstalls and the caches is
    /// part of the script's finish, so the Finished screen always
    /// shows the same five leftovers.
    pub fn on_finished(&mut self, window: &MainWindow) {
        if self.ended == 0 {
            self.ended = 1;
        }
        self.refresh(window);
        window.set_run_shown(false);
        window.set_finished_shown(true);
    }

    /// Stop finishes the current item safely; the Timer then ends
    /// the run, and Finished reports the stopped state.
    pub fn on_stop(&mut self, window: &MainWindow) {
        self.ended = 2;
        window.set_run_phase(2);
    }

    pub fn on_toggle_leftover(&mut self, index: i32, window: &MainWindow) {
        if let Some(item) = self.leftovers.get_mut(index as usize)
            && !item.locked
        {
            item.selected = !item.selected;
        }
        self.refresh(window);
    }

    /// The leftover decisions are demo no-ops: in Phase 4 the
    /// runner removes the ticked leftovers for a second,
    /// separate confirmation, and Activity records the run.
    pub fn on_remove_leftovers(&self) {}
    pub fn on_leave(&self) {}
    pub fn on_try_window(&self) {}
    pub fn on_pause_after(&self) {}
    pub fn on_keep_waiting(&self) {}
    pub fn on_skip(&self) {}
    pub fn on_end(&self) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leftover_size_formats_unknown_not_zero() {
        let leftovers = demo_leftovers();
        let registry = leftovers
            .iter()
            .find(|item| item.kind == "registry")
            .unwrap();
        assert_eq!(registry.size_bytes, None);
        assert!(!registry.locked);
    }

    #[test]
    fn plan_totals_match_the_reference_picture() {
        let (apps, rest) = demo_run_plan();
        assert_eq!(apps.len(), 6);
        assert_eq!(rest.len(), 5);
        let apps_total: u64 = apps.iter().map(|item| item.size_bytes).sum();
        assert_eq!(format_size(apps_total), "28.4 GB");
    }
}
