//! The tray, the no-sheet Review button, and the not-ready pages.

use crate::MainWindow;
use slint::{ModelRc, VecModel};

use super::lock;
use super::scan::selected_total_text;

impl super::RealApps {
    /// The tray counts real apps, and sets the Review
    /// button to its disabled placeholder: with no run
    /// factory the sheet keeps it disabled, and with one
    /// the sheet re-pushes its own totals and label when
    /// it is checked. The restore point stays hidden.
    /// The placeholder is the no-factory label, since the
    /// sheet has not checked anything yet.
    pub fn push_tray(&self, window: &MainWindow) {
        let state = lock(&self.state);
        let count = state.list.selected_count();
        let size = selected_total_text(&state);
        drop(state);
        if window.get_review_shown() {
            // The Review sheet is open: a scan update may
            // change only the tray, never the sheet's rows,
            // totals or Run button.
            if count == 0 {
                window.set_tray_mode(false);
            } else {
                window.set_tray_count_text(count.to_string().into());
                window.set_tray_size_text(size.clone().into());
                window.set_tray_breakdown_text(
                    format!("{count} {}", if count == 1 { "app" } else { "apps" }).into(),
                );
                window.set_tray_mode(true);
            }
            return;
        }
        window.set_review_run_enabled(false);
        window.set_review_restore_point_shown(false);
        if count == 0 {
            window.set_tray_mode(false);
            window.set_uninstall_items(ModelRc::new(VecModel::default()));
            window.set_review_uninstall_total("".into());
            window.set_review_total("".into());
            window.set_review_run_label("".into());
        } else {
            window.set_tray_count_text(count.to_string().into());
            window.set_tray_size_text(size.clone().into());
            window.set_tray_breakdown_text(
                format!("{count} {}", if count == 1 { "app" } else { "apps" }).into(),
            );
            window.set_tray_mode(true);
            window.set_review_uninstall_total(size.clone().into());
            window.set_review_total(size.into());
            window.set_review_run_label(crate::real_review::NO_FACTORY_LABEL.into());
        }
    }

    /// Used only when no Review sheet exists, so Run does
    /// nothing rather than start a run unchecked.
    pub fn review_run(&self, _window: &MainWindow) {}

    /// Clears the ticks, as the tray's Clear button does.
    pub fn clear_ticks(&self, window: &MainWindow) {
        self.on_clear(window);
    }

    /// Sets the "not ready" state for every page but Apps.
    /// Demo mode never calls this.
    pub fn mark_pages_not_ready(&self, window: &MainWindow) {
        window.set_home_view(crate::HomeView {
            headline: "Not ready yet".into(),
            detail: "This page arrives in the next phase. The Apps page works.".into(),
            score: "".into(),
            reasons: ModelRc::new(VecModel::default()),
            waiting: "".into(),
        });
        window.set_settings_ready(false);
        window.set_suggestions(ModelRc::new(VecModel::default()));
        window.set_readings(ModelRc::new(VecModel::default()));
        window.set_processes(ModelRc::new(VecModel::default()));
        window.set_page_view(crate::PageView {
            scan: crate::ScanView {
                state: 5,
                title: "Not ready yet".into(),
                message: "This page arrives in the next phase.".into(),
                action: "".into(),
                progress: 0.0,
            },
            summary: "".into(),
            note: "".into(),
            placeholder: "".into(),
            primary: "".into(),
            primary_enabled: false,
            notice: "".into(),
            notice_action: "".into(),
        });
    }
}
