//! Turning a live `App` or a saved `CachedApp` into the
//! rows the Apps page shows.
//!
//! A live row and a saved row of the same ID are the same
//! app: when the live one arrives it takes the saved row's
//! place, and the saved row's tick box stays disabled until
//! then (step 3g, decision 4). A failed read is "Unknown",
//! never an empty string or a zero. The search, sort, filter
//! and selection code lives in `apps_model`; this file only
//! translates between the engine's types and the page's.
//!
//! The date wording comes from `upkeepme_core::app`'s
//! `SystemTime` install dates. There is no date crate in the
//! workspace, so the civil conversion is written out below.

use std::time::{SystemTime, UNIX_EPOCH};

use apps::engine::cache::CachedApp;
use apps::engine::icons::IconImage;
use slint::{Image, Rgba8Pixel, SharedPixelBuffer, SharedString};
use upkeepme_core::app::{App, AppSource, UninstallerType};
use upkeepme_core::demo::format_size;

use crate::AppRecord;
use crate::apps_model::{Entry, Source};

/// A live row, ready for the shared list. `tickable` is
/// false for protected apps and for saved rows, which cannot
/// remove anything.
pub fn entry_from_app(app: &App) -> Entry {
    Entry {
        id: app.id.clone(),
        name: known(app.name.as_known().map(String::as_str), &app.id),
        publisher: known(
            app.publisher.as_known().map(String::as_str),
            "Unknown publisher",
        ),
        size: app.size.as_known().map(|size| size.bytes),
        installed_key: installed_key(app.install_date.as_known().copied()),
        installed: installed_text(app.install_date.as_known().copied()),
        source: source_of(app.source, app.not_registered),
        locked: app.protected,
        // Scoop and Chocolatey cannot be removed yet, so they
        // cannot be ticked: `List` skips a non-tickable row in
        // select-all, invert and ranges, and `set_selected`.
        tickable: !app.protected && !matches!(app.source, AppSource::Scoop | AppSource::Chocolatey),
        quiet: quiet_of(app),
        // Updates and system components are both hidden until
        // the system filter is on, so both are system-filter rows.
        system: app.is_update || app.system_component,
        unused_folder: app.not_registered,
        hidden_by_default: app.is_update || app.system_component,
    }
}

/// A saved row, for display only. It has no command, key or
/// package name, so it is never tickable.
pub fn entry_from_cached(row: &CachedApp) -> Entry {
    Entry {
        id: row.id.clone(),
        name: known(row.name.as_deref(), &row.id),
        publisher: known(row.publisher.as_deref(), "Unknown publisher"),
        size: row.size.as_ref().map(|size| size.bytes),
        installed_key: installed_key(row.install_date),
        installed: installed_text(row.install_date),
        source: source_of(row.source, row.not_registered),
        locked: row.protected,
        tickable: false,
        quiet: false,
        system: row.is_update || row.system_component,
        unused_folder: row.not_registered,
        hidden_by_default: row.is_update || row.system_component,
    }
}

/// The Slint record for one entry. `live` and `cached` are
/// the two rows of the same ID, when they exist; the live one
/// wins. The page's row ID is the position of the entry in the
/// shared list, which the caller supplies.
pub fn record(
    entry: &Entry,
    live: Option<&App>,
    cached: Option<&CachedApp>,
    icon: Option<Image>,
    selected: bool,
    row_id: i32,
) -> AppRecord {
    AppRecord {
        id: row_id,
        name: entry.name.clone().into(),
        publisher: entry.publisher.clone().into(),
        version: version_of(live, cached),
        size: size_text(live, cached),
        installed: entry.installed.clone().into(),
        tag: tag_of(live, cached),
        source: source_label(entry.source),
        folder: folder_of(live, cached),
        removal: removal_of(live, cached),
        startup: startup_of(live),
        locked: entry.locked,
        quiet: entry.quiet,
        enabled: entry.tickable,
        icon_letter: first_letter(&entry.name).into(),
        icon: icon.unwrap_or_default(),
        selected,
    }
}

/// An icon's pixels, ready for a Slint image. Made once per
/// icon: two images are equal only when they share these
/// pixels, and unequal ones would redraw every row each time.
pub fn pixels_from(icon: &IconImage) -> SharedPixelBuffer<Rgba8Pixel> {
    let mut buffer = SharedPixelBuffer::<Rgba8Pixel>::new(icon.width, icon.height);
    let pixels = &mut *buffer.make_mut_slice();
    for (pixel, chunk) in pixels.iter_mut().zip(icon.rgba.as_chunks::<4>().0) {
        *pixel = Rgba8Pixel {
            r: chunk[0],
            g: chunk[1],
            b: chunk[2],
            a: chunk[3],
        };
    }
    buffer
}

fn known(value: Option<&str>, fallback: &str) -> String {
    value.unwrap_or(fallback).to_owned()
}

fn source_of(source: AppSource, not_registered: bool) -> Source {
    if not_registered {
        Source::Folder
    } else {
        match source {
            AppSource::Registry => Source::Registry,
            AppSource::Store => Source::Store,
            AppSource::Steam => Source::Steam,
            AppSource::Scoop => Source::Scoop,
            AppSource::Chocolatey => Source::Chocolatey,
            AppSource::WindowsFeature => Source::Feature,
            AppSource::Unregistered => Source::Folder,
        }
    }
}

fn source_label(source: Source) -> SharedString {
    match source {
        Source::Registry => "Registry",
        Source::Store => "Store",
        Source::Steam => "Steam",
        Source::Scoop => "Scoop",
        Source::Chocolatey => "Chocolatey",
        Source::Folder => "Folder",
        Source::Feature => "Windows Feature",
    }
    .into()
}

/// A quiet uninstall needs a quiet command, or a type BCU
/// runs quietly: MSI, Inno Setup and NSIS.
fn quiet_of(app: &App) -> bool {
    app.quiet_command.is_known()
        || matches!(
            app.uninstaller_type,
            UninstallerType::Msiexec | UninstallerType::InnoSetup | UninstallerType::Nsis
        )
}

fn version_of(live: Option<&App>, cached: Option<&CachedApp>) -> SharedString {
    if let Some(app) = live {
        return known(app.version.as_known().map(String::as_str), "Unknown").into();
    }
    if let Some(row) = cached {
        return known(row.version.as_deref(), "Unknown").into();
    }
    "Unknown".into()
}

fn size_text(live: Option<&App>, cached: Option<&CachedApp>) -> SharedString {
    if let Some(app) = live {
        return match app.size.as_known() {
            Some(size) => format_size(size.bytes).into(),
            None => "Unknown".into(),
        };
    }
    if let Some(row) = cached {
        return match &row.size {
            Some(size) => format_size(size.bytes).into(),
            None => "Unknown".into(),
        };
    }
    "Unknown".into()
}

fn folder_of(live: Option<&App>, cached: Option<&CachedApp>) -> SharedString {
    if let Some(app) = live {
        return known(app.install_folder.as_known().map(String::as_str), "Unknown").into();
    }
    if let Some(row) = cached {
        return known(row.install_folder.as_deref(), "Unknown").into();
    }
    "Unknown".into()
}

fn removal_of(live: Option<&App>, cached: Option<&CachedApp>) -> SharedString {
    if let Some(app) = live
        && matches!(app.source, AppSource::Scoop | AppSource::Chocolatey)
    {
        return "UpkeepMe can't remove this kind of app yet".into();
    }
    if cached.is_some_and(|row| matches!(row.source, AppSource::Scoop | AppSource::Chocolatey)) {
        return "UpkeepMe can't remove this kind of app yet".into();
    }
    // A live Store app is removed by package, quietly; a saved
    // one has no live row yet, so it waits for the scan.
    if let Some(app) = live
        && app.source == AppSource::Store
        && !app.protected
    {
        return "Quietly".into();
    }
    if live.is_none() && cached.is_some_and(|row| row.source == AppSource::Store) {
        return "Waiting for the scan".into();
    }
    if cached.is_some() {
        return "Uninstalling arrives in the next phase".into();
    }
    let Some(app) = live else {
        return "Uninstalling arrives in the next phase".into();
    };
    if app.protected {
        return "Locked. Unlock from its details to change this.".into();
    }
    match app.source {
        AppSource::Steam => "Handled by Steam".into(),
        AppSource::Store => "Quietly".into(),
        _ if app.quiet_command.is_known() => "Quietly".into(),
        _ => "Opens its own window".into(),
    }
}

fn startup_of(live: Option<&App>) -> SharedString {
    // The scan does not read startup items for an app yet.
    let _ = live;
    "Not read yet".into()
}

fn tag_of(live: Option<&App>, cached: Option<&CachedApp>) -> SharedString {
    if let Some(app) = live {
        return tag_for(app.protected, app.is_update, app.source, app.not_registered);
    }
    if let Some(row) = cached {
        return tag_for(row.protected, row.is_update, row.source, row.not_registered);
    }
    String::new().into()
}

fn tag_for(
    protected: bool,
    is_update: bool,
    source: AppSource,
    not_registered: bool,
) -> SharedString {
    if protected {
        return "Locked".into();
    }
    if is_update {
        return "Update".into();
    }
    if not_registered {
        return "Not registered".into();
    }
    match source {
        AppSource::Store => "Store".into(),
        AppSource::Steam => "Steam".into(),
        AppSource::WindowsFeature => "Windows Feature".into(),
        _ => String::new().into(),
    }
}

fn first_letter(name: &str) -> String {
    name.chars().next().unwrap_or('?').to_string()
}

pub fn installed_key(date: Option<SystemTime>) -> Option<i32> {
    civil(date).map(|(year, month, day)| year * 10_000 + month * 100 + day)
}

pub fn installed_text(date: Option<SystemTime>) -> String {
    let Some((year, month, day)) = civil(date) else {
        return "Unknown".to_owned();
    };
    let months = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{day} {} {year}", months[(month - 1) as usize])
}

/// Civil date from a `SystemTime`, by Howard Hinnant's
/// civil-from-days algorithm: days since 1970-01-01 to a
/// (year, month, day). `None` for a date before the epoch or
/// one that cannot be converted.
fn civil(date: Option<SystemTime>) -> Option<(i32, i32, i32)> {
    let duration = date?.duration_since(UNIX_EPOCH).ok()?;
    // Days since 1970-01-01, shifted to days since the civil
    // algorithm's 0000-03-01 origin.
    let days = duration.as_secs() as i64 / 86_400 + 719_468;
    let era = if days >= 0 { days } else { days - 146_096 } / 146_097;
    let doe = days - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    i32::try_from(year).ok().and_then(|year| {
        i32::try_from(month)
            .ok()
            .and_then(|month| i32::try_from(day).ok().map(|day| (year, month, day)))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use upkeepme_core::app::{
        KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource, SizeValue,
    };

    fn app_with_date(days: u64) -> App {
        let mut app = App::from_registry_key(
            RegistryKeyRef {
                hive: RegistryHive::LocalMachine,
                view: RegistryView::View64,
                subkey: "a".to_owned(),
            },
            KnownOrUnknown::known("Alpha".to_owned()),
        );
        app.install_date =
            KnownOrUnknown::known(UNIX_EPOCH + std::time::Duration::from_secs(days * 86_400));
        app
    }

    #[test]
    fn civil_dates_are_right() {
        assert_eq!(civil(Some(UNIX_EPOCH)), Some((1970, 1, 1)));
        assert_eq!(
            civil(Some(
                app_with_date(0).install_date.as_known().copied().unwrap()
            )),
            Some((1970, 1, 1))
        );
        assert_eq!(
            civil(Some(
                app_with_date(20_000)
                    .install_date
                    .as_known()
                    .copied()
                    .unwrap()
            )),
            Some((2024, 10, 4))
        );
        assert_eq!(civil(None), None);
        assert_eq!(installed_text(None), "Unknown");
        assert_eq!(installed_key(None), None);
    }

    #[test]
    fn a_live_row_wins_over_a_saved_row_of_the_same_id() {
        let mut app = app_with_date(0);
        app.version = KnownOrUnknown::known("2.0".to_owned());
        let row = CachedApp {
            id: "a".to_owned(),
            name: Some("Alpha".to_owned()),
            publisher: None,
            version: Some("1.0".to_owned()),
            size: None,
            install_date: None,
            install_folder: None,
            source: AppSource::Registry,
            is_update: false,
            system_component: false,
            protected: false,
            protected_never_unlock: false,
            not_registered: false,
        };
        let entry = entry_from_app(&app);
        let record = record(&entry, Some(&app), Some(&row), None, false, 3);
        assert_eq!(record.version.as_str(), "2.0");
        assert_eq!(record.id, 3);
        assert!(entry.tickable);
    }

    #[test]
    fn a_saved_row_is_never_tickable_and_never_removable() {
        let row = CachedApp {
            id: "a".to_owned(),
            name: Some("Alpha".to_owned()),
            publisher: None,
            version: None,
            size: Some(SizeValue {
                bytes: 123,
                source: SizeSource::Registry,
            }),
            install_date: None,
            install_folder: None,
            source: AppSource::Registry,
            is_update: false,
            system_component: false,
            protected: false,
            protected_never_unlock: false,
            not_registered: false,
        };
        let entry = entry_from_cached(&row);
        assert!(!entry.tickable);
        let record = record(&entry, None, Some(&row), None, false, 0);
        assert!(!record.enabled);
        assert_eq!(
            record.removal.as_str(),
            "Uninstalling arrives in the next phase"
        );
    }

    #[test]
    fn a_live_store_row_goes_quietly_and_a_saved_one_waits() {
        let app = App::from_source(
            AppSource::Store,
            "Acme",
            KnownOrUnknown::known("Acme".to_owned()),
        );
        let entry = entry_from_app(&app);
        let first = record(&entry, Some(&app), None, None, false, 0);
        assert_eq!(first.removal.as_str(), "Quietly");
        // A saved row of the same app still waits for its live
        // row, even when both are known.
        let row = CachedApp {
            id: app.id.clone(),
            name: Some("Acme".to_owned()),
            publisher: None,
            version: None,
            size: None,
            install_date: None,
            install_folder: None,
            source: AppSource::Store,
            is_update: false,
            system_component: false,
            protected: false,
            protected_never_unlock: false,
            not_registered: false,
        };
        let both = record(&entry, Some(&app), Some(&row), None, false, 0);
        assert_eq!(both.removal.as_str(), "Quietly");
        let saved_entry = entry_from_cached(&row);
        let saved = record(&saved_entry, None, Some(&row), None, false, 0);
        assert_eq!(saved.removal.as_str(), "Waiting for the scan");
    }

    #[test]
    fn a_protected_live_row_is_locked_and_not_tickable() {
        let mut app = app_with_date(0);
        app.protected = true;
        let entry = entry_from_app(&app);
        assert!(entry.locked);
        assert!(!entry.tickable);
    }

    #[test]
    fn scoop_and_chocolatey_are_not_tickable_and_say_they_cannot_be_removed() {
        for source in [AppSource::Scoop, AppSource::Chocolatey] {
            let app = App::from_source(source, "Acme", KnownOrUnknown::known("Acme".to_owned()));
            let entry = entry_from_app(&app);
            assert!(!entry.tickable, "{source:?}");
            let record = record(&entry, Some(&app), None, None, false, 0);
            assert!(!record.enabled, "{source:?}");
            assert_eq!(
                record.removal.as_str(),
                "UpkeepMe can't remove this kind of app yet",
                "{source:?}"
            );
        }
    }
}
