//! Read-only reads for leftover searches: folders and files,
//! shortcut targets and registry keys and values.
//!
//! Every read answers one of three ways, in [`Lookup`]:
//! found, not there, or could not be read. "Not there" is
//! only a Windows not-found error, never a guess from any
//! other failure, so a search can tell a missing folder
//! from an unreadable one and report the second as
//! unknown instead of empty.
//!
//! Registry reads are `KEY_READ` only, through the shared
//! `open_key` / `subkey_names` helpers in `registry_apps.rs`,
//! and shortcut targets come from `IShellLinkW::GetPath`
//! after `IPersistFile::Load` on the `.lnk` file, as in
//! `WindowsTools.ResolveShortcut` in
//! `ref/bcu/source/KlocTools/Tools/WindowsTools.cs` (BCU,
//! Apache-2.0): the `ShellLink` class and the `IShellLinkW`
//! and `IPersistFile` interfaces are taken from the
//! `windows` 0.62 bindings. Nothing here writes, deletes
//! or starts a program.

use crate::error::PlatformError;
use crate::registry_apps::{
    OwnedKey, RegistryHive, RegistryView, hive_root, open_key, subkey_names, view_flags,
};
use crate::registry_raw::value_names;
use std::io::ErrorKind;
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance,
    CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::Registry::{
    HKEY, KEY_READ, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_LINK, REG_MULTI_SZ, REG_NONE,
    REG_OPTION_OPEN_LINK, REG_QWORD, REG_SZ, REG_VALUE_TYPE, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HRESULT, Interface, PCWSTR};

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// The answer to one read: the value found, a Windows
/// not-found, or a failure with the error that caused it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Lookup<T> {
    Found(T),
    NotThere,
    Unreadable(PlatformError),
}

impl<T> Lookup<T> {
    /// Turn the found value with `f`, keeping not-there and
    /// unreadable as they are.
    pub fn map<U>(self, f: impl FnOnce(T) -> U) -> Lookup<U> {
        match self {
            Lookup::Found(value) => Lookup::Found(f(value)),
            Lookup::NotThere => Lookup::NotThere,
            Lookup::Unreadable(err) => Lookup::Unreadable(err),
        }
    }
}

fn io_unreadable<T>(operation: &'static str, target: &str, err: std::io::Error) -> Lookup<T> {
    match err.raw_os_error() {
        Some(code) => Lookup::Unreadable(PlatformError::with_code(
            operation,
            target,
            code.max(0) as u32,
        )),
        None => Lookup::Unreadable(PlatformError::new(operation, target)),
    }
}

/// What a path is, without following a link: a junction or
/// symbolic link is a [`FileEntryKind::Link`] itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileEntryKind {
    File,
    Directory,
    Link,
    Other,
}

/// One entry of a folder listing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirectoryEntry {
    pub name: String,
    pub path: String,
    pub kind: FileEntryKind,
    /// Whether the entry carries the system attribute
    /// (`FILE_ATTRIBUTE_SYSTEM`).
    pub system: bool,
}

fn kind_of(file_type: std::fs::FileType) -> FileEntryKind {
    if file_type.is_symlink() {
        FileEntryKind::Link
    } else if file_type.is_dir() {
        FileEntryKind::Directory
    } else if file_type.is_file() {
        FileEntryKind::File
    } else {
        FileEntryKind::Other
    }
}

/// The kind of `path`, from `symlink_metadata` (no follow).
/// A not-found error is [`Lookup::NotThere`]; any other
/// error is unreadable.
pub fn entry_kind(path: &str) -> Lookup<FileEntryKind> {
    match std::fs::symlink_metadata(path) {
        Ok(metadata) => Lookup::Found(kind_of(metadata.file_type())),
        Err(err) if err.kind() == ErrorKind::NotFound => Lookup::NotThere,
        Err(err) => io_unreadable::<FileEntryKind>("read file kind", path, err),
    }
}

/// The entries of `path`, sorted by name, case-insensitively,
/// then by path. A folder that could not be read, or a
/// single entry whose kind could not be read, is
/// [`Lookup::Unreadable`]: a partial list is never returned
/// as complete.
pub fn list_directory(path: &str) -> Lookup<Vec<DirectoryEntry>> {
    let entries = match std::fs::read_dir(path) {
        Ok(entries) => entries,
        Err(err) if err.kind() == ErrorKind::NotFound => return Lookup::NotThere,
        Err(err) => return io_unreadable::<Vec<DirectoryEntry>>("list folder", path, err),
    };
    let mut out: Vec<DirectoryEntry> = Vec::new();
    for entry in entries {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => return io_unreadable::<Vec<DirectoryEntry>>("list folder", path, err),
        };
        let entry_path = entry.path();
        let (kind, system) = match std::fs::symlink_metadata(&entry_path) {
            Ok(metadata) => (
                kind_of(metadata.file_type()),
                // `FILE_ATTRIBUTE_SYSTEM` (4) in
                // `windows-0.62.2`'s
                // `Win32::Storage::FileSystem`.
                std::os::windows::fs::MetadataExt::file_attributes(&metadata)
                    & windows::Win32::Storage::FileSystem::FILE_ATTRIBUTE_SYSTEM.0
                    != 0,
            ),
            Err(err) => {
                return io_unreadable::<Vec<DirectoryEntry>>(
                    "read file kind",
                    &entry_path.to_string_lossy(),
                    err,
                );
            }
        };
        out.push(DirectoryEntry {
            name: entry.file_name().to_string_lossy().into_owned(),
            path: entry_path.to_string_lossy().into_owned(),
            kind,
            system,
        });
    }
    out.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    Lookup::Found(out)
}

/// The target of the `.lnk` file at `path`. A file that is
/// not there is [`Lookup::NotThere`]; a file that is not a
/// shell link, or whose target cannot be read, is
/// [`Lookup::Unreadable`]. COM is set up on the calling
/// thread as an apartment-threaded apartment for the call
/// only.
pub fn resolve_shortcut(path: &str) -> Lookup<String> {
    match std::fs::symlink_metadata(path) {
        Err(err) if err.kind() == ErrorKind::NotFound => return Lookup::NotThere,
        Err(err) => return io_unreadable::<String>("read shortcut", path, err),
        Ok(_) => {}
    }
    // unsafe: CoInitializeEx sets up the STA apartment for
    // this thread. `S_FALSE` (1) means it was already
    // initialised as an STA, which is fine.
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    if init != HRESULT(0) && init != HRESULT(1) {
        return Lookup::Unreadable(PlatformError::with_code(
            "initialise COM for shortcut",
            path,
            init.0 as u32,
        ));
    }
    let result = resolve_shortcut_inner(path);
    // unsafe: balances the CoInitializeEx above.
    unsafe { CoUninitialize() };
    result
}

fn resolve_shortcut_inner(path: &str) -> Lookup<String> {
    // unsafe: CoCreateInstance creates the ShellLink object;
    // the GUID and interface ID are read-only constants.
    let link: IShellLinkW =
        match unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER) } {
            Ok(link) => link,
            Err(err) => {
                return Lookup::Unreadable(PlatformError::with_code(
                    "create shell link",
                    path,
                    err.code().0 as u32,
                ));
            }
        };
    let persist: IPersistFile = match link.cast() {
        Ok(persist) => persist,
        Err(err) => {
            return Lookup::Unreadable(PlatformError::with_code(
                "read shell link",
                path,
                err.code().0 as u32,
            ));
        }
    };
    let wide_path = wide(path);
    // unsafe: Load reads the .lnk file through the pointer
    // into `wide_path`, kept alive for the call.
    if let Err(err) = unsafe { persist.Load(PCWSTR::from_raw(wide_path.as_ptr()), STGM_READ) } {
        return Lookup::Unreadable(PlatformError::with_code(
            "load shortcut",
            path,
            err.code().0 as u32,
        ));
    }
    let mut buffer: Vec<u16> = vec![0; 32768];
    // unsafe: GetPath writes the target through `buffer` and
    // `find_data`; both are kept alive for the call.
    let mut find_data: windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW =
        unsafe { std::mem::zeroed() };
    if let Err(err) = unsafe { link.GetPath(&mut buffer, &mut find_data, 0) } {
        return Lookup::Unreadable(PlatformError::with_code(
            "read shortcut target",
            path,
            err.code().0 as u32,
        ));
    }
    let end = buffer
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(buffer.len());
    let target = String::from_utf16_lossy(&buffer[..end]);
    if target.trim().is_empty() {
        return Lookup::Unreadable(PlatformError::new("read shortcut target", path));
    }
    Lookup::Found(target)
}

/// One registry value's type, as written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryValueType {
    Sz,
    ExpandSz,
    MultiSz,
    Dword,
    Qword,
    Binary,
    None,
}

/// One registry value's data, as written. `Text` keeps a
/// `REG_EXPAND_SZ` value unexpanded: whether and when to
/// expand it is the search's decision, not the reader's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryValueData {
    Text(String),
    MultiText(Vec<String>),
    Number(u64),
    Binary(Vec<u8>),
}

/// One registry value with its type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryValue {
    pub value_type: RegistryValueType,
    pub data: RegistryValueData,
}

/// A registry key under one hive and view, by the subpath
/// below the hive root, such as `Software\Microsoft\...`.
/// The subpath is opened as written, except for the
/// current user's 32-bit view under `Software`, which is
/// opened through the literal `WOW6432Node` path with the
/// 64-bit flag, as `registry_apps.rs` opens the uninstall
/// roots: `Software` under `HKEY_CURRENT_USER` is shared
/// between the views, so the 32-bit flag on the plain path
/// would return the 64-bit keys again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryKeyAddress {
    pub hive: RegistryHive,
    pub view: RegistryView,
    pub subpath: String,
}

impl RegistryKeyAddress {
    /// The display path of the key, hive and subpath joined.
    pub fn full_path(&self) -> String {
        let hive = match self.hive {
            RegistryHive::LocalMachine => "HKEY_LOCAL_MACHINE",
            RegistryHive::CurrentUser => "HKEY_CURRENT_USER",
        };
        format!(r"{hive}\{}", self.subpath.trim_start_matches('\\'))
    }

    /// The subpath to open and the view flag for it, with
    /// the current-user 32-bit `Software` rule above.
    pub(crate) fn open_path(&self) -> (String, windows::Win32::System::Registry::REG_SAM_FLAGS) {
        let subpath = self.subpath.trim_start_matches('\\');
        if self.hive == RegistryHive::CurrentUser && self.view == RegistryView::View32 {
            let rest = strip_software_prefix(subpath);
            if let Some(rest) = rest {
                return (
                    if rest.is_empty() {
                        r"SOFTWARE\WOW6432Node".to_owned()
                    } else {
                        format!(r"SOFTWARE\WOW6432Node\{rest}")
                    },
                    windows::Win32::System::Registry::KEY_WOW64_64KEY,
                );
            }
        }
        (subpath.to_owned(), view_flags(self.view))
    }
}

/// The part of `subpath` after a leading `Software` component
/// (and its separator), or `None` when the first component
/// is not `Software`.
fn strip_software_prefix(subpath: &str) -> Option<&str> {
    let (first, rest) = match subpath.find('\\') {
        Some(index) => (&subpath[..index], &subpath[index + 1..]),
        None => (subpath, ""),
    };
    if first.eq_ignore_ascii_case("Software") {
        Some(rest)
    } else {
        None
    }
}

/// Open a key for reading. `Ok(None)` only when the key is
/// not there; every other failure is unreadable.
fn open_leftover_key(key: &RegistryKeyAddress) -> Lookup<OwnedKey> {
    if key.subpath.trim().is_empty() {
        return Lookup::Unreadable(PlatformError::new("open registry key", key.full_path()));
    }
    let (subpath, flags) = key.open_path();
    match open_key(key.hive, &subpath, KEY_READ | flags, &key.full_path()) {
        Ok(Some(key)) => Lookup::Found(key),
        Ok(None) => Lookup::NotThere,
        Err(err) => Lookup::Unreadable(err),
    }
}

/// Whether `key` exists. Found carries no value: the
/// answer is whether the key is there.
pub fn registry_key_exists(key: &RegistryKeyAddress) -> Lookup<()> {
    match open_leftover_key(key) {
        Lookup::Found(_) => Lookup::Found(()),
        Lookup::NotThere => Lookup::NotThere,
        Lookup::Unreadable(err) => Lookup::Unreadable(err),
    }
}

/// Whether `key` itself is a symbolic link to another
/// key. The key is opened with `REG_OPTION_OPEN_LINK`
/// (8, `windows-0.62.2/src/Windows/Win32/System/Registry/mod.rs`
/// and SDK `winnt.h` 10.0.26100.0) so the handle is the
/// link, not its target, and the answer is whether the
/// link's `SymbolicLinkValue` value (MS-RRP 3.1.1.11)
/// has type `REG_LINK` (6, same files). A missing key
/// is [`Lookup::NotThere`]; any other failure is
/// unreadable, never a guess that it is not a link.
pub fn registry_key_is_link(key: &RegistryKeyAddress) -> Lookup<bool> {
    if key.subpath.trim().is_empty() {
        return Lookup::Unreadable(PlatformError::new("open registry key", key.full_path()));
    }
    let (subpath, flags) = key.open_path();
    let buffer = wide(&subpath);
    let mut key_out: HKEY = HKEY::default();
    // unsafe: RegOpenKeyExW writes through `key_out` on
    // success. The `REG_OPTION_OPEN_LINK` option makes
    // the handle the link itself, not its target.
    let status = unsafe {
        RegOpenKeyExW(
            hive_root(key.hive),
            windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            Some(REG_OPTION_OPEN_LINK.0),
            KEY_READ | flags,
            std::ptr::from_mut(&mut key_out),
        )
    };
    if status == ERROR_FILE_NOT_FOUND {
        return Lookup::NotThere;
    }
    if status.is_err() {
        return Lookup::Unreadable(PlatformError::with_code(
            "open registry key",
            key.full_path(),
            status.0,
        ));
    }
    let open = OwnedKey(key_out);
    let name_buffer = wide("SymbolicLinkValue");
    let mut value_type: REG_VALUE_TYPE = REG_VALUE_TYPE(0);
    let mut size: u32 = 0;
    // unsafe: the first call sizes the buffer and reads
    // the type only; no value pointer is passed, so
    // nothing is written through it.
    let status = unsafe {
        RegQueryValueExW(
            open.0,
            windows::core::PCWSTR::from_raw(name_buffer.as_ptr()),
            None,
            Some(std::ptr::from_mut(&mut value_type)),
            None,
            Some(std::ptr::from_mut(&mut size)),
        )
    };
    match status {
        ERROR_FILE_NOT_FOUND => Lookup::Found(false),
        _ if status.is_err() => Lookup::Unreadable(PlatformError::with_code(
            "read registry key",
            key.full_path(),
            status.0,
        )),
        _ => Lookup::Found(value_type == REG_LINK),
    }
}

/// The subkey names under `key`, in enumeration order. A
/// missing key is [`Lookup::NotThere`]; a failed
/// enumeration is unreadable, never a partial list.
pub fn registry_subkeys(key: &RegistryKeyAddress) -> Lookup<Vec<String>> {
    match open_leftover_key(key) {
        Lookup::Found(open) => match subkey_names(&open, &key.full_path()) {
            Ok(names) => Lookup::Found(names),
            Err(err) => Lookup::Unreadable(err),
        },
        Lookup::NotThere => Lookup::NotThere,
        Lookup::Unreadable(err) => Lookup::Unreadable(err),
    }
}

/// The value names under `key`, in enumeration order, with
/// `""` for the default value. A missing key is
/// [`Lookup::NotThere`].
pub fn registry_value_names(key: &RegistryKeyAddress) -> Lookup<Vec<String>> {
    match open_leftover_key(key) {
        Lookup::Found(open) => match value_names(&open, &key.full_path()) {
            Ok(names) => Lookup::Found(names),
            Err(err) => Lookup::Unreadable(err),
        },
        Lookup::NotThere => Lookup::NotThere,
        Lookup::Unreadable(err) => Lookup::Unreadable(err),
    }
}

/// One value of `key`, by name, or the default value when
/// `name` is `None`. A missing key or value is
/// [`Lookup::NotThere`]; a short, oversized or
/// unsupported value is unreadable.
pub fn registry_value(key: &RegistryKeyAddress, name: Option<&str>) -> Lookup<RegistryValue> {
    match open_leftover_key(key) {
        Lookup::Found(open) => match read_raw_bytes(&open, name, &key.full_path()) {
            Ok(Some((value_type, buffer))) => decode_value(value_type, &buffer, key, name),
            Ok(None) => Lookup::NotThere,
            Err(err) => Lookup::Unreadable(err),
        },
        Lookup::NotThere => Lookup::NotThere,
        Lookup::Unreadable(err) => Lookup::Unreadable(err),
    }
}

/// Read one value's type and raw bytes. `Ok(None)` only
/// when the value is absent.
fn read_raw_bytes(
    key: &OwnedKey,
    name: Option<&str>,
    target: &str,
) -> Result<Option<(REG_VALUE_TYPE, Vec<u8>)>, PlatformError> {
    let name_buffer = name.map(wide);
    let name_ptr = match name_buffer.as_deref() {
        Some(buffer) => PCWSTR::from_raw(buffer.as_ptr()),
        // A null name reads the default value.
        None => PCWSTR::null(),
    };
    let label = format!("{target}\\{}", name.unwrap_or("(default)"));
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
            label,
            status.0,
        ));
    }
    if size > 16 * 1024 * 1024 {
        return Err(PlatformError::new(
            "read registry value",
            format!("{label} (value too large)"),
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
            label,
            status.0,
        ));
    }
    Ok(Some((type_out, buffer)))
}

fn decode_value(
    type_out: REG_VALUE_TYPE,
    buffer: &[u8],
    key: &RegistryKeyAddress,
    name: Option<&str>,
) -> Lookup<RegistryValue> {
    let label = format!("{}\\{}", key.full_path(), name.unwrap_or("(default)"));
    let unreadable =
        |reason: String| Lookup::Unreadable(PlatformError::new("read registry value", reason));
    match type_out {
        REG_SZ => Lookup::Found(RegistryValue {
            value_type: RegistryValueType::Sz,
            data: RegistryValueData::Text(first_text(buffer)),
        }),
        REG_EXPAND_SZ => Lookup::Found(RegistryValue {
            value_type: RegistryValueType::ExpandSz,
            data: RegistryValueData::Text(first_text(buffer)),
        }),
        REG_MULTI_SZ => {
            let mut parts: Vec<String> = String::from_utf16_lossy(&decode_utf16(buffer))
                .split('\0')
                .map(str::to_owned)
                .collect();
            // The final terminator leaves trailing empty
            // parts; those are not entries.
            while parts.last().is_some_and(|part| part.is_empty()) {
                parts.pop();
            }
            Lookup::Found(RegistryValue {
                value_type: RegistryValueType::MultiSz,
                data: RegistryValueData::MultiText(parts),
            })
        }
        REG_DWORD => {
            if buffer.len() < 4 {
                return unreadable(format!("{label} (short DWORD)"));
            }
            Lookup::Found(RegistryValue {
                value_type: RegistryValueType::Dword,
                data: RegistryValueData::Number(u32::from_le_bytes([
                    buffer[0], buffer[1], buffer[2], buffer[3],
                ]) as u64),
            })
        }
        REG_QWORD => {
            if buffer.len() < 8 {
                return unreadable(format!("{label} (short QWORD)"));
            }
            Lookup::Found(RegistryValue {
                value_type: RegistryValueType::Qword,
                data: RegistryValueData::Number(u64::from_le_bytes([
                    buffer[0], buffer[1], buffer[2], buffer[3], buffer[4], buffer[5], buffer[6],
                    buffer[7],
                ])),
            })
        }
        REG_BINARY => Lookup::Found(RegistryValue {
            value_type: RegistryValueType::Binary,
            data: RegistryValueData::Binary(buffer.to_vec()),
        }),
        REG_NONE => Lookup::Found(RegistryValue {
            value_type: RegistryValueType::None,
            data: RegistryValueData::Binary(buffer.to_vec()),
        }),
        _ => unreadable(format!("{label} (unsupported value type {type_out:?})")),
    }
}

fn decode_utf16(buffer: &[u8]) -> Vec<u16> {
    buffer
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect()
}

fn first_text(buffer: &[u8]) -> String {
    String::from_utf16_lossy(&decode_utf16(buffer))
        .split('\0')
        .next()
        .unwrap_or("")
        .to_owned()
}
