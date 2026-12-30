//! The system locations the protected lists are built from.
//!
//! Mole reads these straight from the process environment
//! (`$env:SYSTEMROOT`, `$env:ProgramFiles`, ...). Here they are a
//! value the caller supplies, so tests can use fake locations and
//! parallel tests never mutate process-wide environment state.
//! [`SystemLocations::from_env`] is the only reader of the real
//! environment, and every missing or empty variable is a refusal
//! reason, never a skipped entry.

use crate::RefusalReason;

/// The five (plus the two extra) locations Mole's protected lists
/// are expanded from. All fields are raw environment values; they
/// are normalized and resolved when the protected forms are built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemLocations {
    pub system_root: String,
    pub windir: String,
    pub program_files: String,
    pub program_files_x86: String,
    pub program_data: String,
    pub user_profile: String,
    pub local_appdata: String,
    pub appdata: String,
}

impl SystemLocations {
    /// Read every location from the process environment. Fails with
    /// [`RefusalReason::SystemLocationUnavailable`] naming the
    /// first variable that cannot be read or is empty.
    pub fn from_env() -> Result<Self, RefusalReason> {
        Ok(Self {
            system_root: read_env("SYSTEMROOT")?,
            windir: read_env("WINDIR")?,
            program_files: read_env("ProgramFiles")?,
            program_files_x86: read_env("ProgramFiles(x86)")?,
            program_data: read_env("ProgramData")?,
            user_profile: read_env("USERPROFILE")?,
            local_appdata: read_env("LOCALAPPDATA")?,
            appdata: read_env("APPDATA")?,
        })
    }

    /// Whether every location is present and non-empty. A check
    /// with an invalid `SystemLocations` refuses everything, so a
    /// caller that built the value by hand cannot smuggle a
    /// missing entry past the check.
    pub fn validate(&self) -> Result<(), RefusalReason> {
        for (name, value) in [
            ("SYSTEMROOT", &self.system_root),
            ("WINDIR", &self.windir),
            ("ProgramFiles", &self.program_files),
            ("ProgramFiles(x86)", &self.program_files_x86),
            ("ProgramData", &self.program_data),
            ("USERPROFILE", &self.user_profile),
            ("LOCALAPPDATA", &self.local_appdata),
            ("APPDATA", &self.appdata),
        ] {
            if value.trim().is_empty() {
                return Err(RefusalReason::SystemLocationUnavailable { location: name });
            }
        }
        Ok(())
    }
}

fn read_env(name: &'static str) -> Result<String, RefusalReason> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => Err(RefusalReason::SystemLocationUnavailable { location: name }),
    }
}
