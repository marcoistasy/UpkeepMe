//! The Store-package scanner.

use crate::helpers::{path_is_at_or_below, text};
use crate::{
    HiddenStorePackage, HiddenStoreReason, PROTECTED_PACKAGE_NAMES, StoreManifest, StorePackage,
    StorePackageSource, StoreScanResult,
};
use upkeepme_core::app::{App, KnownOrUnknown};

/// Scan Store packages through `source`: every package
/// that reads and is listable becomes an app, every
/// package that fails to load becomes a problem while
/// the rest are still listed, and every hidden package
/// is recorded with its reason. `windows_root` is the
/// Windows folder (`SystemRoot`); when it is unknown the
/// in-Windows-folder check cannot fire.
///
/// Hiding follows `Test-ListableAppxPackage` and
/// `Test-RemovableAppxManifest` in Mole's `bin/uninstall.ps1`
/// (GPL-3.0), with two differences recorded in
/// `docs/PARITY.md`: a package whose manifest cannot be
/// read is kept and marked `external_content_unknown`
/// instead of hidden, and the six protected package
/// names are listed with `protected` and
/// `protected_never_unlock` instead of hidden. The
/// precedence is status, framework, resource, bundle,
/// protected names (kept), System signature,
/// `Microsoft.Windows.`, Windows folder, then external
/// content.
pub fn scan_store(source: &dyn StorePackageSource, windows_root: Option<&str>) -> StoreScanResult {
    let mut result = StoreScanResult::default();
    let names = match source.package_names() {
        Ok(names) => names,
        Err(problem) => {
            result.problems.push(problem);
            return result;
        }
    };
    for name in names {
        match source.read_package(&name) {
            Ok(package) => {
                if let Some(reason) = hidden_store_reason(&package, windows_root) {
                    result.hidden.push(HiddenStorePackage {
                        package_name: package.package_name.clone(),
                        reason,
                    });
                } else {
                    result.apps.push(app_from_store_package(package));
                }
            }
            Err(problem) => result.problems.push(problem),
        }
    }
    result
}

pub(crate) fn hidden_store_reason(
    package: &StorePackage,
    windows_root: Option<&str>,
) -> Option<HiddenStoreReason> {
    if package.status_unavailable {
        return Some(HiddenStoreReason::Unavailable);
    }
    if package.is_framework {
        return Some(HiddenStoreReason::Framework);
    }
    if package.is_resource_package {
        return Some(HiddenStoreReason::ResourcePackage);
    }
    if package.is_bundle {
        return Some(HiddenStoreReason::Bundle);
    }
    if PROTECTED_PACKAGE_NAMES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&package.short_name))
    {
        // Listed and locked, never hidden: see `scan_store`.
        return None;
    }
    if package.signature_system {
        return Some(HiddenStoreReason::SystemSignature);
    }
    if package
        .short_name
        .get(.."Microsoft.Windows.".len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case("Microsoft.Windows."))
        && !REMOVABLE_WINDOWS_NAMES
            .iter()
            .any(|name| name.eq_ignore_ascii_case(&package.short_name))
    {
        return Some(HiddenStoreReason::MicrosoftWindowsName);
    }
    if let (Some(root), Some(location)) = (windows_root, package.install_location.as_deref())
        && path_is_at_or_below(location, root)
    {
        return Some(HiddenStoreReason::InWindowsFolder);
    }
    if package.manifest == StoreManifest::ExternalContent {
        return Some(HiddenStoreReason::ExternalContent);
    }
    None
}

/// Ordinary Store apps with a name that Mole's
/// `Microsoft.Windows.` rule would hide. Settings can remove
/// them, and BCU lists them. A system-signed package is hidden
/// before its name is looked at.
const REMOVABLE_WINDOWS_NAMES: &[&str] = &["Microsoft.Windows.Photos", "Microsoft.Windows.DevHome"];

fn app_from_store_package(package: StorePackage) -> App {
    let protected = PROTECTED_PACKAGE_NAMES
        .iter()
        .any(|name| name.eq_ignore_ascii_case(&package.short_name));
    let mut app = App::from_package(&package.package_name, store_display_name(&package));
    // A publisher that is still `ms-resource:` text is
    // unknown, never shown.
    app.publisher = usable_name(package.publisher.as_deref())
        .map(|publisher| KnownOrUnknown::known(publisher.to_owned()))
        .unwrap_or_else(|| KnownOrUnknown::unknown("publisher could not be resolved"));
    app.icon_source = text(package.icon_source);
    app.version = text(package.display_version);
    app.install_folder = text(package.install_location);
    app.uninstall_command = text(package.uninstall_command);
    app.protected = protected;
    app.protected_never_unlock = protected;
    app.external_content_unknown = package.manifest == StoreManifest::CannotTell;
    app
}

/// The first usable name: the `resources.pri` resolution
/// of an `ms-resource:` name, then the name as read when
/// it is not an `ms-resource:` reference, then the
/// package name. Never returns `ms-resource:` text.
fn store_display_name(package: &StorePackage) -> KnownOrUnknown<String> {
    for candidate in [&package.resolved_display_name, &package.display_name] {
        if let Some(name) = usable_name(candidate.as_deref()) {
            return KnownOrUnknown::known(name.to_owned());
        }
    }
    if let Some(name) = usable_name(Some(&package.short_name)) {
        return KnownOrUnknown::known(name.to_owned());
    }
    KnownOrUnknown::unknown("display name could not be resolved")
}

/// A non-empty, non-`ms-resource:` name, trimmed.
fn usable_name(value: Option<&str>) -> Option<&str> {
    let value = value?.trim();
    (!value.is_empty()
        && !value
            .get(.."ms-resource:".len())
            .is_some_and(|prefix| prefix.eq_ignore_ascii_case("ms-resource:")))
    .then_some(value)
}
