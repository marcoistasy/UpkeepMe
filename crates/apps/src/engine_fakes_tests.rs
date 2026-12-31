//! Fake sources, measurers, icons and saved lists for the
//! engine tests.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use upkeepme_core::app::{
    App, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView,
};

use crate::engine::cache::{CacheStore, Inventory};
use crate::engine::icons::{IconImage, IconJob, IconLoader};
use crate::engine::sizes::{FolderMeasurer, SystemFolders};
use crate::engine::{
    ScanEngine, ScanInputs, ScanLimits, ScanUpdate, SourceFn, SourceState, UpdateSink,
};
use crate::types::{Clock, ScanProblem, ScanResult};

// ---- Fakes ----

pub(crate) fn registry_app(key: &str, name: &str, folder: Option<&str>) -> App {
    let mut app = App::from_registry_key(
        RegistryKeyRef {
            hive: RegistryHive::LocalMachine,
            view: RegistryView::View64,
            subkey: key.to_owned(),
        },
        KnownOrUnknown::known(name.to_owned()),
    );
    if let Some(folder) = folder {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    app.uninstall_command = KnownOrUnknown::known(format!("remove-{key}"));
    app
}

pub(crate) fn other_app(source: AppSource, id: &str, name: &str, folder: Option<&str>) -> App {
    let mut app = App::from_source(source, id, KnownOrUnknown::known(name.to_owned()));
    app.not_registered = source == AppSource::Unregistered;
    if let Some(folder) = folder {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    app
}

pub(crate) fn found(apps: Vec<App>) -> SourceFn {
    Arc::new(move |_| ScanResult {
        apps: apps.clone(),
        problems: Vec::new(),
    })
}

pub(crate) fn slow(delay: Duration, apps: Vec<App>) -> SourceFn {
    Arc::new(move |_| {
        std::thread::sleep(delay);
        ScanResult {
            apps: apps.clone(),
            problems: Vec::new(),
        }
    })
}

/// A door a fake source waits behind until the test opens it.
#[derive(Default)]
pub(crate) struct Door {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Door {
    pub(crate) fn open(&self) {
        *self.open.lock().expect("door") = true;
        self.changed.notify_all();
    }

    pub(crate) fn wait(&self) {
        let mut open = self.open.lock().expect("door");
        while !*open {
            open = self.changed.wait(open).expect("door");
        }
    }
}

pub(crate) fn behind(door: &Arc<Door>, apps: Vec<App>) -> SourceFn {
    let door = Arc::clone(door);
    Arc::new(move |_| {
        door.wait();
        ScanResult {
            apps: apps.clone(),
            problems: Vec::new(),
        }
    })
}

#[derive(Default)]
pub(crate) struct MemoryCache {
    pub(crate) text: Mutex<Option<String>>,
    pub(crate) writes: AtomicUsize,
    pub(crate) fail_writes: AtomicBool,
}

impl CacheStore for MemoryCache {
    fn read(&self) -> Result<Option<String>, String> {
        Ok(self.text.lock().expect("cache").clone())
    }

    fn write(&self, text: &str) -> Result<(), String> {
        if self.fail_writes.load(Ordering::SeqCst) {
            return Err("disk full".to_owned());
        }
        self.writes.fetch_add(1, Ordering::SeqCst);
        *self.text.lock().expect("cache") = Some(text.to_owned());
        Ok(())
    }
}

pub(crate) struct FixedClock;

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(1_800_000_000)
    }
}

pub(crate) struct FakeMeasurer<F>(pub(crate) F);

impl<F: Fn(&str) -> Result<u64, String> + Send + Sync> FolderMeasurer for FakeMeasurer<F> {
    fn measure(&self, folder: &str, _: &dyn Fn() -> bool) -> Result<u64, String> {
        (self.0)(folder)
    }
}

pub(crate) struct FakeIcons<F>(pub(crate) F);

impl<F: Fn(&IconJob) -> Option<IconImage> + Send + Sync> IconLoader for FakeIcons<F> {
    fn load(&self, job: &IconJob) -> Option<IconImage> {
        (self.0)(job)
    }
}

pub(crate) fn names(names: &[&str]) -> Option<Vec<String>> {
    Some(names.iter().map(|name| (*name).to_owned()).collect())
}

pub(crate) fn full_inventory() -> Inventory {
    Inventory {
        registry: names(&["a", "b"]),
        store: names(&["s"]),
    }
}

pub(crate) fn inputs() -> ScanInputs {
    ScanInputs {
        registry: found(vec![
            registry_app("b", "Beta", Some(r"C:\Apps\Beta")),
            registry_app("a", "Alpha", Some(r"C:\Apps\Alpha")),
        ]),
        steam: found(Vec::new()),
        scoop: found(Vec::new()),
        chocolatey: found(Vec::new()),
        store: found(vec![other_app(
            AppSource::Store,
            "store.pkg",
            "Storefront",
            None,
        )]),
        features: found(vec![other_app(
            AppSource::WindowsFeature,
            "feature.x",
            "Feature X",
            None,
        )]),
        details: Arc::new(|_, _| Default::default()),
        folders: Arc::new(|_, _| ScanResult {
            apps: vec![other_app(
                AppSource::Unregistered,
                r"C:\Apps\Loose",
                "Loose",
                Some(r"C:\Apps\Loose"),
            )],
            problems: Vec::new(),
        }),
        inventory: Arc::new(full_inventory),
        measurer: Arc::new(FakeMeasurer(|_: &str| Ok(1234))),
        icons: Arc::new(FakeIcons(|_: &IconJob| None)),
        cache: Arc::new(MemoryCache::default()),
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

/// Everything one or more scans sent, with arrival times.
#[derive(Clone, Default)]
pub(crate) struct Log(Arc<(Mutex<Arrivals>, Condvar)>);

type Arrivals = Vec<(Instant, ScanUpdate)>;

impl Log {
    pub(crate) fn sink(&self) -> UpdateSink {
        let log = self.clone();
        Arc::new(move |update| {
            log.0.0.lock().expect("log").push((Instant::now(), update));
            log.0.1.notify_all();
        })
    }

    /// Wait until `ready` is true for the updates so far.
    pub(crate) fn wait(
        &self,
        what: &str,
        ready: impl Fn(&[ScanUpdate]) -> bool,
    ) -> Vec<ScanUpdate> {
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut log = self.0.0.lock().expect("log");
        loop {
            let updates: Vec<ScanUpdate> = log.iter().map(|(_, update)| update.clone()).collect();
            if ready(&updates) {
                return updates;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            assert!(!left.is_zero(), "timed out waiting for {what}");
            log = self.0.1.wait_timeout(log, left).expect("log").0;
        }
    }

    pub(crate) fn finished(&self, generation: u64) -> Vec<ScanUpdate> {
        self.wait("the scan to finish", |updates| {
            updates
                .iter()
                .any(|update| update.generation == generation && update.outcome.is_some())
        })
    }

    pub(crate) fn times(&self) -> Vec<Instant> {
        self.0.0.lock().expect("log").iter().map(|e| e.0).collect()
    }
}

pub(crate) fn scan(inputs: ScanInputs, limits: ScanLimits) -> Vec<ScanUpdate> {
    let log = Log::default();
    let engine = ScanEngine::new(inputs, limits);
    let generation = engine.start(log.sink());
    log.finished(generation)
}

pub(crate) fn last_apps(updates: &[ScanUpdate]) -> Vec<App> {
    updates
        .iter()
        .rev()
        .find_map(|update| update.apps.as_deref().cloned())
        .unwrap_or_default()
}

pub(crate) fn app_names(updates: &[ScanUpdate]) -> Vec<String> {
    last_apps(updates)
        .iter()
        .map(|app| app.name.as_known().cloned().unwrap_or_default())
        .collect()
}

pub(crate) fn state(updates: &[ScanUpdate], source: AppSource) -> SourceState {
    updates
        .last()
        .and_then(|update| update.sources.iter().find(|(name, _)| *name == source))
        .map(|(_, state)| state.clone())
        .expect("every update lists every source")
}

pub(crate) fn problems(updates: &[ScanUpdate]) -> Vec<ScanProblem> {
    updates
        .iter()
        .flat_map(|update| update.problems.clone())
        .collect()
}
