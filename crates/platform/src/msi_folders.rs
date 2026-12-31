//! Which files each Windows Installer product put on this PC.
//!
//! Many MSI entries have no `InstallLocation`, so their folder
//! would look like it belongs to nobody. Windows Installer
//! records one path per component under
//! `SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\<SID>\Components`:
//! each component key holds one value per product, named with
//! the product code in Installer's own order of digits.
//!
//! BCU gets the same facts from `MsiEnumComponents` and
//! `MsiGetComponentPath`
//! (`ref/bcu/source/KlocTools/IO/MsiTools.cs`, Apache-2.0).
//! Reading the keys is one pass and starts nothing: some
//! Installer calls can begin a repair.
//!
//! Only this PC's own installs (`S-1-5-18`) and the current
//! user's are read, never another user's.

use std::collections::HashMap;
use std::time::SystemTime;

use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_ITEMS, FILETIME, SYSTEMTIME};
use windows::Win32::System::Registry::{
    KEY_READ, KEY_WOW64_64KEY, REG_SZ, REG_VALUE_TYPE, RegEnumValueW,
};
use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime};
use windows::core::PWSTR;

use crate::error::PlatformError;
use crate::registry_apps::{OwnedKey, RegistryHive, open_key, read_string_value, subkey_names};
use crate::store_packages::current_user_sid;

const USER_DATA: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData";
const LOCAL_SYSTEM: &str = "S-1-5-18";

/// A product code such as `{30E946B1-7019-...}` in the order
/// Installer stores it: the first three groups backwards, then
/// every following pair of digits swapped. `None` for anything
/// that is not a product code.
pub fn packed_product_code(code: &str) -> Option<String> {
    let inner = code.trim().strip_prefix('{')?.strip_suffix('}')?;
    let groups: Vec<&str> = inner.split('-').collect();
    let lengths: Vec<usize> = groups.iter().map(|group| group.len()).collect();
    if lengths != [8, 4, 4, 4, 12]
        || !inner
            .chars()
            .all(|digit| digit == '-' || digit.is_ascii_hexdigit())
    {
        return None;
    }
    let mut packed = String::with_capacity(32);
    for group in &groups[..3] {
        packed.extend(group.chars().rev());
    }
    for group in &groups[3..] {
        for pair in group.as_bytes().chunks(2) {
            packed.extend(pair.iter().rev().map(|digit| char::from(*digit)));
        }
    }
    Some(packed.to_ascii_uppercase())
}

/// The file a component value names. `None` for a registry
/// path (`02:\SOFTWARE\...`), a source path or a folder. A `?`
/// in place of the colon marks a shared file
/// (`C?\Windows\...`).
pub fn component_file(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    if bytes.len() < 4
        || !bytes[0].is_ascii_alphabetic()
        || !matches!(bytes[1], b':' | b'?')
        || bytes[2] != b'\\'
        || value.ends_with('\\')
    {
        return None;
    }
    // The first two bytes are ASCII, so the cut is safe.
    Some(format!("{}:{}", char::from(bytes[0]), &value[2..]))
}

/// The files of each product in `codes`, by product code as it
/// was given. A product with none is left out.
pub fn msi_product_files(
    codes: &[String],
    cancelled: &dyn Fn() -> bool,
) -> Result<HashMap<String, Vec<String>>, PlatformError> {
    let wanted: HashMap<String, &String> = codes
        .iter()
        .filter_map(|code| Some((packed_product_code(code)?, code)))
        .collect();
    let mut files: HashMap<String, Vec<String>> = HashMap::new();
    if wanted.is_empty() {
        return Ok(files);
    }
    for sid in [LOCAL_SYSTEM.to_owned(), current_user_sid()?] {
        let root = format!(r"{USER_DATA}\{sid}\Components");
        let target = format!(r"HKEY_LOCAL_MACHINE\{root}");
        let access = KEY_READ | KEY_WOW64_64KEY;
        let Some(key) = open_key(RegistryHive::LocalMachine, &root, access, &target)? else {
            continue;
        };
        for component in subkey_names(&key, &target)? {
            if cancelled() {
                return Ok(files);
            }
            let path = format!(r"{root}\{component}");
            // One unreadable component costs one path only.
            let Ok(Some(key)) = open_key(RegistryHive::LocalMachine, &path, access, &target) else {
                continue;
            };
            for (product, value) in string_values(&key) {
                if let Some(code) = wanted.get(&product.to_ascii_uppercase())
                    && let Some(file) = component_file(&value)
                {
                    files.entry((*code).clone()).or_default().push(file);
                }
            }
        }
    }
    Ok(files)
}

/// The icon Windows Installer keeps for a product, as written,
/// so it may hold variables. Windows shows it in Settings, but
/// most MSI entries do not repeat it as `DisplayIcon`. BCU asks
/// for the same value as `INSTALLPROPERTY_PRODUCTICON`.
///
/// It is under `SOFTWARE\Classes\Installer\Products` for this
/// PC's installs and `SOFTWARE\Microsoft\Installer\Products`
/// for the user's own.
pub fn msi_product_icon(code: &str) -> Option<String> {
    let packed = packed_product_code(code)?;
    [
        (
            RegistryHive::LocalMachine,
            r"SOFTWARE\Classes\Installer\Products",
        ),
        (
            RegistryHive::CurrentUser,
            r"SOFTWARE\Microsoft\Installer\Products",
        ),
    ]
    .into_iter()
    .find_map(|(hive, root)| {
        let path = format!(r"{root}\{packed}");
        let key = open_key(hive, &path, KEY_READ | KEY_WOW64_64KEY, &path).ok()??;
        read_string_value(&key, Some("ProductIcon"), &path)
            .ok()?
            .filter(|icon| !icon.trim().is_empty())
    })
}

/// Every text value of `key`. A value that cannot be read, or
/// is longer than any path, is skipped.
fn string_values(key: &OwnedKey) -> Vec<(String, String)> {
    let mut values = Vec::new();
    let mut name = [0u16; 256];
    let mut data = [0u16; 2048];
    for index in 0.. {
        let mut name_length = name.len() as u32;
        let mut data_bytes = size_of_val(&data) as u32;
        let mut kind = REG_VALUE_TYPE::default();
        // unsafe: writes at most the given lengths into the two
        // buffers, which outlive the call.
        let status = unsafe {
            RegEnumValueW(
                key.0,
                index,
                Some(PWSTR::from_raw(name.as_mut_ptr())),
                &mut name_length,
                None,
                Some(std::ptr::from_mut(&mut kind).cast()),
                Some(data.as_mut_ptr().cast()),
                Some(&mut data_bytes),
            )
        };
        if status == ERROR_MORE_DATA {
            continue;
        }
        if status == ERROR_NO_MORE_ITEMS || status.is_err() {
            break;
        }
        if kind == REG_SZ {
            let text = &data[..(data_bytes as usize / 2).min(data.len())];
            values.push((
                String::from_utf16_lossy(&name[..(name_length as usize).min(name.len())]),
                String::from_utf16_lossy(text)
                    .trim_end_matches('\0')
                    .to_owned(),
            ));
        }
    }
    values
}

/// The local calendar day of `time`, as midnight UTC of that
/// day: how the registry's own dates are kept, so that one
/// evening's install does not show as the next day.
pub fn local_day(time: SystemTime) -> Option<SystemTime> {
    const TICKS_PER_SECOND: u64 = 10_000_000;
    /// 1601-01-01 to 1970-01-01.
    const EPOCH_SECONDS: u64 = 11_644_473_600;
    let seconds = time.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    let ticks = seconds
        .checked_add(EPOCH_SECONDS)?
        .checked_mul(TICKS_PER_SECOND)?;
    let file_time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let mut utc = SYSTEMTIME::default();
    let mut local = SYSTEMTIME::default();
    // unsafe: both calls read one structure and write another,
    // and all of them outlive the calls.
    unsafe {
        FileTimeToSystemTime(&file_time, &mut utc).ok()?;
        SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).ok()?;
    }
    // Only the day can differ, and by one at most.
    let day = seconds / 86_400;
    let shifted = match (i32::from(local.wDay) - i32::from(utc.wDay)).signum() {
        0 => day,
        // The next day, or the last day of the month before.
        1 if local.wDay - utc.wDay == 1 => day + 1,
        1 => day.checked_sub(1)?,
        _ if utc.wDay - local.wDay == 1 => day.checked_sub(1)?,
        _ => day + 1,
    };
    Some(std::time::UNIX_EPOCH + std::time::Duration::from_secs(shifted * 86_400))
}
