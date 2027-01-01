//! Connecting the real Apps page to the window.

use std::sync::Arc;

use slint::ComponentHandle;

use crate::MainWindow;

use super::RealApps;

/// Connects the real Apps page to the window, the way
/// `demo::wire_apps` does for the demo. Ticking pushes the
/// tray; Review goes to `real_review` when a factory was
/// supplied, and otherwise opens with Run refusing.
pub fn wire(window: &MainWindow, apps: Arc<RealApps>) {
    macro_rules! on {
        ($event:ident, |$a:ident, $w:ident $(, $argument:ident)*| $body:expr) => {{
            let apps_ref = Arc::clone(&apps);
            let weak = window.as_weak();
            window.$event(move |$($argument),*| {
                if let Some($w) = weak.upgrade() {
                    let $w = &$w;
                    let $a = &*apps_ref;
                    $body;
                }
            });
        }};
    }

    // `rescan` takes the `Arc` (it has to hand one to the
    // sink), so it is wired directly, not through `on!`.
    {
        let apps_ref = Arc::clone(&apps);
        let weak = window.as_weak();
        window.on_rescan_requested(move || {
            if let Some(window) = weak.upgrade() {
                apps_ref.rescan(&window);
            }
        });
    }

    on!(on_export_requested, |a, w| a.on_export(w));
    on!(on_filter_changed, |a, w| a.on_filter_changed(w));
    on!(on_search_changed, |a, w, _text| a.on_search_changed(w));
    on!(on_sort_requested, |a, w, key| a.on_sort_requested(key, w));
    on!(on_cursor_moved, |a, w, at| {
        w.set_details_note("".into());
        a.on_cursor_moved(at, w);
    });
    on!(on_details_requested, |a, w, at| a.on_details_opened(at, w));
    on!(on_details_closed, |a, _w| a.on_details_closed());
    on!(on_admin_required, |a, w| a.on_lock(-1, w));
    on!(on_folder_requested, |a, w, at| a.on_folder(at, w));
    on!(on_toggle_requested, |a, w, at| a.on_toggle(at, w));
    on!(on_range_requested, |a, w, to| a.on_range(to, w));
    on!(on_select_all_requested, |a, w| a.on_select_all(w));
    on!(on_invert_requested, |a, w| a.on_invert(w));
    on!(on_clear_requested, |a, w| a.on_clear(w));
    on!(on_lock_requested, |a, w, at| a.on_lock(at, w));
    on!(on_review_requested, |a, w| {
        if let Some(review) = a.review() {
            if w.get_tray_mode() {
                review.open(w);
            }
        } else if w.get_tray_mode() {
            a.push_tray(w);
            w.set_review_shown(true);
            w.set_tray_list_shown(false);
        }
    });
    on!(on_review_run_requested, |a, w| {
        if let Some(review) = a.review() {
            review.run(w);
        } else {
            a.review_run(w);
        }
    });
    on!(on_tray_cleared, |a, w| a.clear_ticks(w));
    on!(on_remove_review_item, |a, w, id| {
        if let Some(review) = a.review() {
            review.remove(w, id);
        } else {
            a.push_tray(w);
        }
    });
    on!(on_run_command, |a, w, command, row| {
        a.on_run_command(w, command, row);
    });
    on!(on_finished_command, |a, w, command, row| {
        a.on_finished_command(w, command, row);
    });
    // Closing during a run is kept open once, with a warning;
    // a second close closes the app.
    {
        let apps_ref = Arc::clone(&apps);
        let weak = window.as_weak();
        window.window().on_close_requested(move || {
            if let Some(window) = weak.upgrade() {
                apps_ref.on_close_requested(&window)
            } else {
                slint::CloseRequestResponse::HideWindow
            }
        });
    }
}
