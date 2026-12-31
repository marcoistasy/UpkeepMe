//! Export through a fake save dialog: the real Apps page
//! over a fake scan, with the dialog replaced so no real
//! prompt ever opens. The writer is the real
//! `safety::write_export_file`, writing to folders the
//! tests created.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use apps::engine::ScanEngine;
use i_slint_backend_testing::init_no_event_loop;
use slint::ComponentHandle;
use slint::platform::{Key, WindowEvent};

use crate::MainWindow;
use crate::export::{DialogOutcome, ExportFormat, SaveDialog, live_in_order};
use crate::real_apps::RealApps;
use crate::real_tests::{inputs, registry_app, rows, wait};

/// A dialog that returns one preset answer and records
/// every call. `Cell` is fine: the tests drive it from the
/// UI thread, like the real dialog.
struct FakeDialog {
    answer: Mutex<DialogOutcome>,
    calls: Mutex<Vec<String>>,
}

impl FakeDialog {
    fn new(answer: DialogOutcome) -> Self {
        Self {
            answer: Mutex::new(answer),
            calls: Mutex::new(Vec::new()),
        }
    }

    fn call_count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl SaveDialog for FakeDialog {
    fn choose(&self, _window: &MainWindow, default_file_name: &str) -> DialogOutcome {
        self.calls
            .lock()
            .unwrap()
            .push(default_file_name.to_owned());
        self.answer.lock().unwrap().clone()
    }
}

fn temp_dir(label: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("upkeepme-export-{label}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("make the test folder");
    dir
}

fn start_with_dialog(
    inputs: apps::engine::ScanInputs,
    dialog: std::sync::Arc<FakeDialog>,
) -> (MainWindow, std::sync::Arc<RealApps>) {
    thread_local!(static BACKEND: () = init_no_event_loop());
    BACKEND.with(|_| ());
    let window = MainWindow::new().expect("the window builds");
    window
        .window()
        .set_size(slint::LogicalSize::new(1180.0, 760.0));
    window.show().expect("the window shows");
    let apps = RealApps::with_engine_and_dialog(
        &window,
        ScanEngine::new(inputs, crate::real_tests::quick_limits()),
        dialog,
    );
    crate::real_apps::wire(&window, apps.clone());
    (window, apps)
}

/// A door a fake source waits behind until the test opens it.
#[derive(Default)]
struct Door {
    open: Mutex<bool>,
    changed: std::sync::Condvar,
}

impl Door {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.changed.wait(open).unwrap();
        }
    }
}

fn behind(door: &Arc<Door>, apps: Vec<upkeepme_core::app::App>) -> apps::engine::SourceFn {
    let door = Arc::clone(door);
    Arc::new(move |_| {
        door.wait();
        apps::types::ScanResult {
            apps: apps.clone(),
            problems: Vec::new(),
        }
    })
}

/// Like `start_with_dialog`, but with source limits a closed
/// door can never reach, so the scan stays unfinished.
fn start_patiently_with_dialog(
    inputs: apps::engine::ScanInputs,
    dialog: Arc<FakeDialog>,
) -> (MainWindow, Arc<RealApps>) {
    thread_local!(static BACKEND: () = init_no_event_loop());
    BACKEND.with(|_| ());
    let window = MainWindow::new().expect("the window builds");
    window
        .window()
        .set_size(slint::LogicalSize::new(1180.0, 760.0));
    window.show().expect("the window shows");
    let limits = apps::engine::ScanLimits {
        source: Duration::from_secs(60),
        update_interval: Duration::from_millis(10),
        ..Default::default()
    };
    let apps = RealApps::with_engine_and_dialog(&window, ScanEngine::new(inputs, limits), dialog);
    crate::real_apps::wire(&window, apps.clone());
    (window, apps)
}

fn press(window: &MainWindow, key: Key) {
    window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: key.into() });
    window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text: key.into() });
}

#[test]
fn live_in_order_exports_only_live_rows_in_the_visible_order() {
    let alpha = registry_app("a", "Alpha", Some(1));
    let beta = registry_app("b", "Beta", Some(1));
    let live = vec![alpha.clone(), beta.clone()];
    // The visible list puts Beta first and adds a saved row
    // the scan has not confirmed: it must not be exported.
    // Registry IDs are full key paths, not the subkey names.
    let ids: Vec<&str> = vec![beta.id.as_str(), "cached-row", alpha.id.as_str()];
    let exported = live_in_order(&live, &ids);
    assert_eq!(
        exported
            .iter()
            .map(|app| app.name.as_known().unwrap().as_str())
            .collect::<Vec<_>>(),
        ["Beta", "Alpha"]
    );
}

#[test]
fn export_is_disabled_until_the_scan_finishes_and_then_saves_the_visible_rows() {
    let dir = temp_dir("saves");
    let target = dir.join("apps.csv");
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Chosen {
        path: target.clone(),
        format: ExportFormat::Csv,
    }));
    let door = Arc::new(Door::default());
    let mut inputs = inputs();
    inputs.store = behind(&door, Vec::new());
    let (window, apps) = start_patiently_with_dialog(inputs, dialog.clone());
    // The Store has not answered: the scan is still running.
    wait(&window, &apps, "the first rows", |w| rows(w).len() >= 2);
    assert!(
        !window.get_export_enabled(),
        "export stays disabled while the scan runs"
    );
    window.invoke_export_requested();
    assert_eq!(dialog.call_count(), 0, "no dialog while disabled");
    door.open();
    wait(&window, &apps, "the whole scan", |w| rows(w).len() == 4);
    assert!(window.get_export_enabled());
    window.set_search_text("alph".into());
    window.invoke_search_changed("alph".into());
    window.invoke_export_requested();
    assert_eq!(dialog.call_count(), 1);
    assert_eq!(window.get_export_note().as_str(), "Saved 1 app.");
    let bytes = std::fs::read(&target).expect("the export file");
    let text = String::from_utf8_lossy(&bytes).into_owned();
    assert!(text.contains("Alpha"), "{text}");
    assert!(!text.contains("Beta"), "only the visible row: {text}");
    assert_eq!(text.lines().count(), 2, "header plus one row");
}

#[test]
fn export_in_json_writes_numbers_and_nulls() {
    let dir = temp_dir("json");
    let target = dir.join("apps.json");
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Chosen {
        path: target.clone(),
        format: ExportFormat::Json,
    }));
    let (window, apps) = start_with_dialog(inputs(), dialog);
    wait(&window, &apps, "the whole scan", |w| rows(w).len() == 5);
    window.invoke_export_requested();
    let text = std::fs::read_to_string(&target).expect("the export file");
    assert!(text.contains(r#""size_bytes": 2000000000"#), "{text}");
    assert!(
        text.contains(r#""size_bytes": null"#),
        "unknown stays null: {text}"
    );
    assert!(text.contains(r#""source": "store""#), "{text}");
}

#[test]
fn a_failed_source_says_the_export_is_incomplete() {
    let dir = temp_dir("failed");
    let target = dir.join("apps.csv");
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Chosen {
        path: target.clone(),
        format: ExportFormat::Csv,
    }));
    let mut inputs = inputs();
    inputs.steam = Arc::new(|_| apps::types::ScanResult {
        apps: Vec::new(),
        problems: vec![apps::types::ScanProblem::new(
            "steam",
            "the whole source",
            "the source did not answer",
        )],
    });
    let (window, apps) = start_with_dialog(inputs, dialog);
    wait(&window, &apps, "the rows", |w| rows(w).len() == 5);
    window.invoke_export_requested();
    let note = window.get_export_note().to_string();
    assert!(note.contains("Saved 5 apps."), "{note}");
    assert!(note.contains("incomplete"), "{note}");
    assert!(note.contains("Steam"), "the failed source is named: {note}");
}

#[test]
fn a_stopped_scan_says_the_export_is_incomplete() {
    let dir = temp_dir("stopped");
    let target = dir.join("apps.csv");
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Chosen {
        path: target.clone(),
        format: ExportFormat::Csv,
    }));
    let door = Arc::new(Door::default());
    let mut inputs = inputs();
    inputs.store = behind(&door, Vec::new());
    let (window, apps) = start_patiently_with_dialog(inputs, dialog);
    wait(&window, &apps, "the first rows", |w| rows(w).len() >= 2);
    apps.cancel();
    wait(&window, &apps, "the stopped state", |w| {
        w.get_scan_state() == 4 && w.get_scan_message().contains("incomplete")
    });
    window.invoke_export_requested();
    let note = window.get_export_note().to_string();
    assert!(note.contains("incomplete"), "{note}");
    door.open();
}

#[test]
fn cancelling_the_dialog_does_nothing() {
    let dir = temp_dir("cancelled");
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Cancelled));
    let (window, apps) = start_with_dialog(inputs(), dialog.clone());
    wait(&window, &apps, "the whole scan", |w| rows(w).len() == 5);
    window.invoke_export_requested();
    assert_eq!(dialog.call_count(), 1);
    assert_eq!(window.get_export_note().as_str(), "");
    assert_eq!(
        std::fs::read_dir(&dir).expect("list").count(),
        0,
        "no file was written"
    );
}

#[test]
fn a_failed_write_says_why_in_plain_words() {
    let dir = temp_dir("bad-write");
    // A folder at the target's place: the writer refuses.
    let target = dir.join("apps.csv");
    std::fs::create_dir(&target).expect("make a folder in the way");
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Chosen {
        path: target,
        format: ExportFormat::Csv,
    }));
    let (window, apps) = start_with_dialog(inputs(), dialog);
    wait(&window, &apps, "the whole scan", |w| rows(w).len() == 5);
    window.invoke_export_requested();
    let note = window.get_export_note().to_string();
    assert!(note.contains("folder"), "{note}");
    assert!(!note.contains("Windows error"), "no raw error code: {note}");
}

#[test]
fn a_dialog_that_cannot_open_says_so() {
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Failed));
    let (window, apps) = start_with_dialog(inputs(), dialog);
    wait(&window, &apps, "the whole scan", |w| rows(w).len() == 5);
    window.invoke_export_requested();
    assert_eq!(
        window.get_export_note().as_str(),
        "The save dialog could not open. Try again."
    );
}

#[test]
fn export_by_keyboard_tabs_to_the_button_and_presses_it() {
    let dir = temp_dir("keyboard");
    let target = dir.join("apps.csv");
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Chosen {
        path: target.clone(),
        format: ExportFormat::Csv,
    }));
    let (window, apps) = start_with_dialog(inputs(), dialog.clone());
    wait(&window, &apps, "the whole scan", |w| rows(w).len() == 5);
    // Tab from the page: search, Filter, Scan again, Export.
    for _ in 0..4 {
        press(&window, Key::Tab);
    }
    press(&window, Key::Return);
    assert_eq!(dialog.call_count(), 1, "Return pressed Export list");
    assert!(target.exists(), "the export was written");
}

#[test]
fn an_app_found_only_by_a_cached_row_is_never_exported() {
    // `live_in_order` is the guard; this checks the shape it
    // protects: a cached-only ID in the visible order does
    // not appear in the export, even when it sorts first.
    let alpha = registry_app("a", "Alpha", Some(1));
    let live = vec![alpha.clone()];
    let ids: Vec<&str> = vec!["cached-only.pkg", alpha.id.as_str()];
    let exported = live_in_order(&live, &ids);
    assert_eq!(exported.len(), 1);
    assert_eq!(exported[0].id, alpha.id);
}

#[test]
fn a_known_and_unknown_size_export_as_number_and_null() {
    use upkeepme_core::export::{to_csv, to_json};
    let known = registry_app("a", "Alpha", Some(42));
    let unknown = registry_app("b", "Beta", None);
    let csv = String::from_utf8_lossy(&to_csv(&[known.clone(), unknown.clone()])).to_string();
    assert!(csv.contains(",42,registry,"));
    let json = to_json(&[known, unknown]);
    assert!(json.contains(r#""size_bytes": 42"#));
    assert!(json.contains(r#""size_bytes": null"#));
}

#[test]
fn each_common_failure_says_what_to_do_about_it() {
    let note = |code| {
        crate::export::write_failure_note(&safety::ExportError {
            operation: "write export",
            target: "apps.csv".to_owned(),
            detail: format!("Windows error {code}"),
            code: Some(code),
        })
    };
    assert!(note(32).contains("open in another program"), "{}", note(32));
    assert!(note(5).contains("read-only"), "{}", note(5));
    assert!(note(112).contains("full"), "{}", note(112));
    for code in [3, 5, 32, 112, 1234] {
        assert!(!note(code).contains("Windows error"));
    }
}

#[test]
fn a_new_scan_clears_the_last_export_note() {
    let dir = temp_dir("note");
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Chosen {
        path: dir.join("apps.csv"),
        format: ExportFormat::Csv,
    }));
    let (window, apps) = start_with_dialog(inputs(), dialog);
    assert!(!window.get_export_enabled(), "not before the first update");
    wait(&window, &apps, "the whole scan", |w| w.get_export_enabled());
    window.invoke_export_requested();
    assert!(window.get_export_note().contains("Saved"));
    window.invoke_rescan_requested();
    assert_eq!(window.get_export_note(), "");
}

#[test]
fn a_long_note_wraps_instead_of_widening_the_page() {
    let dialog = std::sync::Arc::new(FakeDialog::new(DialogOutcome::Cancelled));
    let (window, apps) = start_with_dialog(inputs(), dialog);
    window
        .window()
        .set_size(slint::LogicalSize::new(900.0, 600.0));
    wait(&window, &apps, "the whole scan", |w| rows(w).len() == 5);
    window.set_export_note(
        "Saved 5 apps. Some sources did not answer (the registry, Steam, Scoop, Chocolatey, \
         the Store, Windows Features), so the export is incomplete."
            .into(),
    );
    let button =
        i_slint_backend_testing::ElementHandle::find_by_accessible_label(&window, "Export list")
            .next()
            .expect("the button");
    let right = button.absolute_position().x + button.size().width;
    assert!(right <= 900.0, "the button ends at {right}");
}
