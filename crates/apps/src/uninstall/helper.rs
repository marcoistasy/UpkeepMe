//! Both sides of the elevated helper.
//!
//! [`serve`] is the helper's. It treats the app as untrusted: it
//! takes only the requests in [`super::message`], reads the entry
//! itself, builds the command itself, and runs it only when it is
//! the command that was reviewed.
//!
//! [`ask`] is the app's. It has one app removed by the helper and
//! passes the user's clicks on.
//!
//! **Programs that anyone can change.** A machine-wide entry can
//! name a program in a folder that every program on the PC may
//! write to, such as one on `D:\`. Run from here, whatever is in
//! that file would get administrator rights without the user
//! seeing its name. Those are left to Windows' own prompt, which
//! shows it: [`may_run_elevated`].

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use platform::{KnownPlaces, Received};
use upkeepme_core::app::RegistryKeyRef;

use super::command::{Files, Installer, Launch};
use super::leftover::LeftoverDoor;
use super::message::{
    FromHelper, LeftoverFolderRequest, LeftoverOutcome, LeftoverRegistryRequest, RunRequest,
    ToHelper, VERSION,
};
use super::one_app::{
    Approved, EntryRead, Family, FeatureRead, INSTALLER_WAIT, LONGEST_RUN, Outside, PackageRead,
    StartFailure, Way, run_one,
};
use super::queue::{Controls, Event};
use super::result::Outcome;
use crate::path_is_at_or_below;

/// A channel between the two programs.
pub trait Line: Send + Sync {
    fn send(&self, message: &str) -> Result<(), String>;
    /// `None` waits as long as it takes.
    fn receive(&self, limit: Option<Duration>) -> Received;
}

impl Line for platform::Pipe {
    fn send(&self, message: &str) -> Result<(), String> {
        platform::Pipe::send(self, message).map_err(|err| err.to_string())
    }

    fn receive(&self, limit: Option<Duration>) -> Received {
        platform::Pipe::receive(self, limit)
    }
}

// ---- The helper's side ----

/// One piece of work for the helper, as the reader hands it
/// over in the order it arrived.
enum Work {
    Run(RunRequest),
    RecycleFolder(LeftoverFolderRequest),
    RemoveRegistry(LeftoverRegistryRequest),
}

/// Works for the app until the channel closes. Then it starts
/// nothing more, and leaves a running uninstaller alone.
///
/// `same_user` says whether the process at the other end is
/// the same user as this helper. An administrator can be a
/// different user from the one who uses the app: uninstalls
/// do not care, but leftovers do, because their checks read
/// that user's apps and registry. When the users differ,
/// every leftover request is refused before the door is
/// touched.
pub fn serve(
    line: &dyn Line,
    outside: &dyn Outside,
    rules: &ElevatedRules,
    leftovers: &dyn LeftoverDoor,
    same_user: bool,
) {
    let guarded = Guarded { outside, rules };
    let controls = Controls::default();
    let say = |message: FromHelper| line.send(&message.to_text()).is_ok();
    if !say(FromHelper::Ready {
        version: VERSION.to_owned(),
    }) {
        return;
    }
    let (sender, requests) = channel();
    std::thread::scope(|scope| {
        let controls = &controls;
        scope.spawn(move || {
            while let Received::Message(text) = line.receive(None) {
                match ToHelper::from_text(&text) {
                    Some(ToHelper::Run(request)) => {
                        if sender.send(Work::Run(request)).is_err() {
                            break;
                        }
                    }
                    Some(ToHelper::RecycleLeftover(request)) => {
                        if sender.send(Work::RecycleFolder(request)).is_err() {
                            break;
                        }
                    }
                    Some(ToHelper::RemoveLeftoverRegistry(request)) => {
                        if sender.send(Work::RemoveRegistry(request)).is_err() {
                            break;
                        }
                    }
                    Some(ToHelper::Ask(request)) => controls.ask(request),
                    Some(ToHelper::Stop) => controls.stop(),
                    // Not the app we know. Trust nothing after it.
                    None => break,
                }
            }
            controls.let_go();
        });
        for work in requests {
            if controls.is_let_go() {
                break;
            }
            match work {
                Work::Run(request) => {
                    let mut something_ran = request.something_ran;
                    // A fault of ours must not leave the app
                    // waiting for an answer. Something may
                    // have been started, so the run ends
                    // there.
                    let outcome = catch_unwind(AssertUnwindSafe(|| {
                        run_request(&request, &mut something_ran, &guarded, controls, &say)
                    }))
                    .unwrap_or(Outcome::HelperLost);
                    if !say(FromHelper::Done {
                        something_ran,
                        outcome,
                    }) {
                        break;
                    }
                }
                Work::RecycleFolder(request) => {
                    let outcome = catch_unwind(AssertUnwindSafe(|| {
                        leftover_request(Work::RecycleFolder(request), leftovers, same_user)
                    }))
                    .unwrap_or(LeftoverOutcome::Kept {
                        reason: "the helper faulted on the leftover request".to_owned(),
                    });
                    if !say(FromHelper::LeftoverDone(outcome)) {
                        break;
                    }
                }
                Work::RemoveRegistry(request) => {
                    let outcome = catch_unwind(AssertUnwindSafe(|| {
                        leftover_request(Work::RemoveRegistry(request), leftovers, same_user)
                    }))
                    .unwrap_or(LeftoverOutcome::Kept {
                        reason: "the helper faulted on the leftover request".to_owned(),
                    });
                    if !say(FromHelper::LeftoverDone(outcome)) {
                        break;
                    }
                }
            }
        }
        // The reader ends when the channel closes, and this end is
        // open until `serve` returns. Every way out of the loop
        // above means the other end is gone.
    });
}

/// One leftover request, through its door or not at all: when
/// the administrator is a different user, the checks would
/// read the wrong user's apps, so the request is kept
/// without the door being called.
fn leftover_request(work: Work, leftovers: &dyn LeftoverDoor, same_user: bool) -> LeftoverOutcome {
    if !same_user {
        return LeftoverOutcome::Kept {
            reason: "the administrator is a different user from the one who uses the app, so the helper would read the wrong user's apps".to_owned(),
        };
    }
    let result = match work {
        Work::RecycleFolder(request) => leftovers
            .recycle_folder(&request)
            .map(|_| LeftoverOutcome::Recycled),
        Work::RemoveRegistry(request) => leftovers
            .remove_registry(&request)
            .map(|_| LeftoverOutcome::RegistryRemoved),
        Work::Run(_) => Err("not a leftover request".to_owned()),
    };
    result.unwrap_or_else(|reason| LeftoverOutcome::Kept { reason })
}

fn run_request(
    request: &RunRequest,
    something_ran: &mut bool,
    outside: &Guarded,
    controls: &Controls,
    say: &dyn Fn(FromHelper) -> bool,
) -> Outcome {
    let approved = match Approved::from_request(request, *something_ran, outside) {
        Ok(approved) => approved,
        Err(outcome) => return outcome,
    };
    // A click meant for the app before must not reach this one.
    controls.take_request();
    run_one(
        &approved,
        something_ran,
        Way::Direct,
        outside,
        controls,
        &mut |event| {
            let message = match event {
                Event::WaitingForInstaller => FromHelper::WaitingForInstaller,
                Event::LooksStuck(stuck) => FromHelper::LooksStuck(stuck),
                Event::CouldNotEnd => FromHelper::CouldNotEnd,
                // The queue's own, which the app sends itself.
                Event::Started | Event::Paused | Event::Finished(_) => return,
            };
            // A lost channel is noticed by the reader.
            say(message);
        },
    )
}

/// Where a program must be to get the helper's rights.
pub struct ElevatedRules {
    pub places: KnownPlaces,
    /// A path with its links and short names followed, or `None`.
    pub real_path: fn(&str) -> Option<String>,
}

/// The program to start with administrator rights, by its real
/// path, or `None` when it needs Windows' own prompt.
///
/// - `msiexec.exe` with a product code, and `Dism.exe`, both as
///   this crate writes the command. Other programs of Windows,
///   such as `rundll32.exe` and `cmd.exe`, run whatever their
///   arguments name, so they get the prompt.
/// - A program in Program Files, or in the folder where setup
///   bundles keep themselves (`ProgramData\Package Cache`). By
///   default only administrators can change those.
pub(crate) fn may_run_elevated(launch: &Launch, rules: &ElevatedRules) -> Option<String> {
    let program = (rules.real_path)(&launch.program)?;
    let places = &rules.places;
    let is_at = |path: String| path.eq_ignore_ascii_case(&program);
    let allowed = match launch.installer {
        Installer::Msi => {
            launch.arguments.starts_with("/x {")
                && is_at(format!(r"{}\System32\msiexec.exe", places.windows))
        }
        Installer::Feature => is_at(format!(r"{}\System32\Dism.exe", places.windows)),
        // Steam must never run as administrator.
        Installer::Steam | Installer::Store => false,
        Installer::Inno | Installer::Nsis | Installer::Other => {
            places
                .program_files
                .iter()
                .any(|folder| path_is_at_or_below(&program, folder))
                || path_is_at_or_below(&program, &format!(r"{}\Package Cache", places.program_data))
        }
    };
    allowed.then_some(program)
}

/// The PC as the helper may use it.
struct Guarded<'a> {
    outside: &'a dyn Outside,
    rules: &'a ElevatedRules,
}

impl Outside for Guarded<'_> {
    fn read_entry(&self, key: &RegistryKeyRef) -> EntryRead {
        self.outside.read_entry(key)
    }

    fn read_package(&self, _: &str) -> PackageRead {
        PackageRead::Unreadable("packages are not the helper's".to_owned())
    }

    fn read_feature(&self, name: &str) -> FeatureRead {
        self.outside.read_feature(name)
    }

    fn files(&self) -> &dyn Files {
        self.outside.files()
    }

    fn installer_busy(&self) -> bool {
        self.outside.installer_busy()
    }

    fn start(&self, launch: &Launch) -> Result<Box<dyn Family>, StartFailure> {
        let program = may_run_elevated(launch, self.rules).ok_or(StartFailure::NeedsOwnPrompt)?;
        self.outside.start(&Launch {
            program,
            ..launch.clone()
        })
    }

    fn start_with_prompt(&self, _: &Launch) -> Result<Box<dyn Family>, StartFailure> {
        Err(StartFailure::NeedsOwnPrompt)
    }

    fn remove_package(&self, _: &str) -> Result<Box<dyn Family>, StartFailure> {
        Err(StartFailure::NeedsAdministrator)
    }

    fn helper(&self) -> Result<Arc<dyn Line>, StartFailure> {
        Err(StartFailure::NeedsAdministrator)
    }

    fn now(&self) -> Duration {
        self.outside.now()
    }

    fn wait(&self, time: Duration) {
        self.outside.wait(time);
    }
}

// ---- The app's side ----

/// How often clicks are passed on.
const CLICKS: Duration = Duration::from_millis(200);

/// The helper gives up on everything it waits for well before
/// this.
const LONGEST_ANSWER: Duration =
    Duration::from_secs(LONGEST_RUN.as_secs() + INSTALLER_WAIT.as_secs() + 5 * 60);

/// Has the helper remove one app.
pub(crate) fn ask(
    request: &RunRequest,
    something_ran: &mut bool,
    line: &dyn Line,
    controls: &Controls,
    tell: &mut dyn FnMut(Event),
) -> Outcome {
    if line
        .send(&ToHelper::Run(request.clone()).to_text())
        .is_err()
    {
        return Outcome::HelperLost;
    }
    let mut told_to_stop = false;
    let asked = Instant::now();
    loop {
        if asked.elapsed() >= LONGEST_ANSWER {
            return Outcome::HelperLost;
        }
        match line.receive(Some(CLICKS)) {
            Received::Message(text) => match FromHelper::from_text(&text) {
                Some(FromHelper::Done {
                    something_ran: ran,
                    outcome,
                }) => {
                    *something_ran |= ran;
                    return outcome;
                }
                Some(FromHelper::WaitingForInstaller) => tell(Event::WaitingForInstaller),
                Some(FromHelper::LooksStuck(stuck)) => tell(Event::LooksStuck(stuck)),
                Some(FromHelper::CouldNotEnd) => tell(Event::CouldNotEnd),
                Some(FromHelper::Ready { .. }) | Some(FromHelper::LeftoverDone(_)) | None => {
                    return Outcome::HelperLost;
                }
            },
            Received::Nothing => {}
            Received::Closed => return Outcome::HelperLost,
        }
        let mut pass_on = Vec::new();
        if let Some(request) = controls.take_request() {
            pass_on.push(ToHelper::Ask(request));
        }
        if controls.is_stopping() && !told_to_stop {
            told_to_stop = true;
            pass_on.push(ToHelper::Stop);
        }
        for message in pass_on {
            if line.send(&message.to_text()).is_err() {
                return Outcome::HelperLost;
            }
        }
    }
}

/// Ask the helper to recycle one leftover folder. The
/// helper re-proves everything itself and answers with a
/// [`LeftoverOutcome`]; a lost channel or a missing
/// answer keeps the item, with the reason.
pub fn ask_leftover_folder(line: &dyn Line, request: &LeftoverFolderRequest) -> LeftoverOutcome {
    ask_leftover(line, ToHelper::RecycleLeftover(request.clone()))
}

/// Ask the helper to remove one leftover from the
/// machine's registry. The helper backs the item up itself
/// and answers with a [`LeftoverOutcome`]; a lost
/// channel or a missing answer keeps the item.
pub fn ask_leftover_registry(
    line: &dyn Line,
    request: &LeftoverRegistryRequest,
) -> LeftoverOutcome {
    ask_leftover(line, ToHelper::RemoveLeftoverRegistry(request.clone()))
}

fn ask_leftover(line: &dyn Line, message: ToHelper) -> LeftoverOutcome {
    if line.send(&message.to_text()).is_err() {
        return LeftoverOutcome::Kept {
            reason: "the helper channel closed".to_owned(),
        };
    }
    let asked = Instant::now();
    loop {
        if asked.elapsed() >= LONGEST_ANSWER {
            return LeftoverOutcome::Kept {
                reason: "the helper did not answer".to_owned(),
            };
        }
        match line.receive(Some(CLICKS)) {
            Received::Message(text) => match FromHelper::from_text(&text) {
                Some(FromHelper::LeftoverDone(outcome)) => return outcome,
                Some(FromHelper::Ready { .. }) | Some(_) | None => {
                    return LeftoverOutcome::Kept {
                        reason: "the helper answered with something else".to_owned(),
                    };
                }
            },
            Received::Nothing => {}
            Received::Closed => {
                return LeftoverOutcome::Kept {
                    reason: "the helper closed".to_owned(),
                };
            }
        }
    }
}

/// Whether a new channel leads to our own helper.
pub(crate) fn is_ready(line: &dyn Line, limit: Duration) -> bool {
    match line.receive(Some(limit)) {
        Received::Message(text) => {
            FromHelper::from_text(&text)
                == Some(FromHelper::Ready {
                    version: VERSION.to_owned(),
                })
        }
        Received::Nothing | Received::Closed => false,
    }
}
