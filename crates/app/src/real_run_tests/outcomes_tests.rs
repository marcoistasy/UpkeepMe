use apps::uninstall::NoLaunch;
use apps::uninstall::command::Registered;
use apps::uninstall::one_app::{EntryRead, StartFailure};
use apps::uninstall::result::Outcome;
use upkeepme_core::app::RegistryHive;

use crate::RunRowState;
use crate::outcome_words::words as outcome_words_for;

use super::SECOND;
use super::fake_pc::act;
use super::pretend_pc::PcState;
use super::setup::{
    assert_row, one_app_setup, registry_app, run_items, start_run, start_setup, wait_finished,
};

// ---- Outcome words ----

#[test]
fn every_outcome_has_its_words() {
    let check = |outcome: Outcome, state: RunRowState, word: &str, detail: &str| {
        let words = outcome_words_for(&outcome);
        assert_eq!(
            (words.state, words.word.as_str(), words.detail.as_str()),
            (state, word, detail),
            "{outcome:?}"
        );
    };
    check(
        Outcome::Removed {
            restart_needed: false,
        },
        RunRowState::Done,
        "",
        "",
    );
    check(
        Outcome::Removed {
            restart_needed: true,
        },
        RunRowState::Done,
        "",
        "Restart Windows to finish",
    );
    check(
        Outcome::RemovedWithAnother,
        RunRowState::Done,
        "",
        "Removed together with another app",
    );
    check(
        Outcome::NoLongerRegistered,
        RunRowState::Skipped,
        "Not found",
        "It was already gone from Windows' list",
    );
    check(
        Outcome::ChangedSinceReview,
        RunRowState::Skipped,
        "",
        "It changed after you reviewed it. Scan and review it again",
    );
    check(
        Outcome::Unreadable {
            reason: "denied".to_owned(),
        },
        RunRowState::Failed,
        "",
        "Windows could not read its entry: denied.",
    );
    check(
        Outcome::CannotStart(NoLaunch::NoCommand),
        RunRowState::Failed,
        "",
        "This app has no uninstall command, so UpkeepMe can't remove it.",
    );
    check(
        Outcome::CannotStart(NoLaunch::ProgramMissing {
            command: r"C:\Missing\un.exe".to_owned(),
        }),
        RunRowState::Failed,
        "",
        "Its uninstall program is not there, so UpkeepMe can't remove it.",
    );
    check(
        Outcome::CannotStart(NoLaunch::Refused {
            command: r"\\server\un.exe".to_owned(),
            reason: "it is on the network".into(),
        }),
        RunRowState::Failed,
        "",
        "This uninstall command can't be started safely: it is on the network.",
    );
    check(
        Outcome::StartFailed {
            reason: "pretend".to_owned(),
            code: Some(42),
        },
        RunRowState::Failed,
        "",
        "Windows could not start it: pretend (error 42).",
    );
    check(
        Outcome::StartFailed {
            reason: "pretend".to_owned(),
            code: None,
        },
        RunRowState::Failed,
        "",
        "Windows could not start it: pretend.",
    );
    check(
        Outcome::NeedsAdministrator,
        RunRowState::Skipped,
        "",
        "It needs administrator rights",
    );
    check(
        Outcome::NeedsOwnPrompt,
        RunRowState::Skipped,
        "",
        "It needs administrator rights",
    );
    check(
        Outcome::NotInstalledInProgramFiles,
        RunRowState::Failed,
        "",
        "UpkeepMe must be installed in Program Files for this",
    );
    check(
        Outcome::PromptDeclined,
        RunRowState::Skipped,
        "",
        "You said no to the administrator prompt",
    );
    check(
        Outcome::HelperLost,
        RunRowState::Failed,
        "Unknown",
        "The administrator helper closed. Its uninstaller may still be running",
    );
    check(
        Outcome::RestartToFinish,
        RunRowState::Skipped,
        "Restart needed",
        "Restart Windows to finish removing it",
    );
    check(
        Outcome::Cancelled,
        RunRowState::Skipped,
        "Cancelled",
        "Its uninstaller was cancelled",
    );
    check(
        Outcome::AnotherInstallRunning,
        RunRowState::Skipped,
        "",
        "Another installation was still running",
    );
    check(
        Outcome::Failed { code: 5 },
        RunRowState::Failed,
        "",
        "Its uninstaller ended with error 5.",
    );
    check(
        Outcome::StillInstalled,
        RunRowState::Failed,
        "",
        "Its uninstaller ended, but the app is still installed",
    );
    check(
        Outcome::SteamDidNotFinish,
        RunRowState::Skipped,
        "Unknown",
        "Steam had not finished. It may still be removing it",
    );
    check(
        Outcome::Skipped,
        RunRowState::Skipped,
        "",
        "You went on. Its uninstaller may still be running",
    );
    check(
        Outcome::Ended,
        RunRowState::Failed,
        "Ended",
        "You ended its uninstaller. The app may be partly removed",
    );
    check(
        Outcome::TookTooLong,
        RunRowState::Failed,
        "Unknown",
        "Still running after half an hour. UpkeepMe left it running",
    );
    check(Outcome::NotStarted, RunRowState::Skipped, "Not started", "");
}

// ---- Runs ----

#[test]
fn a_ten_thousand_character_and_a_right_to_left_name_go_through_review_run_and_log() {
    let long = format!("{} A", "A".repeat(9_998));
    let long_app = registry_app("a", &long, RegistryHive::CurrentUser);
    assert_eq!(long_app.name.as_known().map(String::len), Some(10_000));
    let rtl_app = registry_app("b", "تطبيق", RegistryHive::CurrentUser);
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let setup = start_setup(
        vec![long_app.clone(), rtl_app.clone()],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &[&long, "تطبيق"]);
    wait_finished(&setup);
    assert_row(&setup.window, &long, RunRowState::Done, "", "");
    assert_row(&setup.window, "تطبيق", RunRowState::Done, "", "");
    let read = safety::read_log(std::path::Path::new(&setup.log_path)).expect("read the run log");
    assert_eq!(read.damaged_lines, 0, "no record was damaged");
    assert_eq!(read.records.len(), 4);
    assert_eq!(
        read.records[1].detail, long,
        "the long name is logged exactly, not cut off"
    );
    assert_eq!(
        read.records[3].detail, "تطبيق",
        "the right-to-left name is logged exactly"
    );
}

#[test]
fn a_removed_app_shows_done_with_the_restart_detail() {
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act(3010, &[("a", SECOND)]),
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Done,
        "",
        "Restart Windows to finish",
    );
    assert_eq!(
        *setup.pc.factory_calls.lock().unwrap(),
        1,
        "one Outside for the whole run"
    );
}

#[test]
fn one_outside_makes_the_whole_run_in_order() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta"]);
    wait_finished(&setup);
    assert_eq!(setup.pc.started(), [r"C:\a\un.exe", r"C:\b\un.exe"]);
    assert_eq!(*setup.pc.factory_calls.lock().unwrap(), 1);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
    assert_row(&setup.window, "Beta", RunRowState::Done, "", "");
}

#[test]
fn an_app_refused_in_review_is_not_in_the_run() {
    // Beta's entry is gone, so Review refuses it. The run must
    // start Alpha only: Beta is never started and gets no run row.
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_entry("gone", EntryRead::Gone)
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("gone", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta"]);
    wait_finished(&setup);
    assert_eq!(setup.pc.started(), [r"C:\a\un.exe"]);
    assert!(
        run_items(&setup.window)
            .iter()
            .all(|item| item.name != "Beta")
    );
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn the_run_thread_runs_its_factory_and_starts_on_a_worker_thread() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    let factory_threads = setup.pc.factory_threads.lock().unwrap().clone();
    assert_eq!(factory_threads.len(), 1, "one Outside for the whole run");
    assert_ne!(
        factory_threads[0],
        std::thread::current().id(),
        "the run's factory is made on the run thread, not the window's"
    );
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn an_app_removed_with_another_is_done() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND), ("b", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta"]);
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
    assert_row(
        &setup.window,
        "Beta",
        RunRowState::Done,
        "",
        "Removed together with another app",
    );
    assert_eq!(setup.pc.started().len(), 1, "the second was not started");
}

#[test]
fn no_longer_registered_is_skipped_as_not_found() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_second_read("a", EntryRead::Gone)
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "Not found",
        "It was already gone from Windows' list",
    );
    assert!(setup.pc.started().is_empty());
}

#[test]
fn changed_since_review_is_skipped() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_second_read(
            "a",
            EntryRead::Present(Registered {
                key_name: "a".to_owned(),
                name: Some("a".to_owned()),
                uninstall: Some(r"C:\b\un.exe".to_owned()),
                ..Registered::default()
            }),
        )
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "It changed after you reviewed it. Scan and review it again",
    );
    assert!(setup.pc.started().is_empty());
}

#[test]
fn unreadable_is_failed_with_the_reason() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_second_read("a", EntryRead::Unreadable("denied".to_owned()))
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "",
        "Windows could not read its entry: denied.",
    );
    assert!(setup.pc.started().is_empty());
}

#[test]
fn cannot_start_uses_the_review_words() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_second_read(
            "a",
            EntryRead::Present(Registered {
                key_name: "a".to_owned(),
                name: Some("a".to_owned()),
                uninstall: Some(r"C:\Missing\un.exe".to_owned()),
                ..Registered::default()
            }),
        )
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "",
        "Its uninstall program is not there, so UpkeepMe can't remove it.",
    );
}

#[test]
fn start_failed_carries_the_reason_and_code() {
    let mut act = act(0, &[("a", SECOND)]);
    act.start_failure = Some(StartFailure::Other {
        reason: "pretend".to_owned(),
        code: Some(42),
    });
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "",
        "Windows could not start it: pretend (error 42).",
    );
}

#[test]
fn exit_codes_map_to_their_rows() {
    for (code, state, word, detail) in [
        (
            3010,
            RunRowState::Skipped,
            "Restart needed",
            "Restart Windows to finish removing it",
        ),
        (
            1602,
            RunRowState::Skipped,
            "Cancelled",
            "Its uninstaller was cancelled",
        ),
        (
            1618,
            RunRowState::Skipped,
            "",
            "Another installation was still running",
        ),
        (
            5,
            RunRowState::Failed,
            "",
            "Its uninstaller ended with error 5.",
        ),
        (
            0,
            RunRowState::Failed,
            "",
            "Its uninstaller ended, but the app is still installed",
        ),
    ] {
        let setup = one_app_setup(
            "a",
            "Alpha",
            RegistryHive::CurrentUser,
            r"C:\a\un.exe /S",
            act(code, &[]),
        );
        start_run(&setup, &["Alpha"]);
        wait_finished(&setup);
        assert_row(&setup.window, "Alpha", state, word, detail);
    }
}
