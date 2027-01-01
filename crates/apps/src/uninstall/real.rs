//! The uninstall code's view of this PC. Only `real` types here
//! can start a program.

use std::io::Read;
use std::time::{Duration, Instant};

use upkeepme_core::app::RegistryKeyRef;

use super::command::{Files, Launch, Registered};
use super::one_app::{EntryRead, Family, Look, Outside, StartFailure};
use crate::registry_source::platform_key;

/// `ERROR_FILE_NOT_FOUND`, which the reader gives for a key that
/// is not there.
const NOT_FOUND: u32 = 2;

/// Windows Installer holds this while it works.
const INSTALLER_MUTEX: &str = r"Global\_MSIExecute";

/// Mole reads this much of a file to tell NSIS.
const NSIS_SEARCH: u64 = 1024 * 1024;

/// Programs an uninstaller may open to say goodbye. BCU leaves
/// out every installed browser in the same way.
const NOT_AT_WORK: &[&str] = &[
    "brave.exe",
    "chrome.exe",
    "explorer.exe",
    "firefox.exe",
    "iexplore.exe",
    "msedge.exe",
    "opera.exe",
    "vivaldi.exe",
];

pub struct ThisPc {
    started: Instant,
    files: RealFiles,
}

impl ThisPc {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            files: RealFiles,
        }
    }
}

impl Default for ThisPc {
    fn default() -> Self {
        Self::new()
    }
}

struct RealFiles;

impl Files for RealFiles {
    fn is_file(&self, path: &str) -> bool {
        // Not following: `winget.exe` is an alias that can be
        // started but not opened.
        std::fs::symlink_metadata(path).is_ok_and(|found| !found.is_dir())
    }

    fn has_nsis_mark(&self, path: &str) -> bool {
        let mut start = Vec::new();
        std::fs::File::open(path)
            .and_then(|file| file.take(NSIS_SEARCH).read_to_end(&mut start))
            .is_ok()
            && start
                .windows(b"Nullsoft".len())
                .any(|part| part == b"Nullsoft")
    }

    fn variable(&self, name: &str) -> Option<String> {
        std::env::var(name).ok()
    }

    fn system_folder(&self) -> Option<String> {
        platform::system_folder().ok()
    }
}

impl Outside for ThisPc {
    fn read_entry(&self, key: &RegistryKeyRef) -> EntryRead {
        read_result(platform::read_raw_uninstall_entry(&platform_key(key)))
    }

    fn files(&self) -> &dyn Files {
        &self.files
    }

    fn installer_busy(&self) -> bool {
        platform::mutex_exists(INSTALLER_MUTEX)
    }

    fn start(&self, launch: &Launch) -> Result<Box<dyn Family>, StartFailure> {
        match platform::start_family(&launch.program, &launch.arguments) {
            Ok(family) => Ok(Box::new(RealFamily {
                family,
                own_name: launch.program.rsplit('\\').next().map(str::to_owned),
            })),
            Err(err) if err.code() == Some(platform::ELEVATION_REQUIRED) => {
                Err(StartFailure::NeedsAdministrator)
            }
            Err(err) => Err(StartFailure::Other {
                reason: err.to_string(),
                code: err.code(),
            }),
        }
    }

    fn now(&self) -> Duration {
        self.started.elapsed()
    }

    fn wait(&self, time: Duration) {
        std::thread::sleep(time);
    }
}

/// An entry is gone when its key is, or when it has no name or no
/// command left (Mole's `Test-UninstallEntryGone`).
pub(crate) fn read_result(
    read: Result<platform::RawRegistryEntry, platform::PlatformError>,
) -> EntryRead {
    let entry = match read {
        Ok(entry) => entry,
        Err(err) if err.code() == Some(NOT_FOUND) => return EntryRead::Gone,
        Err(err) => return EntryRead::Unreadable(err.to_string()),
    };
    // Every value this module decides by must have been read. A
    // hidden one is named like `UninstallString_hidden`.
    const NEEDED: &[&str] = &[
        "(value names)",
        "DisplayName",
        "UninstallString",
        "QuietUninstallString",
        "WindowsInstaller",
    ];
    if let Some(problem) = entry
        .problems
        .iter()
        .find(|problem| NEEDED.iter().any(|field| problem.field.starts_with(field)))
    {
        return EntryRead::Unreadable(format!("{}: {}", problem.field, problem.reason));
    }
    let blank = |value: &Option<String>| value.as_deref().is_none_or(|text| text.trim().is_empty());
    if blank(&entry.display_name)
        || (blank(&entry.uninstall_string) && blank(&entry.quiet_uninstall_string))
    {
        return EntryRead::Gone;
    }
    EntryRead::Present(Registered {
        key_name: entry.key.subkey,
        name: entry.display_name,
        publisher: entry.publisher,
        version: entry.display_version,
        windows_installer: entry.windows_installer == Some(true),
        uninstall: entry.uninstall_string,
        quiet: entry.quiet_uninstall_string,
        protected: entry.protected,
    })
}

struct RealFamily {
    family: platform::ProcessFamily,
    /// A browser that removes itself is at work.
    own_name: Option<String>,
}

impl Family for RealFamily {
    fn look(&mut self) -> Result<Look, String> {
        let members = self.family.members().map_err(|err| err.to_string())?;
        let exit_code = self.family.exit_code().map_err(|err| err.to_string())?;
        Ok(Look {
            running: members
                .iter()
                .filter(|member| is_at_work(member.name.as_deref(), self.own_name.as_deref()))
                .count(),
            exit_code,
            used: self
                .family
                .usage()
                .ok()
                .map(|used| (used.processor, used.bytes)),
        })
    }

    fn end(&mut self) -> Result<(), String> {
        self.family.end().map_err(|err| err.to_string())
    }
}

/// A program without a readable name counts as at work.
pub(crate) fn is_at_work(name: Option<&str>, own_name: Option<&str>) -> bool {
    let Some(name) = name else {
        return true;
    };
    own_name.is_some_and(|own| own.eq_ignore_ascii_case(name))
        || !NOT_AT_WORK
            .iter()
            .any(|listed| listed.eq_ignore_ascii_case(name))
}
