//! Running apps, on a pretend PC with a pretend clock, so that
//! half an hour passes at once. Nothing is started.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use upkeepme_core::app::{
    App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource, SizeValue,
};

use crate::uninstall::command::{Files, How, Installer, Launch, Registered, Style};
use crate::uninstall::helper::Line;
use crate::uninstall::one_app::{
    Approved, EntryRead, Family, FeatureRead, Look, NotApproved, Outside, PackageRead, StartFailure,
};
use crate::uninstall::queue::{Controls, Event, QueueEnd, Request, put_in_order, run};
use crate::uninstall::real::{is_at_work, read_result};
use crate::uninstall::result::{Exit, Outcome, read_exit};
use crate::uninstall_command_tests::{FakeFiles, entry};

pub(crate) const SECOND: Duration = Duration::from_secs(1);
pub(crate) const MINUTE: Duration = Duration::from_secs(60);
pub(crate) const NEVER: Duration = Duration::from_secs(1_000_000);

/// What a pretend uninstaller does, in time since its start.
#[derive(Clone)]
pub(crate) struct Act {
    pub(crate) ends: Duration,
    pub(crate) code: u32,
    /// The last process it started ends.
    pub(crate) children_end: Duration,
    /// Entries that go, and when.
    pub(crate) removes: Vec<(&'static str, Duration)>,
    pub(crate) busy: bool,
    pub(crate) sees_children: bool,
}

/// Ends after a second with `code`, and removes `names`.
pub(crate) fn act(code: u32, names: &[&'static str]) -> Act {
    Act {
        ends: SECOND,
        code,
        children_end: Duration::ZERO,
        removes: names.iter().map(|name| (*name, SECOND)).collect(),
        busy: true,
        sees_children: true,
    }
}

type Click = (Duration, Box<dyn Fn(&Pc)>);

pub(crate) struct Pc {
    files: FakeFiles,
    clock: Rc<Cell<Duration>>,
    pub(crate) entries: RefCell<HashMap<String, EntryRead>>,
    going: RefCell<Vec<(String, Duration)>>,
    /// By full name, and what Windows says about a feature.
    pub(crate) packages: RefCell<HashMap<String, PackageRead>>,
    pub(crate) feature: RefCell<Option<FeatureRead>>,
    pub(crate) acts: RefCell<HashMap<&'static str, Result<Act, StartFailure>>>,
    pub(crate) started: RefCell<Vec<String>>,
    pub(crate) ended: Rc<Cell<bool>>,
    installer_busy_until: Cell<Duration>,
    pub(crate) controls: Controls,
    /// What `helper` answers.
    pub(crate) helper: RefCell<Result<Arc<dyn Line>, StartFailure>>,
    /// What Windows' prompt answers.
    pub(crate) prompt: RefCell<Result<(), StartFailure>>,
    /// Real time for each wait, so that another thread keeps up.
    pub(crate) real_wait: Cell<Duration>,
    machine_wide: Cell<bool>,
    clicks: RefCell<Vec<Click>>,
    /// Entries that come back after being removed, with their
    /// command: once removed, the second read brings the entry
    /// back and it stays. The first read after removal sees it
    /// gone, so a single-point check is fooled.
    pub(crate) returns: RefCell<HashMap<String, String>>,
    returns_reads: RefCell<HashMap<String, usize>>,
}

impl Pc {
    /// Apps named `a`, `b` ... each with `C:\<name>\un.exe`.
    pub(crate) fn with(acts: &[(&'static str, Act)]) -> Self {
        let pc = Self {
            files: FakeFiles::with(&[
                r"C:\a\un.exe",
                r"C:\b\un.exe",
                r"C:\c\un.exe",
                r"C:\steam\steam.exe",
                r"C:\Program Files\Acme\un.exe",
                r"C:\Windows\System32\Dism.exe",
            ]),
            clock: Rc::default(),
            entries: RefCell::default(),
            going: RefCell::default(),
            packages: RefCell::default(),
            feature: RefCell::default(),
            acts: RefCell::default(),
            started: RefCell::default(),
            ended: Rc::default(),
            installer_busy_until: Cell::default(),
            controls: Controls::default(),
            helper: RefCell::new(Err(StartFailure::PromptDeclined)),
            prompt: RefCell::new(Err(StartFailure::PromptDeclined)),
            real_wait: Cell::default(),
            machine_wide: Cell::default(),
            clicks: RefCell::default(),
            returns: RefCell::default(),
            returns_reads: RefCell::default(),
        };
        for (name, act) in acts {
            pc.set(name, &format!(r"C:\{name}\un.exe"));
            pc.acts.borrow_mut().insert(name, Ok(act.clone()));
        }
        pc
    }

    pub(crate) fn set(&self, name: &str, command: &str) {
        let read = EntryRead::Present(entry(command));
        self.entries.borrow_mut().insert(name.to_owned(), read);
    }

    /// Pretend the system folder cannot be read.
    pub(crate) fn windows_unknown(&self) {
        self.files.windows_unknown.set(true);
    }

    /// Only machine-wide entries may be read from now on.
    pub(crate) fn only_machine_wide(self) -> Self {
        self.machine_wide.set(true);
        self
    }

    pub(crate) fn click(&self, at: Duration, what: impl Fn(&Pc) + 'static) {
        self.clicks.borrow_mut().push((at, Box::new(what)));
    }

    pub(crate) fn approve(&self, name: &str) -> Approved {
        Approved::review(&app(name), Style::Quiet, false, self).expect("approved")
    }

    /// Runs every named app and returns what happened.
    pub(crate) fn run(&self, names: &[&str]) -> (Vec<Outcome>, QueueEnd, Vec<(usize, Event)>) {
        let approved: Vec<Approved> = names.iter().map(|name| self.approve(name)).collect();
        self.run_approved(&approved)
    }

    pub(crate) fn run_approved(
        &self,
        approved: &[Approved],
    ) -> (Vec<Outcome>, QueueEnd, Vec<(usize, Event)>) {
        let mut events = Vec::new();
        let end = run(approved, self, &self.controls, &mut |index, event| {
            events.push((index, event));
        });
        let outcomes: Vec<Outcome> = events
            .iter()
            .filter_map(|(_, event)| match event {
                Event::Finished(outcome) => Some(outcome.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(outcomes.len(), approved.len(), "one end for each app");
        (outcomes, end, events)
    }

    pub(crate) fn one(&self, name: &str) -> Outcome {
        self.run(&[name]).0.remove(0)
    }
}

struct Pretend {
    act: Act,
    since: Duration,
    clock: Rc<Cell<Duration>>,
    ended: Rc<Cell<bool>>,
}

impl Family for Pretend {
    fn look(&mut self) -> Result<Look, String> {
        let time = self.clock.get() - self.since;
        let first = time < self.act.ends && !self.ended.get();
        let child = time < self.act.children_end && !self.ended.get();
        let work = if self.act.busy { time } else { Duration::ZERO };
        Ok(Look {
            running: usize::from(first) + usize::from(child),
            exit_code: (!first).then_some(self.act.code),
            used: Some((work / 2, work.as_secs() * 1_000_000)),
            sees_children: self.act.sees_children,
        })
    }

    fn end(&mut self) -> Result<(), String> {
        self.ended.set(true);
        Ok(())
    }
}

impl Outside for Pc {
    fn read_entry(&self, key: &RegistryKeyRef) -> EntryRead {
        assert!(!self.machine_wide.get() || key.hive == RegistryHive::LocalMachine);
        // Only once the entry has actually gone, and only on
        // the second read after that: the first read sees it
        // gone, the next brings it back and it stays.
        let command = (!self.entries.borrow().contains_key(&key.subkey))
            .then(|| self.returns.borrow().get(&key.subkey).cloned())
            .flatten();
        if let Some(command) = command {
            let mut reads = self.returns_reads.borrow_mut();
            let count = reads.entry(key.subkey.clone()).or_default();
            *count += 1;
            let second = *count == 2;
            drop(reads);
            if second {
                self.entries
                    .borrow_mut()
                    .insert(key.subkey.clone(), EntryRead::Present(entry(&command)));
            }
        }
        let entries = self.entries.borrow();
        entries.get(&key.subkey).cloned().unwrap_or(EntryRead::Gone)
    }

    fn read_package(&self, full_name: &str) -> PackageRead {
        let packages = self.packages.borrow();
        packages
            .get(full_name)
            .cloned()
            .unwrap_or(PackageRead::Gone {
                names: packages.keys().cloned().collect(),
            })
    }

    fn read_feature(&self, _: &str) -> FeatureRead {
        self.feature.borrow().clone().expect("a feature")
    }

    fn files(&self) -> &dyn Files {
        &self.files
    }

    fn installer_busy(&self) -> bool {
        self.clock.get() < self.installer_busy_until.get()
    }

    fn start(&self, launch: &Launch) -> Result<Box<dyn Family>, StartFailure> {
        let line = format!("{} {}", launch.program, launch.arguments);
        let name = launch.program.split('\\').nth(1).expect("a folder");
        self.begin(line.trim_end(), name)
    }

    fn start_with_prompt(&self, launch: &Launch) -> Result<Box<dyn Family>, StartFailure> {
        self.started.borrow_mut().push("a prompt".to_owned());
        self.prompt.borrow().clone()?;
        let line = format!("{} {}", launch.program, launch.arguments);
        self.begin(line.trim_end(), "prompted")
    }

    fn helper(&self) -> Result<Arc<dyn Line>, StartFailure> {
        self.helper.borrow().clone()
    }

    fn remove_package(&self, full_name: &str) -> Result<Box<dyn Family>, StartFailure> {
        self.begin(&format!("remove {full_name}"), "store")
    }

    fn now(&self) -> Duration {
        self.clock.get()
    }

    fn wait(&self, time: Duration) {
        self.pass(time);
    }
}

impl Pc {
    fn begin(&self, what: &str, name: &str) -> Result<Box<dyn Family>, StartFailure> {
        self.started.borrow_mut().push(what.to_owned());
        let act = self
            .acts
            .borrow()
            .get(name.to_lowercase().as_str())
            .cloned()
            .expect("an act")?;
        let now = self.clock.get();
        for (entry, after) in &act.removes {
            self.going
                .borrow_mut()
                .push(((*entry).to_owned(), now + *after));
        }
        self.ended.set(false);
        Ok(Box::new(Pretend {
            act,
            since: now,
            clock: Rc::clone(&self.clock),
            ended: Rc::clone(&self.ended),
        }))
    }

    fn pass(&self, time: Duration) {
        std::thread::sleep(self.real_wait.get());
        let now = self.clock.get() + time;
        assert!(now < Duration::from_secs(4 * 3600), "it waits forever");
        self.clock.set(now);
        self.going.borrow_mut().retain(|(name, at)| {
            if *at <= now {
                self.entries.borrow_mut().remove(name);
                self.packages.borrow_mut().remove(name);
                if name == "the feature" {
                    *self.feature.borrow_mut() = Some(FeatureRead::Off);
                }
            }
            *at > now
        });
        let due: Vec<Click> = self
            .clicks
            .borrow_mut()
            .extract_if(.., |(at, _)| *at <= now)
            .collect();
        for (_, click) in due {
            click(self);
        }
    }
}

pub(crate) fn app(name: &str) -> App {
    App::from_registry_key(
        RegistryKeyRef {
            hive: RegistryHive::CurrentUser,
            view: RegistryView::View64,
            subkey: name.to_owned(),
        },
        KnownOrUnknown::known(name.to_owned()),
    )
}

pub(crate) const REMOVED: Outcome = Outcome::Removed {
    restart_needed: false,
};

#[test]
fn an_app_is_removed_once_its_entry_is_gone() {
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    let (outcomes, end, events) = pc.run(&["a"]);
    assert_eq!((outcomes, end), (vec![REMOVED], QueueEnd::Done));
    assert_eq!(events[0], (0, Event::Started));
    assert_eq!(*pc.started.borrow(), [r"C:\a\un.exe"]);
}

#[test]
fn an_entry_that_comes_back_after_it_was_gone_is_not_removed() {
    // The uninstaller ends, the entry is gone, and then a second
    // uninstaller restores it. UpkeepMe must say so, not call the
    // app removed, and must never start it a second time.
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    pc.returns
        .borrow_mut()
        .insert("a".to_owned(), r"C:\a\un.exe".to_owned());
    assert_eq!(pc.one("a"), Outcome::StillInstalled);
    assert_eq!(pc.started.borrow().len(), 1, "started once, not twice");
}

#[test]
fn a_uninstaller_that_starts_a_second_one_waits_for_the_second() {
    // The first process ends, the entry goes, and the second one
    // it started keeps working. The run must not call the app
    // removed, or start the next app, until the second one ends
    // and the entry has been seen gone twice.
    let mut first = act(0, &["a"]);
    first.ends = SECOND;
    first.children_end = 10 * SECOND;
    let pc = Pc::with(&[("a", first), ("b", act(0, &["b"]))]);
    let (outcomes, _, events) = pc.run(&["a", "b"]);
    assert_eq!(outcomes, [REMOVED, REMOVED]);
    assert_eq!(
        events
            .iter()
            .filter(|(_, event)| *event == Event::Started)
            .map(|(index, _)| *index)
            .collect::<Vec<_>>(),
        [0, 1],
        "the second app started after the first family, not after its first process"
    );
    assert!(pc.now() >= 10 * SECOND, "waited for the second process");
}

#[test]
fn a_good_exit_code_alone_is_not_success() {
    let pc = Pc::with(&[("a", act(0, &[]))]);
    assert_eq!(pc.one("a"), Outcome::StillInstalled);
}

#[test]
fn a_bad_exit_code_does_not_hide_that_the_app_is_gone() {
    let pc = Pc::with(&[("a", act(5, &["a"]))]);
    assert_eq!(pc.one("a"), REMOVED);
}

#[test]
fn an_entry_may_go_a_little_after_its_uninstaller_ends() {
    let mut late = act(0, &["a"]);
    late.removes[0].1 = Duration::from_secs(4);
    assert_eq!(Pc::with(&[("a", late.clone())]).one("a"), REMOVED);
    late.removes[0].1 = Duration::from_secs(20);
    assert_eq!(Pc::with(&[("a", late)]).one("a"), Outcome::StillInstalled);
}

#[test]
fn a_child_that_outlives_its_parent_is_waited_for() {
    // The entry goes early, and the copy goes on working.
    let mut nsis = act(0, &["a"]);
    nsis.children_end = MINUTE;
    let pc = Pc::with(&[("a", nsis), ("b", act(0, &["b"]))]);
    let seen = Rc::new(Cell::new(usize::MAX));
    let write = Rc::clone(&seen);
    pc.click(Duration::from_secs(50), move |pc| {
        write.set(pc.started.borrow().len());
    });
    assert_eq!(pc.run(&["a", "b"]).0, [REMOVED, REMOVED]);
    assert_eq!(seen.get(), 1, "the second waited for the first");
}

#[test]
fn exit_codes_mean_what_their_installer_means() {
    use Installer::{Inno, Msi, Nsis, Other};
    for (installer, code, exit) in [
        (Msi, 0, Exit::Fine),
        (Msi, 3010, Exit::RestartNeeded),
        (Msi, 1641, Exit::RestartNeeded),
        (Msi, 1605, Exit::AlreadyRemoved),
        (Msi, 1602, Exit::Cancelled),
        (Msi, 1618, Exit::Busy),
        (Msi, 1603, Exit::Failed(1603)),
        (Msi, 1, Exit::Failed(1)),
        (Nsis, 1, Exit::Cancelled),
        (Nsis, 2, Exit::Cancelled),
        (Nsis, 1627, Exit::Fine),
        (Msi, 1627, Exit::Failed(1627)),
        (Inno, 1, Exit::Failed(1)),
        (Other, 2, Exit::Failed(2)),
        (Other, 3010, Exit::RestartNeeded),
        (Other, 0xC000_013A, Exit::Cancelled),
    ] {
        assert_eq!(read_exit(installer, code), exit, "{installer:?} {code}");
    }
}

#[test]
fn each_exit_code_has_its_own_ending() {
    for (code, left, gone) in [
        (
            3010,
            Outcome::RestartToFinish,
            Outcome::Removed {
                restart_needed: true,
            },
        ),
        (1602, Outcome::Cancelled, REMOVED),
        (1605, Outcome::StillInstalled, REMOVED),
        (1618, Outcome::AnotherInstallRunning, REMOVED),
        (5, Outcome::Failed { code: 5 }, REMOVED),
    ] {
        assert_eq!(Pc::with(&[("a", act(code, &[]))]).one("a"), left);
        assert_eq!(Pc::with(&[("a", act(code, &["a"]))]).one("a"), gone);
    }
}

#[test]
fn a_command_that_changed_since_review_is_not_run() {
    for new in [
        r"C:\b\un.exe",
        r"C:\a\un.exe /all",
        r#""C:\a\un.exe" /remove=C:\Users"#,
    ] {
        let pc = Pc::with(&[("a", act(0, &["a"]))]);
        let approved = pc.approve("a");
        pc.set("a", new);
        let outcome = pc.run_approved(&[approved]).0.remove(0);
        assert_eq!(outcome, Outcome::ChangedSinceReview, "{new}");
        assert!(pc.started.borrow().is_empty());
    }
    // The same command, written another way, is still the same.
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    let approved = pc.approve("a");
    pc.set("a", r#""c:\A\UN.exe""#);
    assert_eq!(pc.run_approved(&[approved]).0, [REMOVED]);
}

#[test]
fn a_locked_app_is_not_run_unless_it_was_unlocked() {
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    let mut locked = app("a");
    locked.protected = true;
    let review = |app: &App, unlocked| Approved::review(app, Style::Quiet, unlocked, &pc);
    assert_eq!(review(&locked, false), Err(NotApproved::Locked));
    assert!(review(&locked, true).is_ok());
    locked.protected_never_unlock = true;
    assert_eq!(review(&locked, true), Err(NotApproved::NeverUnlocks));
    // It became locked after the review.
    let approved = pc.approve("a");
    let mut now = entry(r"C:\a\un.exe");
    now.protected = true;
    let now = EntryRead::Present(now);
    pc.entries.borrow_mut().insert("a".to_owned(), now);
    let outcome = pc.run_approved(&[approved]).0;
    assert_eq!(outcome, [Outcome::ChangedSinceReview]);
    assert!(pc.started.borrow().is_empty());
}

#[test]
fn only_an_app_with_its_own_entry_can_be_reviewed() {
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    let review = |app: &App| Approved::review(app, Style::Quiet, false, &pc);
    let mut other = app("a");
    other.id = "something else".to_owned();
    assert_eq!(review(&other), Err(NotApproved::NoEntry));
    assert_eq!(review(&app("z")), Err(NotApproved::Gone));
    let unreadable = EntryRead::Unreadable("denied".to_owned());
    pc.entries.borrow_mut().insert("a".to_owned(), unreadable);
    assert!(matches!(review(&app("a")), Err(NotApproved::Unreadable(_))));
}

#[test]
fn an_entry_that_is_gone_is_done_only_after_something_ran() {
    let pc = Pc::with(&[("a", act(0, &["a", "b"])), ("b", act(0, &["b"]))]);
    assert_eq!(
        pc.run(&["a", "b"]).0,
        [REMOVED, Outcome::RemovedWithAnother]
    );
    assert_eq!(pc.started.borrow().len(), 1);

    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    let approved = pc.approve("a");
    pc.entries.borrow_mut().clear();
    let outcome = pc.run_approved(&[approved]).0;
    assert_eq!(outcome, [Outcome::NoLongerRegistered]);
}

#[test]
fn an_entry_that_cannot_be_read_is_neither_run_nor_called_gone() {
    let unreadable = || EntryRead::Unreadable("denied".to_owned());
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    let approved = pc.approve("a");
    pc.entries.borrow_mut().insert("a".to_owned(), unreadable());
    let outcome = pc.run_approved(&[approved]).0.remove(0);
    assert!(matches!(outcome, Outcome::Unreadable { .. }));
    assert!(pc.started.borrow().is_empty());
    // It becomes unreadable while its uninstaller runs.
    let pc = Pc::with(&[("a", act(0, &[]))]);
    pc.click(Duration::from_millis(500), move |pc| {
        pc.entries.borrow_mut().insert("a".to_owned(), unreadable());
    });
    assert_eq!(pc.one("a"), Outcome::StillInstalled);
}

#[test]
fn an_app_that_needs_administrator_rights_is_reported_and_the_rest_goes_on() {
    let pc = Pc::with(&[("a", act(0, &["a"])), ("b", act(0, &["b"]))]);
    pc.acts
        .borrow_mut()
        .insert("a", Err(StartFailure::NeedsAdministrator));
    assert_eq!(
        pc.run(&["a", "b"]).0,
        [Outcome::PromptDeclined, REMOVED],
        "Windows' prompt was shown, and the user said no"
    );
}

/// The times at which "This looks stuck" came and went.
pub(crate) fn stuck_notices(events: &[(usize, Event)]) -> Vec<bool> {
    events
        .iter()
        .filter_map(|(_, event)| match event {
            Event::LooksStuck(stuck) => Some(*stuck),
            _ => None,
        })
        .collect()
}

pub(crate) fn still(ends: Duration) -> Act {
    Act {
        ends,
        busy: false,
        ..act(0, &["a"])
    }
}

#[test]
fn an_idle_uninstaller_looks_stuck_after_half_a_minute_and_is_never_ended() {
    let short = Pc::with(&[("a", still(Duration::from_secs(29)))]).run(&["a"]);
    assert_eq!(stuck_notices(&short.2), [false; 0]);
    let pc = Pc::with(&[("a", still(5 * MINUTE))]);
    let (outcomes, _, events) = pc.run(&["a"]);
    assert_eq!(stuck_notices(&events), [true]);
    assert_eq!(outcomes, [REMOVED]);
    assert!(!pc.ended.get(), "nothing is ended without a click");
    let mut working = still(5 * MINUTE);
    working.busy = true;
    let events = Pc::with(&[("a", working)]).run(&["a"]).2;
    assert_eq!(stuck_notices(&events), [false; 0]);
}

#[test]
fn keep_waiting_takes_the_notice_away_until_it_looks_stuck_again() {
    let pc = Pc::with(&[("a", still(2 * MINUTE))]);
    pc.click(Duration::from_secs(45), |pc| {
        pc.controls.ask(Request::KeepWaiting);
    });
    let events = pc.run(&["a"]).2;
    assert_eq!(stuck_notices(&events), [true, false, true]);
}

#[test]
fn an_msi_uninstall_never_looks_stuck_and_cannot_be_skipped() {
    let pc = msi_pc(still(2 * MINUTE));
    pc.click(Duration::from_secs(5), |pc| pc.controls.ask(Request::Skip));
    let (outcomes, _, events) = pc.run(&["a"]);
    assert_eq!(outcomes, [REMOVED]);
    assert_eq!(stuck_notices(&events), [false; 0]);
}

fn msi_pc(act: Act) -> Pc {
    let pc = Pc::with(&[]);
    pc.set("a", "MsiExec.exe /I{12345678-9ABC-DEF0-1234-56789ABCDEF0}");
    // `C:\Windows\System32\msiexec.exe`
    pc.acts.borrow_mut().insert("windows", Ok(act));
    pc
}

#[test]
fn an_msi_uninstall_can_be_ended_and_then_looks_whether_the_app_is_gone() {
    // Entry still there after End: ended, not removed.
    let mut stays = still(NEVER);
    stays.removes.clear();
    let pc = msi_pc(stays);
    pc.click(MINUTE, |pc| pc.controls.ask(Request::End));
    assert_eq!(pc.one("a"), Outcome::Ended);
    assert!(pc.ended.get());
    // Entry gone: removed.
    let pc = msi_pc(still(NEVER));
    pc.click(MINUTE, |pc| pc.controls.ask(Request::End));
    assert_eq!(pc.one("a"), REMOVED);
    assert!(pc.ended.get());
}

#[test]
fn skip_goes_on_and_leaves_it_running() {
    let pc = Pc::with(&[("a", still(NEVER)), ("b", act(0, &["b"]))]);
    pc.click(MINUTE, |pc| pc.controls.ask(Request::Skip));
    let (outcomes, end, _) = pc.run(&["a", "b"]);
    assert_eq!(outcomes, [Outcome::Skipped, REMOVED]);
    assert_eq!(end, QueueEnd::Done);
    assert!(!pc.ended.get());
    assert!(outcomes[0].may_still_run() && !outcomes[1].may_still_run());
}

#[test]
fn end_ends_it_and_then_looks_whether_the_app_is_gone() {
    let mut stays = still(NEVER);
    stays.removes.clear();
    let pc = Pc::with(&[("a", stays)]);
    pc.click(MINUTE, |pc| pc.controls.ask(Request::End));
    assert_eq!(pc.one("a"), Outcome::Ended);
    assert!(pc.ended.get());
    let pc = Pc::with(&[("a", still(NEVER))]);
    pc.click(MINUTE, |pc| pc.controls.ask(Request::End));
    assert_eq!(pc.one("a"), REMOVED);
}

#[test]
fn a_late_click_does_not_reach_the_next_app() {
    let pc = Pc::with(&[("a", act(0, &["a"])), ("b", still(MINUTE))]);
    // Pressed while the first one's entry is being checked.
    let mut slow = act(0, &["a"]);
    slow.removes[0].1 = Duration::from_secs(4);
    pc.acts.borrow_mut().insert("a", Ok(slow));
    pc.click(Duration::from_secs(3), |pc| {
        pc.controls.ask(Request::End);
    });
    pc.run(&["a", "b"]);
    assert!(!pc.ended.get());
}

#[test]
fn a_late_skip_does_not_reach_the_next_app() {
    let mut second = still(MINUTE);
    second.removes = vec![("b", MINUTE)];
    let pc = Pc::with(&[("a", act(0, &["a"])), ("b", second)]);
    // Pressed while the first one's entry is being checked.
    let mut slow = act(0, &["a"]);
    slow.removes[0].1 = Duration::from_secs(4);
    pc.acts.borrow_mut().insert("a", Ok(slow));
    pc.click(Duration::from_secs(3), |pc| {
        pc.controls.ask(Request::Skip);
    });
    let (outcomes, _, _) = pc.run(&["a", "b"]);
    assert_eq!(outcomes, [REMOVED, REMOVED]);
}

#[test]
fn stop_finishes_this_app_and_starts_no_other() {
    let pc = Pc::with(&[
        ("a", act(0, &["a"])),
        ("b", act(0, &["b"])),
        ("c", act(0, &["c"])),
    ]);
    pc.click(Duration::from_millis(500), |pc| pc.controls.stop());
    let (outcomes, end, _) = pc.run(&["a", "b", "c"]);
    assert_eq!(
        outcomes,
        [REMOVED, Outcome::NotStarted, Outcome::NotStarted]
    );
    assert_eq!(end, QueueEnd::Stopped);
    assert_eq!(pc.started.borrow().len(), 1);
}

#[test]
fn pause_waits_between_apps_and_stop_ends_a_pause() {
    let pc = Pc::with(&[("a", act(0, &["a"])), ("b", act(0, &["b"]))]);
    pc.click(Duration::from_millis(500), |pc| pc.controls.pause(true));
    pc.click(5 * MINUTE, |pc| pc.controls.pause(false));
    let (outcomes, _, events) = pc.run(&["a", "b"]);
    assert_eq!(outcomes, [REMOVED, REMOVED]);
    assert!(pc.now() > 5 * MINUTE);
    assert_eq!(
        events.iter().filter(|(_, e)| *e == Event::Paused).count(),
        1
    );

    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    pc.controls.pause(true);
    pc.click(MINUTE, |pc| pc.controls.stop());
    assert_eq!(pc.run(&["a"]).0, [Outcome::NotStarted]);
}

#[test]
fn half_an_hour_stops_the_run_and_leaves_the_uninstaller_alone() {
    let mut endless = act(0, &["a"]);
    endless.ends = NEVER;
    let pc = Pc::with(&[("a", endless), ("b", act(0, &["b"]))]);
    let (outcomes, end, _) = pc.run(&["a", "b"]);
    // Its entry is gone, but it is still at work: not done.
    assert_eq!(outcomes, [Outcome::TookTooLong, Outcome::NotStarted]);
    assert_eq!(end, QueueEnd::TookTooLong);
    assert!(!pc.ended.get());
    let minutes = pc.now().as_secs() / 60;
    assert_eq!(minutes, 30);
}

#[test]
fn an_msi_uninstall_waits_for_another_installation() {
    let pc = msi_pc(act(0, &["a"]));
    pc.installer_busy_until.set(3 * MINUTE);
    let (outcomes, _, events) = pc.run(&["a"]);
    assert_eq!(outcomes, [REMOVED]);
    assert!(events.contains(&(0, Event::WaitingForInstaller)));
    assert!(pc.now() >= 3 * MINUTE);

    // It does not wait forever: `msiexec` then says it is busy.
    let pc = msi_pc(act(1618, &[]));
    pc.installer_busy_until.set(NEVER);
    assert_eq!(pc.one("a"), Outcome::AnotherInstallRunning);
    assert_eq!(pc.now().as_secs() / 60, 10);

    // What was being installed replaced this very entry.
    let pc = msi_pc(act(0, &["a"]));
    pc.installer_busy_until.set(MINUTE);
    pc.click(Duration::from_secs(30), |pc| pc.set("a", r"C:\b\un.exe"));
    assert_eq!(pc.one("a"), Outcome::ChangedSinceReview);
    assert!(pc.started.borrow().is_empty());

    // Others do not wait.
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    pc.installer_busy_until.set(NEVER);
    assert_eq!(pc.one("a"), REMOVED);
    assert!(pc.now() < MINUTE);
}

#[test]
fn a_steam_game_is_done_when_its_entry_goes_not_when_steam_ends() {
    let steam = |after: Duration| {
        let mut hand_off = act(0, &["a"]);
        hand_off.removes[0].1 = after;
        let pc = Pc::with(&[]);
        pc.set("a", r#""C:\steam\steam.exe" steam://uninstall/440"#);
        pc.acts.borrow_mut().insert("steam", Ok(hand_off));
        pc
    };
    let pc = steam(5 * MINUTE);
    assert_eq!(pc.one("a"), REMOVED);
    assert!(pc.now() >= 5 * MINUTE);
    let pc = steam(NEVER);
    assert_eq!(pc.one("a"), Outcome::SteamDidNotFinish);
    assert_eq!(pc.now().as_secs() / 60, 10);
}

#[test]
fn the_order_is_windows_first_then_quiet_then_parts_of_other_apps() {
    let pc = Pc::with(&[]);
    let msi = |number: u32| format!("MsiExec.exe /X{{{number:08}-9ABC-DEF0-1234-56789ABCDEF0}}");
    let make = |name: &str, command: &str, kilobytes: u64, change: fn(&mut App)| {
        pc.set(name, command);
        let mut one = app(name);
        one.size = KnownOrUnknown::known(SizeValue {
            bytes: kilobytes * 1024,
            source: SizeSource::Registry,
        });
        let approved = pc.approve(name);
        change(&mut one);
        (one, approved)
    };
    let mut apps = vec![
        make("locked", r"C:\a\un.exe /S", 900_000, |app| {
            app.protected = true;
        }),
        make("part", r"C:\a\un.exe /S", 900_000, |app| {
            app.system_component = true;
        }),
        make("update", r"C:\a\un.exe /S", 900_000, |app| {
            app.is_update = true;
        }),
        make("small", r"C:\a\un.exe /S", 10, |_| {}),
        make("big", r"C:\a\un.exe /S", 900_000, |_| {}),
        make("big msi", &msi(1), 200_000, |_| {}),
        make("small msi", &msi(2), 20, |_| {}),
        make("window", r"C:\a\un.exe", 10, |_| {}),
    ];
    put_in_order(&mut apps);
    let names: Vec<&str> = apps
        .iter()
        .filter_map(|(app, _)| app.name.as_known().map(String::as_str))
        .collect();
    assert_eq!(
        names,
        [
            "window",
            "big msi",
            "big",
            "small msi",
            "small",
            "locked",
            "part",
            "update"
        ]
    );
    assert_eq!(apps[0].1.how(), How::OwnWindow);
}

fn raw(change: impl FnOnce(&mut platform::RawRegistryEntry)) -> platform::RawRegistryEntry {
    let mut entry = platform::RawRegistryEntry {
        key: platform::UninstallKey {
            hive: platform::RegistryHive::CurrentUser,
            view: platform::RegistryView::View64,
            subkey: "Acme".to_owned(),
        },
        display_name: Some("Acme".to_owned()),
        publisher: None,
        display_version: None,
        estimated_size: None,
        install_date: None,
        install_location: None,
        display_icon: None,
        uninstall_string: Some("un.exe".to_owned()),
        quiet_uninstall_string: None,
        modify_path: None,
        about_url: None,
        parent_key_name: None,
        release_type: None,
        default_value: None,
        system_component: None,
        no_remove: None,
        no_remove_unreadable: false,
        windows_installer: None,
        is_update: false,
        protected_by_name: false,
        protected: false,
        uninstaller_type: upkeepme_core::app::UninstallerType::Unknown,
        value_names: Vec::new(),
        problems: Vec::new(),
    };
    change(&mut entry);
    entry
}

#[test]
fn an_entry_is_gone_only_when_windows_says_so() {
    let present = |read| matches!(read, EntryRead::Present(_));
    assert!(present(read_result(Ok(raw(|_| {})))));
    assert!(present(read_result(Ok(raw(|entry| {
        entry.quiet_uninstall_string = entry.uninstall_string.take();
    })))));
    let gone = |change: fn(&mut platform::RawRegistryEntry)| read_result(Ok(raw(change)));
    assert_eq!(gone(|entry| entry.display_name = None), EntryRead::Gone);
    assert_eq!(
        gone(|entry| entry.uninstall_string = Some(" ".to_owned())),
        EntryRead::Gone
    );
    let error = |code| read_result(Err(platform::PlatformError::with_code("read", "key", code)));
    assert_eq!(error(2), EntryRead::Gone);
    assert!(matches!(error(5), EntryRead::Unreadable(_)));
    // A command that could not be read is not a missing command.
    for field in ["UninstallString_hidden", "DisplayName", "(value names)"] {
        let read = read_result(Ok(raw(|entry| {
            entry.uninstall_string = None;
            entry.problems.push(platform::RawFieldProblem {
                field: field.to_owned(),
                reason: "denied".to_owned(),
            });
        })));
        assert!(matches!(read, EntryRead::Unreadable(_)), "{field}");
    }
}

#[test]
fn a_browser_left_open_does_not_hold_up_the_run_unless_it_is_the_app() {
    assert!(!is_at_work(Some("Chrome.exe"), Some("un.exe")));
    assert!(is_at_work(Some("Chrome.exe"), Some("chrome.exe")));
    assert!(is_at_work(Some("Au_.exe"), Some("un.exe")));
    assert!(is_at_work(None, Some("un.exe")));
}

#[test]
fn a_merged_app_runs_one_command_from_the_entry_its_details_came_from() {
    // "b" is listed first, but the app's ID is "a"'s key, so only
    // "a"'s command may run.
    let pc = Pc::with(&[("a", act(0, &["a"])), ("b", act(0, &["b"]))]);
    let mut merged = app("a");
    merged.registry_keys.insert(
        0,
        RegistryKeyRef {
            hive: RegistryHive::CurrentUser,
            view: RegistryView::View64,
            subkey: "b".to_owned(),
        },
    );
    let approved = Approved::review(&merged, Style::Quiet, false, &pc).expect("approved");
    let outcomes = pc.run_approved(&[approved]).0;
    assert_eq!(outcomes, [REMOVED]);
    assert_eq!(*pc.started.borrow(), [r"C:\a\un.exe"]);
}

#[test]
fn the_same_app_ticked_twice_runs_one_uninstaller_not_two() {
    // Two registry entries, one app, one command. Both are
    // ticked and reviewed. The first uninstaller takes both
    // entries with it, so the second is reported as removed
    // with the first, and no second uninstaller is started.
    let pc = Pc::with(&[("a", act(0, &["a", "b"]))]);
    pc.set("b", r"C:\a\un.exe");
    let approved = [pc.approve("a"), pc.approve("b")];
    let (outcomes, end, _) = pc.run_approved(&approved);
    assert_eq!(outcomes, [REMOVED, Outcome::RemovedWithAnother]);
    assert_eq!(end, QueueEnd::Done);
    assert_eq!(*pc.started.borrow(), [r"C:\a\un.exe"], "started once");
}

#[test]
fn a_registered_value_is_never_used_from_the_review() {
    // `Registered` carries everything the command depends on, so
    // a changed name or flag is noticed too.
    let pc = msi_pc(act(0, &["a"]));
    let approved = pc.approve("a");
    let changed = Registered {
        key_name: "{99999999-9ABC-DEF0-1234-56789ABCDEF0}".to_owned(),
        ..entry("MsiExec.exe /I{12345678-9ABC-DEF0-1234-56789ABCDEF0}")
    };
    pc.entries
        .borrow_mut()
        .insert("a".to_owned(), EntryRead::Present(changed));
    assert_eq!(
        pc.run_approved(&[approved]).0,
        [Outcome::ChangedSinceReview]
    );
}
