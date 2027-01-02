//! Uninstalling apps, one at a time.
//!
//! - [`command`] decides exactly what to start.
//! - [`package`] decides whether a Store package may go.
//! - [`helper`] runs machine-wide apps with administrator rights.
//! - [`result`] says what an exit code means.
//! - [`one_app`] runs one uninstaller and proves the app is gone.
//! - [`queue`] puts the apps in order and runs them.
//! - [`real`] connects all of it to this PC.
//!
//! Everything but `real` works on fakes. The app calls
//! [`one_app::Approved::review`] and [`queue::run`] through
//! `real_review` and `real_run`, only when a run factory was
//! supplied; production supplies none, so no real run
//! starts there.

pub mod command;
pub mod helper;
pub mod leftover;
pub(crate) mod message;
pub mod one_app;
pub mod package;
pub mod queue;
pub mod real;
pub mod result;

pub use command::{Action, How, Installer, Launch, NoLaunch, Registered, Style};
pub use message::{
    LeftoverFolderRequest, LeftoverOutcome, LeftoverRegistryItem, LeftoverRegistryRequest,
};
pub use one_app::{
    Approved, EntryRead, Family, FeatureRead, Look, NotApproved, Outside, PackageRead, StartFailure,
};
pub use queue::{Controls, Event, QueueEnd};
pub use result::Outcome;
