//! The inputs that read this PC. Everything here is read-only
//! except the saved list, which `safety` writes.

use std::sync::Arc;
use std::time::SystemTime;

use safety::AppCacheFile;
use upkeepme_core::app::App;

use super::ScanInputs;
use super::cache::{CacheStore, Inventory};
use super::details::{belongs_to_an_installed_app, find_details};
use super::icons::DiskIconLoader;
use super::sizes::{DiskMeasurer, MEASURE_LIMIT, SystemFolders};
use crate::directory::{
    RegisteredAppLocation, directories_to_scan, scan_directories, stock_roots_from_env,
};
use crate::types::{Clock, ScanProblem, ScanResult};
use crate::{
    PlatformChocolateySource, PlatformFeatureSource, PlatformRegistrySource, PlatformScoopSource,
    PlatformSteamSource, PlatformStoreSource, scan_chocolatey, scan_features, scan_registry,
    scan_scoop, scan_steam, scan_store,
};

fn env(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
}

impl ScanInputs {
    pub fn for_this_pc() -> Self {
        Self {
            registry: Arc::new(|_| scan_registry(&PlatformRegistrySource)),
            steam: Arc::new(|_| scan_steam(&PlatformSteamSource)),
            scoop: Arc::new(|_| scan_scoop(&PlatformScoopSource)),
            chocolatey: Arc::new(|_| scan_chocolatey(&PlatformChocolateySource)),
            store: Arc::new(|_| {
                let found = scan_store(&PlatformStoreSource::new(), env("SystemRoot").as_deref());
                ScanResult {
                    apps: found.apps,
                    problems: found.problems,
                }
            }),
            features: Arc::new(|_| scan_features(&PlatformFeatureSource)),
            details: Arc::new(|apps, cancel| find_details(apps, &env, &|| cancel.is_cancelled())),
            folders: Arc::new(|apps, cancel| scan_folders(apps, &|| cancel.is_cancelled())),
            inventory: Arc::new(installed_names),
            measurer: Arc::new(DiskMeasurer {
                limit: MEASURE_LIMIT,
            }),
            icons: Arc::new(DiskIconLoader),
            cache: Arc::new(DiskCache),
            clock: Arc::new(SystemClock),
            system_folders: SystemFolders::from_env(&env),
        }
    }
}

fn location(app: &App) -> RegisteredAppLocation {
    RegisteredAppLocation {
        install_folder: app.install_folder.as_known().cloned(),
        uninstall_command: app.uninstall_command.as_known().cloned(),
        icon_source: app.icon_source.as_known().cloned(),
    }
}

/// The folders to look in. Store packages have no say: they
/// share `WindowsApps`, which Windows locks and which holds
/// only packages, so it is never a place for other apps.
pub(crate) fn folders_to_scan(
    stock: &[String],
    apps: &[App],
    drives: &[platform::LogicalDrive],
) -> Vec<String> {
    let owners: Vec<RegisteredAppLocation> = apps
        .iter()
        .filter(|app| app.package_names.is_empty())
        .map(location)
        .collect();
    directories_to_scan(stock, &owners, drives)
}

fn scan_folders(apps: &[App], cancelled: &dyn Fn() -> bool) -> ScanResult {
    // Every app's own folder is skipped, Store packages too.
    let used: Vec<RegisteredAppLocation> = apps.iter().map(location).collect();
    let (drives, problem) = match platform::logical_drives() {
        Ok(drives) => (drives, None),
        Err(err) => (
            Vec::new(),
            Some(ScanProblem::new("folder", err.target, err.operation)),
        ),
    };
    let roots = folders_to_scan(&stock_roots_from_env(&env), apps, &drives);
    let mut result = scan_directories(&roots, &used, cancelled);
    result
        .apps
        .retain(|folder| !belongs_to_an_installed_app(folder, apps));
    result.problems.extend(problem);
    result
}

fn installed_names() -> Inventory {
    let (keys, problems) = platform::list_uninstall_keys();
    Inventory {
        registry: problems
            .is_empty()
            .then(|| keys.iter().map(platform::UninstallKey::full_path).collect()),
        store: platform::store_package_key_names().ok(),
    }
}

/// The saved list on disk, read and written by `safety`.
struct DiskCache;

impl DiskCache {
    fn file() -> Result<AppCacheFile, String> {
        AppCacheFile::from_system().map_err(|_| "the Local AppData folder is unknown".to_owned())
    }
}

impl CacheStore for DiskCache {
    fn read(&self) -> Result<Option<String>, String> {
        Self::file()?.read().map_err(|err| err.to_string())
    }

    fn write(&self, text: &str) -> Result<(), String> {
        Self::file()?.write(text).map_err(|err| err.to_string())
    }
}

struct SystemClock;

impl Clock for SystemClock {
    fn now(&self) -> SystemTime {
        SystemTime::now()
    }
}
