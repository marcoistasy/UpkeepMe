//! What must stay steady, and what must be said plainly, while
//! a scan fills the real Apps page. Fake scans only.

use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use apps::engine::icons::{IconImage, IconJob, IconLoader};
use apps::engine::sizes::FolderMeasurer;
use apps::engine::{ScanEngine, ScanInputs, ScanLimits, SourceFn};
use apps::types::ScanResult;
use slint::ComponentHandle;
use upkeepme_core::app::{App, AppSource, KnownOrUnknown};

use crate::MainWindow;
use crate::real_apps::RealApps;
use crate::real_tests::{found, inputs, other_app, registry_app, row_names, rows, start, wait};

/// A door a fake source waits behind until the test opens it.
#[derive(Default)]
struct Door {
    open: Mutex<bool>,
    changed: Condvar,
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

fn behind(door: &Arc<Door>, apps: Vec<App>) -> SourceFn {
    let door = Arc::clone(door);
    Arc::new(move |_| {
        door.wait();
        ScanResult {
            apps: apps.clone(),
            problems: Vec::new(),
        }
    })
}

/// Only the registry answers, until a test says otherwise.
fn registry_only(apps: Vec<App>) -> ScanInputs {
    let mut inputs = inputs();
    inputs.registry = found(apps);
    inputs.store = found(Vec::new());
    inputs.features = found(Vec::new());
    inputs.folders = Arc::new(|_, _| ScanResult::default());
    inputs
}

/// Like `start`, with time limits no closed door can reach.
fn start_patiently(inputs: ScanInputs) -> (MainWindow, Arc<RealApps>) {
    let (window, _) = start(registry_only(Vec::new()));
    let limits = ScanLimits {
        source: Duration::from_secs(60),
        update_interval: Duration::from_millis(10),
        ..ScanLimits::default()
    };
    let apps = RealApps::with_engine(&window, ScanEngine::new(inputs, limits));
    crate::real_apps::wire(&window, apps.clone());
    (window, apps)
}

fn position(window: &MainWindow, name: &str) -> i32 {
    row_names(window)
        .iter()
        .position(|row| row == name)
        .expect("the row is listed") as i32
}

/// Opens a row's details the way the page does.
fn open_details(window: &MainWindow, name: &str) {
    let at = position(window, name);
    window.invoke_cursor_moved(at);
    window.set_details_index(at);
    window.invoke_details_requested(at);
}

fn details_name(window: &MainWindow) -> Option<String> {
    let at = usize::try_from(window.get_details_index()).ok()?;
    row_names(window).get(at).cloned()
}

#[test]
fn open_details_stay_on_their_app_while_rows_arrive() {
    let door = Arc::new(Door::default());
    let mut inputs = registry_only(vec![
        registry_app("a", "Alpha", Some(300)),
        registry_app("b", "Beta", Some(100)),
    ]);
    let mut bigger = other_app(AppSource::Store, "store.big", "Bigger");
    bigger.size = registry_app("x", "x", Some(200)).size;
    inputs.store = behind(&door, vec![bigger]);
    let (window, apps) = start_patiently(inputs);
    wait(&window, &apps, "two rows", |w| rows(w).len() == 2);
    open_details(&window, "Beta");
    let scroll = window.get_scroll_request();
    door.open();
    wait(&window, &apps, "the third row", |w| rows(w).len() == 3);
    assert_eq!(row_names(&window), ["Alpha", "Bigger", "Beta"]);
    assert_eq!(details_name(&window).as_deref(), Some("Beta"));
    assert_eq!(
        window.get_scroll_request(),
        scroll,
        "arriving rows must not scroll the list"
    );
    // Sorting moves the row too.
    window.invoke_sort_requested(0);
    assert_eq!(row_names(&window)[0], "Beta");
    assert_eq!(details_name(&window).as_deref(), Some("Beta"));
}

#[test]
fn details_close_when_a_search_hides_their_app() {
    let (window, apps) = start(registry_only(vec![
        registry_app("a", "Alpha", Some(300)),
        registry_app("b", "Beta", Some(100)),
    ]));
    wait(&window, &apps, "the rows", |w| rows(w).len() == 2);
    open_details(&window, "Beta");
    let search = |text: &str| {
        window.set_search_text(text.into());
        window.invoke_search_changed(text.into());
    };
    search("alph");
    assert_eq!(window.get_details_index(), -1);
    search("");
    assert_eq!(window.get_details_index(), -1, "and do not reopen");
}

#[test]
fn the_page_says_it_is_looking_until_a_source_answers() {
    let door = Arc::new(Door::default());
    let mut inputs = registry_only(Vec::new());
    inputs.registry = behind(&door, vec![registry_app("a", "Alpha", Some(1))]);
    let (window, apps) = start_patiently(inputs);
    // Give the engine time to send its first, empty updates.
    for _ in 0..40 {
        apps.apply_pending(&window);
        assert_eq!(window.get_scan_state(), 0, "not 'No apps found'");
        std::thread::sleep(Duration::from_millis(5));
    }
    door.open();
    wait(&window, &apps, "the row", |w| rows(w).len() == 1);
    assert_eq!(window.get_scan_state(), 1);
}

#[test]
fn a_search_with_no_match_says_so_and_can_be_cleared() {
    let (window, apps) = start(registry_only(vec![registry_app("a", "Alpha", Some(1))]));
    wait(&window, &apps, "the row", |w| rows(w).len() == 1);
    window.set_search_text("zzz".into());
    window.invoke_search_changed("zzz".into());
    assert_eq!(
        window.get_scan_state(),
        3,
        "'No apps match', not 'No apps found'"
    );
    assert_eq!(window.get_scan_message(), "");
}

#[test]
fn an_unknown_date_or_size_is_never_treated_as_old_or_small() {
    let dated = |key: &str, name: &str, days: u64| {
        let mut app = registry_app(key, name, Some(5));
        app.install_date =
            KnownOrUnknown::known(std::time::UNIX_EPOCH + Duration::from_secs(days * 86_400));
        app
    };
    let (window, apps) = start(registry_only(vec![
        dated("o", "Older", 15_000),
        dated("n", "Newer", 20_300),
        registry_app("u", "Undated", None),
    ]));
    wait(&window, &apps, "the rows", |w| rows(w).len() == 3);
    window.invoke_sort_requested(1);
    assert_eq!(row_names(&window), ["Newer", "Older", "Undated"]);
    window.invoke_sort_requested(1);
    assert_eq!(row_names(&window), ["Older", "Newer", "Undated"]);
    window.set_filter_old(true);
    window.invoke_filter_changed();
    assert_eq!(row_names(&window), ["Older"]);
    window.set_filter_old(false);
    window.set_filter_small(true);
    window.invoke_filter_changed();
    assert_eq!(row_names(&window), ["Older", "Newer"]);
}

#[test]
fn a_row_that_did_not_change_is_not_replaced() {
    struct Icons;
    impl IconLoader for Icons {
        fn load(&self, _: &IconJob) -> Option<IconImage> {
            Some(IconImage {
                width: 1,
                height: 1,
                rgba: vec![1, 2, 3, 255],
            })
        }
    }
    let mut app = registry_app("a", "Alpha", Some(1));
    app.icon_source = KnownOrUnknown::known(r"C:\a.ico".to_owned());
    let mut inputs = registry_only(vec![app]);
    inputs.icons = Arc::new(Icons);
    let (window, apps) = start(inputs);
    wait(&window, &apps, "the icon", |w| {
        rows(w)
            .first()
            .is_some_and(|row| row.icon.size().width == 1)
    });
    let before = rows(&window);
    window.invoke_search_changed("".into());
    assert!(before == rows(&window), "the same icon must compare equal");
}

#[test]
fn the_tray_follows_sizes_that_arrive_after_ticking() {
    struct Slow(Arc<Door>);
    impl FolderMeasurer for Slow {
        fn measure(&self, _: &str, _: &dyn Fn() -> bool) -> Result<u64, String> {
            self.0.wait();
            Ok(5_000_000_000)
        }
    }
    let door = Arc::new(Door::default());
    let mut app = registry_app("a", "Alpha", None);
    app.install_folder = KnownOrUnknown::known(r"C:\Apps\Alpha".to_owned());
    let mut inputs = registry_only(vec![app]);
    inputs.measurer = Arc::new(Slow(Arc::clone(&door)));
    let (window, apps) = start_patiently(inputs);
    wait(&window, &apps, "the row", |w| rows(w).len() == 1);
    window.invoke_toggle_requested(0);
    let before = window.get_tray_size_text();
    door.open();
    wait(&window, &apps, "the size", |w| rows(w)[0].size != "Unknown");
    assert_ne!(window.get_tray_size_text(), before);
    assert_eq!(window.get_tray_size_text(), rows(&window)[0].size);
}

#[test]
fn hidden_entries_are_not_counted_until_they_are_shown() {
    let mut hidden = registry_app("s", "Runtime", Some(1));
    hidden.system_component = true;
    let (window, apps) = start(registry_only(vec![
        registry_app("a", "Alpha", Some(1)),
        hidden,
    ]));
    wait(&window, &apps, "the row", |w| rows(w).len() == 1);
    assert_eq!(window.get_total_count(), 1);
    assert_eq!(window.get_apps_figure(), "1");
}

#[test]
fn lock_and_settings_say_they_are_not_ready() {
    let mut app = registry_app("p", "Protected", Some(1));
    app.protected = true;
    let (window, apps) = start(registry_only(vec![app]));
    wait(&window, &apps, "the row", |w| rows(w).len() == 1);
    open_details(&window, "Protected");
    window.invoke_lock_requested(0);
    assert!(window.get_details_note().contains("next phase"));
    assert!(rows(&window)[0].locked);
    apps.mark_pages_not_ready(&window);
    window.set_page(-1);
    let shown = |name: &str| {
        i_slint_backend_testing::ElementHandle::find_by_element_type_name(&window, name).count()
    };
    assert_eq!(shown("SettingsPage"), 0, "no switches that do nothing");
    assert_eq!(shown("ScanNotice"), 1);
    let _ = window.window();
}
