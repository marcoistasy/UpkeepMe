//! Program-run counts left in UserAssist.
//!
//! Behaviour port of `UserAssistScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/UserAssistScanner.cs`
//! (BCU, Apache-2.0). The search reads only through
//! [`RegistrySearchSource`] (step 5e).
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. An unknown or blank install folder lists nothing.
//! 2. The places are the `Count` keys under
//!    `SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\UserAssist`
//!    for the current user, one per GUID in
//!    [`USER_ASSIST_GUIDS`], kept exactly as BCU spells
//!    them: the second GUID has no closing brace and
//!    the fourth has two, so those places are unlikely
//!    to exist. A place that is not there lists
//!    nothing; a place that could not be read is a
//!    problem, and the other places are still read.
//! 3. Each value name is decoded with ROT-13. When the
//!    decoded name starts with a braced GUID, that
//!    prefix is replaced by the known-folder path for
//!    the GUID from the `known_folders` map the caller
//!    supplies; without an entry for the GUID the
//!    decoded name is left as it is, so it does not
//!    match a filesystem folder. BCU called
//!    `KnownFolders.GetKnownFolderPath` (a Windows API)
//!    here; this port takes the paths as facts, as
//!    step 5e's rule requires.
//! 4. A decoded name is listed when it is at or below
//!    the install folder, by whole path parts, with
//!    `ExplicitConnection` (4). BCU used a plain
//!    prefix test (`StartsWith`); Phase 5 rule 4
//!    forbids matching a sibling such as `C:\Apps\Acme2`.
//!    The location keeps the original (encoded) value
//!    name: BCU's `DisplayValueName` (the decoded form)
//!    has no field in [`Leftover`].
//! 5. Only the value names are read: the values
//!    themselves are not.

use crate::path_is_at_or_below;
use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, ScanProblem};
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

use super::before::AppSnapshot;

/// BCU's `UserAssistGuids`, in order and spelled
/// exactly as BCU writes them, typos included (see limit
/// 2 above).
pub const USER_ASSIST_GUIDS: [&str; 4] = [
    "{75048700-EF1F-11D0-9888-006097DEACF9}",
    "{5E6AB780-7743-11CF-A12B-00AA004AE837",
    "{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}",
    "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}}",
];

/// What one UserAssist search found: the leftovers, and
/// one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserAssistSearchResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// Find the UserAssist counts naming a program in the
/// target's install folder. `known_folders` maps a
/// braced GUID (as written in the decoded value name)
/// to the folder it stands for.
pub fn find_user_assist(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
    known_folders: &[(&str, &str)],
) -> UserAssistSearchResult {
    let Some(install_folder) = known_trimmed(&target.install_folder) else {
        return UserAssistSearchResult::default();
    };
    let mut result = UserAssistSearchResult::default();
    for guid in USER_ASSIST_GUIDS {
        let key = RegistryKeyPath {
            hive: RegistryHive::CurrentUser,
            view: RegistryView::View64,
            subpath: format!(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{guid}\Count"
            ),
        };
        match source.value_names(&key) {
            ReadOutcome::Found(names) => {
                for value_name in names {
                    let converted = convert_value_name(&value_name, known_folders);
                    if path_is_at_or_below(&converted, &install_folder) {
                        result.leftovers.push(Leftover::new(
                            LeftoverKind::RegistryValue,
                            value_location(&key.full_path(), &value_name),
                            target.app.id.clone(),
                            [ConfidenceReason::ExplicitConnection],
                        ));
                    }
                }
            }
            ReadOutcome::NotThere => {}
            ReadOutcome::Unreadable { reason } => {
                result
                    .problems
                    .push(ScanProblem::new("registry", key.full_path(), reason));
            }
        }
    }
    result
}

/// BCU's `Rot13` decode of a value name, then the
/// known-folder substitution when the decoded name
/// starts with a braced GUID.
fn convert_value_name(value_name: &str, known_folders: &[(&str, &str)]) -> String {
    let decoded = rot13(value_name);
    let Some(guid_end) = decoded.find('}').map(|index| index + 1) else {
        return decoded;
    };
    let guid = &decoded[..guid_end];
    if !is_braced_guid(guid) {
        return decoded;
    }
    let Some(folder) = known_folders
        .iter()
        .find(|(candidate, _)| candidate.eq_ignore_ascii_case(guid))
        .map(|(_, folder)| *folder)
    else {
        return decoded;
    };
    format!("{folder}{}", &decoded[guid_end..])
}

/// ROT-13, as in BCU: letters rotate by 13 in each
/// case, every other character is unchanged.
fn rot13(text: &str) -> String {
    text.chars()
        .map(|ch| match ch {
            'a'..='z' => (b'a' + ((ch as u8 - b'a' + 13) % 26)) as char,
            'A'..='Z' => (b'A' + ((ch as u8 - b'A' + 13) % 26)) as char,
            _ => ch,
        })
        .collect()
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

/// A registry value's location: its key's full path
/// and the value name joined by `\` (the key path alone
/// for the default value).
fn value_location(key: &str, value_name: &str) -> String {
    if value_name.is_empty() {
        key.to_owned()
    } else {
        format!("{key}\\{value_name}")
    }
}

/// The known value, trimmed, when it is non-empty.
fn known_trimmed(value: &KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}
