//! The door a pretend start waits behind, and what it does.

use std::sync::{Condvar, Mutex};
use std::time::Duration;

use apps::uninstall::helper::Line;
use apps::uninstall::one_app::StartFailure;
use platform::Received;

use super::SECOND;

// ---- A door a pretend start waits behind ----

#[derive(Default)]
pub(crate) struct Door {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Door {
    pub(crate) fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    pub(crate) fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.changed.wait(open).unwrap();
        }
    }
}

// ---- What a pretend uninstaller does ----

#[derive(Clone, Default)]
pub(crate) struct Act {
    pub(crate) ends: Duration,
    pub(crate) code: u32,
    pub(crate) removes: Vec<(String, Duration)>,
    pub(crate) start_failure: Option<StartFailure>,
    pub(crate) prompt_failure: Option<StartFailure>,
    pub(crate) idle: bool,
    pub(crate) end_fails: bool,
    pub(crate) panic: bool,
    pub(crate) fail_once: bool,
}

pub(crate) fn act(code: u32, removes: &[(&str, Duration)]) -> Act {
    Act {
        ends: SECOND,
        code,
        removes: removes
            .iter()
            .map(|(name, after)| (name.to_string(), *after))
            .collect(),
        ..Act::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum HelperKind {
    #[default]
    PromptDeclined,
    NeedsAdministrator,
    NeedsOwnPrompt,
    NotInstalledInProgramFiles,
    ClosedLine,
    /// The helper answers Done, as if it removed the app.
    DoneLine,
}

pub(super) struct DoneLine {
    pub(super) calls: Mutex<usize>,
}

impl Line for DoneLine {
    fn send(&self, _message: &str) -> Result<(), String> {
        Ok(())
    }

    fn receive(&self, _limit: Option<Duration>) -> Received {
        let mut calls = self.calls.lock().unwrap();
        *calls += 1;
        if *calls < 2 {
            Received::Nothing
        } else {
            Received::Message("done\t1\tremoved".to_owned())
        }
    }
}

pub(super) struct ClosedLine;

impl Line for ClosedLine {
    fn send(&self, _message: &str) -> Result<(), String> {
        Err("closed".to_owned())
    }

    fn receive(&self, _limit: Option<Duration>) -> Received {
        Received::Closed
    }
}
