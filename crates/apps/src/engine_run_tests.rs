//! Tests for the rest of a scan: cancelling, starting again,
//! sizes, icons, the saved list, and this PC's real time.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use upkeepme_core::app::{App, AppSource, KnownOrUnknown, SizeSource};

use crate::engine::cache::{CacheStore, Inventory};
use crate::engine::icons::{IconImage, IconJob};
use crate::engine::sizes::FolderMeasurer;
use crate::engine::{ScanEngine, ScanInputs, ScanLimits, ScanOutcome};
use crate::engine_fakes_tests::*;
use crate::types::ScanResult;

// ---- Cancelling and starting again ----

#[test]
fn nothing_from_an_older_scan_arrives_after_a_new_one_starts() {
    let door = Arc::new(Door::default());
    let calls = Arc::new(AtomicUsize::new(0));
    let entered = Arc::new(AtomicBool::new(false));
    let mut inputs = inputs();
    inputs.registry = {
        let (door, calls, entered) = (Arc::clone(&door), Arc::clone(&calls), Arc::clone(&entered));
        Arc::new(move |_| {
            entered.store(true, Ordering::SeqCst);
            // Only the first scan waits.
            let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
            if first {
                door.wait();
            }
            let name = if first { "Old" } else { "New" };
            ScanResult {
                apps: vec![registry_app("a", name, None)],
                problems: Vec::new(),
            }
        })
    };
    let engine = ScanEngine::new(inputs, quick_limits());
    let log = Log::default();
    let old = engine.start(log.sink());
    log.wait("the first update", |updates| !updates.is_empty());
    // `start` only spawns the coordinator thread, so the
    // first worker may not have run yet. Wait until it has
    // entered (and is blocked on the door) before starting
    // the second scan, or the two workers race for the
    // first call and the new scan gets the door-blocked one.
    let deadline = Instant::now() + Duration::from_secs(10);
    while !entered.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the first worker never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    let new = engine.start(log.sink());
    let seen = log.times().len();
    assert_eq!((old, new, engine.generation()), (1, 2, 2));
    log.finished(new);
    door.open();
    std::thread::sleep(Duration::from_millis(150));
    let updates = log.wait("nothing", |_| true);
    assert!(
        updates[seen..]
            .iter()
            .all(|update| update.generation == new)
    );
    assert!(app_names(&updates).contains(&"New".to_owned()));
    assert!(!app_names(&updates).contains(&"Old".to_owned()));
}

#[test]
fn cancelling_midway_ends_quickly_and_keeps_what_was_found() {
    let door = Arc::new(Door::default());
    let cache = Arc::new(MemoryCache::default());
    let mut inputs = inputs();
    inputs.store = behind(&door, Vec::new());
    inputs.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    let engine = ScanEngine::new(inputs, ScanLimits::default());
    let log = Log::default();
    let generation = engine.start(log.sink());
    log.wait("the first rows", |updates| !last_apps(updates).is_empty());
    let cancelled = Instant::now();
    engine.cancel();
    let updates = log.finished(generation);
    assert!(cancelled.elapsed() < Duration::from_secs(2));
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Cancelled)
    );
    assert_eq!(app_names(&updates)[..2], ["Alpha", "Beta"]);
    let count = log.times().len();
    door.open();
    std::thread::sleep(Duration::from_millis(250));
    assert_eq!(log.times().len(), count, "nothing after the last update");
    assert_eq!(cache.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn cancelling_reaches_a_running_measurement_and_folder_scan() {
    struct Patient(Arc<AtomicBool>);
    impl FolderMeasurer for Patient {
        fn measure(&self, _: &str, cancelled: &dyn Fn() -> bool) -> Result<u64, String> {
            while !cancelled() {
                std::thread::sleep(Duration::from_millis(5));
            }
            self.0.store(true, Ordering::SeqCst);
            Err("cancelled".to_owned())
        }
    }
    let told = Arc::new(AtomicBool::new(false));
    let mut inputs = inputs();
    inputs.measurer = Arc::new(Patient(Arc::clone(&told)));
    let engine = ScanEngine::new(inputs, ScanLimits::default());
    let log = Log::default();
    let generation = engine.start(log.sink());
    log.wait("measuring", |updates| {
        updates.last().is_some_and(|update| update.sizes_left > 0)
    });
    engine.cancel();
    log.finished(generation);
    let deadline = Instant::now() + Duration::from_secs(5);
    while !told.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the worker was never told");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn updates_keep_to_ten_a_second() {
    let mut inputs = inputs();
    inputs.registry = found(
        (0..60)
            .map(|n| {
                registry_app(
                    &format!("k{n}"),
                    &format!("App {n}"),
                    Some(&format!(r"C:\Apps\A{n}")),
                )
            })
            .collect(),
    );
    inputs.measurer = Arc::new(FakeMeasurer(|_: &str| {
        std::thread::sleep(Duration::from_millis(15));
        Ok(5)
    }));
    let engine = ScanEngine::new(inputs, ScanLimits::default());
    let log = Log::default();
    let generation = engine.start(log.sink());
    let updates = log.finished(generation);
    let times = log.times();
    assert!(updates.len() >= 4, "sizes must arrive in several updates");
    // Judged over the whole scan, because one arrival can be
    // late on a busy PC and shorten the gap after it.
    let took = times[times.len() - 1].duration_since(times[0]);
    let least = Duration::from_millis(100 * (times.len() as u64 - 1));
    assert!(
        took + Duration::from_millis(50) >= least,
        "{} in {took:?}",
        times.len()
    );
}

#[test]
fn the_last_update_keeps_to_the_same_pace() {
    let limits = ScanLimits {
        update_interval: Duration::from_millis(800),
        ..quick_limits()
    };
    let engine = ScanEngine::new(inputs(), limits);
    let log = Log::default();
    let generation = engine.start(log.sink());
    log.finished(generation);
    let times = log.times();
    let took = times[times.len() - 1].duration_since(times[0]);
    assert!(times.len() >= 2);
    assert!(took >= Duration::from_millis(600), "{took:?}");
}

#[test]
fn cancelling_before_any_source_answers_still_ends_cancelled() {
    let door = Arc::new(Door::default());
    let mut inputs = inputs();
    inputs.registry = behind(&door, Vec::new());
    inputs.steam = behind(&door, Vec::new());
    inputs.scoop = behind(&door, Vec::new());
    inputs.store = behind(&door, Vec::new());
    inputs.features = behind(&door, Vec::new());
    inputs.folders = Arc::new(|_, _| ScanResult::default());
    let engine = ScanEngine::new(inputs, quick_limits());
    let log = Log::default();
    let generation = engine.start(log.sink());
    engine.cancel();
    let updates = log.finished(generation);
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Cancelled)
    );
    door.open();
}

#[test]
fn cancelling_during_the_details_stage_ends_cancelled() {
    let door = Arc::new(Door::default());
    let entered = Arc::new(AtomicBool::new(false));
    let mut inputs = inputs();
    inputs.details = {
        let (door, entered) = (Arc::clone(&door), Arc::clone(&entered));
        Arc::new(move |_, _| {
            entered.store(true, Ordering::SeqCst);
            door.wait();
            Default::default()
        })
    };
    let cache = Arc::new(MemoryCache::default());
    inputs.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    let engine = ScanEngine::new(inputs, ScanLimits::default());
    let log = Log::default();
    let generation = engine.start(log.sink());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !entered.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the details stage never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    engine.cancel();
    let updates = log.finished(generation);
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Cancelled)
    );
    assert_eq!(cache.writes.load(Ordering::SeqCst), 0);
    door.open();
}

#[test]
fn cancelling_during_the_folder_scan_ends_cancelled() {
    let door = Arc::new(Door::default());
    let entered = Arc::new(AtomicBool::new(false));
    let mut inputs = inputs();
    inputs.folders = {
        let (door, entered) = (Arc::clone(&door), Arc::clone(&entered));
        Arc::new(move |_, _| {
            entered.store(true, Ordering::SeqCst);
            door.wait();
            ScanResult::default()
        })
    };
    let cache = Arc::new(MemoryCache::default());
    inputs.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    let engine = ScanEngine::new(inputs, ScanLimits::default());
    let log = Log::default();
    let generation = engine.start(log.sink());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !entered.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "the folder scan never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    engine.cancel();
    let updates = log.finished(generation);
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Cancelled)
    );
    assert_eq!(cache.writes.load(Ordering::SeqCst), 0);
    door.open();
}

#[test]
fn cancelling_during_icon_loading_ends_cancelled() {
    let door = Arc::new(Door::default());
    let entered = Arc::new(AtomicBool::new(false));
    let mut inputs = inputs();
    inputs.icons = {
        let (door, entered) = (Arc::clone(&door), Arc::clone(&entered));
        Arc::new(FakeIcons(move |_: &IconJob| {
            entered.store(true, Ordering::SeqCst);
            door.wait();
            None
        }))
    };
    let engine = ScanEngine::new(inputs, quick_limits());
    let log = Log::default();
    let generation = engine.start(log.sink());
    let deadline = Instant::now() + Duration::from_secs(10);
    while !entered.load(Ordering::SeqCst) {
        assert!(Instant::now() < deadline, "icon loading never started");
        std::thread::sleep(Duration::from_millis(5));
    }
    engine.cancel();
    let updates = log.finished(generation);
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Cancelled)
    );
    door.open();
}

#[test]
fn an_app_removed_during_the_scan_is_not_saved() {
    // The inventory is read at the start (a, b, s) and again
    // before saving. Beta was uninstalled between the two
    // reads, so the fingerprint differs and nothing is saved,
    // even though the live list still holds what it found.
    let calls = Arc::new(AtomicUsize::new(0));
    let cache = Arc::new(MemoryCache::default());
    let mut inputs = inputs();
    inputs.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    inputs.inventory = {
        let calls = Arc::clone(&calls);
        Arc::new(move || {
            if calls.fetch_add(1, Ordering::SeqCst) == 0 {
                full_inventory()
            } else {
                Inventory {
                    registry: names(&["a"]),
                    store: names(&["s"]),
                }
            }
        })
    };
    let updates = scan(inputs, quick_limits());
    assert_eq!(app_names(&updates).len(), 5);
    assert_eq!(cache.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn a_scan_with_no_apps_at_all_completes_with_no_problems() {
    let mut inputs = inputs();
    inputs.registry = found(Vec::new());
    inputs.steam = found(Vec::new());
    inputs.scoop = found(Vec::new());
    inputs.store = found(Vec::new());
    inputs.features = found(Vec::new());
    inputs.folders = Arc::new(|_, _| ScanResult::default());
    let updates = scan(inputs, quick_limits());
    assert!(last_apps(&updates).is_empty());
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Complete)
    );
    assert!(problems(&updates).is_empty());
}

#[test]
fn a_truncated_saved_list_is_ignored_and_the_scan_still_runs() {
    let cache = Arc::new(MemoryCache::default());
    let mut first = inputs();
    first.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    scan(first, quick_limits());
    let text = cache.text.lock().expect("cache").clone().expect("saved");
    let cut = text.trim_end().len() / 2;
    let mut cut_text = text.clone();
    cut_text.truncate(cut);
    *cache.text.lock().expect("cache") = Some(cut_text);
    let mut inputs = inputs();
    inputs.cache = cache as Arc<dyn CacheStore>;
    let updates = scan(inputs, quick_limits());
    assert!(updates.iter().all(|update| update.cached.is_none()));
    assert_eq!(app_names(&updates).len(), 5);
}

// ---- Sizes and icons ----

#[test]
fn missing_sizes_and_icons_arrive_in_the_background() {
    let mut inputs = inputs();
    inputs.icons = Arc::new(FakeIcons(|job: &IconJob| {
        assert_ne!(job.name, "Beta", "a panic costs one icon only");
        Some(IconImage {
            width: 1,
            height: 1,
            rgba: vec![1, 2, 3, 4],
        })
    }));
    inputs.measurer = Arc::new(FakeMeasurer(|folder: &str| {
        assert!(!folder.ends_with("Beta"), "a panic costs one size only");
        Ok(folder.len() as u64)
    }));
    let updates = scan(inputs, quick_limits());
    let sizes: HashMap<String, Option<u64>> = last_apps(&updates)
        .iter()
        .map(|app| {
            (
                app.name.as_known().cloned().unwrap_or_default(),
                app.size.as_known().map(|size| {
                    assert_eq!(size.source, SizeSource::Measured);
                    size.bytes
                }),
            )
        })
        .collect();
    assert_eq!(sizes["Alpha"], Some(r"C:\Apps\Alpha".len() as u64));
    assert_eq!(sizes["Loose"], Some(r"C:\Apps\Loose".len() as u64));
    assert_eq!(sizes["Beta"], None);
    assert_eq!(sizes["Storefront"], None, "no folder to measure");
    let icons: Vec<&str> = updates
        .iter()
        .flat_map(|update| &update.icons)
        .map(|(id, _)| id.as_str())
        .collect();
    assert_eq!(icons.len(), 2, "{icons:?}");
    assert_eq!(updates.last().map(|update| update.sizes_left), Some(0));
}

#[test]
fn a_measurement_that_never_ends_does_not_hold_up_the_scan() {
    let door = Arc::new(Door::default());
    let cache = Arc::new(MemoryCache::default());
    let mut inputs = inputs();
    inputs.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    inputs.measurer = {
        let door = Arc::clone(&door);
        Arc::new(FakeMeasurer(move |_: &str| {
            door.wait();
            Ok(1)
        }))
    };
    let updates = scan(inputs, quick_limits());
    door.open();
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Complete)
    );
    assert!(last_apps(&updates).iter().all(|app| !app.size.is_known()));
    assert_eq!(cache.writes.load(Ordering::SeqCst), 0);
}

#[test]
fn icons_stop_at_their_memory_limit() {
    let mut inputs = inputs();
    inputs.registry = found(
        (0..50)
            .map(|n| {
                registry_app(
                    &format!("k{n}"),
                    &format!("App {n}"),
                    Some(&format!(r"C:\Apps\A{n}")),
                )
            })
            .collect(),
    );
    inputs.icons = Arc::new(FakeIcons(|_: &IconJob| {
        Some(IconImage {
            width: 5,
            height: 5,
            rgba: vec![0; 100],
        })
    }));
    let limits = ScanLimits {
        icon_bytes: 1000,
        ..quick_limits()
    };
    let updates = scan(inputs, limits);
    let icons = updates
        .iter()
        .map(|update| update.icons.len())
        .sum::<usize>();
    assert_eq!(icons, 10);
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Complete)
    );
}

// ---- The saved list ----

fn saved(inputs: &ScanInputs) -> Arc<MemoryCache> {
    let cache = Arc::new(MemoryCache::default());
    let mut first = inputs.clone();
    first.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    scan(first, quick_limits());
    assert_eq!(cache.writes.load(Ordering::SeqCst), 1);
    cache
}

#[test]
fn a_saved_list_shows_at_once_and_hands_over_without_gaps() {
    let door = Arc::new(Door::default());
    let mut inputs = inputs();
    inputs.cache = saved(&inputs);
    inputs.registry = behind(
        &door,
        vec![
            registry_app("a", "Alpha", Some(r"C:\Apps\Alpha")),
            registry_app("b", "Beta", Some(r"C:\Apps\Beta")),
        ],
    );
    let engine = ScanEngine::new(
        inputs,
        ScanLimits {
            source: Duration::from_secs(10),
            ..quick_limits()
        },
    );
    let log = Log::default();
    let generation = engine.start(log.sink());
    let updates = log.wait("the saved rows", |updates| {
        updates.iter().any(|update| update.cached.is_some())
    });
    assert!(updates.iter().all(|update| update.apps.is_none()));
    door.open();
    let updates = log.finished(generation);
    // What a page would show after each update: live rows, then
    // the saved rows still waiting. No row may blink out.
    let (mut live, mut waiting) = (Vec::new(), Vec::new());
    let mut shown_all = false;
    for update in &updates {
        if let Some(apps) = &update.apps {
            live = apps.iter().map(|app| app.id.clone()).collect();
        }
        if let Some(cached) = &update.cached {
            waiting = cached.iter().map(|row| row.id.clone()).collect();
        }
        let ids: HashSet<&String> = live.iter().chain(&waiting).collect();
        assert_eq!(ids.len(), live.len() + waiting.len(), "no row twice");
        shown_all |= ids.len() == 5;
        assert!(!shown_all || ids.len() == 5, "a row disappeared");
    }
    assert!(shown_all && waiting.is_empty() && live.len() == 5);
}

#[test]
fn a_saved_row_that_is_gone_leaves_when_its_source_answers() {
    let base = inputs();
    let cache = saved(&base);
    let mut next = base;
    next.cache = cache;
    next.registry = found(vec![registry_app("a", "Alpha", None)]);
    let updates = scan(next, quick_limits());
    assert!(!app_names(&updates).contains(&"Beta".to_owned()));
    let left = updates
        .iter()
        .rev()
        .find_map(|update| update.cached.as_ref())
        .expect("saved rows were sent");
    assert!(left.is_empty());
}

#[test]
fn a_saved_measurement_is_reused_until_the_app_changes() {
    let measured = Arc::new(Mutex::new(Vec::new()));
    let mut inputs = inputs();
    inputs.measurer = {
        let measured = Arc::clone(&measured);
        Arc::new(FakeMeasurer(move |folder: &str| {
            measured.lock().expect("list").push(folder.to_owned());
            Ok(77)
        }))
    };
    inputs.cache = saved(&inputs);
    measured.lock().expect("list").clear();
    let mut newer = registry_app("b", "Beta", Some(r"C:\Apps\Beta"));
    newer.version = KnownOrUnknown::known("2.0".to_owned());
    inputs.registry = found(vec![
        registry_app("a", "Alpha", Some(r"C:\Apps\Alpha")),
        newer,
    ]);
    let updates = scan(inputs, quick_limits());
    assert_eq!(*measured.lock().expect("list"), [r"C:\Apps\Beta"]);
    let alpha = last_apps(&updates)[0]
        .size
        .as_known()
        .map(|size| size.bytes);
    assert_eq!(alpha, Some(77));
}

#[test]
fn a_list_from_other_apps_is_not_shown() {
    let mut inputs = inputs();
    inputs.cache = saved(&inputs);
    inputs.inventory = Arc::new(|| Inventory {
        registry: names(&["a", "b", "new"]),
        store: names(&["s"]),
    });
    let updates = scan(inputs, quick_limits());
    assert!(updates.iter().all(|update| update.cached.is_none()));
    assert_eq!(app_names(&updates).len(), 5);
}

#[test]
fn an_incomplete_scan_is_never_saved() {
    let writes = |change: &dyn Fn(&mut ScanInputs)| {
        let cache = Arc::new(MemoryCache::default());
        let mut inputs = inputs();
        inputs.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
        change(&mut inputs);
        scan(inputs, quick_limits());
        cache.writes.load(Ordering::SeqCst)
    };
    assert_eq!(writes(&|_| {}), 1);
    assert_eq!(
        writes(&|inputs| inputs.features = Arc::new(|_| panic!("wmi"))),
        0
    );
    assert_eq!(
        writes(&|inputs| {
            inputs.inventory = Arc::new(|| Inventory {
                registry: names(&["a"]),
                store: None,
            });
        }),
        0
    );
    // An app was installed while the scan ran.
    assert_eq!(
        writes(&|inputs| {
            let calls = AtomicUsize::new(0);
            inputs.inventory = Arc::new(move || {
                let mut inventory = full_inventory();
                if calls.fetch_add(1, Ordering::SeqCst) > 0
                    && let Some(names) = &mut inventory.registry
                {
                    names.push("just installed".to_owned());
                }
                inventory
            });
        }),
        0
    );
}

#[test]
fn a_damaged_saved_list_is_ignored_and_a_failed_save_is_reported() {
    let cache = Arc::new(MemoryCache::default());
    *cache.text.lock().expect("cache") = Some("{ damaged".to_owned());
    cache.fail_writes.store(true, Ordering::SeqCst);
    let mut inputs = inputs();
    inputs.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    let updates = scan(inputs, quick_limits());
    assert_eq!(app_names(&updates).len(), 5);
    let problems = problems(&updates);
    assert_eq!(problems.len(), 1);
    assert_eq!(problems[0].source, "cache");
}

// ---- This PC ----

#[test]
fn real_scan_time_to_the_first_rows_with_and_without_a_saved_list() {
    // Read-only: the saved list stays in memory. Counts and
    // times only, never app names.
    let cache = Arc::new(MemoryCache::default());
    let mut inputs = ScanInputs::for_this_pc();
    inputs.cache = Arc::clone(&cache) as Arc<dyn CacheStore>;
    inputs.clock = Arc::new(FixedClock);
    for run in ["without a saved list", "with a saved list"] {
        let log = Log::default();
        let engine = ScanEngine::new(inputs.clone(), ScanLimits::default());
        let started = Instant::now();
        let generation = engine.start(log.sink());
        let first = {
            log.wait("the first rows", |updates| {
                updates.iter().any(|update| {
                    update.apps.is_some()
                        || update.cached.as_ref().is_some_and(|rows| !rows.is_empty())
                })
            });
            started.elapsed()
        };
        // Large folders may need longer than a test should
        // take, so this stops early instead of failing.
        while !log
            .wait("a look", |_| true)
            .iter()
            .any(|update| update.outcome.is_some())
        {
            if started.elapsed() > Duration::from_secs(90) {
                println!("stopped by the test after 90 seconds");
                engine.cancel();
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let updates = log.finished(generation);
        let apps = last_apps(&updates);
        println!(
            "real scan {run}: first rows after {first:?}, finished after {:?}: {} apps, \
             {} with a size, {} icons, {} updates, {} problems",
            started.elapsed(),
            apps.len(),
            apps.iter().filter(|app| app.size.is_known()).count(),
            updates
                .iter()
                .map(|update| update.icons.len())
                .sum::<usize>(),
            updates.len(),
            problems(&updates).len(),
        );
        let with_icon: HashSet<&str> = updates
            .iter()
            .flat_map(|update| &update.icons)
            .map(|(id, _)| id.as_str())
            .collect();
        for (source, state) in &updates.last().expect("updates").sources {
            let visible: Vec<_> = apps
                .iter()
                .filter(|app| app.source == *source && !app.system_component && !app.is_update)
                .collect();
            println!(
                "  {source:?}: {state:?}; visible in the list {}, with a size {}, with an icon {}",
                visible.len(),
                visible.iter().filter(|app| app.size.is_known()).count(),
                visible
                    .iter()
                    .filter(|app| with_icon.contains(app.id.as_str()))
                    .count(),
            );
        }
        for (reason, count) in missing_icons(&apps, &with_icon) {
            println!("  no icon, {reason}: {count}");
        }
        for problem in problems(&updates) {
            // Without its target, which may name an app.
            let about = match problem.target.as_str() {
                target if target.starts_with("HKEY") => "a registry entry".to_owned(),
                target if target.get(1..3) == Some(r":\") => match std::fs::read_dir(target) {
                    Ok(_) => "a folder".to_owned(),
                    Err(err) => format!("a folder, {}", err.kind()),
                },
                _ => "something else".to_owned(),
            };
            println!(
                "  problem in {}: {}: {about}",
                problem.source, problem.reason
            );
        }
        let ids: HashSet<&str> = apps.iter().map(|app| app.id.as_str()).collect();
        assert_eq!(ids.len(), apps.len(), "every ID is unique");
    }
    if let Some(text) = cache.text.lock().expect("cache").as_ref() {
        println!("saved list: {} bytes", text.len());
    }
}

/// Why visible registry apps have no icon, as counts.
fn missing_icons(
    apps: &[App],
    with_icon: &HashSet<&str>,
) -> std::collections::BTreeMap<String, usize> {
    let mut reasons = std::collections::BTreeMap::new();
    let lookup = |name: &str| std::env::var(name).ok();
    for app in apps.iter().filter(|app| {
        app.source == AppSource::Registry
            && !app.system_component
            && !app.is_update
            && !with_icon.contains(app.id.as_str())
    }) {
        let named = app
            .icon_source
            .as_known()
            .and_then(|raw| crate::engine::icons::parse_icon_source(raw, &lookup));
        let why = match &named {
            None => "none named".to_owned(),
            Some((path, _)) => {
                let path = std::path::Path::new(path);
                let kind = path
                    .extension()
                    .and_then(|kind| kind.to_str())
                    .unwrap_or("no extension");
                match std::fs::File::open(path) {
                    Ok(mut file) => {
                        let mut start = [0u8; 4];
                        let _ = std::io::Read::read(&mut file, &mut start);
                        format!("file opens but gives none ({kind}, starts {start:02x?})")
                    }
                    Err(err) => format!("file cannot be opened ({kind}, {})", err.kind()),
                }
            }
        };
        let folder = if app.install_folder.is_known() {
            "folder known"
        } else {
            "folder unknown"
        };
        *reasons
            .entry(format!("{:?}, {folder}, {why}", app.uninstaller_type))
            .or_default() += 1;
    }
    reasons
}

#[test]
fn details_are_filled_before_the_folder_scan_and_never_overwrite() {
    let mut with_own_icon = registry_app("b", "Beta", Some(r"C:\Apps\Beta"));
    with_own_icon.icon_source = KnownOrUnknown::known(r"C:\own.ico".to_owned());
    let mut inputs = inputs();
    inputs.registry = found(vec![registry_app("a", "Alpha", None), with_own_icon]);
    let day = std::time::UNIX_EPOCH + Duration::from_secs(86_400 * 20_000);
    inputs.details = Arc::new(move |apps, _| {
        apps.iter()
            .map(|app| {
                let details = crate::engine::details::FoundDetails {
                    install_folder: Some(r"C:\Found".to_owned()),
                    install_date: Some(day),
                    icon_source: Some(r"C:\found.ico".to_owned()),
                };
                (app.id.clone(), details)
            })
            .collect()
    });
    let seen = Arc::new(Mutex::new(Vec::new()));
    inputs.folders = {
        let seen = Arc::clone(&seen);
        Arc::new(move |apps, _| {
            *seen.lock().expect("list") = apps
                .iter()
                .map(|app| app.install_folder.as_known().cloned())
                .collect();
            ScanResult::default()
        })
    };
    let updates = scan(inputs, quick_limits());
    let apps = last_apps(&updates);
    let folder = |index: usize| apps[index].install_folder.as_known().map(String::as_str);
    assert_eq!(folder(0), Some(r"C:\Found"));
    assert_eq!(folder(1), Some(r"C:\Apps\Beta"), "a known folder is kept");
    assert_eq!(apps[0].install_date.as_known(), Some(&day));
    let icon = |index: usize| apps[index].icon_source.as_known().map(String::as_str);
    assert_eq!(icon(0), Some(r"C:\found.ico"));
    assert_eq!(icon(1), Some(r"C:\own.ico"), "a known icon is kept");
    let seen = seen.lock().expect("list");
    assert_eq!(seen[0].as_deref(), Some(r"C:\Found"), "the scan saw it too");
}

#[test]
fn a_bug_in_the_details_costs_only_the_details() {
    let mut inputs = inputs();
    inputs.details = Arc::new(|_, _| panic!("a bug"));
    let updates = scan(inputs, quick_limits());
    assert_eq!(app_names(&updates).len(), 5);
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Complete)
    );
}

#[test]
fn an_icon_is_asked_for_again_once_its_place_is_known() {
    // The registry answers first, with no icon. The details name
    // one later, as for most apps from Windows Installer.
    let door = Arc::new(Door::default());
    let asked = Arc::new(Mutex::new(Vec::new()));
    let mut inputs = inputs();
    inputs.registry = found(vec![
        registry_app("a", "Alpha", None),
        registry_app("b", "Beta", None),
    ]);
    inputs.store = found(Vec::new());
    inputs.features = found(Vec::new());
    inputs.folders = Arc::new(|_, _| ScanResult::default());
    let details_door = Arc::clone(&door);
    inputs.details = Arc::new(move |apps, _| {
        details_door.wait();
        let details = crate::engine::details::FoundDetails {
            icon_source: Some(r"C:\late.ico".to_owned()),
            ..Default::default()
        };
        [(apps[0].id.clone(), details)].into()
    });
    inputs.icons = {
        let (door, asked) = (Arc::clone(&door), Arc::clone(&asked));
        Arc::new(FakeIcons(move |job: &IconJob| {
            asked.lock().expect("list").push(job.name.clone());
            if asked.lock().expect("list").len() == 2 {
                // Both were asked for before the details exist.
                door.open();
            }
            job.icon_source.as_ref().map(|_| IconImage {
                width: 1,
                height: 1,
                rgba: vec![0; 4],
            })
        }))
    };
    let updates = scan(
        inputs,
        ScanLimits {
            folders: Duration::from_secs(10),
            ..quick_limits()
        },
    );
    let icons: Vec<&str> = updates
        .iter()
        .flat_map(|update| &update.icons)
        .map(|(id, _)| id.as_str())
        .collect();
    assert_eq!(icons.len(), 1, "{icons:?}");
    let mut asked = asked.lock().expect("list").clone();
    asked.sort();
    assert_eq!(asked, ["Alpha", "Alpha", "Beta"], "only what changed");
}
