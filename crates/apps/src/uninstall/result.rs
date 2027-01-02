//! What happened to an app, and what an exit code means.
//!
//! The codes are from PLAN.md phase 4, Mole's uninstall rules
//! and BCU's `UninstallThread` in `BulkUninstallEntry.cs`
//! (Apache-2.0). BCU treats 3010 as a failure; that is not
//! copied.

use super::command::{Installer, NoLaunch};

/// What an exit code says. The registry has the last word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    Fine,
    /// It worked, and Windows must restart to finish.
    RestartNeeded,
    AlreadyRemoved,
    Cancelled,
    /// Another installation was running.
    Busy,
    /// It did nothing without administrator rights.
    NeedsAdministrator,
    Failed(u32),
}

/// `STATUS_CONTROL_C_EXIT`: its console window was closed.
const CONSOLE_CLOSED: u32 = 0xC000_013A;

pub fn read_exit(installer: Installer, code: u32) -> Exit {
    match (installer, code) {
        (_, 0) => Exit::Fine,
        // Aborted by the user, and by the script, usually after
        // the user cancelled.
        (Installer::Nsis, 1 | 2) => Exit::Cancelled,
        // BCU: "Nsis OK return code".
        (Installer::Nsis, 1627) => Exit::Fine,
        // `ERROR_ELEVATION_REQUIRED`, which `Dism.exe` ends with.
        (Installer::Feature, 740) => Exit::NeedsAdministrator,
        // `ERROR_INSTALL_PACKAGE_NOT_FOUND`.
        (Installer::Store, 0x8007_3CF1) => Exit::AlreadyRemoved,
        // Windows Installer's codes. The bundles that wrap MSI
        // packages pass them on, so they count for every kind.
        (_, 3010 | 1641) => Exit::RestartNeeded,
        (_, 1605) => Exit::AlreadyRemoved,
        (_, 1602) => Exit::Cancelled,
        (_, 1618) => Exit::Busy,
        (_, CONSOLE_CLOSED) => Exit::Cancelled,
        (_, code) => Exit::Failed(code),
    }
}

/// How one app ended up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// Its uninstaller finished and its entry is gone.
    Removed {
        restart_needed: bool,
    },
    /// An earlier uninstall in this run removed it too.
    RemovedWithAnother,
    /// Its entry was gone before anything ran. It may have moved
    /// to a new entry, so this is not called removed.
    NoLongerRegistered,
    /// The entry is not what the user reviewed. Nothing ran.
    ChangedSinceReview,
    /// The entry could not be read. Nothing ran.
    Unreadable {
        reason: String,
    },
    /// There is nothing that can be started.
    CannotStart(NoLaunch),
    /// Windows did not start it.
    StartFailed {
        reason: String,
        code: Option<u32>,
    },
    /// It needs administrator rights. Nothing ran.
    NeedsAdministrator,
    /// A release build is not in Program Files, so the helper
    /// must not be started. Nothing ran, and Windows' prompt
    /// was never shown.
    NotInstalledInProgramFiles,
    /// The helper leaves it to Windows' own prompt, because any
    /// program could have changed it. Nothing ran. The queue
    /// then shows that prompt, so a run never ends with this.
    NeedsOwnPrompt,
    /// The user said no at Windows' prompt. Nothing ran.
    PromptDeclined,
    /// The helper closed while it was at work.
    HelperLost,
    /// It says it worked, but Windows must restart first.
    RestartToFinish,
    Cancelled,
    AnotherInstallRunning,
    Failed {
        code: u32,
    },
    /// It ended without a complaint, and the app is still there.
    StillInstalled,
    /// Steam did not remove it in time.
    SteamDidNotFinish,
    /// The user went on without waiting. It may still be running.
    Skipped,
    /// The user ended it.
    Ended,
    /// Still running after half an hour, and left running.
    TookTooLong,
    /// The run stopped before its turn.
    NotStarted,
}

impl Outcome {
    pub fn is_removed(&self) -> bool {
        matches!(self, Self::Removed { .. } | Self::RemovedWithAnother)
    }

    /// Whether its uninstaller may still be at work. Leftovers
    /// must not be looked for then.
    pub fn may_still_run(&self) -> bool {
        matches!(
            self,
            Self::Skipped | Self::TookTooLong | Self::SteamDidNotFinish | Self::HelperLost
        )
    }
}
