//! Plain words for the sheet: names, sizes, methods and reasons.

use apps::uninstall::NotApproved;
use apps::uninstall::command::{How, NoLaunch};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use slint::ComponentHandle;
use upkeepme_core::app::App;
use upkeepme_core::demo::format_size;

use crate::MainWindow;

use super::Held;

pub(crate) fn approved_total(items: &[Held]) -> String {
    let mut bytes = 0_u64;
    let mut known = 0_usize;
    let mut unknown = 0_usize;
    for held in items {
        if held.approved.is_none() {
            continue;
        }
        match held.app.size.as_known() {
            Some(size) => {
                bytes += size.bytes;
                known += 1;
            }
            None => unknown += 1,
        }
    }
    if known == 0 && unknown == 0 {
        return String::new();
    }
    if known == 0 {
        "Size unknown".to_owned()
    } else if unknown > 0 {
        format!("{} (total incomplete)", format_size(bytes))
    } else {
        format_size(bytes)
    }
}

pub(crate) fn display_name(app: &App) -> String {
    app.name
        .as_known()
        .cloned()
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| app.id.clone())
}

pub(crate) fn size_text(app: &App) -> String {
    match app.size.as_known() {
        Some(size) => format_size(size.bytes),
        None => "Unknown".to_owned(),
    }
}

/// The words for how an approved app will go.
pub fn method_text(how: How) -> &'static str {
    match how {
        How::Quietly => "Quietly",
        How::OwnWindow => "Opens its own window",
        How::HandledBySteam => "Handled by Steam",
    }
}

/// Plain words for every reason an app was not approved.
/// Every variant is named; there is no catch-all.
pub fn reason_text(reason: &NotApproved) -> String {
    match reason {
        NotApproved::Locked => "This app is locked. Unlock it from its details first.".to_owned(),
        NotApproved::NeverUnlocks => {
            "This app can never be unlocked, so UpkeepMe can't remove it.".to_owned()
        }
        NotApproved::NoEntry => {
            "UpkeepMe can't find this app's uninstall entry, so it can't remove it.".to_owned()
        }
        NotApproved::NotSupportedYet => "UpkeepMe can't remove this kind of app yet".to_owned(),
        NotApproved::Gone => "This app is no longer on this PC.".to_owned(),
        NotApproved::Unreadable(reason) => {
            format!("UpkeepMe couldn't read this app's entry: {reason}.")
        }
        NotApproved::NoLaunch(no_launch) => no_launch_text(no_launch),
    }
}

/// Plain words for every way a command cannot be launched.
/// Every variant is named; there is no catch-all.
pub fn no_launch_text(no_launch: &NoLaunch) -> String {
    match no_launch {
        NoLaunch::NoCommand => {
            "This app has no uninstall command, so UpkeepMe can't remove it.".to_owned()
        }
        NoLaunch::ProgramMissing { .. } => {
            "Its uninstall program is not there, so UpkeepMe can't remove it.".to_owned()
        }
        NoLaunch::Refused { reason, .. } => {
            format!("This uninstall command can't be started safely: {reason}.")
        }
    }
}

pub(crate) fn window_id(window: &MainWindow) -> isize {
    let handle = window.window().window_handle();
    let Ok(raw) = handle.window_handle() else {
        return 0;
    };
    match raw.as_raw() {
        RawWindowHandle::Win32(win32) => win32.hwnd.get(),
        _ => 0,
    }
}
