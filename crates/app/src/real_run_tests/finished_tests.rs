use std::sync::Arc;
use std::time::Duration;

use slint::Model;

use apps::uninstall::one_app::EntryRead;
use i_slint_backend_testing::mock_elapsed_time;
use upkeepme_core::app::{App, RegistryHive};

use crate::MainWindow;
use crate::RunCommand;
use crate::RunRowState;

use super::fake_pc::{Door, HelperKind, act};
use super::outside::delayed_run_factory;
use super::pretend_pc::PcState;
use super::setup::{
    Setup, drain, one_app_pc, one_app_setup, open_review, registry_app, run_item, start_run,
    start_setup, start_with, tick, wait_rows, wait_run,
};
use super::{NEVER, SECOND};

pub(crate) fn finished_items(window: &MainWindow) -> Vec<crate::FailureItem> {
    window.get_finished_failures().iter().collect()
}

pub(crate) fn wait_finished_shown(setup: &Setup) {
    wait_run(setup, "Finished to show", |window| {
        window.get_finished_shown()
    });
}

pub(crate) fn sized_app(subkey: &str, name: &str, hive: RegistryHive, bytes: Option<u64>) -> App {
    let mut app = registry_app(subkey, name, hive);
    if let Some(bytes) = bytes {
        app.size = upkeepme_core::app::KnownOrUnknown::known(upkeepme_core::app::SizeValue {
            bytes,
            source: upkeepme_core::app::SizeSource::Registry,
        });
    }
    app
}

pub(crate) fn read_log_records(setup: &Setup) -> safety::LogRead {
    safety::read_log(std::path::Path::new(&setup.log_path)).expect("read the run log")
}

#[test]
fn try_with_its_own_window_shows_the_review_sheet_with_only_that_app() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(run_item(&setup.window, "Alpha").state, RunRowState::Failed);
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].can_try_window, "StillInstalled and quiet");
    assert!(!setup.window.get_run_shown());
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::TryWindow, 0);
    wait_run(&setup, "the try-window sheet", |window| {
        window.get_review_shown()
            && !window.get_review_checking()
            && window.get_uninstall_items().row_count() == 1
    });
    assert!(!setup.review.run_active(), "it never starts by itself");
    assert_eq!(setup.pc.started().len(), 1, "nothing was started yet");
    let items: Vec<crate::ReviewItem> = setup.window.get_uninstall_items().iter().collect();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name.as_str(), "Alpha");
    assert_eq!(items[0].method.as_str(), "Opens its own window");
    assert!(setup.window.get_review_run_enabled());
    // The second attempt removes the entry.
    setup.pc.with_act("a", act(0, &[("a", SECOND)]));
    setup.window.invoke_review_run_requested();
    wait_finished_shown(&setup);
    assert_eq!(run_item(&setup.window, "Alpha").state, RunRowState::Done);
    assert_eq!(setup.pc.started().len(), 2);
}

pub(crate) fn wait_review_reads(setup: &Setup, at_least: usize) {
    for _ in 0..4000 {
        drain(setup);
        if setup.pc.review_reads() >= at_least {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    panic!("never happened: {at_least} review reads");
}

#[test]
fn a_scan_while_review_is_open_changes_only_the_tray() {
    // Alpha is approved (2 KB); Beta is gone, so the sheet's
    // total counts Alpha only. A scan update must not rewrite
    // the sheet from the ticked selection (5 KB, Run off).
    let pc = PcState::new().with_command("a", r"C:\a\un.exe /S");
    let setup = start_setup(
        vec![
            sized_app("a", "Alpha", RegistryHive::CurrentUser, Some(2_000)),
            sized_app("b", "Beta", RegistryHive::CurrentUser, Some(3_000)),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    wait_rows(&setup, 2);
    tick(&setup, "Alpha");
    tick(&setup, "Beta");
    open_review(&setup);
    let items_before: Vec<crate::ReviewItem> = setup.window.get_uninstall_items().iter().collect();
    assert_eq!(items_before.len(), 2, "both apps are on the sheet");
    assert_eq!(setup.window.get_review_total().as_str(), "2 KB");
    assert_eq!(setup.window.get_review_uninstall_total().as_str(), "2 KB");
    assert_eq!(
        setup.window.get_review_run_label().as_str(),
        "Uninstall 1 app"
    );
    assert!(setup.window.get_review_run_enabled());
    let generation_before = setup.real.scan_generation();
    setup.window.invoke_rescan_requested();
    // The fake scan answers at once; give its updates time to
    // be delivered, then the sheet must still be the same.
    for _ in 0..200 {
        drain(&setup);
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    assert!(
        setup.real.scan_generation() > generation_before,
        "the rescan started"
    );
    assert!(setup.window.get_review_shown());
    assert_eq!(
        setup
            .window
            .get_uninstall_items()
            .iter()
            .collect::<Vec<_>>(),
        items_before,
        "the rows are unchanged by the scan"
    );
    assert_eq!(setup.window.get_review_total().as_str(), "2 KB");
    assert_eq!(setup.window.get_review_uninstall_total().as_str(), "2 KB");
    assert_eq!(
        setup.window.get_review_run_label().as_str(),
        "Uninstall 1 app"
    );
    assert!(setup.window.get_review_run_enabled());
}

#[test]
fn a_try_answer_for_an_older_check_is_dropped() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let baseline = setup.pc.review_reads();
    setup.pc.with_review_gate(Arc::clone(&gate));
    // First check: reads the approved entry, then holds.
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::TryWindow, 0);
    wait_review_reads(&setup, baseline + 1);
    // The entry goes, so the second check reads a different
    // answer and passes the gate.
    setup.pc.with_entry("a", EntryRead::Gone);
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::TryWindow, 0);
    wait_run(&setup, "the newer try check", |window| {
        window.get_review_shown()
            && !window.get_review_checking()
            && window.get_uninstall_items().row_count() == 1
    });
    let items: Vec<crate::ReviewItem> = setup.window.get_uninstall_items().iter().collect();
    assert_eq!(items.len(), 1);
    assert!(items[0].method.is_empty(), "the newer check is unapproved");
    assert_eq!(
        items[0].warning.as_str(),
        "This app is no longer on this PC."
    );
    gate.open();
    for _ in 0..200 {
        drain(&setup);
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    let items: Vec<crate::ReviewItem> = setup.window.get_uninstall_items().iter().collect();
    assert_eq!(items.len(), 1, "the older answer did not replace the sheet");
    assert!(
        items[0].method.is_empty(),
        "the older answer did not approve the app again"
    );
    assert_eq!(
        items[0].warning.as_str(),
        "This app is no longer on this PC."
    );
}

#[test]
fn a_try_answer_that_arrives_after_the_sheet_is_closed_is_dropped() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let baseline = setup.pc.review_reads();
    setup.pc.with_review_gate(Arc::clone(&gate));
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::TryWindow, 0);
    wait_review_reads(&setup, baseline + 1);
    assert!(setup.window.get_review_shown());
    assert!(setup.window.get_review_checking());
    // Closing the sheet sets review-shown off, as the Slint
    // close-requested handler does.
    setup.window.set_review_shown(false);
    gate.open();
    for _ in 0..200 {
        drain(&setup);
        std::thread::sleep(Duration::from_millis(5));
        mock_elapsed_time(Duration::from_millis(10));
    }
    assert!(
        !setup.window.get_review_shown(),
        "the late try answer did not reopen the sheet"
    );
    assert_eq!(setup.window.get_uninstall_items().row_count(), 0);
    assert!(!setup.window.get_review_checking());
}

#[test]
fn run_button_says_nothing_here_when_a_run_factory_has_no_approved_app() {
    // No entry for Alpha, so the sheet has one unapproved app
    // and a run factory is supplied.
    let pc = PcState::new();
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    wait_rows(&setup, 1);
    tick(&setup, "Alpha");
    open_review(&setup);
    assert_eq!(setup.window.get_uninstall_items().row_count(), 1);
    assert_eq!(
        setup.window.get_review_run_label().as_str(),
        "Nothing here can be uninstalled"
    );
    assert!(!setup.window.get_review_run_enabled());
}

#[test]
fn a_run_with_no_log_file_to_name_is_said_to_be_lost_on_finished() {
    let pc = one_app_pc("a", r"C:\a\un.exe /S", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    // No file can be named for the log: every record is lost.
    setup.review.run_controller().force_no_log_file();
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Done,
        "no log file does not change the app's result"
    );
    assert!(
        setup
            .window
            .get_finished_status()
            .space_note
            .contains("Some of this run could not be written to the log.")
    );
}

#[test]
fn finished_counts_only_removed_and_lists_every_other_app_with_its_words() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_command("c", r"C:\c\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND), ("b", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]))
        .with_act("c", act(5, &[]));
    let setup = start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
            registry_app("c", "Gamma", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha", "Beta", "Gamma"]);
    wait_finished_shown(&setup);
    let status = setup.window.get_finished_status();
    assert_eq!(status.summary.as_str(), "Removed 2 apps");
    assert!(status.space_note.contains("2 sizes were unknown"));
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1, "only Gamma was not removed");
    assert_eq!(failures[0].name.as_str(), "Gamma");
    assert_eq!(
        failures[0].detail.as_str(),
        "Its uninstaller ended with error 5."
    );
    assert!(
        failures[0].can_try_window,
        "Failed, quiet, not Store/Feature/Steam"
    );
    assert_eq!(setup.window.get_finished_leftovers().row_count(), 0);
}

#[test]
fn finished_says_about_freed_from_known_sizes_and_counts_unknown() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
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
    let status = setup.window.get_finished_status();
    assert_eq!(
        status.summary.as_str(),
        "Removed 2 apps and about 2 KB freed"
    );
    assert!(status.space_note.contains("1 size was unknown"));
    // No search has run, so there is no leftover section yet.
    assert_eq!(status.leftovers_title.as_str(), "");
    assert_eq!(status.leftovers_note.as_str(), "");
    assert_eq!(status.footer_note.as_str(), "");
    assert_eq!(status.remove_label.as_str(), "");
    assert!(!status.remove_enabled);
    assert_eq!(setup.window.get_finished_leftovers().row_count(), 0);
}

#[test]
fn finished_says_you_stopped_the_run_and_lists_not_started_apps() {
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
    let generation_before = setup.real.scan_generation();
    start_run(&setup, &["Alpha", "Beta"]);
    setup.window.invoke_run_command(RunCommand::Stop, -1);
    wait_finished_shown(&setup);
    assert!(setup.pc.started().is_empty());
    let status = setup.window.get_finished_status();
    assert_eq!(status.summary.as_str(), "Nothing was removed");
    assert!(status.space_note.contains("You stopped the run."));
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 2);
    assert_eq!(
        failures[0].detail.as_str(),
        "Not started",
        "every other app is listed with its words"
    );
    assert!(
        setup.real.scan_generation() > generation_before,
        "a new scan started when the run ended"
    );
}

#[test]
fn finished_says_the_run_stopped_when_an_uninstaller_took_too_long() {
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
    wait_finished_shown(&setup);
    let status = setup.window.get_finished_status();
    assert!(
        status
            .space_note
            .contains("The run stopped, because an uninstaller is still running.")
    );
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(
        failures[0]
            .detail
            .contains("Still running after half an hour")
    );
    assert!(!failures[0].can_try_window, "TookTooLong is not Failed");
}

#[test]
fn finished_says_the_helper_closed_when_it_was_lost() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_helper(HelperKind::ClosedLine);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::LocalMachine)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let status = setup.window.get_finished_status();
    assert!(status.space_note.contains(
        "The run stopped, because the administrator helper closed. An uninstaller may still be running."
    ));
    let failures = finished_items(&setup.window);
    assert_eq!(failures.len(), 1);
    assert!(failures[0].detail.contains("administrator helper closed"));
    assert!(!failures[0].can_try_window, "HelperLost is not Failed");
}

#[test]
fn finished_shows_a_found_list_with_only_good_or_better_pre_ticked() {
    use slint::Model;
    use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};
    let pc = one_app_pc("a", r"C:\a\un.exe /S", act(0, &[("a", SECOND)]));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished_shown(&setup);
    let found = vec![
        Leftover::new(
            LeftoverKind::Folder,
            r"C:\Apps\Alpha",
            "a",
            vec![
                ConfidenceReason::ProductNamePerfectMatch,
                ConfidenceReason::IsEmptyFolder,
            ],
        ),
        Leftover::new(
            LeftoverKind::Folder,
            r"C:\Apps\Alpha Settings",
            "a",
            vec![ConfidenceReason::FilesArePresent],
        ),
        Leftover::new(
            LeftoverKind::Folder,
            r"C:\Apps\Alpha Cache",
            "a",
            vec![ConfidenceReason::DirectoryStillUsed],
        ),
    ];
    setup
        .review
        .run_controller()
        .show_finished_leftovers_for_test(&setup.window, found, false);
    let rows: Vec<crate::LeftoverItem> = setup.window.get_finished_leftovers().iter().collect();
    assert_eq!(rows.len(), 2, "the Uncertain item is hidden");
    assert!(rows[0].selected, "Very good and tickable is pre-ticked");
    assert!(!rows[1].selected, "Questionable is never pre-ticked");
    assert_eq!(rows[0].reason.as_str(), "Its name matches exactly");
    assert!(rows[0].reasons.as_str().contains("The folder is empty"));
    let status = setup.window.get_finished_status();
    assert_eq!(
        status.remove_label.as_str(),
        "Move 1 item to the Recycle Bin"
    );
    assert!(
        !status.remove_enabled,
        "Feature::Leftovers is off in these tests"
    );
    assert!(status.has_uncertain);
    assert!(!status.show_uncertain);
    // Showing uncertain items reveals the third row, unticked.
    setup
        .window
        .invoke_finished_command(crate::FinishedCommand::ShowUncertain, -1);
    let rows: Vec<crate::LeftoverItem> = setup.window.get_finished_leftovers().iter().collect();
    assert_eq!(rows.len(), 3);
    assert!(!rows[2].selected);
    assert_eq!(rows[2].rating, 3);
}
