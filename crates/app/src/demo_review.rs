//! Demo controller for the Review sheet: turns the tray into the sheet's
//! four sections. Demo data only; nothing here touches the real PC.

use slint::{ModelRc, VecModel};
use upkeepme_core::demo::{DemoApp, format_size};

use crate::basket::{Fate, TrayItem, run_label};
use crate::demo_apps::AppsController;
use crate::{IconName, MainWindow, ReviewItem};

pub fn removal_method(app: &DemoApp) -> &'static str {
    if app.locked {
        "Locked"
    } else if app.source == "Steam" {
        "Handled by Steam"
    } else if app.quiet {
        "Quietly"
    } else {
        "Opens its own window"
    }
}

fn warning(app: &DemoApp, apps: &[DemoApp], selected: &[bool]) -> String {
    if app.source == "Steam" {
        "Steam will ask you to confirm".to_string()
    } else if app.running {
        "Open now. Save your work and close it first".to_string()
    } else if app.locked {
        "Locked".to_string()
    } else if app.needs_admin {
        "Needs administrator rights".to_string()
    } else {
        // Another selected app from the same publisher: name it,
        // as the reference picture does ("like PrintHub").
        let other = apps
            .iter()
            .zip(selected.iter())
            .find(|(o, sel)| **sel && o.publisher == app.publisher && o.name != app.name)
            .map(|(o, _)| o.name.clone());
        other
            .map(|name| format!("Also from {}, like {}", app.publisher.as_str(), name))
            .unwrap_or_default()
    }
}

/// Fills the sheet. Apps keep their own index as the row id; tray item
/// `n` is `-1 - n`, so the two never collide when one is removed.
pub fn push(apps: &AppsController, items: &[TrayItem], window: &MainWindow) {
    let mut uninstall_total = 0;
    let selected = apps.selected();
    let uninstall: Vec<ReviewItem> = apps
        .ticked()
        .map(|(index, app)| {
            uninstall_total += app.size_bytes;
            ReviewItem {
                name: app.name.as_str().into(),
                size: format_size(app.size_bytes).into(),
                method: removal_method(app).into(),
                warning: warning(app, apps.apps(), &selected).into(),
                icon_letter: app.icon_letter.as_str().into(),
                app: true,
                icon: IconName::None,
                id: index as i32,
            }
        })
        .collect();
    let section = |fate: Fate| {
        let rows: Vec<ReviewItem> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| item.fate == fate)
            .map(|(at, item)| ReviewItem {
                name: item.name.as_str().into(),
                size: format_size(item.size).into(),
                method: item.detail.as_str().into(),
                warning: item.warning.as_str().into(),
                icon_letter: String::new().into(),
                app: false,
                icon: item.icon,
                id: -1 - at as i32,
            })
            .collect();
        let total: u64 = items
            .iter()
            .filter(|item| item.fate == fate)
            .map(|item| item.size)
            .sum();
        (ModelRc::new(VecModel::from(rows)), format_size(total))
    };
    let all: u64 = items.iter().map(|item| item.size).sum();
    window.set_review_run_label(run_label(uninstall.len(), items).into());
    window.set_review_total(format_size(uninstall_total + all).into());
    window.set_uninstall_items(ModelRc::new(VecModel::from(uninstall)));
    window.set_review_uninstall_total(format_size(uninstall_total).into());
    let (rows, total) = section(Fate::RecycleBin);
    window.set_recycle_items(rows);
    window.set_review_recycle_total(total.into());
    let (rows, total) = section(Fate::Holding);
    window.set_holding_items(rows);
    window.set_review_holding_total(total.into());
    let (rows, total) = section(Fate::Permanent);
    window.set_permanent_items(rows);
    window.set_review_permanent_total(total.into());
    let rebuilt = items
        .iter()
        .filter(|item| item.fate == Fate::Permanent)
        .all(|item| item.rebuilds);
    window.set_review_permanent_note(
        if rebuilt {
            "Apps rebuild these when they need them"
        } else {
            "Some of these cannot be brought back"
        }
        .into(),
    );
}
