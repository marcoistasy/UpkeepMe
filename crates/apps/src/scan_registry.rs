//! The uninstall-registry scanner.

use crate::helpers::{date_from_registry, size_from_registry, text};
use crate::{RegistryEntry, RegistrySource, ScanProblem, ScanResult};
use upkeepme_core::app::{App, AppArchitecture, KnownOrUnknown, RegistryHive};

/// Scan the uninstall registry through `source`: every
/// entry that reads becomes an app, every entry that
/// does not becomes a problem, and a failed key list is
/// one problem rather than an empty success.
pub fn scan_registry(source: &dyn RegistrySource) -> ScanResult {
    let mut result = ScanResult::default();
    let (keys, key_problems) = source.uninstall_keys();
    result.problems.extend(key_problems);
    for key in keys {
        match source.read_entry(&key) {
            Ok(entry) => {
                for reason in &entry.field_problems {
                    result.problems.push(ScanProblem::new(
                        "registry",
                        key.full_path(),
                        reason.clone(),
                    ));
                }
                if let Some(app) = app_from_registry_entry(entry) {
                    result.apps.push(app);
                }
            }
            Err(problem) => result.problems.push(problem),
        }
    }
    result
}

/// A bare key: no name, no publisher and no command. BCU
/// drops it; a key with a publisher or a command but no
/// name is kept and labelled with its key name instead.
fn is_bare_entry(entry: &RegistryEntry) -> bool {
    let blank = |value: &Option<String>| value.as_deref().is_none_or(|text| text.trim().is_empty());
    blank(&entry.display_name)
        && blank(&entry.publisher)
        && blank(&entry.uninstall_string)
        && blank(&entry.quiet_uninstall_string)
}

fn app_from_registry_entry(entry: RegistryEntry) -> Option<App> {
    if is_bare_entry(&entry) {
        return None;
    }
    let key = entry.key.clone();
    // BCU's DisplayName falls back to the registry key name
    // when no name was read.
    let name = match entry.display_name.as_deref() {
        Some(name) if !name.trim().is_empty() => KnownOrUnknown::known(name.trim().to_owned()),
        _ => KnownOrUnknown::known(key.subkey.clone()),
    };
    let mut app = App::from_registry_key(key, name);
    app.publisher = text(entry.publisher);
    app.version = text(entry.display_version);
    app.size = size_from_registry(entry.estimated_size);
    app.install_date = date_from_registry(entry.install_date);
    // Some installers write the folder in quotes.
    app.install_folder = text(
        entry
            .install_location
            .map(|folder| folder.trim_matches(['"', ' ']).to_owned()),
    );
    app.uninstall_command = text(entry.uninstall_string);
    app.quiet_command = text(entry.quiet_uninstall_string);
    app.modify_command = text(entry.modify_path);
    app.icon_source = text(entry.display_icon);
    app.web_link = text(entry.about_url);
    app.system_component = entry.system_component.unwrap_or(false);
    app.is_update = entry.is_update.unwrap_or(false);
    app.protected = entry.protected.unwrap_or(false);
    app.uninstaller_type = entry.uninstaller_type;
    app.architecture = match entry.key.view {
        upkeepme_core::app::RegistryView::View64 => AppArchitecture::X64,
        upkeepme_core::app::RegistryView::View32 => AppArchitecture::X86,
    };
    app.current_user_only = entry.key.hive == RegistryHive::CurrentUser;
    Some(app)
}
