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
//! the app itself.

pub mod appcompat_flags;
pub mod before;
pub mod folders;
pub mod install;
pub mod installer_folders;
pub mod prefetch;
pub mod registered_applications;
pub mod registry;
pub mod shortcuts;
pub mod uninstaller_keys;
pub mod user_assist;
pub mod wer;

pub use appcompat_flags::{AppCompatFlagsSearchResult, find_appcompat_flags};
pub use before::{
    AppSnapshot, BeforeRunSnapshot, ExecutableFiles, RealExecutableFiles, capture_before_run,
    capture_before_run_with_limit,
};
pub use folders::{
    DriveFolderExclusions, DriveFolderResult, find_drive_folders, junk_search_roots,
};
pub use install::{
    InstallSearchResult, find_install_location, find_specific_uninstaller,
    find_uninstaller_location,
};
pub use installer_folders::{InstallerFoldersSearchResult, find_installer_folders};
pub use prefetch::{PrefetchSearchResult, find_prefetch};
pub use registered_applications::{
    RegisteredApplicationsSearchResult, find_registered_applications,
};
pub use registry::{SoftwareRegistryResult, find_software_registry_keys, software_roots};
pub use shortcuts::{ShortcutRoot, ShortcutSearchResult, find_shortcuts};
pub use uninstaller_keys::{UninstallerKeySearchResult, find_uninstaller_keys};
pub use user_assist::{USER_ASSIST_GUIDS, UserAssistSearchResult, find_user_assist};
pub use wer::{WerSearchResult, find_wer_reports};
