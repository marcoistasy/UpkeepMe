//! Tests for the registry `.reg` backup in
//! [`crate::registry_backup`].
//!
//! The integration tests make a real key under the current
//! user (through `platform`'s test fixture), back it up to a
//! folder in a temporary tree the test created, and parse the
//! `.reg` file back, comparing every value. Nothing else on
//! the machine is touched.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use platform::TestRegistryKey;
use platform::{RegistryHive, RegistryView};

use crate::registry_backup::{
    backup_registry_key, backup_registry_value, default_registry_backups_dir, registry_backups_dir,
};
use crate::test_support::TempTree;

/// One value as read back from a `.reg` file.
#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    Sz(String),
    ExpandSz(String),
    MultiSz(Vec<String>),
    Dword(u32),
    Qword(u64),
    Binary(Vec<u8>),
    None(Vec<u8>),
}

fn decode_utf16le(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    String::from_utf16_lossy(&units)
}

fn parse_quoted(text: &str, start: usize) -> (String, &str) {
    let mut out = String::new();
    let mut chars = text[start..].char_indices();
    chars.next();
    while let Some((offset, ch)) = chars.next() {
        match ch {
            '"' => return (out, &text[start + offset + 1..]),
            '\\' => match chars.next() {
                Some((_, '"')) => out.push('"'),
                Some((_, '\\')) => out.push('\\'),
                Some((_, 'n')) => out.push('\n'),
                Some((_, 'r')) => out.push('\r'),
                Some((_, 't')) => out.push('\t'),
                other => panic!("bad escape in .reg text: {other:?}"),
            },
            c => out.push(c),
        }
    }
    panic!("unterminated quoted string in .reg text: {text:?}");
}

fn parse_hex(text: &str) -> Vec<u8> {
    if text.is_empty() {
        return Vec::new();
    }
    text.split(',')
        .filter(|part| !part.is_empty())
        .map(|part| u8::from_str_radix(part, 16).expect("hex byte"))
        .collect()
}

fn parse_value(text: &str) -> Parsed {
    if let Some(rest) = text.strip_prefix('"') {
        let (value, _) = parse_quoted(text, 0);
        let _ = rest;
        return Parsed::Sz(value);
    }
    if let Some(hex) = text.strip_prefix("dword:") {
        return Parsed::Dword(u32::from_str_radix(hex, 16).expect("dword"));
    }
    if let Some(rest) = text.strip_prefix("hex(") {
        let close = rest.find(')').expect("hex type close");
        // The type number is written in hex: `hex(b)` is 11.
        let kind: u32 = u32::from_str_radix(&rest[..close], 16).expect("hex type number");
        let bytes = parse_hex(rest[close + 1..].strip_prefix(':').expect("hex colon"));
        return match kind {
            0 => Parsed::None(bytes),
            1 => Parsed::Sz(
                decode_utf16le(&bytes)
                    .split('\0')
                    .next()
                    .unwrap_or("")
                    .to_owned(),
            ),
            2 => Parsed::ExpandSz(
                decode_utf16le(&bytes)
                    .split('\0')
                    .next()
                    .unwrap_or("")
                    .to_owned(),
            ),
            7 => {
                let units: Vec<u16> = bytes
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                    .collect();
                let mut parts: Vec<String> = String::from_utf16_lossy(&units)
                    .split('\0')
                    .map(str::to_owned)
                    .collect();
                while parts.last().is_some_and(|part| part.is_empty()) {
                    parts.pop();
                }
                Parsed::MultiSz(parts)
            }
            11 => Parsed::Qword(u64::from_le_bytes(
                bytes[..8].try_into().expect("qword bytes"),
            )),
            other => panic!("unexpected hex kind {other}"),
        };
    }
    if let Some(rest) = text.strip_prefix("hex:") {
        return Parsed::Binary(parse_hex(rest));
    }
    panic!("unrecognised .reg value: {text:?}");
}

/// Parse a whole `.reg` file into sections, checking the
/// version-5 header and the UTF-16 byte order mark first.
fn parse_reg(path: &Path) -> BTreeMap<String, BTreeMap<Option<String>, Parsed>> {
    let bytes = std::fs::read(path).expect("read .reg file");
    assert_eq!(&bytes[..2], &[0xFF, 0xFE], "UTF-16 byte order mark");
    let text = decode_utf16le(&bytes[2..]);
    assert!(
        text.starts_with("Windows Registry Editor Version 5"),
        "version 5 header: {text:?}"
    );
    let mut lines: Vec<String> = Vec::new();
    for raw in text.split('\n') {
        let line = raw.strip_suffix('\r').unwrap_or(raw);
        if let Some(prev) = lines.last_mut()
            && prev.ends_with(",\\")
        {
            // Hex continuation: the backslash and the line
            // break are not part of the value.
            prev.pop();
            *prev = format!("{prev}{line}");
        } else {
            lines.push(line.to_owned());
        }
    }
    let mut sections: BTreeMap<String, BTreeMap<Option<String>, Parsed>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in lines {
        if line.is_empty() || line.starts_with("Windows Registry Editor") {
            continue;
        }
        if let Some(header) = line
            .strip_prefix('[')
            .and_then(|rest| rest.strip_suffix(']'))
        {
            current = Some(header.to_owned());
            sections.entry(header.to_owned()).or_default();
            continue;
        }
        let target = current.as_deref().expect("value outside a section");
        let (name, value_text) = if let Some(rest) = line.strip_prefix('@') {
            (None, rest.strip_prefix('=').expect("'@' then '='"))
        } else {
            let (name, after) = parse_quoted(&line, 0);
            (
                Some(name),
                after.strip_prefix('=').expect("quoted name then '='"),
            )
        };
        sections
            .get_mut(target)
            .expect("section seen")
            .insert(name, parse_value(value_text));
    }
    sections
}

fn backups_dir(tree: &TempTree) -> PathBuf {
    registry_backups_dir(&tree.root)
}

#[test]
fn a_tree_with_every_value_type_round_trips() {
    let key = TestRegistryKey::new("round-trip");
    key.set_default_text("the default");
    key.set_text("Plain", "Acme");
    key.set_text("Tricky \"quoted\" \\ path", "line one\nline two\ttabbed");
    key.set_expand_sz("Expand", r#"%ProgramFiles%\Acme\with "q""#);
    key.set_multi_sz("Multi", &["one", r#"two \ "three""#, "four"]);
    key.set_dword("Flag", 0xDEAD_BEEF);
    key.set_qword("Big", 1_234_567_890_123_456_789);
    key.set_binary("Blob", &[0, 1, 2, 127, 128, 255]);
    key.set_binary("LongBlob", &(0..200u8).collect::<Vec<u8>>());
    key.set_none("Empty", &[]);
    key.set_none("Opaque", &[9, 8, 7]);
    let child = key.create_child("Child");
    child.set_text("Name", "child value");
    child.set_dword("Count", 3);
    // Kept alive: dropping a fixture deletes its tree.
    let _empty_child = key.create_child("EmptyChild");

    let tree = TempTree::new();
    let dir = backups_dir(&tree);
    let backup = backup_registry_key(&key.address(), &dir).expect("backup the tree");
    assert_eq!(backup.target, key.address().full_path());

    let parsed = parse_reg(&backup.path);
    let parent = key.subpath();
    let mut expected: BTreeMap<String, BTreeMap<Option<String>, Parsed>> = BTreeMap::new();
    expected.insert(
        format!(r"HKEY_CURRENT_USER\{parent}"),
        BTreeMap::from([
            (None, Parsed::Sz("the default".to_owned())),
            (Some("Plain".to_owned()), Parsed::Sz("Acme".to_owned())),
            (
                Some(r#"Tricky "quoted" \ path"#.to_owned()),
                Parsed::Sz("line one\nline two\ttabbed".to_owned()),
            ),
            (
                Some("Expand".to_owned()),
                Parsed::ExpandSz(r#"%ProgramFiles%\Acme\with "q""#.to_owned()),
            ),
            (
                Some("Multi".to_owned()),
                Parsed::MultiSz(vec![
                    "one".to_owned(),
                    r#"two \ "three""#.to_owned(),
                    "four".to_owned(),
                ]),
            ),
            (Some("Flag".to_owned()), Parsed::Dword(0xDEAD_BEEF)),
            (
                Some("Big".to_owned()),
                Parsed::Qword(1_234_567_890_123_456_789),
            ),
            (
                Some("Blob".to_owned()),
                Parsed::Binary(vec![0, 1, 2, 127, 128, 255]),
            ),
            (
                Some("LongBlob".to_owned()),
                Parsed::Binary((0..200u8).collect()),
            ),
            (Some("Empty".to_owned()), Parsed::None(Vec::new())),
            (Some("Opaque".to_owned()), Parsed::None(vec![9, 8, 7])),
        ]),
    );
    expected.insert(
        format!(r"HKEY_CURRENT_USER\{parent}\Child"),
        BTreeMap::from([
            (
                Some("Name".to_owned()),
                Parsed::Sz("child value".to_owned()),
            ),
            (Some("Count".to_owned()), Parsed::Dword(3)),
        ]),
    );
    expected.insert(
        format!(r"HKEY_CURRENT_USER\{parent}\EmptyChild"),
        BTreeMap::new(),
    );
    assert_eq!(parsed, expected, "every value comes back exactly");

    // One .reg file, and the temporary file was swapped in.
    let names: Vec<String> = std::fs::read_dir(&dir)
        .expect("list backups")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 1, "one backup file: {names:?}");
    assert!(names[0].ends_with(".reg"));
    assert!(!names.iter().any(|name| name.contains("upkeepme-tmp")));
}

#[test]
fn a_single_value_backs_up_only_that_value() {
    let key = TestRegistryKey::new("single");
    key.set_text("Kept", "yes");
    key.set_text("Other", "no");
    key.set_default_text("default value");

    let tree = TempTree::new();
    let dir = backups_dir(&tree);

    let named = backup_registry_value(&key.address(), Some("Kept"), &dir).expect("backup value");
    let parsed = parse_reg(&named.path);
    assert_eq!(parsed.len(), 1, "one section");
    assert_eq!(
        parsed.values().next().expect("section").len(),
        1,
        "one value"
    );
    assert_eq!(
        parsed
            .values()
            .next()
            .expect("section")
            .get(&Some("Kept".to_owned())),
        Some(&Parsed::Sz("yes".to_owned()))
    );

    let default = backup_registry_value(&key.address(), None, &dir).expect("backup default");
    let parsed = parse_reg(&default.path);
    assert_eq!(parsed.values().next().expect("section").len(), 1);
    assert_eq!(
        parsed.values().next().expect("section")[&None],
        Parsed::Sz("default value".to_owned())
    );
}

#[test]
fn a_missing_key_or_value_fails_and_writes_nothing() {
    let key = TestRegistryKey::new("missing");
    key.set_text("Present", "yes");
    let tree = TempTree::new();
    let dir = backups_dir(&tree);

    assert!(backup_registry_value(&key.address(), Some("Absent"), &dir).is_err());
    let missing = platform::RegistryKeyAddress {
        hive: RegistryHive::CurrentUser,
        view: RegistryView::View64,
        subpath: format!(r"Software\UpkeepMe\Tests\5n-missing-{}", std::process::id()),
    };
    assert!(backup_registry_key(&missing, &dir).is_err());
    assert!(!dir.exists(), "a failed backup creates no folder");
}

#[test]
fn a_blocked_backup_folder_fails_and_writes_nothing() {
    let key = TestRegistryKey::new("blocked");
    key.set_text("Name", "value");
    let tree = TempTree::new();
    // A file where the backups folder should be.
    let blocked = tree.file("UpkeepMe", "not a folder");
    let dir = Path::new(&blocked).join("Registry backups");
    assert!(backup_registry_key(&key.address(), &dir).is_err());
    assert_eq!(
        std::fs::read(&blocked).expect("read"),
        b"not a folder",
        "the blocking file is untouched"
    );
}

#[test]
fn a_backup_that_cannot_write_fails_and_keeps_the_key() {
    // A full drive fails the same write as a blocked
    // backups folder: the backup must fail with an error,
    // leave no .reg file anywhere, and not touch the key
    // it was backing up.
    let key = TestRegistryKey::new("unwritable");
    key.set_text("Name", "Acme");
    let tree = TempTree::new();
    // A file where the backups folder should be.
    let blocked = tree.file("UpkeepMe", "not a folder");
    let dir = Path::new(&blocked).join("Registry backups");
    let err = backup_registry_key(&key.address(), &dir).expect_err("the write must fail");
    assert!(!err.detail.is_empty(), "the failure must say why: {err:?}");
    let mut reg_files = Vec::new();
    let mut stack = vec![tree.root.clone()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(&folder).into_iter().flatten().flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                stack.push(entry.path());
            } else if entry.path().extension().is_some_and(|ext| ext == "reg") {
                reg_files.push(entry.path());
            }
        }
    }
    assert!(
        reg_files.is_empty(),
        "no backup file may appear: {reg_files:?}"
    );
    assert_eq!(
        platform::registry_value(&key.address(), Some("Name")),
        platform::Lookup::Found(platform::RegistryValue {
            value_type: platform::RegistryValueType::Sz,
            data: platform::RegistryValueData::Text("Acme".to_owned()),
        }),
        "the source key is untouched"
    );
    assert_eq!(std::fs::read(&blocked).expect("read"), b"not a folder");
}

#[test]
fn the_backup_folder_is_upkeepme_registry_backups_under_local_appdata() {
    assert_eq!(
        registry_backups_dir(Path::new(r"C:\Users\tester\AppData\Local")),
        Path::new(r"C:\Users\tester\AppData\Local\UpkeepMe\Registry backups")
    );
    // The default folder is under LOCALAPPDATA when it is set.
    if let Some(dir) = default_registry_backups_dir() {
        assert!(dir.ends_with(r"UpkeepMe\Registry backups"), "{dir:?}");
    }
}

#[test]
fn escaping_covers_quotes_backslashes_and_line_breaks() {
    use crate::registry_backup::{escape_quoted, format_value};
    use platform::{RegistryValue, RegistryValueData, RegistryValueType};

    assert_eq!(escape_quoted("a\"b\\c"), r#"a\"b\\c"#);
    assert_eq!(
        escape_quoted("one\ntwo\rthree\tfour"),
        r"one\ntwo\rthree\tfour"
    );
    assert_eq!(
        format_value(
            Some("Name"),
            &RegistryValue {
                value_type: RegistryValueType::Sz,
                data: RegistryValueData::Text("a \"quoted\" \\ path".to_owned()),
            },
        )
        .expect("format SZ"),
        r#""Name"="a \"quoted\" \\ path""#
    );
    assert_eq!(
        format_value(
            Some("Flag"),
            &RegistryValue {
                value_type: RegistryValueType::Dword,
                data: RegistryValueData::Number(0xDEAD_BEEF),
            },
        )
        .expect("format DWORD"),
        r#""Flag"=dword:deadbeef"#
    );
    assert_eq!(
        format_value(
            Some("Big"),
            &RegistryValue {
                value_type: RegistryValueType::Qword,
                data: RegistryValueData::Number(1),
            },
        )
        .expect("format QWORD"),
        r#""Big"=hex(b):01,00,00,00,00,00,00,00"#
    );
    assert_eq!(
        format_value(
            Some("Blob"),
            &RegistryValue {
                value_type: RegistryValueType::Binary,
                data: RegistryValueData::Binary(vec![0xAB, 0xCD]),
            },
        )
        .expect("format BINARY"),
        r#""Blob"=hex:ab,cd"#
    );
}

#[test]
fn a_value_name_with_line_breaks_quotes_and_backslashes_is_escaped() {
    use crate::registry_backup::format_value;
    use platform::{RegistryValue, RegistryValueData, RegistryValueType};

    assert_eq!(
        format_value(
            Some("one\ntwo\rthree\tfour \"q\" \\"),
            &RegistryValue {
                value_type: RegistryValueType::Dword,
                data: RegistryValueData::Number(1),
            },
        )
        .expect("format DWORD with an escaped name"),
        r#""one\ntwo\rthree\tfour \"q\" \\"=dword:00000001"#
    );
}

#[test]
fn sz_with_control_character_uses_hex_1_and_expand_sz_uses_hex_2() {
    use crate::registry_backup::format_value;
    use platform::{RegistryValue, RegistryValueData, RegistryValueType};

    // `hex(1)` is REG_SZ and `hex(2)` is REG_EXPAND_SZ, so a
    // REG_SZ with a control character must not be written
    // as hex(2) or it restores as REG_EXPAND_SZ.
    assert_eq!(
        format_value(
            Some("Bell"),
            &RegistryValue {
                value_type: RegistryValueType::Sz,
                data: RegistryValueData::Text("a\u{7}b".to_owned()),
            },
        )
        .expect("format SZ with bell"),
        r#""Bell"=hex(1):61,00,07,00,62,00,00,00"#
    );
    assert_eq!(
        format_value(
            Some("Bell"),
            &RegistryValue {
                value_type: RegistryValueType::ExpandSz,
                data: RegistryValueData::Text("a\u{7}b".to_owned()),
            },
        )
        .expect("format EXPAND_SZ with bell"),
        r#""Bell"=hex(2):61,00,07,00,62,00,00,00"#
    );
}

#[test]
fn sz_with_bell_round_trips_as_sz_not_expand_sz() {
    let key = TestRegistryKey::new("bell");
    key.set_text("Bell", "ding\u{7}dong");

    let tree = TempTree::new();
    let dir = backups_dir(&tree);
    let backup = backup_registry_key(&key.address(), &dir).expect("backup the key");
    let parsed = parse_reg(&backup.path);
    assert_eq!(
        parsed
            .values()
            .next()
            .expect("section")
            .get(&Some("Bell".to_owned())),
        Some(&Parsed::Sz("ding\u{7}dong".to_owned()))
    );
}

#[test]
fn a_value_name_holding_a_backslash_and_an_unnamed_value_round_trip() {
    // A value name that is a folder path (as in
    // Installer\Folders) and the default value, with no
    // name of its own: both come back exactly, the
    // backslash name escaped and the default written as
    // `@=`.
    let key = TestRegistryKey::new("backslash-name");
    key.set_text(r"C:\Apps\Acme\data", "path value");
    key.set_default_text("the default");
    let tree = TempTree::new();
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup the key");
    let parsed = parse_reg(&backup.path);
    let section = parsed.values().next().expect("one section");
    assert_eq!(
        section.get(&Some(r"C:\Apps\Acme\data".to_owned())),
        Some(&Parsed::Sz("path value".to_owned())),
        "the backslash value name round-trips: {section:?}"
    );
    assert_eq!(
        section.get(&None),
        Some(&Parsed::Sz("the default".to_owned())),
        "the unnamed value is the default and round-trips"
    );
    // The single-value backup of the default value itself
    // also works, naming no value.
    let default =
        backup_registry_value(&key.address(), None, &backups_dir(&tree)).expect("backup default");
    let parsed = parse_reg(&default.path);
    assert_eq!(parsed.values().next().expect("one section").len(), 1);
    assert_eq!(
        parsed.values().next().expect("one section")[&None],
        Parsed::Sz("the default".to_owned())
    );
}

#[test]
fn a_value_name_with_a_control_character_fails_and_writes_nothing() {
    // A bell in a value name has no .reg escape, so the
    // backup refuses instead of writing an unparseable
    // file; the key itself is untouched.
    let key = TestRegistryKey::new("control-name");
    key.set_text("Bell\u{7}Name", "value");
    let tree = TempTree::new();
    let dir = backups_dir(&tree);
    assert!(
        backup_registry_key(&key.address(), &dir).is_err(),
        "a control character in a value name cannot be escaped"
    );
    assert!(!dir.exists(), "a failed backup creates no folder");
}

#[test]
fn a_subkey_with_brackets_fails_and_writes_nothing() {
    let key = TestRegistryKey::new("bracketed");
    let bad = key.create_child("[bad]");
    bad.set_text("Name", "value");
    // Kept alive: dropping a fixture deletes its tree.
    let _bad = bad;

    let tree = TempTree::new();
    let dir = backups_dir(&tree);
    assert!(
        backup_registry_key(&key.address(), &dir).is_err(),
        "a subkey with brackets cannot be written as a .reg header"
    );
    assert!(!dir.exists(), "a failed backup creates no folder");
}
