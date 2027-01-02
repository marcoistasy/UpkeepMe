//! Tests for the leftover manager in `leftovers::manager`:
//! merging, clean-up and running every search on worker
//! threads. Fakes only; no real folder or registry is read.

use crate::engine::Cancel;
use crate::fakes::{FakeLeftoverFileSystem, FakeRegistrySearchSource, FakeShortcutSource};
use crate::leftovers::manager::{
    CleanupRules, LeftoverProgress, LeftoverSearch, ProgressSink, SearchOutcome, cleanup_rules_for,
    find_leftovers, merge_leftovers,
};
use crate::leftovers::{AppSnapshot, LeftoverSearchInputs, standard_searches};
use crate::{DirectoryEntry, EntryKind};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::ThreadId;
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn snapshot(id: &str, install: Option<&str>, executables: Option<&[&str]>) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known("Acme".to_owned()));
    app.publisher = KnownOrUnknown::known("Globex".to_owned());
    AppSnapshot {
        app,
        registry_keys: vec![key(id)],
        package_names: Vec::new(),
        install_folder: install
            .map(|folder| KnownOrUnknown::known(folder.to_owned()))
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: executables
            .map(|names| {
                KnownOrUnknown::known(names.iter().map(|name| (*name).to_owned()).collect())
            })
            .unwrap_or_else(|| KnownOrUnknown::unknown("not read")),
    }
}

fn leftover(
    kind: LeftoverKind,
    location: &str,
    app_id: &str,
    reasons: &[ConfidenceReason],
) -> Leftover {
    Leftover::new(kind, location, app_id, reasons.iter().copied())
}

#[test]
fn five_thousand_leftovers_merge_and_sort_without_loss() {
    // 5,000 distinct leftovers, given in reverse order:
    // every one comes back exactly once, sorted by place.
    let input: Vec<Leftover> = (0..5_000)
        .rev()
        .map(|index| {
            leftover(
                LeftoverKind::Folder,
                &format!(r"C:\AppData\Acme {index:05}"),
                "{ONE}",
                &[ConfidenceReason::ProductNamePerfectMatch],
            )
        })
        .collect();
    let merged = merge_leftovers(&input, &rules());
    assert_eq!(merged.len(), 5_000, "no leftover is lost or duplicated");
    let locations: Vec<&str> = merged.iter().map(|item| item.location.as_str()).collect();
    let mut sorted = locations.clone();
    sorted.sort();
    assert_eq!(locations, sorted, "the merged list is sorted by place");
    assert!(
        merged
            .iter()
            .all(|item| item.reasons == [ConfidenceReason::ProductNamePerfectMatch]),
        "every item keeps its reason"
    );

    // 5,000 copies of one leftover merge into one, with
    // the shared reason counted once.
    let duplicates: Vec<Leftover> = (0..5_000)
        .map(|_| {
            leftover(
                LeftoverKind::Folder,
                r"C:\AppData\Acme",
                "{ONE}",
                &[ConfidenceReason::ProductNamePerfectMatch],
            )
        })
        .collect();
    let merged = merge_leftovers(&duplicates, &rules());
    assert_eq!(merged.len(), 1);
    assert_eq!(
        merged[0].reasons,
        [ConfidenceReason::ProductNamePerfectMatch]
    );
}

fn rules() -> CleanupRules {
    CleanupRules::default()
}

fn search(
    name: &'static str,
    run: impl Fn(&AppSnapshot, &[AppSnapshot]) -> Result<SearchOutcome, String> + Send + Sync + 'static,
) -> LeftoverSearch {
    LeftoverSearch {
        name,
        run: Arc::new(run),
    }
}

fn ok(leftovers: Vec<Leftover>) -> Result<SearchOutcome, String> {
    Ok(SearchOutcome {
        leftovers,
        problems: Vec::new(),
    })
}

type ProgressRecorder = (Arc<Mutex<Vec<LeftoverProgress>>>, ProgressSink);

fn progress_recorder() -> ProgressRecorder {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let clone = Arc::clone(&seen);
    let sink: ProgressSink = Arc::new(move |progress| {
        clone.lock().unwrap().push(progress);
    });
    (seen, sink)
}

// ---- Merging ----------------------------------------------------------

#[test]
fn the_same_place_found_twice_becomes_one_item_with_the_reasons_of_both() {
    let first = leftover(
        LeftoverKind::Folder,
        r"C:\Apps\Acme",
        "one",
        &[ConfidenceReason::ProductNamePerfectMatch],
    );
    let mut second = leftover(
        LeftoverKind::Folder,
        r"c:\apps\acme\",
        "one",
        &[
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::ProductNamePerfectMatch,
        ],
    );
    second.set_unnamed_score(-2);
    let mut first_scored = first.clone();
    first_scored.set_unnamed_score(-2);

    let merged = merge_leftovers(&[first_scored, second], &rules());
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].location, r"C:\Apps\Acme");
    assert_eq!(
        merged[0].reasons,
        vec![
            ConfidenceReason::ExplicitConnection,
            ConfidenceReason::ProductNamePerfectMatch
        ]
    );
    // The same unnamed record counted once, not twice.
    assert_eq!(merged[0].unnamed_score, -2);
}

#[test]
fn a_copy_without_a_tick_box_takes_the_tick_box_away() {
    let mut untickable = leftover(
        LeftoverKind::File,
        r"C:\Apps\Acme\tool.exe",
        "one",
        &[ConfidenceReason::ExplicitConnection],
    );
    untickable.set_tickable(false);
    let tickable = leftover(
        LeftoverKind::File,
        r"C:\Apps\Acme\tool.exe",
        "one",
        &[ConfidenceReason::ExplicitConnection],
    );
    let merged = merge_leftovers(&[tickable, untickable], &rules());
    assert_eq!(merged.len(), 1);
    assert!(!merged[0].tickable);
}

#[test]
fn a_refused_copy_keeps_its_reason_when_merged() {
    let mut refused = leftover(
        LeftoverKind::Folder,
        r"C:\Apps\Acme",
        "one",
        &[ConfidenceReason::ProductNamePerfectMatch],
    );
    refused.mark_untickable("owned by another app");
    let tickable = leftover(
        LeftoverKind::Folder,
        r"c:\apps\acme",
        "one",
        &[ConfidenceReason::ProductNamePerfectMatch],
    );
    let merged = merge_leftovers(&[tickable, refused], &rules());
    assert_eq!(merged.len(), 1);
    assert!(!merged[0].tickable);
    assert_eq!(
        merged[0].untickable_reason.as_deref(),
        Some("owned by another app")
    );
}

#[test]
fn the_same_place_for_another_app_stays_separate() {
    let merged = merge_leftovers(
        &[
            leftover(
                LeftoverKind::Folder,
                r"C:\Apps\Acme",
                "one",
                &[ConfidenceReason::ExplicitConnection],
            ),
            leftover(
                LeftoverKind::Folder,
                r"C:\Apps\Acme",
                "two",
                &[ConfidenceReason::ExplicitConnection],
            ),
        ],
        &rules(),
    );
    assert_eq!(merged.len(), 2);
}

#[test]
fn known_folders_are_left_out() {
    let rules = CleanupRules {
        known_folders: vec![r"C:\AppData".to_owned()],
        ..CleanupRules::default()
    };
    let merged = merge_leftovers(
        &[
            leftover(
                LeftoverKind::Folder,
                r"c:\appdata\",
                "one",
                &[ConfidenceReason::ExplicitConnection],
            ),
            leftover(
                LeftoverKind::Folder,
                r"C:\AppData\Acme",
                "one",
                &[ConfidenceReason::ExplicitConnection],
            ),
        ],
        &rules,
    );
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].location, r"C:\AppData\Acme");
}

#[test]
fn upkeepmes_own_files_are_left_out() {
    let rules = CleanupRules {
        own_folder: Some(r"C:\Apps\UpkeepMe".to_owned()),
        ..CleanupRules::default()
    };
    let merged = merge_leftovers(
        &[
            leftover(
                LeftoverKind::File,
                r"C:\Apps\UpkeepMe\app.exe",
                "one",
                &[ConfidenceReason::ExplicitConnection],
            ),
            // A sibling whose name only shares a prefix is kept.
            leftover(
                LeftoverKind::Folder,
                r"C:\Apps\UpkeepMe2\Acme",
                "one",
                &[ConfidenceReason::ExplicitConnection],
            ),
        ],
        &rules,
    );
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].location, r"C:\Apps\UpkeepMe2\Acme");
}

#[test]
fn a_folder_that_holds_another_installed_app_is_left_out() {
    let rules = CleanupRules {
        other_install_folders: vec![r"C:\Apps\Other".to_owned()],
        ..CleanupRules::default()
    };
    let merged = merge_leftovers(
        &[
            leftover(
                LeftoverKind::Folder,
                r"C:\Apps",
                "one",
                &[ConfidenceReason::ExplicitConnection],
            ),
            leftover(
                LeftoverKind::Folder,
                r"C:\Apps\Acme",
                "one",
                &[ConfidenceReason::ExplicitConnection],
            ),
            // C:\Apps2 only shares a text prefix with C:\Apps.
            leftover(
                LeftoverKind::Folder,
                r"C:\Apps2",
                "one",
                &[ConfidenceReason::ExplicitConnection],
            ),
        ],
        &rules,
    );
    let locations: Vec<&str> = merged.iter().map(|item| item.location.as_str()).collect();
    assert_eq!(locations, vec![r"C:\Apps2", r"C:\Apps\Acme"]);
}

#[test]
fn the_result_is_the_same_whatever_order_the_searches_ran_in() {
    let items = vec![
        leftover(
            LeftoverKind::Folder,
            r"C:\Apps\Acme",
            "one",
            &[ConfidenceReason::ExplicitConnection],
        ),
        leftover(
            LeftoverKind::Folder,
            r"C:\Apps\Acme",
            "one",
            &[ConfidenceReason::ProductNamePerfectMatch],
        ),
        leftover(
            LeftoverKind::RegistryKey,
            r"HKEY_LOCAL_MACHINE\SOFTWARE\Acme",
            "one",
            &[ConfidenceReason::ExplicitConnection],
        ),
        leftover(
            LeftoverKind::File,
            r"C:\Apps\Acme\tool.exe",
            "two",
            &[ConfidenceReason::ExplicitConnection],
        ),
        leftover(
            LeftoverKind::Folder,
            r"C:\Data\Acme",
            "two",
            &[ConfidenceReason::CompanyNameMatch],
        ),
    ];
    let mut reversed = items.clone();
    reversed.reverse();
    assert_eq!(
        merge_leftovers(&items, &rules()),
        merge_leftovers(&reversed, &rules())
    );
    let merged = merge_leftovers(&items, &rules());
    assert_eq!(
        merged.iter().map(|item| &item.app_id).collect::<Vec<_>>(),
        vec!["one", "one", "two", "two"]
    );
}

// ---- Running ----------------------------------------------------------

#[test]
fn searches_run_on_worker_threads_and_report_progress() {
    let main = std::thread::current().id();
    let seen_threads = Arc::new(Mutex::new(Vec::new()));
    let make = |name: &'static str, thread_seen: &Arc<Mutex<Vec<ThreadId>>>| {
        let seen = Arc::clone(thread_seen);
        search(name, move |target, _| {
            seen.lock().unwrap().push(std::thread::current().id());
            ok(vec![leftover(
                LeftoverKind::Folder,
                r"C:\Apps\Acme",
                &target.app.id,
                &[ConfidenceReason::ExplicitConnection],
            )])
        })
    };
    let searches = vec![make("alpha", &seen_threads), make("beta", &seen_threads)];
    let target = snapshot("Acme", None, None);
    let (progress_seen, progress) = progress_recorder();
    let result = find_leftovers(
        &searches,
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &rules(),
        2,
        &Cancel::default(),
        &progress,
    );

    assert!(!result.cancelled);
    assert!(result.problems.is_empty());
    assert_eq!(result.leftovers.len(), 1);
    let threads = seen_threads.lock().unwrap().clone();
    assert_eq!(threads.len(), 2);
    assert!(
        threads.iter().all(|thread| *thread != main),
        "work must not run on the calling thread"
    );
    let progress = progress_seen.lock().unwrap().clone();
    assert_eq!(progress[0].done, 0);
    assert_eq!(progress[0].total, 2);
    assert!(progress[0].search.is_none());
    assert_eq!(progress[progress.len() - 1].done, 2);
    assert!(progress[progress.len() - 1].search.is_none());
    let middle: HashSet<Option<&str>> = progress[1..progress.len() - 1]
        .iter()
        .map(|item| item.search)
        .collect();
    assert_eq!(middle, HashSet::from([Some("alpha"), Some("beta")]));
}

#[test]
fn every_search_runs_for_every_target_on_a_worker_thread() {
    let main = std::thread::current().id();
    let seen_threads = Arc::new(Mutex::new(Vec::new()));
    let make = |name: &'static str, thread_seen: &Arc<Mutex<Vec<ThreadId>>>| {
        let seen = Arc::clone(thread_seen);
        search(name, move |target, _| {
            seen.lock().unwrap().push(std::thread::current().id());
            ok(vec![leftover(
                LeftoverKind::Folder,
                &format!(r"C:\Apps\{}", target.app.id),
                &target.app.id,
                &[ConfidenceReason::ExplicitConnection],
            )])
        })
    };
    let searches = vec![make("alpha", &seen_threads), make("beta", &seen_threads)];
    let targets = vec![snapshot("One", None, None), snapshot("Two", None, None)];
    let (_seen, progress) = progress_recorder();
    let result = find_leftovers(
        &searches,
        &targets,
        &targets,
        &rules(),
        2,
        &Cancel::default(),
        &progress,
    );
    assert!(!result.cancelled);
    assert!(result.problems.is_empty());
    // Two searches for each of two targets, each on a
    // worker; the two searches return the same place for
    // a target, so they merge into one item per target.
    assert_eq!(result.leftovers.len(), 2);
    let threads = seen_threads.lock().unwrap().clone();
    assert_eq!(threads.len(), 4);
    assert!(
        threads.iter().all(|thread| *thread != main),
        "work must not run on the calling thread"
    );
}

#[test]
fn find_leftovers_gives_the_same_list_whatever_order_the_searches_run_in() {
    let make = |name: &'static str, reason: ConfidenceReason| {
        search(name, move |target, _| {
            ok(vec![leftover(
                LeftoverKind::Folder,
                r"C:\Apps\Acme",
                &target.app.id,
                &[reason],
            )])
        })
    };
    let first = make("alpha", ConfidenceReason::ExplicitConnection);
    let second = make("beta", ConfidenceReason::ProductNamePerfectMatch);
    let target = snapshot("Acme", None, None);
    let (_seen, progress) = progress_recorder();
    let run = |searches: &[LeftoverSearch]| {
        find_leftovers(
            searches,
            std::slice::from_ref(&target),
            std::slice::from_ref(&target),
            &rules(),
            2,
            &Cancel::default(),
            &progress,
        )
    };
    assert_eq!(run(&[first.clone(), second.clone()]), run(&[second, first]));
}

#[test]
fn a_search_that_fails_becomes_a_problem_with_its_name_and_the_others_go_on() {
    let searches = vec![
        search("broken", |_, _| Err("pretend failure".to_owned())),
        search("working", |target, _| {
            ok(vec![leftover(
                LeftoverKind::Folder,
                r"C:\Apps\Acme",
                &target.app.id,
                &[ConfidenceReason::ExplicitConnection],
            )])
        }),
    ];
    let target = snapshot("Acme", None, None);
    let (_seen, progress) = progress_recorder();
    let result = find_leftovers(
        &searches,
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &rules(),
        2,
        &Cancel::default(),
        &progress,
    );
    assert_eq!(result.leftovers.len(), 1);
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "broken");
    assert_eq!(result.problems[0].reason, "pretend failure");
}

#[test]
fn a_search_that_panics_becomes_a_problem_and_the_others_go_on() {
    let searches = vec![
        search("panicking", |_, _| -> Result<SearchOutcome, String> {
            panic!("pretend panic")
        }),
        search("working", |_, _| ok(Vec::new())),
    ];
    let target = snapshot("Acme", None, None);
    let (_seen, progress) = progress_recorder();
    let result = find_leftovers(
        &searches,
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &rules(),
        2,
        &Cancel::default(),
        &progress,
    );
    assert!(result.leftovers.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "panicking");
}

#[test]
fn a_cancelled_run_does_not_start_any_search() {
    let started = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&started);
    let searches = vec![search("alpha", move |_, _| {
        flag.store(true, Ordering::SeqCst);
        ok(Vec::new())
    })];
    let target = snapshot("Acme", None, None);
    let cancel = Cancel::default();
    cancel.cancel();
    let (_seen, progress) = progress_recorder();
    let result = find_leftovers(
        &searches,
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &rules(),
        1,
        &cancel,
        &progress,
    );
    assert!(result.cancelled);
    assert!(!started.load(Ordering::SeqCst));
    assert!(result.leftovers.is_empty());
}

#[test]
fn stopping_stops_the_next_search_on_one_worker() {
    let cancel = Cancel::default();
    let second_ran = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&second_ran);
    let searches = vec![
        search("first", {
            let cancel = cancel.clone();
            move |_, _| {
                cancel.cancel();
                ok(Vec::new())
            }
        }),
        search("second", move |_, _| {
            flag.store(true, Ordering::SeqCst);
            ok(Vec::new())
        }),
    ];
    let target = snapshot("Acme", None, None);
    let (_seen, progress) = progress_recorder();
    let result = find_leftovers(
        &searches,
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &rules(),
        1,
        &cancel,
        &progress,
    );
    assert!(result.cancelled);
    assert!(!second_ran.load(Ordering::SeqCst));
}

#[test]
fn cleanup_rules_take_other_apps_install_folders_but_not_targets() {
    let target = snapshot("Acme", Some(r"C:\Apps\Acme"), None);
    let other = snapshot("Other", Some(r"C:\Apps\Other"), None);
    let unknown = snapshot("Unknown", None, None);
    let rules = cleanup_rules_for(
        std::slice::from_ref(&target),
        &[target.clone(), other, unknown],
        Vec::new(),
        None,
    );
    assert_eq!(
        rules.other_install_folders,
        vec![r"C:\Apps\Other".to_owned()]
    );
}

// ---- The standard searches, through fakes -----------------------------

#[test]
fn the_standard_searches_find_a_prefetch_file_and_an_install_folder() {
    const PREFETCH: &str = r"C:\Windows\Prefetch";
    let fs = Arc::new(
        FakeLeftoverFileSystem::new()
            .entry(r"C:\Apps\Acme", EntryKind::Directory)
            .children(
                PREFETCH,
                vec![DirectoryEntry {
                    name: "ACME.EXE-12345678.pf".to_owned(),
                    path: format!(r"{PREFETCH}\ACME.EXE-12345678.pf"),
                    kind: EntryKind::File,
                    system: false,
                }],
            ),
    );
    let inputs = LeftoverSearchInputs {
        fs: fs.clone(),
        registry: Arc::new(FakeRegistrySearchSource::new()),
        shortcuts: Arc::new(FakeShortcutSource::new()),
        drive_roots: Vec::new(),
        drive_exclusions: Default::default(),
        program_files: vec![r"C:\Program Files".to_owned()],
        windows_directory: Some(r"C:\Windows".to_owned()),
        prefetch_dir: Some(PREFETCH.to_owned()),
        wer_archives: Vec::new(),
        shortcut_roots: Vec::new(),
        include_32_bit: false,
        current_user_sid: None,
        env_lookup: Arc::new(|_: &str| None),
        user_assist_known_folders: Vec::new(),
    };
    let searches = standard_searches(&inputs);
    let mut names: Vec<&str> = searches.iter().map(|item| item.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), searches.len(), "every search has its own name");
    assert_eq!(searches.len(), 19, "one entry per search in steps 5f to 5k");

    let target = snapshot("Acme", Some(r"C:\Apps\Acme"), Some(&["Acme.exe"]));
    let calls = Arc::new(AtomicUsize::new(0));
    let _ = calls;
    let (_seen, progress) = progress_recorder();
    let result = find_leftovers(
        &searches,
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &rules(),
        2,
        &Cancel::default(),
        &progress,
    );
    let locations: HashSet<&str> = result
        .leftovers
        .iter()
        .map(|item| item.location.as_str())
        .collect();
    assert!(
        locations.contains(r"C:\Apps\Acme"),
        "the install folder, found: {locations:?}"
    );
    assert!(
        locations.contains(&format!(r"{PREFETCH}\ACME.EXE-12345678.pf").as_str()),
        "the prefetch file, found: {locations:?}"
    );
}
