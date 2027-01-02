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

pub mod before;
pub mod folders;
pub mod install;
pub mod prefetch;
pub mod registry;
pub mod shortcuts;
pub mod wer;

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
pub use prefetch::{PrefetchSearchResult, find_prefetch};
pub use registry::{SoftwareRegistryResult, find_software_registry_keys, software_roots};
pub use shortcuts::{ShortcutRoot, ShortcutSearchResult, find_shortcuts};
pub use wer::{WerSearchResult, find_wer_reports};
