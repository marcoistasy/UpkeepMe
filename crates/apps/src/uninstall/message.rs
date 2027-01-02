//! What the app and its elevated helper say to each other.
//!
//! A message is a few fields with a tab between them. A tab or a
//! backslash inside a field is written `\t` or `\\`. Anything
//! that is not exactly one of the messages below is refused.
//!
//! The helper cannot be asked to run a command: a request names
//! an app, and carries the reviewed command only so that the
//! helper can compare it with its own. It cannot name an app of
//! the current user either, because there is no way to say so.
//!
//! A leftover request names one item and the removed app's
//! uninstall key, and nothing else: no score, no backup, no
//! list of apps. The helper re-reads the key, the inventory
//! and the item itself.

use platform::{RegistryHive, RegistryKeyAddress, UninstallKey};
use upkeepme_core::app::RegistryView;

use super::command::{NoLaunch, Style};
use super::queue::Request;
use super::result::Outcome;

/// Both programs come from one build, so any difference means
/// that one of them is not ours.
pub(crate) const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum MachineTarget {
    /// A machine-wide uninstall entry, by its key's own name.
    Entry {
        view: RegistryView,
        subkey: String,
    },
    Feature(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RunRequest {
    pub target: MachineTarget,
    pub style: Style,
    pub unlocked: bool,
    pub something_ran: bool,
    /// The command that was reviewed. Compared, never run.
    pub program: String,
    pub arguments: String,
}

/// Recycle one leftover folder, by the helper. The helper
/// checks the folder and the complete list of apps itself;
/// the request carries no proof of either.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftoverFolderRequest {
    pub path: String,
    /// The removed app's uninstall key, in either hive.
    pub uninstall_key: UninstallKey,
}

/// What one registry item is: one key with everything below
/// it, or one value of one key (`None` is the default value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftoverRegistryItem {
    Key,
    Value(Option<String>),
}

/// Remove one leftover from the machine's registry, by the
/// helper. Only `HKEY_LOCAL_MACHINE` is accepted: a
/// current-user item belongs to the user who runs the app,
/// and the helper must not read another user's registry.
/// The helper checks the removed app's entry, backs the item
/// up itself, and removes it through the safety door.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftoverRegistryRequest {
    pub address: RegistryKeyAddress,
    pub item: LeftoverRegistryItem,
    /// The removed app's uninstall key, in either hive.
    pub uninstall_key: UninstallKey,
}

/// What the helper did with one leftover request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftoverOutcome {
    /// The folder was recycled to the Recycle Bin.
    Recycled,
    /// The registry item was removed, after the helper's backup.
    RegistryRemoved,
    /// The item was kept, with the reason.
    Kept { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ToHelper {
    Run(RunRequest),
    RecycleLeftover(LeftoverFolderRequest),
    RemoveLeftoverRegistry(LeftoverRegistryRequest),
    Ask(Request),
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum FromHelper {
    Ready {
        version: String,
    },
    WaitingForInstaller,
    LooksStuck(bool),
    CouldNotEnd,
    Done {
        something_ran: bool,
        outcome: Outcome,
    },
    LeftoverDone(LeftoverOutcome),
}

fn join(fields: &[&str]) -> String {
    let fields: Vec<String> = fields
        .iter()
        .map(|field| field.replace('\\', r"\\").replace('\t', r"\t"))
        .collect();
    fields.join("\t")
}

fn split(message: &str) -> Option<Vec<String>> {
    message
        .split('\t')
        .map(|field| {
            let mut text = String::new();
            let mut letters = field.chars();
            while let Some(letter) = letters.next() {
                text.push(match letter {
                    '\\' => match letters.next()? {
                        '\\' => '\\',
                        't' => '\t',
                        _ => return None,
                    },
                    letter => letter,
                });
            }
            Some(text)
        })
        .collect()
}

fn yes_no(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn read_yes_no(text: &str) -> Option<bool> {
    match text {
        "1" => Some(true),
        "0" => Some(false),
        _ => None,
    }
}

/// A key's own name: one level, never a path to another key.
fn is_key_name(name: &str) -> bool {
    !name.is_empty() && name.chars().count() <= 255 && !name.contains(['\\', '\0'])
}

fn hive_word(hive: RegistryHive) -> &'static str {
    match hive {
        RegistryHive::LocalMachine => "machine",
        RegistryHive::CurrentUser => "user",
    }
}

fn view_word(view: platform::RegistryView) -> &'static str {
    match view {
        platform::RegistryView::View64 => "64",
        platform::RegistryView::View32 => "32",
    }
}

fn read_uninstall_key(hive: &str, view: &str, subkey: &str) -> Option<UninstallKey> {
    Some(UninstallKey {
        hive: match hive {
            "machine" => RegistryHive::LocalMachine,
            "user" => RegistryHive::CurrentUser,
            _ => return None,
        },
        view: match view {
            "64" => platform::RegistryView::View64,
            "32" => platform::RegistryView::View32,
            _ => return None,
        },
        subkey: if is_key_name(subkey) && !subkey.chars().any(is_control) {
            subkey.to_owned()
        } else {
            return None;
        },
    })
}

/// The machine's registry only: a current-user item belongs
/// to the user who runs the app, not to the helper.
fn registry_address(hive: &str, view: &str, subpath: &str) -> Option<RegistryKeyAddress> {
    Some(RegistryKeyAddress {
        hive: (hive == "machine").then_some(RegistryHive::LocalMachine)?,
        view: match view {
            "64" => platform::RegistryView::View64,
            "32" => platform::RegistryView::View32,
            _ => return None,
        },
        subpath: is_registry_subpath(subpath).then(|| (*subpath).to_owned())?,
    })
}

/// A drive-letter path, `X:\...`, with no control character.
/// The safety door decides every other question about it.
fn is_drive_path(path: &str) -> bool {
    let bytes = path.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && bytes[2] == b'\\'
        && !path.chars().any(is_control)
}

/// A registry subpath below a hive: backslash-separated
/// segments, none empty, `.` or `..`, no `/`, no control
/// character. The safety door's allowlist decides the rest.
fn is_registry_subpath(subpath: &str) -> bool {
    !subpath.is_empty()
        && !subpath.contains('/')
        && !subpath.chars().any(is_control)
        && subpath
            .split('\\')
            .all(|segment| !segment.is_empty() && segment != "." && segment != "..")
}

/// A registry value name, or the empty text for the default
/// value. Length 255 is the registry's own limit.
fn is_value_name(name: &str) -> bool {
    name.chars().count() <= 255 && !name.chars().any(is_control)
}

fn is_control(ch: char) -> bool {
    (ch as u32) < 0x20 || ch as u32 == 0x7f
}

impl ToHelper {
    pub fn to_text(&self) -> String {
        match self {
            Self::Run(run) => {
                let (kind, name) = match &run.target {
                    MachineTarget::Entry {
                        view: RegistryView::View64,
                        subkey,
                    } => ("entry64", subkey),
                    MachineTarget::Entry {
                        view: RegistryView::View32,
                        subkey,
                    } => ("entry32", subkey),
                    MachineTarget::Feature(name) => ("feature", name),
                };
                let style = match run.style {
                    Style::Quiet => "quiet",
                    Style::OwnWindow => "window",
                };
                join(&[
                    "run",
                    kind,
                    name,
                    style,
                    yes_no(run.unlocked),
                    yes_no(run.something_ran),
                    &run.program,
                    &run.arguments,
                ])
            }
            Self::RecycleLeftover(request) => join(&[
                "leftover-folder",
                &request.path,
                hive_word(request.uninstall_key.hive),
                view_word(request.uninstall_key.view),
                &request.uninstall_key.subkey,
            ]),
            Self::RemoveLeftoverRegistry(request) => {
                let (kind, name) = match &request.item {
                    LeftoverRegistryItem::Key => ("key", None),
                    // The name field is always present for a
                    // value, empty for the default value.
                    LeftoverRegistryItem::Value(name) => {
                        ("value", Some(name.as_deref().unwrap_or("")))
                    }
                };
                let mut fields: Vec<&str> = vec![
                    "leftover-registry",
                    hive_word(request.address.hive),
                    view_word(request.address.view),
                    &request.address.subpath,
                    kind,
                ];
                if let Some(name) = name {
                    fields.push(name);
                }
                fields.extend([
                    hive_word(request.uninstall_key.hive),
                    view_word(request.uninstall_key.view),
                    &request.uninstall_key.subkey,
                ]);
                join(&fields)
            }
            Self::Ask(Request::KeepWaiting) => "keep-waiting".to_owned(),
            Self::Ask(Request::Skip) => "skip".to_owned(),
            Self::Ask(Request::End) => "end".to_owned(),
            Self::Stop => "stop".to_owned(),
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let fields = split(text)?;
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
        Some(match fields.as_slice() {
            ["keep-waiting"] => Self::Ask(Request::KeepWaiting),
            ["skip"] => Self::Ask(Request::Skip),
            ["end"] => Self::Ask(Request::End),
            ["stop"] => Self::Stop,
            [
                "run",
                kind,
                name,
                style,
                unlocked,
                something_ran,
                program,
                arguments,
            ] => {
                let entry = |view| {
                    is_key_name(name).then(|| MachineTarget::Entry {
                        view,
                        subkey: (*name).to_owned(),
                    })
                };
                Self::Run(RunRequest {
                    target: match *kind {
                        "entry64" => entry(RegistryView::View64)?,
                        "entry32" => entry(RegistryView::View32)?,
                        "feature" => MachineTarget::Feature((*name).to_owned()),
                        _ => return None,
                    },
                    style: match *style {
                        "quiet" => Style::Quiet,
                        "window" => Style::OwnWindow,
                        _ => return None,
                    },
                    unlocked: read_yes_no(unlocked)?,
                    something_ran: read_yes_no(something_ran)?,
                    program: (*program).to_owned(),
                    arguments: (*arguments).to_owned(),
                })
            }
            ["leftover-folder", path, hive, view, subkey] => {
                Self::RecycleLeftover(LeftoverFolderRequest {
                    path: is_drive_path(path).then(|| (*path).to_owned())?,
                    uninstall_key: read_uninstall_key(hive, view, subkey)?,
                })
            }
            [
                "leftover-registry",
                hive,
                view,
                subpath,
                "key",
                key_hive,
                key_view,
                subkey,
            ] => Self::RemoveLeftoverRegistry(LeftoverRegistryRequest {
                address: registry_address(hive, view, subpath)?,
                item: LeftoverRegistryItem::Key,
                uninstall_key: read_uninstall_key(key_hive, key_view, subkey)?,
            }),
            [
                "leftover-registry",
                hive,
                view,
                subpath,
                "value",
                name,
                key_hive,
                key_view,
                subkey,
            ] => Self::RemoveLeftoverRegistry(LeftoverRegistryRequest {
                address: registry_address(hive, view, subpath)?,
                item: LeftoverRegistryItem::Value(if is_value_name(name) {
                    if name.is_empty() {
                        None
                    } else {
                        Some((*name).to_owned())
                    }
                } else {
                    return None;
                }),
                uninstall_key: read_uninstall_key(key_hive, key_view, subkey)?,
            }),
            _ => return None,
        })
    }
}

impl FromHelper {
    pub fn to_text(&self) -> String {
        match self {
            Self::Ready { version } => join(&["ready", version]),
            Self::WaitingForInstaller => "waiting".to_owned(),
            Self::LooksStuck(stuck) => join(&["stuck", yes_no(*stuck)]),
            Self::CouldNotEnd => "could-not-end".to_owned(),
            Self::Done {
                something_ran,
                outcome,
            } => {
                let mut fields = vec!["done".to_owned(), yes_no(*something_ran).to_owned()];
                fields.extend(outcome_fields(outcome));
                join(&fields.iter().map(String::as_str).collect::<Vec<_>>())
            }
            Self::LeftoverDone(outcome) => match outcome {
                LeftoverOutcome::Recycled => "leftover-done\trecycled".to_owned(),
                LeftoverOutcome::RegistryRemoved => "leftover-done\tregistry-removed".to_owned(),
                LeftoverOutcome::Kept { reason } => join(&["leftover-done", "kept", reason]),
            },
        }
    }

    pub fn from_text(text: &str) -> Option<Self> {
        let fields = split(text)?;
        let fields: Vec<&str> = fields.iter().map(String::as_str).collect();
        Some(match fields.as_slice() {
            ["ready", version] => Self::Ready {
                version: (*version).to_owned(),
            },
            ["waiting"] => Self::WaitingForInstaller,
            ["stuck", stuck] => Self::LooksStuck(read_yes_no(stuck)?),
            ["could-not-end"] => Self::CouldNotEnd,
            ["done", something_ran, outcome @ ..] => Self::Done {
                something_ran: read_yes_no(something_ran)?,
                outcome: read_outcome(outcome)?,
            },
            ["leftover-done", "recycled"] => Self::LeftoverDone(LeftoverOutcome::Recycled),
            ["leftover-done", "registry-removed"] => {
                Self::LeftoverDone(LeftoverOutcome::RegistryRemoved)
            }
            ["leftover-done", "kept", reason] => Self::LeftoverDone(LeftoverOutcome::Kept {
                reason: (*reason).to_owned(),
            }),
            _ => return None,
        })
    }
}

/// The endings without anything more to say.
const PLAIN: &[(&str, Outcome)] = &[
    (
        "removed",
        Outcome::Removed {
            restart_needed: false,
        },
    ),
    (
        "removed-restart",
        Outcome::Removed {
            restart_needed: true,
        },
    ),
    ("removed-with-another", Outcome::RemovedWithAnother),
    ("no-longer-registered", Outcome::NoLongerRegistered),
    ("changed", Outcome::ChangedSinceReview),
    ("needs-administrator", Outcome::NeedsAdministrator),
    (
        "not-installed-in-program-files",
        Outcome::NotInstalledInProgramFiles,
    ),
    ("needs-own-prompt", Outcome::NeedsOwnPrompt),
    ("prompt-declined", Outcome::PromptDeclined),
    ("helper-lost", Outcome::HelperLost),
    ("restart-to-finish", Outcome::RestartToFinish),
    ("cancelled", Outcome::Cancelled),
    ("another-install", Outcome::AnotherInstallRunning),
    ("still-installed", Outcome::StillInstalled),
    ("steam", Outcome::SteamDidNotFinish),
    ("skipped", Outcome::Skipped),
    ("ended", Outcome::Ended),
    ("too-long", Outcome::TookTooLong),
    ("not-started", Outcome::NotStarted),
    ("no-command", Outcome::CannotStart(NoLaunch::NoCommand)),
];

fn outcome_fields(outcome: &Outcome) -> Vec<String> {
    if let Some((word, _)) = PLAIN.iter().find(|(_, plain)| plain == outcome) {
        return vec![(*word).to_owned()];
    }
    let fields: Vec<&str> = match outcome {
        Outcome::Unreadable { reason } => vec!["unreadable", reason],
        Outcome::CannotStart(NoLaunch::ProgramMissing { command }) => vec!["missing", command],
        Outcome::CannotStart(NoLaunch::Refused { command, reason }) => {
            vec!["refused", command, reason]
        }
        Outcome::StartFailed { reason, code: None } => vec!["start-failed", reason],
        Outcome::StartFailed {
            reason,
            code: Some(code),
        } => return vec!["start-failed".to_owned(), reason.clone(), code.to_string()],
        Outcome::Failed { code } => return vec!["failed".to_owned(), code.to_string()],
        // In `PLAIN`; a test checks that none is missing.
        _ => vec!["not-started"],
    };
    fields.into_iter().map(str::to_owned).collect()
}

fn read_outcome(fields: &[&str]) -> Option<Outcome> {
    if let [word] = fields
        && let Some((_, outcome)) = PLAIN.iter().find(|(plain, _)| plain == word)
    {
        return Some(outcome.clone());
    }
    let text = |text: &&str| (*text).to_owned();
    Some(match fields {
        ["unreadable", reason] => Outcome::Unreadable {
            reason: text(reason),
        },
        ["missing", command] => Outcome::CannotStart(NoLaunch::ProgramMissing {
            command: text(command),
        }),
        ["refused", command, reason] => Outcome::CannotStart(NoLaunch::Refused {
            command: text(command),
            reason: text(reason).into(),
        }),
        ["start-failed", reason] => Outcome::StartFailed {
            reason: text(reason),
            code: None,
        },
        ["start-failed", reason, code] => Outcome::StartFailed {
            reason: text(reason),
            code: Some(code.parse().ok()?),
        },
        ["failed", code] => Outcome::Failed {
            code: code.parse().ok()?,
        },
        _ => return None,
    })
}
