//! The words for every `Outcome` a run can end an app with.
//!
//! `word` replaces the row state's usual word when it is not
//! empty; `detail` is the line under the row. Every variant is
//! named: there is no catch-all arm, so a new `Outcome` fails
//! to compile here until it gets its words.

use apps::uninstall::result::Outcome;

use crate::RunRowState;
use crate::real_review::no_launch_text;

/// The row state, word and detail for one outcome.
pub struct OutcomeWords {
    pub state: RunRowState,
    pub word: String,
    pub detail: String,
}

pub fn words(outcome: &Outcome) -> OutcomeWords {
    let (state, word, detail) = match outcome {
        Outcome::Removed { restart_needed } => (
            RunRowState::Done,
            String::new(),
            if *restart_needed {
                "Restart Windows to finish".to_owned()
            } else {
                String::new()
            },
        ),
        Outcome::RemovedWithAnother => (
            RunRowState::Done,
            String::new(),
            "Removed together with another app".to_owned(),
        ),
        Outcome::NoLongerRegistered => (
            RunRowState::Skipped,
            "Not found".to_owned(),
            "It was already gone from Windows' list".to_owned(),
        ),
        Outcome::ChangedSinceReview => (
            RunRowState::Skipped,
            String::new(),
            "It changed after you reviewed it. Scan and review it again".to_owned(),
        ),
        Outcome::Unreadable { reason } => (
            RunRowState::Failed,
            String::new(),
            format!("Windows could not read its entry: {reason}."),
        ),
        Outcome::CannotStart(no_launch) => (
            RunRowState::Failed,
            String::new(),
            no_launch_text(no_launch),
        ),
        Outcome::StartFailed { reason, code } => (
            RunRowState::Failed,
            String::new(),
            match code {
                Some(code) => format!("Windows could not start it: {reason} (error {code})."),
                None => format!("Windows could not start it: {reason}."),
            },
        ),
        Outcome::NotInstalledInProgramFiles => (
            RunRowState::Failed,
            String::new(),
            "UpkeepMe must be installed in Program Files for this".to_owned(),
        ),
        Outcome::NeedsAdministrator => (
            RunRowState::Skipped,
            String::new(),
            "It needs administrator rights".to_owned(),
        ),
        Outcome::NeedsOwnPrompt => (
            RunRowState::Skipped,
            String::new(),
            "It needs administrator rights".to_owned(),
        ),
        Outcome::PromptDeclined => (
            RunRowState::Skipped,
            String::new(),
            "You said no to the administrator prompt".to_owned(),
        ),
        Outcome::HelperLost => (
            RunRowState::Failed,
            "Unknown".to_owned(),
            "The administrator helper closed. Its uninstaller may still be running".to_owned(),
        ),
        Outcome::RestartToFinish => (
            RunRowState::Skipped,
            "Restart needed".to_owned(),
            "Restart Windows to finish removing it".to_owned(),
        ),
        Outcome::Cancelled => (
            RunRowState::Skipped,
            "Cancelled".to_owned(),
            "Its uninstaller was cancelled".to_owned(),
        ),
        Outcome::AnotherInstallRunning => (
            RunRowState::Skipped,
            String::new(),
            "Another installation was still running".to_owned(),
        ),
        Outcome::Failed { code } => (
            RunRowState::Failed,
            String::new(),
            format!("Its uninstaller ended with error {code}."),
        ),
        Outcome::StillInstalled => (
            RunRowState::Failed,
            String::new(),
            "Its uninstaller ended, but the app is still installed".to_owned(),
        ),
        Outcome::SteamDidNotFinish => (
            RunRowState::Skipped,
            "Unknown".to_owned(),
            "Steam had not finished. It may still be removing it".to_owned(),
        ),
        Outcome::Skipped => (
            RunRowState::Skipped,
            String::new(),
            "You went on. Its uninstaller may still be running".to_owned(),
        ),
        Outcome::Ended => (
            RunRowState::Failed,
            "Ended".to_owned(),
            "You ended its uninstaller. The app may be partly removed".to_owned(),
        ),
        Outcome::TookTooLong => (
            RunRowState::Failed,
            "Unknown".to_owned(),
            "Still running after half an hour. UpkeepMe left it running".to_owned(),
        ),
        Outcome::NotStarted => (
            RunRowState::Skipped,
            "Not started".to_owned(),
            String::new(),
        ),
    };
    OutcomeWords {
        state,
        word,
        detail,
    }
}
