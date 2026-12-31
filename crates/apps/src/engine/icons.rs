//! App icons, loaded in the background: the registered icon
//! first, then the main program in the install folder.
//!
//! The main program is chosen as BCU's `SortListExecutables`
//! in `ref/bcu/source/UninstallTools/Factory/InfoAdders/AppExecutablesSearcher.cs`
//! chooses it (Apache-2.0): the file name closest to the app's
//! name, with penalties for uninstallers and crash reporters.
//!
//! No icon is a normal answer. The list then shows the first
//! letter of the name, as the demo does.

use std::path::Path;

use upkeepme_core::app::App;
use upkeepme_core::merge::strip_string_from_version_number;
use upkeepme_core::sift4::simplest_distance;

use crate::directory::{expand_icon_variables, scan_directory};
use crate::engine::sizes::is_on_local_drive;
use crate::types::ScanResult;

pub use platform::IconImage;

/// The side to load, in pixels. Rows are smaller; this stays
/// sharp on a screen scaled to 200%.
pub const ICON_SIDE: u32 = 48;

/// What is needed to find one app's icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconJob {
    pub id: String,
    pub name: String,
    pub icon_source: Option<String>,
    pub install_folder: Option<String>,
}

impl IconJob {
    /// `None` when the app gives nothing to look at.
    pub fn for_app(app: &App) -> Option<Self> {
        let job = Self {
            id: app.id.clone(),
            name: app.name.as_known().cloned().unwrap_or_default(),
            icon_source: app.icon_source.as_known().cloned(),
            install_folder: app.install_folder.as_known().cloned(),
        };
        (job.icon_source.is_some() || job.install_folder.is_some()).then_some(job)
    }
}

/// Finds one icon. Tests use a fake.
pub trait IconLoader: Send + Sync {
    fn load(&self, job: &IconJob) -> Option<IconImage>;
}

/// The real loader. It reads files and never starts them.
pub struct DiskIconLoader;

impl IconLoader for DiskIconLoader {
    fn load(&self, job: &IconJob) -> Option<IconImage> {
        job.icon_source
            .as_deref()
            .and_then(|raw| {
                parse_icon_source(raw, &|name| std::env::var(name).ok())
                    .and_then(|(path, index)| load_from(&path, index))
            })
            .or_else(|| {
                let folder = job.install_folder.as_deref()?.trim_matches(['"', ' ']);
                let program = main_program(folder, &job.name)?;
                load_from(&program, 0)
            })
    }
}

fn load_from(path: &str, index: i32) -> Option<IconImage> {
    if !is_on_local_drive(path) || !Path::new(path).is_file() {
        return None;
    }
    let extension = Path::new(path)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or("")
        .to_lowercase();
    match extension.as_str() {
        "png" | "jpg" | "jpeg" | "bmp" | "gif" => platform::load_image(path, ICON_SIDE),
        _ => platform::extract_icon(path, index, ICON_SIDE).or_else(|| {
            // A wrong index is common. The first icon is right
            // far more often than none.
            (index != 0)
                .then(|| platform::extract_icon(path, 0, ICON_SIDE))
                .flatten()
        }),
    }
}

/// The file and icon number in a `DisplayIcon` value: quoted
/// or not, with variables, and with an optional `,number`. A
/// negative number is a resource number.
pub(crate) fn parse_icon_source(
    raw: &str,
    lookup: &dyn Fn(&str) -> Option<String>,
) -> Option<(String, i32)> {
    let raw = raw.trim();
    let (path, rest) = match raw.strip_prefix('"') {
        Some(quoted) => match quoted.split_once('"') {
            Some((path, rest)) => (path, rest),
            None => (quoted, ""),
        },
        None => (raw, ""),
    };
    let number = |text: &str| text.trim().parse::<i32>().ok();
    let (path, index) = match rest.trim().strip_prefix(',').and_then(number) {
        Some(index) => (path, index),
        None => match path.rsplit_once(',') {
            Some((before, after)) if number(after).is_some() => (before, number(after)?),
            _ => (path, 0),
        },
    };
    let path = expand_icon_variables(path.trim(), lookup).replace('/', "\\");
    (!path.is_empty()).then_some((path, index))
}

/// The program in `folder` that best matches the app's name.
pub(crate) fn main_program(folder: &str, app_name: &str) -> Option<String> {
    if !is_on_local_drive(folder) {
        return None;
    }
    // The same listing as the folder scan: no links followed,
    // and `bin` folders included.
    let found = scan_directory(Path::new(folder), &mut ScanResult::default()).ok()?;
    let wanted = strip_string_from_version_number(app_name);
    found
        .executables
        .iter()
        .filter_map(|path| {
            let name = path.file_name()?.to_str()?;
            Some((
                simplest_distance(name, &wanted) + penalty(name, &wanted),
                path,
            ))
        })
        // The first of equals wins, as in BCU's stable sort.
        .min_by_key(|(score, _)| *score)
        .map(|(_, path)| path.to_string_lossy().into_owned())
}

/// BCU's `GetPenaltyPoints`.
pub(crate) fn penalty(file_name: &str, app_name: &str) -> usize {
    let file = file_name.to_lowercase();
    let app = app_name.to_lowercase();
    if file == "uninstaller.exe" || file == "uninstall.exe" || file.contains("unins00") {
        20
    } else if (file.contains("report") && !app.contains("report"))
        || (file.contains("crash") && !app.contains("crash"))
    {
        10
    } else if file.contains("uninsta") {
        4
    } else if file.contains("unins") {
        2
    } else {
        0
    }
}
