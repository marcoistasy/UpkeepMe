//! Whether a folder that no entry names is still part of an
//! installed app.

use std::collections::{BTreeSet, HashMap};
use std::path::Path;

use upkeepme_core::app::{App, AppSource};
use upkeepme_core::merge::strip_string_from_version_number;

use super::details::is_at_or_below;

/// The product codes of every installed app, hidden parts of
/// larger apps included.
pub(crate) fn all_product_codes(apps: &[App]) -> Vec<String> {
    let codes: BTreeSet<String> = apps
        .iter()
        .flat_map(|app| &app.registry_keys)
        .map(|key| key.subkey.clone())
        .filter(|key| platform::packed_product_code(key).is_some())
        .collect();
    codes.into_iter().collect()
}

/// The folders that hold those products' files.
pub(crate) fn folders_of(files: &HashMap<String, Vec<String>>) -> BTreeSet<String> {
    files
        .values()
        .flatten()
        .filter_map(|file| Path::new(file).parent()?.to_str())
        .map(str::to_lowercase)
        .collect()
}

/// Whether a folder that no entry names still belongs to an
/// installed app, so that listing it as "Not registered" would
/// invite deleting a working app:
///
/// 1. An installed app's own folder is inside it.
/// 2. It is `<app>-updater`, where apps built with Electron
///    keep their next update.
/// 3. Its parent's and its own name together are an installed
///    app without a known folder: `Acme\Launcher` for "Acme
///    Launcher".
/// 4. Windows Installer put a file of an installed app in it
///    (`installer_folders`).
/// 5. It is beside an installed app's folder, in the vendor's
///    folder, and only adds a word to its name:
///    `Acme\Launcher Core` beside `Acme\Launcher`.
/// 6. It is `Acme\Update` or similar, and an app is installed in
///    an `Acme` folder.
pub(crate) fn belongs_to_an_installed_app(
    folder: &App,
    apps: &[App],
    installer_folders: &BTreeSet<String>,
) -> bool {
    let Some(path) = folder.install_folder.as_known() else {
        return false;
    };
    let mut parts = path.rsplit('\\');
    let (own, parent) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let updater_of = own
        .len()
        .checked_sub("-updater".len())
        .filter(|cut| {
            own.get(*cut..)
                .is_some_and(|end| end.eq_ignore_ascii_case("-updater"))
        })
        .and_then(|cut| own.get(..cut))
        .map(plain);
    let both = plain(&format!("{parent} {own}"));
    if installer_folders
        .iter()
        .any(|used| is_at_or_below(used, path))
    {
        return true;
    }
    // Directly below a scan root there is no vendor.
    let vendor = folder.publisher.is_known().then_some(parent);
    let is_updater = ["update", "updater"].contains(&own.to_lowercase().as_str());
    apps.iter()
        .filter(|app| app.source != AppSource::Unregistered)
        .any(|app| {
            if let Some(inner) = app.install_folder.as_known()
                && is_at_or_below(inner, path)
            {
                return true;
            }
            if let (Some(vendor), Some(other)) = (vendor, app.install_folder.as_known())
                && (adds_a_word(path, other) || (is_updater && is_inside_named(other, vendor)))
            {
                return true;
            }
            let name = app.name.as_known().map(|name| plain(name));
            name.is_some_and(|name| {
                !name.is_empty()
                    && (updater_of.as_ref() == Some(&name)
                        || (!app.install_folder.is_known() && name == both))
            })
        })
}

/// A name without its version, case, spaces and punctuation.
fn plain(name: &str) -> String {
    strip_string_from_version_number(name)
        .chars()
        .filter(|letter| letter.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `...\Launcher Core` for `...\Launcher`: the same parent, and
/// the same name with a separator and more behind it.
fn adds_a_word(path: &str, installed: &str) -> bool {
    let installed = installed.trim_matches(['"', ' ', '\\', '/']).to_lowercase();
    path.to_lowercase()
        .strip_prefix(&installed)
        .is_some_and(|rest| rest.starts_with([' ', '-', '_', '.']) && !rest.contains('\\'))
}

/// Whether `path` is inside a folder named `name`.
fn is_inside_named(path: &str, name: &str) -> bool {
    let mut parts = path.trim_matches(['"', ' ', '\\']).rsplit('\\');
    parts.next();
    parts.any(|part| part.eq_ignore_ascii_case(name))
}
