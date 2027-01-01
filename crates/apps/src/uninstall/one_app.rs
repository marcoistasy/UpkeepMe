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

use upkeepme_core::app::{App, AppSource, RegistryHive, RegistryKeyRef};

use super::command::{
    Action, Files, How, Installer, Launch, NoLaunch, Registered, Style, plan_feature, plan_launch,
};
use super::package::{package_may_go, was_replaced};
use super::queue::{Controls, Event, Request};
use super::result::{Exit, Outcome, read_exit};
use crate::types::StorePackage;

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

/// One Store package, read just now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PackageRead {
    /// Not there. `names` are all the packages that are.
    Gone {
        names: Vec<String>,
    },
    Present(Box<StorePackage>),
    Unreadable(String),
}

/// One Windows feature, read just now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FeatureRead {
    On,
    Off,
    /// Also when Windows does not list it at all.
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
    fn read_package(&self, full_name: &str) -> PackageRead;
    fn read_feature(&self, name: &str) -> FeatureRead;
    fn files(&self) -> &dyn Files;
    /// Windows Installer is at work.
    fn installer_busy(&self) -> bool;
    fn start(&self, launch: &Launch) -> Result<Box<dyn Family>, StartFailure>;
    /// Asks Windows to remove a Store package. It is followed
    /// like a program, but it cannot be ended.
    fn remove_package(&self, full_name: &str) -> Result<Box<dyn Family>, StartFailure>;
    /// Time since some fixed moment. It never goes back.
    fn now(&self) -> Duration;
    fn wait(&self, time: Duration);
}

/// One app the user reviewed, with the exact command they were
/// shown the effect of. Only [`Approved::review`] makes one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approved {
    app_id: String,
    target: Target,
    action: Action,
    style: Style,
    unlocked: bool,
}

/// What proves that an app is there, or gone.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Target {
    Entry(RegistryKeyRef),
    /// A full package name.
    Package(String),
    /// A Windows feature's own name.
    Feature(String),
}

/// A target as it is now.
enum Now {
    Gone,
    /// Another version of the same package has taken its place.
    Replaced,
    Entry(Registered),
    Package(Box<StorePackage>),
    FeatureOn,
    Unreadable(String),
}

impl Target {
    fn of(app: &App) -> Result<Self, NotApproved> {
        // The app's ID is what its details were read from. A
        // merged app has more keys, and running each would start
        // one uninstaller after another for the same app.
        if let Some(key) = app
            .registry_keys
            .iter()
            .find(|key| key.stable_id() == app.id)
        {
            return Ok(Self::Entry(key.clone()));
        }
        match app.source {
            AppSource::Store if platform::is_full_package_name(&app.id) => {
                Ok(Self::Package(app.id.clone()))
            }
            AppSource::WindowsFeature => app
                .id
                .strip_prefix("WindowsFeature_")
                .map(|name| Self::Feature(name.to_owned()))
                .ok_or(NotApproved::NoEntry),
            AppSource::Scoop | AppSource::Chocolatey => Err(NotApproved::NotSupportedYet),
            _ => Err(NotApproved::NoEntry),
        }
    }

    fn read(&self, outside: &dyn Outside) -> Now {
        match self {
            Self::Entry(key) => match outside.read_entry(key) {
                EntryRead::Gone => Now::Gone,
                EntryRead::Present(entry) => Now::Entry(entry),
                EntryRead::Unreadable(reason) => Now::Unreadable(reason),
            },
            Self::Package(name) => match outside.read_package(name) {
                PackageRead::Gone { names } if was_replaced(name, &names) => Now::Replaced,
                PackageRead::Gone { .. } => Now::Gone,
                PackageRead::Present(package) => Now::Package(package),
                PackageRead::Unreadable(reason) => Now::Unreadable(reason),
            },
            Self::Feature(name) => match outside.read_feature(name) {
                FeatureRead::Off => Now::Gone,
                FeatureRead::On => Now::FeatureOn,
                FeatureRead::Unreadable(reason) => Now::Unreadable(reason),
            },
        }
    }

    fn is_gone(&self, outside: &dyn Outside) -> bool {
        matches!(self.read(outside), Now::Gone)
    }

    /// What would remove it, from what was just read.
    fn plan(&self, now: &Now, style: Style, files: &dyn Files) -> Result<Action, NoLaunch> {
        match (self, now) {
            (Self::Entry(_), Now::Entry(entry)) => {
                plan_launch(entry, style, files).map(Action::Start)
            }
            (Self::Package(name), Now::Package(package)) => {
                package_may_go(package, files)?;
                Ok(Action::RemovePackage(name.clone()))
            }
            (Self::Feature(name), Now::FeatureOn) => {
                plan_feature(name, style, files).map(Action::Start)
            }
            _ => Err(NoLaunch::NoCommand),
        }
    }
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
    /// UpkeepMe cannot remove this kind of app yet.
    NotSupportedYet,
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
        let target = Target::of(app)?;
        let now = target.read(outside);
        match &now {
            Now::Gone | Now::Replaced => return Err(NotApproved::Gone),
            Now::Unreadable(reason) => return Err(NotApproved::Unreadable(reason.clone())),
            Now::Entry(_) | Now::Package(_) | Now::FeatureOn => {}
        }
        let locked_now = matches!(&now, Now::Entry(entry) if entry.protected);
        if (app.protected || locked_now) && !unlocked {
            return Err(NotApproved::Locked);
        }
        let action = target
            .plan(&now, style, outside.files())
            .map_err(NotApproved::NoLaunch)?;
        Ok(Self {
            app_id: app.id.clone(),
            target,
            action,
            style,
            unlocked,
        })
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub fn action(&self) -> &Action {
        &self.action
    }

    pub fn installer(&self) -> Installer {
        self.action.installer()
    }

    /// What the Review sheet says about it.
    pub fn how(&self) -> How {
        self.action.how()
    }

    /// A machine-wide entry belongs to the elevated helper. Any
    /// program can write the current user's entries, so those are
    /// never started with administrator rights.
    pub fn is_machine_wide(&self) -> bool {
        match &self.target {
            Target::Entry(key) => key.hive == RegistryHive::LocalMachine,
            Target::Package(_) => false,
            Target::Feature(_) => true,
        }
    }

    /// Going on while an MSI uninstall runs would only make every
    /// later one wait for it, and Windows changes one feature at a
    /// time. Those can be ended but not skipped.
    pub fn can_be_skipped(&self) -> bool {
        !matches!(self.installer(), Installer::Msi | Installer::Feature)
    }

    /// Windows cannot be told to stop removing a package half-way.
    pub fn can_be_ended(&self) -> bool {
        self.installer() != Installer::Store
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
    if approved.installer() == Installer::Msi && !wait_for_installer(outside, controls, tell) {
        return Outcome::NotStarted;
    }
    // Read only now: what was being installed may have replaced
    // this very entry.
    let now = approved.target.read(outside);
    match &now {
        Now::Gone if *something_ran => return Outcome::RemovedWithAnother,
        Now::Gone => return Outcome::NoLongerRegistered,
        Now::Replaced => return Outcome::ChangedSinceReview,
        Now::Unreadable(reason) => {
            return Outcome::Unreadable {
                reason: reason.clone(),
            };
        }
        Now::Entry(entry) if entry.protected && !approved.unlocked => {
            return Outcome::ChangedSinceReview;
        }
        Now::Entry(_) | Now::Package(_) | Now::FeatureOn => {}
    }
    match approved.target.plan(&now, approved.style, outside.files()) {
        Ok(action) if action.is_same(&approved.action) => {}
        Ok(_) => return Outcome::ChangedSinceReview,
        Err(reason) => return Outcome::CannotStart(reason),
    }
    let started = match &approved.action {
        Action::Start(launch) => outside.start(launch),
        Action::RemovePackage(name) => outside.remove_package(name),
    };
    let mut family = match started {
        Ok(family) => family,
        Err(StartFailure::NeedsAdministrator) => return Outcome::NeedsAdministrator,
        Err(StartFailure::Other { reason, code }) => return Outcome::StartFailed { reason, code },
    };
    *something_ran = true;
    if approved.installer() == Installer::Steam {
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
    let exit = read_exit(approved.installer(), code);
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
        Exit::NeedsAdministrator => Outcome::NeedsAdministrator,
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
        if approved.target.is_gone(outside) {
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
            if !approved.installer().works_in_a_service()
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
        if approved.target.is_gone(outside) {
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
