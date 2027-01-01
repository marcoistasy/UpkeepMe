//! Uninstalling apps, one at a time.
//!
//! - [`command`] decides exactly what to start.
//! - [`result`] says what an exit code means.
//! - [`one_app`] runs one uninstaller and proves the app is gone.
//! - [`queue`] puts the apps in order and runs them.
//! - [`real`] connects all of it to this PC.
//!
//! Everything but `real` works on fakes. Nothing in the app calls
//! this yet.

pub mod command;
pub mod one_app;
pub mod queue;
pub mod real;
pub mod result;

pub use command::{How, Installer, Launch, NoLaunch, Registered, Style};
pub use one_app::{Approved, EntryRead, Family, Look, NotApproved, Outside, StartFailure};
pub use queue::{Controls, Event, QueueEnd};
pub use result::Outcome;
