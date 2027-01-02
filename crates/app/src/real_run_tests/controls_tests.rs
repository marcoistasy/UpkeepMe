use std::sync::Arc;
use std::time::Duration;

use apps::engine::ScanEngine;
use apps::uninstall::one_app::StartFailure;
use upkeepme_core::app::RegistryHive;

use crate::RunCommand;
use crate::RunRowState;
use crate::export;
use crate::real_apps::RealApps;
use crate::real_tests::quick_limits;

use super::fake_pc::{HelperKind, act};
use super::outside::{delayed_run_factory, review_factory};
use super::pretend_pc::PcState;
use super::setup::{
    Setup, assert_row, one_app_setup, open_review, registry_app, run_item, scan_inputs, start_run,
    start_setup, temp_log_path, tick, wait_finished, wait_rows, wait_run, window,
};
use super::{NEVER, SECOND};

#[test]
fn needs_administrator_prompt_declined_and_needs_own_prompt_are_skipped() {
    // Helper says no rights at once.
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
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "It needs administrator rights",
    );

    // Direct start needs rights, the prompt says no.
    let mut prompt_act = act(0, &[("a", SECOND)]);
    prompt_act.start_failure = Some(StartFailure::NeedsAdministrator);
    prompt_act.prompt_failure = Some(StartFailure::PromptDeclined);
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        prompt_act,
    );
    start_run(&setup, &["Alpha"]);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "",
        "You said no to the administrator prompt",
    );

    // The helper leaves it to the prompt, which also refuses to
    // start it as NeedsOwnPrompt.
    let mut act = act(0, &[("a", SECOND)]);
    act.prompt_failure = Some(StartFailure::NeedsOwnPrompt);
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act)
        .with_helper(HelperKind::NeedsOwnPrompt);
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::LocalMachine)],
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
        "It needs administrator rights",
    );
}

#[test]
fn helper_lost_is_failed_and_unknown() {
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
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "Unknown",
        "The administrator helper closed. Its uninstaller may still be running",
    );
}

#[test]
fn skip_reaches_the_controls_and_skips_the_app() {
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
    wait_run(&setup, "Alpha to be removing", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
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
    assert_eq!(setup.pc.end_calls(), 0);
}

#[test]
fn end_reaches_the_controls_and_ends_the_app() {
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
    wait_run(&setup, "Alpha to be removing", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    setup.window.invoke_run_command(RunCommand::End, 0);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Failed,
        "Ended",
        "You ended its uninstaller. The app may be partly removed",
    );
    assert_eq!(setup.pc.end_calls(), 1);
}

#[test]
fn stop_leaves_everything_not_started() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let window = window();
    let engine = ScanEngine::new(
        scan_inputs(
            vec![
                registry_app("a", "Alpha", RegistryHive::CurrentUser),
                registry_app("b", "Beta", RegistryHive::CurrentUser),
            ],
            Vec::new(),
            Vec::new(),
        ),
        quick_limits(),
    );
    let real = RealApps::with_engine_and_dialog_and_factories(
        &window,
        engine,
        export::default_dialog(),
        Some(review_factory(Arc::clone(&pc))),
        Some(delayed_run_factory(
            Arc::clone(&pc),
            Duration::from_millis(200),
        )),
        Some(temp_log_path()),
        false,
    );
    crate::real_apps::wire(&window, real.clone());
    let review = real.review().expect("a factory was supplied");
    let setup = Setup {
        window,
        real,
        review,
        pc,
        log_path: temp_log_path(),
    };
    wait_rows(&setup, 2);
    tick(&setup, "Alpha");
    tick(&setup, "Beta");
    open_review(&setup);
    setup.window.invoke_review_run_requested();
    assert!(setup.window.get_run_shown());
    setup.window.invoke_run_command(RunCommand::Stop, -1);
    wait_finished(&setup);
    assert_row(
        &setup.window,
        "Alpha",
        RunRowState::Skipped,
        "Not started",
        "",
    );
    assert_row(
        &setup.window,
        "Beta",
        RunRowState::Skipped,
        "Not started",
        "",
    );
    assert!(setup.pc.started().is_empty());
}

#[test]
fn pause_waits_before_an_app_and_resume_goes_on() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_act("b", act(0, &[("b", SECOND)]));
    let window = window();
    let engine = ScanEngine::new(
        scan_inputs(
            vec![
                registry_app("a", "Alpha", RegistryHive::CurrentUser),
                registry_app("b", "Beta", RegistryHive::CurrentUser),
            ],
            Vec::new(),
            Vec::new(),
        ),
        quick_limits(),
    );
    let real = RealApps::with_engine_and_dialog_and_factories(
        &window,
        engine,
        export::default_dialog(),
        Some(review_factory(Arc::clone(&pc))),
        Some(delayed_run_factory(
            Arc::clone(&pc),
            Duration::from_millis(200),
        )),
        Some(temp_log_path()),
        false,
    );
    crate::real_apps::wire(&window, real.clone());
    let review = real.review().expect("a factory was supplied");
    let setup = Setup {
        window,
        real,
        review,
        pc,
        log_path: temp_log_path(),
    };
    wait_rows(&setup, 2);
    tick(&setup, "Alpha");
    tick(&setup, "Beta");
    open_review(&setup);
    setup.window.invoke_review_run_requested();
    setup.window.invoke_run_command(RunCommand::Pause, -1);
    wait_run(&setup, "the run to pause", |window| {
        window.get_run_status().paused
    });
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Waiting,
        "paused before the first app"
    );
    setup.window.invoke_run_command(RunCommand::Pause, -1);
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
    assert_row(&setup.window, "Beta", RunRowState::Done, "", "");
}
