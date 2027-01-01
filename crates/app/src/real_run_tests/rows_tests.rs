use std::time::Duration;

use upkeepme_core::app::{App, AppSource, KnownOrUnknown, RegistryHive};

use crate::RunCommand;
use crate::RunRowState;

use super::fake_pc::{HelperKind, act};
use super::pretend_pc::PcState;
use super::setup::{
    assert_row, one_app_setup, registry_app, run_item, start_run, start_setup, wait_finished,
    wait_run,
};
use super::{NEVER, PLAYER, SECOND};

#[test]
fn waiting_for_installer_shows_its_detail() {
    let pc = PcState::new()
        .with_command("a", "MsiExec.exe /X{12345678-9ABC-DEF0-1234-56789ABCDEF0}")
        .with_act("windows", act(0, &[("a", SECOND)]))
        .busy_for(Duration::from_secs(3 * 60));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "waiting for another installation", |window| {
        run_item(window, "Alpha").detail.as_str() == "Waiting for another installation to finish."
    });
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Removing
    );
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn looks_stuck_shows_its_words_and_keep_waiting_clears_it() {
    let mut act = act(0, &[("a", Duration::from_secs(90))]);
    act.idle = true;
    act.ends = Duration::from_secs(90);
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Alpha to look stuck", |window| {
        run_item(window, "Alpha").state == RunRowState::Stuck
    });
    assert_eq!(
        run_item(&setup.window, "Alpha").detail.as_str(),
        "It has been idle for a while. It may be waiting for an answer in its own window."
    );
    setup.window.invoke_run_command(RunCommand::KeepWaiting, 0);
    wait_run(&setup, "Alpha to go on", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    assert_eq!(run_item(&setup.window, "Alpha").detail.as_str(), "");
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn could_not_end_says_windows_would_not_end_it() {
    let mut act = act(0, &[]);
    act.idle = true;
    act.ends = NEVER;
    act.end_fails = true;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Alpha to look stuck", |window| {
        run_item(window, "Alpha").state == RunRowState::Stuck
    });
    setup.window.invoke_run_command(RunCommand::End, 0);
    wait_run(&setup, "could not end", |window| {
        run_item(window, "Alpha").detail.as_str() == "Windows would not end it."
    });
    setup.window.invoke_run_command(RunCommand::Skip, 0);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "You went on. Its uninstaller may still be running",
    );
}

#[test]
fn store_apps_cannot_be_ended() {
    let mut act = act(0, &[(PLAYER, Duration::from_secs(10))]);
    act.ends = Duration::from_secs(10);
    let pc = PcState::new().with_package(PLAYER).with_act("store", act);
    let setup = start_setup(
        Vec::new(),
        vec![App::from_package(
            PLAYER,
            KnownOrUnknown::known("Player".to_owned()),
        )],
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Player"]);
    wait_run(&setup, "Player to be removing", |window| {
        run_item(window, "Player").state == RunRowState::Removing
    });
    let item = run_item(&setup.window, "Player");
    assert!(item.can_skip, "Store apps can be skipped");
    assert!(!item.can_end, "Store apps cannot be ended");
    wait_finished(&setup);
    assert_row(&setup.window, "Player", RunRowState::Done, "", "");
}

#[test]
fn windows_features_cannot_be_skipped() {
    // Features go through the helper, so the pretend helper
    // answers Done. The row's flags come from the reviewed app.
    let pc = PcState::new().with_helper(HelperKind::DoneLine);
    let setup = start_setup(
        Vec::new(),
        Vec::new(),
        vec![App::from_source(
            AppSource::WindowsFeature,
            "WindowsFeature_TestFeature",
            KnownOrUnknown::known("Test Feature".to_owned()),
        )],
        pc,
    );
    start_run(&setup, &["Test Feature"]);
    wait_finished(&setup);
    let item = run_item(&setup.window, "Test Feature");
    assert!(!item.can_skip, "features cannot be skipped");
    assert!(item.can_end, "features can be ended");
    assert_row(&setup.window, "Test Feature", RunRowState::Done, "", "");
}

#[test]
fn an_msi_app_cannot_be_skipped() {
    let mut act = act(0, &[("a", Duration::from_secs(10))]);
    act.ends = Duration::from_secs(10);
    let pc = PcState::new()
        .with_command("a", "MsiExec.exe /X{12345678-9ABC-DEF0-1234-56789ABCDEF0}")
        .with_act("windows", act);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Alpha to be removing", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    let item = run_item(&setup.window, "Alpha");
    assert!(!item.can_skip, "MSI apps cannot be skipped");
    assert!(item.can_end);
    wait_finished(&setup);
}

#[test]
fn steam_that_never_finishes_is_skipped_as_unknown() {
    let pc = PcState::new()
        .with_command("a", r#""C:\steam\steam.exe" steam://uninstall/440"#)
        .with_act("steam", act(0, &[]));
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
        "Unknown",
        "Steam had not finished. It may still be removing it",
    );
}

#[test]
fn took_too_long_is_failed_as_unknown() {
    let mut act = act(0, &[]);
    act.ends = NEVER;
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
        "Unknown",
        "Still running after half an hour. UpkeepMe left it running",
    );
}
