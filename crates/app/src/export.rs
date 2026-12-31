//! Exporting the visible app list, through a save dialog.
//!
//! The dialog is a trait, so tests use a fake and never see
//! a real prompt. In production [`WindowsSaveDialog`] opens
//! the `IFileSaveDialog` in `platform`; in `--demo` the
//! page says export is not available and no dialog is ever
//! built. The bytes come from the pure functions in
//! `upkeepme_core::export`, and the one write goes through
//! `safety::write_export_file` (rule 1).
//!
//! Only live rows are exported: a saved row the current
//! scan has not confirmed has no commands, keys or package
//! names to export, and must never be written out as if
//! the scan had seen it.

use std::path::PathBuf;
use std::sync::Arc;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use upkeepme_core::app::App;
use windows::Win32::Foundation::HWND;

use crate::MainWindow;

/// One of the two formats the save dialog offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    Csv,
    Json,
}

impl ExportFormat {
    /// The default file name the dialog starts with.
    pub fn default_file_name(self) -> &'static str {
        match self {
            ExportFormat::Csv => "apps.csv",
            ExportFormat::Json => "apps.json",
        }
    }
}

/// What the dialog decided.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialogOutcome {
    Chosen {
        path: PathBuf,
        format: ExportFormat,
    },
    /// The user cancelled: do nothing, say nothing.
    Cancelled,
    /// The dialog could not open at all.
    Failed,
}

/// Asks the user where to save, and in which format.
pub trait SaveDialog: Send + Sync {
    fn choose(&self, window: &MainWindow, default_file_name: &str) -> DialogOutcome;
}

/// The real dialog, through `platform::show_save_dialog`.
pub struct WindowsSaveDialog;

impl SaveDialog for WindowsSaveDialog {
    fn choose(&self, window: &MainWindow, default_file_name: &str) -> DialogOutcome {
        let handle = window.window().window_handle();
        let Ok(raw) = handle.window_handle() else {
            return DialogOutcome::Failed;
        };
        let RawWindowHandle::Win32(win32) = raw.as_raw() else {
            return DialogOutcome::Failed;
        };
        // `NonZero<isize>` is a copy: take the address now, so
        // the temporary handle can go.
        let hwnd = HWND(win32.hwnd.get() as *mut std::ffi::c_void);
        match platform::show_save_dialog(hwnd, default_file_name) {
            Ok(platform::SaveDialogResult::Chosen { path, format }) => DialogOutcome::Chosen {
                path,
                format: match format {
                    platform::ExportFormat::Csv => ExportFormat::Csv,
                    platform::ExportFormat::Json => ExportFormat::Json,
                },
            },
            Ok(platform::SaveDialogResult::Cancelled) => DialogOutcome::Cancelled,
            Err(_) => DialogOutcome::Failed,
        }
    }
}

/// The visible rows that are live, in the order shown.
/// `visible_ids` is the visible list's order; an ID with no
/// live row (a saved row, or a row from a previous scan)
/// is dropped, never exported.
pub fn live_in_order<'a>(live: &'a [App], visible_ids: &[&str]) -> Vec<&'a App> {
    visible_ids
        .iter()
        .filter_map(|id| live.iter().find(|app| app.id == *id))
        .collect()
}

/// The bytes to write for `apps` in `format`.
pub fn render(format: ExportFormat, apps: &[App]) -> Vec<u8> {
    match format {
        ExportFormat::Csv => upkeepme_core::export::to_csv(apps),
        ExportFormat::Json => upkeepme_core::export::to_json(apps).into_bytes(),
    }
}

/// Plain words for a failed export write: no error codes,
/// no operation names.
pub fn write_failure_note(err: &safety::ExportError) -> String {
    if err.detail.contains("network") {
        "The export was not saved: network folders are not allowed. Choose a folder on this PC."
            .to_owned()
    } else if err.detail.contains("link") {
        "The export was not saved: the file is a link. Choose a different file.".to_owned()
    } else if err.detail.contains("directory") {
        "The export was not saved: a folder is in the way. Choose a different file.".to_owned()
    } else if err.detail.contains("not absolute") || err.detail.contains("no file name") {
        "The export was not saved: choose a file name in a folder on this PC.".to_owned()
    } else {
        // Windows error codes: 5 access denied, 32 and 33 in use,
        // 112 disk full (`winerror.h`).
        match err.code {
            Some(32 | 33) => {
                "The export was not saved: that file is open in another program. Close it there, or choose another name."
            }
            Some(5) => {
                "The export was not saved: Windows refused. The file may be read-only, or you may not be allowed to save in that folder."
            }
            Some(112) => "The export was not saved: the disk is full.",
            _ => "The export could not be saved. Try a different folder.",
        }
        .to_owned()
    }
}

pub fn default_dialog() -> Arc<dyn SaveDialog> {
    Arc::new(WindowsSaveDialog)
}
