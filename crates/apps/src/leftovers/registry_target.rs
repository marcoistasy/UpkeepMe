//! Which registry item a found leftover names.
//!
//! A found [`Leftover`] carries only a display path: the
//! hive and subpath joined with `\`, and for a value the
//! value name joined after another `\`. The hive's view
//! (64-bit or 32-bit) is not in the path, and a value name
//! may itself contain `\` (Installer Folders value names
//! are folder paths), so the path alone cannot be split
//! back into a key and a value. This module re-reads, only
//! through [`RegistrySearchSource`], to find the key and
//! value that actually exist. Longest keys are tried first,
//! and a split only wins when the value is really read, so
//! a value name with `\` in it is not mistaken for extra
//! key segments. Nothing is guessed: when no split reads,
//! the result is `None` and the caller shows the item
//! without a tick box.

use platform::RegistryKeyAddress;
use upkeepme_core::app::{RegistryHive, RegistryView};
use upkeepme_core::leftovers::LeftoverKind;

use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource};

/// What one registry leftover names: one key with
/// everything below it, or one value of one key (`None`
/// is the default value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryTargetItem {
    Key,
    Value(Option<String>),
}

/// One registry item, identified the way `safety`'s
/// backup and removal doors open it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryTarget {
    pub address: RegistryKeyAddress,
    pub item: RegistryTargetItem,
}

/// Resolve a found registry leftover's display path to
/// the key and value that exist, reading only through
/// `source`. `None` when the path does not read in either
/// view, for a key or a value.
pub fn resolve_registry_target(
    source: &dyn RegistrySearchSource,
    kind: LeftoverKind,
    location: &str,
) -> Option<RegistryTarget> {
    let (hive, subpath) = split_hive(location)?;
    match kind {
        LeftoverKind::RegistryKey => resolve_key(source, hive, subpath),
        LeftoverKind::RegistryValue => resolve_value(source, hive, subpath),
        _ => None,
    }
}

/// The hive and the subpath below it, or `None` when the
/// path does not start with a hive name.
fn split_hive(location: &str) -> Option<(RegistryHive, &str)> {
    let (hive_word, rest) = location.split_once('\\')?;
    if rest.trim().is_empty() {
        return None;
    }
    Some((
        if hive_word.eq_ignore_ascii_case("HKEY_LOCAL_MACHINE") {
            RegistryHive::LocalMachine
        } else if hive_word.eq_ignore_ascii_case("HKEY_CURRENT_USER") {
            RegistryHive::CurrentUser
        } else {
            return None;
        },
        rest,
    ))
}

/// A key that exists, in the 64-bit view first, then the
/// 32-bit view.
fn resolve_key(
    source: &dyn RegistrySearchSource,
    hive: RegistryHive,
    subpath: &str,
) -> Option<RegistryTarget> {
    for view in [RegistryView::View64, RegistryView::View32] {
        let key = RegistryKeyPath {
            hive,
            view,
            subpath: subpath.to_owned(),
        };
        if matches!(source.key_exists(&key), ReadOutcome::Found(())) {
            return Some(RegistryTarget {
                address: address(hive, view, subpath),
                item: RegistryTargetItem::Key,
            });
        }
    }
    None
}

/// A value that reads, longest key first. The whole
/// subpath as a key with the default value is tried
/// first, then each shorter key with the rest as the
/// value name. Within one split, the 64-bit view is
/// tried before the 32-bit view.
fn resolve_value(
    source: &dyn RegistrySearchSource,
    hive: RegistryHive,
    subpath: &str,
) -> Option<RegistryTarget> {
    let segments: Vec<&str> = subpath.split('\\').collect();
    if segments.iter().any(|segment| segment.is_empty()) {
        return None;
    }
    for split in (1..=segments.len()).rev() {
        let key_subpath = segments[..split].join("\\");
        let name = segments
            .get(split..)
            .filter(|rest| !rest.is_empty())
            .map(|rest| rest.join("\\"));
        // A split with no remainder is the default value;
        // one with a remainder names that value.
        for view in [RegistryView::View64, RegistryView::View32] {
            let key = RegistryKeyPath {
                hive,
                view,
                subpath: key_subpath.clone(),
            };
            if matches!(
                source.read_value(&key, name.as_deref()),
                ReadOutcome::Found(_)
            ) {
                return Some(RegistryTarget {
                    address: address(hive, view, &key_subpath),
                    item: RegistryTargetItem::Value(name),
                });
            }
        }
    }
    None
}

fn address(hive: RegistryHive, view: RegistryView, subpath: &str) -> RegistryKeyAddress {
    RegistryKeyAddress {
        hive: match hive {
            RegistryHive::LocalMachine => platform::RegistryHive::LocalMachine,
            RegistryHive::CurrentUser => platform::RegistryHive::CurrentUser,
        },
        view: match view {
            RegistryView::View64 => platform::RegistryView::View64,
            RegistryView::View32 => platform::RegistryView::View32,
        },
        subpath: subpath.to_owned(),
    }
}
