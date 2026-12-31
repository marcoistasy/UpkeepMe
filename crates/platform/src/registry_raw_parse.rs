//! Pure derivations from raw registry values: flags, hidden
//! value names, updates, protected names and the registry-only
//! uninstaller type. No registry access, so every rule is
//! tested directly; [`crate::registry_raw`] reads the values
//! and calls these.
//!
//! Behaviour port of `GetKeyFuzzy`, `GetIsUpdate` and
//! `GetUninstallerType` in `ref/bcu/source/UninstallTools/Factory/RegistryFactory.cs`
//! (BCU, Apache-2.0) and of `Test-UninstallEntryFlag`,
//! `Test-UninstallEntryIsUpdate` and `$script:ProtectedApps`
//! in `ref/mole/bin/uninstall.ps1` (Mole, GPL-3.0).

use crate::registry_raw::RawValue;
use upkeepme_core::app::UninstallerType;

/// The text spelling of a raw value, as .NET's
/// `GetStringSafe` produced it through `ToString()`: a
/// number reads back as its decimal spelling.
pub(crate) fn text_of(raw: &RawValue) -> String {
    match raw {
        RawValue::Text(text) => text.clone(),
        RawValue::Number(number) => number.to_string(),
    }
}

/// Whether `value_name` is a hidden variant of `wanted`:
/// it starts with `wanted`, case-insensitively.
pub(crate) fn fuzzy_name_match(value_name: &str, wanted: &str) -> bool {
    // `get` returns `None` when `wanted.len()` would split a
    // multi-byte character in `value_name`, instead of
    // panicking on a byte slice.
    value_name
        .get(..wanted.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(wanted))
}

/// The first candidate whose text spelling is non-empty.
pub(crate) fn first_nonempty_text(candidates: &[RawValue]) -> Option<String> {
    candidates.iter().map(text_of).find(|text| !text.is_empty())
}

pub(crate) fn parse_flag(raw: Option<&RawValue>) -> bool {
    let Some(raw) = raw else {
        return false;
    };
    match raw {
        RawValue::Number(number) => *number != 0,
        RawValue::Text(text) => {
            let trimmed = text.trim();
            if trimmed.eq_ignore_ascii_case("true") {
                return true;
            }
            if trimmed.eq_ignore_ascii_case("false") {
                return false;
            }
            trimmed.parse::<i64>().is_ok_and(|number| number != 0)
        }
    }
}

/// An update has a parent key, a `ReleaseType` containing
/// `Update` or `Hotfix`, or a default value starting with
/// `KB` and digits, as BCU's `GetIsUpdate` decides (Mole's
/// regex needs at least six digits; BCU's ordinal check
/// only needs the first and last characters to be digits).
pub(crate) fn is_update(
    parent_key_name: Option<&str>,
    release_type: Option<&str>,
    default_value: Option<&str>,
) -> bool {
    if parent_key_name.is_some_and(|value| !value.trim().is_empty()) {
        return true;
    }
    if release_type.is_some_and(|value| {
        let lower = value.to_ascii_lowercase();
        lower.contains("update") || lower.contains("hotfix")
    }) {
        return true;
    }
    match default_value {
        Some(value) => {
            value.len() > 6
                && value.starts_with("KB")
                && value.as_bytes()[2].is_ascii_digit()
                && value.as_bytes()[value.len() - 1].is_ascii_digit()
        }
        None => false,
    }
}

/// Mole's `$script:ProtectedApps`, in full and in order.
/// PowerShell `-like` patterns: `*` and `?` are wildcards
/// and matching is case-insensitive.
pub(crate) const PROTECTED_APPS: &[&str] = &[
    "Microsoft Windows",
    "Windows Feature Experience Pack",
    "Microsoft Edge",
    "Microsoft Edge WebView2",
    "Windows Security",
    "Microsoft Visual C++ *",
    "Microsoft .NET *",
    ".NET Desktop Runtime*",
    "Microsoft Update Health Tools",
    "NVIDIA Graphics Driver*",
    "AMD Software*",
    "Intel*Driver*",
];

/// Protected means only `NoRemove` or a protected name.
/// System components and updates keep their own flags;
/// they are not protected by that alone.
pub(crate) fn is_protected(no_remove: bool, protected_by_name: bool) -> bool {
    no_remove || protected_by_name
}

pub(crate) fn is_protected_app_name(name: &str) -> bool {
    PROTECTED_APPS
        .iter()
        .any(|pattern| wildcard_match(pattern, name))
}

/// PowerShell `-like` matching for the patterns in
/// `PROTECTED_APPS`: `*` matches any run, `?` one
/// character, everything else literal, case-insensitive.
pub(crate) fn wildcard_match(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut pi, mut ti, mut star, mut star_ti) = (0usize, 0usize, None, 0usize);
    while ti < text.len() {
        if pi < pattern.len() && (pattern[pi] == '?' || pattern[pi].eq_ignore_ascii_case(&text[ti]))
        {
            pi += 1;
            ti += 1;
        } else if pi < pattern.len() && pattern[pi] == '*' {
            star = Some(pi);
            star_ti = ti;
            pi += 1;
        } else if let Some(star_pi) = star {
            pi = star_pi + 1;
            star_ti += 1;
            ti = star_ti;
        } else {
            return false;
        }
    }
    while pi < pattern.len() && pattern[pi] == '*' {
        pi += 1;
    }
    pi == pattern.len()
}

/// The uninstaller type from the registry alone, in BCU's
/// order: the `WindowsInstaller` flag, an `Inno Setup:`
/// value name, a `Steam App ` subkey, then what the
/// command itself shows. NSIS is shown only by a `Nullsoft`
/// marker in the command; BCU and Mole read the marker
/// from the uninstaller file, which this step does not open.
pub(crate) fn detect_uninstaller_type(
    windows_installer: bool,
    value_names: &[String],
    subkey: &str,
    uninstall_string: Option<&str>,
) -> UninstallerType {
    if windows_installer {
        return UninstallerType::Msiexec;
    }
    if value_names.iter().any(|name| name.contains("Inno Setup:")) {
        return UninstallerType::InnoSetup;
    }
    if subkey.starts_with("Steam App ") {
        return UninstallerType::Steam;
    }
    let Some(command) = uninstall_string else {
        return UninstallerType::Unknown;
    };
    let lower = command.to_ascii_lowercase();
    if lower.contains("steam://uninstall/") {
        return UninstallerType::Steam;
    }
    if lower.contains("msiexec ") || lower.contains("msiexec.exe") || lower.ends_with(".msi") {
        return UninstallerType::Msiexec;
    }
    if lower.contains(r"\package cache\{") && lower.contains("}\\") && lower.contains(".exe") {
        return UninstallerType::Msiexec;
    }
    if lower.contains("nullsoft") {
        return UninstallerType::Nsis;
    }
    UninstallerType::Unknown
}
