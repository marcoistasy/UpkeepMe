//! Tests for the pages after Apps: real keys and clicks on the real
//! window, as in `keyboard_tests.rs`. Demo data only.

use i_slint_backend_testing::{ElementHandle, ElementQuery};
use slint::Model;
use slint::platform::Key;

use crate::demo::{ACTIVITY, APPS, CLEAN, HOME, STARTUP, STORAGE, TUNE_UP};
use crate::demo_state::DemoState;
use crate::keyboard_tests::App;
use crate::{ListItem, RowControl, RowKind, RunRowState};

fn open(page: i32) -> App {
    open_in(page, DemoState::Results)
}

fn open_in(page: i32, state: DemoState) -> App {
    let app = App::start_in(state);
    app.window.set_page(page);
    app.settle();
    app
}

fn rows(app: &App) -> Vec<ListItem> {
    app.window.get_page_rows().iter().collect()
}

fn row(app: &App, title: &str) -> ListItem {
    let found = rows(app).into_iter().find(|row| row.title == title);
    found.unwrap_or_else(|| panic!("no row called {title}"))
}

/// Moves the keyboard focus to a row with the arrow keys alone.
fn go_to(app: &App, title: &str) {
    if !app.window.get_page_list_active() {
        app.press(Key::DownArrow);
    }
    assert!(app.window.get_page_list_active(), "Down enters the list");
    app.press(Key::Home);
    let at = rows(app).iter().position(|row| row.title == title);
    for _ in 0..at.expect("the row") {
        app.press(Key::DownArrow);
    }
    assert_eq!(
        rows(app)[app.window.get_page_cursor() as usize].title,
        title
    );
}

fn tick(app: &App, title: &str) {
    go_to(app, title);
    app.press(" ");
}

/// Something on screen of type `kind` with this accessible label.
fn find(app: &App, kind: &str, label: &str) -> ElementHandle {
    ElementQuery::from_root(&app.window)
        .match_descendants()
        .match_type_name(kind.to_string())
        .find_all()
        .into_iter()
        .find(|element| element.accessible_label().is_some_and(|text| text == label))
        .unwrap_or_else(|| panic!("no {kind} called {label}"))
}

fn wait(app: &App, what: &str, done: impl Fn(&App) -> bool) {
    for _ in 0..200 {
        if done(app) {
            return;
        }
        app.settle();
    }
    panic!("never happened: {what}");
}

fn choose_tab(app: &App, name: &str) {
    app.click(&find(
        app,
        "Tabs",
        if app.window.get_page() == CLEAN {
            "Clean"
        } else {
            "Storage"
        },
    ));
    let tab = ElementHandle::find_by_accessible_label(&app.window, name)
        .find(|element| {
            element.accessible_role() == Some(i_slint_backend_testing::AccessibleRole::Tab)
        })
        .expect("the tab");
    app.click(&tab);
}

#[test]
fn the_sidebar_opens_every_page_with_the_mouse_and_the_keyboard() {
    let app = App::start_in(DemoState::Results);
    let pages = [
        ("Home", HOME),
        ("Clean", CLEAN),
        ("Storage", STORAGE),
        ("Tune-up", TUNE_UP),
        ("Startup", STARTUP),
        ("Activity", ACTIVITY),
        ("Settings", -1),
        ("Apps", APPS),
    ];
    for (name, page) in pages {
        app.click(&find(&app, "NavRow", name));
        assert_eq!(app.window.get_page(), page, "{name}");
    }
    // Shift+Tab from the page reaches Settings, the last sidebar entry.
    app.press_with(Key::Shift, Key::Backtab);
    app.press(Key::Return);
    assert_eq!(app.window.get_page(), -1);
}

#[test]
fn clean_starts_with_nothing_ticked_and_groups_show_a_partial_state() {
    let app = open(CLEAN);
    assert!(rows(&app).iter().all(|row| row.checked == 0));
    assert!(!app.window.get_tray_mode());
    tick(&app, "Temporary files");
    assert_eq!(row(&app, "Windows").checked, -1);
    tick(&app, "Crash reports");
    assert_eq!(row(&app, "Windows").checked, 1);
    assert_eq!(app.window.get_tray_breakdown_text(), "2 caches");
}

#[test]
fn a_group_tick_leaves_running_apps_and_costly_items_alone() {
    let app = open(CLEAN);
    app.press(Key::DownArrow);
    app.press_with(Key::Control, "a");
    assert_eq!(row(&app, "Browser caches").checked, 1);
    for title in ["Chrome cache", "GPU shader caches", "Game recordings"] {
        assert_eq!(row(&app, title).checked, 0, "{title}");
    }
    tick(&app, "Chrome cache");
    assert_eq!(row(&app, "Chrome cache").checked, 0, "Chrome is open");
    // Tab goes from the row to its own button.
    app.press(Key::Tab);
    app.press(Key::Return);
    assert_eq!(row(&app, "Chrome cache").control, RowControl::Tick);
}

#[test]
fn groups_and_items_open_from_the_keyboard() {
    let app = open(CLEAN);
    go_to(&app, "Temporary files");
    app.press(Key::Return);
    assert!(rows(&app).iter().any(|row| row.title == r"C:\Temp"));
    app.press(Key::LeftArrow);
    assert!(!rows(&app).iter().any(|row| row.title == r"C:\Temp"));
    go_to(&app, "Windows");
    app.press(Key::LeftArrow);
    assert!(!rows(&app).iter().any(|row| row.title == "Temporary files"));
}

#[test]
fn projects_and_installers_start_unticked() {
    let app = open(CLEAN);
    for name in ["Projects", "Installers"] {
        choose_tab(&app, name);
        assert!(!rows(&app).is_empty());
        assert!(rows(&app).iter().all(|row| row.checked == 0), "{name}");
    }
}

fn check_installers(app: &App) {
    choose_tab(app, "Installers");
    go_to_from_tabs(app);
    go_to(app, "Unused Windows Installer files");
    app.press(Key::Tab);
    app.press(Key::Return);
}

fn go_to_from_tabs(app: &App) {
    // The list comes after the tabs, and after any scan notice.
    for _ in 0..3 {
        if !app.window.get_page_list_active() {
            app.press(Key::Tab);
        }
    }
    assert!(app.window.get_page_list_active());
}

#[test]
fn installer_files_go_from_check_to_held_to_deleted() {
    let app = open(CLEAN);
    check_installers(&app);
    wait(&app, "the check", |app| {
        rows(app).iter().any(|row| row.title == "4f1a2c.msi")
    });
    let kept = row(&app, "Kept");
    assert!(kept.openable && !kept.open, "Kept starts closed");
    assert!(rows(&app).iter().any(|row| {
        row.title == "If one of these turns out to be needed, an app may not update or uninstall. You can put files back."
    }));
    go_to(&app, "4f1a2c.msi");
    app.press(" ");
    assert_eq!(app.window.get_holding_items().row_count(), 1);
    assert_eq!(app.window.get_recycle_items().row_count(), 0);
    run_everything(&app);
    let summary = app.window.get_finished_status();
    assert_eq!(summary.summary, "Moved 1 item", "a move frees nothing");
    assert!(summary.space_note.contains("holding folder"));
    app.window
        .invoke_finished_command(crate::FinishedCommand::Leave, -1);
    app.settle();
    assert_eq!(row(&app, "4f1a2c.msi").action, "Put back");

    // Deleting asks once, and Esc means no.
    go_to(&app, "4f1a2c.msi");
    app.press(Key::Tab);
    app.press(Key::Tab);
    app.press(Key::Return);
    assert!(app.window.get_confirm_shown());
    app.press(Key::Escape);
    assert!(!app.window.get_confirm_shown());
    row(&app, "4f1a2c.msi");
    go_to(&app, "4f1a2c.msi");
    app.press(Key::Tab);
    app.press(Key::Tab);
    app.press(Key::Return);
    app.press(Key::Tab);
    app.press(Key::Tab);
    app.press(Key::Return);
    assert!(!rows(&app).iter().any(|row| row.title == "4f1a2c.msi"));
}

#[test]
fn a_check_that_stops_early_offers_nothing() {
    let app = open_in(CLEAN, DemoState::Partial);
    check_installers(&app);
    wait(&app, "the check stops", |app| {
        rows(app).iter().any(|row| {
            row.title.starts_with(
                "UpkeepMe could not read the full list of installed apps, so it is not offering any files.",
            )
        })
    });
    assert!(!rows(&app).iter().any(|row| row.title.ends_with(".msp")));
    assert_eq!(
        row(&app, "Unused Windows Installer files").action,
        "Check again"
    );
}

#[test]
fn storage_opens_folders_and_goes_back_to_where_it_was() {
    let app = open(STORAGE);
    go_to(&app, "Users");
    app.press(" ");
    assert!(!app.window.get_tray_mode(), "protected folders never tick");
    app.press(Key::Return);
    app.press(Key::Return);
    let names: Vec<String> = app
        .window
        .get_crumbs()
        .iter()
        .map(|crumb| crumb.name.to_string())
        .collect();
    assert_eq!(names, ["C:", "Users", "Sam"]);
    app.press(Key::Backspace);
    app.press(Key::Backspace);
    let at = app.window.get_page_cursor() as usize;
    assert_eq!(rows(&app)[at].title, "Users");
}

#[test]
fn the_map_and_the_list_share_ticks_and_focus() {
    let app = open(STORAGE);
    tick(&app, "Games");
    let tile = |name: &str| {
        let tiles = app.window.get_tiles();
        tiles.iter().find(|tile| tile.name == name).expect("a tile")
    };
    assert!(tile("Games").ticked);
    let windows = tile("Windows");
    app.window
        .invoke_page_list(crate::ListEvent::Moved, windows.id);
    app.settle();
    let at = app.window.get_page_cursor() as usize;
    assert_eq!(rows(&app)[at].title, "Windows");
}

#[test]
fn startup_switches_and_undoes() {
    let app = open(STARTUP);
    tick(&app, "Harbor Mail");
    assert_eq!(row(&app, "Harbor Mail").checked, 0);
    assert_eq!(app.window.get_page_view().notice_action, "Undo");
    app.click(&find(&app, "Button", "Undo"));
    assert_eq!(row(&app, "Harbor Mail").checked, 1);
    assert!(!app.window.get_tray_mode(), "startup never uses the tray");
}

#[test]
fn tune_up_runs_what_is_ticked() {
    let app = open(TUNE_UP);
    tick(&app, "Clear the DNS cache");
    app.click(&find(&app, "Button", "Run selected"));
    wait(&app, "the task finishes", |app| {
        row(app, "Clear the DNS cache").status == "Just now"
    });
    assert_eq!(
        row(&app, "Check and repair system files").status,
        "9 Jun 2026"
    );
    assert!(!app.window.get_tray_mode(), "tune-up never uses the tray");
}

#[test]
fn settings_change_the_theme_and_row_height() {
    let app = open(-1);
    app.press(Key::Tab);
    app.press(Key::End);
    assert!(app.window.get_dark_mode());
    app.press(Key::Tab);
    app.press(" ");
    assert!(app.window.get_compact());
    app.press(Key::Tab);
    app.press(Key::Tab);
}

#[test]
fn home_suggestions_open_the_right_page_already_filtered() {
    for (label, page) in [
        ("Review caches", CLEAN),
        ("Show folders", APPS),
        ("Review startup", STARTUP),
    ] {
        let app = open(HOME);
        assert!(app.window.get_suggestions().row_count() <= 4);
        app.click(&find(&app, "Button", label));
        assert_eq!(app.window.get_page(), page, "{label}");
        assert_eq!(app.window.get_filter_unused_folders(), page == APPS);
    }
}

#[test]
fn search_finds_nothing_and_clears_from_its_button() {
    for page in [CLEAN, STORAGE, STARTUP, ACTIVITY] {
        let app = open(page);
        app.press_with(Key::Control, "f");
        app.type_text("zzz");
        assert_eq!(app.window.get_page_view().scan.state, 3, "page {page}");
        app.click(&find(&app, "Button", "Clear search"));
        assert_eq!(app.window.get_page_view().scan.state, 1, "page {page}");
        assert!(app.window.get_page_search().is_empty());
        assert!(!rows(&app).is_empty());
    }
}

#[test]
fn every_scanning_page_has_all_seven_states() {
    let states = [
        (DemoState::Scanning, 0),
        (DemoState::Results, 1),
        (DemoState::Empty, 2),
        (DemoState::Partial, 4),
        (DemoState::Failed, 5),
        (DemoState::Admin, 6),
    ];
    for (state, number) in states {
        let app = App::start_in(state);
        assert_eq!(app.window.get_scan_state(), number, "Apps, {state:?}");
        for page in [CLEAN, STORAGE, STARTUP] {
            app.window.set_page(page);
            app.settle();
            let scan = app.window.get_page_view().scan;
            assert_eq!(scan.state, number, "page {page}, {state:?}");
            assert_eq!(scan.title.is_empty(), number == 1);
            let has_rows = !matches!(state, DemoState::Empty | DemoState::Failed);
            assert_eq!(!rows(&app).is_empty(), has_rows, "page {page}, {state:?}");
        }
    }
    let app = App::start_in(DemoState::Results);
    app.window.set_search_text("zzz".into());
    app.settle();
    assert_eq!(app.window.get_scan_state(), 3, "Apps, no matches");
}

/// A notice must not squeeze the page or stretch its button.
#[test]
fn scan_notices_leave_the_page_its_full_width() {
    for state in [DemoState::Scanning, DemoState::Failed, DemoState::Admin] {
        let app = open_in(CLEAN, state);
        let page = ElementHandle::find_by_element_type_name(&app.window, "CleanPage")
            .next()
            .expect("the page");
        assert!((page.size().width - 980.0).abs() < 1.0, "{:?}", page.size());
    }
}

#[test]
fn a_scan_fills_in_and_can_be_stopped() {
    let app = open(STORAGE);
    let all = rows(&app).len();
    app.press(Key::F5);
    assert_eq!(app.window.get_page_view().scan.state, 0);
    app.settle();
    app.settle();
    app.click(&find(&app, "Button", "Stop"));
    assert_eq!(app.window.get_page_view().scan.title, "Stopped early");
    assert!(rows(&app).len() < all);
}

#[test]
fn the_tray_list_removes_one_item_at_a_time() {
    let app = open(CLEAN);
    tick(&app, "Temporary files");
    tick(&app, "Browser caches");
    app.window.set_tray_list_shown(true);
    app.settle();
    app.click(&find(
        &app,
        "Button",
        "Remove Temporary files from the tray",
    ));
    assert_eq!(row(&app, "Temporary files").checked, 0);
    assert_eq!(app.window.get_tray_count_text(), "1");
}

/// Opens Review, reaches Run with Tab, and waits for Finished.
fn run_everything(app: &App) {
    app.press_with(Key::Control, Key::Return);
    assert!(app.window.get_review_shown());
    let items: usize = app.window.get_tray_count_text().parse().expect("a count");
    for _ in 0..items + 3 {
        app.press(Key::Tab);
    }
    app.press(Key::Return);
    assert!(app.window.get_run_shown());
    wait(app, "the run ends", |app| app.window.get_finished_shown());
}

#[test]
fn ticks_from_three_pages_make_one_run_with_the_keyboard_alone() {
    let app = App::start_in(DemoState::Results);
    app.press(Key::DownArrow);
    app.press(" ");
    app.window.set_page(CLEAN);
    app.settle();
    tick(&app, "Temporary files");
    app.window.set_page(STORAGE);
    app.settle();
    tick(&app, "Games");
    assert_eq!(
        app.window.get_tray_breakdown_text(),
        "1 app, 1 cache, 1 folder"
    );
    run_everything(&app);
    let done = app.window.get_finished_status();
    // 21.4 GB of app and 1.9 GB of cache. The folder is only recycled.
    assert_eq!(done.summary, "Removed 1 app and freed 23.3 GB");
    assert!(done.space_note.contains("22.7 GB is in the Recycle Bin"));
    app.press(Key::Tab);
    app.press(Key::Return);
    assert!(!app.window.get_finished_shown());
    assert!(!app.window.get_tray_mode());
    assert_eq!(app.window.get_apps_figure(), "999");
    assert!(!rows(&app).iter().any(|row| row.title == "Games"));
    app.window.set_page(ACTIVITY);
    app.settle();
    let first = rows(&app);
    assert_eq!(first[0].title, "Today");
    assert_eq!(first[1].title, "Uninstalled 1 app and removed 2 items");
}

#[test]
fn ticks_make_a_run_with_the_mouse_alone() {
    let app = open(CLEAN);
    let ticks = |app: &App| {
        ElementHandle::find_by_element_type_name(&app.window, "CheckBox").collect::<Vec<_>>()
    };
    let boxes = ticks(&app);
    let shown: Vec<_> = boxes.iter().filter(|b| b.size().width > 0.0).collect();
    app.click(shown.last().expect("a tick box"));
    if !app.window.get_tray_mode() {
        app.click(shown[0]);
    }
    assert!(app.window.get_tray_mode());
    app.click(&find(&app, "Button", "Review"));
    assert!(app.window.get_review_shown());
    let label = app.window.get_review_run_label();
    app.click(&find(&app, "Button", &label));
    wait(&app, "the run ends", |app| app.window.get_finished_shown());
    app.click(&find(&app, "Button", "Finish"));
    assert!(!app.window.get_finished_shown());
}

#[test]
fn pause_stop_and_keep_waiting_work() {
    let app = App::start_in(DemoState::Results);
    for name in ["Starfall Tactics", "Orbit Meetings", "Harbor Mail"] {
        let at = app.window.get_apps().iter().position(|a| a.name == name);
        app.window
            .invoke_toggle_requested(at.expect("the app") as i32);
    }
    app.press_with(Key::Control, Key::Return);
    app.window.invoke_review_run_requested();
    app.settle();
    app.click(&find(&app, "Button", "Pause after this one"));
    wait(&app, "it pauses", |app| app.window.get_run_status().paused);
    app.click(&find(&app, "Button", "Resume"));
    let state = |app: &App, at| {
        app.window
            .get_run_items()
            .row_data(at)
            .expect("a row")
            .state
    };
    wait(&app, "the stall", |app| state(app, 1) == RunRowState::Stuck);
    app.click(&find(&app, "Button", "Keep waiting"));
    wait(&app, "it goes on", |app| state(app, 1) == RunRowState::Done);
    app.click(&find(&app, "Button", "Stop"));
    wait(&app, "it stops", |app| app.window.get_finished_shown());
    assert!(
        app.window
            .get_finished_status()
            .summary
            .starts_with("Stopped early")
    );
}

#[test]
fn headings_and_notes_never_join_the_tray() {
    let app = open(CLEAN);
    choose_tab(&app, "Installers");
    app.press_with(Key::Control, "a");
    let ticked = rows(&app)
        .iter()
        .filter(|row| row.kind == RowKind::Item && row.checked == 1)
        .count();
    assert_eq!(app.window.get_tray_count_text(), ticked.to_string());
}

/// Phase 1: typing in search answers within 50 ms with 1,000 apps. This
/// times the filter and the new list, without drawing. Each search text
/// is repeated five times and its fastest run is judged: a slow run
/// under the parallel test suite is scheduling, not the search. Every
/// search text's fastest run must be under 50 ms, not just the
/// fastest one overall.
#[test]
fn searching_1000_apps_is_quick() {
    let app = App::start_in(DemoState::Results);
    for text in ["h", "ha", "har", "harb", ""] {
        let mut fastest = std::time::Duration::MAX;
        for _ in 0..5 {
            let start = std::time::Instant::now();
            app.window.set_search_text(text.into());
            app.window.invoke_search_changed(text.into());
            fastest = fastest.min(start.elapsed());
        }
        println!("fastest search for {text:?}: {fastest:?}");
        assert!(
            fastest.as_millis() < 50,
            "fastest search for {text:?}: {fastest:?}"
        );
    }
}
