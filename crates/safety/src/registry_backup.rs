//! Backing up registry items before they may be removed.
//!
//! PLAN section 5: registry leftovers are exported to a
//! `.reg` backup first. No backup means no delete (step
//! 5o takes the finished [`RegistryBackup`] as its
//! argument).
//!
//! One key, with everything below it, or one value, is
//! written to a `Windows Registry Editor Version 5` file
//! in `%LOCALAPPDATA%\UpkeepMe\Registry backups`, UTF-16
//! with a byte order mark. Every value type `platform`'s
//! read-only registry reads return is written: `REG_SZ`
//! and `REG_EXPAND_SZ`, `REG_MULTI_SZ`, `REG_DWORD`,
//! `REG_QWORD`, `REG_BINARY` and `REG_NONE`. A type the
//! reader cannot read is an error, not a guess, so the
//! backup fails instead of writing an incomplete file.
//!
//! The text is fully read and formatted before anything is
//! written. The bytes then go through
//! [`crate::export_file::write_export_file`]: a temporary
//! file beside the target, synced and swapped in, so a
//! failed write leaves no half-written backup. Any read or
//! write failure fails the backup.
//!
//! The key header is the address as written
//! ([`RegistryKeyAddress::full_path`]); the view only
//! selects how the key is opened, as `platform` documents.

use std::fmt;
use std::path::{Path, PathBuf};

use platform::{
    Lookup, RegistryKeyAddress, RegistryValue, RegistryValueData, RegistryValueType,
    registry_subkeys, registry_value, registry_value_names,
};

use crate::export_file::write_export_file;

const HEADER: &str = "Windows Registry Editor Version 5";
const MAX_DEPTH: usize = 256;

/// One key's values, in enumeration order, with `None`
/// for the default value.
type KeyValues = Vec<(Option<String>, RegistryValue)>;

/// One key section: its full registry path and its values.
type KeySection = (String, KeyValues);

/// What one backup was taken of: one key with everything
/// below it, or one value of one key (`None` is the
/// default value).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BackupItem {
    Key,
    Value(Option<String>),
}

/// The contents a backup was taken from, in enumeration
/// order: one `(full path, values)` pair per key, with
/// `None` for the default value. Step 5o re-reads the
/// item and compares it with this snapshot before it
/// deletes anything.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RegistrySnapshot {
    pub sections: Vec<KeySection>,
}

/// A finished registry backup: the file that can restore
/// the item, and the item it was taken from. Step 5o
/// requires one of these before it removes anything. The
/// address, the item and the snapshot are private to this
/// crate: only a backup function here can build one, and
/// the removal door reads them through the accessors
/// below, so a caller cannot hand it a made-up backup.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryBackup {
    /// The `.reg` file, in the backups folder.
    pub path: PathBuf,
    /// The registry path the backup was taken from.
    pub target: String,
    address: RegistryKeyAddress,
    item: BackupItem,
    snapshot: RegistrySnapshot,
}

impl RegistryBackup {
    /// The address the backup was taken from, in the hive
    /// and view it was opened with.
    pub(crate) fn address(&self) -> &RegistryKeyAddress {
        &self.address
    }

    /// Whether this backs up a whole key tree or one value.
    pub(crate) fn item(&self) -> &BackupItem {
        &self.item
    }

    /// The contents as they were when the backup was taken.
    pub(crate) fn snapshot(&self) -> &RegistrySnapshot {
        &self.snapshot
    }
}

/// Why a registry backup could not be written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryBackupError {
    pub operation: &'static str,
    pub target: String,
    pub detail: String,
    /// The Windows error code, when Windows gave one.
    pub code: Option<i32>,
}

impl fmt::Display for RegistryBackupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({}): {}", self.operation, self.target, self.detail)
    }
}

impl std::error::Error for RegistryBackupError {}

/// The backups folder under a Local AppData folder:
/// `UpkeepMe\Registry backups`.
pub fn registry_backups_dir(local_appdata: &Path) -> PathBuf {
    local_appdata.join("UpkeepMe").join("Registry backups")
}

/// The backups folder for the current user, from
/// `LOCALAPPDATA`. `None` when it is missing or empty: the
/// caller then guesses no place.
pub fn default_registry_backups_dir() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .filter(|value| !value.is_empty())
        .map(|value| registry_backups_dir(Path::new(&value)))
}

/// Back up one key and every key below it, with all their
/// values, to a new `.reg` file in `backups_dir`. The
/// folder is created when needed. Any read or write
/// failure fails the whole backup and writes nothing.
pub fn backup_registry_key(
    address: &RegistryKeyAddress,
    backups_dir: &Path,
) -> Result<RegistryBackup, RegistryBackupError> {
    let target = address.full_path();
    check_key_path(&target)?;
    let mut sections: Vec<KeySection> = Vec::new();
    collect_key(address, 0, &mut sections)?;
    finish_backup(backups_dir, address, BackupItem::Key, &target, &sections)
}

/// Back up one value of `address` (the default value when
/// `name` is `None`) to a new `.reg` file in
/// `backups_dir`. A value that is not there fails the
/// backup and writes nothing.
pub fn backup_registry_value(
    address: &RegistryKeyAddress,
    name: Option<&str>,
    backups_dir: &Path,
) -> Result<RegistryBackup, RegistryBackupError> {
    let target = address.full_path();
    check_key_path(&target)?;
    if let Some(name) = name {
        check_value_name(name, &target)?;
    }
    let value = read_value(address, name)?;
    let item = BackupItem::Value(name.map(str::to_owned));
    let sections = vec![(target.clone(), vec![(name.map(str::to_owned), value)])];
    finish_backup(backups_dir, address, item, &target, &sections)
}

fn error(operation: &'static str, target: String, detail: String) -> RegistryBackupError {
    RegistryBackupError {
        operation,
        target,
        detail,
        code: None,
    }
}

fn platform_error(err: platform::PlatformError) -> RegistryBackupError {
    let detail = err.to_string();
    let code = err.code().map(|code| code as i32);
    RegistryBackupError {
        operation: err.operation,
        target: err.target,
        detail,
        code,
    }
}

/// Format `sections` and write them as one backup.
fn finish_backup(
    backups_dir: &Path,
    address: &RegistryKeyAddress,
    item: BackupItem,
    target: &str,
    sections: &[KeySection],
) -> Result<RegistryBackup, RegistryBackupError> {
    let text = format_file(sections)?;
    write_backup(backups_dir, target, &text).map(|path| RegistryBackup {
        path,
        target: target.to_owned(),
        address: address.clone(),
        item,
        snapshot: RegistrySnapshot {
            sections: sections.to_vec(),
        },
    })
}

fn lookup<T>(
    result: Lookup<T>,
    operation: &'static str,
    target: &str,
) -> Result<T, RegistryBackupError> {
    match result {
        Lookup::Found(value) => Ok(value),
        Lookup::NotThere => Err(error(
            operation,
            target.to_owned(),
            "registry item is not there".to_owned(),
        )),
        Lookup::Unreadable(err) => Err(platform_error(err)),
    }
}

/// Walk `address` and everything below it, in enumeration
/// order, collecting one `(path, values)` pair per key.
/// Any failed read fails the whole walk.
fn collect_key(
    address: &RegistryKeyAddress,
    depth: usize,
    sections: &mut Vec<KeySection>,
) -> Result<(), RegistryBackupError> {
    let target = address.full_path();
    if depth > MAX_DEPTH {
        return Err(error(
            "read registry key",
            target.clone(),
            "registry tree is deeper than the supported limit".to_owned(),
        ));
    }
    // Every key in the tree, not only the top-level target:
    // a subkey with a bracket or control character cannot be
    // written as a .reg header, so the whole backup fails
    // before anything is written.
    check_key_path(&target)?;
    let values = read_key_values(address)?;
    sections.push((target.clone(), values));
    let subkeys = lookup(
        registry_subkeys(address),
        "enumerate registry subkeys",
        &target,
    )?;
    for subkey in subkeys {
        if subkey.is_empty() {
            return Err(error(
                "enumerate registry subkeys",
                target.clone(),
                "empty subkey name".to_owned(),
            ));
        }
        let child = RegistryKeyAddress {
            hive: address.hive,
            view: address.view,
            subpath: format!(r"{}\{subkey}", address.subpath.trim_end_matches('\\')),
        };
        collect_key(&child, depth + 1, sections)?;
    }
    Ok(())
}

/// Every value of one key, in enumeration order, with
/// `None` for the default value.
fn read_key_values(
    address: &RegistryKeyAddress,
) -> Result<Vec<(Option<String>, RegistryValue)>, RegistryBackupError> {
    let target = address.full_path();
    let names = lookup(
        registry_value_names(address),
        "enumerate registry values",
        &target,
    )?;
    let mut values = Vec::new();
    for name in names {
        let read_name = if name.is_empty() {
            None
        } else {
            Some(name.as_str())
        };
        if let Some(name) = read_name {
            check_value_name(name, &target)?;
        }
        values.push((
            read_name.map(str::to_owned),
            read_value(address, read_name)?,
        ));
    }
    Ok(values)
}

/// One value of `address`, or a backup failure when it is
/// not there or cannot be read.
fn read_value(
    address: &RegistryKeyAddress,
    name: Option<&str>,
) -> Result<RegistryValue, RegistryBackupError> {
    lookup(
        registry_value(address, name),
        "read registry value",
        &address.full_path(),
    )
}

/// A `.reg` key header has no escaping for its components:
/// a component with a bracket or a control character
/// would make an unparseable file, so the backup refuses
/// instead of writing one.
fn check_key_path(target: &str) -> Result<(), RegistryBackupError> {
    for component in target.split('\\') {
        if component.is_empty()
            || component.contains(['[', ']'])
            || component.chars().any(is_control)
        {
            return Err(error(
                "write registry backup",
                target.to_owned(),
                "registry key path cannot be written as a .reg header".to_owned(),
            ));
        }
    }
    Ok(())
}

/// A value name with a control character other than a line
/// break or tab cannot be escaped in a `.reg` string, so
/// the backup refuses instead of writing one.
fn check_value_name(name: &str, target: &str) -> Result<(), RegistryBackupError> {
    if name.chars().any(is_unescapable_control) {
        return Err(error(
            "write registry backup",
            format!("{target}\\{name}"),
            "registry value name cannot be escaped for a .reg file".to_owned(),
        ));
    }
    Ok(())
}

/// The whole file: the version-5 header, then one section
/// per key, separated by a blank line.
fn format_file(sections: &[KeySection]) -> Result<String, RegistryBackupError> {
    let mut out = String::new();
    out.push_str(HEADER);
    out.push_str("\r\n\r\n");
    for (index, (path, values)) in sections.iter().enumerate() {
        if index > 0 {
            out.push_str("\r\n");
        }
        out.push('[');
        out.push_str(path);
        out.push_str("]\r\n");
        for (name, value) in values {
            if let Some(name) = name {
                check_value_name(name, path)?;
            }
            out.push_str(&format_value(name.as_deref(), value)?);
            out.push_str("\r\n");
        }
    }
    Ok(out)
}

/// One value line, without the line break. The default
/// value is written as `@=`. Text with a control
/// character other than a line break or tab goes in hex
/// form, where every byte is exact.
pub(crate) fn format_value(
    name: Option<&str>,
    value: &RegistryValue,
) -> Result<String, RegistryBackupError> {
    let prefix = match name {
        Some(name) => format!("\"{}\"=", escape_quoted(name)),
        None => "@=".to_owned(),
    };
    let Ok(body) = format_body(value) else {
        return Err(error(
            "write registry backup",
            name.unwrap_or("(default)").to_owned(),
            "registry value has a shape this backup cannot write".to_owned(),
        ));
    };
    Ok(format!("{prefix}{body}"))
}

fn format_body(value: &RegistryValue) -> Result<String, ()> {
    match (&value.value_type, &value.data) {
        (RegistryValueType::Sz, RegistryValueData::Text(text)) if !needs_hex_form(text) => {
            Ok(format!("\"{}\"", escape_quoted(text)))
        }
        // `hex(n)` restores as the value type `n`: REG_SZ is
        // 1 and REG_EXPAND_SZ is 2 (windows crate
        // `Win32::System::Registry` constants), so the two
        // must not share one arm.
        (RegistryValueType::Sz, RegistryValueData::Text(text)) => {
            Ok(format!("hex(1):{}", hex_list(&utf16le_bytes(text, true))))
        }
        (RegistryValueType::ExpandSz, RegistryValueData::Text(text)) => {
            Ok(format!("hex(2):{}", hex_list(&utf16le_bytes(text, true))))
        }
        (RegistryValueType::MultiSz, RegistryValueData::MultiText(entries)) => {
            let mut bytes = Vec::new();
            for entry in entries {
                bytes.extend(utf16le_bytes(entry, true));
            }
            bytes.extend_from_slice(&[0, 0]);
            Ok(format!("hex(7):{}", hex_list(&bytes)))
        }
        (RegistryValueType::Dword, RegistryValueData::Number(number)) => {
            let value = u32::try_from(*number).map_err(|_| ())?;
            Ok(format!("dword:{value:08x}"))
        }
        (RegistryValueType::Qword, RegistryValueData::Number(number)) => {
            Ok(format!("hex(b):{}", hex_list(&number.to_le_bytes())))
        }
        (RegistryValueType::Binary, RegistryValueData::Binary(bytes))
        | (RegistryValueType::None, RegistryValueData::Binary(bytes)) => {
            let kind = if value.value_type == RegistryValueType::None {
                "(0)"
            } else {
                ""
            };
            Ok(format!("hex{kind}:{}", hex_list(bytes)))
        }
        _ => Err(()),
    }
}

/// Whether `text` needs hex form: a control character
/// other than a line break or tab has no `.reg` escape.
fn needs_hex_form(text: &str) -> bool {
    text.chars().any(is_unescapable_control)
}

fn is_control(ch: char) -> bool {
    (ch as u32) < 0x20 || ch as u32 == 0x7f
}

/// A control character other than a line break or tab has
/// no `.reg` escape in a quoted string.
fn is_unescapable_control(ch: char) -> bool {
    is_control(ch) && !matches!(ch, '\n' | '\r' | '\t')
}

/// Escape a `.reg` quoted string: backslash, quote, line
/// break, carriage return and tab. Callers refuse or use
/// hex form for any other control character.
pub(crate) fn escape_quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

/// UTF-16 little-endian bytes, with a terminating zero
/// unit when `terminate` is set.
fn utf16le_bytes(text: &str, terminate: bool) -> Vec<u8> {
    let mut units: Vec<u16> = text.encode_utf16().collect();
    if terminate {
        units.push(0);
    }
    units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// A comma-separated hex byte list, wrapped with a
/// backslash continuation so no line grows without bound.
fn hex_list(bytes: &[u8]) -> String {
    let mut out = String::new();
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            if out.len() + 3 > 76 {
                out.push_str(",\\\r\n");
            } else {
                out.push(',');
            }
        }
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

/// Write `text` as UTF-16 with a byte order mark to a new
/// `.reg` file in `backups_dir`, through the export
/// writer's temporary-file swap. The folder is created
/// first, after a link check.
fn write_backup(
    backups_dir: &Path,
    target: &str,
    text: &str,
) -> Result<PathBuf, RegistryBackupError> {
    if backups_dir.as_os_str().is_empty() || !backups_dir.is_absolute() {
        return Err(error(
            "write registry backup",
            backups_dir.display().to_string(),
            "backup folder is empty or not absolute".to_owned(),
        ));
    }
    refuse_unsafe_folder(backups_dir)?;
    std::fs::create_dir_all(backups_dir)
        .map_err(|err| failed("create registry backup folder", backups_dir, &err))?;
    refuse_unsafe_folder(backups_dir)?;
    let mut bytes = Vec::with_capacity(2 + text.encode_utf16().count() * 2);
    bytes.extend_from_slice(&[0xFF, 0xFE]);
    bytes.extend(text.encode_utf16().flat_map(|unit| unit.to_le_bytes()));
    let candidate = unique_candidate(backups_dir, target);
    write_export_file(&candidate, &bytes).map_err(|err| RegistryBackupError {
        operation: err.operation,
        target: err.target,
        detail: err.detail,
        code: err.code,
    })?;
    Ok(candidate)
}

/// A fresh file name for one backup of `target`, unique
/// enough that a second backup of the same key does not
/// overwrite the first.
fn unique_candidate(backups_dir: &Path, target: &str) -> PathBuf {
    let stem: String = target
        .chars()
        .map(|ch| match ch {
            'a'..='z' | 'A'..='Z' | '0'..='9' | '.' | '_' | '-' => ch,
            _ => '_',
        })
        .collect();
    let stem = stem.trim_matches('.').chars().take(120).collect::<String>();
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |duration| duration.as_nanos());
    let mut candidate = backups_dir.join(format!("{stem}-{}-{stamp}.reg", std::process::id()));
    let mut attempt = 1;
    while candidate.exists() {
        candidate = backups_dir.join(format!(
            "{stem}-{}-{stamp}-{attempt}.reg",
            std::process::id()
        ));
        attempt += 1;
    }
    candidate
}

/// The same link rule as the operation log, for a folder
/// instead of a file: refuse a folder that is a link or
/// sits below one. The folder itself may exist as a
/// directory, which the file check would refuse.
fn refuse_unsafe_folder(path: &Path) -> Result<(), RegistryBackupError> {
    for ancestor in path.ancestors() {
        if ancestor.as_os_str().is_empty() {
            continue;
        }
        match std::fs::symlink_metadata(ancestor) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() {
                    return Err(error(
                        "check registry backup path",
                        ancestor.display().to_string(),
                        "registry backup folder is or is below a link".to_owned(),
                    ));
                }
            }
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(failed("check registry backup path", ancestor, &err)),
        }
    }
    Ok(())
}

fn failed(operation: &'static str, path: &Path, err: &std::io::Error) -> RegistryBackupError {
    RegistryBackupError {
        operation,
        target: path.display().to_string(),
        detail: match err.raw_os_error() {
            Some(code) => format!("Windows error {code}"),
            None => err.kind().to_string(),
        },
        code: err.raw_os_error(),
    }
}
