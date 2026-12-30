//! The real registered-app inventory, read through the
//! `platform` wrappers, and the path shapes registry values
//! arrive in.
//!
//! [`RealInventorySource`] is the only production
//! implementation of the [`InventorySource`] trait in
//! [`crate::program_folder`]: `safety` reads the four
//! uninstall roots and the Store packages itself, never
//! from a caller-supplied list. Tests use their own fake
//! implementation, available only in `#[cfg(test)]` code.

use crate::program_folder::{InventorySource, RegisteredApp, UninstallEntryState};
use platform::UninstallKey;

/// The production inventory source: every read goes to
/// `platform`, read-only.
pub(crate) struct RealInventorySource;

impl InventorySource for RealInventorySource {
    fn read_inventory(&self) -> Result<Vec<RegisteredApp>, platform::PlatformError> {
        let mut out = Vec::new();
        for entry in platform::read_uninstall_entries()? {
            out.push(RegisteredApp {
                id: entry.key.to_string(),
                install_location: entry.install_location,
                display_icon: entry.display_icon,
                uninstall_string: entry.uninstall_string,
                quiet_uninstall_string: entry.quiet_uninstall_string,
            });
        }
        for package in platform::read_store_packages()? {
            out.push(RegisteredApp {
                id: package.package,
                install_location: Some(package.package_root_folder),
                display_icon: None,
                uninstall_string: None,
                quiet_uninstall_string: None,
            });
        }
        Ok(out)
    }

    fn uninstall_entry_state(
        &self,
        key: &UninstallKey,
    ) -> Result<UninstallEntryState, platform::PlatformError> {
        match platform::uninstall_entry_state(key)? {
            platform::UninstallEntryState::NotFound => Ok(UninstallEntryState::NotFound),
            platform::UninstallEntryState::Present {
                display_name,
                uninstall_string,
                quiet_uninstall_string,
            } => Ok(UninstallEntryState::Present {
                display_name,
                uninstall_string,
                quiet_uninstall_string,
            }),
        }
    }
}

/// Port of Mole's `Get-NormalizedFolderPath` in
/// `ref/mole/bin/uninstall.ps1`: expand `%VAR%` references,
/// trim, strip surrounding quotes, turn `/` into `\`, drop
/// trailing separators, and accept only a drive-letter path
/// with no empty, `.` or `..` segment. Anything else is
/// `None`, which the caller treats as unresolvable.
pub(crate) fn normalize_folder_path(raw: &str) -> Option<String> {
    if raw.trim().is_empty() {
        return None;
    }
    let expanded = expand_environment(raw);
    let text = expanded
        .trim()
        .trim_matches(|c| c == '"' || c == '\'')
        .trim()
        .replace('/', "\\")
        .trim_end_matches('\\')
        .to_owned();
    let bytes = text.as_bytes();
    if bytes.len() < 3 || !bytes[0].is_ascii_alphabetic() || bytes[1] != b':' || bytes[2] != b'\\' {
        return None;
    }
    for segment in text[3..].split('\\') {
        if segment.is_empty() || segment == "." || segment == ".." {
            return None;
        }
        // A reserved device name (CON, NUL, COM1, ...) is not a
        // folder an app can be installed into.
        let stem = segment.split('.').next().unwrap_or("");
        let upper = stem.trim_end_matches(['.', ' ']).to_ascii_uppercase();
        if matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
            || matches!(
                upper.as_str(),
                "COM1"
                    | "COM2"
                    | "COM3"
                    | "COM4"
                    | "COM5"
                    | "COM6"
                    | "COM7"
                    | "COM8"
                    | "COM9"
                    | "LPT1"
                    | "LPT2"
                    | "LPT3"
                    | "LPT4"
                    | "LPT5"
                    | "LPT6"
                    | "LPT7"
                    | "LPT8"
                    | "LPT9"
            )
        {
            return None;
        }
    }
    Some(text)
}

/// Expand `%NAME%` references from the process environment,
/// as PowerShell's `[Environment]::ExpandEnvironmentVariables`
/// does: an unknown name is left as written, so the drive
/// check above then rejects it.
fn expand_environment(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('%') {
        let Some(close) = rest[open + 1..].find('%') else {
            out.push_str(rest);
            return out;
        };
        out.push_str(&rest[..open]);
        let name = &rest[open + 1..open + 1 + close];
        match std::env::var(name).or_else(|_| std::env::var(name.to_uppercase())) {
            Ok(value) => out.push_str(&value),
            Err(_) => out.push_str(&rest[open..open + 2 + close]),
        }
        rest = &rest[open + 2 + close..];
    }
    out.push_str(rest);
    out
}

/// The path of an icon value. An icon value is one path
/// (optionally quoted), possibly with a trailing `,index`
/// suffix naming an icon resource (`"app.ico,0"`). It is
/// not split on whitespace: unquoted values contain spaces
/// (`C:\Program Files\...\app.ico`).
pub(crate) fn first_path_token(text: &str) -> Option<String> {
    let trimmed = text.trim();
    let token = if let Some(rest) = trimmed.strip_prefix('"') {
        rest.split('"').next()?.to_owned()
    } else {
        trimmed.trim_end_matches(['"', '\'']).to_owned()
    };
    let token = match token.rfind(',') {
        Some(index) if token[index + 1..].chars().all(|c| c.is_ascii_digit()) => &token[..index],
        _ => token.as_str(),
    };
    if token.is_empty() {
        None
    } else {
        Some(token.to_owned())
    }
}

/// Every path-shaped token in an uninstall command: each
/// quoted string, plus the first whitespace-delimited token
/// when it is not quoted. A command is checked by its
/// executable, and also by any path it names as an argument.
pub(crate) fn command_path_tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut rest = text.trim();
    while let Some(open) = rest.find('"') {
        let Some(close) = rest[open + 1..].find('"') else {
            break;
        };
        tokens.push(rest[open + 1..open + 1 + close].to_owned());
        rest = &rest[open + 2 + close..];
    }
    if tokens.is_empty()
        && let Some(first) = text.split_whitespace().next()
    {
        tokens.push(first.trim_matches('"').to_owned());
    }
    tokens
}
