//! One list from every leftover search, for every removed app.
//!
//! Behaviour port of `JunkManager` in
//! `ref/bcu/source/UninstallTools/Junk/JunkManager.cs` (BCU,
//! Apache-2.0): its `FindJunk` runs every scanner for every
//! target, reporting progress per scanner and per target, and
//! its `CleanUpResults` merges duplicates and drops the
//! prohibited places. The differences, all required by the
//! Phase 5 rules and the steps before this one:
//!
//! - Searching only reads. A search that fails becomes a
//!   [`ScanProblem`] named for that search; the others go on.
//!   A panic in a search is caught the same way, as in the
//!   scan coordinator. BCU showed a dialog and swallowed the
//!   failure.
//! - Work runs on worker threads, never on the calling
//!   thread. Results are assembled in a fixed order (search,
//!   then target) before merging, so the finished list does
//!   not depend on which worker finished first. The caller
//!   supplies a [`crate::engine::Cancel`] to stop it; a
//!   search already running is left to finish, and searches
//!   not yet started are skipped.
//! - Duplicates are the same app, kind and place, compared
//!   by whole path parts case-insensitively, never by text
//!   prefix. Reasons are unioned, each once, in a fixed
//!   order; an unnamed record counts once per distinct
//!   value, as BCU's `ConfidenceCollection.AddRange` drops a
//!   record already present.
//! - Known folders and UpkeepMe's own files are dropped, as
//!   BCU's prohibited locations and self check, but by whole
//!   path parts. A folder that holds another installed
//!   app's install folder is dropped too: removing it would
//!   remove that app.
//! - The finished list is sorted by app, kind and place, so
//!   the same searches always give the same list.
//!
//! [`standard_searches`] builds one [`LeftoverSearch`] for
//! each search in steps 5f to 5k, reading only through the
//! traits step 5e defined. The caller supplies the places
//! those searches start from; nothing here reads the PC
//! itself.

use crate::ScanProblem;
use crate::engine::Cancel;
use crate::path_is_at_or_below;
use std::collections::VecDeque;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use upkeepme_core::app::KnownOrUnknown;
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one search found: the leftovers, and one problem
/// per place that could not be read. Every search in steps
/// 5f to 5k returns a struct with these two fields.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchOutcome {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// One named search for one removed app. `run` gets the
/// target and every app's snapshot (the search itself
/// excludes the target by ID, as the searches do); it
/// returns `Err` with a reason when the search itself
/// fails, and its own problems when only a place failed.
pub type SearchRun =
    Arc<dyn Fn(&AppSnapshot, &[AppSnapshot]) -> Result<SearchOutcome, String> + Send + Sync>;

#[derive(Clone)]
pub struct LeftoverSearch {
    pub name: &'static str,
    pub run: SearchRun,
}

/// One progress report while the searches run: how many
/// searches have finished, of how many in all, and which
/// search just finished. `search` and `app_id` are `None`
/// for the first report (nothing done) and the last
/// (finishing). The sink is called from worker threads, so
/// it must be quick and thread-safe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftoverProgress {
    pub done: usize,
    pub total: usize,
    pub search: Option<&'static str>,
    pub app_id: Option<String>,
}

pub type ProgressSink = Arc<dyn Fn(LeftoverProgress) + Send + Sync>;

/// The places [`merge_leftovers`] drops, supplied by the
/// caller: every known folder, UpkeepMe's own folder, and
/// the install folders of apps that are not being removed
/// (see [`cleanup_rules_for`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupRules {
    pub known_folders: Vec<String>,
    pub own_folder: Option<String>,
    pub other_install_folders: Vec<String>,
}

/// The finished list, its problems, and whether stopping
/// left searches unstarted.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LeftoverRunResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
    pub cancelled: bool,
}

/// The places to drop for `targets` removed from `all`:
/// `other_install_folders` are the known, non-empty install
/// folders of the apps in `all` that are not targets.
pub fn cleanup_rules_for(
    targets: &[AppSnapshot],
    all: &[AppSnapshot],
    known_folders: Vec<String>,
    own_folder: Option<String>,
) -> CleanupRules {
    let target_ids: Vec<&str> = targets.iter().map(|app| app.app.id.as_str()).collect();
    CleanupRules {
        known_folders,
        own_folder,
        other_install_folders: all
            .iter()
            .filter(|app| !target_ids.contains(&app.app.id.as_str()))
            .filter_map(|app| known_trimmed(&app.install_folder))
            .collect(),
    }
}

fn known_trimmed(value: &KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

/// Turn `input` into one list: duplicates merged, then the
/// places in `rules` dropped, then sorted by app, kind and
/// place. The result does not depend on the order of
/// `input`.
pub fn merge_leftovers(input: &[Leftover], rules: &CleanupRules) -> Vec<Leftover> {
    let mut merged: Vec<Merged> = Vec::new();
    for leftover in input {
        let key = (
            leftover.app_id.clone(),
            leftover.kind,
            normalize_location(&leftover.location),
        );
        match merged.iter_mut().find(|entry| entry.key == key) {
            Some(entry) => {
                entry.reasons.extend(leftover.reasons.iter().copied());
                if leftover.unnamed_score != 0
                    && !entry.unnamed_scores.contains(&leftover.unnamed_score)
                {
                    entry.unnamed_scores.push(leftover.unnamed_score);
                }
                entry.tickable &= leftover.tickable;
                entry.orphan |= leftover.orphan;
                // One copy refused is enough: keep its reason
                // so the merged item can show why it cannot
                // be ticked.
                entry.untickable_reason = entry
                    .untickable_reason
                    .clone()
                    .or_else(|| leftover.untickable_reason.clone());
            }
            None => merged.push(Merged {
                key,
                location: leftover.location.clone(),
                kind: leftover.kind,
                app_id: leftover.app_id.clone(),
                reasons: leftover.reasons.clone(),
                unnamed_scores: if leftover.unnamed_score != 0 {
                    vec![leftover.unnamed_score]
                } else {
                    Vec::new()
                },
                tickable: leftover.tickable,
                orphan: leftover.orphan,
                untickable_reason: leftover.untickable_reason.clone(),
            }),
        }
    }
    let mut result: Vec<Leftover> = merged
        .into_iter()
        .map(|entry| {
            let mut reasons = entry.reasons;
            reasons.sort_by_key(|reason| *reason as usize);
            reasons.dedup();
            let mut leftover = Leftover::new(entry.kind, entry.location, entry.app_id, reasons);
            leftover.set_unnamed_score(entry.unnamed_scores.into_iter().sum());
            leftover.set_tickable(entry.tickable);
            leftover.orphan = entry.orphan;
            if let Some(reason) = entry.untickable_reason {
                leftover.mark_untickable(reason);
            }
            leftover
        })
        .filter(|leftover| !is_dropped(leftover, rules))
        .collect();
    result.sort_by(|first, second| {
        first
            .app_id
            .cmp(&second.app_id)
            .then_with(|| kind_rank(first.kind).cmp(&kind_rank(second.kind)))
            .then_with(|| {
                normalize_location(&first.location).cmp(&normalize_location(&second.location))
            })
            .then_with(|| first.location.cmp(&second.location))
    });
    result
}

struct Merged {
    key: (String, LeftoverKind, String),
    location: String,
    kind: LeftoverKind,
    app_id: String,
    reasons: Vec<ConfidenceReason>,
    unnamed_scores: Vec<i32>,
    tickable: bool,
    orphan: bool,
    untickable_reason: Option<String>,
}

fn kind_rank(kind: LeftoverKind) -> usize {
    match kind {
        LeftoverKind::Folder => 0,
        LeftoverKind::File => 1,
        LeftoverKind::RegistryKey => 2,
        LeftoverKind::RegistryValue => 3,
    }
}

/// Whether `leftover` sits in a place `rules` drops: a
/// known folder, inside UpkeepMe's own folder, or a folder
/// that holds another installed app's install folder.
fn is_dropped(leftover: &Leftover, rules: &CleanupRules) -> bool {
    let is_file_system = matches!(leftover.kind, LeftoverKind::Folder | LeftoverKind::File);
    if is_file_system
        && rules
            .known_folders
            .iter()
            .any(|known| normalize_location(known) == normalize_location(&leftover.location))
    {
        return true;
    }
    if is_file_system
        && rules.own_folder.as_deref().is_some_and(|own| {
            !own.trim().is_empty() && path_is_at_or_below(&leftover.location, own)
        })
    {
        return true;
    }
    leftover.kind == LeftoverKind::Folder
        && rules
            .other_install_folders
            .iter()
            .any(|other| !other.trim().is_empty() && path_is_at_or_below(other, &leftover.location))
}

/// A place compared by whole path parts, case-insensitively,
/// ignoring quotes, spaces and separators at the ends.
fn normalize_location(location: &str) -> String {
    location.trim_matches(['"', ' ', '\\', '/']).to_lowercase()
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- The standard searches ---------------------------------------------

// ---- Running the searches ----------------------------------------------

struct Job {
    search: usize,
    target: usize,
}

struct JobResult {
    outcome: Result<SearchOutcome, String>,
}

/// Run every search for every target on worker threads and
/// return the merged list. Jobs are taken in search order,
/// then target order; results are assembled in that same
/// order before merging, so completion order never shows
/// in the result. `workers` of 0 means one. A search that
/// returns `Err` or panics becomes a problem named for that
/// search and the others go on. When `cancel` is set, no
/// further job is started and the result says so.
pub fn find_leftovers(
    searches: &[LeftoverSearch],
    targets: &[AppSnapshot],
    all: &[AppSnapshot],
    rules: &CleanupRules,
    workers: usize,
    cancel: &Cancel,
    progress: &ProgressSink,
) -> LeftoverRunResult {
    let jobs: Vec<Job> = searches
        .iter()
        .enumerate()
        .flat_map(|(search, _)| {
            targets
                .iter()
                .enumerate()
                .map(move |(target, _)| Job { search, target })
        })
        .collect();
    let total = jobs.len();
    progress(LeftoverProgress {
        done: 0,
        total,
        search: None,
        app_id: None,
    });
    if total == 0 {
        progress(LeftoverProgress {
            done: 0,
            total,
            search: None,
            app_id: None,
        });
        return LeftoverRunResult::default();
    }
    let queue = Arc::new(Mutex::new(
        jobs.iter()
            .enumerate()
            .map(|(index, job)| (index, job.search, job.target))
            .collect::<VecDeque<_>>(),
    ));
    let results: Arc<Mutex<Vec<Option<JobResult>>>> =
        Arc::new(Mutex::new((0..total).map(|_| None).collect()));
    let done = Arc::new(AtomicUsize::new(0));
    let searches = Arc::new(searches.to_vec());
    let targets = Arc::new(targets.to_vec());
    let all = Arc::new(all.to_vec());
    let worker_count = workers.clamp(1, total);
    let mut handles = Vec::new();
    for _ in 0..worker_count {
        let (queue, results, done, searches, targets, all) = (
            Arc::clone(&queue),
            Arc::clone(&results),
            Arc::clone(&done),
            Arc::clone(&searches),
            Arc::clone(&targets),
            Arc::clone(&all),
        );
        let cancel = cancel.clone();
        let progress = Arc::clone(progress);
        if let Ok(handle) = std::thread::Builder::new().spawn(move || {
            loop {
                if cancel.is_cancelled() {
                    return;
                }
                let Some((index, search_index, target_index)) = lock(&queue).pop_front() else {
                    return;
                };
                let search = &searches[search_index];
                let target = &targets[target_index];
                let outcome = catch_unwind(AssertUnwindSafe(|| (search.run)(target, &all)))
                    .unwrap_or_else(|_| Err("search stopped unexpectedly".to_owned()));
                lock(&results)[index] = Some(JobResult { outcome });
                let finished = done.fetch_add(1, Ordering::SeqCst) + 1;
                progress(LeftoverProgress {
                    done: finished,
                    total,
                    search: Some(search.name),
                    app_id: Some(target.app.id.clone()),
                });
            }
        }) {
            handles.push(handle);
        }
    }
    for handle in handles {
        let _ = handle.join();
    }
    let mut leftovers = Vec::new();
    let mut problems = Vec::new();
    let mut unstarted = 0;
    for (index, result) in lock(&results).iter().enumerate() {
        let Some(result) = result else {
            unstarted += 1;
            continue;
        };
        match &result.outcome {
            Ok(outcome) => {
                leftovers.extend(outcome.leftovers.iter().cloned());
                problems.extend(outcome.problems.iter().cloned());
            }
            Err(reason) => {
                let (name, app_id) = job_identity(searches.as_ref(), targets.as_ref(), index);
                problems.push(ScanProblem::new(name, app_id, reason.clone()));
            }
        }
    }
    if unstarted > 0 && !cancel.is_cancelled() {
        // No worker was available to take these jobs.
        for (index, result) in lock(&results).iter().enumerate() {
            if result.is_none() {
                let (name, app_id) = job_identity(searches.as_ref(), targets.as_ref(), index);
                problems.push(ScanProblem::new(
                    name,
                    app_id,
                    "worker could not start".to_owned(),
                ));
            }
        }
    }
    let cancelled = unstarted > 0 && cancel.is_cancelled();
    progress(LeftoverProgress {
        done: total - unstarted,
        total,
        search: None,
        app_id: None,
    });
    LeftoverRunResult {
        leftovers: merge_leftovers(&leftovers, rules),
        problems,
        cancelled,
    }
}

/// The (search name, app ID) for the `index`-th job, which
/// jobs were built search-major, then target order.
fn job_identity(
    searches: &[LeftoverSearch],
    targets: &[AppSnapshot],
    index: usize,
) -> (&'static str, String) {
    // `max(1)` keeps a run with no targets from dividing by
    // zero; it never happens, because there are no jobs then.
    let per_search = targets.len().max(1);
    let search_index = index.div_euclid(per_search);
    let target_index = index.rem_euclid(per_search);
    (
        searches
            .get(search_index)
            .map(|search| search.name)
            .unwrap_or("search"),
        targets
            .get(target_index)
            .map(|target| target.app.id.clone())
            .unwrap_or_default(),
    )
}
