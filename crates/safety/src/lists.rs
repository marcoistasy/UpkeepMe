//! The protected-path lists, ported in full from Mole's
//! `lib/core/base.ps1` (lines 196-280). Mole is GPL-3.0; this is a
//! behaviour port, not a translation of the PowerShell.
//!
//! `ProtectedPaths` is kept as 15 source entries before duplicates
//! are removed, exactly as written: the first eight are literals,
//! the next four are environment variables and the last three are
//! environment variables joined to a Defender subpath. A caller
//! builds the deduplicated runtime list from [`SystemLocations`]
//! with [`protected_paths`]; a missing environment variable is
//! never silently skipped there (see [`RefusalReason`] in the crate
//! root and `check`).
//!
//! `DefaultWhitelistPatterns` (16 entries, `base.ps1:167`) is
//! deliberately not ported here: it belongs to step 2c, exclusions.

use crate::RefusalReason;
use crate::locations::SystemLocations;

/// One entry of Mole's `$script:ProtectedPaths` or
/// `$script:ExactProtectedPaths`, before environment expansion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectedPathSource {
    /// A literal path as written in `base.ps1`.
    Literal(&'static str),
    /// A whole environment variable, e.g. `SYSTEMROOT`.
    Env(&'static str),
    /// An environment variable joined to a fixed subpath, e.g.
    /// `$env:ProgramFiles` plus `Windows Defender`.
    EnvSubpath {
        var: &'static str,
        subpath: &'static str,
    },
}

impl ProtectedPathSource {
    /// The environment variable name, or the literal itself.
    /// Used as the `location` of
    /// [`RefusalReason::SystemLocationUnavailable`].
    pub fn location_name(&self) -> &'static str {
        match self {
            Self::Literal(path) => path,
            Self::Env(var) => var,
            Self::EnvSubpath { var, .. } => var,
        }
    }

    /// The path this entry expands to under `locations`, or `None`
    /// when the variable it needs is empty. Callers must treat
    /// `None` as "refuse everything", never as "skip this entry".
    pub fn value(&self, locations: &SystemLocations) -> Option<String> {
        let base = match self {
            Self::Literal(path) => return Some((*path).to_owned()),
            Self::Env(var) => env_value(var, locations)?,
            Self::EnvSubpath { var, .. } => env_value(var, locations)?,
        };
        match self {
            Self::Literal(_) | Self::Env(_) => Some(base),
            Self::EnvSubpath { subpath, .. } => {
                Some(format!("{}\\{subpath}", base.trim_end_matches('\\')))
            }
        }
    }
}

fn env_value(var: &str, locations: &SystemLocations) -> Option<String> {
    let value = match var {
        "SYSTEMROOT" => &locations.system_root,
        "WINDIR" => &locations.windir,
        "ProgramFiles" => &locations.program_files,
        "ProgramFiles(x86)" => &locations.program_files_x86,
        "ProgramData" => &locations.program_data,
        "USERPROFILE" => &locations.user_profile,
        "LOCALAPPDATA" => &locations.local_appdata,
        _ => return None,
    };
    if value.trim().is_empty() {
        None
    } else {
        Some(value.clone())
    }
}

/// Mole's `$script:ProtectedPaths`, all 15 entries before
/// duplicates are removed.
pub const PROTECTED_PATH_SOURCES: [ProtectedPathSource; 15] = [
    ProtectedPathSource::Literal(r"C:\Windows"),
    ProtectedPathSource::Literal(r"C:\Windows\System32"),
    ProtectedPathSource::Literal(r"C:\Windows\SysWOW64"),
    ProtectedPathSource::Literal(r"C:\Program Files"),
    ProtectedPathSource::Literal(r"C:\Program Files (x86)"),
    ProtectedPathSource::Literal(r"C:\Program Files\Windows Defender"),
    ProtectedPathSource::Literal(r"C:\Program Files (x86)\Windows Defender"),
    ProtectedPathSource::Literal(r"C:\ProgramData\Microsoft\Windows Defender"),
    ProtectedPathSource::Env("SYSTEMROOT"),
    ProtectedPathSource::Env("WINDIR"),
    ProtectedPathSource::Env("ProgramFiles"),
    ProtectedPathSource::Env("ProgramFiles(x86)"),
    ProtectedPathSource::EnvSubpath {
        var: "ProgramFiles",
        subpath: r"Windows Defender",
    },
    ProtectedPathSource::EnvSubpath {
        var: "ProgramFiles(x86)",
        subpath: r"Windows Defender",
    },
    ProtectedPathSource::EnvSubpath {
        var: "ProgramData",
        subpath: r"Microsoft\Windows Defender",
    },
];

/// Mole's `$script:ExactProtectedPaths`: the user profile root
/// itself only, never its children.
pub const EXACT_PROTECTED_PATH_SOURCES: [ProtectedPathSource; 1] =
    [ProtectedPathSource::Env("USERPROFILE")];

/// Mole's `$script:ProtectedPathSegments`, matched as whole
/// consecutive path segments wherever they appear, for every
/// purpose.
pub const PROTECTED_PATH_SEGMENTS: [&str; 6] = [
    r"Microsoft\Credentials",
    r"Microsoft\Protect",
    r"Microsoft\Crypto",
    r"Microsoft\Vault",
    r"Microsoft\SystemCertificates",
    r"Microsoft\Windows\Start Menu",
];

/// Mole's `$script:CleanProtectedPathSegments`. These apply only
/// while cleaning, so a project `node_modules\cookies` folder
/// stays removable by other purposes. The caller states the
/// purpose; there is no global switch.
pub const CLEAN_PROTECTED_PATH_SEGMENTS: [&str; 40] = [
    ".ssh",
    ".gnupg",
    ".aws",
    ".azure",
    ".kube",
    ".docker",
    "Login Data",
    "Cookies",
    "Web Data",
    "Local Storage",
    "Session Storage",
    "IndexedDB",
    "Sessions",
    "Local Extension Settings",
    "Sync Extension Settings",
    "Managed Extension Settings",
    "Extension State",
    "Extension Rules",
    "Extension Scripts",
    r"Service Worker\ScriptCache",
    r"Service Worker\Database",
    "Sync Data",
    r"Service Worker\CacheStorage",
    r"Adobe\Common\Team Projects Cache",
    r"pypoetry\Cache\virtualenvs",
    r".yarn\cache",
    r".yarn\berry\cache",
    r"Yarn\Berry\cache",
    r"User\History",
    r".claude\projects",
    r".claude\file-history",
    r".claude\history.jsonl",
    r".claude\plans",
    r".claude\tasks",
    r".claude\plugins",
    r".claude\skills",
    r".codex\sessions",
    r".codex\archived_sessions",
    r".codex\auth.json",
    r".codex\history.jsonl",
];

/// Expand every [`PROTECTED_PATH_SOURCES`] entry under
/// `locations`, in list order, before deduplication. Returns
/// `Err` naming the first location that cannot be read, rather
/// than dropping its entry.
pub fn protected_paths(locations: &SystemLocations) -> Result<Vec<String>, RefusalReason> {
    let mut out = Vec::with_capacity(PROTECTED_PATH_SOURCES.len());
    for source in PROTECTED_PATH_SOURCES {
        match source.value(locations) {
            Some(value) => out.push(value),
            None => {
                return Err(RefusalReason::SystemLocationUnavailable {
                    location: source.location_name(),
                });
            }
        }
    }
    Ok(out)
}
