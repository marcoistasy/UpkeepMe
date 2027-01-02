//! What belongs to an app, noted just before a run,
//! while the app is still there to ask.
//!
//! Behaviour port of `AppExecutablesSearcher` in
//! `ref/bcu/source/UninstallTools/Factory/InfoAdders/AppExecutablesSearcher.cs`
//! (BCU, Apache-2.0): its `ScanDirectory` is not written
//! again here — [`RealExecutableFiles`] calls
//! [`crate::directory::scan_directory`], the port of that
//! search already used for unregistered apps, so a folder
//! is read the same way in both places, links are never
//! entered, and `7z.exe` and language folders are not
//! programs. What this module adds is BCU's
//! `SortListExecutables` ordering of the names found.
//!
//! The snapshot is read-only and takes a copy of the app's
//! record, so later changes to the app do not change what
//! was noted. A folder that could not be read is
//! `KnownOrUnknown::Unknown` with a reason, never an
//! empty list standing in for it. The search for one app
//! is given [`EXECUTABLE_LIMIT`]; a search that has not
//! answered in time is unknown too, and the worker thread
//! is left to finish, as with the Windows Features query
//! in `platform::features`.

use crate::ScanProblem;
use crate::directory::scan_directory;
use std::path::Path;
use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::Duration;
use upkeepme_core::app::{App, KnownOrUnknown, RegistryKeyRef};
use upkeepme_core::merge::uninstaller_file;
use upkeepme_core::sift4::simplest_distance;

/// How long one app's executable search may take before it
/// is reported as unknown.
pub const EXECUTABLE_LIMIT: Duration = Duration::from_secs(5);

/// The `.exe` file names of one install folder, or a
/// problem with a reason when the folder could not be
/// read. The names are file names only, without folders.
pub trait ExecutableFiles: Send + Sync {
    fn list(&self, folder: &Path) -> Result<Vec<String>, ScanProblem>;
}

/// The real listing, through the program search in
/// `directory.rs`. A `bin`-style subfolder that could
/// not be read makes the whole listing unknown: the names
/// that were read are a partial list, not the app's list.
#[derive(Debug, Default, Clone, Copy)]
pub struct RealExecutableFiles;

impl ExecutableFiles for RealExecutableFiles {
    fn list(&self, folder: &Path) -> Result<Vec<String>, ScanProblem> {
        let mut result = crate::ScanResult::default();
        let scan = scan_directory(folder, &mut result)?;
        if let Some(problem) = result.problems.into_iter().next() {
            return Err(problem);
        }
        Ok(scan
            .executables
            .into_iter()
            .filter_map(|path| {
                path.file_name()
                    .and_then(|name| name.to_str())
                    .map(str::to_owned)
            })
            .collect())
    }
}

/// One app as it was just before a run. The record is kept
/// whole, and the facts later leftover searches need are
/// taken out of it here, once: every registry key and
/// package name, the install folder, the uninstaller's
/// path, and the names of its `.exe` files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSnapshot {
    pub app: App,
    pub registry_keys: Vec<RegistryKeyRef>,
    pub package_names: Vec<String>,
    pub install_folder: KnownOrUnknown<String>,
    pub uninstaller_path: KnownOrUnknown<String>,
    pub executables: KnownOrUnknown<Vec<String>>,
}

/// Every app noted just before a run, in the order the
/// apps were given.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BeforeRunSnapshot {
    pub apps: Vec<AppSnapshot>,
}

/// Note every app in `apps`, giving each executable
/// search [`EXECUTABLE_LIMIT`]. The listing is shared
/// with the worker thread that does the search.
pub fn capture_before_run(apps: &[App], files: Arc<dyn ExecutableFiles>) -> BeforeRunSnapshot {
    capture_before_run_with_limit(apps, files, EXECUTABLE_LIMIT)
}

/// Note every app in `apps`, giving each executable
/// search `limit`. The per-app limit is what keeps one
/// slow folder from holding up the rest of the run.
pub fn capture_before_run_with_limit(
    apps: &[App],
    files: Arc<dyn ExecutableFiles>,
    limit: Duration,
) -> BeforeRunSnapshot {
    BeforeRunSnapshot {
        apps: apps
            .iter()
            .map(|app| capture_one(app, Arc::clone(&files), limit))
            .collect(),
    }
}

fn capture_one(app: &App, files: Arc<dyn ExecutableFiles>, limit: Duration) -> AppSnapshot {
    let executables = executables_for(app, files, limit);
    AppSnapshot {
        registry_keys: app.registry_keys.clone(),
        package_names: app.package_names.clone(),
        install_folder: app.install_folder.clone(),
        uninstaller_path: uninstaller_path(app),
        executables,
        app: app.clone(),
    }
}

fn executables_for(
    app: &App,
    files: Arc<dyn ExecutableFiles>,
    limit: Duration,
) -> KnownOrUnknown<Vec<String>> {
    let Some(folder) = app.install_folder.as_known() else {
        return KnownOrUnknown::unknown("install folder is unknown");
    };
    if folder.trim().is_empty() {
        return KnownOrUnknown::unknown("install folder is empty");
    }
    let folder = folder.to_owned();
    let (sender, receiver) = mpsc::channel();
    let spawned = std::thread::Builder::new().spawn(move || {
        let _ = sender.send(files.list(Path::new(&folder)));
    });
    let Ok(_) = spawned else {
        return KnownOrUnknown::unknown("executable search could not start");
    };
    match receiver.recv_timeout(limit) {
        Ok(Ok(mut names)) => {
            let target = app
                .name
                .as_known()
                .map(|name: &String| name.trim())
                .unwrap_or_default()
                .to_owned();
            sort_executables(&mut names, &target);
            KnownOrUnknown::known(names)
        }
        Ok(Err(problem)) => KnownOrUnknown::unknown(problem.reason),
        Err(RecvTimeoutError::Timeout) => KnownOrUnknown::unknown("executable search timed out"),
        Err(RecvTimeoutError::Disconnected) => {
            KnownOrUnknown::unknown("executable search stopped before it answered")
        }
    }
}

/// The program the app's uninstall command starts, as a
/// path. A command that names a program without a folder
/// (such as `winget uninstall …`) gives no path, and an
/// unknown command gives none either: both are unknown,
/// never a guessed path.
fn uninstaller_path(app: &App) -> KnownOrUnknown<String> {
    let Some(command) = app.uninstall_command.as_known() else {
        return KnownOrUnknown::unknown("uninstall command is unknown");
    };
    if command.trim().is_empty() {
        return KnownOrUnknown::unknown("uninstall command is empty");
    }
    let program = uninstaller_file(command);
    if program.is_empty() || !program.contains(['\\', '/']) {
        return KnownOrUnknown::unknown("names no path");
    }
    KnownOrUnknown::known(program)
}

/// BCU's `SortListExecutables`: the names closest to the
/// app's display name first, with a penalty for names
/// that look like an uninstaller, a crash or a report
/// tool, unless the app's own name carries that word.
fn sort_executables(names: &mut Vec<String>, target: &str) {
    let lower_target = target.to_lowercase();
    let report_in_name = lower_target.contains("report");
    let crash_in_name = lower_target.contains("crash");
    let mut scored: Vec<(usize, String)> = names
        .iter()
        .map(|name| {
            (
                executable_key(name, target, report_in_name, crash_in_name),
                name.clone(),
            )
        })
        .collect();
    // `sort_by_key` is stable, so equally scored names keep
    // the order the search found them in.
    scored.sort_by_key(|(key, _)| *key);
    *names = scored.into_iter().map(|(_, name)| name).collect();
}

fn executable_key(name: &str, target: &str, report_in_name: bool, crash_in_name: bool) -> usize {
    simplest_distance(name, target) + penalty(name, report_in_name, crash_in_name)
}

fn penalty(name: &str, report_in_name: bool, crash_in_name: bool) -> usize {
    let lower = name.to_lowercase();
    if lower == "uninstaller.exe" || lower == "uninstall.exe" || lower.contains("unins00") {
        20
    } else if (!report_in_name && lower.contains("report"))
        || (!crash_in_name && lower.contains("crash"))
    {
        10
    } else if lower.contains("uninsta") {
        4
    } else if lower.contains("unins") {
        2
    } else {
        0
    }
}
