//! Running the scan (step 3g): every source on its own
//! thread, one list that grows as they finish, then sizes and
//! icons in the background.
//!
//! What a caller can rely on:
//! - A source that fails, hangs or panics is reported, and the
//!   others carry on.
//! - The registry apps come first. The quick sources are then
//!   merged in a fixed order, so the same PC always gives the
//!   same list.
//! - A row never changes its ID or its place in the list.
//! - Updates carry their scan's number, and nothing from an
//!   older scan is delivered once a newer one has started.
//! - At most one update every 100 ms.
//!
//! Behaviour port of `ApplicationUninstallerFactory.cs` in
//! `ref/bcu/source/UninstallTools/Factory/` (BCU, Apache-2.0)
//! for the order of the stages: registry, then the other
//! managers, then folders on disk, always merged last.

pub mod cache;
mod coordinator;
pub mod details;
pub mod icons;
mod list;
pub mod ownership;
pub(crate) mod real;
pub mod sizes;

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use upkeepme_core::app::{App, AppSource};

use crate::types::{Clock, ScanProblem, ScanResult};
use cache::{CacheStore, CachedApp, Inventory};
use details::FoundDetails;
use icons::{IconImage, IconLoader};
use sizes::{FolderMeasurer, SystemFolders};

/// Tells a worker to stop. A worker that never looks is
/// simply no longer listened to.
#[derive(Debug, Clone, Default)]
pub struct Cancel {
    own: Arc<AtomicBool>,
    scan: Option<Arc<AtomicBool>>,
}

impl Cancel {
    pub fn cancel(&self) {
        self.own.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.own.load(Ordering::SeqCst)
            || self
                .scan
                .as_ref()
                .is_some_and(|scan| scan.load(Ordering::SeqCst))
    }

    /// Stops on its own, or together with this one.
    fn child(&self) -> Self {
        Self {
            own: Arc::default(),
            scan: Some(Arc::clone(&self.own)),
        }
    }
}

pub type SourceFn = Arc<dyn Fn(&Cancel) -> ScanResult + Send + Sync>;
/// The folder scan needs every app found so far, to skip the
/// folders they use.
pub type FolderFn = Arc<dyn Fn(&[App], &Cancel) -> ScanResult + Send + Sync>;

/// Everything a scan reads from the outside world. Demo mode
/// never builds one of these.
#[derive(Clone)]
pub struct ScanInputs {
    pub registry: SourceFn,
    pub steam: SourceFn,
    pub scoop: SourceFn,
    pub chocolatey: SourceFn,
    pub store: SourceFn,
    pub features: SourceFn,
    /// Missing folders and dates, by app ID. Runs before `folders`.
    pub details: DetailsFn,
    pub folders: FolderFn,
    pub inventory: Arc<dyn Fn() -> Inventory + Send + Sync>,
    pub measurer: Arc<dyn FolderMeasurer>,
    pub icons: Arc<dyn IconLoader>,
    pub cache: Arc<dyn CacheStore>,
    pub clock: Arc<dyn Clock>,
    pub system_folders: SystemFolders,
}

pub type DetailsFn =
    Arc<dyn Fn(&[App], &Cancel) -> std::collections::HashMap<String, FoundDetails> + Send + Sync>;

/// Time and memory limits. Tests shorten the times.
#[derive(Debug, Clone)]
pub struct ScanLimits {
    /// Registry, Steam, Scoop, Chocolatey and Store.
    pub source: Duration,
    /// Windows Features. The query stops itself at 40 seconds.
    pub features: Duration,
    pub folders: Duration,
    /// Give up on sizes and icons after this long without one.
    pub background_stall: Duration,
    /// The shortest time between two updates.
    pub update_interval: Duration,
    pub size_workers: usize,
    pub icon_workers: usize,
    /// Pixels kept for all icons together.
    pub icon_bytes: usize,
}

impl Default for ScanLimits {
    fn default() -> Self {
        Self {
            source: Duration::from_secs(20),
            features: Duration::from_secs(45),
            folders: Duration::from_secs(120),
            background_stall: Duration::from_secs(30),
            update_interval: Duration::from_millis(100),
            size_workers: 2,
            icon_workers: 2,
            icon_bytes: 16 * 1024 * 1024,
        }
    }
}

/// How far one source has got.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceState {
    Waiting,
    /// Finished, with the number of entries it gave.
    Done(usize),
    /// Nothing usable. The list is missing these apps.
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScanOutcome {
    Complete,
    Cancelled,
}

/// One update. Fields that did not change are empty.
#[derive(Debug, Clone, Default)]
pub struct ScanUpdate {
    /// Which scan this belongs to. Compare it with
    /// [`ScanEngine::generation`] again on the UI thread: an
    /// update may already be waiting there when a new scan
    /// starts.
    pub generation: u64,
    /// The whole live list. Rows keep their order.
    pub apps: Option<Arc<Vec<App>>>,
    /// Saved rows to show below the live ones, for sources that
    /// have not answered yet. Display only.
    pub cached: Option<Arc<Vec<CachedApp>>>,
    /// Newly loaded icons, by app ID.
    pub icons: Vec<(String, Arc<IconImage>)>,
    pub sources: Vec<(AppSource, SourceState)>,
    /// Problems found since the last update.
    pub problems: Vec<ScanProblem>,
    /// Sizes still being measured.
    pub sizes_left: usize,
    /// Set on the last update of a scan.
    pub outcome: Option<ScanOutcome>,
}

/// Receives updates on a worker thread. It must hand them on
/// quickly and must not call the engine back.
pub type UpdateSink = Arc<dyn Fn(ScanUpdate) + Send + Sync>;

#[derive(Default)]
struct Current {
    generation: u64,
    cancel: Cancel,
}

/// Starts scans and makes sure only the newest one is heard.
pub struct ScanEngine {
    inputs: ScanInputs,
    limits: ScanLimits,
    current: Arc<Mutex<Current>>,
    busy: Arc<Busy>,
}

impl ScanEngine {
    /// An engine that reads this PC.
    pub fn for_this_pc() -> Self {
        Self::new(ScanInputs::for_this_pc(), ScanLimits::default())
    }

    pub fn new(inputs: ScanInputs, limits: ScanLimits) -> Self {
        Self {
            inputs,
            limits,
            current: Arc::default(),
            busy: Arc::default(),
        }
    }

    /// Cancel any running scan and start a new one. After this
    /// returns, `sink` gets updates from the new scan only.
    pub fn start(&self, sink: UpdateSink) -> u64 {
        let (generation, cancel) = {
            let mut current = lock(&self.current);
            current.cancel.cancel();
            current.generation += 1;
            current.cancel = Cancel::default();
            (current.generation, current.cancel.clone())
        };
        let outlet = Outlet {
            generation,
            current: Arc::clone(&self.current),
            sink,
        };
        let inputs = self.inputs.clone();
        let limits = self.limits.clone();
        let busy = Arc::clone(&self.busy);
        std::thread::spawn(move || {
            coordinator::run(inputs, limits, cancel, busy, outlet);
        });
        generation
    }

    /// Stop the running scan. It sends one last update.
    pub fn cancel(&self) {
        lock(&self.current).cancel.cancel();
    }

    /// The newest scan's number, or 0 before the first.
    pub fn generation(&self) -> u64 {
        lock(&self.current).generation
    }
}

impl Drop for ScanEngine {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Delivers one scan's updates while it is the newest.
struct Outlet {
    generation: u64,
    current: Arc<Mutex<Current>>,
    sink: UpdateSink,
}

impl Outlet {
    fn send(&self, mut update: ScanUpdate) {
        update.generation = self.generation;
        // Held while delivering, so `start` cannot return
        // between the check and the delivery.
        let current = lock(&self.current);
        if current.generation == self.generation {
            (self.sink)(update);
        }
    }
}

/// Counts the threads still inside each source. A source that
/// hangs cannot be stopped, so repeated scans must not pile up
/// more and more stuck threads.
#[derive(Default)]
struct Busy([AtomicUsize; 7]);

impl Busy {
    const MOST: usize = 3;

    fn enter(self: &Arc<Self>, source: AppSource) -> Option<BusyGuard> {
        let slot = source as usize;
        if self.0[slot].fetch_add(1, Ordering::SeqCst) >= Self::MOST {
            self.0[slot].fetch_sub(1, Ordering::SeqCst);
            return None;
        }
        Some(BusyGuard {
            busy: Arc::clone(self),
            slot,
        })
    }
}

struct BusyGuard {
    busy: Arc<Busy>,
    slot: usize,
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.busy.0[self.slot].fetch_sub(1, Ordering::SeqCst);
    }
}

/// A panic elsewhere must not stop scans for good.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
