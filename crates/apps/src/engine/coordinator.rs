//! One scan, from the saved list to the last icon.
//!
//! A single thread owns the list. Workers only send messages
//! to it, so nothing here needs a lock and nothing can wait
//! forever: every stage has a time limit.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use upkeepme_core::app::AppSource;

use super::cache::{CachedApp, decode, encode, source_name};
use super::details::FoundDetails;
use super::icons::{IconImage, IconJob};
use super::list::{AppList, cached_rows_left};
use super::sizes::{SizeJob, settle_size};
use super::{
    Busy, Cancel, Outlet, ScanInputs, ScanLimits, ScanOutcome, ScanUpdate, SourceState, lock,
};
use crate::types::{ScanProblem, ScanResult};

mod start;

/// The merge order. Registry first, then the sources that only
/// read a few files, then the Store. A later source waits for
/// the earlier ones, so the result never depends on timing.
const MERGE_ORDER: [AppSource; 5] = [
    AppSource::Registry,
    AppSource::Steam,
    AppSource::Scoop,
    AppSource::Chocolatey,
    AppSource::Store,
];

/// How often to look at the cancel flag while waiting.
const HEARTBEAT: Duration = Duration::from_millis(25);

enum Message {
    Details(HashMap<String, FoundDetails>),
    Source(AppSource, Result<ScanResult, String>),
    Size(String, Result<u64, String>),
    Icon(Option<(IconJob, IconImage)>),
}

struct Source {
    source: AppSource,
    state: SourceState,
    /// `None` until it is started.
    deadline: Option<Instant>,
    limit: Duration,
    cancel: Cancel,
    /// Finished, waiting for its turn to be merged.
    ready: Option<ScanResult>,
}

struct Coordinator {
    inputs: ScanInputs,
    limits: ScanLimits,
    cancel: Cancel,
    busy: Arc<Busy>,
    outlet: Outlet,
    sender: Sender<Message>,
    receiver: Receiver<Message>,

    list: AppList,
    sources: Vec<Source>,
    merged: usize,
    features_added: bool,
    /// Every uninstall key could be listed.
    registry_complete: bool,
    fingerprint: Option<String>,
    saved: Vec<CachedApp>,

    background_started: bool,
    size_jobs: Arc<Mutex<VecDeque<SizeJob>>>,
    sizes_open: HashSet<String>,
    icon_jobs: Arc<Mutex<VecDeque<IconJob>>>,
    /// The last job made for each app. An app is asked for
    /// again when more is known about it.
    icons_asked: HashMap<String, IconJob>,
    icons_open: usize,
    icon_bytes: usize,
    last_background: Instant,
    /// Sizes or icons were given up on, so do not save.
    stalled: bool,

    pending: ScanUpdate,
    apps_changed: bool,
    cached_changed: bool,
    changed: bool,
    last_sent: Option<Instant>,
}

pub(super) fn run(
    inputs: ScanInputs,
    limits: ScanLimits,
    cancel: Cancel,
    busy: Arc<Busy>,
    outlet: Outlet,
) {
    let (sender, receiver) = channel();
    let source = |source: AppSource, limit: Duration| Source {
        source,
        state: SourceState::Waiting,
        deadline: None,
        limit,
        cancel: cancel.child(),
        ready: None,
    };
    let mut sources: Vec<Source> = MERGE_ORDER
        .iter()
        .map(|name| source(*name, limits.source))
        .collect();
    sources.push(source(AppSource::WindowsFeature, limits.features));
    sources.push(source(AppSource::Unregistered, limits.folders));
    Coordinator {
        inputs,
        limits,
        cancel,
        busy,
        outlet,
        sender,
        receiver,
        list: AppList::default(),
        sources,
        merged: 0,
        features_added: false,
        registry_complete: false,
        fingerprint: None,
        saved: Vec::new(),
        background_started: false,
        size_jobs: Arc::default(),
        sizes_open: HashSet::new(),
        icon_jobs: Arc::default(),
        icons_asked: HashMap::new(),
        icons_open: 0,
        icon_bytes: 0,
        last_background: Instant::now(),
        stalled: false,
        pending: ScanUpdate::default(),
        apps_changed: false,
        cached_changed: false,
        changed: true,
        last_sent: None,
    }
    .run();
}

impl Coordinator {
    fn run(mut self) {
        self.start_quick_sources();
        self.load_saved_list();
        loop {
            if self.cancel.is_cancelled() {
                self.finish(ScanOutcome::Cancelled);
                return;
            }
            self.expire();
            self.merge_what_is_ready();
            if self.is_done() {
                self.save_list();
                self.finish(ScanOutcome::Complete);
                return;
            }
            self.send_if_due();
            match self.receiver.recv_timeout(self.wait_time()) {
                Ok(message) => {
                    self.handle(message);
                    while let Ok(message) = self.receiver.try_recv() {
                        self.handle(message);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                // This struct holds a sender, so the channel
                // cannot close. Waiting is the safe answer.
                Err(RecvTimeoutError::Disconnected) => std::thread::sleep(HEARTBEAT),
            }
        }
    }

    // ---- Receiving results ----

    fn handle(&mut self, message: Message) {
        match message {
            Message::Details(found) => {
                // Too late once the folder scan has been given up.
                if matches!(self.state(AppSource::Unregistered), SourceState::Waiting) {
                    self.list.fill_details(&found);
                    self.changed = true;
                }
            }
            Message::Source(name, result) => {
                let Some(source) = self.sources.iter_mut().find(|entry| entry.source == name)
                else {
                    return;
                };
                if source.state != SourceState::Waiting || source.ready.is_some() {
                    // Too late: it was already reported as failed.
                    return;
                }
                match result {
                    Ok(result) if result.apps.is_empty() && !result.problems.is_empty() => {
                        let reason = result.problems[0].reason.clone();
                        self.pending.problems.extend(result.problems);
                        self.source_failed_quietly(name, reason);
                    }
                    Ok(result) => source.ready = Some(result),
                    Err(reason) => self.source_failed(name, reason),
                }
            }
            Message::Size(id, size) => {
                if self.sizes_open.remove(&id) {
                    self.last_background = Instant::now();
                    self.apply_size(&id, size);
                }
            }
            Message::Icon(icon) => {
                self.icons_open = self.icons_open.saturating_sub(1);
                self.last_background = Instant::now();
                // An answer to an older job must not replace the
                // answer to a better one.
                if let Some((job, image)) = icon
                    && self.icons_asked.get(&job.id) == Some(&job)
                {
                    self.icon_bytes += image.rgba.len();
                    if self.icon_bytes <= self.limits.icon_bytes {
                        self.pending.icons.push((job.id, Arc::new(image)));
                        self.changed = true;
                    } else {
                        // Full. The remaining rows show a letter.
                        self.icons_open -= drain(&self.icon_jobs).min(self.icons_open);
                    }
                }
            }
        }
    }

    fn apply_size(&mut self, id: &str, measured: Result<u64, String>) {
        let size = settle_size(self.list.size_of(id), measured);
        self.list.set_size(id, size);
        self.apps_changed = true;
        self.changed = true;
    }

    fn source_failed(&mut self, name: AppSource, reason: String) {
        self.pending.problems.push(ScanProblem::new(
            source_name(name),
            "the whole source",
            reason.clone(),
        ));
        self.source_failed_quietly(name, reason);
    }

    /// The problem itself is already in the list.
    fn source_failed_quietly(&mut self, name: AppSource, reason: String) {
        if let Some(source) = self.sources.iter_mut().find(|entry| entry.source == name) {
            source.state = SourceState::Failed(reason);
            source.cancel.cancel();
        }
        self.cached_changed = true;
        self.changed = true;
    }

    // ---- Moving on ----

    /// Give up on whatever has run out of time.
    fn expire(&mut self) {
        let now = Instant::now();
        let late: Vec<AppSource> = self
            .sources
            .iter()
            .filter(|source| {
                source.state == SourceState::Waiting
                    && source.ready.is_none()
                    && source.deadline.is_some_and(|deadline| now >= deadline)
            })
            .map(|source| source.source)
            .collect();
        for name in late {
            self.source_failed(name, "took too long".to_owned());
        }
        if self.background_open()
            && now.duration_since(self.last_background) >= self.limits.background_stall
        {
            self.stalled = true;
            drain(&self.size_jobs);
            drain(&self.icon_jobs);
            self.icons_open = 0;
            for id in std::mem::take(&mut self.sizes_open) {
                self.apply_size(&id, Err("measuring the folder took too long".to_owned()));
            }
        }
    }

    fn merge_what_is_ready(&mut self) {
        while let Some(name) = MERGE_ORDER.get(self.merged).copied() {
            if !self.take_ready(name) {
                break;
            }
            self.merged += 1;
            if self.merged == MERGE_ORDER.len() {
                self.start_icons();
                self.start_folder_scan();
            }
        }
        if self.merged > 0 && !self.features_added {
            self.features_added = self.take_ready(AppSource::WindowsFeature);
        }
        if self.merged == MERGE_ORDER.len()
            && !self.background_started
            && self.take_ready(AppSource::Unregistered)
        {
            self.start_background();
        }
    }

    /// Add a finished source to the list. True when it is
    /// settled, whether it worked or not.
    fn take_ready(&mut self, name: AppSource) -> bool {
        let Some(source) = self.sources.iter_mut().find(|entry| entry.source == name) else {
            return true;
        };
        let Some(result) = source.ready.take() else {
            return source.state != SourceState::Waiting;
        };
        source.state = SourceState::Done(result.apps.len());
        self.pending.problems.extend(result.problems);
        let problems = match name {
            AppSource::Registry => self.list.add_registry(result.apps),
            AppSource::WindowsFeature => self.list.add_features(result.apps),
            _ => self.list.add(result.apps),
        };
        self.pending.problems.extend(problems);
        self.apps_changed = true;
        self.cached_changed = true;
        self.changed = true;
        true
    }

    fn state(&self, name: AppSource) -> SourceState {
        self.sources
            .iter()
            .find(|entry| entry.source == name)
            .map_or(SourceState::Waiting, |entry| entry.state.clone())
    }

    fn background_open(&self) -> bool {
        !self.sizes_open.is_empty() || self.icons_open > 0
    }

    fn is_done(&self) -> bool {
        self.background_started
            && !self.background_open()
            && self
                .sources
                .iter()
                .all(|source| source.state != SourceState::Waiting)
    }

    // ---- The saved list ----

    fn load_saved_list(&mut self) {
        let inventory = (self.inputs.inventory)();
        self.registry_complete = inventory.registry.is_some();
        self.fingerprint = inventory.fingerprint();
        let Some(fingerprint) = &self.fingerprint else {
            return;
        };
        // No list, or one that cannot be used, is not a problem
        // for the user: the scan simply starts from nothing.
        if let Ok(Some(text)) = self.inputs.cache.read()
            && let Ok(saved) = decode(&text, fingerprint, self.inputs.clock.now())
        {
            self.saved = saved;
            self.cached_changed = true;
            self.changed = true;
        }
    }

    /// Save a complete list only. A list with a gap would look
    /// complete tomorrow.
    fn save_list(&mut self) {
        let complete = !self.stalled
            && self
                .sources
                .iter()
                .all(|source| matches!(source.state, SourceState::Done(_)));
        if !complete {
            return;
        }
        // An app may have come or gone during the scan.
        let now = (self.inputs.inventory)().fingerprint();
        let Some(fingerprint) = now.filter(|now| self.fingerprint.as_ref() == Some(now)) else {
            return;
        };
        let text = encode(&self.list.snapshot(), &fingerprint, self.inputs.clock.now());
        if let Err(reason) = self.inputs.cache.write(&text) {
            self.pending
                .problems
                .push(ScanProblem::new("cache", "the saved app list", reason));
        }
    }

    // ---- Sending updates ----

    fn wait_time(&self) -> Duration {
        let until_due = match self.last_sent {
            Some(last) if self.changed => {
                self.limits.update_interval.saturating_sub(last.elapsed())
            }
            _ => HEARTBEAT,
        };
        until_due.min(HEARTBEAT)
    }

    fn send_if_due(&mut self) {
        let due = self
            .last_sent
            .is_none_or(|last| last.elapsed() >= self.limits.update_interval);
        if self.changed && due {
            self.send(None);
        }
    }

    fn finish(&mut self, outcome: ScanOutcome) {
        // Stops workers that are still running.
        self.cancel.cancel();
        // The last update keeps to the same pace.
        if let Some(last) = self.last_sent {
            std::thread::sleep(self.limits.update_interval.saturating_sub(last.elapsed()));
        }
        self.send(Some(outcome));
    }

    fn send(&mut self, outcome: Option<ScanOutcome>) {
        let mut update = std::mem::take(&mut self.pending);
        update.outcome = outcome;
        update.sizes_left = self.sizes_open.len();
        update.sources = self
            .sources
            .iter()
            .map(|source| (source.source, source.state.clone()))
            .collect();
        if self.apps_changed {
            update.apps = Some(self.list.snapshot());
        }
        if self.cached_changed && !self.saved.is_empty() {
            update.cached = Some(Arc::new(cached_rows_left(
                &self.saved,
                &self.list,
                &update.sources,
            )));
        }
        self.apps_changed = false;
        self.cached_changed = false;
        self.changed = false;
        self.last_sent = Some(Instant::now());
        self.outlet.send(update);
    }
}

/// Forget the jobs nobody has started, and say how many.
fn drain<T>(jobs: &Mutex<VecDeque<T>>) -> usize {
    std::mem::take(&mut *lock(jobs)).len()
}
