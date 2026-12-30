//! `--demo-state <name>` opens the scanning pages in one of the states
//! from PLAN.md section 8, "States every page needs", so each can be
//! looked at without waiting for a real failure. Demo mode only.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DemoState {
    Results,
    Scanning,
    Empty,
    Partial,
    /// Like `Partial`, but because the user pressed Stop.
    Stopped,
    Failed,
    Admin,
}

impl DemoState {
    /// Reads `--demo-state` from the command line. Searching for
    /// something that is not there shows "no matches", so it has no name.
    pub fn from_args(args: impl Iterator<Item = String>) -> Result<Self, String> {
        let mut args = args.skip_while(|arg| arg != "--demo-state").skip(1);
        match args.next().as_deref() {
            None | Some("results") => Ok(Self::Results),
            Some("scanning") => Ok(Self::Scanning),
            Some("empty") => Ok(Self::Empty),
            Some("partial") => Ok(Self::Partial),
            Some("failed") => Ok(Self::Failed),
            Some("admin") => Ok(Self::Admin),
            Some(other) => Err(format!(
                "\"{other}\" is not a demo state. Use results, scanning, empty, partial, failed or admin."
            )),
        }
    }

    /// The number the Apps page uses for the same state.
    pub fn apps_state(self) -> i32 {
        match self {
            Self::Scanning => 0,
            Self::Results => 1,
            Self::Empty => 2,
            Self::Partial | Self::Stopped => 4,
            Self::Failed => 5,
            Self::Admin => 6,
        }
    }
}
