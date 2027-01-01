//! What must stay steady, and what must be said plainly, while
//! a scan fills the real Apps page. Fake scans only.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use apps::engine::cache::Inventory;
use apps::engine::icons::{IconImage, IconJob, IconLoader};
use apps::engine::sizes::FolderMeasurer;
use apps::engine::{ScanEngine, ScanInputs, ScanLimits, SourceFn};
use apps::types::{ScanProblem, ScanResult};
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

// ---- Step 3h, part 2: missing results and unknown values ----

/// A source that gives nothing usable and one problem: the
/// engine marks it `Failed`, like a source that cannot be read.
fn failed_source(label: &'static str) -> SourceFn {
    Arc::new(move |_| ScanResult {
        apps: Vec::new(),
        problems: vec![ScanProblem::new(
            label,
            "the whole source",
            "the source did not answer",
        )],
    })
}

fn toggle_named(window: &MainWindow, name: &str) {
    window.invoke_toggle_requested(position(window, name));
}

fn is_selected(window: &MainWindow, name: &str) -> bool {
    rows(window)
        .into_iter()
        .find(|row| row.name == name)
        .is_some_and(|row| row.selected)
}

fn cursor_name(window: &MainWindow) -> Option<String> {
    let at = usize::try_from(window.get_cursor_index()).ok()?;
    row_names(window).get(at).cloned()
}

fn row_size(window: &MainWindow, name: &str) -> Option<String> {
    rows(window)
        .into_iter()
        .find(|row| row.name == name)
        .map(|row| row.size.to_string())
}

#[test]
fn one_failed_source_keeps_the_other_rows_and_names_the_source() {
    let mut inputs = registry_only(vec![
        registry_app("a", "Alpha", Some(300)),
        registry_app("b", "Beta", Some(100)),
    ]);
    inputs.steam = failed_source("steam");
    let (window, apps) = start(inputs);
    // State 4 is "Some apps may be missing". The rows and the
    // failure arrive in either order.
    wait(&window, &apps, "the rows and the failure", |w| {
        rows(w).len() == 2 && w.get_scan_state() == 4
    });
    let message = window.get_scan_message().to_string();
    assert!(
        message.contains("Steam"),
        "the failed source is named in plain words: {message}"
    );
    assert!(
        message.contains("Some results are missing"),
        "the notice says results are missing: {message}"
    );
    assert!(
        message.contains("Everything else is listed"),
        "the rows that did answer stay listed: {message}"
    );
    assert_eq!(row_names(&window), ["Alpha", "Beta"]);
}

#[test]
fn two_failed_sources_are_both_named() {
    let mut inputs = registry_only(vec![registry_app("a", "Alpha", Some(300))]);
    inputs.steam = failed_source("steam");
    inputs.scoop = failed_source("scoop");
    let (window, apps) = start(inputs);
    wait(&window, &apps, "the registry row", |w| rows(w).len() == 1);
    wait(&window, &apps, "both failures", |w| {
        w.get_scan_state() == 4 && w.get_scan_message().contains("Scoop")
    });
    let message = window.get_scan_message().to_string();
    assert!(message.contains("Steam"), "Steam is named: {message}");
    assert!(message.contains("Scoop"), "Scoop is named: {message}");
    assert_eq!(row_names(&window), ["Alpha"]);
}

#[test]
fn every_source_failed_says_so_and_names_every_source() {
    let mut inputs = registry_only(Vec::new());
    inputs.registry = failed_source("registry");
    inputs.steam = failed_source("steam");
    inputs.scoop = failed_source("scoop");
    inputs.chocolatey = failed_source("chocolatey");
    inputs.store = failed_source("store");
    inputs.features = failed_source("features");
    inputs.folders = Arc::new(|_, _| ScanResult {
        apps: Vec::new(),
        problems: vec![ScanProblem::new(
            "folder",
            "the whole source",
            "the source did not answer",
        )],
    });
    let (window, apps) = start(inputs);
    wait(&window, &apps, "the failed state", |w| {
        w.get_scan_state() == 5
    });
    let message = window.get_scan_message().to_string();
    for name in [
        "the registry",
        "Steam",
        "Scoop",
        "Chocolatey",
        "the Store",
        "Windows Features",
        "the folder scan",
    ] {
        assert!(message.contains(name), "{name} is named: {message}");
    }
    assert!(rows(&window).is_empty(), "no rows are invented");
}

#[test]
fn a_failed_source_is_named_even_while_a_search_has_no_match() {
    let mut inputs = registry_only(vec![registry_app("a", "Alpha", Some(300))]);
    inputs.steam = failed_source("steam");
    let (window, apps) = start(inputs);
    // The row and the failure arrive in either order.
    wait(&window, &apps, "the row and the failure", |w| {
        rows(w).len() == 1 && w.get_scan_state() == 4
    });
    window.set_search_text("zzz".into());
    window.invoke_search_changed("zzz".into());
    assert!(rows(&window).is_empty(), "the search itself hides the row");
    assert_eq!(
        window.get_scan_state(),
        4,
        "a failed source is not hidden behind 'No apps match'"
    );
    assert!(
        window.get_scan_message().contains("Steam"),
        "the failed source is named: {}",
        window.get_scan_message()
    );
}

#[test]
fn a_cancelled_scan_keeps_rows_found_so_far_and_says_the_list_is_incomplete() {
    let door = Arc::new(Door::default());
    let mut inputs = registry_only(vec![registry_app("a", "Alpha", Some(300))]);
    inputs.store = behind(&door, Vec::new());
    let (window, apps) = start_patiently(inputs);
    wait(&window, &apps, "the registry row", |w| rows(w).len() == 1);
    apps.cancel();
    wait(&window, &apps, "the cancelled state", |w| {
        w.get_scan_state() == 4 && w.get_scan_message().contains("incomplete")
    });
    assert_eq!(
        row_names(&window),
        ["Alpha"],
        "the rows found before the stop stay"
    );
    door.open();
}

#[test]
fn unknown_sizes_are_left_out_and_say_size_unknown_when_all_are_unknown() {
    let (window, apps) = start(registry_only(vec![
        registry_app("a", "Alpha", None),
        registry_app("b", "Beta", None),
    ]));
    wait(&window, &apps, "the rows", |w| rows(w).len() == 2);
    toggle_named(&window, "Alpha");
    toggle_named(&window, "Beta");
    assert_eq!(window.get_selected_count(), 2);
    assert_eq!(
        window.get_selected_summary().as_str(),
        "2 selected, Size unknown"
    );
    assert_eq!(window.get_tray_size_text().as_str(), "Size unknown");
    assert_eq!(
        window.get_review_total().as_str(),
        "Size unknown",
        "the Review total says the same"
    );
    assert!(!window.get_tray_size_text().contains("0 B"));
    assert!(!window.get_selected_summary().contains("0 B"));
}

#[test]
fn a_mixed_known_and_unknown_total_says_it_is_incomplete() {
    let (window, apps) = start(registry_only(vec![
        registry_app("a", "Alpha", Some(2_000_000_000)),
        registry_app("b", "Beta", None),
    ]));
    wait(&window, &apps, "the rows", |w| rows(w).len() == 2);
    toggle_named(&window, "Alpha");
    toggle_named(&window, "Beta");
    assert_eq!(
        window.get_tray_size_text().as_str(),
        "2.0 GB (total incomplete)",
        "only the known size is counted, and the total says so"
    );
    assert_eq!(
        window.get_selected_summary().as_str(),
        "2 selected, 2.0 GB (total incomplete)"
    );
}

#[test]
fn rescan_keeps_tick_focus_and_details_while_a_source_has_not_answered_yet() {
    let door = Arc::new(Door::default());
    let registry_calls = Arc::new(AtomicUsize::new(0));
    let store_calls = Arc::new(AtomicUsize::new(0));
    let mut inputs = registry_only(Vec::new());
    inputs.registry = {
        let calls = Arc::clone(&registry_calls);
        Arc::new(move |_| {
            let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
            ScanResult {
                apps: vec![
                    registry_app(
                        "a",
                        "Alpha",
                        if first { Some(300) } else { Some(500_000_000) },
                    ),
                    registry_app("b", "Beta", Some(100)),
                ],
                problems: Vec::new(),
            }
        })
    };
    // No saved list: this test must prove the live list itself
    // holds the row, not a cached copy of it.
    inputs.inventory = Arc::new(|| Inventory {
        registry: None,
        store: None,
    });
    inputs.store = {
        let calls = Arc::clone(&store_calls);
        let door = Arc::clone(&door);
        Arc::new(move |_| {
            // Only the rescan waits: the first scan answers at once.
            if calls.fetch_add(1, Ordering::SeqCst) != 0 {
                door.wait();
            }
            ScanResult {
                apps: vec![other_app(AppSource::Store, "store.big", "Bigger")],
                problems: Vec::new(),
            }
        })
    };
    let (window, apps) = start_patiently(inputs);
    wait(&window, &apps, "the first scan", |w| rows(w).len() == 3);
    toggle_named(&window, "Bigger");
    open_details(&window, "Bigger");
    assert_eq!(window.get_selected_count(), 1);
    assert_eq!(cursor_name(&window).as_deref(), Some("Bigger"));
    assert_eq!(details_name(&window).as_deref(), Some("Bigger"));

    apps.rescan(&window);
    // The second scan's registry rows are here (Alpha's size
    // changed), but the Store has not answered yet.
    wait(&window, &apps, "the second scan's registry rows", |w| {
        row_size(w, "Alpha").as_deref() == Some("500 MB")
    });
    assert!(
        row_names(&window).contains(&"Bigger".to_owned()),
        "the Store row stays while its source has not answered"
    );
    assert!(is_selected(&window, "Bigger"), "the tick stays on Bigger");
    assert_eq!(window.get_selected_count(), 1);
    assert_eq!(
        cursor_name(&window).as_deref(),
        Some("Bigger"),
        "the focus stays on Bigger"
    );
    assert_eq!(
        details_name(&window).as_deref(),
        Some("Bigger"),
        "the open details stay on Bigger"
    );

    door.open();
    wait(&window, &apps, "the second scan to finish", |w| {
        rows(w).len() == 3 && w.get_selected_count() == 1
    });
    assert!(
        is_selected(&window, "Bigger"),
        "the tick survives the rescan"
    );
    assert_eq!(cursor_name(&window).as_deref(), Some("Bigger"));
    assert_eq!(details_name(&window).as_deref(), Some("Bigger"));
}

#[test]
fn a_rescan_drops_the_tick_of_an_app_that_is_really_gone_once_it_finishes() {
    let door = Arc::new(Door::default());
    let registry_calls = Arc::new(AtomicUsize::new(0));
    let store_calls = Arc::new(AtomicUsize::new(0));
    let mut inputs = registry_only(Vec::new());
    inputs.registry = {
        let calls = Arc::clone(&registry_calls);
        Arc::new(move |_| {
            let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
            ScanResult {
                apps: if first {
                    vec![
                        registry_app("a", "Alpha", Some(300)),
                        registry_app("b", "Beta", Some(100)),
                    ]
                } else {
                    vec![registry_app("a", "Alpha", Some(500_000_000))]
                },
                problems: Vec::new(),
            }
        })
    };
    // No saved list, as in the rescan test above.
    inputs.inventory = Arc::new(|| Inventory {
        registry: None,
        store: None,
    });
    inputs.store = {
        let calls = Arc::clone(&store_calls);
        let door = Arc::clone(&door);
        Arc::new(move |_| {
            // Only the rescan waits: the first scan answers at once.
            if calls.fetch_add(1, Ordering::SeqCst) != 0 {
                door.wait();
            }
            ScanResult {
                apps: vec![other_app(AppSource::Store, "store.big", "Bigger")],
                problems: Vec::new(),
            }
        })
    };
    let (window, apps) = start_patiently(inputs);
    wait(&window, &apps, "the first scan", |w| rows(w).len() == 3);
    toggle_named(&window, "Beta");
    assert_eq!(window.get_selected_count(), 1);

    apps.rescan(&window);
    wait(&window, &apps, "the second scan's registry rows", |w| {
        row_size(w, "Alpha").as_deref() == Some("500 MB")
    });
    // The Store has not answered yet, so its row stays, even
    // though the registry has already answered without Beta.
    assert!(
        row_names(&window).contains(&"Bigger".to_owned()),
        "the Store row stays while its source has not answered"
    );

    door.open();
    wait(&window, &apps, "Beta to go once the scan finishes", |w| {
        row_names(w).len() == 2 && !row_names(w).contains(&"Beta".to_owned())
    });
    assert_eq!(window.get_selected_count(), 0, "the tick goes with Beta");
}

#[test]
fn a_second_rescan_before_the_first_answers_keeps_ticks_and_rows() {
    let door = Arc::new(Door::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let mut inputs = registry_only(Vec::new());
    inputs.inventory = Arc::new(|| Inventory {
        registry: None,
        store: None,
    });
    inputs.registry = {
        let (door, calls) = (Arc::clone(&door), Arc::clone(&calls));
        Arc::new(move |_| {
            // Only the first scan answers at once.
            if calls.fetch_add(1, Ordering::SeqCst) != 0 {
                door.wait();
            }
            ScanResult {
                apps: vec![registry_app("a", "Alpha", Some(300))],
                problems: Vec::new(),
            }
        })
    };
    let (window, apps) = start_patiently(inputs);
    wait(&window, &apps, "the first scan", |w| rows(w).len() == 1);
    toggle_named(&window, "Alpha");
    open_details(&window, "Alpha");
    for _ in 0..2 {
        apps.rescan(&window);
        // Let this scan's first, still empty updates arrive.
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(5));
            apps.apply_pending(&window);
        }
    }
    assert_eq!(row_names(&window), ["Alpha"], "the row stays listed");
    assert!(is_selected(&window, "Alpha"), "and ticked");
    assert_eq!(details_name(&window).as_deref(), Some("Alpha"));
    door.open();
}
