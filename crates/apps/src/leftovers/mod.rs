//! Leftovers: what an app left behind after it is gone.
//!
//! [`before`] takes the snapshot just before a run, while
//! the app is still there to ask. [`folders`] searches
//! AppData, ProgramData and Program Files for folders
//! whose name matches an app's name.

pub mod before;
pub mod folders;

pub use before::{
    AppSnapshot, BeforeRunSnapshot, ExecutableFiles, RealExecutableFiles, capture_before_run,
    capture_before_run_with_limit,
};
pub use folders::{
    DriveFolderExclusions, DriveFolderResult, find_drive_folders, junk_search_roots,
};
