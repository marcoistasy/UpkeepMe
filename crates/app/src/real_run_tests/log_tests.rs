use std::sync::Arc;
use std::time::Duration;

use apps::uninstall::command::Registered;
use apps::uninstall::one_app::EntryRead;
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive};

use crate::RunCommand;
use crate::RunRowState;
use crate::real_tests::row_names;

use super::fake_pc::{HelperKind, act};
use super::outside::{delayed_run_factory, run_factory};
use super::pretend_pc::PcState;
use super::setup::{
    one_app_pc, one_app_setup, registry_app, run_item, start_run, start_setup, start_with,
    start_with_log, temp_log_path, unwritable_log_path, wait_run,
};
use super::{PLAYER, SECOND};

use super::finished::{finished_items, read_log_records, sized_app, wait_finished_shown};

#[test]
fn a_store_failure_is_not_offered_its_own_window() {
    let pc = PcState::new()
        .with_package(PLAYER)
        .with_act("store", act(5, &[]));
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
    wait_finished_shown(&setup);
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(
        failures[0].detail.contains("error 5"),
        "the Store failure is still listed"
    );
    assert!(!failures[0].can_try_window, "Store apps are never offered");
}

#[test]
fn the_log_writes_one_record_for_each_finished_app() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(5, &[]));
    let setup = start_setup(
        vec![
            sized_app("a", "Alpha", RegistryHive::CurrentUser, Some(2_000)),
            sized_app("b", "Beta", RegistryHive::CurrentUser, None),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta"]);
    wait_finished_shown(&setup);
    let read = read_log_records(&setup);
    assert_eq!(read.damaged_lines, 0);
    assert_eq!(read.records.len(), 2);
    let removed = &read.records[0];
    assert_eq!(removed.action, safety::LogAction::Uninstalled);
    assert!(
        removed.path.ends_with(r"\Uninstall\a"),
        "the path field holds the app's ID: {}",
        removed.path
    );
    assert_eq!(removed.size, Some(2_000));
    assert_eq!((removed.entries_removed, removed.entries_total), (1, 1));
    assert!(removed.detail.contains("Alpha"));
    let failed = &read.records[1];
    assert_eq!(failed.action, safety::LogAction::Failed);
    assert!(
        failed.path.ends_with(r"\Uninstall\b"),
        "the path field holds the app's ID: {}",
        failed.path
    );
    assert_eq!(failed.size, None, "an unknown size stays unknown");
    assert_eq!((failed.entries_removed, failed.entries_total), (0, 1));
    assert!(failed.detail.contains("Beta"));
    assert!(
        failed
            .detail
            .contains("Its uninstaller ended with error 5.")
    );
}

#[test]
fn the_log_writes_skipped_for_apps_that_never_started() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let factory = delayed_run_factory(Arc::clone(&pc), Duration::from_millis(200));
    let setup = start_with(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
        Some(factory),
    );
    start_run(&setup, &["Alpha", "Beta"]);
    setup.window.invoke_run_command(RunCommand::Stop, -1);
    wait_finished_shown(&setup);
    let read = read_log_records(&setup);
    assert_eq!(read.records.len(), 2);
    assert!(
        read.records
            .iter()
            .all(|record| record.action == safety::LogAction::Skipped),
        "NotStarted is a skip, not a failure"
    );
    assert!(
        read.records
            .iter()
            .all(|record| (record.entries_removed, record.entries_total) == (0, 1))
    );
    assert!(read.records[0].detail.contains("Alpha"));
    assert!(read.records[0].detail.contains("Not started"));
}

#[test]
fn a_log_that_cannot_be_written_never_changes_a_result_and_is_said_on_finished() {
    let pc = one_app_pc("a", r"C:\a\un.exe /S", act(0, &[("a", SECOND)]));
    let factory = run_factory(Arc::clone(&pc));
    let setup = start_with_log(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
        Some(factory),
        unwritable_log_path(),
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Done,
        "a lost record does not change the app's result"
    );
    assert!(
        setup
            .window
            .get_finished_status()
            .space_note
            .contains("Some of this run could not be written to the log.")
    );
    assert!(
        safety::read_log(std::path::Path::new(&setup.log_path)).is_err(),
        "the log path is a directory, so nothing was written"
    );
}

#[test]
fn a_log_below_a_file_never_changes_a_result_and_is_said_on_finished() {
    // The log's folder cannot be made: a file sits where the
    // folder should go. No record lands, the app is still
    // removed, and Finished says the log was lost.
    let blocker = temp_log_path()
        .parent()
        .expect("the temp folder")
        .join("blocker");
    std::fs::write(&blocker, b"not a folder").expect("the blocker file");
    let log_path = blocker.join("operations.log");
    let pc = one_app_pc("a", r"C:\a\un.exe /S", act(0, &[("a", SECOND)]));
    let factory = run_factory(Arc::clone(&pc));
    let setup = start_with_log(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
        Some(factory),
        log_path.clone(),
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Done,
        "an unwritable log does not change the app's result"
    );
    assert!(
        setup
            .window
            .get_finished_status()
            .space_note
            .contains("Some of this run could not be written to the log.")
    );
    assert!(
        safety::read_log(&log_path).is_err(),
        "no log file was written below the blocker"
    );
}

#[test]
fn a_failed_quiet_app_with_its_own_window_is_not_offered_the_try_button() {
    // A machine-wide app goes through the helper, which says
    // no rights at once: the outcome is Skipped, not Failed,
    // so the Finished list must not offer the try button.
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_helper(HelperKind::NeedsAdministrator);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::LocalMachine)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert_eq!(failures[0].detail.as_str(), "It needs administrator rights");
    assert!(
        !failures[0].can_try_window,
        "a skipped app is never offered its own window"
    );
}

#[test]
fn a_changed_app_is_not_offered_the_try_button() {
    // An app that changed since review is Skipped, not Failed
    // or StillInstalled, so it is not offered its own window.
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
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
    wait_finished_shown(&setup);
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].detail.contains("changed after you reviewed it"));
    assert!(
        !failures[0].can_try_window,
        "only Failed or StillInstalled may be offered its own window"
    );
}

#[test]
fn a_panic_shows_finished_and_scans_again() {
    let mut act = act(0, &[("a", SECOND)]);
    act.panic = true;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    let generation_before = setup.real.scan_generation();
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(
        setup.window.get_finished_status().space_note.as_str(),
        "The run stopped unexpectedly."
    );
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].detail.contains("run stopped"));
    assert!(
        setup.real.scan_generation() > generation_before,
        "the run ends with a new scan whatever the result"
    );
}

#[test]
fn only_removed_apps_have_their_ticks_cleared() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(5, &[]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    let generation_before = setup.real.scan_generation();
    start_run(&setup, &["Alpha", "Beta"]);
    assert_eq!(setup.window.get_selected_count(), 2);
    wait_finished_shown(&setup);
    assert_eq!(
        setup.window.get_selected_count(),
        1,
        "only the removed Alpha loses its tick"
    );
    assert!(
        setup.real.scan_generation() > generation_before,
        "rows are left to the new scan, not taken away by hand"
    );
    wait_run(&setup, "the new scan to list the rows", |window| {
        row_names(window).len() == 2
    });
}
