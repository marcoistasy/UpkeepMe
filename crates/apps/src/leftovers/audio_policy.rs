//! Audio policy records left for the app.
//!
//! Behaviour port of `AudioPolicyConfigScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/AudioPolicyConfigScanner.cs`
//! and of `GetStringSafe` in
//! `ref/bcu/source/KlocTools/Extensions/RegistryKeyExtensions.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. An unknown or blank install folder lists nothing.
//!    BCU also computes the part of the install folder
//!    below its root (`Path.GetPathRoot`) and lists
//!    nothing when the folder has no root or nothing
//!    below it; the computed part is used below.
//! 2. The subkeys of
//!    `SOFTWARE\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore`
//!    under the current user's `SOFTWARE` (BCU's
//!    `KeyCu`) are scanned. A key that is not there
//!    lists nothing; a key that could not be read is a
//!    problem.
//! 3. A subkey is listed when its default value is a
//!    text value containing the install folder below
//!    its root, case-insensitively, as a plain
//!    substring (BCU's `Contains`). A default value
//!    that is not there, is not text, or does not
//!    contain it lists nothing; one that could not be
//!    read is a problem and the other subkeys are still
//!    read. Text is taken up to the first NUL, as with
//!    `GetStringSafe`.
//! 4. A listed subkey gets `ExplicitConnection` (4).

use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, RegistryValueData, ScanProblem};
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// What one AudioPolicyConfig search found: the
/// leftovers, and one problem per place that could not
/// be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AudioPolicyConfigSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the PropertyStore records whose default value
/// names the target's install folder.
pub fn find_audio_policy_config(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
) -> AudioPolicyConfigSearchResult {
    let Some(install_folder) = known_trimmed(&target.install_folder) else {
        return AudioPolicyConfigSearchResult::default();
    };
    let Some(unrooted) = unrooted_location(&install_folder) else {
        return AudioPolicyConfigSearchResult::default();
    };
    let parent = RegistryKeyPath {
        hive: RegistryHive::CurrentUser,
        view: RegistryView::View64,
        subpath:
            r"SOFTWARE\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore"
                .to_owned(),
    };
    let names = match source.subkeys(&parent) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return AudioPolicyConfigSearchResult::default(),
        ReadOutcome::Unreadable { reason } => {
            return AudioPolicyConfigSearchResult {
                leftovers: Vec::new(),
                problems: vec![ScanProblem::new("registry", parent.full_path(), reason)],
            };
        }
    };
    let mut result = AudioPolicyConfigSearchResult::default();
    for subkey_name in names {
        let key = child_key(&parent, &subkey_name);
        let value = match source.read_value(&key, None) {
            ReadOutcome::Found(value) => value,
            ReadOutcome::NotThere => continue,
            ReadOutcome::Unreadable { reason } => {
                result
                    .problems
                    .push(ScanProblem::new("registry", key.full_path(), reason));
                continue;
            }
        };
        let RegistryValueData::Text(text) = value.data else {
            continue;
        };
        let text = text.split('\0').next().unwrap_or("");
        if text
            .to_ascii_lowercase()
            .contains(&unrooted.to_ascii_lowercase())
        {
            result.leftovers.push(Leftover::new(
                LeftoverKind::RegistryKey,
                key.full_path(),
                target.app.id.clone(),
                [ConfidenceReason::ExplicitConnection],
            ));
        }
    }
    result
}

fn child_key(parent: &RegistryKeyPath, name: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive: parent.hive,
        view: parent.view,
        subpath: format!("{}\\{name}", parent.subpath.trim_end_matches('\\')),
    }
}

/// The part of a Windows path below its root (the
/// drive root `C:\`, or the UNC root `\\server\share\`),
/// or `None` when the path has no root or nothing but
/// whitespace below it — BCU's guard in both scanners
/// that compute it.
fn unrooted_location(path: &str) -> Option<&str> {
    let rest = if path.len() >= 2
        && path.as_bytes()[1] == b':'
        && path.as_bytes()[0].is_ascii_alphabetic()
    {
        if path.len() >= 3 && matches!(path.as_bytes()[2], b'\\' | b'/') {
            &path[3..]
        } else {
            &path[2..]
        }
    } else if path.starts_with("\\\\") {
        let after_unc = path.strip_prefix("\\\\")?;
        let first = after_unc.find(['\\', '/'])?;
        let second = after_unc[first + 1..]
            .find(['\\', '/'])
            .map(|index| index + first + 1)?;
        &path[second + 1..]
    } else {
        return None;
    };
    (!rest.trim().is_empty()).then_some(rest)
}

/// The known value, trimmed, when it is non-empty.
fn known_trimmed(value: &KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}
