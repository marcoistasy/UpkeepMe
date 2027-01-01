//! The real registry source: `platform`'s raw uninstall
//! entry reader behind the [`RegistrySource`] trait.
//!
//! `platform::read_uninstall_entries` stays the strict
//! bulk inventory `safety` refuses on; this source reads
//! one entry at a time through
//! `platform::read_raw_uninstall_entry`, so one unreadable
//! entry becomes a [`ScanProblem`] and the scan continues.

use crate::{RegistryEntry, RegistrySource, ScanProblem};
use upkeepme_core::app::{RegistryHive, RegistryKeyRef, RegistryView};

/// The uninstall registry, read through `platform`.
pub struct PlatformRegistrySource;

impl RegistrySource for PlatformRegistrySource {
    fn uninstall_keys(&self) -> (Vec<RegistryKeyRef>, Vec<ScanProblem>) {
        let (keys, problems) = platform::list_uninstall_keys();
        (
            keys.iter().map(key_ref).collect(),
            problems
                .into_iter()
                .map(|err| {
                    ScanProblem::new(
                        "registry",
                        err.target.clone(),
                        format!("{}: {}", err.operation, err.target),
                    )
                })
                .collect(),
        )
    }

    fn read_entry(&self, key: &RegistryKeyRef) -> Result<RegistryEntry, ScanProblem> {
        platform::read_raw_uninstall_entry(&platform_key(key))
            .map(registry_entry_from_raw)
            .map_err(|err| {
                ScanProblem::new(
                    "registry",
                    key.full_path(),
                    format!("{}: {}", err.operation, err.target),
                )
            })
    }
}

/// The key as `platform` names it.
pub(crate) fn platform_key(key: &RegistryKeyRef) -> platform::UninstallKey {
    platform::UninstallKey {
        hive: match key.hive {
            RegistryHive::LocalMachine => platform::RegistryHive::LocalMachine,
            RegistryHive::CurrentUser => platform::RegistryHive::CurrentUser,
        },
        view: match key.view {
            RegistryView::View64 => platform::RegistryView::View64,
            RegistryView::View32 => platform::RegistryView::View32,
        },
        subkey: key.subkey.clone(),
    }
}

fn key_ref(key: &platform::UninstallKey) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: match key.hive {
            platform::RegistryHive::LocalMachine => RegistryHive::LocalMachine,
            platform::RegistryHive::CurrentUser => RegistryHive::CurrentUser,
        },
        view: match key.view {
            platform::RegistryView::View64 => RegistryView::View64,
            platform::RegistryView::View32 => RegistryView::View32,
        },
        subkey: key.subkey.clone(),
    }
}

/// The trait entry for one raw platform record. The raw
/// spellings of size and date pass through untouched, so
/// the scanner's `Unknown` handling decides their fate.
pub(crate) fn registry_entry_from_raw(raw: platform::RawRegistryEntry) -> RegistryEntry {
    RegistryEntry {
        key: key_ref(&raw.key),
        display_name: raw.display_name,
        publisher: raw.publisher,
        display_version: raw.display_version,
        estimated_size: raw.estimated_size,
        install_date: raw.install_date,
        install_location: raw.install_location,
        display_icon: raw.display_icon,
        uninstall_string: raw.uninstall_string,
        quiet_uninstall_string: raw.quiet_uninstall_string,
        modify_path: raw.modify_path,
        about_url: raw.about_url,
        system_component: raw.system_component,
        is_update: Some(raw.is_update),
        protected: Some(raw.protected),
        uninstaller_type: raw.uninstaller_type,
        field_problems: raw
            .problems
            .iter()
            .map(|problem| format!("{}: {}", problem.field, problem.reason))
            .collect(),
    }
}
