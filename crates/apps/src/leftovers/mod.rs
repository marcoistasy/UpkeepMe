//! Leftovers: what an app left behind after it is gone.
//!
//! [`before`] takes the snapshot just before a run, while
//! the app is still there to ask. [`folders`] searches
//! AppData, ProgramData and Program Files for folders
//! whose name matches an app's name. [`install`] searches
//! for the app's own install folder and uninstaller file.
//! [`shortcuts`], [`prefetch`] and [`wer`] search for dead
//! shortcuts and Windows' small records about the app.
//! [`registry`] searches the `Software` registry keys.
//! [`uninstaller_keys`], [`installer_folders`],
//! [`registered_applications`], [`appcompat_flags`] and
//! [`user_assist`] search the registry records about
//! the app itself. [`firewall`], [`event_log`],
//! [`tracing`], [`heap_leak`], [`debug_tracing`] and
//! [`audio_policy`] search the small Windows lists
//! about the app.

pub mod appcompat_flags;
pub mod audio_policy;
pub mod before;
pub mod debug_tracing;
pub mod event_log;
pub mod firewall;
pub mod folders;
pub mod heap_leak;
pub mod install;
pub mod installer_folders;
pub mod manager;
pub mod manager_searches;
pub mod orphan_executables;
pub mod orphans;
pub mod ownership;
pub mod prefetch;
pub mod registered_applications;
pub mod registry;
pub mod registry_target;
pub mod shortcuts;
pub mod tracing;
pub mod uninstaller_keys;
pub mod user_assist;
pub mod wer;

pub use appcompat_flags::{AppCompatFlagsSearchResult, find_appcompat_flags};
pub use audio_policy::{AudioPolicyConfigSearchResult, find_audio_policy_config};
pub use before::{
    AppSnapshot, BeforeRunSnapshot, ExecutableFiles, RealExecutableFiles, capture_before_run,
    capture_before_run_with_limit,
};
pub use debug_tracing::{DebugTracingSearchResult, find_debug_tracing};
pub use event_log::{EventLogSearchResult, find_event_log};
pub use firewall::{FirewallRuleSearchResult, find_firewall_rules};
pub use folders::{
    DriveFolderExclusions, DriveFolderResult, find_drive_folders, junk_search_roots,
};
pub use heap_leak::{HeapLeakDetectionSearchResult, find_heap_leak_detection};
pub use install::{
    InstallSearchResult, find_install_location, find_specific_uninstaller,
    find_uninstaller_location,
};
pub use installer_folders::{InstallerFoldersSearchResult, find_installer_folders};
pub use manager::{
    CleanupRules, LeftoverProgress, LeftoverRunResult, LeftoverSearch, ProgressSink, SearchOutcome,
    cleanup_rules_for, find_leftovers, merge_leftovers,
};
pub use manager_searches::{LeftoverSearchInputs, standard_searches};
pub use orphans::{OrphanSearchResult, find_program_files_orphans};
pub use ownership::{apply_folder_ownership, apply_orphan_ownership, gate_orphans};
pub use prefetch::{PrefetchSearchResult, find_prefetch};
pub use registered_applications::{
    RegisteredApplicationsSearchResult, find_registered_applications,
};
pub use registry::{SoftwareRegistryResult, find_software_registry_keys, software_roots};
pub use registry_target::{RegistryTarget, RegistryTargetItem, resolve_registry_target};
pub use shortcuts::{ShortcutRoot, ShortcutSearchResult, find_shortcuts};
pub use tracing::{TracingSearchResult, find_tracing};
pub use uninstaller_keys::{UninstallerKeySearchResult, find_uninstaller_keys};
pub use user_assist::{USER_ASSIST_GUIDS, UserAssistSearchResult, find_user_assist};
pub use wer::{WerSearchResult, find_wer_reports};
