//! The standard leftover searches, built from the inputs
//! the caller supplies. See [`super::manager`] for the
//! port of `JunkManager` this feeds.

use crate::{LeftoverFileSystem, RegistrySearchSource, ShortcutSource};
use std::sync::Arc;

use super::before::AppSnapshot;
use super::folders::{DriveFolderExclusions, DriveFolderResult, find_drive_folders};
use super::install::{find_install_location, find_specific_uninstaller, find_uninstaller_location};
use super::manager::{LeftoverSearch, SearchOutcome};

pub type EnvLookup = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;
use super::shortcuts::{ShortcutRoot, ShortcutSearchResult, find_shortcuts};
use super::{
    find_appcompat_flags, find_audio_policy_config, find_debug_tracing, find_event_log,
    find_firewall_rules, find_heap_leak_detection, find_installer_folders, find_prefetch,
    find_registered_applications, find_software_registry_keys, find_tracing, find_uninstaller_keys,
    find_user_assist, find_wer_reports,
};

/// Everything the searches in steps 5f to 5k start from,
/// supplied by the caller. The sources are the traits step
/// 5e defined; the lists are the places those searches
/// visit, kept as facts so the searches stay testable.
pub struct LeftoverSearchInputs {
    pub fs: Arc<dyn LeftoverFileSystem>,
    pub registry: Arc<dyn RegistrySearchSource>,
    pub shortcuts: Arc<dyn ShortcutSource>,
    pub drive_roots: Vec<String>,
    pub drive_exclusions: DriveFolderExclusions,
    pub program_files: Vec<String>,
    pub windows_directory: Option<String>,
    pub prefetch_dir: Option<String>,
    pub wer_archives: Vec<String>,
    pub shortcut_roots: Vec<ShortcutRoot>,
    pub include_32_bit: bool,
    pub current_user_sid: Option<String>,
    pub env_lookup: EnvLookup,
    pub user_assist_known_folders: Vec<(String, String)>,
}

/// A cloneable handle to [`LeftoverSearchInputs`], so each
/// search can own its own copies of the shared sources.
#[derive(Clone)]
struct SharedInputs {
    fs: Arc<dyn LeftoverFileSystem>,
    registry: Arc<dyn RegistrySearchSource>,
    shortcuts: Arc<dyn ShortcutSource>,
    drive_roots: Vec<String>,
    drive_exclusions: DriveFolderExclusions,
    program_files: Vec<String>,
    windows_directory: Option<String>,
    prefetch_dir: Option<String>,
    wer_archives: Vec<String>,
    shortcut_roots: Vec<ShortcutRoot>,
    include_32_bit: bool,
    current_user_sid: Option<String>,
    env_lookup: EnvLookup,
    user_assist_known_folders: Vec<(String, String)>,
}

impl From<&LeftoverSearchInputs> for SharedInputs {
    fn from(inputs: &LeftoverSearchInputs) -> Self {
        Self {
            fs: inputs.fs.clone(),
            registry: inputs.registry.clone(),
            shortcuts: inputs.shortcuts.clone(),
            drive_roots: inputs.drive_roots.clone(),
            drive_exclusions: inputs.drive_exclusions.clone(),
            program_files: inputs.program_files.clone(),
            windows_directory: inputs.windows_directory.clone(),
            prefetch_dir: inputs.prefetch_dir.clone(),
            wer_archives: inputs.wer_archives.clone(),
            shortcut_roots: inputs.shortcut_roots.clone(),
            include_32_bit: inputs.include_32_bit,
            current_user_sid: inputs.current_user_sid.clone(),
            env_lookup: inputs.env_lookup.clone(),
            user_assist_known_folders: inputs.user_assist_known_folders.clone(),
        }
    }
}

/// A search that owns its own copy of the shared inputs.
fn search_with(
    name: &'static str,
    shared: SharedInputs,
    run: impl Fn(&SharedInputs, &AppSnapshot, &[AppSnapshot]) -> Result<SearchOutcome, String>
    + Send
    + Sync
    + 'static,
) -> LeftoverSearch {
    LeftoverSearch {
        name,
        run: Arc::new(move |target, all| run(&shared, target, all)),
    }
}

fn outcome<T>(result: T) -> SearchOutcome
where
    T: Into<SearchOutcome>,
{
    result.into()
}

impl From<DriveFolderResult> for SearchOutcome {
    fn from(result: DriveFolderResult) -> Self {
        Self {
            leftovers: result.leftovers,
            problems: result.problems,
        }
    }
}
impl From<super::install::InstallSearchResult> for SearchOutcome {
    fn from(result: super::install::InstallSearchResult) -> Self {
        Self {
            leftovers: result.leftovers,
            problems: result.problems,
        }
    }
}
impl From<ShortcutSearchResult> for SearchOutcome {
    fn from(result: ShortcutSearchResult) -> Self {
        Self {
            leftovers: result.leftovers,
            problems: result.problems,
        }
    }
}
macro_rules! outcome_from {
    ($ty:ty) => {
        impl From<$ty> for SearchOutcome {
            fn from(result: $ty) -> Self {
                Self {
                    leftovers: result.leftovers,
                    problems: result.problems,
                }
            }
        }
    };
}
outcome_from!(super::prefetch::PrefetchSearchResult);
outcome_from!(super::wer::WerSearchResult);
outcome_from!(super::registry::SoftwareRegistryResult);
outcome_from!(super::uninstaller_keys::UninstallerKeySearchResult);
outcome_from!(super::installer_folders::InstallerFoldersSearchResult);
outcome_from!(super::registered_applications::RegisteredApplicationsSearchResult);
outcome_from!(super::appcompat_flags::AppCompatFlagsSearchResult);
outcome_from!(super::user_assist::UserAssistSearchResult);
outcome_from!(super::event_log::EventLogSearchResult);
outcome_from!(super::firewall::FirewallRuleSearchResult);
outcome_from!(super::tracing::TracingSearchResult);
outcome_from!(super::heap_leak::HeapLeakDetectionSearchResult);
outcome_from!(super::debug_tracing::DebugTracingSearchResult);
outcome_from!(super::audio_policy::AudioPolicyConfigSearchResult);

/// One [`LeftoverSearch`] per search in steps 5f to 5k,
/// in the order the steps added them. A missing prefetch
/// folder is no search at all, as with an empty archive
/// list or shortcut-root list.
pub fn standard_searches(inputs: &LeftoverSearchInputs) -> Vec<LeftoverSearch> {
    let shared = SharedInputs::from(inputs);
    vec![
        search_with("drive-folders", shared.clone(), |shared, target, all| {
            Ok(outcome(find_drive_folders(
                shared.fs.as_ref(),
                &shared.drive_roots,
                &target.app,
                &all.iter().map(|app| app.app.clone()).collect::<Vec<_>>(),
                &shared.drive_exclusions,
            )))
        }),
        search_with("install-location", shared.clone(), |shared, target, all| {
            Ok(outcome(find_install_location(
                shared.fs.as_ref(),
                target,
                all,
                &shared.program_files,
                shared.windows_directory.as_deref(),
            )))
        }),
        search_with(
            "uninstaller-location",
            shared.clone(),
            |shared, target, all| {
                Ok(outcome(find_uninstaller_location(
                    shared.fs.as_ref(),
                    target,
                    all,
                    &shared.program_files,
                    shared.windows_directory.as_deref(),
                )))
            },
        ),
        search_with(
            "specific-uninstaller",
            shared.clone(),
            |shared, target, all| {
                Ok(outcome(find_specific_uninstaller(
                    shared.fs.as_ref(),
                    target,
                    all,
                    shared.windows_directory.as_deref(),
                )))
            },
        ),
        search_with("shortcuts", shared.clone(), |shared, target, all| {
            Ok(outcome(find_shortcuts(
                shared.fs.as_ref(),
                shared.shortcuts.as_ref(),
                &shared.shortcut_roots,
                target,
                all,
                shared.windows_directory.as_deref(),
            )))
        }),
        search_with("prefetch", shared.clone(), |shared, target, all| {
            Ok(
                match shared
                    .prefetch_dir
                    .as_deref()
                    .filter(|dir| !dir.trim().is_empty())
                {
                    Some(dir) => outcome(find_prefetch(shared.fs.as_ref(), dir, target, all)),
                    None => SearchOutcome::default(),
                },
            )
        }),
        search_with("wer-reports", shared.clone(), |shared, target, all| {
            Ok(outcome(find_wer_reports(
                shared.fs.as_ref(),
                &shared.wer_archives,
                target,
                all,
                shared.windows_directory.as_deref(),
            )))
        }),
        search_with(
            "software-registry",
            shared.clone(),
            |shared, target, all| {
                Ok(outcome(find_software_registry_keys(
                    shared.registry.as_ref(),
                    target,
                    all,
                    shared.include_32_bit,
                )))
            },
        ),
        search_with("uninstaller-keys", shared.clone(), |shared, target, _| {
            Ok(outcome(find_uninstaller_keys(
                shared.registry.as_ref(),
                target,
                shared.current_user_sid.as_deref(),
            )))
        }),
        search_with(
            "installer-folders",
            shared.clone(),
            |shared, target, all| {
                Ok(outcome(find_installer_folders(
                    shared.registry.as_ref(),
                    target,
                    all,
                )))
            },
        ),
        search_with(
            "registered-applications",
            shared.clone(),
            |shared, target, _| {
                Ok(outcome(find_registered_applications(
                    shared.registry.as_ref(),
                    target,
                )))
            },
        ),
        search_with("appcompat-flags", shared.clone(), |shared, target, _| {
            Ok(outcome(find_appcompat_flags(
                shared.registry.as_ref(),
                target,
            )))
        }),
        search_with("user-assist", shared.clone(), |shared, target, _| {
            Ok(outcome(find_user_assist(
                shared.registry.as_ref(),
                target,
                &shared
                    .user_assist_known_folders
                    .iter()
                    .map(|(guid, folder)| (guid.as_str(), folder.as_str()))
                    .collect::<Vec<_>>(),
            )))
        }),
        search_with("event-log", shared.clone(), |shared, target, all| {
            Ok(outcome(find_event_log(
                shared.registry.as_ref(),
                target,
                all,
            )))
        }),
        search_with("firewall-rules", shared.clone(), |shared, target, _| {
            Ok(outcome(find_firewall_rules(
                shared.registry.as_ref(),
                target,
                shared.env_lookup.as_ref(),
            )))
        }),
        search_with("tracing", shared.clone(), |shared, target, all| {
            Ok(outcome(find_tracing(shared.registry.as_ref(), target, all)))
        }),
        search_with(
            "heap-leak-detection",
            shared.clone(),
            |shared, target, _| {
                Ok(outcome(find_heap_leak_detection(
                    shared.registry.as_ref(),
                    target,
                )))
            },
        ),
        search_with("debug-tracing", shared.clone(), |shared, target, _| {
            Ok(outcome(find_debug_tracing(
                shared.registry.as_ref(),
                target,
            )))
        }),
        search_with(
            "audio-policy-config",
            shared.clone(),
            |shared, target, _| {
                Ok(outcome(find_audio_policy_config(
                    shared.registry.as_ref(),
                    target,
                )))
            },
        ),
    ]
}
