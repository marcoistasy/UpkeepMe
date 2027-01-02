//! The elevated helper, with both sides in this test program: the
//! app on this thread, the helper on another, each with its own
//! pretend PC. Nothing is started and no prompt is shown.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use platform::{KnownPlaces, Received};
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};

use crate::uninstall::command::{How, Installer, Launch, NoLaunch, Style};
use crate::uninstall::helper::{
    ElevatedRules, Line, ask_leftover_folder, ask_leftover_registry, is_ready, may_run_elevated,
    serve,
};
use crate::uninstall::leftover::LeftoverDoor;
use crate::uninstall::message::{
    FromHelper, LeftoverFolderRequest, LeftoverOutcome, LeftoverRegistryItem,
    LeftoverRegistryRequest, MachineTarget, RunRequest, ToHelper, VERSION,
};
use crate::uninstall::one_app::{Approved, EntryRead, StartFailure};
use crate::uninstall::queue::{Event, QueueEnd, Request};
use crate::uninstall::result::Outcome;
use crate::uninstall_command_tests::entry;
use crate::uninstall_run_tests::{
    Act, MINUTE, NEVER, Pc, REMOVED, SECOND, act, app, still, stuck_notices,
};

const ACME: &str = r"C:\Program Files\Acme\un.exe";
const SOON: Duration = Duration::from_secs(10);

/// One end of a channel inside this program.
struct End {
    sender: Mutex<Sender<String>>,
    receiver: Mutex<Receiver<String>>,
}

fn line() -> (Arc<End>, Arc<End>) {
    let ((to_b, from_a), (to_a, from_b)) = (channel(), channel());
    let end = |sender, receiver| {
        Arc::new(End {
            sender: Mutex::new(sender),
            receiver: Mutex::new(receiver),
        })
    };
    (end(to_b, from_b), end(to_a, from_a))
}

impl Line for End {
    fn send(&self, message: &str) -> Result<(), String> {
        let sender = self.sender.lock().expect("sender");
        sender.send(message.to_owned()).map_err(|_| "closed".into())
    }

    fn receive(&self, limit: Option<Duration>) -> Received {
        let receiver = self.receiver.lock().expect("receiver");
        match receiver.recv_timeout(limit.unwrap_or(NEVER)) {
            Ok(text) => Received::Message(text),
            Err(RecvTimeoutError::Timeout) => Received::Nothing,
            Err(RecvTimeoutError::Disconnected) => Received::Closed,
        }
    }
}

/// A leftover door that records what it was asked and
/// answers as configured. It touches nothing real.
#[derive(Default)]
struct FakeLeftovers {
    calls: Mutex<Vec<String>>,
    folder_error: Mutex<Option<String>>,
}

impl FakeLeftovers {
    fn refusing_folder(reason: &str) -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
            folder_error: Mutex::new(Some(reason.to_owned())),
        }
    }

    fn calls(&self) -> Vec<String> {
        self.calls.lock().expect("calls").clone()
    }
}

impl LeftoverDoor for FakeLeftovers {
    fn recycle_folder(&self, request: &LeftoverFolderRequest) -> Result<(), String> {
        self.calls
            .lock()
            .expect("calls")
            .push(format!("folder:{}", request.path));
        self.folder_error
            .lock()
            .expect("folder_error")
            .clone()
            .map_or(Ok(()), Err)
    }

    fn remove_registry(&self, request: &LeftoverRegistryRequest) -> Result<(), String> {
        self.calls
            .lock()
            .expect("calls")
            .push(format!("registry:{}", request.address.full_path()));
        Ok(())
    }
}

/// `C:\link\...` is a link to a folder anyone can change.
fn rules() -> ElevatedRules {
    ElevatedRules {
        places: KnownPlaces {
            windows: r"C:\Windows".to_owned(),
            program_files: vec![
                r"C:\Program Files".to_owned(),
                r"C:\Program Files (x86)".to_owned(),
            ],
            program_data: r"C:\ProgramData".to_owned(),
        },
        real_path: |path| {
            (!path.contains("gone")).then(|| {
                path.replace(r"C:\Program Files\link", r"D:\Anyone")
                    .replace(r"C:\PROGRA~1", r"C:\Program Files")
            })
        },
    }
}

/// Does `work` while a helper waits at the other end, on the PC
/// that `build` makes. Returns what the helper started, too.
pub(crate) fn helped<T>(
    pc: &Pc,
    build: impl FnOnce() -> Pc + Send,
    work: impl FnOnce() -> T,
) -> (T, Vec<String>) {
    let (ours, theirs) = line();
    std::thread::scope(|scope| {
        let helper = scope.spawn(move || {
            let pc = build().only_machine_wide();
            serve(
                theirs.as_ref(),
                &pc,
                &rules(),
                &FakeLeftovers::default(),
                true,
            );
            pc.started.take()
        });
        assert!(is_ready(ours.as_ref(), SOON), "the helper says hello");
        *pc.helper.borrow_mut() = Ok(ours);
        let done = work();
        // The last one to hold the app's end lets go of it.
        *pc.helper.borrow_mut() = Err(StartFailure::NeedsAdministrator);
        (done, helper.join().expect("the helper"))
    })
}

fn machine_key(name: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: name.to_owned(),
    }
}

fn machine_app(name: &str) -> App {
    let name_known = KnownOrUnknown::known(name.to_owned());
    App::from_registry_key(machine_key(name), name_known)
}

/// A PC with the machine-wide app `acme`, removed as `act` says.
fn acme_pc(act: Act) -> Pc {
    let pc = Pc::with(&[]);
    pc.set("acme", ACME);
    pc.acts.borrow_mut().insert("program files", Ok(act));
    pc
}

fn review(pc: &Pc, app: &App) -> Approved {
    Approved::review(app, Style::Quiet, false, pc).expect("approved")
}

fn request(program: &str) -> RunRequest {
    RunRequest {
        target: MachineTarget::Entry {
            view: RegistryView::View64,
            subkey: "acme".to_owned(),
        },
        style: Style::Quiet,
        unlocked: false,
        something_ran: false,
        program: program.to_owned(),
        arguments: String::new(),
    }
}

/// Sends `messages` to a helper on `acme_pc(act)`, and returns
/// every answer until it closes, and what it started.
fn send_raw(messages: &[String], act: Act) -> (Vec<FromHelper>, Vec<String>) {
    let (ours, theirs) = line();
    std::thread::scope(|scope| {
        let helper = scope.spawn(move || {
            let pc = acme_pc(act).only_machine_wide();
            serve(
                theirs.as_ref(),
                &pc,
                &rules(),
                &FakeLeftovers::default(),
                true,
            );
            pc.started.take()
        });
        assert!(is_ready(ours.as_ref(), SOON));
        for message in messages {
            // It may have closed already, which is an answer too.
            let _ = ours.send(message);
        }
        let mut answers = Vec::new();
        while let Received::Message(text) = ours.receive(Some(SECOND)) {
            answers.push(FromHelper::from_text(&text).expect("a known answer"));
        }
        drop(ours);
        (answers, helper.join().expect("the helper"))
    })
}

fn done(outcome: Outcome, something_ran: bool) -> FromHelper {
    FromHelper::Done {
        something_ran,
        outcome,
    }
}

#[test]
fn a_machine_wide_app_is_removed_by_the_helper_and_not_by_the_app() {
    let pc = acme_pc(act(0, &[]));
    let approved = [review(&pc, &machine_app("acme"))];
    assert!(approved[0].needs_administrator());
    let build = || acme_pc(act(0, &["acme"]));
    let ((outcomes, end, _), started) = helped(&pc, build, || pc.run_approved(&approved));
    assert_eq!((outcomes, end), (vec![REMOVED], QueueEnd::Done));
    assert_eq!(started, [ACME]);
    assert!(pc.started.borrow().is_empty());
}

#[test]
fn apps_of_the_user_and_steam_games_never_reach_the_helper() {
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    assert!(!review(&pc, &app("a")).needs_administrator());
    pc.set("game", r#""C:\steam\steam.exe" steam://uninstall/440"#);
    assert!(!review(&pc, &machine_app("game")).needs_administrator());
    pc.set("b", r"C:\b\un.exe");
    assert!(review(&pc, &machine_app("b")).needs_administrator());
}

#[test]
fn a_long_or_odd_command_round_trips_through_the_helper_message() {
    // A 10,000-character argument line with tabs, backslashes
    // and a right-to-left word survives `to_text`/`from_text`
    // exactly, so the helper compares what the user reviewed
    // and starts nothing on a mismatch of even one character.
    let odd = format!("{} تطبيق", "x".repeat(9_990));
    let mut run = request(ACME);
    run.arguments = format!("--flag={odd}\t--back\\slash");
    let text = ToHelper::Run(run.clone()).to_text();
    assert_eq!(ToHelper::from_text(&text), Some(ToHelper::Run(run.clone())));
    // One character different is not the same message.
    let changed = text.replacen("xxx", "yyy", 1);
    assert_ne!(
        ToHelper::from_text(&changed),
        Some(ToHelper::Run(run.clone()))
    );
    // A key name over 255 characters is not a key at all.
    let mut long_key = request(ACME);
    long_key.target = MachineTarget::Entry {
        view: RegistryView::View64,
        subkey: "a".repeat(256),
    };
    assert_eq!(
        ToHelper::from_text(&ToHelper::Run(long_key).to_text()),
        None
    );
}

#[test]
fn the_helper_runs_its_own_command_or_none() {
    let asked =
        |request: RunRequest| send_raw(&[ToHelper::Run(request).to_text()], act(0, &["acme"]));
    let (answers, started) = asked(request(ACME));
    assert_eq!(answers, [done(REMOVED, true)]);
    assert_eq!(started, [ACME]);
    let mut other_arguments = request(ACME);
    other_arguments.arguments = "/also=C:\\".to_owned();
    for changed in [
        request(r"C:\Users\Sam\evil.exe"),
        request(""),
        other_arguments,
    ] {
        let (answers, started) = asked(changed);
        assert_eq!(answers, [done(Outcome::ChangedSinceReview, false)]);
        assert!(started.is_empty());
    }
    // An entry that is not there.
    let mut nobody = request(ACME);
    nobody.target = MachineTarget::Entry {
        view: RegistryView::View64,
        subkey: "nobody".to_owned(),
    };
    let (answers, started) = asked(nobody);
    assert_eq!(answers, [done(Outcome::NoLongerRegistered, false)]);
    assert!(started.is_empty());
}

#[test]
fn anything_but_a_known_request_ends_the_helper() {
    let good = ToHelper::Run(request(ACME)).to_text();
    for bad in [
        "",
        "hello",
        "run",
        "run\tC:\\\\Windows\\\\System32\\\\cmd.exe\t/c",
        "uninstall\tacme",
        "done\t0\tremoved",
        &good.replace("entry64", "user64"),
        &good.replace("entry64", "HKEY_CURRENT_USER"),
        &good.replace("\tacme\t", "\t\t"),
        &good.replace("\tacme\t", "\tacme\\\\..\\\\other\t"),
        &good.replace("\tacme\t", "\tacme\0\t"),
        &good.replace("\tquiet\t", "\tloud\t"),
        &format!("{good}\tmore"),
        &format!("{good}\\"),
        &format!("{good}\\x"),
    ] {
        assert_eq!(ToHelper::from_text(bad), None, "{bad:?}");
        // What comes after it is not done either.
        let (answers, started) = send_raw(&[bad.to_owned(), good.clone()], act(0, &["acme"]));
        assert!(answers.is_empty() && started.is_empty(), "{bad:?}");
    }
}

#[test]
fn every_message_arrives_as_it_was_sent() {
    let odd = "a\tb\\c\\\\t\n\"\u{65e5}";
    let mut run = request(odd);
    run.arguments = odd.to_owned();
    run.unlocked = true;
    run.something_ran = true;
    let mut feature = request("x");
    feature.target = MachineTarget::Feature("Acme-1".to_owned());
    feature.style = Style::OwnWindow;
    let mut narrow = request("x");
    narrow.target = MachineTarget::Entry {
        view: RegistryView::View32,
        subkey: "a\tb".to_owned(),
    };
    for message in [
        ToHelper::Run(run),
        ToHelper::Run(feature),
        ToHelper::Run(narrow),
        ToHelper::Ask(Request::KeepWaiting),
        ToHelper::Ask(Request::Skip),
        ToHelper::Ask(Request::End),
        ToHelper::Stop,
    ] {
        assert_eq!(ToHelper::from_text(&message.to_text()), Some(message));
    }
    for message in [
        FromHelper::Ready {
            version: VERSION.to_owned(),
        },
        FromHelper::WaitingForInstaller,
        FromHelper::LooksStuck(true),
        FromHelper::LooksStuck(false),
        FromHelper::CouldNotEnd,
    ] {
        assert_eq!(FromHelper::from_text(&message.to_text()), Some(message));
    }
    for outcome in every_outcome(odd) {
        for ran in [false, true] {
            let message = done(outcome.clone(), ran);
            assert_eq!(FromHelper::from_text(&message.to_text()), Some(message));
        }
    }
    for bad in [
        "done",
        "done\t2\tremoved",
        "done\t0\tfailed\tx",
        "done\t0\t?",
    ] {
        assert_eq!(FromHelper::from_text(bad), None, "{bad}");
    }
}

/// One of each. A new one that is missing here does not compile.
fn every_outcome(text: &str) -> Vec<Outcome> {
    let text = || text.to_owned();
    let all = vec![
        REMOVED,
        Outcome::Removed {
            restart_needed: true,
        },
        Outcome::RemovedWithAnother,
        Outcome::NoLongerRegistered,
        Outcome::ChangedSinceReview,
        Outcome::Unreadable { reason: text() },
        Outcome::CannotStart(NoLaunch::NoCommand),
        Outcome::CannotStart(NoLaunch::ProgramMissing { command: text() }),
        Outcome::CannotStart(NoLaunch::Refused {
            command: text(),
            reason: text().into(),
        }),
        Outcome::StartFailed {
            reason: text(),
            code: None,
        },
        Outcome::StartFailed {
            reason: text(),
            code: Some(5),
        },
        Outcome::NeedsAdministrator,
        Outcome::NotInstalledInProgramFiles,
        Outcome::NeedsOwnPrompt,
        Outcome::PromptDeclined,
        Outcome::HelperLost,
        Outcome::RestartToFinish,
        Outcome::Cancelled,
        Outcome::AnotherInstallRunning,
        Outcome::Failed { code: u32::MAX },
        Outcome::StillInstalled,
        Outcome::SteamDidNotFinish,
        Outcome::Skipped,
        Outcome::Ended,
        Outcome::TookTooLong,
        Outcome::NotStarted,
    ];
    for outcome in &all {
        match outcome {
            Outcome::Removed { .. }
            | Outcome::RemovedWithAnother
            | Outcome::NoLongerRegistered
            | Outcome::ChangedSinceReview
            | Outcome::Unreadable { .. }
            | Outcome::CannotStart(_)
            | Outcome::StartFailed { .. }
            | Outcome::NeedsAdministrator
            | Outcome::NotInstalledInProgramFiles
            | Outcome::NeedsOwnPrompt
            | Outcome::PromptDeclined
            | Outcome::HelperLost
            | Outcome::RestartToFinish
            | Outcome::Cancelled
            | Outcome::AnotherInstallRunning
            | Outcome::Failed { .. }
            | Outcome::StillInstalled
            | Outcome::SteamDidNotFinish
            | Outcome::Skipped
            | Outcome::Ended
            | Outcome::TookTooLong
            | Outcome::NotStarted => {}
        }
    }
    all
}

#[test]
fn only_programs_that_administrators_guard_get_the_helpers_rights() {
    let runs = |program: &str, arguments: &str, installer| {
        may_run_elevated(
            &Launch {
                program: program.to_owned(),
                arguments: arguments.to_owned(),
                installer,
                how: How::Quietly,
            },
            &rules(),
        )
        .is_some()
    };
    use Installer::{Feature, Inno, Msi, Nsis, Other, Steam, Store};
    let msi = "/x {12345678-9ABC-DEF0-1234-56789ABCDEF0} /passive";
    let msiexec = r"C:\Windows\System32\msiexec.exe";
    for (program, arguments, installer) in [
        (ACME, "", Other),
        (r"c:\program files (x86)\Acme\un.exe", "/S", Nsis),
        (r"C:\PROGRA~1\Acme\unins000.exe", "", Inno),
        (r"C:\ProgramData\Package Cache\{1}\setup.exe", "", Other),
        (msiexec, msi, Msi),
        (r"C:\Windows\System32\Dism.exe", "/online", Feature),
    ] {
        assert!(runs(program, arguments, installer), "{program}");
    }
    for (program, arguments, installer) in [
        (r"D:\Apps\Acme\un.exe", "", Other),
        (r"C:\Acme\un.exe", "", Nsis),
        (r"C:\Users\Sam\AppData\Local\Acme\un.exe", "", Inno),
        (r"C:\ProgramData\Acme\un.exe", "", Other),
        (r"C:\Program Files Extra\un.exe", "", Other),
        // A link out of Program Files, and a file that is gone.
        (r"C:\Program Files\link\un.exe", "", Other),
        (r"C:\Program Files\gone\un.exe", "", Other),
        // Programs of Windows that run what they are told to.
        (r"C:\Windows\System32\rundll32.exe", r"D:\a.dll,X", Other),
        (r"C:\Windows\System32\cmd.exe", "/c a", Other),
        (r"C:\Windows\Temp\un.exe", "", Other),
        (msiexec, r"/x D:\a.msi", Msi),
        (r"D:\msiexec.exe", msi, Msi),
        (r"D:\Dism.exe", "/online", Feature),
        (r"C:\Program Files\Steam\steam.exe", "", Steam),
        (ACME, "", Store),
    ] {
        assert!(!runs(program, arguments, installer), "{program}");
    }
}

/// The app `b`, machine-wide, in a folder anyone can change.
fn loose_pc(act: Act) -> Pc {
    let pc = Pc::with(&[]);
    pc.set("b", r"C:\b\un.exe");
    pc.acts.borrow_mut().insert("prompted", Ok(act));
    pc
}

#[test]
fn a_program_anyone_can_change_gets_windows_own_prompt() {
    let run = |answer: Result<(), StartFailure>, act: Act| {
        let pc = loose_pc(act);
        *pc.prompt.borrow_mut() = answer;
        let approved = [review(&pc, &machine_app("b"))];
        let build = || loose_pc(still(SECOND));
        let (outcome, by_helper) = helped(&pc, build, || pc.run_approved(&approved).0.remove(0));
        assert!(by_helper.is_empty(), "the helper left it alone");
        (outcome, pc.started.take())
    };
    let (outcome, started) = run(Ok(()), act(0, &["b"]));
    assert_eq!(outcome, REMOVED);
    assert_eq!(started, ["a prompt", r"C:\b\un.exe"]);
    let (outcome, started) = run(Err(StartFailure::PromptDeclined), act(0, &["b"]));
    assert_eq!(outcome, Outcome::PromptDeclined);
    assert_eq!(started, ["a prompt"]);
}

#[test]
fn a_program_whose_children_cannot_be_seen_gets_more_time() {
    let run = |sees_children, goes_after| {
        let mut slow = act(0, &["b"]);
        slow.sees_children = sees_children;
        slow.removes[0].1 = goes_after;
        let pc = loose_pc(slow);
        *pc.prompt.borrow_mut() = Ok(());
        let approved = [review(&pc, &machine_app("b"))];
        let build = || loose_pc(still(SECOND));
        helped(&pc, build, || pc.run_approved(&approved).0.remove(0)).0
    };
    assert_eq!(run(false, 30 * SECOND), REMOVED);
    assert_eq!(run(true, 30 * SECOND), Outcome::StillInstalled);
    assert_eq!(run(false, 2 * MINUTE), Outcome::StillInstalled);
}

#[test]
fn a_users_own_app_that_wants_rights_gets_windows_own_prompt() {
    let pc = Pc::with(&[("a", act(0, &["a"]))]);
    pc.acts
        .borrow_mut()
        .insert("a", Err(StartFailure::NeedsAdministrator));
    pc.acts.borrow_mut().insert("prompted", Ok(act(0, &["a"])));
    *pc.prompt.borrow_mut() = Ok(());
    assert_eq!(pc.one("a"), REMOVED);
    assert_eq!(
        *pc.started.borrow(),
        [r"C:\a\un.exe", "a prompt", r"C:\a\un.exe"],
        "the first one never ran: Windows refused to start it"
    );
}

#[test]
fn without_the_helper_the_other_apps_still_go() {
    let pc = acme_pc(act(0, &["acme"]));
    pc.set("a", r"C:\a\un.exe");
    pc.acts.borrow_mut().insert("a", Ok(act(0, &["a"])));
    let approved = [review(&pc, &machine_app("acme")), pc.approve("a")];
    // The user said no to the one prompt of this run.
    let (outcomes, end, _) = pc.run_approved(&approved);
    assert_eq!(outcomes, [Outcome::PromptDeclined, REMOVED]);
    assert_eq!(end, QueueEnd::Done);
    assert_eq!(*pc.started.borrow(), [r"C:\a\un.exe"]);
}

/// Runs `acme` by the helper, and clicks while it runs.
fn click_while_it_runs(
    act: Act,
    click: impl FnOnce(&crate::uninstall::queue::Controls) + Send,
) -> (Outcome, Vec<(usize, Event)>) {
    let pc = acme_pc(still(SECOND));
    let approved = [review(&pc, &machine_app("acme"))];
    let build = || {
        let pc = acme_pc(act);
        pc.real_wait.set(Duration::from_millis(5));
        pc
    };
    let controls = &pc.controls;
    let ((mut outcomes, _, events), _) = helped(&pc, build, || {
        std::thread::scope(|scope| {
            scope.spawn(move || {
                // Half a minute of its time takes under a second here.
                std::thread::sleep(Duration::from_millis(2500));
                click(controls);
            });
            pc.run_approved(&approved)
        })
    });
    (outcomes.remove(0), events)
}

#[test]
fn clicks_reach_an_app_that_the_helper_removes() {
    let mut endless = still(NEVER);
    endless.removes.clear();
    let (outcome, _) = click_while_it_runs(endless.clone(), |c| c.ask(Request::End));
    assert_eq!(outcome, Outcome::Ended);
    let (outcome, events) = click_while_it_runs(endless, |c| c.ask(Request::Skip));
    assert_eq!(outcome, Outcome::Skipped);
    assert_eq!(stuck_notices(&events), [true], "news comes back too");
}

#[test]
fn stop_lets_the_helper_finish_the_app_it_is_at() {
    let pc = acme_pc(still(SECOND));
    pc.set("acme2", ACME);
    let approved = [
        review(&pc, &machine_app("acme")),
        review(&pc, &machine_app("acme2")),
    ];
    let build = || {
        // About two seconds of real time.
        let mut slow = act(0, &["acme"]);
        slow.ends = 100 * SECOND;
        slow.removes[0].1 = 100 * SECOND;
        let pc = acme_pc(slow);
        pc.real_wait.set(Duration::from_millis(5));
        pc
    };
    let controls = &pc.controls;
    let ((outcomes, end, _), started) = helped(&pc, build, || {
        std::thread::scope(|scope| {
            scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(400));
                controls.stop();
            });
            pc.run_approved(&approved)
        })
    });
    assert_eq!(outcomes, [REMOVED, Outcome::NotStarted]);
    assert_eq!((end, started.len()), (QueueEnd::Stopped, 1));
}

#[test]
fn when_the_app_goes_away_the_helper_lets_go_and_starts_nothing_more() {
    let (ours, theirs) = line();
    let started = Instant::now();
    let (running, ended) = std::thread::scope(|scope| {
        let helper = scope.spawn(move || {
            let pc = acme_pc(still(NEVER));
            pc.real_wait.set(Duration::from_millis(5));
            serve(
                theirs.as_ref(),
                &pc,
                &rules(),
                &FakeLeftovers::default(),
                true,
            );
            (pc.started.take().len(), pc.ended.get())
        });
        assert!(is_ready(ours.as_ref(), SOON));
        let run = ToHelper::Run(request(ACME)).to_text();
        // The second one waits its turn, which never comes.
        ours.send(&run).expect("send");
        ours.send(&run).expect("send");
        std::thread::sleep(Duration::from_millis(300));
        drop(ours);
        helper.join().expect("the helper")
    });
    assert_eq!(running, 1);
    assert!(!ended, "a running uninstaller is left alone");
    assert!(started.elapsed() < SOON, "it did not wait for it");
}

#[test]
fn a_lost_helper_stops_the_run() {
    for answer in [None, Some("nonsense"), Some("ready\t0")] {
        let (ours, theirs) = line();
        let pc = acme_pc(still(SECOND));
        pc.set("a", r"C:\a\un.exe");
        pc.acts.borrow_mut().insert("a", Ok(act(0, &["a"])));
        let approved = [review(&pc, &machine_app("acme")), pc.approve("a")];
        *pc.helper.borrow_mut() = Ok(ours);
        let (outcomes, end, _) = std::thread::scope(|scope| {
            scope.spawn(move || {
                let asked = theirs.receive(Some(SOON));
                assert!(matches!(asked, Received::Message(_)));
                if let Some(answer) = answer {
                    theirs.send(answer).expect("send");
                    std::thread::sleep(Duration::from_millis(300));
                }
            });
            pc.run_approved(&approved)
        });
        // Its uninstaller may still be at work.
        assert!(outcomes[0].may_still_run());
        assert_eq!(outcomes, [Outcome::HelperLost, Outcome::NotStarted]);
        assert_eq!(end, QueueEnd::HelperLost);
    }
}

#[test]
fn another_version_is_not_our_helper() {
    for hello in ["ready\t0.0.0", "waiting", ""] {
        let (ours, theirs) = line();
        theirs.send(hello).expect("send");
        assert!(!is_ready(ours.as_ref(), SOON), "{hello}");
    }
    let (ours, theirs) = line();
    drop(theirs);
    assert!(!is_ready(ours.as_ref(), SOON));
}

#[test]
fn a_locked_app_is_refused_by_the_helper_too() {
    let (ours, theirs) = line();
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let pc = acme_pc(act(0, &["acme"]));
            let mut locked = entry(ACME);
            locked.protected = true;
            let locked = EntryRead::Present(locked);
            pc.entries.borrow_mut().insert("acme".to_owned(), locked);
            serve(
                theirs.as_ref(),
                &pc,
                &rules(),
                &FakeLeftovers::default(),
                true,
            );
            assert!(pc.started.borrow().is_empty());
        });
        assert!(is_ready(ours.as_ref(), SOON));
        ours.send(&ToHelper::Run(request(ACME)).to_text())
            .expect("send");
        let answer = ours.receive(Some(SOON));
        let refused = done(Outcome::ChangedSinceReview, false).to_text();
        assert_eq!(answer, Received::Message(refused));
        drop(ours);
    });
}

#[test]
fn it_all_works_over_a_real_pipe() {
    let server = platform::PipeServer::new().expect("make the pipe");
    let (name, own) = (server.name().to_owned(), std::process::id());
    let pc = acme_pc(still(SECOND));
    let approved = [review(&pc, &machine_app("acme"))];
    std::thread::scope(|scope| {
        scope.spawn(move || {
            let (pipe, _) = platform::Pipe::connect(&name, own).expect("connect");
            serve(
                &pipe,
                &acme_pc(act(0, &["acme"])),
                &rules(),
                &FakeLeftovers::default(),
                true,
            );
        });
        let pipe = server.accept(own, SOON).expect("accept");
        assert!(is_ready(&pipe, SOON));
        *pc.helper.borrow_mut() = Ok(Arc::new(pipe));
        assert_eq!(pc.run_approved(&approved).0, [REMOVED]);
        *pc.helper.borrow_mut() = Err(StartFailure::NeedsAdministrator);
    });
}

#[test]
fn a_fault_in_the_helper_is_an_answer_too() {
    // The pretend PC has no act for this program, and panics.
    let broken = || {
        let pc = Pc::with(&[]);
        pc.set("acme", ACME);
        pc
    };
    let pc = acme_pc(still(SECOND));
    let approved = [review(&pc, &machine_app("acme"))];
    let (outcomes, end, _) = helped(&pc, broken, || pc.run_approved(&approved)).0;
    assert_eq!(outcomes, [Outcome::HelperLost]);
    assert_eq!(end, QueueEnd::HelperLost);
}

// ---- Leftovers through the helper (step 5q) ----

fn leftover_key() -> platform::UninstallKey {
    platform::UninstallKey {
        hive: platform::RegistryHive::LocalMachine,
        view: platform::RegistryView::View64,
        subkey: "acme".to_owned(),
    }
}

fn folder_request(path: &str) -> LeftoverFolderRequest {
    LeftoverFolderRequest {
        path: path.to_owned(),
        uninstall_key: leftover_key(),
    }
}

fn registry_request(item: LeftoverRegistryItem) -> LeftoverRegistryRequest {
    LeftoverRegistryRequest {
        address: platform::RegistryKeyAddress {
            hive: platform::RegistryHive::LocalMachine,
            view: platform::RegistryView::View64,
            subpath: r"SOFTWARE\Acme".to_owned(),
        },
        item,
        uninstall_key: leftover_key(),
    }
}

fn leftover_done(outcome: LeftoverOutcome) -> FromHelper {
    FromHelper::LeftoverDone(outcome)
}

/// Sends `messages` to a helper over a pretend line, with
/// `door` as its leftover door, and returns every answer
/// until the helper closes.
fn send_leftovers(
    messages: &[String],
    door: Arc<FakeLeftovers>,
    same_user: bool,
) -> Vec<FromHelper> {
    let (ours, theirs) = line();
    std::thread::scope(|scope| {
        let helper = scope.spawn(move || {
            let pc = acme_pc(act(0, &[])).only_machine_wide();
            serve(theirs.as_ref(), &pc, &rules(), &*door, same_user);
        });
        assert!(is_ready(ours.as_ref(), SOON));
        for message in messages {
            // It may have closed already, which is an answer too.
            let _ = ours.send(message);
        }
        let mut answers = Vec::new();
        while let Received::Message(text) = ours.receive(Some(SECOND)) {
            answers.push(FromHelper::from_text(&text).expect("a known answer"));
        }
        drop(ours);
        helper.join().expect("the helper");
        answers
    })
}

#[test]
fn leftover_requests_go_to_the_door_and_are_answered() {
    let door = Arc::new(FakeLeftovers::default());
    let answers = send_leftovers(
        &[
            ToHelper::RecycleLeftover(folder_request(r"C:\Program Files\Acme")).to_text(),
            ToHelper::RemoveLeftoverRegistry(registry_request(LeftoverRegistryItem::Key)).to_text(),
            ToHelper::RemoveLeftoverRegistry(registry_request(LeftoverRegistryItem::Value(Some(
                "Setting".to_owned(),
            ))))
            .to_text(),
            ToHelper::RemoveLeftoverRegistry(registry_request(LeftoverRegistryItem::Value(None)))
                .to_text(),
        ],
        Arc::clone(&door),
        true,
    );
    assert_eq!(
        answers,
        [
            leftover_done(LeftoverOutcome::Recycled),
            leftover_done(LeftoverOutcome::RegistryRemoved),
            leftover_done(LeftoverOutcome::RegistryRemoved),
            leftover_done(LeftoverOutcome::RegistryRemoved),
        ]
    );
    assert_eq!(
        door.calls(),
        [
            r"folder:C:\Program Files\Acme",
            r"registry:HKEY_LOCAL_MACHINE\SOFTWARE\Acme",
            r"registry:HKEY_LOCAL_MACHINE\SOFTWARE\Acme",
            r"registry:HKEY_LOCAL_MACHINE\SOFTWARE\Acme",
        ]
    );
}

#[test]
fn a_folder_another_app_uses_is_kept_not_recycled() {
    let door = Arc::new(FakeLeftovers::refusing_folder(
        r"owned by another app (HKEY_LOCAL_MACHINE\...\Uninstall\other): C:\Program Files\Acme",
    ));
    let answers = send_leftovers(
        &[ToHelper::RecycleLeftover(folder_request(r"C:\Program Files\Acme")).to_text()],
        Arc::clone(&door),
        true,
    );
    assert_eq!(
        answers,
        [leftover_done(LeftoverOutcome::Kept {
            reason: r"owned by another app (HKEY_LOCAL_MACHINE\...\Uninstall\other): C:\Program Files\Acme"
                .to_owned(),
        })]
    );
    // The door was asked, and its refusal was passed on as
    // is: the helper did not claim the folder was recycled.
    assert_eq!(door.calls(), [r"folder:C:\Program Files\Acme"]);
}

#[test]
fn a_different_user_gets_no_leftover_request_through() {
    let door = Arc::new(FakeLeftovers::default());
    let answers = send_leftovers(
        &[
            ToHelper::RecycleLeftover(folder_request(r"C:\Program Files\Acme")).to_text(),
            ToHelper::RemoveLeftoverRegistry(registry_request(LeftoverRegistryItem::Key)).to_text(),
        ],
        Arc::clone(&door),
        false,
    );
    assert_eq!(answers.len(), 2);
    for answer in &answers {
        let FromHelper::LeftoverDone(LeftoverOutcome::Kept { reason }) = answer else {
            panic!("expected a kept leftover, got {answer:?}");
        };
        assert!(reason.contains("different user"), "{reason}");
    }
    // The checks would read the wrong user's apps, so the
    // door was never called at all.
    assert!(door.calls().is_empty());
}

#[test]
fn leftover_messages_round_trip_and_wrong_messages_are_refused() {
    let odd_path = r"C:\Program Files\Acme Tools\Back\slash";
    let mut folder = folder_request(odd_path);
    folder.uninstall_key.hive = platform::RegistryHive::CurrentUser;
    folder.uninstall_key.view = platform::RegistryView::View32;
    let mut registry = registry_request(LeftoverRegistryItem::Value(None));
    registry.uninstall_key.view = platform::RegistryView::View32;
    for message in [
        ToHelper::RecycleLeftover(folder.clone()),
        ToHelper::RemoveLeftoverRegistry(registry),
        ToHelper::RemoveLeftoverRegistry(registry_request(LeftoverRegistryItem::Key)),
    ] {
        assert_eq!(ToHelper::from_text(&message.to_text()), Some(message));
    }
    for outcome in [
        LeftoverOutcome::Recycled,
        LeftoverOutcome::RegistryRemoved,
        LeftoverOutcome::Kept {
            reason: "a\tb\\c".to_owned(),
        },
    ] {
        let message = leftover_done(outcome.clone());
        assert_eq!(FromHelper::from_text(&message.to_text()), Some(message));
    }
    let good = ToHelper::RecycleLeftover(folder_request(r"C:\Program Files\Acme")).to_text();
    let registry_good =
        ToHelper::RemoveLeftoverRegistry(registry_request(LeftoverRegistryItem::Key)).to_text();
    for bad in [
        "leftover-file\tC:\\\\Acme\tmachine\t64\tacme",
        &format!("{good}\tmore"),
        &format!("{registry_good}\tmore"),
        &good.replace("machine", "current-user"),
        &good.replace("machine", "user64"),
        &good.replace("\t64\t", "\t16\t"),
        &good.replace(r"C:\\Program Files\\Acme", r"Acme"),
        &good.replace(r"C:\\Program Files\\Acme", r"\\server\Acme"),
        &good.replace("\tacme", "\ta\\b"),
        "leftover-registry\tuser\t64\tSOFTWARE\\Acme\tkey\tmachine\t64\tacme",
        "leftover-registry\tmachine\t64\tSOFTWARE\\..\\Acme\tkey\tmachine\t64\tacme",
        "leftover-registry\tmachine\t64\t\tkey\tmachine\t64\tacme",
        "leftover-registry\tmachine\t64\tSOFTWARE\\Acme\tkey\tvalue\tmachine\t64\tacme",
        "leftover-registry\tmachine\t64\tSOFTWARE\\Acme\tvalue",
        "leftover-done\tremoved",
        "leftover-done\tkept",
    ] {
        assert_eq!(ToHelper::from_text(bad), None, "{bad:?}");
        // What comes after a wrong message is not done either.
        let door = Arc::new(FakeLeftovers::default());
        let answers = send_leftovers(&[bad.to_owned(), good.clone()], Arc::clone(&door), true);
        assert!(answers.is_empty() && door.calls().is_empty(), "{bad:?}");
    }
}

/// A line that answers one leftover request with a canned
/// reply and records what was sent.
struct ScriptedLine {
    sent: Mutex<Vec<String>>,
    reply: Mutex<Option<FromHelper>>,
}

impl ScriptedLine {
    fn answering(outcome: LeftoverOutcome) -> Self {
        Self {
            sent: Mutex::new(Vec::new()),
            reply: Mutex::new(Some(leftover_done(outcome))),
        }
    }
}

impl Line for ScriptedLine {
    fn send(&self, message: &str) -> Result<(), String> {
        self.sent.lock().expect("sent").push(message.to_owned());
        Ok(())
    }

    fn receive(&self, _limit: Option<Duration>) -> Received {
        match self.reply.lock().expect("reply").take() {
            Some(answer) => Received::Message(answer.to_text()),
            None => Received::Closed,
        }
    }
}

#[test]
fn ask_leftover_folder_sends_the_request_and_returns_the_outcome() {
    let line = ScriptedLine::answering(LeftoverOutcome::Recycled);
    let outcome = ask_leftover_folder(&line, &folder_request(r"C:\Program Files\Acme"));
    assert_eq!(outcome, LeftoverOutcome::Recycled);
    assert_eq!(
        line.sent.lock().expect("sent").as_slice(),
        &[ToHelper::RecycleLeftover(folder_request(r"C:\Program Files\Acme")).to_text()]
    );
}

#[test]
fn ask_leftover_registry_returns_a_kept_reason() {
    let line = ScriptedLine::answering(LeftoverOutcome::Kept {
        reason: "the administrator is a different user".to_owned(),
    });
    let outcome =
        ask_leftover_registry(&line, &registry_request(LeftoverRegistryItem::Value(None)));
    assert_eq!(
        outcome,
        LeftoverOutcome::Kept {
            reason: "the administrator is a different user".to_owned()
        }
    );
}

#[test]
fn ask_leftover_keeps_the_item_when_the_channel_closes() {
    let line = ScriptedLine::answering(LeftoverOutcome::Recycled);
    let _ = line.receive(None);
    let outcome = ask_leftover_folder(&line, &folder_request(r"C:\Program Files\Acme"));
    assert!(matches!(outcome, LeftoverOutcome::Kept { .. }));
}
