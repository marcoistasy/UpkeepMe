//! Leftovers: what an app left behind after it is gone.
//!
//! [`before`] takes the snapshot just before a run, while
//! the app is still there to ask.

pub mod before;

pub use before::{
    AppSnapshot, BeforeRunSnapshot, ExecutableFiles, RealExecutableFiles, capture_before_run,
    capture_before_run_with_limit,
};
