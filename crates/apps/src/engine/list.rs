//! The growing app list. Each source is merged in once, and
//! rows already shown keep their ID and their place.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use upkeepme_core::app::{App, AppSource, KnownOrUnknown, SizeSource, SizeValue};
use upkeepme_core::merge::{merge_into_base, merge_registry_entries};

use super::SourceState;
use super::cache::CachedApp;
use super::details::FoundDetails;
use crate::types::ScanProblem;

#[derive(Default)]
pub(super) struct AppList {
    /// Everything that takes part in merging.
    merged: Vec<App>,
    /// Windows Features. They have their own names, folders
    /// and commands, so a match with an app could only be a
    /// mistake. They are listed and never merged.
    features: Vec<App>,
}

impl AppList {
    pub fn add_registry(&mut self, apps: Vec<App>) -> Vec<ScanProblem> {
        self.merged = merge_registry_entries(apps);
        self.drop_repeated_ids()
    }

    pub fn add(&mut self, apps: Vec<App>) -> Vec<ScanProblem> {
        let place: HashMap<String, usize> = self
            .merged
            .iter()
            .enumerate()
            .map(|(index, app)| (app.id.clone(), index))
            .collect();
        self.merged = merge_into_base(std::mem::take(&mut self.merged), apps);
        // Merging sorts by ID. Put the rows already shown back
        // where they were, with new rows after them.
        self.merged
            .sort_by_key(|app| place.get(&app.id).copied().unwrap_or(usize::MAX));
        self.drop_repeated_ids()
    }

    pub fn add_features(&mut self, apps: Vec<App>) -> Vec<ScanProblem> {
        self.features = apps;
        self.drop_repeated_ids()
    }

    /// Two rows with one ID would share a tick box. The first
    /// is kept and the other is reported.
    fn drop_repeated_ids(&mut self) -> Vec<ScanProblem> {
        let mut seen = HashSet::new();
        let mut problems = Vec::new();
        for list in [&mut self.merged, &mut self.features] {
            list.retain(|app| {
                let first = seen.insert(app.id.clone());
                if !first {
                    problems.push(ScanProblem::new(
                        "merge",
                        app.id.clone(),
                        "two entries have the same ID, so only the first is listed",
                    ));
                }
                first
            });
        }
        problems
    }

    /// The apps that can use a folder, for the folder scan.
    pub fn merged(&self) -> &[App] {
        &self.merged
    }

    pub fn fill_details(&mut self, found: &HashMap<String, FoundDetails>) {
        fill_details(&mut self.merged, found);
    }

    pub fn iter(&self) -> impl Iterator<Item = &App> {
        self.merged.iter().chain(&self.features)
    }

    pub fn snapshot(&self) -> Arc<Vec<App>> {
        Arc::new(self.iter().cloned().collect())
    }

    /// The registry size waiting to be checked, if any.
    pub fn size_of(&self, id: &str) -> Option<&SizeValue> {
        self.merged
            .iter()
            .find(|app| app.id == id)
            .and_then(|app| app.size.as_known())
    }

    pub fn set_size(&mut self, id: &str, size: KnownOrUnknown<SizeValue>) {
        if let Some(app) = self.merged.iter_mut().find(|app| app.id == id) {
            app.size = size;
        }
    }
}

/// Fills details that are missing. A known one is never changed.
pub(super) fn fill_details(apps: &mut [App], found: &HashMap<String, FoundDetails>) {
    for app in apps {
        let Some(details) = found.get(&app.id) else {
            continue;
        };
        if let Some(folder) = &details.install_folder
            && !app.install_folder.is_known()
        {
            app.install_folder = KnownOrUnknown::known(folder.clone());
        }
        if let Some(date) = details.install_date
            && !app.install_date.is_known()
        {
            app.install_date = KnownOrUnknown::known(date);
        }
        if let Some(icon) = &details.icon_source
            && !app.icon_source.is_known()
        {
            app.icon_source = KnownOrUnknown::known(icon.clone());
        }
    }
}

/// The saved rows still worth showing: those whose source has
/// not answered and that the live list does not have yet.
pub(super) fn cached_rows_left(
    saved: &[CachedApp],
    live: &AppList,
    sources: &[(AppSource, SourceState)],
) -> Vec<CachedApp> {
    let ids: HashSet<&str> = live.iter().map(|app| app.id.as_str()).collect();
    saved
        .iter()
        .filter(|row| {
            !ids.contains(row.id.as_str())
                && sources
                    .iter()
                    .any(|(source, state)| *source == row.source && *state == SourceState::Waiting)
        })
        .cloned()
        .collect()
}

/// Sizes measured last time, for apps that have not changed
/// folder or version since.
pub(super) fn measured_before(saved: &[CachedApp], app: &App) -> Option<u64> {
    saved
        .iter()
        .find(|row| row.id == app.id)
        .filter(|row| {
            row.install_folder.as_ref() == app.install_folder.as_known()
                && row.version.as_ref() == app.version.as_known()
        })
        .and_then(|row| row.size.as_ref())
        .filter(|size| size.source == SizeSource::Measured)
        .map(|size| size.bytes)
}
