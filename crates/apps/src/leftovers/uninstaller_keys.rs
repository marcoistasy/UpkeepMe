//! The app's uninstall records and Windows Installer's
//! records for it.
//!
//! Behaviour port of `UninstallerKeySearcher` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/UninstallerKeySearcher.cs`,
//! of `ConvertBetweenUpgradeAndProductCode` in
//! `ref/bcu/source/KlocTools/IO/MsiTools.cs` and of the
//! `Reverse` helper in
//! `ref/bcu/source/KlocTools/Extensions/StringExtensions.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. First, each of the app's uninstall keys (the facts
//!    step 5d kept in [`AppSnapshot::registry_keys`]) is
//!    re-read. A key that still exists is listed with
//!    `IsUninstallerRegistryKey` (20) — BCU's
//!    `RegKeyStillExists`, which reads the single
//!    `RegistryPath`; this port checks every key the app
//!    was found under. A failed read is a problem, never
//!    "gone".
//! 2. Then, only for an `Msiexec` app with a bundle
//!    (product) key, the subkeys of
//!    `SOFTWARE\Classes\Installer\Products`, `Features`
//!    and `Patches` on the machine are enumerated, and
//!    the subkeys of `Products`, `Patches` and
//!    `Components` under
//!    `SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\<current user SID>`
//!    when a SID is supplied and longer than nine
//!    characters (BCU's static guard). A parent that is
//!    not there lists nothing; a parent that could not
//!    be read is a problem, and the other parents are
//!    still enumerated.
//! 3. A subkey whose name equals, case-insensitively,
//!    the bundle key converted between product and
//!    upgrade form is listed with `ExplicitConnection`
//!    (4). The conversion splits the key's hex form
//!    (without dashes) by pattern `8, 4, 4, 2, 2, 2, 2, 2,
//!    2, 2, 2`, reverses each chunk, and joins them.
//! 4. The bundle key comes from the snapshot's facts, as
//!    BCU's `GetGuid` falls back: first a registry key
//!    named by a braced GUID, then the first braced GUID
//!    in the uninstall command. The `BundleProviderKey`
//!    registry value BCU reads first is not kept by step
//!    5d, so a key that only that value names is unknown
//!    here and this search does nothing — the same
//!    limitation step 5g documents.
//! 5. Every item under `SOFTWARE\Classes\Installer` or
//!    under `Installer\UserData` belongs to Windows
//!    Installer, so it is listed without a tick box.
//!    The app's own uninstall key is not in either
//!    place and keeps its tick box.

use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, ScanProblem};
use upkeepme_core::app::{RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one uninstaller-key search found: the leftovers,
/// and one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UninstallerKeySearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the app's uninstall keys that still exist, and,
/// for an `Msiexec` app, Windows Installer's subkeys
/// matching its bundle key. `current_user_sid` supplies
/// the SID for the `Installer\UserData` places; `None`
/// or a SID of nine characters or fewer skips them, as
/// BCU does.
pub fn find_uninstaller_keys(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
    current_user_sid: Option<&str>,
) -> UninstallerKeySearchResult {
    let mut leftovers = Vec::new();
    let mut problems = Vec::new();
    for key in &target.registry_keys {
        let path = RegistryKeyPath::from_key_ref(key);
        match source.key_exists(&path) {
            ReadOutcome::Found(()) => leftovers.push(Leftover::new(
                LeftoverKind::RegistryKey,
                path.full_path(),
                target.app.id.clone(),
                [ConfidenceReason::IsUninstallerRegistryKey],
            )),
            ReadOutcome::NotThere => {}
            ReadOutcome::Unreadable { reason } => {
                problems.push(ScanProblem::new("registry", path.full_path(), reason));
            }
        }
    }
    if target.app.uninstaller_type == upkeepme_core::app::UninstallerType::Msiexec
        && let Some(bundle_key) = bundle_provider_key(&target.registry_keys, &target.app)
    {
        let upgrade_key = convert_between_upgrade_and_product_code(&bundle_key);
        for parent in installer_subkey_paths(current_user_sid) {
            match source.subkeys(&parent) {
                ReadOutcome::Found(names) => {
                    for name in names {
                        if name.eq_ignore_ascii_case(&upgrade_key) {
                            let mut leftover = Leftover::new(
                                LeftoverKind::RegistryKey,
                                format!("{}\\{name}", parent.full_path()),
                                target.app.id.clone(),
                                [ConfidenceReason::ExplicitConnection],
                            );
                            leftover.set_tickable(false);
                            leftovers.push(leftover);
                        }
                    }
                }
                ReadOutcome::NotThere => {}
                ReadOutcome::Unreadable { reason } => {
                    problems.push(ScanProblem::new("registry", parent.full_path(), reason));
                }
            }
        }
    }
    UninstallerKeySearchResult {
        leftovers,
        problems,
    }
}

/// BCU's `InstallerSubkeyPaths`: the three
/// `Classes\Installer` parents, then the three
/// `UserData` parents for the current user when a usable
/// SID is supplied.
fn installer_subkey_paths(current_user_sid: Option<&str>) -> Vec<RegistryKeyPath> {
    let mut paths = vec![
        kp(r"SOFTWARE\Classes\Installer\Products"),
        kp(r"SOFTWARE\Classes\Installer\Features"),
        kp(r"SOFTWARE\Classes\Installer\Patches"),
    ];
    if let Some(sid) = current_user_sid.filter(|sid| !sid.is_empty() && sid.len() > 9) {
        let base = format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\{sid}");
        paths.extend([
            kp(&format!(r"{base}\Products")),
            kp(&format!(r"{base}\Patches")),
            kp(&format!(r"{base}\Components")),
        ]);
    }
    paths
}

fn kp(subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

/// The registry-key address of a [`RegistryKeyRef`]:
/// the uninstall root for its view, then its subkey.
impl RegistryKeyPath {
    fn from_key_ref(key: &upkeepme_core::app::RegistryKeyRef) -> Self {
        let base = match key.view {
            RegistryView::View64 => r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall",
            RegistryView::View32 => {
                r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"
            }
        };
        RegistryKeyPath {
            hive: key.hive,
            view: RegistryView::View64,
            subpath: format!(r"{base}\{}", key.subkey),
        }
    }
}

/// BCU's `MsiTools.ConvertBetweenUpgradeAndProductCode`:
/// split the hex form by the registry format pattern,
/// reverse each chunk, and join. A key that is not
/// 32 hex digits converts to itself, so it matches
/// nothing meaningful.
fn convert_between_upgrade_and_product_code(key: &str) -> String {
    let hex: String = key.chars().filter(|ch| ch.is_ascii_hexdigit()).collect();
    if hex.len() != 32 {
        return key.to_owned();
    }
    let mut converted = String::with_capacity(32);
    let mut index = 0;
    for length in [8usize, 4, 4, 2, 2, 2, 2, 2, 2, 2, 2] {
        converted.extend(hex[index..index + length].chars().rev());
        index += length;
    }
    converted
}

/// The snapshot's bundle key, as BCU's `GetGuid` falls
/// back from the registry value it reads first (not kept
/// by step 5d): a registry key named by a braced GUID,
/// then the first braced GUID in the uninstall command.
/// Returned unbraced, as `Guid.ToString()` is.
fn bundle_provider_key(
    keys: &[upkeepme_core::app::RegistryKeyRef],
    app: &upkeepme_core::app::App,
) -> Option<String> {
    let unbraced = |candidate: &str| -> Option<String> {
        is_braced_guid(candidate).then(|| {
            candidate
                .strip_prefix('{')
                .and_then(|rest| rest.strip_suffix('}'))
                .unwrap_or(candidate)
                .to_owned()
        })
    };
    keys.iter()
        .map(|key| key.subkey.as_str())
        .find_map(unbraced)
        .or_else(|| {
            app.uninstall_command.as_known().and_then(|command| {
                let start = command.find('{')?;
                let end = command[start..].find('}')? + start;
                unbraced(&command[start..=end])
            })
        })
}

/// Whether `text` is a braced GUID: `{8-4-4-4-12}` in
/// hexadecimal.
fn is_braced_guid(text: &str) -> bool {
    let Some(inner) = text
        .strip_prefix('{')
        .and_then(|rest| rest.strip_suffix('}'))
    else {
        return false;
    };
    let groups: Vec<&str> = inner.split('-').collect();
    groups.len() == 5
        && groups.iter().map(|group| group.len()).collect::<Vec<_>>() == [8, 4, 4, 4, 12]
        && inner
            .chars()
            .all(|digit| digit == '-' || digit.is_ascii_hexdigit())
}
