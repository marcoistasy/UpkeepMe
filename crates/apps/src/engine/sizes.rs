//! Which app sizes to trust, which folders to measure, and
//! the measuring itself.
//!
//! Behaviour port of `Get-RegistryAppSize` and
//! `Get-AppxInstallSizeKB` in `ref/mole/bin/uninstall.ps1`
//! (Mole, GPL-3.0): a registry size up to 10 GB is trusted; a
//! missing one is measured; a larger one is measured, and the
//! measurement wins only when it is at least 10 times
//! smaller, because some installers write bytes where
//! kilobytes belong. Measuring stops after 15 seconds.
//!
//! Stricter than Mole: a folder is measured only when it
//! belongs to one app. A shared folder, a folder holding other
//! apps and a Steam library stay "unknown", because their
//! size would be blamed on the wrong app.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use safety::program_folder_rules::{CONTAINER_NAMES, NOT_APP_NAMES, SHARED_NAMES};
use upkeepme_core::app::{App, KnownOrUnknown, SizeSource, SizeValue};

/// Mole's `$script:SizeOutlierKB`: 10,485,760 KB.
pub const OUTLIER_BYTES: u64 = 10_485_760 * 1024;

/// How long one folder may take, from `Get-AppxInstallSizeKB`.
pub const MEASURE_LIMIT: Duration = Duration::from_secs(15);

/// One folder to measure for one app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SizeJob {
    pub id: String,
    pub folder: String,
}

/// What to measure, and why some unknown sizes stay unknown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SizePlan {
    pub jobs: Vec<SizeJob>,
    /// `(app id, reason)` for sizes that cannot be measured.
    pub unknown: Vec<(String, String)>,
}

/// Folders that are never one app: the Windows folder and
/// everything in it, and the system folders themselves and
/// anything above them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SystemFolders {
    pub windows: Option<String>,
    pub roots: Vec<String>,
}

impl SystemFolders {
    pub fn from_env(env: &dyn Fn(&str) -> Option<String>) -> Self {
        Self {
            windows: env("SystemRoot"),
            roots: [
                "ProgramFiles",
                "ProgramFiles(x86)",
                "ProgramData",
                "USERPROFILE",
                "APPDATA",
                "LOCALAPPDATA",
                "PUBLIC",
            ]
            .iter()
            .filter_map(|name| env(name))
            .collect(),
        }
    }
}

/// Decide which sizes need measuring in the finished list.
pub fn plan_sizes(apps: &[App], system: &SystemFolders) -> SizePlan {
    let folders: Vec<Option<String>> = apps
        .iter()
        .map(|app| app.install_folder.as_known().and_then(|raw| folded(raw)))
        .collect();
    let windows = system.windows.as_deref().and_then(folded);
    let roots: Vec<String> = system
        .roots
        .iter()
        .filter_map(|root| folded(root))
        .collect();
    // How many visible apps name exactly each folder.
    let mut owners: HashMap<&str, usize> = HashMap::new();
    for (app, folder) in apps.iter().zip(&folders) {
        if let Some(folder) = folder
            && is_visible(app)
        {
            *owners.entry(folder.as_str()).or_default() += 1;
        }
    }
    let mut sorted: Vec<&str> = owners.keys().copied().collect();
    sorted.sort_unstable();

    let mut plan = SizePlan::default();
    for (app, folder) in apps.iter().zip(&folders) {
        let known = app.size.as_known();
        let trusted = known
            .is_some_and(|size| size.source != SizeSource::Registry || size.bytes <= OUTLIER_BYTES);
        if trusted {
            continue;
        }
        let refusal = match folder {
            None => Some("the app gives no usable install folder"),
            Some(folder) => {
                let others_here = owners.get(folder.as_str()).copied().unwrap_or(0)
                    > usize::from(is_visible(app));
                // Folders end in a separator, so the first name
                // after this one in order is inside it, or
                // nothing is.
                let next = sorted.partition_point(|other| *other <= folder.as_str());
                let holds_others = sorted
                    .get(next)
                    .is_some_and(|other| other.starts_with(folder.as_str()));
                not_one_app(folder, windows.as_deref(), &roots)
                    .or((others_here || holds_others).then_some("several apps share this folder"))
            }
        };
        match (refusal, app.install_folder.as_known()) {
            (None, Some(raw)) => plan.jobs.push(SizeJob {
                id: app.id.clone(),
                folder: clean(raw),
            }),
            // A doubtful registry size is still better than none.
            (Some(reason), _) if known.is_none() => {
                plan.unknown.push((app.id.clone(), reason.to_owned()));
            }
            _ => {}
        }
    }
    // Visible apps first: the others are rarely shown.
    let hidden: HashSet<&str> = apps
        .iter()
        .filter(|app| !is_visible(app))
        .map(|app| app.id.as_str())
        .collect();
    plan.jobs
        .sort_by_key(|job| hidden.contains(job.id.as_str()));
    plan
}

fn is_visible(app: &App) -> bool {
    !app.system_component && !app.is_update
}

/// Why this folder cannot be one app's folder, by its name
/// and place.
fn not_one_app(folder: &str, windows: Option<&str>, roots: &[String]) -> Option<&'static str> {
    if windows.is_some_and(|windows| folder.starts_with(windows)) {
        return Some("the folder is inside Windows");
    }
    if roots.iter().any(|root| root.starts_with(folder)) {
        return Some("the folder is a system folder");
    }
    let names: Vec<&str> = folder.split('\\').filter(|name| !name.is_empty()).collect();
    let last = names.last().copied().unwrap_or("");
    let is = |list: &[&str], name: &str| list.iter().any(|listed| listed.to_lowercase() == name);
    if is(&CONTAINER_NAMES, last)
        || is(&SHARED_NAMES, last)
        || is(&NOT_APP_NAMES, last)
        || names.contains(&"common files")
    {
        return Some("the folder is shared");
    }
    None
}

/// The folder without quotes, spaces or a trailing separator.
fn clean(raw: &str) -> String {
    raw.trim_matches(|c: char| c.is_whitespace() || c == '"')
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_owned()
}

/// A folder on a drive in one comparable spelling: lower
/// case, ending in one separator. `None` for a network path, a
/// relative path or a drive root.
fn folded(raw: &str) -> Option<String> {
    let path = clean(raw);
    if !is_drive_path(&path) {
        return None;
    }
    let mut out = path.get(..2)?.to_lowercase();
    let mut names = 0;
    for name in path.get(3..)?.split('\\') {
        if name.is_empty() || name == "." || name == ".." {
            return None;
        }
        out.push('\\');
        out.push_str(&name.to_lowercase());
        names += 1;
    }
    out.push('\\');
    (names > 0).then_some(out)
}

/// Whether `path` is written as `X:\...`. A network path is
/// refused everywhere here: opening one can hang, and can send
/// the user's sign-in to another computer.
pub(crate) fn is_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' && bytes[2] == b'\\'
}

/// The size after measuring. `registry` is a size above the
/// limit, when there was one.
pub fn settle_size(
    registry: Option<&SizeValue>,
    measured: Result<u64, String>,
) -> KnownOrUnknown<SizeValue> {
    let measured = match measured {
        Ok(0) => Err("the folder is empty".to_owned()),
        other => other,
    };
    match (registry, measured) {
        (Some(registry), Ok(bytes)) if bytes.saturating_mul(10) > registry.bytes => {
            KnownOrUnknown::known(registry.clone())
        }
        (_, Ok(bytes)) => KnownOrUnknown::known(SizeValue {
            bytes,
            source: SizeSource::Measured,
        }),
        (Some(registry), Err(_)) => KnownOrUnknown::known(registry.clone()),
        (None, Err(reason)) => KnownOrUnknown::unknown(reason),
    }
}

/// Measures one folder. Tests use a fake.
pub trait FolderMeasurer: Send + Sync {
    /// The folder's size in bytes, or why it is unknown. A
    /// partial total is never returned.
    fn measure(&self, folder: &str, cancelled: &dyn Fn() -> bool) -> Result<u64, String>;
}

/// The real measurer. It reads names and sizes only.
pub struct DiskMeasurer {
    pub limit: Duration,
}

impl FolderMeasurer for DiskMeasurer {
    fn measure(&self, folder: &str, cancelled: &dyn Fn() -> bool) -> Result<u64, String> {
        if !is_on_local_drive(folder) {
            return Err("the folder is not on a drive in this PC".to_owned());
        }
        let root = PathBuf::from(folder);
        let kind = std::fs::symlink_metadata(&root)
            .map_err(|_| "the folder could not be read".to_owned())?
            .file_type();
        if kind.is_symlink() {
            return Err("the folder is a link".to_owned());
        }
        if !kind.is_dir() {
            return Err("the install folder is not a folder".to_owned());
        }
        if root.join("steamapps").is_dir() {
            return Err("the folder holds a Steam library".to_owned());
        }
        let started = Instant::now();
        let mut total = 0u64;
        let mut waiting = vec![root];
        while let Some(directory) = waiting.pop() {
            let entries = std::fs::read_dir(&directory)
                .map_err(|_| "part of the folder could not be read".to_owned())?;
            for entry in entries {
                if cancelled() {
                    return Err("the scan was cancelled".to_owned());
                }
                if started.elapsed() >= self.limit {
                    return Err("measuring the folder took too long".to_owned());
                }
                let entry = entry.map_err(|_| "part of the folder could not be read".to_owned())?;
                let kind = entry
                    .file_type()
                    .map_err(|_| "part of the folder could not be read".to_owned())?;
                if kind.is_symlink() {
                    // A link's contents belong somewhere else.
                } else if kind.is_dir() {
                    waiting.push(entry.path());
                } else {
                    let data = entry
                        .metadata()
                        .map_err(|_| "part of the folder could not be read".to_owned())?;
                    total = total.saturating_add(data.len());
                }
            }
        }
        Ok(total)
    }
}

/// Whether `path` is on a fixed or removable drive. A drive
/// letter mapped to a network share is not.
pub(crate) fn is_on_local_drive(path: &str) -> bool {
    if !is_drive_path(path) {
        return false;
    }
    let letter = path.as_bytes()[0].to_ascii_uppercase();
    platform::logical_drives().is_ok_and(|drives| {
        drives.iter().any(|drive| {
            drive.root.as_bytes().first() == Some(&letter)
                && matches!(
                    drive.kind,
                    platform::DriveKind::Fixed | platform::DriveKind::Removable
                )
        })
    })
}
