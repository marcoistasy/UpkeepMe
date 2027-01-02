//! The real leftover-search sources: `platform`'s
//! read-only leftover readers behind the traits in
//! [`types`](crate::types), so every later leftover
//! search takes only a trait and can be tested with the
//! fakes in `fakes.rs`.
//!
//! A platform `Lookup` maps straight onto `ReadOutcome`:
//! found stays found, not there stays not there, and an
//! unreadable error keeps its operation and target as
//! the reason.

use crate::{
    DirectoryEntry, EntryKind, LeftoverFileSystem, ReadOutcome, RegistryKeyPath,
    RegistrySearchSource, RegistryValue, RegistryValueData, RegistryValueType, ShortcutSource,
};
use upkeepme_core::app::{RegistryHive, RegistryView};

fn outcome<T>(lookup: platform::Lookup<T>) -> ReadOutcome<T> {
    match lookup {
        platform::Lookup::Found(value) => ReadOutcome::found(value),
        platform::Lookup::NotThere => ReadOutcome::not_there(),
        platform::Lookup::Unreadable(err) => ReadOutcome::unreadable(err.to_string()),
    }
}

fn entry_kind(kind: platform::FileEntryKind) -> EntryKind {
    match kind {
        platform::FileEntryKind::File => EntryKind::File,
        platform::FileEntryKind::Directory => EntryKind::Directory,
        platform::FileEntryKind::Link => EntryKind::Link,
        platform::FileEntryKind::Other => EntryKind::Other,
    }
}

/// Folders and files, through `platform::leftover_reads`.
#[derive(Debug, Default, Clone, Copy)]
pub struct PlatformLeftoverFileSystem;

impl LeftoverFileSystem for PlatformLeftoverFileSystem {
    fn entry_kind(&self, path: &str) -> ReadOutcome<EntryKind> {
        outcome(platform::entry_kind(path).map(entry_kind))
    }

    fn list_folder(&self, path: &str) -> ReadOutcome<Vec<DirectoryEntry>> {
        outcome(platform::list_directory(path).map(|entries| {
            entries
                .into_iter()
                .map(|entry| DirectoryEntry {
                    name: entry.name,
                    path: entry.path,
                    kind: entry_kind(entry.kind),
                    system: entry.system,
                })
                .collect()
        }))
    }
}

/// Shortcut targets, through `platform::leftover_reads`.
#[derive(Debug, Default, Clone, Copy)]
pub struct PlatformShortcutSource;

impl ShortcutSource for PlatformShortcutSource {
    fn resolve(&self, path: &str) -> ReadOutcome<String> {
        outcome(platform::resolve_shortcut(path))
    }
}

fn platform_key(key: &RegistryKeyPath) -> platform::RegistryKeyAddress {
    platform::RegistryKeyAddress {
        hive: match key.hive {
            RegistryHive::LocalMachine => platform::RegistryHive::LocalMachine,
            RegistryHive::CurrentUser => platform::RegistryHive::CurrentUser,
        },
        view: match key.view {
            RegistryView::View64 => platform::RegistryView::View64,
            RegistryView::View32 => platform::RegistryView::View32,
        },
        subpath: key.subpath.clone(),
    }
}

fn registry_value(value: platform::RegistryValue) -> RegistryValue {
    RegistryValue {
        value_type: match value.value_type {
            platform::RegistryValueType::Sz => RegistryValueType::Sz,
            platform::RegistryValueType::ExpandSz => RegistryValueType::ExpandSz,
            platform::RegistryValueType::MultiSz => RegistryValueType::MultiSz,
            platform::RegistryValueType::Dword => RegistryValueType::Dword,
            platform::RegistryValueType::Qword => RegistryValueType::Qword,
            platform::RegistryValueType::Binary => RegistryValueType::Binary,
            platform::RegistryValueType::None => RegistryValueType::None,
        },
        data: match value.data {
            platform::RegistryValueData::Text(text) => RegistryValueData::Text(text),
            platform::RegistryValueData::MultiText(texts) => RegistryValueData::MultiText(texts),
            platform::RegistryValueData::Number(number) => RegistryValueData::Number(number),
            platform::RegistryValueData::Binary(bytes) => RegistryValueData::Binary(bytes),
        },
    }
}

/// Registry keys and values, through
/// `platform::leftover_reads`.
#[derive(Debug, Default, Clone, Copy)]
pub struct PlatformRegistrySearchSource;

impl RegistrySearchSource for PlatformRegistrySearchSource {
    fn key_exists(&self, key: &RegistryKeyPath) -> ReadOutcome<()> {
        outcome(platform::registry_key_exists(&platform_key(key)))
    }

    fn subkeys(&self, key: &RegistryKeyPath) -> ReadOutcome<Vec<String>> {
        outcome(platform::registry_subkeys(&platform_key(key)))
    }

    fn value_names(&self, key: &RegistryKeyPath) -> ReadOutcome<Vec<String>> {
        outcome(platform::registry_value_names(&platform_key(key)))
    }

    fn read_value(&self, key: &RegistryKeyPath, name: Option<&str>) -> ReadOutcome<RegistryValue> {
        outcome(platform::registry_value(&platform_key(key), name).map(registry_value))
    }
}
