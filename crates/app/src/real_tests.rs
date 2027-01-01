//! Real Apps page tests, over a fake scan.
//!
//! Every test builds its own `ScanInputs` in memory: no test
//! calls `ScanInputs::for_this_pc()`, reads the registry or
//! starts a program. The fake scan goes through the real
//! `ScanEngine`, so updates arrive the way they do in the
//! app, and the page is driven through the real
//! `MainWindow` on the testing backend.
//!
//! The demo is untouched by all of this: `demo::wire` never
//! touches the engine, which `demo_never_builds_the_real_scan_inputs`
//! pins down by reading the demo sources.

use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use apps::engine::cache::{CacheStore, Inventory};
use apps::engine::icons::{IconImage, IconJob, IconLoader};
use apps::engine::sizes::{FolderMeasurer, SystemFolders};
use apps::engine::{ScanEngine, ScanInputs, ScanLimits, ScanUpdate};
use apps::types::{Clock, ScanResult};
use i_slint_backend_testing::init_no_event_loop;
use slint::{ComponentHandle, Model};
use upkeepme_core::app::{
    App, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource,
    SizeValue,
};

use crate::MainWindow;
use crate::real_apps::RealApps;

// ---- Fake scan inputs ----

pub(crate) struct MemoryCache {
    pub(crate) text: Mutex<Option<String>>,
}

impl CacheStore for MemoryCache {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.text.lock().unwrap().clone())
    }

    fn write(&self, text: &str) -> Result<(), String> {
        *self.text.lock().unwrap() = Some(text.to_owned());
        Ok(())
    }
}

struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000)
    }
}

struct FakeMeasurer;

impl FolderMeasurer for FakeMeasurer {
    fn measure(&self, _folder: &str, _: &dyn Fn() -> bool) -> Result<u64, String> {
        Ok(1234)
    }
}

struct FakeIcons;

impl IconLoader for FakeIcons {
    fn load(&self, _job: &IconJob) -> Option<IconImage> {
        None
    }
}

pub(crate) fn registry_app(key: &str, name: &str, size: Option<u64>) -> App {
    let mut app = App::from_registry_key(
        RegistryKeyRef {
            hive: RegistryHive::LocalMachine,
            view: RegistryView::View64,
            subkey: key.to_owned(),
        },
        KnownOrUnknown::known(name.to_owned()),
    );
    if let Some(bytes) = size {
        app.size = KnownOrUnknown::known(SizeValue {
            bytes,
            source: SizeSource::Registry,
        });
    }
    app.uninstall_command = KnownOrUnknown::known(format!("remove-{key}"));
    app
}

pub(crate) fn other_app(source: AppSource, id: &str, name: &str) -> App {
    App::from_source(source, id, KnownOrUnknown::known(name.to_owned()))
}

pub(crate) fn found(apps: Vec<App>) -> apps::engine::SourceFn {
    Arc::new(move |_| ScanResult {
        apps: apps.clone(),
        problems: Vec::new(),
    })
}

pub(crate) fn slow(delay: Duration, apps: Vec<App>) -> apps::engine::SourceFn {
    Arc::new(move |_| {
        std::thread::sleep(delay);
        ScanResult {
            apps: apps.clone(),
            problems: Vec::new(),
        }
    })
}

pub(crate) fn inputs() -> ScanInputs {
    ScanInputs {
        registry: found(vec![
            registry_app("a", "Alpha", Some(2_000_000_000)),
            registry_app("b", "Beta", None),
        ]),
        steam: found(Vec::new()),
        scoop: found(Vec::new()),
        chocolatey: found(Vec::new()),
        store: found(vec![other_app(AppSource::Store, "store.pkg", "Storefront")]),
        features: found(vec![other_app(
            AppSource::WindowsFeature,
            "feature.x",
            "Feature X",
        )]),
        details: Arc::new(|_, _| Default::default()),
        folders: Arc::new(|_, _| ScanResult {
            apps: vec![other_app(
                AppSource::Unregistered,
                r"C:\Apps\Loose",
                "Loose",
            )],
            problems: Vec::new(),
        }),
        inventory: Arc::new(|| Inventory {
            registry: Some(Vec::new()),
            store: Some(Vec::new()),
        }),
        measurer: Arc::new(FakeMeasurer),
        icons: Arc::new(FakeIcons),
        cache: Arc::new(MemoryCache {
            text: Mutex::new(None),
        }),
        clock: Arc::new(FixedClock),
        system_folders: SystemFolders::default(),
    }
}

pub(crate) fn quick_limits() -> ScanLimits {
    ScanLimits {
        source: Duration::from_millis(1500),
        features: Duration::from_millis(1500),
        folders: Duration::from_millis(1500),
        background_stall: Duration::from_millis(1500),
        update_interval: Duration::from_millis(10),
        ..ScanLimits::default()
    }
}

/// 1,000 invented apps, split over the quick sources, for the
/// "updates arrive while the user works" test.
pub(crate) fn thousand_inputs() -> ScanInputs {
    let make = |start: usize, count: usize| -> Vec<App> {
        (start..start + count)
            .map(|i| {
                let mut app =
                    registry_app(&format!("k{i}"), &format!("App {i:04}"), Some(i as u64));
                app.install_date =
                    KnownOrUnknown::known(UNIX_EPOCH + Duration::from_secs((i as u64) * 86_400));
                app
            })
            .collect()
    };
    let mut inputs = inputs();
    inputs.registry = slow(Duration::from_millis(20), make(0, 300));
    inputs.steam = slow(Duration::from_millis(60), make(300, 300));
    inputs.scoop = slow(Duration::from_millis(120), make(600, 300));
    inputs.store = slow(Duration::from_millis(180), make(900, 100));
    inputs.features = slow(Duration::from_millis(200), Vec::new());
    inputs.folders = Arc::new(|_, _| ScanResult::default());
    inputs
}

fn window() -> MainWindow {
    thread_local!(static BACKEND: () = init_no_event_loop());
    BACKEND.with(|_| ());
    let window = MainWindow::new().expect("the window builds");
    window
        .window()
        .set_size(slint::LogicalSize::new(1180.0, 760.0));
    window.show().expect("the window shows");
    window
}

pub(crate) fn rows(window: &MainWindow) -> Vec<crate::AppRecord> {
    window.get_apps().iter().collect()
}

pub(crate) fn row_names(window: &MainWindow) -> Vec<String> {
    rows(window)
        .iter()
        .map(|row| row.name.to_string())
        .collect()
}

pub(crate) fn wait(
    window: &MainWindow,
    apps: &Arc<RealApps>,
    what: &str,
    done: impl Fn(&MainWindow) -> bool,
) {
    // The engine's merge is quadratic in the number of rows, so a
    // 1,000-app scan takes seconds in a debug build. Give it room.
    for _ in 0..4000 {
        apps.apply_pending(window);
        if done(window) {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        i_slint_backend_testing::mock_elapsed_time(Duration::from_millis(10));
        let _ = i_slint_backend_testing::ElementHandle::find_by_element_type_name(window, "AppRow")
            .count();
    }
    panic!("never happened: {what}");
}

pub(crate) fn start(inputs: ScanInputs) -> (MainWindow, Arc<RealApps>) {
    let window = window();
    let engine = ScanEngine::new(inputs, quick_limits());
    let apps = RealApps::with_engine(&window, engine);
    crate::real_apps::wire(&window, apps.clone());
    (window, apps)
}

// ---- 1. Demo never builds the real inputs ----

#[test]
fn demo_never_builds_the_real_scan_inputs() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for name in [
        "demo.rs",
        "demo_apps.rs",
        "demo_clean.rs",
        "demo_home.rs",
        "demo_installers.rs",
        "demo_review.rs",
        "demo_run.rs",
        "demo_settings.rs",
        "demo_startup.rs",
        "demo_storage.rs",
        "demo_tuneup.rs",
        "demo_state.rs",
        "keyboard_tests.rs",
        "page_tests.rs",
        "basket.rs",
        // The Review controller takes its `Outside` from a
        // factory; it must not build one itself.
        "real_review.rs",
    ] {
        let text = std::fs::read_to_string(dir.join(name)).expect("demo source");
        assert!(
            !text.contains("for_this_pc")
                && !text.contains("ScanInputs")
                && !text.contains("ThisPc"),
            "{name} must not build the real scan inputs or a real Outside"
        );
    }
    // `ThisPc::new()` is supplied only by `RealApps::start`,
    // in `real_apps.rs`; no other source file builds it.
    let builders: Vec<String> = std::fs::read_dir(&dir)
        .expect("the source folder")
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "rs"))
        // Test files name the rule; only production code builds it.
        .filter(|entry| !entry.file_name().to_string_lossy().ends_with("_tests.rs"))
        .filter(|entry| {
            std::fs::read_to_string(entry.path()).is_ok_and(|text| text.contains("ThisPc::new"))
        })
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(
        builders,
        ["real_apps.rs"],
        "only RealApps::start may build the real Outside"
    );
}

#[test]
fn the_real_path_is_the_only_one_that_builds_the_engine() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let main = std::fs::read_to_string(dir.join("main.rs")).expect("main");
    // `RealApps::start` builds `ScanEngine::for_this_pc()`, so it
    // may only appear after the `} else {` that splits demo from
    // real. A call inside the demo branch is the bug this test
    // exists to catch.
    let demo_end = main.find("} else {").expect("main splits demo from real");
    assert!(
        !main[..demo_end].contains("RealApps::start"),
        "the demo branch must not build the real engine"
    );
    assert!(
        main[demo_end..].contains("RealApps::start"),
        "the non-demo path builds the real Apps page"
    );
    // `ScanEngine::for_this_pc` is reached only from
    // `RealApps::start`, which `main` calls only when `--demo`
    // is absent.
    let real = std::fs::read_to_string(dir.join("real_apps.rs")).expect("real_apps");
    assert!(real.contains("ScanEngine::for_this_pc"));
    // The doc comment names `demo::wire_apps`; the call form is
    // what matters, and the real page never calls it.
    assert!(!real.contains("demo::wire("));
    assert!(!real.contains("DemoState"));
}

// ---- 2. The real page shows real apps ----

#[test]
fn the_real_page_shows_the_scan_rows() {
    let (window, apps) = start(inputs());
    wait(&window, &apps, "the first rows", |window| {
        rows(window).len() >= 2
    });
    wait(&window, &apps, "the whole scan", |window| {
        rows(window).len() == 5
    });
    // The default sort is largest first, with an unknown size
    // last: Alpha (2 GB), then the unknown sizes.
    let names = row_names(&window);
    assert_eq!(names[0], "Alpha");
    assert!(names.contains(&"Beta".to_owned()));
    assert!(names.contains(&"Storefront".to_owned()));
    assert!(names.contains(&"Feature X".to_owned()));
    assert!(names.contains(&"Loose".to_owned()));
    assert_eq!(window.get_total_count(), 5);
    assert_eq!(window.get_scan_state(), 1);
    let beta = rows(&window)
        .into_iter()
        .find(|row| row.name == "Beta")
        .expect("Beta");
    assert_eq!(
        beta.size.as_str(),
        "Unknown",
        "an unknown size says Unknown"
    );
    assert_eq!(beta.installed.as_str(), "Unknown");
}

#[test]
fn the_real_page_searches_and_sorts_like_the_demo() {
    let (window, apps) = start(inputs());
    wait(&window, &apps, "the rows", |window| rows(window).len() == 5);
    window.set_search_text("alph".into());
    window.invoke_search_changed("alph".into());
    assert_eq!(row_names(&window), ["Alpha"]);
    window.set_search_text("".into());
    window.invoke_search_changed("".into());
    assert_eq!(row_names(&window).len(), 5);
    window.invoke_sort_requested(2);
    assert_eq!(row_names(&window)[0], "Storefront", "name, Z to A first");
    window.invoke_sort_requested(2);
    assert_eq!(row_names(&window)[0], "Alpha", "then A to Z");
}

// ---- 3. Generation drops stale updates ----

#[test]
fn stale_updates_are_dropped_by_generation() {
    // A first scan, then a second that starts while the first
    // has updates queued. The window must only ever show the
    // second scan's rows. The registry answers "Old Scan"
    // once, then "Alpha" from then on.
    let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let registry = {
        let calls = Arc::clone(&calls);
        Arc::new(move |_: &apps::engine::Cancel| {
            let first = calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) == 0;
            std::thread::sleep(Duration::from_millis(120));
            ScanResult {
                apps: if first {
                    vec![registry_app("old", "Old Scan", Some(1))]
                } else {
                    vec![registry_app("a", "Alpha", Some(1))]
                },
                problems: Vec::new(),
            }
        }) as apps::engine::SourceFn
    };
    let mut first = inputs();
    first.registry = registry;
    let (window, apps) = start(first);
    wait(&window, &apps, "the first scan's rows", |window| {
        row_names(window).contains(&"Old Scan".to_owned())
    });
    apps.rescan(&window);
    wait(&window, &apps, "the second scan's rows", |window| {
        row_names(window).contains(&"Alpha".to_owned())
    });
    assert!(!row_names(&window).contains(&"Old Scan".to_owned()));
    assert_eq!(window.get_scan_state(), 1);
}

#[test]
fn deliver_drops_an_update_from_an_old_generation() {
    // The UI-thread delivery, called directly (as it is from
    // the event loop, not from inside the engine's sink):
    // an update from generation 0 must not change anything,
    // because the engine has moved past it.
    let (window, apps) = start(inputs());
    wait(&window, &apps, "the rows", |window| rows(window).len() == 5);
    let mut stale = ScanUpdate {
        apps: Some(Arc::new(vec![registry_app("z", "Stale", Some(1))])),
        ..ScanUpdate::default()
    };
    stale.generation = 0;
    apps.apply_checked(&window, &stale);
    assert_eq!(window.get_total_count(), 5);
    assert!(!row_names(&window).contains(&"Stale".to_owned()));
}

// ---- 4. Saved rows are shown but not tickable ----

#[test]
fn cached_rows_show_but_cannot_be_ticked_until_live() {
    let inventory = Inventory {
        registry: Some(Vec::new()),
        store: Some(Vec::new()),
    };
    let fingerprint = inventory.fingerprint().expect("a fingerprint");
    let saved = apps::engine::cache::encode(
        &[registry_app("a", "Alpha", Some(1))],
        &fingerprint,
        UNIX_EPOCH + Duration::from_secs(1_800_000_000),
    );
    let mut inputs = inputs();
    inputs.registry = slow(
        Duration::from_millis(120),
        vec![registry_app("a", "Alpha", Some(1))],
    );
    inputs.inventory = Arc::new(move || inventory.clone());
    inputs.cache = Arc::new(MemoryCache {
        text: Mutex::new(Some(saved)),
    });
    let (window, apps) = start(inputs);
    wait(&window, &apps, "the saved row", |window| {
        rows(window)
            .iter()
            .any(|row| row.name == "Alpha" && !row.enabled)
    });
    // Ticking a saved row does nothing.
    window.invoke_toggle_requested(0);
    assert_eq!(window.get_selected_count(), 0);
    // Once the live row arrives, the same ID is tickable.
    wait(&window, &apps, "the live row", |window| {
        rows(window)
            .iter()
            .any(|row| row.name == "Alpha" && row.enabled)
    });
    window.invoke_toggle_requested(0);
    assert_eq!(window.get_selected_count(), 1);
}

// ---- 5. Focus, ticks and scroll survive updates ----

#[test]
fn the_engine_alone_delivers_thousand() {
    let started = std::time::Instant::now();
    let engine = ScanEngine::new(thousand_inputs(), quick_limits());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen2 = Arc::clone(&seen);
    let t0 = std::time::Instant::now();
    let generation = engine.start(Arc::new(move |update| {
        seen2.lock().unwrap().push(format!(
            "{:?} gen={} apps={:?} outcome={:?} sources={:?}",
            t0.elapsed(),
            update.generation,
            update.apps.as_ref().map(|a| a.len()),
            update.outcome,
            update
                .sources
                .iter()
                .map(|(s, state)| format!("{s:?}={state:?}"))
                .collect::<Vec<_>>()
        ));
    }));
    for _ in 0..2000 {
        if seen
            .lock()
            .unwrap()
            .iter()
            .any(|line| line.contains("Complete"))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let seen = seen.lock().unwrap().clone();
    println!("updates in {:?}:\n{}", started.elapsed(), seen.join("\n"));
    let last = seen.last().expect("at least one update");
    assert!(
        last.contains("apps=Some(1000)"),
        "the engine delivers all 1000, last was {last}"
    );
    let _ = generation;
}

#[test]
fn engine_merges_registry_then_scoop() {
    let mut inputs = inputs();
    inputs.registry = slow(
        Duration::from_millis(20),
        vec![registry_app("a", "Alpha", Some(1))],
    );
    inputs.scoop = slow(
        Duration::from_millis(60),
        vec![other_app(AppSource::Scoop, "scoop x", "Scoop App")],
    );
    inputs.steam = found(Vec::new());
    inputs.chocolatey = found(Vec::new());
    inputs.store = found(Vec::new());
    inputs.features = found(Vec::new());
    inputs.folders = Arc::new(|_, _| ScanResult::default());
    let engine = ScanEngine::new(inputs, quick_limits());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen2 = Arc::clone(&seen);
    engine.start(Arc::new(move |update| {
        seen2
            .lock()
            .unwrap()
            .push((update.apps.as_ref().map(|a| a.len()), update.outcome));
    }));
    for _ in 0..100 {
        if seen.lock().unwrap().iter().any(|(_, o)| o.is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let seen = seen.lock().unwrap().clone();
    println!("updates: {seen:?}");
    assert_eq!(
        seen.iter().rev().find_map(|(count, _)| *count),
        Some(2),
        "registry and scoop both merge"
    );
}

#[test]
fn engine_merges_registry_then_store() {
    let mut inputs = inputs();
    inputs.registry = slow(
        Duration::from_millis(20),
        vec![registry_app("a", "Alpha", Some(1))],
    );
    inputs.store = slow(
        Duration::from_millis(60),
        vec![other_app(AppSource::Store, "store.pkg", "Store App")],
    );
    inputs.steam = found(Vec::new());
    inputs.scoop = found(Vec::new());
    inputs.chocolatey = found(Vec::new());
    inputs.features = found(Vec::new());
    inputs.folders = Arc::new(|_, _| ScanResult::default());
    let engine = ScanEngine::new(inputs, quick_limits());
    let seen = Arc::new(Mutex::new(Vec::new()));
    let seen2 = Arc::clone(&seen);
    engine.start(Arc::new(move |update| {
        seen2
            .lock()
            .unwrap()
            .push((update.apps.as_ref().map(|a| a.len()), update.outcome));
    }));
    for _ in 0..100 {
        if seen.lock().unwrap().iter().any(|(_, o)| o.is_some()) {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let seen = seen.lock().unwrap().clone();
    println!("updates: {seen:?}");
    assert_eq!(seen.iter().rev().find_map(|(count, _)| *count), Some(2));
}

#[test]
fn focus_and_ticks_survive_rows_arriving() {
    let (window, apps) = start(thousand_inputs());
    wait(&window, &apps, "the first 300", |window| {
        rows(window).len() == 300
    });
    // Tick one app and move the focus to another, then let the
    // rest of the scan arrive. The size sort reorders the list,
    // so the test follows the apps by name, never by position.
    let ticked_name = rows(&window)[3].name.to_string();
    let focused_name = rows(&window)[5].name.to_string();
    window.invoke_toggle_requested(3);
    window.invoke_cursor_moved(5);
    assert_eq!(window.get_cursor_index(), 5);
    wait(&window, &apps, "the whole scan", |window| {
        rows(window).len() == 1000
    });
    let ticked: Vec<String> = rows(&window)
        .iter()
        .filter(|row| row.selected)
        .map(|row| row.name.to_string())
        .collect();
    assert_eq!(ticked, vec![ticked_name], "the tick stays on the same app");
    assert_eq!(
        rows(&window)[window.get_cursor_index() as usize]
            .name
            .as_str(),
        focused_name,
        "the focus stays on the same app"
    );
}

#[test]
fn typing_in_search_keeps_focus_and_ticks_while_updates_arrive() {
    let (window, apps) = start(thousand_inputs());
    wait(&window, &apps, "the first 300", |window| {
        rows(window).len() == 300
    });
    window.invoke_toggle_requested(0);
    // Type while the rest arrives.
    for text in ["a", "ap", "app"] {
        window.set_search_text(text.into());
        window.invoke_search_changed(text.into());
    }
    wait(&window, &apps, "the whole scan", |window| {
        window.get_total_count() == 1000
    });
    assert_eq!(window.get_selected_count(), 1, "the tick survives");
    assert_eq!(window.get_search_text(), "app");
    assert!(rows(&window).iter().all(|row| row.name.contains("App")));
}

// ---- 6. Protected, updates and system components ----

#[test]
fn protected_rows_have_a_lock_and_cannot_be_ticked() {
    let mut inputs = inputs();
    inputs.registry = found(vec![registry_app("a", "Alpha", Some(1)), {
        let mut app = registry_app("p", "Protected App", Some(1));
        app.protected = true;
        app
    }]);
    let (window, apps) = start(inputs);
    wait(&window, &apps, "the rows", |window| rows(window).len() >= 2);
    let protected = rows(&window)
        .into_iter()
        .find(|row| row.name == "Protected App")
        .expect("the protected row");
    assert!(protected.locked);
    assert!(!protected.enabled);
    assert_eq!(protected.tag.as_str(), "Locked");
    let at = rows(&window)
        .iter()
        .position(|row| row.name == "Protected App")
        .expect("the position");
    window.invoke_toggle_requested(at as i32);
    assert_eq!(window.get_selected_count(), 0);
}

#[test]
fn select_all_state_reaches_one_with_a_protected_row_visible() {
    // The header box must read as fully selected once every
    // tickable row is ticked, even though the protected row
    // can never be ticked: comparing the total ticked count
    // with the visible row count left it on partial, so a
    // second click selected again instead of deselecting.
    let mut inputs = inputs();
    inputs.registry = found(vec![
        registry_app("a", "Alpha", Some(1)),
        registry_app("b", "Beta", None),
        {
            let mut app = registry_app("p", "Protected App", Some(1));
            app.protected = true;
            app
        },
    ]);
    let (window, apps) = start(inputs);
    wait(&window, &apps, "the rows", |window| rows(window).len() == 6);
    assert_eq!(window.get_select_all_state(), 0);
    window.invoke_select_all_requested();
    assert_eq!(window.get_selected_count(), 5, "every tickable row");
    assert_eq!(window.get_select_all_state(), 1);
    // The header box's second click sends clear-requested.
    window.invoke_clear_requested();
    assert_eq!(window.get_selected_count(), 0);
    assert_eq!(window.get_select_all_state(), 0);
}

#[test]
fn updates_and_system_items_are_hidden_until_the_system_filter_is_on() {
    let mut inputs = inputs();
    inputs.registry = found(vec![
        registry_app("a", "Alpha", Some(1)),
        {
            let mut app = registry_app("u", "Update App", Some(1));
            app.is_update = true;
            app
        },
        {
            let mut app = registry_app("s", "System Thing", Some(1));
            app.system_component = true;
            app
        },
    ]);
    // Only the registry answers, so the visible count is the
    // registry's alone.
    inputs.steam = found(Vec::new());
    inputs.scoop = found(Vec::new());
    inputs.chocolatey = found(Vec::new());
    inputs.store = found(Vec::new());
    inputs.features = found(Vec::new());
    inputs.folders = Arc::new(|_, _| ScanResult::default());
    let (window, apps) = start(inputs);
    wait(&window, &apps, "the rows", |window| rows(window).len() == 1);
    assert_eq!(row_names(&window), ["Alpha"]);
    window.set_filter_system(true);
    window.invoke_filter_changed();
    let names = row_names(&window);
    assert!(names.contains(&"Update App".to_owned()));
    assert!(names.contains(&"System Thing".to_owned()));
}

// ---- 7. Real apps can be ticked but never run ----

#[test]
fn real_apps_tick_but_uninstall_is_refused() {
    let (window, apps) = start(inputs());
    wait(&window, &apps, "the rows", |window| rows(window).len() == 5);
    window.invoke_toggle_requested(0);
    assert_eq!(window.get_selected_count(), 1);
    assert!(window.get_tray_mode());
    assert_eq!(
        window.get_review_run_label().as_str(),
        "Uninstalling is not switched on yet"
    );
    assert!(!window.get_review_run_enabled());
    assert!(!window.get_review_restore_point_shown());
    assert_eq!(
        window.get_uninstall_items().row_count(),
        0,
        "no run list is built"
    );
    window.invoke_review_requested();
    assert!(window.get_review_shown());
    window.invoke_review_run_requested();
    assert!(!window.get_run_shown(), "no path leads to a run");
    apps.review_run(&window);
    assert!(!window.get_run_shown());
}

#[test]
fn a_tried_feature_marks_the_window_title() {
    let window = window();
    window.set_window_title(crate::allowed::window_title(&[]).into());
    assert_eq!(window.get_window_title().as_str(), "UpkeepMe");
    window.set_window_title(
        crate::allowed::window_title(&[crate::allowed::Feature::Uninstall]).into(),
    );
    assert_eq!(
        window.get_window_title().as_str(),
        "UpkeepMe (testing: uninstall)"
    );
}

#[test]
fn the_other_pages_say_not_ready_without_demo() {
    let (window, apps) = start(inputs());
    apps.mark_pages_not_ready(&window);
    let view = window.get_page_view();
    assert_eq!(view.scan.state, 5);
    assert_eq!(view.scan.title.as_str(), "Not ready yet");
    assert!(view.scan.action.is_empty());
    assert_eq!(window.get_home_view().headline.as_str(), "Not ready yet");
}
