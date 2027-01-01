//! The order of a run, and the run itself.
//!
//! The order is BCU's `SortIntelligently` in
//! `BulkCrapUninstaller/Functions/AppUninstaller.cs`
//! (Apache-2.0). One app at a time. Running several at once,
//! with BCU's collision rules, is a setting for later.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use upkeepme_core::app::App;

use super::command::{How, Installer};
use super::helper::ask;
use super::one_app::{Approved, Outside, Way, run_one};
use super::result::Outcome;

/// What the user can ask about the app that is being removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    KeepWaiting,
    /// Go on, and leave its uninstaller running.
    Skip,
    /// End its uninstaller.
    End,
}

/// The buttons of the Run view. Shared with the run's thread.
#[derive(Debug, Default)]
pub struct Controls {
    stop: AtomicBool,
    pause: AtomicBool,
    let_go: AtomicBool,
    request: Mutex<Option<Request>>,
}

impl Controls {
    /// Finish the current app, then start no other.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    pub fn is_stopping(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }

    /// Nobody waits for the answer any more: start nothing, wait
    /// for nothing, and end nothing.
    pub(super) fn let_go(&self) {
        self.stop();
        self.let_go.store(true, Ordering::SeqCst);
    }

    pub(super) fn is_let_go(&self) -> bool {
        self.let_go.load(Ordering::SeqCst)
    }

    /// Finish the current app, then wait.
    pub fn pause(&self, pause: bool) {
        self.pause.store(pause, Ordering::SeqCst);
    }

    pub fn ask(&self, request: Request) {
        *self.request() = Some(request);
    }

    pub(super) fn take_request(&self) -> Option<Request> {
        self.request().take()
    }

    fn request(&self) -> std::sync::MutexGuard<'_, Option<Request>> {
        self.request.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_paused(&self) -> bool {
        self.pause.load(Ordering::SeqCst)
    }
}

/// News about one app, sent with its place in the run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    Started,
    /// Another installation is running, so this one waits.
    WaitingForInstaller,
    /// "This looks stuck" appears, or goes away again.
    LooksStuck(bool),
    /// The user asked to end it and Windows refused.
    CouldNotEnd,
    /// The run is paused before this app.
    Paused,
    Finished(Outcome),
}

/// Why the run ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueueEnd {
    Done,
    Stopped,
    /// An uninstaller took too long. Nothing else may be started
    /// beside it.
    TookTooLong,
    /// The helper closed while an uninstaller ran. Nothing else
    /// may be started beside it either.
    HelperLost,
}

/// Puts reviewed apps in the order they should run.
pub fn put_in_order(apps: &mut [(App, Approved)]) {
    apps.sort_by_key(|(app, approved)| {
        let kilobytes = app.size.as_known().map_or(0, |size| size.bytes / 1024);
        (
            // Windows first, so the user can then walk away.
            approved.how() != How::OwnWindow,
            // The next three usually go with the app they belong to.
            app.is_update,
            app.system_component,
            app.protected,
            std::cmp::Reverse(size_group(kilobytes)),
            approved.installer() != Installer::Msi,
            std::cmp::Reverse(kilobytes),
        )
    });
}

/// `Math.Round(digits / 4)`, where .NET rounds a half to the even
/// neighbour. An unknown size counts as none.
fn size_group(kilobytes: u64) -> u32 {
    match kilobytes.checked_ilog10().map_or(0, |log| log + 1) {
        0..=2 => 0,
        3..=5 => 1,
        6..=10 => 2,
        11..=13 => 3,
        _ => 4,
    }
}

/// Runs the apps in the order given. Every app gets exactly one
/// `Finished`, also when the run stops early.
pub fn run(
    apps: &[Approved],
    outside: &dyn Outside,
    controls: &Controls,
    tell: &mut dyn FnMut(usize, Event),
) -> QueueEnd {
    let mut something_ran = false;
    let mut end = QueueEnd::Done;
    for (index, approved) in apps.iter().enumerate() {
        if end == QueueEnd::Done {
            wait_while_paused(outside, controls, &mut || tell(index, Event::Paused));
            if controls.is_stopping() {
                end = QueueEnd::Stopped;
            }
        }
        if end != QueueEnd::Done {
            tell(index, Event::Finished(Outcome::NotStarted));
            continue;
        }
        // A click meant for the app before must not reach this one.
        controls.take_request();
        tell(index, Event::Started);
        let outcome = run_with_the_right_rights(
            approved,
            &mut something_ran,
            outside,
            controls,
            &mut |event| tell(index, event),
        );
        match outcome {
            Outcome::TookTooLong => end = QueueEnd::TookTooLong,
            Outcome::HelperLost => end = QueueEnd::HelperLost,
            _ => {}
        }
        tell(index, Event::Finished(outcome));
    }
    end
}

/// Machine-wide apps go to the helper. The ones it leaves to
/// Windows' own prompt come back and are started through it.
fn run_with_the_right_rights(
    approved: &Approved,
    something_ran: &mut bool,
    outside: &dyn Outside,
    controls: &Controls,
    tell: &mut dyn FnMut(Event),
) -> Outcome {
    let Some(request) = approved.for_helper(*something_ran) else {
        return run_one(
            approved,
            something_ran,
            Way::Direct,
            outside,
            controls,
            tell,
        );
    };
    let outcome = match outside.helper() {
        Ok(line) => ask(&request, something_ran, line.as_ref(), controls, tell),
        Err(failure) => failure.into(),
    };
    if outcome != Outcome::NeedsOwnPrompt {
        return outcome;
    }
    run_one(
        approved,
        something_ran,
        Way::Prompt,
        outside,
        controls,
        tell,
    )
}

fn wait_while_paused(outside: &dyn Outside, controls: &Controls, tell: &mut dyn FnMut()) {
    let mut told = false;
    while controls.is_paused() && !controls.is_stopping() {
        if !told {
            tell();
            told = true;
        }
        outside.wait(Duration::from_millis(250));
    }
}
