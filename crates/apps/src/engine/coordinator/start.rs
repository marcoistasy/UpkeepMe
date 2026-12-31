//! Starting a scan's worker threads. Each one only sends
//! messages back, and a panic in one is caught there.

use std::collections::{HashMap, VecDeque};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use upkeepme_core::app::{AppSource, KnownOrUnknown};

use super::{Coordinator, Message};
use crate::engine::icons::IconJob;
use crate::engine::list::{fill_details, measured_before};
use crate::engine::sizes::plan_sizes;
use crate::engine::{Cancel, SourceState, lock};
use crate::types::ScanResult;

impl Coordinator {
    pub(super) fn start_quick_sources(&mut self) {
        for (source, work) in [
            (AppSource::Registry, Arc::clone(&self.inputs.registry)),
            (AppSource::Steam, Arc::clone(&self.inputs.steam)),
            (AppSource::Scoop, Arc::clone(&self.inputs.scoop)),
            (AppSource::Chocolatey, Arc::clone(&self.inputs.chocolatey)),
            (AppSource::Store, Arc::clone(&self.inputs.store)),
            (AppSource::WindowsFeature, Arc::clone(&self.inputs.features)),
        ] {
            self.start_source(source, move |cancel| work(cancel));
        }
    }

    fn start_source(
        &mut self,
        name: AppSource,
        work: impl FnOnce(&Cancel) -> ScanResult + Send + 'static,
    ) {
        let Some(guard) = self.busy.enter(name) else {
            self.source_failed(name, "still busy with an earlier scan".to_owned());
            return;
        };
        let Some(source) = self.sources.iter_mut().find(|entry| entry.source == name) else {
            return;
        };
        source.deadline = Some(Instant::now() + source.limit);
        let cancel = source.cancel.clone();
        let sender = self.sender.clone();
        std::thread::spawn(move || {
            let _guard = guard;
            let result = catch_unwind(AssertUnwindSafe(|| work(&cancel)))
                .map_err(|_| "stopped unexpectedly".to_owned());
            // Fails only when the scan is already over.
            let _ = sender.send(Message::Source(name, result));
        });
    }

    pub(super) fn start_folder_scan(&mut self) {
        // Without the full registry list, every installed app
        // would look like a forgotten folder.
        if !self.registry_complete
            || matches!(self.state(AppSource::Registry), SourceState::Failed(_))
        {
            self.source_failed(
                AppSource::Unregistered,
                "skipped, because the list of registered apps is incomplete".to_owned(),
            );
            return;
        }
        let mut apps = self.list.merged().to_vec();
        let details = Arc::clone(&self.inputs.details);
        let work = Arc::clone(&self.inputs.folders);
        let sender = self.sender.clone();
        self.start_source(AppSource::Unregistered, move |cancel| {
            // A bug here must not cost the folder scan.
            let found =
                catch_unwind(AssertUnwindSafe(|| details(&apps, cancel))).unwrap_or_default();
            fill_details(&mut apps, &found);
            // Sent before this source's own answer, so the rows
            // are complete when folders merge into them.
            let _ = sender.send(Message::Details(found));
            work(&apps, cancel)
        });
    }

    pub(super) fn start_background(&mut self) {
        self.background_started = true;
        self.last_background = Instant::now();
        let apps = self.list.merged().to_vec();
        let plan = plan_sizes(&apps, &self.inputs.system_folders);
        for (id, reason) in plan.unknown {
            self.list.set_size(&id, KnownOrUnknown::unknown(reason));
        }
        let by_id: HashMap<&str, _> = apps.iter().map(|app| (app.id.as_str(), app)).collect();
        for job in plan.jobs {
            let before = by_id
                .get(job.id.as_str())
                .and_then(|app| measured_before(&self.saved, app));
            if let Some(bytes) = before {
                self.apply_size(&job.id, Ok(bytes));
            } else {
                self.sizes_open.insert(job.id.clone());
                lock(&self.size_jobs).push_back(job);
            }
        }
        for _ in 0..self.limits.size_workers.min(self.sizes_open.len()) {
            let jobs = Arc::clone(&self.size_jobs);
            let measurer = Arc::clone(&self.inputs.measurer);
            let (sender, cancel) = (self.sender.clone(), self.cancel.clone());
            std::thread::spawn(move || {
                while let Some(job) = next_job(&jobs, &cancel) {
                    let size = catch_unwind(AssertUnwindSafe(|| {
                        measurer.measure(&job.folder, &|| cancel.is_cancelled())
                    }))
                    .unwrap_or_else(|_| Err("measuring stopped unexpectedly".to_owned()));
                    if sender.send(Message::Size(job.id, size)).is_err() {
                        return;
                    }
                }
            });
        }
        self.start_icons();
        self.apps_changed = true;
        self.changed = true;
    }

    pub(super) fn start_icons(&mut self) {
        let mut added = 0;
        {
            let mut jobs = lock(&self.icon_jobs);
            // Visible apps first: the others are rarely shown.
            let mut wanted: Vec<_> = self.list.merged().iter().collect();
            wanted.sort_by_key(|app| app.system_component || app.is_update);
            for app in wanted {
                // The place of an icon may only be found after the
                // first look, so a changed job is looked at again.
                if let Some(job) = IconJob::for_app(app)
                    && self.icons_asked.get(&job.id) != Some(&job)
                {
                    self.icons_asked.insert(job.id.clone(), job.clone());
                    jobs.push_back(job);
                    added += 1;
                }
            }
        }
        self.icons_open += added;
        for _ in 0..self.limits.icon_workers.min(added) {
            let jobs = Arc::clone(&self.icon_jobs);
            let icons = Arc::clone(&self.inputs.icons);
            let (sender, cancel) = (self.sender.clone(), self.cancel.clone());
            std::thread::spawn(move || {
                while let Some(job) = next_job(&jobs, &cancel) {
                    let icon = catch_unwind(AssertUnwindSafe(|| icons.load(&job)))
                        .ok()
                        .flatten()
                        .map(|image| (job, image));
                    if sender.send(Message::Icon(icon)).is_err() {
                        return;
                    }
                }
            });
        }
    }
}

fn next_job<T>(jobs: &Mutex<VecDeque<T>>, cancel: &Cancel) -> Option<T> {
    if cancel.is_cancelled() {
        return None;
    }
    lock(jobs).pop_front()
}
