//! Which shared parent folders the folder scan may search.
//!
//! BCU's `FindExtraPfDirectories` (`DirectoryFactory.cs`,
//! Apache-2.0) searches every folder that holds two or more
//! registered apps, except below `Common Files`. That also
//! picks a whole drive, and the inside of one large app that
//! registers its parts separately, whose parts then look like
//! apps nobody registered. Those places are left out here.

use safety::program_folder_rules::{CONTAINER_NAMES, NOT_APP_NAMES, SHARED_NAMES};

use crate::directory::RegisteredAppLocation;
use crate::path_is_at_or_below;

/// Whether `parent`, which holds two or more registered apps,
/// may be searched for others. Not:
///
/// 1. a whole drive or a network folder;
/// 2. a Windows or shared folder, or anything below one;
/// 3. a registered app's own folder, or anything inside it.
pub(crate) fn can_hold_other_apps(
    parent: &str,
    stock_roots: &[String],
    registered: &[RegisteredAppLocation],
) -> bool {
    let parts = parts_of(parent);
    if parts.len() < 2 || parent.trim().starts_with(r"\\") {
        return false;
    }
    // Steam keeps every game here, inside its own folder.
    if let [.., library, common] = parts.as_slice()
        && library.eq_ignore_ascii_case("steamapps")
        && common.eq_ignore_ascii_case("common")
    {
        return true;
    }
    let stock = stock_roots
        .iter()
        .filter(|root| path_is_at_or_below(parent, root))
        .map(|root| parts_of(root).len())
        .max();
    let system = match stock {
        Some(below) => parts.iter().skip(below).any(|name| is_system_name(name)),
        // Elsewhere, names such as `Desktop` are the user's own.
        // So may `Temp` be: portable apps are unpacked there.
        None => parts
            .iter()
            .any(|name| is_listed(&SHARED_NAMES, name) && !name.eq_ignore_ascii_case("Temp")),
    };
    !system
        && !registered
            .iter()
            .filter_map(|app| app.install_folder.as_deref())
            .filter(|folder| {
                // An app registered at `C:\` or at Program Files
                // itself does not own everything there.
                parts_of(folder).len() > 1
                    && !stock_roots
                        .iter()
                        .any(|root| path_is_at_or_below(root, folder))
            })
            .any(|folder| path_is_at_or_below(parent, folder))
}

/// A folder name that is never an app: `Windows...`, or a
/// shared, container or not-an-app name from `safety`'s lists.
pub(crate) fn is_system_name(name: &str) -> bool {
    name.get(.."Windows".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Windows"))
        || is_listed(&CONTAINER_NAMES, name)
        || is_listed(&SHARED_NAMES, name)
        || is_listed(&NOT_APP_NAMES, name)
}

/// The full spelling of a folder written with short names, such
/// as `C:\PROGRA~1\Acme`. As written when it has none, or when
/// the folder is gone.
pub(crate) fn long_spelling(folder: String) -> String {
    if !folder.contains('~') {
        return folder;
    }
    std::fs::canonicalize(folder.trim())
        .ok()
        .and_then(|full| {
            full.to_str()
                .map(|full| full.strip_prefix(r"\\?\").unwrap_or(full).to_owned())
        })
        .unwrap_or(folder)
}

fn is_listed(names: &[&str], name: &str) -> bool {
    names.iter().any(|listed| listed.eq_ignore_ascii_case(name))
}

fn parts_of(path: &str) -> Vec<&str> {
    path.trim_matches(['"', ' '])
        .split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect()
}
