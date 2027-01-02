//! Tests for the leftover reads in [`crate::leftover_reads`].
//! Files are read from a temporary folder a test created, and
//! registry values from a test key under the current user that
//! the test creates and deletes. Nothing real is read or
//! changed.

use crate::leftover_reads::{
    Lookup, RegistryKeyAddress, RegistryValue, RegistryValueData, RegistryValueType, entry_kind,
    list_directory, registry_key_exists, registry_subkeys, registry_value, registry_value_names,
    resolve_shortcut,
};
use crate::registry_apps::{RegistryHive, RegistryView};
use crate::test_support::TempTree;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, KEY_WRITE, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_MULTI_SZ, REG_NONE,
    REG_QWORD, REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteTreeW, RegSetValueExW,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

fn utf16_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(|unit| unit.to_le_bytes())
        .collect()
}

fn found<T: std::fmt::Debug>(lookup: Lookup<T>) -> T {
    match lookup {
        Lookup::Found(value) => value,
        other => panic!("expected Found, got {other:?}"),
    }
}

#[test]
fn entry_kind_answers_found_not_there_and_unreadable() {
    let tree = TempTree::new();
    let dir = tree.dir(r"Acme\Sub");
    let file = tree.file(r"Acme\Acme.exe", "exe");
    let missing = tree.root().to_owned() + r"\NoSuchFolder";

    assert_eq!(
        entry_kind(&dir),
        Lookup::Found(crate::leftover_reads::FileEntryKind::Directory)
    );
    assert_eq!(
        entry_kind(&file),
        Lookup::Found(crate::leftover_reads::FileEntryKind::File)
    );
    assert_eq!(entry_kind(&missing), Lookup::NotThere);
    // A path with a file as a component is not there:
    // Windows reports it as a path that is not found.
    assert_eq!(entry_kind(&format!("{file}\\child")), Lookup::NotThere);
}

#[test]
fn list_directory_lists_files_and_folders_sorted_and_not_there_for_missing() {
    let tree = TempTree::new();
    tree.dir(r"Acme\Sub");
    tree.file(r"Acme\Acme.exe", "exe");
    tree.file(r"Acme\readme.txt", "text");
    let missing = tree.root().to_owned() + r"\NoSuchFolder";

    let entries = found(list_directory(&tree.dir("Acme")));
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    // Sorted by name, case-insensitively.
    assert_eq!(names, ["Acme.exe", "readme.txt", "Sub"]);
    assert_eq!(entries[0].kind, crate::leftover_reads::FileEntryKind::File);
    assert_eq!(
        entries[2].kind,
        crate::leftover_reads::FileEntryKind::Directory
    );
    assert_eq!(entries[0].path, tree.root().to_owned() + r"\Acme\Acme.exe");
    assert_eq!(list_directory(&missing), Lookup::NotThere);
}

#[test]
fn list_directory_of_a_file_is_unreadable_not_empty() {
    let tree = TempTree::new();
    let file = tree.file("not-a-folder.txt", "text");
    assert!(matches!(list_directory(&file), Lookup::Unreadable(_)));
}

#[test]
fn a_shortcut_that_is_not_there_is_not_there_and_a_plain_file_is_unreadable() {
    let tree = TempTree::new();
    let missing = tree.root().to_owned() + r"\NoSuch.lnk";
    assert_eq!(resolve_shortcut(&missing), Lookup::NotThere);
    let plain = tree.file("plain.lnk", "not a shell link");
    assert!(
        matches!(resolve_shortcut(&plain), Lookup::Unreadable(_)),
        "a .lnk file that is not a shell link could not be read"
    );
}

fn make_shortcut(path: &str, target: &str) {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        CoUninitialize, IPersistFile,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HRESULT, Interface};
    let init = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    assert!(
        init == HRESULT(0) || init == HRESULT(1),
        "COM init failed: {init:?}"
    );
    let result = (|| -> Result<(), windows::core::Error> {
        let link: IShellLinkW =
            unsafe { CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)? };
        let persist: IPersistFile = link.cast()?;
        let wide_path = wide(path);
        let wide_target = wide(target);
        unsafe {
            link.SetPath(windows::core::PCWSTR::from_raw(wide_target.as_ptr()))?;
            persist.Save(windows::core::PCWSTR::from_raw(wide_path.as_ptr()), false)?;
            persist.SaveCompleted(windows::core::PCWSTR::from_raw(wide_path.as_ptr()))?;
        }
        Ok(())
    })();
    unsafe { CoUninitialize() };
    assert!(
        result.is_ok(),
        "creating a test shortcut failed: {result:?}"
    );
}

/// A test key under the current user, deleted on drop. Only
/// keys this struct created are ever touched.
struct TestKey {
    subpath: String,
}

impl TestKey {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let subpath = format!(
            r"Software\UpkeepMe\Tests\5e-{}-{stamp}-{n}",
            std::process::id()
        );
        let buffer = wide(&subpath);
        let mut handle: windows::Win32::System::Registry::HKEY =
            windows::Win32::System::Registry::HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR::from_raw(buffer.as_ptr()),
                None,
                windows::core::PCWSTR::null(),
                windows::Win32::System::Registry::REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut handle,
                None,
            )
        };
        assert_eq!(status, ERROR_SUCCESS, "creating test key {subpath}");
        let _ = unsafe { RegCloseKey(handle) };
        Self { subpath }
    }

    fn address(&self) -> RegistryKeyAddress {
        RegistryKeyAddress {
            hive: RegistryHive::CurrentUser,
            view: RegistryView::View64,
            subpath: self.subpath.clone(),
        }
    }

    fn set_value(
        &self,
        name: Option<&str>,
        value_type: windows::Win32::System::Registry::REG_VALUE_TYPE,
        data: &[u8],
    ) {
        let buffer = wide(&self.subpath);
        let mut handle: windows::Win32::System::Registry::HKEY =
            windows::Win32::System::Registry::HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR::from_raw(buffer.as_ptr()),
                None,
                windows::core::PCWSTR::null(),
                windows::Win32::System::Registry::REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut handle,
                None,
            )
        };
        assert_eq!(status, ERROR_SUCCESS, "opening test key");
        let name_buffer = name.map(wide);
        let name_ptr = match name_buffer.as_deref() {
            Some(buffer) => windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            None => windows::core::PCWSTR::null(),
        };
        let status = unsafe { RegSetValueExW(handle, name_ptr, None, value_type, Some(data)) };
        assert_eq!(status, ERROR_SUCCESS, "setting value {name:?}");
        let _ = unsafe { RegCloseKey(handle) };
    }

    fn set_text(&self, name: &str, text: &str) {
        self.set_value(Some(name), REG_SZ, &utf16_bytes(text));
    }

    fn create_child(&self, child: &str) {
        let path = format!(r"{}\{child}", self.subpath);
        let buffer = wide(&path);
        let mut handle: windows::Win32::System::Registry::HKEY =
            windows::Win32::System::Registry::HKEY::default();
        let status = unsafe {
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR::from_raw(buffer.as_ptr()),
                None,
                windows::core::PCWSTR::null(),
                windows::Win32::System::Registry::REG_OPTION_NON_VOLATILE,
                KEY_WRITE,
                None,
                &mut handle,
                None,
            )
        };
        assert_eq!(status, ERROR_SUCCESS, "creating test subkey {child}");
        let _ = unsafe { RegCloseKey(handle) };
    }
}

impl Drop for TestKey {
    fn drop(&mut self) {
        let buffer = wide(&self.subpath);
        // Deletes only the tree this test created under HKCU.
        unsafe {
            let _ = RegDeleteTreeW(
                HKEY_CURRENT_USER,
                windows::core::PCWSTR::from_raw(buffer.as_ptr()),
            );
        }
    }
}

#[test]
fn a_real_shortcut_resolves_to_its_target() {
    let tree = TempTree::new();
    let target = tree.file(r"Acme\Acme.exe", "exe");
    let link = tree.root().to_owned() + r"\Acme.lnk";
    make_shortcut(&link, &target);
    let resolved = found(resolve_shortcut(&link));
    // The shell canonicalises the path, so the short user
    // folder name comes back as its long spelling; the
    // target itself is the file the test created.
    assert!(
        resolved.to_lowercase().ends_with(r"\acme\acme.exe"),
        "resolved target {resolved}"
    );
    assert_eq!(
        std::path::Path::new(&resolved)
            .file_name()
            .and_then(|name| name.to_str()),
        Some("Acme.exe")
    );
}

#[test]
fn a_test_key_under_the_current_user_reads_every_value_type() {
    let key = TestKey::new();
    key.set_text("DisplayName", "Acme");
    key.set_value(
        Some("InstallLocation"),
        REG_EXPAND_SZ,
        &utf16_bytes(r"%ProgramFiles%\Acme"),
    );
    let mut multi = Vec::new();
    for entry in ["one", "two"] {
        multi.extend(entry.encode_utf16().chain(std::iter::once(0)));
    }
    multi.push(0);
    let multi_bytes: Vec<u8> = multi.iter().flat_map(|unit| unit.to_le_bytes()).collect();
    key.set_value(Some("Multi"), REG_MULTI_SZ, &multi_bytes);
    key.set_value(Some("Flag"), REG_DWORD, &42u32.to_le_bytes());
    key.set_value(Some("Big"), REG_QWORD, &1234567890123u64.to_le_bytes());
    key.set_value(Some("Blob"), REG_BINARY, &[1, 2, 3]);
    key.set_value(Some("Empty"), REG_NONE, &[]);
    key.set_value(None, REG_SZ, &utf16_bytes("the default"));
    key.create_child("Child");

    let address = key.address();
    assert_eq!(registry_key_exists(&address), Lookup::Found(()));
    assert_eq!(found(registry_subkeys(&address)), vec!["Child".to_owned()]);
    let mut names = found(registry_value_names(&address));
    names.sort();
    assert_eq!(
        names,
        [
            "",
            "Big",
            "Blob",
            "DisplayName",
            "Empty",
            "Flag",
            "InstallLocation",
            "Multi"
        ]
    );

    assert_eq!(
        found(registry_value(&address, Some("DisplayName"))),
        RegistryValue {
            value_type: RegistryValueType::Sz,
            data: RegistryValueData::Text("Acme".to_owned()),
        }
    );
    // Stored as written: expansion is the search's job, not
    // the reader's.
    assert_eq!(
        found(registry_value(&address, Some("InstallLocation"))),
        RegistryValue {
            value_type: RegistryValueType::ExpandSz,
            data: RegistryValueData::Text(r"%ProgramFiles%\Acme".to_owned()),
        }
    );
    assert_eq!(
        found(registry_value(&address, Some("Multi"))),
        RegistryValue {
            value_type: RegistryValueType::MultiSz,
            data: RegistryValueData::MultiText(vec!["one".to_owned(), "two".to_owned()]),
        }
    );
    assert_eq!(
        found(registry_value(&address, Some("Flag"))),
        RegistryValue {
            value_type: RegistryValueType::Dword,
            data: RegistryValueData::Number(42),
        }
    );
    assert_eq!(
        found(registry_value(&address, Some("Big"))),
        RegistryValue {
            value_type: RegistryValueType::Qword,
            data: RegistryValueData::Number(1234567890123),
        }
    );
    assert_eq!(
        found(registry_value(&address, Some("Blob"))),
        RegistryValue {
            value_type: RegistryValueType::Binary,
            data: RegistryValueData::Binary(vec![1, 2, 3]),
        }
    );
    assert_eq!(
        found(registry_value(&address, Some("Empty"))),
        RegistryValue {
            value_type: RegistryValueType::None,
            data: RegistryValueData::Binary(Vec::new()),
        }
    );
    assert_eq!(
        found(registry_value(&address, None)),
        RegistryValue {
            value_type: RegistryValueType::Sz,
            data: RegistryValueData::Text("the default".to_owned()),
        }
    );
}

#[test]
fn a_missing_key_and_a_missing_value_are_not_there() {
    let key = TestKey::new();
    key.set_text("Present", "yes");
    let missing = RegistryKeyAddress {
        hive: RegistryHive::CurrentUser,
        view: RegistryView::View64,
        subpath: format!(r"Software\UpkeepMe\Tests\5e-missing-{}", std::process::id()),
    };
    assert_eq!(registry_key_exists(&missing), Lookup::NotThere);
    assert_eq!(registry_subkeys(&missing), Lookup::NotThere);
    assert_eq!(registry_value_names(&missing), Lookup::NotThere);
    assert_eq!(registry_value(&missing, Some("Present")), Lookup::NotThere);
    assert_eq!(
        registry_value(&key.address(), Some("Absent")),
        Lookup::NotThere
    );
}

#[test]
fn a_short_qword_value_is_unreadable_not_a_number() {
    let key = TestKey::new();
    // Two bytes where a QWORD needs eight: the read must
    // fail, never guess a number from a short buffer.
    key.set_value(Some("Short"), REG_QWORD, &[1, 2]);
    assert!(matches!(
        registry_value(&key.address(), Some("Short")),
        Lookup::Unreadable(_)
    ));
}
