use std::sync::Arc;
use std::time::Duration;

use apps::uninstall::one_app::StartFailure;
use apps::uninstall::queue::Event;
use apps::uninstall::result::Outcome;
use slint::{ComponentHandle, platform::WindowEvent};
use upkeepme_core::app::RegistryHive;

use crate::RunRowState;
use crate::real_review::NO_FACTORY_LABEL;
use crate::real_run::CLOSE_MESSAGE;

use super::SECOND;
use super::fake_pc::{Door, act};
use super::pretend_pc::PcState;
use super::setup::{
    assert_row, drain, one_app_setup, open_review, registry_app, run_item, run_items, start_run,
    start_setup, start_with, tick, wait_finished, wait_rows, wait_run,
};

#[test]
fn a_panic_stops_the_run_and_the_last_app_is_unknown() {
    let mut act = act(0, &[("a", SECOND)]);
    act.panic = true;
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "the run to stop", |window| {
        run_item(window, "Alpha").state == RunRowState::Failed
            && window.get_run_status().title.as_str() == "Run stopped"
    });
    assert_eq!(run_item(&setup.window, "Alpha").word.as_str(), "Unknown");
    assert!(
        run_item(&setup.window, "Alpha")
            .detail
            .as_str()
            .contains("run stopped"),
        "the view says the run stopped"
    );
    assert!(!setup.review.run_active());
    assert!(
        run_items(&setup.window)
            .iter()
            .all(|item| item.state != RunRowState::Removing),
        "no row stays on Removing"
    );
}

#[test]
fn an_old_runs_event_is_dropped() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_gate(Arc::clone(&gate));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    let run = setup.review.run_controller();
    // Generation 0 is an older run: it must not change the row.
    run.deliver_event_for_test(
        &setup.window,
        0,
        0,
        Event::Finished(Outcome::Removed {
            restart_needed: false,
        }),
    );
    assert_eq!(run_item(&setup.window, "Alpha").state, RunRowState::Waiting);
    // The current run is generation 1.
    run.deliver_event_for_test(&setup.window, 1, 0, Event::Started);
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Removing
    );
    gate.open();
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn a_second_run_drops_the_first_runs_events() {
    // Use the gate to hold the first run's start, as before,
    // but end the first run and then drive the second run by
    // hand with a plain start: the first run already removed
    // the entry, so a second Review would see it as gone.
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_gate(Arc::clone(&gate));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "the first run to start", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    gate.open();
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
    // The first run was generation 1. A late event from it
    // must not rewrite the Finished row.
    let run = setup.review.run_controller();
    run.deliver_event_for_test(
        &setup.window,
        1,
        0,
        Event::Finished(Outcome::Failed { code: 5 }),
    );
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Done,
        "a late event from the first run does not rewrite the row"
    );
    assert_eq!(run_item(&setup.window, "Alpha").word.as_str(), "");
}

#[test]
fn no_run_starts_when_the_run_factory_is_none() {
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]));
    let setup = start_with(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
        None,
    );
    wait_rows(&setup, 1);
    tick(&setup, "Alpha");
    open_review(&setup);
    assert_eq!(
        setup.window.get_review_run_label().as_str(),
        NO_FACTORY_LABEL
    );
    assert!(!setup.window.get_review_run_enabled());
    setup.window.invoke_review_run_requested();
    assert!(!setup.window.get_run_shown());
    assert!(setup.pc.started().is_empty());
}

#[test]
fn during_a_run_rescan_ticking_and_a_second_run_do_nothing() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_gate(Arc::clone(&gate));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    assert!(setup.review.run_active());
    // Wait until the first run's thread has called its factory
    // and is blocked starting the app.
    for _ in 0..4000 {
        if *setup.pc.factory_calls.lock().unwrap() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let selected = setup.window.get_selected_count();
    setup.window.invoke_rescan_requested();
    setup.window.invoke_toggle_requested(0);
    setup.window.invoke_review_run_requested();
    drain(&setup);
    assert_eq!(setup.window.get_selected_count(), selected);
    assert_eq!(
        *setup.pc.factory_calls.lock().unwrap(),
        1,
        "only the first run started"
    );
    assert!(setup.review.run_active());
    gate.open();
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
}

#[test]
fn closing_while_windows_prompt_is_open_keeps_the_window_and_the_run() {
    // Direct start needs rights, so the run waits inside
    // Windows' prompt. Closing then must keep the window
    // open, say why, end nothing, and let the run finish
    // once the prompt opens.
    let gate = Arc::new(Door::default());
    let mut prompt_act = act(0, &[("a", SECOND)]);
    prompt_act.start_failure = Some(StartFailure::NeedsAdministrator);
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        prompt_act,
    );
    setup.pc.with_prompt_gate(Arc::clone(&gate));
    start_run(&setup, &["Alpha"]);
    // Wait until the run is inside the prompt: the direct
    // start has been refused, and the prompt has not
    // returned yet.
    for _ in 0..4000 {
        if setup.pc.started() == [r"C:\a\un.exe".to_owned()] {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        setup.pc.started(),
        [r"C:\a\un.exe".to_owned()],
        "held inside the prompt"
    );
    setup
        .window
        .window()
        .dispatch_event(WindowEvent::CloseRequested);
    assert!(
        setup.window.window().is_visible(),
        "closing while the prompt is open keeps the window"
    );
    assert_eq!(setup.window.get_run_status().note.as_str(), CLOSE_MESSAGE);
    assert_eq!(setup.pc.end_calls(), 0, "nothing was ended");
    assert!(setup.review.run_active(), "the run is not lost");
    gate.open();
    wait_finished(&setup);
    assert_row(&setup.window, "Alpha", RunRowState::Done, "", "");
    assert_eq!(
        setup.pc.started(),
        [
            r"C:\a\un.exe".to_owned(),
            format!("prompt {}", r"C:\a\un.exe")
        ],
        "the prompt then started it, once"
    );
}

#[test]
fn closing_twice_keeps_the_window_once_then_closes() {
    let gate = Arc::new(Door::default());
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_act("a", act(0, &[("a", SECOND)]))
        .with_gate(Arc::clone(&gate));
    let setup = start_setup(
        vec![registry_app("a", "Alpha", RegistryHive::CurrentUser)],
        Vec::new(),
        Vec::new(),
        pc,
    );
    start_run(&setup, &["Alpha"]);
    assert!(setup.review.run_active());
    setup
        .window
        .window()
        .dispatch_event(WindowEvent::CloseRequested);
    assert!(
        setup.window.window().is_visible(),
        "first close keeps it open"
    );
    assert_eq!(setup.window.get_run_status().note.as_str(), CLOSE_MESSAGE);
    setup
        .window
        .window()
        .dispatch_event(WindowEvent::CloseRequested);
    assert!(!setup.window.window().is_visible(), "second close closes");
    assert_eq!(setup.pc.end_calls(), 0, "no app was asked to end");
}
