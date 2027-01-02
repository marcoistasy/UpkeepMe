//! One uninstall registry entry, read raw, for app discovery.
//!
//! Behaviour port of `TryCreateFromRegistry` and its helpers in
//! `RegistryFactory.cs` (BCU, Apache-2.0: hidden `*_hidden`
//! values, `EstimatedSize` as kilobytes from a string or a
//! number, `YYYYMMDD` with a `YYYYDDMM` fallback, update
//! detection, `NoRemove` and the registry-only uninstaller
//! type) and of `ConvertFrom-UninstallEntry`,
//! `Test-UninstallEntryFlag`, `Get-EstimatedSizeKB`,
//! `Test-UninstallEntryIsUpdate` and `$script:ProtectedApps`
//! in `ref/mole/bin/uninstall.ps1` (Mole, GPL-3.0: flags as
//! numbers or text, a DWORD above the signed range reading
//! back negative, protected names).
//!
//! This is the same reader as `registry_apps.rs`, not a
//! second one: it opens through `uninstall_subpath` with the
//! plain `Uninstall` path and the view flag, and enumerates
//! through the shared `open_key` / `subkey_names` helpers.
//! `read_uninstall_entries` stays the strict bulk inventory
//! `safety` refuses on; here one unreadable entry is an error
//! for that entry only, so a scan can keep the others.
//!
//! Read-only: `KEY_READ` only. Nothing here opens the
//! uninstaller file: uninstaller detection uses only what the
//! registry itself shows.

use crate::error::PlatformError;
use crate::registry_apps::{
    OwnedKey, UninstallKey, open_key, subkey_names, uninstall_root_path, uninstall_subpath,
    uninstall_view_flags,
};
// Pure derivations live in `registry_raw_parse`; they
// are re-exported here so the tests and this reader use
// one path.
#[allow(unused_imports)]
pub(crate) use crate::registry_raw_parse::{
    PROTECTED_APPS, detect_uninstaller_type, first_nonempty_text, fuzzy_name_match, is_protected,
    is_protected_app_name, is_update, parse_flag, text_of, wildcard_match,
};
use upkeepme_core::app::UninstallerType;
use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS};
use windows::Win32::System::Registry::{
    KEY_READ, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_QWORD, REG_SZ, REG_VALUE_TYPE,
    RegEnumValueW, RegQueryValueExW,
};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// One registry value as read, with its type kept: strings
/// stay text and DWORD/QWORD values stay numbers, so a flag
/// or a size can accept either spelling.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawValue {
    Text(String),
    Number(u64),
}

/// One uninstall registry entry as read, with the values
/// app discovery needs. `estimated_size` keeps its raw
/// spelling (a decimal string for a DWORD, the text as
/// written otherwise) and `install_date` keeps the raw
/// eight characters, so a malformed value becomes `Unknown`
/// with a reason in the caller instead of being dropped
/// here. `system_component`, `no_remove` and
/// `windows_installer` are parsed from a number or text
/// when they read; `None` means the value was missing or
/// unreadable (an unreadable one is also recorded in
/// `problems`). `uninstall_string` falls back to the
/// quiet command when there is no normal one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawRegistryEntry {
    pub key: UninstallKey,
    pub display_name: Option<String>,
    pub publisher: Option<String>,
    pub display_version: Option<String>,
    pub estimated_size: Option<String>,
    pub install_date: Option<String>,
    pub install_location: Option<String>,
    pub display_icon: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
    pub modify_path: Option<String>,
    pub about_url: Option<String>,
    pub parent_key_name: Option<String>,
    pub release_type: Option<String>,
    pub default_value: Option<String>,
    pub system_component: Option<bool>,
    pub no_remove: Option<bool>,
    /// `NoRemove` could not be read, which counts as
    /// protected (fail closed).
    pub no_remove_unreadable: bool,
    pub windows_installer: Option<bool>,
    pub is_update: bool,
    pub protected_by_name: bool,
    /// `no_remove` or a protected name only. System
    /// components and updates keep their own flags and are
    /// not protected by that alone.
    pub protected: bool,
    pub uninstaller_type: UninstallerType,
    /// Every value name on the key, as enumerated.
    pub value_names: Vec<String>,
    /// One entry per value that could not be read: the
    /// field is `None` on this record and the app stays.
    pub problems: Vec<RawFieldProblem>,
}

/// One value that could not be read, with the field
/// name and the reason. The app is still returned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawFieldProblem {
    pub field: String,
    pub reason: String,
}

/// Every uninstall key in all four roots, in hive then view
/// order, plus one problem per root that could not be
/// read. A missing root contributes nothing and is not a
/// problem; an unreadable root becomes a problem while
/// the other roots are still read, so a partial list is
/// reported as partial, never as complete.
pub fn list_uninstall_keys() -> (Vec<UninstallKey>, Vec<PlatformError>) {
    let mut out = Vec::new();
    let mut problems = Vec::new();
    for hive in [
        crate::registry_apps::RegistryHive::LocalMachine,
        crate::registry_apps::RegistryHive::CurrentUser,
    ] {
        for view in [
            crate::registry_apps::RegistryView::View64,
            crate::registry_apps::RegistryView::View32,
        ] {
            let root_path = uninstall_root_path(hive, view);
            let target = format!("{hive:?}\\{root_path} ({view:?})");
            let root = match open_key(
                hive,
                root_path,
                KEY_READ | uninstall_view_flags(hive, view),
                &target,
            ) {
                Ok(Some(root)) => root,
                Ok(None) => continue,
                Err(err) => {
                    problems.push(err);
                    continue;
                }
            };
            match subkey_names(&root, &target) {
                Ok(names) => {
                    for subkey in names {
                        out.push(UninstallKey { hive, view, subkey });
                    }
                }
                Err(err) => problems.push(err),
            }
        }
    }
    (out, problems)
}

/// Read one uninstall entry by key. A key that vanished
/// between listing and reading is an error for this entry
/// only, so the scan reports a problem and continues.
pub fn read_raw_uninstall_entry(key: &UninstallKey) -> Result<RawRegistryEntry, PlatformError> {
    let target = key.full_path();
    let Some(entry) = open_key(
        key.hive,
        &uninstall_subpath(key.hive, key.view, &key.subkey),
        KEY_READ | uninstall_view_flags(key.hive, key.view),
        &target,
    )?
    else {
        return Err(PlatformError::with_code(
            "read uninstall entry",
            target,
            ERROR_FILE_NOT_FOUND.0,
        ));
    };
    let (value_names, names_problem) = match value_names(&entry, &target) {
        Ok(names) => (names, None),
        Err(err) => (Vec::new(), Some(err)),
    };
    let reader = |name: Option<&str>| read_raw_value(&entry, name, &target);
    let mut built = build_entry_from_reader(key.clone(), value_names, &reader);
    if let Some(err) = names_problem {
        built.problems.push(RawFieldProblem {
            field: "(value names)".to_owned(),
            reason: err.to_string(),
        });
    }
    Ok(built)
}

/// A value reader for [`build_entry_from_reader`]: an
/// absent value answers `Ok(None)` and an unreadable
/// one answers `Err`.
type ValueReader<'a> =
    dyn for<'x> Fn(Option<&'x str>) -> Result<Option<RawValue>, PlatformError> + 'a;

/// Build one raw entry from a value reader: one unreadable
/// value makes only that field `None`, records a problem
/// and the entry still comes back. `read` answers `Ok(None)`
/// for an absent value and `Err` for a value that could
/// not be read, as [`read_raw_value`] does.
pub(crate) fn build_entry_from_reader(
    key: UninstallKey,
    value_names: Vec<String>,
    read: &ValueReader<'_>,
) -> RawRegistryEntry {
    let mut problems: Vec<RawFieldProblem> = Vec::new();
    let display_name = string_value_from(read, Some("DisplayName"), &mut problems);
    let quiet_uninstall_string =
        fuzzy_string_value_from(read, "QuietUninstallString", &value_names, &mut problems);
    let normal_uninstall_string =
        fuzzy_string_value_from(read, "UninstallString", &value_names, &mut problems);
    // BCU's GetUninstallString falls back to the quiet
    // command when there is no normal one; a blank normal
    // value counts as no normal command here.
    let uninstall_string = match &normal_uninstall_string {
        Some(value) if !value.trim().is_empty() => normal_uninstall_string,
        _ => quiet_uninstall_string.clone(),
    };
    let system_component = flag_value_from(read, "SystemComponent", &mut problems);
    let no_remove_flag = flag_value_from(read, "NoRemove", &mut problems);
    let windows_installer = flag_value_from(read, "WindowsInstaller", &mut problems);
    let no_remove_unreadable = matches!(no_remove_flag, FlagRead::Unreadable);
    let no_remove = flag_known(no_remove_flag);
    let no_remove_is_true = no_remove == Some(true);
    let parent_key_name = string_value_from(read, Some("ParentKeyName"), &mut problems);
    let release_type = string_value_from(read, Some("ReleaseType"), &mut problems);
    let default_value = string_value_from(read, None, &mut problems);
    let is_update = is_update(
        parent_key_name.as_deref(),
        release_type.as_deref(),
        default_value.as_deref(),
    );
    let protected_by_name = display_name
        .as_deref()
        .is_some_and(|name| is_protected_app_name(name.trim()));
    let uninstaller_type = detect_uninstaller_type(
        windows_installer == FlagRead::Known(true),
        &value_names,
        &key.subkey,
        uninstall_string.as_deref(),
    );
    RawRegistryEntry {
        key,
        display_name,
        publisher: string_value_from(read, Some("Publisher"), &mut problems),
        display_version: string_value_from(read, Some("DisplayVersion"), &mut problems),
        estimated_size: string_value_from(read, Some("EstimatedSize"), &mut problems),
        install_date: string_value_from(read, Some("InstallDate"), &mut problems),
        install_location: string_value_from(read, Some("InstallLocation"), &mut problems),
        display_icon: string_value_from(read, Some("DisplayIcon"), &mut problems),
        uninstall_string,
        quiet_uninstall_string,
        modify_path: string_value_from(read, Some("ModifyPath"), &mut problems),
        about_url: about_url_from(read, &mut problems),
        parent_key_name,
        release_type,
        default_value,
        system_component: flag_known(system_component),
        no_remove,
        no_remove_unreadable,
        windows_installer: flag_known(windows_installer),
        is_update,
        protected_by_name,
        protected: is_protected(no_remove_is_true || no_remove_unreadable, protected_by_name),
        uninstaller_type,
        value_names,
        problems,
    }
}

fn flag_known(flag: FlagRead) -> Option<bool> {
    match flag {
        FlagRead::Known(value) => Some(value),
        FlagRead::Missing | FlagRead::Unreadable => None,
    }
}

#[derive(PartialEq)]
enum FlagRead {
    Missing,
    Known(bool),
    Unreadable,
}

fn record_problem(problems: &mut Vec<RawFieldProblem>, field: &str, err: PlatformError) {
    problems.push(RawFieldProblem {
        field: field.to_owned(),
        reason: err.to_string(),
    });
}

fn string_value_from(
    read: &ValueReader<'_>,
    name: Option<&str>,
    problems: &mut Vec<RawFieldProblem>,
) -> Option<String> {
    match read(name) {
        Ok(Some(raw)) => Some(text_of(&raw)),
        Ok(None) => None,
        Err(err) => {
            record_problem(problems, name.unwrap_or("(default)"), err);
            None
        }
    }
}

fn flag_value_from(
    read: &ValueReader<'_>,
    name: &str,
    problems: &mut Vec<RawFieldProblem>,
) -> FlagRead {
    match read(Some(name)) {
        Ok(Some(raw)) => FlagRead::Known(parse_flag(Some(&raw))),
        Ok(None) => FlagRead::Missing,
        Err(err) => {
            record_problem(problems, name, err);
            FlagRead::Unreadable
        }
    }
}

/// BCU's `GetKeyFuzzy`: the value itself when present,
/// otherwise the first non-empty value whose name starts
/// with it, such as `UninstallString_hidden`. An
/// unreadable value records a problem and the search
/// goes on.
fn fuzzy_string_value_from(
    read: &ValueReader<'_>,
    wanted: &str,
    value_names: &[String],
    problems: &mut Vec<RawFieldProblem>,
) -> Option<String> {
    if let Some(value) = string_value_from(read, Some(wanted), problems) {
        return Some(value);
    }
    let mut candidates = Vec::new();
    for name in value_names {
        if !fuzzy_name_match(name, wanted) {
            continue;
        }
        match read(Some(name)) {
            Ok(Some(raw)) => candidates.push(raw),
            Ok(None) => {}
            Err(err) => record_problem(problems, name, err),
        }
    }
    first_nonempty_text(&candidates)
}

fn about_url_from(read: &ValueReader<'_>, problems: &mut Vec<RawFieldProblem>) -> Option<String> {
    // BCU's GetAboutUrl: the first of URLInfoAbout,
    // URLUpdateInfo and HelpLink that is non-empty and
    // contains a dot.
    for name in ["URLInfoAbout", "URLUpdateInfo", "HelpLink"] {
        if let Some(value) = string_value_from(read, Some(name), problems)
            && !value.is_empty()
            && value.contains('.')
        {
            return Some(value);
        }
    }
    None
}

/// The names of every value on `key`, in enumeration order.
pub(crate) fn value_names(key: &OwnedKey, target: &str) -> Result<Vec<String>, PlatformError> {
    let mut names = Vec::new();
    let mut index: u32 = 0;
    for capacity in [512usize, 2048, 8192, 32768] {
        loop {
            let mut buffer: Vec<u16> = vec![0; capacity];
            let mut name_len: u32 = capacity as u32;
            let mut type_out: u32 = 0;
            let mut size: u32 = 0;
            // unsafe: RegEnumValueW writes the name through
            // `buffer` and its length through `name_len`; both
            // outlive the call.
            let status = unsafe {
                RegEnumValueW(
                    key.0,
                    index,
                    Some(windows::core::PWSTR::from_raw(buffer.as_mut_ptr())),
                    std::ptr::from_mut(&mut name_len),
                    None,
                    Some(std::ptr::from_mut(&mut type_out)),
                    None,
                    Some(std::ptr::from_mut(&mut size)),
                )
            };
            if status == ERROR_NO_MORE_ITEMS {
                return Ok(names);
            }
            if status == ERROR_MORE_DATA {
                break;
            }
            if status.is_err() {
                return Err(PlatformError::with_code(
                    "enumerate registry values",
                    target,
                    status.0,
                ));
            }
            let units = usize::try_from(name_len).unwrap_or(0);
            names.push(String::from_utf16_lossy(&buffer[..units.min(buffer.len())]));
            index += 1;
        }
    }
    Err(PlatformError::with_code(
        "enumerate registry values",
        target,
        ERROR_MORE_DATA.0,
    ))
}

/// Read one value, keeping its type. `Ok(None)` only when
/// the value is absent; any other failure is an error for
/// this entry only.
fn read_raw_value(
    key: &OwnedKey,
    name: Option<&str>,
    target: &str,
) -> Result<Option<RawValue>, PlatformError> {
    let name_buffer = name.map(wide);
    let name_ptr = match name_buffer.as_deref() {
        Some(buffer) => windows::core::PCWSTR::from_raw(buffer.as_ptr()),
        // A null name reads the default value.
        None => windows::core::PCWSTR::null(),
    };
    let mut type_out: REG_VALUE_TYPE = REG_VALUE_TYPE(0);
    let mut size: u32 = 0;
    // unsafe: the first call sizes the buffer; no value
    // pointer is passed, so nothing is written through it.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name_ptr,
            None,
            Some(std::ptr::from_mut(&mut type_out)),
            None,
            Some(std::ptr::from_mut(&mut size)),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    if status.is_err() {
        return Err(PlatformError::with_code(
            "read registry value",
            format!("{target}\\{}", name.unwrap_or("(default)")),
            status.0,
        ));
    }
    if size > 16 * 1024 * 1024 {
        return Err(PlatformError::new(
            "read registry value",
            format!(
                "{target}\\{} (value too large)",
                name.unwrap_or("(default)")
            ),
        ));
    }
    let mut buffer: Vec<u8> = vec![0; size as usize];
    // unsafe: RegQueryValueExW writes through `buffer` and
    // `size`; `buffer` is a Vec kept alive for the call.
    let status = unsafe {
        RegQueryValueExW(
            key.0,
            name_ptr,
            None,
            Some(std::ptr::from_mut(&mut type_out)),
            Some(buffer.as_mut_ptr()),
            Some(std::ptr::from_mut(&mut size)),
        )
    };
    if status.is_err() {
        return Err(PlatformError::with_code(
            "read registry value",
            format!("{target}\\{}", name.unwrap_or("(default)")),
            status.0,
        ));
    }
    Ok(Some(decode_value(type_out, &buffer, target, name)?))
}

fn decode_utf16(buffer: &[u8]) -> Vec<u16> {
    buffer
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

/// Expand `%NAME%` references in a `REG_EXPAND_SZ`
/// value, as .NET does when reading one: known
/// variables are replaced, unknown ones are left as
/// written. Falls back to the text as written when
/// Windows cannot expand it.
pub(crate) fn expand_expand_sz(text: &str) -> String {
    let buffer = wide(text);
    // unsafe: the first call only sizes the buffer; no
    // destination is passed, so nothing is written.
    let needed = unsafe {
        windows::Win32::System::Environment::ExpandEnvironmentStringsW(
            windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            None,
        )
    };
    if needed == 0 {
        return text.to_owned();
    }
    let mut out: Vec<u16> = vec![0; needed as usize];
    // unsafe: ExpandEnvironmentStringsW writes through
    // `out`, a Vec kept alive for the call.
    let written = unsafe {
        windows::Win32::System::Environment::ExpandEnvironmentStringsW(
            windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            Some(&mut out),
        )
    };
    if written == 0 || written > needed {
        return text.to_owned();
    }
    String::from_utf16_lossy(&out)
        .split('\0')
        .next()
        .unwrap_or(text)
        .to_owned()
}

pub(crate) fn decode_value(
    type_out: REG_VALUE_TYPE,
    buffer: &[u8],
    target: &str,
    name: Option<&str>,
) -> Result<RawValue, PlatformError> {
    let label = format!("{target}\\{}", name.unwrap_or("(default)"));
    match type_out {
        REG_SZ => {
            let units: Vec<u16> = decode_utf16(buffer);
            let text = String::from_utf16_lossy(&units);
            let first = text.split('\0').next().unwrap_or("").to_owned();
            Ok(RawValue::Text(first))
        }
        REG_EXPAND_SZ => {
            // .NET expands `REG_EXPAND_SZ` values when
            // reading them, so `%ProgramFiles%` becomes
            // the real folder; plain `REG_SZ` values keep
            // their text exactly as written.
            let units: Vec<u16> = decode_utf16(buffer);
            let text = String::from_utf16_lossy(&units);
            let first = text.split('\0').next().unwrap_or("").to_owned();
            Ok(RawValue::Text(expand_expand_sz(&first)))
        }
        REG_MULTI_SZ => {
            let units: Vec<u16> = decode_utf16(buffer);
            let text = String::from_utf16_lossy(&units);
            let first = text.split('\0').next().unwrap_or("").to_owned();
            Ok(RawValue::Text(first))
        }
        REG_DWORD => {
            if buffer.len() < 4 {
                return Err(PlatformError::new(
                    "read registry value",
                    format!("{label} (short DWORD)"),
                ));
            }
            Ok(RawValue::Number(
                u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]) as u64,
            ))
        }
        REG_QWORD => {
            if buffer.len() < 8 {
                return Err(PlatformError::new(
                    "read registry value",
                    format!("{label} (short QWORD)"),
                ));
            }
            Ok(RawValue::Number(u64::from_le_bytes([
                buffer[0], buffer[1], buffer[2], buffer[3], buffer[4], buffer[5], buffer[6],
                buffer[7],
            ])))
        }
        _ => Err(PlatformError::new(
            "read registry value",
            format!("{label} (unsupported value type {type_out:?})"),
        )),
    }
}
