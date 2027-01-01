//! The runner with real processes and an invented registry: a
//! file in a temporary folder stands for the app's entry. Every
//! program started is this test program itself, playing one of
//! the harmless parts below.

use std::path::{Path, PathBuf};
use std::time::Duration;

use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};

use crate::uninstall::command::{Files, Launch, Style};
use crate::uninstall::one_app::{
    Approved, EntryRead, Family, FeatureRead, Outside, PackageRead, StartFailure,
};
use crate::uninstall::queue::{Controls, Event, QueueEnd, Request, run};
use crate::uninstall::real::ThisPc;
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
