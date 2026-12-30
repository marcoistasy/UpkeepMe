mod demo_apps;
mod demo_review;
mod demo_run;
#[cfg(test)]
mod keyboard_tests;

use demo_apps::AppsController;
use demo_review::ReviewController;
use demo_run::RunController;
use slint::ComponentHandle;

slint::include_modules!();

fn main() -> Result<(), slint::PlatformError> {
    let demo = std::env::args().any(|arg| arg == "--demo");
    let window = MainWindow::new()?;

    window.set_demo_mode(demo);
    window.set_tray_mode(false);

    // The theme follows Windows by default. In demo mode the flag
    // never touches the real system, so the palette is left light
    // and the viewer JSON drives dark/light screenshots instead.
    let dark = if demo {
        false
    } else {
        platform::windows_dark_mode().unwrap_or(false)
    };
    window.set_dark_mode(dark);

    if demo {
        wire_demo(&window);
    }

    window.show()?;
    apply_title_bar(&window, dark);
    window.run()
}

/// Wires the demo controller. Every handler holds a `Weak` to the
/// window, so the callbacks never keep the window alive; if the
/// window is gone the handler is a no-op.
fn wire_demo(window: &MainWindow) {
    let weak = window.as_weak();
    let controller = std::rc::Rc::new(std::cell::RefCell::new(AppsController::new()));
    let review = std::rc::Rc::new(std::cell::RefCell::new(ReviewController::new()));
    let run = std::rc::Rc::new(std::cell::RefCell::new(RunController::new()));
    controller.borrow().refresh(window);
    refresh_tray(window, &controller, &review);
    // The Review sheet's models come from the current selection,
    // even before it is opened, so --load-data-free demo runs and
    // screenshot flows see the same data.
    review.borrow().refresh(&controller.borrow(), window);
    // The Run view and Finished screen are likewise built up front;
    // they only show when the user starts a run.
    run.borrow().refresh(window);

    macro_rules! wire_mut {
        ($method:ident, $call:expr) => {{
            let controller = controller.clone();
            let weak = weak.clone();
            window.$method(move || {
                if let Some(window) = weak.upgrade() {
                    $call(&mut controller.borrow_mut(), &window);
                }
            })
        }};
    }

    let rescan_controller = controller.clone();
    let rescan_review = review.clone();
    let rescan_weak = weak.clone();
    window.on_rescan_requested(move || {
        if let Some(window) = rescan_weak.upgrade() {
            rescan_controller.borrow_mut().on_rescan_requested(&window);
            rescan_review
                .borrow()
                .refresh(&rescan_controller.borrow(), &window);
        }
    });
    let filter_controller = controller.clone();
    let filter_review = review.clone();
    let filter_weak = weak.clone();
    window.on_filter_changed(move || {
        if let Some(window) = filter_weak.upgrade() {
            filter_controller.borrow_mut().on_filter_changed(&window);
            filter_review
                .borrow()
                .refresh(&filter_controller.borrow(), &window);
        }
    });
    let select_all_controller = controller.clone();
    let select_all_review = review.clone();
    let select_all_weak = weak.clone();
    window.on_select_all_requested(move || {
        if let Some(window) = select_all_weak.upgrade() {
            select_all_controller.borrow_mut().on_select_all(&window);
            refresh_tray(&window, &select_all_controller, &select_all_review);
            select_all_review
                .borrow()
                .refresh(&select_all_controller.borrow(), &window);
        }
    });
    let invert_controller = controller.clone();
    let invert_review = review.clone();
    let invert_weak = weak.clone();
    window.on_invert_requested(move || {
        if let Some(window) = invert_weak.upgrade() {
            invert_controller.borrow_mut().on_invert(&window);
            refresh_tray(&window, &invert_controller, &invert_review);
            invert_review
                .borrow()
                .refresh(&invert_controller.borrow(), &window);
        }
    });
    let clear_controller = controller.clone();
    let clear_review = review.clone();
    let clear_weak = weak.clone();
    window.on_clear_requested(move || {
        if let Some(window) = clear_weak.upgrade() {
            clear_controller.borrow_mut().on_clear(&window);
            refresh_tray(&window, &clear_controller, &clear_review);
        }
    });
    wire_mut!(
        on_details_closed,
        |controller: &mut AppsController, window: &MainWindow| {
            controller.on_details_closed(window);
        }
    );

    let toggle_controller = controller.clone();
    let toggle_review = review.clone();
    let toggle_weak = weak.clone();
    window.on_toggle_requested(move |index| {
        if let Some(window) = toggle_weak.upgrade() {
            toggle_controller.borrow_mut().on_toggle(index, &window);
            refresh_tray(&window, &toggle_controller, &toggle_review);
            toggle_review
                .borrow()
                .refresh(&toggle_controller.borrow(), &window);
        }
    });

    let range_controller = controller.clone();
    let range_review = review.clone();
    let range_weak = weak.clone();
    window.on_range_requested(move |to| {
        if let Some(window) = range_weak.upgrade() {
            range_controller.borrow_mut().on_range(to, &window);
            refresh_tray(&window, &range_controller, &range_review);
            range_review
                .borrow()
                .refresh(&range_controller.borrow(), &window);
        }
    });

    let sort_controller = controller.clone();
    let sort_weak = weak.clone();
    window.on_sort_requested(move |key| {
        if let Some(window) = sort_weak.upgrade() {
            sort_controller.borrow_mut().on_sort_requested(key, &window);
        }
    });

    let cursor_controller = controller.clone();
    let cursor_weak = weak.clone();
    window.on_cursor_moved(move |index| {
        if let Some(window) = cursor_weak.upgrade() {
            cursor_controller
                .borrow_mut()
                .on_cursor_moved(index, &window);
        }
    });

    let search_controller = controller.clone();
    let search_weak = weak.clone();
    window.on_search_changed(move |_| {
        if let Some(window) = search_weak.upgrade() {
            search_controller.borrow_mut().on_search_changed(&window);
        }
    });

    let details_controller = controller.clone();
    let details_weak = weak.clone();
    window.on_details_requested(move |index| {
        if let Some(window) = details_weak.upgrade() {
            details_controller.borrow().on_details(index, &window);
        }
    });

    let tray_controller = controller.clone();
    let tray_review = review.clone();
    let tray_weak = weak.clone();
    window.on_tray_summary_requested(move || {
        if let Some(window) = tray_weak.upgrade() {
            refresh_tray(&window, &tray_controller, &tray_review);
        }
    });

    let admin_weak = weak.clone();
    window.on_admin_required(move || {
        if let Some(window) = admin_weak.upgrade() {
            window.set_scan_state(6);
        }
    });

    let open_controller = controller.clone();
    let open_review = review.clone();
    let review_weak = weak.clone();
    window.on_review_requested(move || {
        if let Some(window) = review_weak.upgrade() {
            refresh_tray(&window, &open_controller, &open_review);
            open_review
                .borrow()
                .on_open(&open_controller.borrow(), &window);
        }
    });

    let remove_controller = controller.clone();
    let remove_review = review.clone();
    let remove_weak = weak.clone();
    window.on_remove_review_item(move |id| {
        if let Some(window) = remove_weak.upgrade() {
            remove_review
                .borrow_mut()
                .on_remove(id, &mut remove_controller.borrow_mut(), &window);
            refresh_tray(&window, &remove_controller, &remove_review);
        }
    });

    // The Review run button starts the demo run: the sheet closes
    // and the Run view takes its place, driven by the Slint
    // Timer. Nothing here uninstalls anything, touches files or
    // starts processes.
    let run_start = run.clone();
    let run_weak = weak.clone();
    window.on_review_run_requested(move || {
        if let Some(window) = run_weak.upgrade() {
            run_start.borrow().on_start(&window);
        }
    });

    let run_finish = run.clone();
    let run_finish_weak = weak.clone();
    window.on_run_finished_requested(move || {
        if let Some(window) = run_finish_weak.upgrade() {
            run_finish.borrow_mut().on_finished(&window);
        }
    });

    let run_stop = run.clone();
    let run_stop_weak = weak.clone();
    window.on_run_stop_requested(move || {
        if let Some(window) = run_stop_weak.upgrade() {
            run_stop.borrow_mut().on_stop(&window);
        }
    });

    // Stuck-row and footer decisions: the Slint view already
    // applied the demo script's state change; these are no-ops in
    // demo mode, recorded here for the Phase 4 runner.
    let noop_run = run.clone();
    let noop_run_weak = weak.clone();
    window.on_run_pause_after_requested(move |_| {
        if noop_run_weak.upgrade().is_some() {
            noop_run.borrow().on_pause_after();
        }
    });
    let noop_run = run.clone();
    let noop_run_weak = weak.clone();
    window.on_run_try_window_requested(move |_| {
        if noop_run_weak.upgrade().is_some() {
            noop_run.borrow().on_try_window();
        }
    });
    let noop_run = run.clone();
    let noop_run_weak = weak.clone();
    window.on_run_keep_waiting_requested(move |_| {
        if noop_run_weak.upgrade().is_some() {
            noop_run.borrow().on_keep_waiting();
        }
    });
    let noop_run = run.clone();
    let noop_run_weak = weak.clone();
    window.on_run_skip_requested(move |_| {
        if noop_run_weak.upgrade().is_some() {
            noop_run.borrow().on_skip();
        }
    });
    let noop_run = run.clone();
    let noop_run_weak = weak.clone();
    window.on_run_end_requested(move |_| {
        if noop_run_weak.upgrade().is_some() {
            noop_run.borrow().on_end();
        }
    });

    let finished_toggle = run.clone();
    let finished_toggle_weak = weak.clone();
    window.on_finished_toggle_leftover_requested(move |index| {
        if let Some(window) = finished_toggle_weak.upgrade() {
            finished_toggle
                .borrow_mut()
                .on_toggle_leftover(index, &window);
        }
    });

    let finished_noop = run.clone();
    let finished_noop_weak = weak.clone();
    window.on_finished_remove_leftovers_requested(move || {
        if finished_noop_weak.upgrade().is_some() {
            finished_noop.borrow().on_remove_leftovers();
        }
    });
    let finished_noop = run.clone();
    let finished_noop_weak = weak.clone();
    window.on_finished_leave_requested(move || {
        if finished_noop_weak.upgrade().is_some() {
            finished_noop.borrow().on_leave();
        }
    });
    let finished_noop = run.clone();
    let finished_noop_weak = weak.clone();
    window.on_finished_try_window_requested(move |_| {
        if finished_noop_weak.upgrade().is_some() {
            finished_noop.borrow().on_try_window();
        }
    });

    let cleared_weak = weak.clone();
    let cleared_controller = controller.clone();
    let cleared_review = review.clone();
    window.on_tray_cleared(move || {
        if let Some(window) = cleared_weak.upgrade() {
            cleared_controller.borrow_mut().on_clear(&window);
            cleared_review.borrow_mut().clear_extras();
            refresh_tray(&window, &cleared_controller, &cleared_review);
        }
    });
}

/// Pushes the tray summary (count, total size, breakdown) from the
/// current Apps selection plus the Review extras, and shows the
/// tray only when something is selected. Demo data only.
fn refresh_tray(
    window: &MainWindow,
    controller: &std::rc::Rc<std::cell::RefCell<AppsController>>,
    review: &std::rc::Rc<std::cell::RefCell<ReviewController>>,
) {
    let apps = controller.borrow();
    let extras = review.borrow();
    let apps_count = apps.selected_count();
    let extras_count = extras.extra_count();
    let total = if apps_count == 0 && extras_count == 0 {
        "0 GB".to_string()
    } else {
        upkeepme_core::demo::format_size(apps.selected_size_bytes() + extras.extra_size_bytes())
    };
    let mut parts: Vec<String> = Vec::new();
    if apps_count > 0 {
        parts.push(format!(
            "{} app{}",
            apps_count,
            if apps_count == 1 { "" } else { "s" }
        ));
    }
    let (files, caches) = extras.extra_kind_counts();
    if caches > 0 {
        parts.push(format!(
            "{} cache{}",
            caches,
            if caches == 1 { "" } else { "s" }
        ));
    }
    if files > 0 {
        parts.push(format!(
            "{} file{}",
            files,
            if files == 1 { "" } else { "s" }
        ));
    }
    window.set_tray_count_text((apps_count + extras_count).to_string().into());
    window.set_tray_size_text(total.into());
    window.set_tray_breakdown_text(parts.join(", ").into());
    window.set_tray_mode(apps_count + extras_count > 0);
}

/// Sets the native title bar dark with the theme. The handle only
/// becomes available after the window is shown, so this runs after
/// `show()`. A missing handle leaves the system title bar, which is
/// still usable.
fn apply_title_bar(window: &MainWindow, dark: bool) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    if let Ok(handle) = window.window().window_handle().window_handle()
        && let RawWindowHandle::Win32(win32) = handle.as_raw()
    {
        // raw-window-handle 0.6 stores the HWND as a NonZero<isize>;
        // HWND is an opaque pointer, so the address is the same.
        let hwnd = windows::Win32::Foundation::HWND(win32.hwnd.get() as *mut std::ffi::c_void);
        platform::set_title_bar_dark(hwnd, dark);
    }
}
