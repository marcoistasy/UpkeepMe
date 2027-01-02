//! The inputs that read this PC. Everything here is read-only
//! except the saved list, which `safety` writes.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use safety::AppCacheFile;
use upkeepme_core::app::App;

use super::ScanInputs;
use super::cache::{CacheStore, Inventory};
use super::details::find_details;
use super::icons::DiskIconLoader;
use super::lock;
use super::ownership::{all_product_codes, belongs_to_an_installed_app, folders_of};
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
        // Read once a scan, by the step before the folder scan,
        // which takes it, so that it is never an old one.
        let kept: Arc<Mutex<Option<InstallerFiles>>> = Arc::default();
        let taken = Arc::clone(&kept);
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
            details: Arc::new(move |apps, cancel| {
                let cancelled = || cancel.is_cancelled();
                let files = installer_files(apps, &cancelled);
                let none = HashMap::new();
                let found = find_details(apps, files.as_ref().unwrap_or(&none), &env, &cancelled);
                if !cancelled() {
                    *lock(&kept) = Some(files);
                }
                found
            }),
            folders: Arc::new(move |apps, cancel| {
                let cancelled = || cancel.is_cancelled();
                let files = lock(&taken)
                    .take()
                    .unwrap_or_else(|| installer_files(apps, &cancelled));
                scan_folders(apps, files, &cancelled)
            }),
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

/// What Windows Installer put on this PC, by product code.
type InstallerFiles = Result<HashMap<String, Vec<String>>, platform::PlatformError>;

fn installer_files(apps: &[App], cancelled: &dyn Fn() -> bool) -> InstallerFiles {
    platform::msi_product_files(&all_product_codes(apps), cancelled)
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

fn scan_folders(apps: &[App], files: InstallerFiles, cancelled: &dyn Fn() -> bool) -> ScanResult {
    let (drives, problem) = match platform::logical_drives() {
        Ok(drives) => (drives, None),
        Err(err) => (
            Vec::new(),
            Some(ScanProblem::new("folder", err.target, err.operation)),
        ),
    };
    scan_folders_with_roots(
        apps,
        files,
        cancelled,
        &stock_roots_from_env(&env),
        &drives,
        problem,
    )
}

/// The folder of `upkeepme.exe`, when it can be named.
/// `None` when the program's own path is unknown: the
/// folder scan then has no own folder to leave out.
pub(crate) fn own_folder() -> Option<String> {
    std::env::current_exe()
        .ok()
        .and_then(|own| own.parent()?.to_str().map(str::to_owned))
        .filter(|folder| !folder.trim().is_empty())
}

/// The folder scan with its roots and drives supplied, so
/// tests can feed it an unreadable Installer list without
/// touching this PC.
pub(crate) fn scan_folders_with_roots(
    apps: &[App],
    files: InstallerFiles,
    cancelled: &dyn Fn() -> bool,
    stock: &[String],
    drives: &[platform::LogicalDrive],
    drives_problem: Option<ScanProblem>,
) -> ScanResult {
    // Without the list, a part of an installed app would look
    // like an app nobody registered, so nothing is listed.
    let owned = match files {
        Ok(files) => folders_of(&files),
        Err(err) => {
            let mut result = ScanResult::default();
            result
                .problems
                .push(ScanProblem::new("folder", err.target, err.operation));
            return result;
        }
    };
    // Every app's own folder is skipped, Store packages too.
    let used: Vec<RegisteredAppLocation> = apps.iter().map(location).collect();
    let roots = folders_to_scan(stock, apps, drives);
    let own_folder = own_folder();
    let mut result = scan_directories(&roots, &used, own_folder.as_deref(), cancelled);
    result
        .apps
        .retain(|folder| !belongs_to_an_installed_app(folder, apps, &owned));
    if let Some(problem) = drives_problem {
        result.problems.push(problem);
    }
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
