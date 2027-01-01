//! Running one app's uninstaller, from the last check to the
//! proof that the app is gone.
//!
//! The order follows `Uninstall-SelectedApps` in
//! `ref/mole/bin/uninstall.ps1` (Mole, GPL-3.0; a behaviour
//! port): wait for Windows Installer, read the entry again,
//! compare the command with the one the user reviewed, start it
//! once, wait for everything it started, then trust only the
//! registry. The idle test is BCU's (`TestUninstallerForStalls`,
//! Apache-2.0), but here it only shows a notice. Nothing is ever
//! ended without a click, and nothing is ever tried twice.

use std::time::Duration;

use upkeepme_core::app::{App, RegistryHive, RegistryKeyRef};

use super::command::{Files, Installer, Launch, NoLaunch, Registered, Style, plan_launch};
use super::queue::{Controls, Event, Request};
use super::result::{Exit, Outcome, read_exit};

/// The longest wait for one uninstaller. It is not a sign of a
/// fault; it stops the run and leaves the uninstaller alone.
pub const LONGEST_RUN: Duration = Duration::from_secs(30 * 60);
/// The longest wait for another installation to end.
pub const INSTALLER_WAIT: Duration = Duration::from_secs(10 * 60);
/// The longest wait for Steam to remove a game.
pub const STEAM_WAIT: Duration = Duration::from_secs(10 * 60);
/// An entry may go a moment after its uninstaller has ended.
pub const SETTLE: Duration = Duration::from_secs(5);
/// How often the PC is looked at.
const LOOK: Duration = Duration::from_millis(250);
const SLOW_LOOK: Duration = Duration::from_secs(2);

/// One uninstall entry, read just now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryRead {
    /// The key is gone, or no longer names an app.
    Gone,
    Present(Registered),
    /// Not known. Never treated as gone.
    Unreadable(String),
}

/// What a family of processes is doing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    /// Members still at work. A browser the uninstaller opened to
    /// say goodbye is not one.
    pub running: usize,
    /// The first program's exit code, once it has ended.
    pub exit_code: Option<u32>,
    /// Processor time and bytes read and written so far, or
    /// `None` when Windows does not say.
    pub used: Option<(Duration, u64)>,
}

/// A started uninstaller. Dropping it never ends it.
pub trait Family {
    fn look(&mut self) -> Result<Look, String>;
    fn end(&mut self) -> Result<(), String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StartFailure {
    NeedsAdministrator,
    Other { reason: String, code: Option<u32> },
}

/// The PC, as this module sees it.
pub trait Outside {
    fn read_entry(&self, key: &RegistryKeyRef) -> EntryRead;
    fn files(&self) -> &dyn Files;
    /// Windows Installer is at work.
    fn installer_busy(&self) -> bool;
    fn start(&self, launch: &Launch) -> Result<Box<dyn Family>, StartFailure>;
    /// Time since some fixed moment. It never goes back.
    fn now(&self) -> Duration;
    fn wait(&self, time: Duration);
}

/// One app the user reviewed, with the exact command they were
/// shown the effect of. Only [`Approved::review`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approved {
    app_id: String,
    key: RegistryKeyRef,
    launch: Launch,
    style: Style,
    unlocked: bool,
}

/// Why an app cannot be put in a run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotApproved {
    /// It is locked and the user has not unlocked it.
    Locked,
    /// It is locked for good.
    NeverUnlocks,
    /// It is not an app with an uninstall entry.
    NoEntry,
    Gone,
    Unreadable(String),
    NoLaunch(NoLaunch),
}

impl Approved {
    /// Reads the app's entry and fixes the command. `unlocked`
    /// means the user unlocked this one app.
    pub fn review(
        app: &App,
        style: Style,
        unlocked: bool,
        outside: &dyn Outside,
    ) -> Result<Self, NotApproved> {
        if app.protected_never_unlock {
            return Err(NotApproved::NeverUnlocks);
        }
        // The app's ID is the key its details were read from. A
        // merged app has others, and running each would start one
        // uninstaller after another for the same app.
        let key = app
            .registry_keys
            .iter()
            .find(|key| key.stable_id() == app.id)
            .ok_or(NotApproved::NoEntry)?;
        let entry = match outside.read_entry(key) {
            EntryRead::Present(entry) => entry,
            EntryRead::Gone => return Err(NotApproved::Gone),
            EntryRead::Unreadable(reason) => return Err(NotApproved::Unreadable(reason)),
        };
        if (app.protected || entry.protected) && !unlocked {
            return Err(NotApproved::Locked);
        }
        let launch = plan_launch(&entry, style, outside.files()).map_err(NotApproved::NoLaunch)?;
        Ok(Self {
            app_id: app.id.clone(),
            key: key.clone(),
            launch,
            style,
            unlocked,
        })
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub fn launch(&self) -> &Launch {
        &self.launch
    }

    /// A machine-wide entry belongs to the elevated helper. Any
    /// program can write the current user's entries, so those are
    /// never started with administrator rights.
    pub fn is_machine_wide(&self) -> bool {
        self.key.hive == RegistryHive::LocalMachine
    }

    /// Going on while an MSI uninstall runs would only make every
    /// later one wait for it, so it can be ended but not skipped.
    pub fn can_be_skipped(&self) -> bool {
        self.launch.installer != Installer::Msi
    }
}

/// Runs one approved app. `something_ran` is true once an earlier
/// uninstaller in this run has been started.
pub(super) fn run_one(
    approved: &Approved,
    something_ran: &mut bool,
    outside: &dyn Outside,
    controls: &Controls,
    tell: &mut dyn FnMut(Event),
) -> Outcome {
    if approved.launch.installer == Installer::Msi && !wait_for_installer(outside, controls, tell) {
        return Outcome::NotStarted;
    }
    // Read only now: what was being installed may have replaced
    // this very entry.
    let entry = match outside.read_entry(&approved.key) {
        EntryRead::Gone if *something_ran => return Outcome::RemovedWithAnother,
        EntryRead::Gone => return Outcome::NoLongerRegistered,
        EntryRead::Unreadable(reason) => return Outcome::Unreadable { reason },
        EntryRead::Present(entry) => entry,
    };
    if entry.protected && !approved.unlocked {
        return Outcome::ChangedSinceReview;
    }
    match plan_launch(&entry, approved.style, outside.files()) {
        Ok(now) if now.is_same_command(&approved.launch) => {}
        Ok(_) => return Outcome::ChangedSinceReview,
        Err(reason) => return Outcome::CannotStart(reason),
    }
    let mut family = match outside.start(&approved.launch) {
        Ok(family) => family,
        Err(StartFailure::NeedsAdministrator) => return Outcome::NeedsAdministrator,
        Err(StartFailure::Other { reason, code }) => return Outcome::StartFailed { reason, code },
    };
    *something_ran = true;
    if approved.launch.installer == Installer::Steam {
        // Its end says nothing: Steam does the work.
        drop(family);
        return wait_for_steam(approved, outside, controls);
    }
    let end = follow(approved, family.as_mut(), outside, controls, tell);
    let code = match end {
        End::Finished(code) => code,
        End::Skipped => return Outcome::Skipped,
        End::TookTooLong => return Outcome::TookTooLong,
        End::Ended => {
            return if is_gone_soon(approved, outside) {
                Outcome::Removed {
                    restart_needed: false,
                }
            } else {
                Outcome::Ended
            };
        }
    };
    let exit = read_exit(approved.launch.installer, code);
    if is_gone_soon(approved, outside) {
        return Outcome::Removed {
            restart_needed: exit == Exit::RestartNeeded,
        };
    }
    match exit {
        Exit::Fine | Exit::AlreadyRemoved => Outcome::StillInstalled,
        Exit::RestartNeeded => Outcome::RestartToFinish,
        Exit::Cancelled => Outcome::Cancelled,
        Exit::Busy => Outcome::AnotherInstallRunning,
        Exit::Failed(code) => Outcome::Failed { code },
    }
}

/// False when the user stopped the run meanwhile. After ten
/// minutes `msiexec` runs anyway, and its own code says why not.
fn wait_for_installer(
    outside: &dyn Outside,
    controls: &Controls,
    tell: &mut dyn FnMut(Event),
) -> bool {
    let started = outside.now();
    let mut told = false;
    while outside.installer_busy() {
        if controls.is_stopping() {
            return false;
        }
        if outside.now().saturating_sub(started) >= INSTALLER_WAIT {
            break;
        }
        if !told {
            tell(Event::WaitingForInstaller);
            told = true;
        }
        outside.wait(SLOW_LOOK);
    }
    true
}

fn wait_for_steam(approved: &Approved, outside: &dyn Outside, controls: &Controls) -> Outcome {
    let started = outside.now();
    loop {
        if outside.read_entry(&approved.key) == EntryRead::Gone {
            return Outcome::Removed {
                restart_needed: false,
            };
        }
        if controls.take_request() == Some(Request::Skip) {
            return Outcome::Skipped;
        }
        if controls.is_stopping() || outside.now().saturating_sub(started) >= STEAM_WAIT {
            return Outcome::SteamDidNotFinish;
        }
        outside.wait(SLOW_LOOK);
    }
}

enum End {
    Finished(u32),
    Skipped,
    Ended,
    TookTooLong,
}

fn follow(
    approved: &Approved,
    family: &mut dyn Family,
    outside: &dyn Outside,
    controls: &Controls,
    tell: &mut dyn FnMut(Event),
) -> End {
    let started = outside.now();
    let mut idle = Idle::new(started);
    loop {
        // A failed look means not known, which is not finished.
        if let Ok(look) = family.look() {
            if look.running == 0
                && let Some(code) = look.exit_code
            {
                return End::Finished(code);
            }
            // The Windows Installer service does the work of an
            // MSI uninstall, so its own program is always idle.
            if approved.launch.installer != Installer::Msi
                && let Some(stuck) = idle.look(outside.now(), look.used)
            {
                tell(Event::LooksStuck(stuck));
            }
        }
        match controls.take_request() {
            Some(Request::KeepWaiting) => {
                if idle.start_again(outside.now()) {
                    tell(Event::LooksStuck(false));
                }
            }
            Some(Request::Skip) if approved.can_be_skipped() => return End::Skipped,
            Some(Request::End) => {
                if family.end().is_ok() {
                    return End::Ended;
                }
            }
            Some(Request::Skip) | None => {}
        }
        if outside.now().saturating_sub(started) >= LONGEST_RUN {
            return End::TookTooLong;
        }
        outside.wait(LOOK);
    }
}

fn is_gone_soon(approved: &Approved, outside: &dyn Outside) -> bool {
    let started = outside.now();
    loop {
        if outside.read_entry(&approved.key) == EntryRead::Gone {
            return true;
        }
        if outside.now().saturating_sub(started) >= SETTLE {
            return false;
        }
        outside.wait(LOOK);
    }
}

/// BCU's idle test: at or below 1 percent of one processor and
/// 10 KB a second, more than 30 times in a row, about a second
/// apart. The family's total is compared, so if it is idle every
/// member is.
struct Idle {
    since: Duration,
    used: Option<(Duration, u64)>,
    count: u32,
    stuck: bool,
}

const IDLE_CHECK: Duration = Duration::from_secs(1);
const IDLE_CHECKS: u32 = 30;
const IDLE_BYTES: u64 = 10_240;

impl Idle {
    fn new(now: Duration) -> Self {
        Self {
            since: now,
            used: None,
            count: 0,
            stuck: false,
        }
    }

    /// `Some` when the answer has changed.
    fn look(&mut self, now: Duration, used: Option<(Duration, u64)>) -> Option<bool> {
        let time = now.saturating_sub(self.since);
        if self.used.is_some() && time < IDLE_CHECK {
            return None;
        }
        let before = self.used;
        (self.since, self.used) = (now, used);
        let (Some((processor, bytes)), Some((processor_before, bytes_before))) = (used, before)
        else {
            // Not known is not idle.
            self.count = 0;
            return self.change(false);
        };
        let idle = processor.saturating_sub(processor_before) * 100 <= time
            && u128::from(bytes.saturating_sub(bytes_before)) * 1000
                <= u128::from(IDLE_BYTES) * time.as_millis();
        self.count = if idle { self.count + 1 } else { 0 };
        self.change(self.count > IDLE_CHECKS)
    }

    fn change(&mut self, stuck: bool) -> Option<bool> {
        (std::mem::replace(&mut self.stuck, stuck) != stuck).then_some(stuck)
    }

    /// Whether a notice was showing.
    fn start_again(&mut self, now: Duration) -> bool {
        let was = self.stuck;
        *self = Self::new(now);
        was
    }
}
