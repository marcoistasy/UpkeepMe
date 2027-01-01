//! The runner with real processes and an invented registry: a
//! file in a temporary folder stands for the app's entry. Every
//! program started is this test program itself, playing one of
//! the harmless parts below.

use std::path::{Path, PathBuf};
use std::time::Duration;

use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};

use crate::uninstall::command::{Files, Launch, Style};
use crate::uninstall::helper::{Line, ask};
use crate::uninstall::message::{MachineTarget, RunRequest};
use crate::uninstall::one_app::{
    Approved, EntryRead, Family, FeatureRead, Outside, PackageRead, StartFailure,
};
use crate::uninstall::queue::{Controls, Event, QueueEnd, Request, run};
use crate::uninstall::real::{HELPER_PROGRAM, ThisPc};
use crate::uninstall::result::Outcome;
use crate::uninstall_command_tests::entry;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let id = std::process::id();
        let path = std::env::temp_dir().join(format!("upkeepme-run-{name}-{id}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("make the test folder");
        std::fs::write(path.join("entry"), "installed").expect("write the entry");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// This PC, but for the registry.
struct Mixed<'a> {
    pc: ThisPc,
    folder: &'a Path,
    command: String,
}

impl Outside for Mixed<'_> {
    fn read_entry(&self, _: &RegistryKeyRef) -> EntryRead {
        if self.folder.join("entry").exists() {
            EntryRead::Present(entry(&self.command))
        } else {
            EntryRead::Gone
        }
    }
    fn read_package(&self, _: &str) -> PackageRead {
        unreachable!("no test here has a package")
    }
    fn read_feature(&self, _: &str) -> FeatureRead {
        unreachable!("no test here has a feature")
    }
    fn start_with_prompt(&self, _: &Launch) -> Result<Box<dyn Family>, StartFailure> {
        unreachable!("no test here needs a prompt")
    }
    fn helper(&self) -> Result<std::sync::Arc<dyn Line>, StartFailure> {
        unreachable!("no test here needs the helper")
    }
    fn remove_package(&self, _: &str) -> Result<Box<dyn Family>, StartFailure> {
        unreachable!("no test here removes a package")
    }
    fn files(&self) -> &dyn Files {
        self.pc.files()
    }
    fn installer_busy(&self) -> bool {
        false
    }
    fn start(&self, launch: &Launch) -> Result<Box<dyn Family>, StartFailure> {
        self.pc.start(launch)
    }
    fn now(&self) -> Duration {
        self.pc.now()
    }
    fn wait(&self, time: Duration) {
        self.pc.wait(time);
    }
}

fn run_part(folder: &Folder, part: &str, controls: &Controls) -> (Outcome, QueueEnd) {
    let program = std::env::current_exe().expect("own path");
    let outside = Mixed {
        pc: ThisPc::new(),
        folder: &folder.0,
        command: format!(
            "\"{}\" uninstall_process_tests::{part} --exact --ignored --nocapture --skip \"{}\"",
            program.display(),
            folder.0.display()
        ),
    };
    let app = App::from_registry_key(
        RegistryKeyRef {
            hive: RegistryHive::CurrentUser,
            view: RegistryView::View64,
            subkey: "Acme".to_owned(),
        },
        KnownOrUnknown::known("Acme".to_owned()),
    );
    let approved = Approved::review(&app, Style::Quiet, false, &outside).expect("approved");
    let mut outcome = None;
    let end = run(&[approved], &outside, controls, &mut |_, event| {
        if let Event::Finished(what) = event {
            outcome = Some(what);
        }
    });
    (outcome.expect("an outcome"), end)
}

/// The folder a part was given, after `--skip`. `None` when this
/// is not one of our own starts.
fn given_folder() -> Option<PathBuf> {
    let mut arguments = std::env::args().skip_while(|argument| argument != "--skip");
    let folder = PathBuf::from(arguments.nth(1)?);
    let name = folder.file_name()?.to_str()?;
    name.starts_with("upkeepme-run-").then_some(folder)
}

#[test]
#[ignore = "a part played for another test"]
fn part_removes_its_entry() {
    if let Some(folder) = given_folder() {
        std::fs::remove_file(folder.join("entry")).expect("remove the entry");
        std::process::exit(0);
    }
}

#[test]
#[ignore = "a part played for another test"]
fn part_leaves_the_work_to_a_child() {
    if let Some(folder) = given_folder() {
        std::process::Command::new(std::env::current_exe().expect("own path"))
            .args([
                "uninstall_process_tests::part_works_slowly",
                "--exact",
                "--ignored",
                "--skip",
            ])
            .arg(folder)
            .spawn()
            .expect("start a child");
        std::process::exit(0);
    }
}

#[test]
#[ignore = "a part played for another test"]
fn part_works_slowly() {
    if let Some(folder) = given_folder() {
        // Longer than the runner waits for an entry to go once
        // everything has ended.
        std::thread::sleep(Duration::from_secs(7));
        std::fs::remove_file(folder.join("entry")).expect("remove the entry");
    }
}

#[test]
#[ignore = "a part played for another test"]
fn part_fails() {
    if given_folder().is_some() {
        std::process::exit(5);
    }
}

#[test]
#[ignore = "a part played for another test"]
fn part_waits() {
    if given_folder().is_some() {
        std::thread::sleep(Duration::from_secs(60));
    }
}

#[test]
fn a_real_program_that_removes_its_entry_is_a_success() {
    let folder = Folder::new("removes");
    let done = run_part(&folder, "part_removes_its_entry", &Controls::default());
    let removed = Outcome::Removed {
        restart_needed: false,
    };
    assert_eq!(done, (removed, QueueEnd::Done));
}

#[test]
fn a_real_child_that_outlives_its_parent_is_waited_for() {
    let folder = Folder::new("child");
    let done = run_part(
        &folder,
        "part_leaves_the_work_to_a_child",
        &Controls::default(),
    );
    assert!(done.0.is_removed(), "{:?}", done.0);
}

#[test]
fn a_real_failure_is_reported_with_its_code() {
    let folder = Folder::new("fails");
    let done = run_part(&folder, "part_fails", &Controls::default());
    assert_eq!(done.0, Outcome::Failed { code: 5 });
}

#[test]
fn a_real_program_is_ended_only_when_asked() {
    let folder = Folder::new("ended");
    let controls = Controls::default();
    let done = std::thread::scope(|scope| {
        scope.spawn(|| {
            std::thread::sleep(Duration::from_secs(1));
            controls.ask(Request::End);
        });
        run_part(&folder, "part_waits", &controls)
    });
    assert_eq!(done.0, Outcome::Ended);
}

// ---- The real helper, by hand ----

/// Starts the real helper, so Windows asks for administrator
/// rights. It is asked about an app that does not exist, and
/// changes nothing. Run it by hand, after `cargo build`:
///
/// `cargo test -p apps by_hand_the_real_helper -- --ignored --nocapture`
#[test]
#[ignore = "Windows asks for administrator rights; run it by hand"]
fn by_hand_the_real_helper_answers() {
    let own = std::env::current_exe().expect("own path");
    let built = own
        .ancestors()
        .skip(1)
        .map(|folder| folder.join(HELPER_PROGRAM))
        .find(|program| program.is_file())
        .expect("run `cargo build` first");
    // The helper only talks to an `upkeepme.exe` beside it, so a
    // copy of this test program takes that name for a moment.
    let folder = Folder::new("helper");
    let app = folder.0.join("upkeepme.exe");
    std::fs::copy(&own, &app).expect("copy the test program");
    std::fs::copy(built, folder.0.join(HELPER_PROGRAM)).expect("copy the helper");
    let output = std::process::Command::new(&app)
        .args([
            "uninstall_process_tests::part_asks_the_real_helper",
            "--exact",
            "--ignored",
            "--nocapture",
        ])
        .output()
        .expect("start the copy");
    println!("{}", String::from_utf8_lossy(&output.stdout));
    println!("{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(output.status.code(), Some(42), "42 means it all worked");
    // The helper ends by itself once the app is gone. Until then
    // its file is in use and cannot be deleted.
    let helper = folder.0.join(HELPER_PROGRAM);
    let ended = (0..50).any(|_| {
        std::thread::sleep(Duration::from_millis(100));
        std::fs::remove_file(&helper).is_ok()
    });
    assert!(ended, "the helper did not end with the app");
}

#[test]
#[ignore = "a part played for another test"]
fn part_asks_the_real_helper() {
    let own = std::env::current_exe().expect("own path");
    if own.file_name().and_then(|name| name.to_str()) != Some("upkeepme.exe") {
        return;
    }
    let pc = ThisPc::new();
    let line = match pc.helper() {
        Ok(line) => line,
        Err(failure) => {
            println!("no helper: {failure:?}");
            std::process::exit(1);
        }
    };
    let request = RunRequest {
        target: MachineTarget::Entry {
            view: RegistryView::View64,
            subkey: "UpkeepMe test, no such app".to_owned(),
        },
        style: Style::Quiet,
        unlocked: false,
        something_ran: false,
        program: r"C:\No Such Folder\un.exe".to_owned(),
        arguments: String::new(),
    };
    let mut ran = false;
    let outcome = ask(
        &request,
        &mut ran,
        line.as_ref(),
        &Controls::default(),
        &mut |_| {},
    );
    println!("the real helper answered: {outcome:?}");
    let right = outcome == Outcome::NoLongerRegistered && !ran;
    std::process::exit(if right { 42 } else { 2 });
}
