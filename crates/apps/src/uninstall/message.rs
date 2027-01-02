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

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ToHelper {
    Run(RunRequest),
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
