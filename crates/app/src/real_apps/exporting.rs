//! Exporting the visible live rows.

use apps::engine::{ScanOutcome, SourceState};
use upkeepme_core::app::{App, AppSource};

use crate::MainWindow;
use crate::export::{self, DialogOutcome, ExportFormat};

use super::lock;
use super::scan::{filters, source_names};

impl super::RealApps {
    /// Export the visible live rows. Does nothing while the
    /// scan is still running, and nothing at all when the
    /// dialog is cancelled. A failed source or a stopped
    /// scan makes the saved note say the export is
    /// incomplete.
    pub fn on_export(&self, window: &MainWindow) {
        let (apps, incomplete) = {
            let state = lock(&self.state);
            let Some(outcome) = state.outcome else {
                return;
            };
            let visible = state
                .list
                .visible(window.get_search_text().as_str(), &filters(window));
            let visible_ids: Vec<&str> = visible
                .iter()
                .filter_map(|&index| state.list.entry_at(index).map(|entry| entry.id.as_str()))
                .collect();
            let apps: Vec<App> = export::live_in_order(&state.live, &visible_ids)
                .into_iter()
                .cloned()
                .collect();
            let incomplete = if outcome == ScanOutcome::Cancelled {
                Some("The scan was stopped early, so the export is incomplete.".to_owned())
            } else {
                let failed: Vec<AppSource> = state
                    .sources
                    .iter()
                    .filter(|(_, state)| matches!(state, SourceState::Failed(_)))
                    .map(|(source, _)| *source)
                    .collect();
                if failed.is_empty() {
                    None
                } else {
                    Some(format!(
                        "Some sources did not answer ({}), so the export is incomplete.",
                        source_names(&failed)
                    ))
                }
            };
            (apps, incomplete)
        };
        match self
            .dialog
            .choose(window, ExportFormat::Csv.default_file_name())
        {
            DialogOutcome::Cancelled => {}
            DialogOutcome::Failed => {
                window.set_export_note("The save dialog could not open. Try again.".into());
            }
            DialogOutcome::Chosen { path, format } => {
                let bytes = export::render(format, &apps);
                match safety::write_export_file(&path, &bytes) {
                    Ok(()) => {
                        let count = apps.len();
                        let mut note =
                            format!("Saved {count} {}.", if count == 1 { "app" } else { "apps" });
                        if let Some(incomplete) = incomplete {
                            note.push(' ');
                            note.push_str(&incomplete);
                        }
                        window.set_export_note(note.into());
                    }
                    Err(err) => {
                        window.set_export_note(export::write_failure_note(&err).into());
                    }
                }
            }
        }
    }
}
