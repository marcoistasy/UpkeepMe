//! Keyboard tests: real key events, sent to the real `MainWindow`
//! with the demo controllers wired, through Slint's own testing
//! backend. No desktop, mouse or display is needed, so these run over
//! remote desktop and in CI. Demo data only.
//!
//! Each test checks one rule from PLAN.md section 8, Accessibility.

use crate::MainWindow;
use i_slint_backend_testing::{ElementHandle, ElementQuery, init_no_event_loop, mock_elapsed_time};
use slint::platform::{Key, PointerEventButton, WindowEvent};
use slint::{ComponentHandle, Model, SharedString};
use std::time::Duration;

pub(crate) struct App {
    pub(crate) window: MainWindow,
}

impl App {
    fn start() -> Self {
        Self::start_in(crate::demo_state::DemoState::Results)
    }

    pub(crate) fn start_in(state: crate::demo_state::DemoState) -> Self {
        // Once per thread: a test may open the window more than once.
        thread_local!(static BACKEND: () = init_no_event_loop());
        BACKEND.with(|_| ());
        let window = MainWindow::new().expect("the window builds");
        window.set_demo_mode(true);
        crate::demo::wire(&window, state);
        window
            .window()
            .set_size(slint::LogicalSize::new(1180.0, 760.0));
        window.show().expect("the window shows");
        let app = Self { window };
        app.settle();
        app
    }

    /// Lets `changed` handlers, layout and animations finish.
    pub(crate) fn settle(&self) {
        for _ in 0..4 {
            mock_elapsed_time(Duration::from_millis(100));
            // Walking the tree creates the rows the list now shows.
            let _ = ElementHandle::find_by_element_type_name(&self.window, "AppRow").count();
            let _ = ElementHandle::find_by_element_type_name(&self.window, "ListRow").count();
        }
    }

    pub(crate) fn send(&self, text: SharedString, pressed: bool) {
        self.window.window().dispatch_event(if pressed {
            WindowEvent::KeyPressed { text }
        } else {
            WindowEvent::KeyReleased { text }
        });
    }

    pub(crate) fn press(&self, key: impl Into<SharedString>) {
        let key = key.into();
        self.send(key.clone(), true);
        self.send(key, false);
        self.settle();
    }

    pub(crate) fn press_with(&self, modifier: Key, key: impl Into<SharedString>) {
        self.send(modifier.into(), true);
        self.press(key);
        self.send(modifier.into(), false);
        self.settle();
    }

    pub(crate) fn type_text(&self, text: &str) {
        for letter in text.chars() {
            self.press(letter);
        }
    }

    /// Presses Tab until the list has the focus.
    fn tab_to_list(&self) {
        for _ in 0..40 {
            if self.window.get_list_active() {
                return;
            }
            self.press(Key::Tab);
        }
        panic!("Tab never reached the list");
    }

    fn cursor(&self) -> i32 {
        self.window.get_cursor_index()
    }

    fn name_at(&self, row: usize) -> String {
        let row = self.window.get_apps().row_data(row).expect("a row");
        row.name.to_string()
    }

    fn cursor_name(&self) -> String {
        self.name_at(self.cursor() as usize)
    }

    /// Positions of the ticked rows in the visible list.
    fn ticked(&self) -> Vec<usize> {
        let apps = self.window.get_apps();
        (0..apps.row_count())
            .filter(|&row| apps.row_data(row).is_some_and(|app| app.selected))
            .collect()
    }

    fn row(&self, title: &str) -> Option<ElementHandle> {
        ElementQuery::from_root(&self.window)
            .match_descendants()
            .match_type_name("AppRow")
            .find_all()
            .into_iter()
            .find(|row| {
                row.query_descendants()
                    .match_accessible_label(title)
                    .find_first()
                    .is_some()
            })
    }

    /// Whether the focused row lies fully inside the list's viewport.
    fn cursor_row_in_view(&self) -> bool {
        let list = ElementHandle::find_by_element_type_name(&self.window, "ListView")
            .next()
            .expect("the list");
        let title = self.cursor_name();
        let Some(row) = self.row(&title) else {
            return false;
        };
        let (top, bottom) = (
            list.absolute_position().y,
            list.absolute_position().y + list.size().height,
        );
        let y = row.absolute_position().y;
        y >= top - 0.5 && y + row.size().height <= bottom + 0.5
    }

    pub(crate) fn click(&self, element: &ElementHandle) {
        element.mock_single_click(PointerEventButton::Left);
        self.settle();
    }
}

#[test]
fn arrows_home_end_and_paging_move_the_focused_row_and_keep_it_in_view() {
    let app = App::start();
    app.tab_to_list();
    assert_eq!(app.cursor(), 0);
    app.press(Key::DownArrow);
    app.press(Key::DownArrow);
    assert_eq!(app.cursor(), 2);
    app.press(Key::UpArrow);
    assert_eq!(app.cursor(), 1);

    app.press(Key::PageDown);
    let page = app.cursor() - 1;
    assert!((5..=20).contains(&page), "a page was {page} rows");
    assert!(app.cursor_row_in_view());
    app.press(Key::PageUp);
    assert_eq!(app.cursor(), 1);

    app.press(Key::End);
    assert_eq!(app.cursor(), 999);
    assert!(app.cursor_row_in_view());
    app.press(Key::DownArrow);
    assert_eq!(app.cursor(), 999, "the last row is the end");
    app.press(Key::Home);
    assert_eq!(app.cursor(), 0);
    assert!(app.cursor_row_in_view());
}

#[test]
fn list_is_one_tab_stop_and_remembers_its_row() {
    let app = App::start();
    app.tab_to_list();
    app.press(Key::DownArrow);
    app.press(Key::DownArrow);
    app.press(Key::Tab);
    assert!(!app.window.get_list_active(), "Tab leaves the list");
    app.press_with(Key::Shift, Key::Backtab);
    assert!(app.window.get_list_active(), "Shift+Tab comes back");
    assert_eq!(app.cursor(), 2);
}

#[test]
fn space_ticks_and_unticks_without_moving_the_list() {
    let app = App::start();
    app.tab_to_list();
    for _ in 0..30 {
        app.press(Key::DownArrow);
    }
    app.press(" ");
    let row = app.cursor() as usize;
    assert_eq!(row, 30);
    assert_eq!(app.ticked(), vec![30]);
    assert!(app.cursor_row_in_view(), "ticking must not scroll away");
    assert!(app.window.get_tray_mode(), "the tray appears");
    app.press(" ");
    assert!(app.ticked().is_empty());
}

#[test]
fn shift_arrows_grow_and_shrink_one_range() {
    let app = App::start();
    app.tab_to_list();
    for _ in 0..4 {
        app.press(Key::DownArrow);
    }
    for expected in [vec![4, 5], vec![4, 5, 6], vec![4, 5, 6, 7]] {
        app.press_with(Key::Shift, Key::DownArrow);
        assert_eq!(app.ticked(), expected);
    }
    app.press_with(Key::Shift, Key::UpArrow);
    assert_eq!(app.ticked(), vec![4, 5, 6], "going back unticks the row");
}

#[test]
fn a_range_keeps_apps_that_were_already_ticked() {
    let app = App::start();
    app.tab_to_list();
    app.press(" ");
    for _ in 0..5 {
        app.press(Key::DownArrow);
    }
    app.press_with(Key::Shift, Key::DownArrow);
    assert_eq!(app.ticked(), vec![0, 5, 6]);
}

#[test]
fn enter_opens_details_and_escape_closes_them() {
    let app = App::start();
    app.tab_to_list();
    app.press(Key::DownArrow);
    app.press(Key::Return);
    assert_eq!(app.window.get_details_index(), 1);
    assert!(app.ticked().is_empty(), "Enter does not tick");
    app.press(Key::Escape);
    assert_eq!(app.window.get_details_index(), -1);
    assert!(app.window.get_list_active(), "the list keeps the focus");
}

#[test]
fn control_a_ticks_the_filtered_list() {
    let app = App::start();
    app.tab_to_list();
    app.press_with(Key::Control, "a");
    let apps = app.window.get_apps();
    let unlocked = apps.iter().filter(|a| !a.locked).count();
    assert_eq!(app.ticked().len(), unlocked);
}

/// The header tick box selects every tickable app, and clicking
/// it again deselects them. Locked rows can never be ticked,
/// so the box must still read as fully selected (state 1) once
/// every tickable row is ticked; comparing the total ticked
/// count with the visible row count left it on partial, so a
/// second click selected again.
#[test]
fn the_header_tick_box_selects_then_deselects_every_app() {
    let app = App::start();
    assert_eq!(app.window.get_select_all_state(), 0);
    let header = || {
        ElementHandle::find_by_accessible_label(&app.window, "Select every app in this list")
            .next()
            .expect("the header tick box")
    };
    app.click(&header());
    let unlocked = app.window.get_apps().iter().filter(|a| !a.locked).count();
    assert_eq!(app.ticked().len(), unlocked, "the first click selects");
    assert_eq!(app.window.get_select_all_state(), 1);
    app.click(&header());
    assert!(app.ticked().is_empty(), "the second click deselects all");
    assert_eq!(app.window.get_selected_count(), 0);
    assert_eq!(app.window.get_select_all_state(), 0);
    assert!(!app.window.get_tray_mode(), "the tray hides again");
}

#[test]
fn control_enter_opens_review_from_the_list() {
    let app = App::start();
    app.tab_to_list();
    app.press(" ");
    app.press_with(Key::Control, Key::Return);
    assert!(app.window.get_review_shown());
    assert_eq!(app.window.get_details_index(), -1);
}

#[test]
fn search_keys_do_not_reach_the_list() {
    let app = App::start();
    app.tab_to_list();
    app.press_with(Key::Control, "f");
    assert!(!app.window.get_list_active());
    app.type_text("har");
    assert_eq!(app.window.get_search_text(), "har");
    let before = app.cursor();
    app.press(Key::DownArrow);
    app.press(Key::End);
    app.press_with(Key::Control, "a");
    assert_eq!(app.cursor(), before);
    assert!(app.ticked().is_empty());
    app.type_text("s t");
    assert_eq!(app.window.get_search_text(), "s t", "Ctrl+A selected it");
}

#[test]
fn focus_follows_the_app_through_sorting() {
    let app = App::start();
    app.tab_to_list();
    for _ in 0..6 {
        app.press(Key::DownArrow);
    }
    let name = app.cursor_name();
    for key in [1, 1, 2, 0] {
        app.window.invoke_sort_requested(key);
        app.settle();
        assert_eq!(app.cursor_name(), name, "after sorting by {key}");
        assert!(app.cursor_row_in_view(), "after sorting by {key}");
    }
}

#[test]
fn sorting_twice_by_one_column_reverses_it_once() {
    let app = App::start();
    let first = app.name_at(0);
    app.window.invoke_sort_requested(0);
    app.settle();
    let reversed = app.name_at(0);
    assert_ne!(first, reversed);
    app.settle();
    assert_eq!(app.name_at(0), reversed, "the order must stay put");
}

#[test]
fn focus_moves_to_the_first_row_when_its_app_is_hidden() {
    let app = App::start();
    app.tab_to_list();
    for _ in 0..6 {
        app.press(Key::DownArrow);
    }
    app.window.set_search_text("harbor".into());
    app.settle();
    assert_eq!(app.cursor(), 0);
}

#[test]
fn an_arrow_key_enters_the_list_from_launch() {
    let app = App::start();
    assert!(!app.window.get_list_active());
    app.press(Key::DownArrow);
    assert!(app.window.get_list_active());
    assert_eq!(app.cursor(), 0);
}

#[test]
fn control_a_does_not_scroll_the_list() {
    let app = App::start();
    app.tab_to_list();
    app.press(Key::End);
    app.press_with(Key::Control, "a");
    assert!(app.cursor_row_in_view());
}

#[test]
fn a_mouse_click_moves_the_focus_and_shift_click_selects_a_range() {
    let app = App::start();
    let (second, fifth) = (app.name_at(1), app.name_at(4));
    app.click(&app.row(&second).expect("row 1 is shown"));
    assert_eq!(app.window.get_details_index(), 1);
    app.press(Key::DownArrow);
    assert_eq!(app.cursor(), 2, "the arrows go on from the click");

    app.click(&app.row(&second).expect("row 1 is shown"));
    app.send(Key::Shift.into(), true);
    app.click(&app.row(&fifth).expect("row 4 is shown"));
    app.send(Key::Shift.into(), false);
    // Row 3 is locked in the demo data, so it is never ticked.
    assert_eq!(app.ticked(), vec![1, 2, 4]);
}

#[test]
fn a_ticked_row_still_shows_later_changes() {
    let app = App::start();
    let name = app.name_at(0);
    let shown = || {
        app.row(&name)
            .expect("the row is shown")
            .query_descendants()
            .match_type_name("CheckBox")
            .find_first()
            .and_then(|tick| tick.accessible_checked())
    };
    let tick = app
        .row(&name)
        .expect("the row is shown")
        .query_descendants()
        .match_type_name("CheckBox")
        .find_first()
        .expect("a tick box");
    app.click(&tick);
    assert_eq!(app.ticked(), vec![0]);
    assert_eq!(shown(), Some(true));
    app.press(" ");
    assert!(app.ticked().is_empty());
    assert_eq!(shown(), Some(false));
}

#[test]
fn the_filter_menu_works_from_the_keyboard() {
    let app = App::start();
    app.press_with(Key::Control, "f");
    app.press(Key::Tab);
    app.press(Key::Return);
    assert!(app.window.get_filter_menu_shown());
    app.press(Key::DownArrow);
    app.press(Key::Return);
    assert!(app.window.get_filter_steam());
    app.press(Key::Escape);
    assert!(!app.window.get_filter_menu_shown());
    app.press(" ");
    assert!(
        app.window.get_filter_menu_shown(),
        "the focus went back to the Filter button"
    );
}

#[test]
fn review_keeps_the_focus_and_gives_it_back() {
    let app = App::start();
    app.tab_to_list();
    app.press(" ");
    app.press_with(Key::Control, Key::Return);
    for _ in 0..30 {
        app.press(Key::Tab);
        assert!(!app.window.get_list_active(), "Tab stays in Review");
    }
    app.press(Key::Escape);
    assert!(!app.window.get_review_shown());
    assert!(app.window.get_list_active());
}

#[test]
fn ticking_to_finished_needs_no_mouse() {
    let app = App::start();
    // PrintHub leaves things behind, and Lumen always fails.
    for name in ["printhub", "lumen photo"] {
        app.press_with(Key::Control, "f");
        app.press_with(Key::Control, "a");
        app.type_text(name);
        app.tab_to_list();
        app.press(" ");
    }
    app.press_with(Key::Control, Key::Return);
    // One remove button per item, the switch, Back, then Run.
    let items = app.window.get_uninstall_items().row_count()
        + app.window.get_recycle_items().row_count()
        + app.window.get_permanent_items().row_count();
    for _ in 0..items + 3 {
        app.press(Key::Tab);
    }
    app.press(Key::Return);
    assert!(app.window.get_run_shown());
    for _ in 0..600 {
        if app.window.get_finished_shown() {
            break;
        }
        app.settle();
    }
    assert!(app.window.get_finished_shown());
    let ticked = |app: &App| {
        app.window
            .get_finished_leftovers()
            .iter()
            .filter(|item| item.selected)
            .count()
    };
    let before = ticked(&app);
    // The failed app's button comes first, then the leftovers.
    app.press(Key::Tab);
    app.press(Key::Tab);
    app.press(" ");
    assert_eq!(ticked(&app), before - 1, "Space unticks a leftover");
}

/// Export in demo mode says it is not available, by mouse and
/// by keyboard, and never opens a dialog.
#[test]
fn export_in_demo_says_it_is_not_available_by_mouse_and_keyboard() {
    let app = App::start();
    assert!(app.window.get_export_enabled());
    let button = ElementHandle::find_by_accessible_label(&app.window, "Export list")
        .next()
        .expect("the Export list button");
    app.click(&button);
    assert_eq!(
        app.window.get_export_note().as_str(),
        "Export is not available in demo mode."
    );
    app.window.set_export_note("".into());
    // Tab from the page: search, Filter, Scan again, Export.
    for _ in 0..4 {
        app.press(Key::Tab);
    }
    app.press(Key::Return);
    assert_eq!(
        app.window.get_export_note().as_str(),
        "Export is not available in demo mode."
    );
}

/// Layers must sit inside the window, not collapse or slide off it.
#[test]
fn the_menu_and_review_are_drawn_inside_the_window() {
    let app = App::start();
    app.press(Key::DownArrow);
    app.press(" ");
    app.window.set_filter_menu_shown(true);
    app.settle();
    // The menu ends 32 px from the right edge, under the Filter
    // button; its second row is "Steam games".
    let position = slint::LogicalPosition::new(1000.0, 104.0);
    let button = PointerEventButton::Left;
    let window = app.window.window();
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    app.settle();
    assert!(app.window.get_filter_steam());
    app.press(Key::Escape);

    app.press_with(Key::Control, Key::Return);
    let sheet = ElementHandle::find_by_element_type_name(&app.window, "ReviewSheet")
        .next()
        .expect("the sheet");
    assert!(sheet.size().width > 900.0, "{:?}", sheet.size());
    assert!(sheet.size().height > 600.0, "{:?}", sheet.size());
}

// ---- The real Run view, clicked and keyed ----

use crate::RunRowState;
use crate::real_run_tests::{
    SECOND, Setup, act, drain, one_app_setup, registry_app, run_item, start_run, wait_finished,
    wait_run,
};
use upkeepme_core::app::RegistryHive;

fn button(window: &MainWindow, text: &str) -> ElementHandle {
    ElementHandle::find_by_accessible_label(window, text)
        .next()
        .unwrap_or_else(|| panic!("the {text} button is shown"))
}

fn click_button(setup: &Setup, text: &str) {
    // Let the row's height animation finish and the rows be
    // created, so the button's geometry is where it is drawn.
    for _ in 0..4 {
        mock_elapsed_time(Duration::from_millis(100));
        let _ = ElementHandle::find_by_element_type_name(&setup.window, "RunRow").count();
        drain(setup);
    }
    let handle = button(&setup.window, text);
    handle.mock_single_click(PointerEventButton::Left);
    drain(setup);
    mock_elapsed_time(Duration::from_millis(10));
}

fn key(setup: &Setup, text: SharedString) {
    setup
        .window
        .window()
        .dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    setup
        .window
        .window()
        .dispatch_event(WindowEvent::KeyReleased { text });
    drain(setup);
}

fn two_app_setup() -> Setup {
    use crate::real_run_tests::PcState;
    // Long enough in real time (one pretend wait is one real
    // millisecond) to click the buttons between apps.
    let mut slow = act(0, &[("a", Duration::from_secs(120))]);
    slow.ends = Duration::from_secs(120);
    let mut slow_b = act(0, &[("b", Duration::from_secs(120))]);
    slow_b.ends = Duration::from_secs(120);
    let pc = PcState::new()
        .with_command("a", r"C:\a\un.exe /S")
        .with_command("b", r"C:\b\un.exe /S")
        .with_act("a", slow)
        .with_act("b", slow_b);
    crate::real_run_tests::start_setup(
        vec![
            registry_app("a", "Alpha", RegistryHive::CurrentUser),
            registry_app("b", "Beta", RegistryHive::CurrentUser),
        ],
        Vec::new(),
        Vec::new(),
        pc,
    )
}

/// Clicking Pause asks the controls to pause, clicking it
/// again unpauses, and clicking Stop stops after this app.
#[test]
fn real_run_pause_and_stop_buttons_reach_the_controls() {
    let setup = two_app_setup();
    start_run(&setup, &["Alpha", "Beta"]);
    click_button(&setup, "Pause after this one");
    assert!(setup.window.get_run_status().pause_asked);
    click_button(&setup, "Do not pause");
    assert!(!setup.window.get_run_status().pause_asked);

    wait_run(&setup, "Alpha to be removing", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    click_button(&setup, "Stop");
    assert!(setup.window.get_run_status().stopping);
    wait_finished(&setup);
    assert_eq!(
        run_item(&setup.window, "Alpha").state,
        RunRowState::Done,
        "the current app finishes"
    );
    assert_eq!(
        run_item(&setup.window, "Beta").state,
        RunRowState::Skipped,
        "the next app is not started"
    );
    assert_eq!(run_item(&setup.window, "Beta").word.as_str(), "Not started");
}

/// The keyboard reaches the footer: Tab to Pause, Space asks
/// for a pause after this one.
#[test]
fn real_run_pause_works_from_the_keyboard() {
    let setup = two_app_setup();
    start_run(&setup, &["Alpha", "Beta"]);
    for _ in 0..12 {
        key(&setup, Key::Tab.into());
        if setup.window.get_run_status().pause_asked {
            break;
        }
        key(&setup, " ".into());
        if setup.window.get_run_status().pause_asked {
            break;
        }
    }
    // Tabbing through the footer pauses only from the Pause
    // button; a Stop click would have ended the run instead.
    assert!(
        setup.window.get_run_status().pause_asked,
        "Tab and Space reached Pause"
    );
    assert!(!setup.window.get_run_status().stopping);
}

/// Clicking Keep waiting clears the stuck notice, and the
/// next Skip click goes on without waiting.
#[test]
fn real_run_stuck_buttons_click_through_to_the_controls() {
    let mut act = act(0, &[]);
    act.idle = true;
    act.ends = crate::real_run_tests::NEVER;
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
    click_button(&setup, "Keep waiting");
    wait_run(&setup, "Alpha to go on", |window| {
        run_item(window, "Alpha").state == RunRowState::Removing
    });
    wait_run(&setup, "Alpha to look stuck again", |window| {
        run_item(window, "Alpha").state == RunRowState::Stuck
    });
    click_button(&setup, "Skip");
    wait_finished(&setup);
    assert_eq!(run_item(&setup.window, "Alpha").state, RunRowState::Skipped);
    assert_eq!(setup.pc.end_calls(), 0, "Skip does not end it");
}

/// Clicking End it ends the stuck app.
#[test]
fn real_run_end_button_clicks_through_to_the_controls() {
    let mut act = act(0, &[]);
    act.idle = true;
    act.ends = crate::real_run_tests::NEVER;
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
    click_button(&setup, "End it");
    wait_finished(&setup);
    assert_eq!(run_item(&setup.window, "Alpha").state, RunRowState::Failed);
    assert_eq!(run_item(&setup.window, "Alpha").word.as_str(), "Ended");
    assert_eq!(setup.pc.end_calls(), 1);
}

/// Clicking Finished's "Try with its own window" opens the
/// Review sheet with only that app, and starts nothing.
#[test]
fn real_finished_try_window_button_opens_the_review_sheet() {
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act(0, &[]),
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Finished to show", |window| {
        window.get_finished_shown()
    });
    click_button(&setup, "Alpha Try with its own window");
    wait_run(&setup, "the try-window sheet", |window| {
        window.get_review_shown()
            && !window.get_review_checking()
            && window.get_uninstall_items().row_count() == 1
    });
    assert!(!setup.review.run_active());
    assert_eq!(setup.pc.started().len(), 1, "the click started nothing");
}

/// Clicking Finished's Finish closes the screen, with no
/// leftovers and no Remove button to deal with.
#[test]
fn real_finished_finish_button_closes_the_screen() {
    let setup = one_app_setup(
        "a",
        "Alpha",
        RegistryHive::CurrentUser,
        r"C:\a\un.exe /S",
        act(0, &[("a", SECOND)]),
    );
    start_run(&setup, &["Alpha"]);
    wait_run(&setup, "Finished to show", |window| {
        window.get_finished_shown()
    });
    assert_eq!(setup.window.get_finished_leftovers().row_count(), 0);
    click_button(&setup, "Finish");
    assert!(!setup.window.get_finished_shown());
}
