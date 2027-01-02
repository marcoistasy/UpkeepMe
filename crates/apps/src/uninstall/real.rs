//! The uninstall code's view of this PC. Only `real` types here
//! can start a program.

use std::io::Read;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use upkeepme_core::app::RegistryKeyRef;

use super::command::{Files, Launch, Registered};
use super::helper::{ElevatedRules, Line, is_ready};
use super::one_app::{EntryRead, Family, FeatureRead, Look, Outside, PackageRead, StartFailure};
use crate::registry_source::platform_key;
use crate::store_source::package_from_raw;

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

/// The elevated program, beside the app's own.
pub const HELPER_PROGRAM: &str = "upkeepme-helper.exe";

/// How long the helper may take to answer once the user has said
/// yes.
const HELPER_START: Duration = Duration::from_secs(30);

pub struct ThisPc {
    started: Instant,
    files: RealFiles,
    helper: Mutex<HelperState>,
    /// The window that Windows' prompts belong to, or zero.
    window: isize,
}

enum HelperState {
    NotStarted,
    Ready(Arc<dyn Line>),
    Failed(StartFailure),
}

impl ThisPc {
    pub fn new() -> Self {
        Self {
            started: Instant::now(),
            files: RealFiles,
            helper: Mutex::new(HelperState::NotStarted),
            window: 0,
        }
    }

    /// With the window that Windows' prompts belong to. Make one
    /// for each run: the user's answer is kept until this is
    /// dropped, and the helper ends with it.
    pub fn for_window(window: isize) -> Self {
        Self {
            window,
            ..Self::new()
        }
    }

    fn prompt(
        &self,
        program: &str,
        arguments: &str,
    ) -> Result<platform::PromptedProgram, StartFailure> {
        platform::start_elevated(program, arguments, self.window).map_err(|err| {
            if err.code() == Some(platform::PROMPT_DECLINED) {
                StartFailure::PromptDeclined
            } else {
                other(&err)
            }
        })
    }

    fn start_helper(&self) -> Result<Arc<dyn Line>, StartFailure> {
        let failed = |reason: &str| StartFailure::Other {
            reason: reason.to_owned(),
            code: None,
        };
        let program =
            helper_program_path().ok_or_else(|| failed("the helper program is missing"))?;
        // A release build outside Program Files must say so
        // before Windows' prompt appears, not after the
        // helper has refused to run. The same check the
        // helper itself uses. Debug builds may sit anywhere
        // the build put them, as the helper does.
        #[cfg(not(debug_assertions))]
        if !platform::in_program_files(&program) {
            return Err(StartFailure::NotInstalledInProgramFiles);
        }
        let server = platform::PipeServer::new().map_err(|err| other(&err))?;
        let arguments = format!("--pipe {} --app {}", server.name(), std::process::id());
        let started = self.prompt(&program, &arguments)?;
        let pipe = server
            .accept(started.id(), HELPER_START)
            .map_err(|err| other(&err))?;
        if !is_ready(&pipe, HELPER_START) {
            return Err(failed("the helper did not answer"));
        }
        Ok(Arc::new(pipe))
    }
}

/// The helper program beside `upkeepme.exe`, as a string,
/// or `None` when the app's own path or the helper itself
/// cannot be found.
fn helper_program_path() -> Option<String> {
    std::env::current_exe()
        .ok()
        .and_then(|own| Some(own.parent()?.join(HELPER_PROGRAM)))
        .filter(|program| program.is_file())
        .and_then(|program| program.to_str().map(str::to_owned))
}

fn other(err: &platform::PlatformError) -> StartFailure {
    StartFailure::Other {
        reason: err.to_string(),
        code: err.code(),
    }
}

/// The helper's rules on this PC.
pub fn elevated_rules() -> Result<ElevatedRules, platform::PlatformError> {
    Ok(ElevatedRules {
        places: platform::known_places()?,
        real_path: |path| match platform::final_path(path) {
            Ok(platform::ResolvedPath::Resolved(real)) => Some(real),
            _ => None,
        },
    })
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

    fn read_package(&self, full_name: &str) -> PackageRead {
        match platform::look_up_store_package(full_name) {
            Ok(found) => match found.package {
                Some(package) => PackageRead::Present(Box::new(package_from_raw(&package))),
                None => PackageRead::Gone { names: found.names },
            },
            Err(err) => PackageRead::Unreadable(err.to_string()),
        }
    }

    fn read_feature(&self, name: &str) -> FeatureRead {
        match platform::list_windows_features() {
            Ok(features) => feature_state(name, &features),
            Err(err) => FeatureRead::Unreadable(err.to_string()),
        }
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
            Err(err) => Err(other(&err)),
        }
    }

    fn start_with_prompt(&self, launch: &Launch) -> Result<Box<dyn Family>, StartFailure> {
        let program = self.prompt(&launch.program, &launch.arguments)?;
        Ok(Box::new(RealPrompted(program)))
    }

    fn helper(&self) -> Result<Arc<dyn Line>, StartFailure> {
        let mut state = self.helper.lock().unwrap_or_else(PoisonError::into_inner);
        if matches!(*state, HelperState::NotStarted) {
            *state = match self.start_helper() {
                Ok(line) => HelperState::Ready(line),
                Err(failure) => HelperState::Failed(failure),
            };
        }
        match &*state {
            HelperState::Ready(line) => Ok(Arc::clone(line)),
            HelperState::Failed(failure) => Err(failure.clone()),
            HelperState::NotStarted => Err(StartFailure::NeedsAdministrator),
        }
    }

    fn remove_package(&self, full_name: &str) -> Result<Box<dyn Family>, StartFailure> {
        match platform::start_store_removal(full_name) {
            Ok(removal) => Ok(Box::new(RealRemoval(removal))),
            Err(err) => Err(other(&err)),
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

/// A feature that Windows does not list is not known to be off.
pub(crate) fn feature_state(
    name: &str,
    features: &[platform::WindowsFeatureRecord],
) -> FeatureRead {
    match features
        .iter()
        .find(|feature| feature.feature_name.eq_ignore_ascii_case(name))
    {
        Some(feature) if feature.enabled => FeatureRead::On,
        Some(_) => FeatureRead::Off,
        None => FeatureRead::Unreadable(format!("Windows does not list the feature {name}")),
    }
}

struct RealRemoval(platform::StoreRemoval);

impl Family for RealRemoval {
    fn look(&mut self) -> Result<Look, String> {
        let code = self.0.code();
        Ok(Look {
            running: usize::from(code.is_none()),
            exit_code: code,
            used: None,
            sees_children: true,
        })
    }

    fn end(&mut self) -> Result<(), String> {
        Err("Windows is removing this package and cannot be stopped".to_owned())
    }
}

/// A program that Windows' prompt gave more rights than ours.
struct RealPrompted(platform::PromptedProgram);

impl Family for RealPrompted {
    fn look(&mut self) -> Result<Look, String> {
        let exit_code = self.0.exit_code().map_err(|err| err.to_string())?;
        Ok(Look {
            running: usize::from(exit_code.is_none()),
            exit_code,
            used: None,
            sees_children: false,
        })
    }

    fn end(&mut self) -> Result<(), String> {
        Err("it has administrator rights and this app has not".to_owned())
    }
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
            sees_children: true,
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
