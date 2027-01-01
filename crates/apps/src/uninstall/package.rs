//! Whether a Store package may be removed.
//!
//! The scan already hides or locks these packages. They are
//! checked again on what was read just now, as Mole does in
//! `Test-RemovableAppxPackage` (`ref/mole/bin/uninstall.ps1`,
//! GPL-3.0; a behaviour port).

use super::command::{Files, NoLaunch};
use crate::scan_store::hidden_store_reason;
use crate::types::{PROTECTED_PACKAGE_NAMES, StoreManifest, StorePackage};

pub(super) fn package_may_go(package: &StorePackage, files: &dyn Files) -> Result<(), NoLaunch> {
    let refused = |reason: &'static str| {
        Err(NoLaunch::Refused {
            command: package.package_name.clone(),
            reason: reason.into(),
        })
    };
    if PROTECTED_PACKAGE_NAMES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&package.short_name))
    {
        return refused("Windows depends on it");
    }
    // `C:\Windows`, above the system folder. Without it, whether
    // the package is a part of Windows is not known.
    let system = files.system_folder();
    let Some((windows, _)) = system
        .as_deref()
        .and_then(|folder| folder.rsplit_once('\\'))
    else {
        return refused("the Windows folder is not known");
    };
    if hidden_store_reason(package, Some(windows)).is_some() {
        return refused("it is a part of Windows or of another app");
    }
    if package.install_location.is_none() {
        return refused("its folder is not known");
    }
    match package.manifest {
        StoreManifest::Removable => Ok(()),
        StoreManifest::ExternalContent => refused("a desktop app owns it"),
        // The scan lists it with a mark. Listing is harmless;
        // removing a desktop app's own registration is not.
        StoreManifest::CannotTell => refused("it may belong to a desktop app"),
    }
}

/// Whether another version of the package is there: it was
/// updated, which is not the same as gone.
pub(super) fn was_replaced(full_name: &str, names: &[String]) -> bool {
    let without_version = |name: &str| {
        let mut parts: Vec<String> = name.split('_').map(str::to_lowercase).collect();
        (parts.len() == 5).then(|| {
            parts.remove(1);
            parts
        })
    };
    let wanted = without_version(full_name);
    wanted.is_some()
        && names
            .iter()
            .any(|name| name != full_name && without_version(name) == wanted)
}
