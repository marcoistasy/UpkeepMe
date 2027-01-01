//! Tests for a scan's sources: one that fails, hangs, panics
//! or answers late, and the order everything is listed in.

use std::collections::HashSet;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use upkeepme_core::app::AppSource;

use crate::engine::cache::Inventory;
use crate::engine::{ScanEngine, ScanInputs, ScanLimits, ScanOutcome, SourceState};
use crate::engine_fakes_tests::*;
use crate::types::{ScanProblem, ScanResult};

// ---- One source going wrong ----

#[test]
fn every_source_ends_up_in_one_list() {
    let updates = scan(inputs(), quick_limits());
    assert_eq!(
        app_names(&updates),
        ["Alpha", "Beta", "Storefront", "Loose", "Feature X"]
    );
    assert_eq!(
        updates.last().and_then(|update| update.outcome),
        Some(ScanOutcome::Complete)
    );
    assert!(problems(&updates).is_empty());
    assert_eq!(updates.iter().filter(|u| u.outcome.is_some()).count(), 1);
}

#[test]
fn a_source_that_fails_hangs_or_panics_is_reported_and_the_rest_carry_on() {
    let door = Arc::new(Door::default());
    let mut inputs = inputs();
    inputs.steam = Arc::new(|_| ScanResult {
        apps: Vec::new(),
        problems: vec![ScanProblem::new("steam", "Steam", "library unreadable")],
    });
    inputs.scoop = behind(&door, vec![]);
    inputs.chocolatey = Arc::new(|_| panic!("a bug in one scanner"));
    let started = Instant::now();
    let updates = scan(inputs, quick_limits());
    door.open();
    assert!(started.elapsed() < Duration::from_secs(10));
    assert_eq!(
        app_names(&updates),
        ["Alpha", "Beta", "Storefront", "Loose", "Feature X"]
    );
    assert_eq!(
        state(&updates, AppSource::Steam),
        SourceState::Failed("library unreadable".into())
    );
    assert_eq!(
        state(&updates, AppSource::Scoop),
        SourceState::Failed("took too long".into())
    );
    assert_eq!(
        state(&updates, AppSource::Chocolatey),
        SourceState::Failed("stopped unexpectedly".into())
    );
    assert_eq!(problems(&updates).len(), 3, "each failure is told once");
}

#[test]
fn a_partial_source_lists_its_apps_and_its_problem() {
    let mut inputs = inputs();
    inputs.steam = Arc::new(|_| ScanResult {
        apps: vec![other_app(AppSource::Steam, "Steam App 1", "Game", None)],
        problems: vec![ScanProblem::new("steam", "D:", "drive not connected")],
    });
    let updates = scan(inputs, quick_limits());
    assert!(app_names(&updates).contains(&"Game".to_owned()));
    assert_eq!(state(&updates, AppSource::Steam), SourceState::Done(1));
    assert_eq!(problems(&updates).len(), 1);
}

#[test]
fn an_answer_after_the_time_limit_is_ignored() {
    // The Steam answer is held behind a door and only let
    // through once the scan has reported it as too slow, so
    // the test does not race a sleep against the deadline:
    // the late answer must be ignored however the threads
    // are scheduled. Features answer only after Steam has
    // returned, keeping the scan open until then.
    let door = Arc::new(Door::default());
    let returned = Arc::new(AtomicBool::new(false));
    let mut inputs = inputs();
    inputs.steam = {
        let (door, returned) = (Arc::clone(&door), Arc::clone(&returned));
        Arc::new(move |_| {
            door.wait();
            returned.store(true, Ordering::SeqCst);
            ScanResult {
                apps: vec![other_app(AppSource::Steam, "Steam App 1", "Late", None)],
                problems: Vec::new(),
            }
        })
    };
    inputs.features = {
        let returned = Arc::clone(&returned);
        Arc::new(move |_| {
            while !returned.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
            ScanResult::default()
        })
    };
    let limits = ScanLimits {
        source: Duration::from_millis(200),
        features: Duration::from_secs(5),
        ..quick_limits()
    };
    let engine = ScanEngine::new(inputs, limits);
    let log = Log::default();
    let generation = engine.start(log.sink());
    log.wait("Steam to be reported too slow", |updates| {
        !updates.is_empty() && matches!(state(updates, AppSource::Steam), SourceState::Failed(_))
    });
    door.open();
    let updates = log.finished(generation);
    assert!(!app_names(&updates).contains(&"Late".to_owned()));
    assert_eq!(problems(&updates).len(), 1);
}

#[test]
fn a_source_reported_as_failed_stays_failed_if_it_answers_before_its_turn() {
    // Features are held behind a door and only let through
    // once the scan has reported them as too slow, so the
    // answer arrives after the failure however the threads
    // are scheduled. The registry waits behind a second door
    // until that answer is in: features are added only after
    // the registry, so their turn has not come yet.
    let door = Arc::new(Door::default());
    let registry_door = Arc::new(Door::default());
    let mut inputs = inputs();
    inputs.registry = behind(&registry_door, vec![registry_app("a", "Alpha", None)]);
    inputs.features = {
        let door = Arc::clone(&door);
        Arc::new(move |_| {
            door.wait();
            ScanResult {
                apps: vec![other_app(AppSource::WindowsFeature, "f", "Late", None)],
                problems: Vec::new(),
            }
        })
    };
    let limits = ScanLimits {
        source: Duration::from_secs(5),
        features: Duration::from_millis(50),
        ..quick_limits()
    };
    let engine = ScanEngine::new(inputs, limits);
    let log = Log::default();
    let generation = engine.start(log.sink());
    log.wait("Features to be reported too slow", |updates| {
        !updates.is_empty()
            && matches!(
                state(updates, AppSource::WindowsFeature),
                SourceState::Failed(_)
            )
    });
    door.open();
    // Time for the late answer to arrive. Were it later still,
    // the test would pass without proving anything; it cannot
    // fail because of it.
    std::thread::sleep(Duration::from_millis(200));
    registry_door.open();
    let updates = log.finished(generation);
    assert_eq!(
        state(&updates, AppSource::WindowsFeature),
        SourceState::Failed("took too long".into())
    );
    assert!(!app_names(&updates).contains(&"Late".to_owned()));
}

#[test]
fn without_the_full_registry_list_no_folder_is_called_unregistered() {
    let ran = Arc::new(AtomicBool::new(false));
    let folders = {
        let ran = Arc::clone(&ran);
        move || {
            let ran = Arc::clone(&ran);
            let folders: crate::engine::FolderFn = Arc::new(move |_, _| {
                ran.store(true, Ordering::SeqCst);
                ScanResult::default()
            });
            folders
        }
    };
    // The whole registry source fails.
    let mut broken = inputs();
    broken.registry = Arc::new(|_| panic!("registry"));
    broken.folders = folders();
    let updates = scan(broken, quick_limits());
    assert!(matches!(
        state(&updates, AppSource::Unregistered),
        SourceState::Failed(_)
    ));
    // It works, but one location could not be listed.
    let mut partial = inputs();
    partial.inventory = Arc::new(|| Inventory {
        registry: None,
        store: names(&["s"]),
    });
    partial.folders = folders();
    let updates = scan(partial, quick_limits());
    assert_eq!(app_names(&updates)[..2], ["Alpha", "Beta"]);
    assert!(!ran.load(Ordering::SeqCst), "the folder scan must not run");
}

#[test]
fn hung_sources_do_not_pile_up_over_many_scans() {
    let door = Arc::new(Door::default());
    let entered = Arc::new(AtomicUsize::new(0));
    let mut inputs = inputs();
    inputs.steam = {
        let (door, entered) = (Arc::clone(&door), Arc::clone(&entered));
        Arc::new(move |_| {
            entered.fetch_add(1, Ordering::SeqCst);
            door.wait();
            ScanResult::default()
        })
    };
    let limits = ScanLimits {
        source: Duration::from_millis(300),
        ..quick_limits()
    };
    let engine = ScanEngine::new(inputs, limits);
    let log = Log::default();
    for _ in 0..8 {
        let generation = engine.start(log.sink());
        let updates = log.finished(generation);
        assert!(app_names(&updates).contains(&"Alpha".to_owned()));
    }
    assert_eq!(entered.load(Ordering::SeqCst), 3);
    door.open();
}

// ---- Order, IDs and places ----

#[test]
fn registry_apps_come_first_even_when_everything_else_is_quicker() {
    let mut inputs = inputs();
    inputs.registry = slow(
        Duration::from_millis(80),
        vec![registry_app("a", "Alpha", None)],
    );
    let updates = scan(inputs, quick_limits());
    let first = updates
        .iter()
        .find_map(|update| update.apps.as_ref())
        .expect("a list");
    assert_eq!(first[0].name.as_known().map(String::as_str), Some("Alpha"));
    assert_eq!(first[0].source, AppSource::Registry);
}

#[test]
fn registry_apps_are_shown_without_waiting_for_slow_sources() {
    let door = Arc::new(Door::default());
    let mut inputs = inputs();
    inputs.store = behind(&door, Vec::new());
    inputs.features = behind(&door, Vec::new());
    let engine = ScanEngine::new(
        inputs,
        ScanLimits {
            source: Duration::from_secs(10),
            features: Duration::from_secs(10),
            ..quick_limits()
        },
    );
    let log = Log::default();
    let generation = engine.start(log.sink());
    let updates = log.wait("the first rows", |updates| !last_apps(updates).is_empty());
    assert_eq!(app_names(&updates), ["Alpha", "Beta"]);
    assert_eq!(state(&updates, AppSource::Store), SourceState::Waiting);
    door.open();
    log.finished(generation);
}

/// Sources whose entries merge into earlier ones in every way.
fn merging_inputs(delays: [u64; 5]) -> ScanInputs {
    let [registry, steam, scoop, store, features] = delays.map(Duration::from_millis);
    let mut hidden = registry_app("m-hidden", "Media Runtime", Some(r"C:\Apps\Media"));
    hidden.system_component = true;
    let mut inputs = inputs();
    inputs.registry = slow(
        registry,
        vec![
            registry_app("z", "Zed", Some(r"C:\Apps\Zed")),
            hidden,
            registry_app("c", "Cee", None),
        ],
    );
    inputs.steam = slow(
        steam,
        vec![
            other_app(AppSource::Steam, "Steam App 9", "Zed", Some(r"C:\Apps\Zed")),
            other_app(AppSource::Steam, "Steam App 1", "Game", Some(r"D:\Game")),
        ],
    );
    inputs.scoop = slow(
        scoop,
        vec![other_app(
            AppSource::Scoop,
            "Scoop git",
            "git",
            Some(r"C:\Scoop\git"),
        )],
    );
    // Visible, in the hidden entry's folder: it takes over.
    inputs.store = slow(
        store,
        vec![other_app(
            AppSource::Store,
            "aaa.media",
            "Media Player",
            Some(r"C:\Apps\Media"),
        )],
    );
    inputs.features = slow(
        features,
        vec![other_app(
            AppSource::WindowsFeature,
            "feature.media",
            "Media Player",
            None,
        )],
    );
    inputs
}

#[test]
fn a_row_never_changes_its_id_or_its_place() {
    let updates = scan(merging_inputs([0, 30, 60, 90, 0]), quick_limits());
    let lists: Vec<Vec<String>> = updates
        .iter()
        .filter_map(|update| update.apps.as_ref())
        // Features sit after the others until the scan ends.
        .map(|apps| {
            apps.iter()
                .filter(|app| app.source != AppSource::WindowsFeature)
                .map(|app| app.id.clone())
                .collect()
        })
        .collect();
    assert!(lists.len() >= 4, "the list must grow in steps");
    for pair in lists.windows(2) {
        assert_eq!(pair[0], pair[1][..pair[0].len()]);
    }
    let apps = last_apps(&updates);
    let media = apps
        .iter()
        .find(|app| app.id.ends_with("m-hidden"))
        .expect("the row keeps the ID it was shown with");
    assert_eq!(
        media.name.as_known().map(String::as_str),
        Some("Media Player")
    );
    assert!(!media.system_component, "the visible app takes over");
    assert_eq!(media.registry_keys.len(), 1);
}

#[test]
fn the_same_pc_gives_the_same_list_whatever_the_timing() {
    let expected = last_apps(&scan(merging_inputs([0; 5]), quick_limits()));
    assert_eq!(expected.len(), 7);
    for delays in [
        [60, 0, 0, 0, 0],
        [0, 60, 40, 20, 0],
        [0, 20, 40, 60, 80],
        [30, 50, 10, 0, 90],
        [0, 0, 0, 0, 120],
    ] {
        let list = last_apps(&scan(merging_inputs(delays), quick_limits()));
        assert_eq!(list, expected, "{delays:?}");
    }
}

#[test]
fn windows_features_are_never_merged_with_an_app() {
    let updates = scan(merging_inputs([0; 5]), quick_limits());
    let same_name = app_names(&updates)
        .iter()
        .filter(|name| *name == "Media Player")
        .count();
    assert_eq!(same_name, 2);
}

#[test]
fn two_entries_with_one_id_are_listed_once_and_reported() {
    let mut inputs = inputs();
    inputs.scoop = found(vec![
        other_app(AppSource::Scoop, "Scoop x", "First", Some(r"C:\S\1")),
        other_app(AppSource::Scoop, "Scoop x", "Second", Some(r"C:\S\2")),
    ]);
    let updates = scan(inputs, quick_limits());
    let apps = last_apps(&updates);
    let ids: HashSet<&str> = apps.iter().map(|app| app.id.as_str()).collect();
    assert_eq!(ids.len(), apps.len());
    assert_eq!(problems(&updates).len(), 1);
}
