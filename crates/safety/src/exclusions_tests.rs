//! Tests for step 2c exclusions (PLAN section 7, rule 10).
//! Files are created only in new temporary folders the tests
//! made, and nothing is deleted except those folders at the
//! end. Fake locations keep the default patterns off the real
//! machine; the junction case uses a link made in a temporary
//! folder and removed again.

use crate::check::check_path_with_exclusions;
use crate::exclusions::{ExclusionState, default_exclusion_patterns, wildcard_match};
use crate::{Purpose, RefusalReason, SystemLocations};
use std::path::{Path, PathBuf};

fn fake_locations() -> SystemLocations {
    SystemLocations {
        system_root: r"D:\SysRoot".to_owned(),
        windir: r"D:\WinDir".to_owned(),
        program_files: r"D:\Program Files".to_owned(),
        program_files_x86: r"D:\Program Files (x86)".to_owned(),
        program_data: r"D:\ProgramData".to_owned(),
        user_profile: r"C:\Users\tester".to_owned(),
        local_appdata: r"C:\Users\tester\AppData\Local".to_owned(),
        appdata: r"C:\Users\tester\AppData\Roaming".to_owned(),
    }
}

fn temp_root(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!(
        "upkeepme-safety-excl-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create temp root");
    root
}

fn write_file(path: &Path, bytes: &[u8]) {
    std::fs::write(path, bytes).expect("write fixture file");
}

fn load_text(root: &Path, text: &str) -> ExclusionState {
    let file = root.join("whitelist.txt");
    write_file(&file, text.as_bytes());
    ExclusionState::load(&file, &fake_locations())
}

fn encode_utf16(text: &str, little_endian: bool) -> Vec<u8> {
    let mut bytes = if little_endian {
        vec![0xFF, 0xFE]
    } else {
        vec![0xFE, 0xFF]
    };
    for unit in text.encode_utf16() {
        bytes.extend_from_slice(&if little_endian {
            unit.to_le_bytes()
        } else {
            unit.to_be_bytes()
        });
    }
    bytes
}

#[test]
fn default_list_has_16_entries_expanded_in_order() {
    let patterns = default_exclusion_patterns(&fake_locations());
    assert_eq!(patterns.len(), 16);
    assert_eq!(
        patterns[0],
        r"C:\Users\tester\AppData\Local\Microsoft\Windows\Explorer"
    );
    assert_eq!(
        patterns[2],
        r"C:\Users\tester\AppData\Roaming\Microsoft\Windows\Recent"
    );
    assert_eq!(
        patterns[12],
        r"C:\Users\tester\.gradle\caches\modules-2\files-*"
    );
    assert_eq!(
        patterns[14],
        r"C:\Users\tester\AppData\Local\JetBrains\*\LocalHistory*"
    );
    assert_eq!(
        patterns[15],
        r"C:\Users\tester\AppData\Local\JetBrains\Toolbox"
    );
}

#[test]
fn default_exclusions_cover_subtrees_but_not_cleanable_parts() {
    let state = ExclusionState::from_patterns(default_exclusion_patterns(&fake_locations()));
    assert!(!state.retain_all());
    assert!(state.is_excluded(r"C:\Users\tester\.nuget\packages\x"));
    assert!(state.is_excluded(r"C:\Users\tester\.cargo\bin\rustc.exe"));
    assert!(state.is_excluded(r"C:\Users\tester\.cargo\registry\src\x"));
    assert!(state.is_excluded(r"C:\Users\tester\.rustup\toolchains\nightly"));
    assert!(state.is_excluded(r"C:\Users\tester\AppData\Local\JetBrains\Toolbox\apps\IDEA"));
    // The parts Mole cleans are deliberately not defaults.
    assert!(!state.is_excluded(r"C:\Users\tester\.cargo\registry\cache\index.crates.io-1\x.crate"));
    assert!(!state.is_excluded(r"C:\Users\tester\.rustup\downloads\abc.partial"));
    assert!(!state.is_excluded(r"C:\Users\tester\.cargo\registry\cache"));
    assert!(!state.is_excluded(r"C:\Users\tester\Documents\file.txt"));
    assert!(!state.is_excluded(r"C:\Users\tester\.nuget-other\x"));
}

#[test]
fn default_wildcards_match_like_mole() {
    let state = ExclusionState::from_patterns(default_exclusion_patterns(&fake_locations()));
    assert!(state.is_excluded(r"C:\Users\tester\.gradle\caches\modules-2\files-2.1\artifact"));
    assert!(!state.is_excluded(r"C:\Users\tester\.gradle\caches\modules-2\files"));
    assert!(!state.is_excluded(r"C:\Users\tester\.gradle\caches\modules-2\filesx\artifact"));
    assert!(
        state.is_excluded(r"C:\Users\tester\AppData\Local\JetBrains\IDEA\LocalHistory\changes")
    );
    assert!(
        state.is_excluded(r"C:\Users\tester\AppData\Local\JetBrains\IDEA\LocalHistoryBackup\x")
    );
    assert!(!state.is_excluded(r"C:\Users\tester\AppData\Local\JetBrains\IDEA\caches\content.dat"));
}

#[test]
fn default_exclusion_case_folding_covers_non_ascii_letters() {
    let mut locations = fake_locations();
    locations.user_profile = r"C:\Users\Zoë".to_owned();
    let state = ExclusionState::from_patterns(default_exclusion_patterns(&locations));
    assert!(state.is_excluded(r"C:\Users\ZOË\.nuget\x"));
    assert!(!state.is_excluded(r"C:\Users\Zoe\.nuget\x"));
}

#[test]
fn user_literal_folder_covers_children_not_prefix_siblings() {
    let root = temp_root("literal");
    let state = load_text(
        &root,
        &format!("# a comment\n\n  {}\\\n", root.to_string_lossy().as_ref()),
    );
    let folder = root.to_string_lossy().into_owned();
    assert!(state.is_excluded(&format!(r"{folder}\nested\data.bin")));
    assert!(state.is_excluded(&format!(r"{folder}\")));
    assert!(!state.is_excluded(&format!(r"{folder}-other\data.bin")));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn wildcard_shapes_match_power_shell_like_semantics() {
    let state = ExclusionState::from_patterns(vec![
        r"C:\Data\*\tmp".to_owned(),
        r"C:\Data\a?c".to_owned(),
        r"C:\Data\[a]b".to_owned(),
        r"C:\Data\back`tick".to_owned(),
        r"C:\Data\[!x]y".to_owned(),
    ]);
    // `*` crosses separators.
    assert!(state.is_excluded(r"C:\Data\one\two\tmp"));
    assert!(state.is_excluded(r"C:\Data\one\tmp"));
    assert!(!state.is_excluded(r"C:\Data\one\tmp\extra"));
    // `?` is exactly one character.
    assert!(state.is_excluded(r"C:\Data\abc"));
    assert!(state.is_excluded(r"C:\Data\a-c"));
    assert!(!state.is_excluded(r"C:\Data\ac"));
    assert!(!state.is_excluded(r"C:\Data\abbc"));
    // A literal bracket path is protected by the literal test, and
    // `[a]b` also matches `ab` through the class.
    assert!(state.is_excluded(r"C:\Data\[a]b"));
    assert!(state.is_excluded(r"C:\Data\[a]b\child"));
    assert!(state.is_excluded(r"C:\Data\ab"));
    assert!(!state.is_excluded(r"C:\Data\a-c\child"));
    // The backtick path matches by the literal test; without
    // the backtick it matches through the -like escape, exactly
    // as Mole's Test-WhitelistPattern behaves.
    assert!(state.is_excluded(r"C:\Data\back`tick"));
    assert!(state.is_excluded(r"C:\Data\backtick"));
    // Negated class.
    assert!(state.is_excluded(r"C:\Data\by"));
    assert!(!state.is_excluded(r"C:\Data\xy"));
}

#[test]
fn wildcard_match_handles_unclosed_class_and_empty_star() {
    assert!(wildcard_match(r"C:\a[*", r"C:\a[*"));
    assert!(!wildcard_match(r"C:\a[*", r"C:\ab"));
    assert!(wildcard_match(r"C:\*\tmp", r"C:\one\tmp"));
    assert!(!wildcard_match(r"C:\*\tmp", r"C:\tmp"));
    assert!(wildcard_match(r"C:\*", r"C:\"));
    assert!(wildcard_match(r"C:\a\?", r"C:\a\z"));
    assert!(!wildcard_match(r"C:\a\?", r"C:\a\zz"));
    assert!(wildcard_match(r"C:\a\?", r"C:\a\\"));
    assert!(!wildcard_match(r"C:\a\?", r"C:\a\"));
    assert!(wildcard_match(r"C:\[a-c]x", r"C:\bx"));
}

#[test]
fn environment_variables_in_user_lines_are_expanded() {
    let root = temp_root("envvars");
    let state = load_text(
        &root,
        "%USERPROFILE%\\Keep\n%LOCALAPPDATA%\\KeepMe\n%NOPE%\\x\n",
    );
    assert!(state.is_excluded(r"C:\Users\tester\Keep\sub"));
    assert!(state.is_excluded(r"C:\Users\tester\AppData\Local\KeepMe\sub"));
    // An unknown variable is left as written, not expanded to
    // a root that covers a real folder.
    assert!(state.is_excluded(r"%NOPE%\x"));
    assert!(!state.is_excluded(r"C:\x"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn missing_or_empty_user_file_keeps_only_the_defaults() {
    let root = temp_root("missing");
    let missing = ExclusionState::load(&root.join("no-such-file.txt"), &fake_locations());
    assert!(!missing.retain_all());
    assert!(missing.is_excluded(r"C:\Users\tester\.nuget\x"));
    assert!(!missing.is_excluded(r"C:\Users\tester\Documents\x"));
    let empty = load_text(&root, "# no exclusions\n");
    assert!(!empty.retain_all());
    assert!(!empty.is_excluded(r"C:\Users\tester\Documents\x"));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn an_unreadable_user_file_retains_everything() {
    // A directory where the file should be: reading it fails
    // for a reason other than "not found".
    let root = temp_root("unreadable-dir");
    std::fs::create_dir(root.join("whitelist.txt")).expect("make directory at file path");
    let state = ExclusionState::load(&root.join("whitelist.txt"), &fake_locations());
    assert!(state.retain_all());
    assert!(state.is_excluded(r"C:\Users\tester\Documents\x"));
    assert!(state.is_excluded(r"D:\Anything\at-all"));
    assert_eq!(
        check_path_with_exclusions(
            r"D:\Safe\file.txt",
            Purpose::Other,
            &fake_locations(),
            &state
        ),
        Err(RefusalReason::ExclusionsUnreadable)
    );
    let _ = std::fs::remove_dir_all(&root);

    // Bytes that are not a recognised text encoding.
    let root = temp_root("unreadable-bytes");
    let file = root.join("whitelist.txt");
    write_file(&file, b"C:\\Keep\xFF\xFE\n");
    let state = ExclusionState::load(&file, &fake_locations());
    assert!(state.retain_all());
    let _ = std::fs::remove_dir_all(&root);

    // A NUL byte in a BOM-less file is not a text reading.
    let root = temp_root("unreadable-nul");
    let file = root.join("whitelist.txt");
    write_file(&file, b"C:\\Keep\0x\n");
    let state = ExclusionState::load(&file, &fake_locations());
    assert!(state.retain_all());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn non_ascii_user_lines_match_however_the_file_was_saved() {
    let path = "D:\\缓存\\模型";
    for (name, bytes) in [
        ("utf8", path.as_bytes().to_vec()),
        ("utf8-bom", {
            let mut bytes = vec![0xEF, 0xBB, 0xBF];
            bytes.extend_from_slice(path.as_bytes());
            bytes.push(b'\n');
            bytes
        }),
        ("utf16le", encode_utf16(&format!("{path}\n"), true)),
        ("utf16be", encode_utf16(&format!("{path}\n"), false)),
    ] {
        let root = temp_root(&format!("encoding-{name}"));
        let file = root.join("whitelist.txt");
        write_file(&file, &bytes);
        let state = ExclusionState::load(&file, &fake_locations());
        assert!(!state.retain_all(), "{name} must be readable");
        assert!(state.is_excluded(r"D:\缓存\模型\weights.bin"), "{name}");
        assert!(!state.is_excluded(r"D:\other"), "{name}");
        let _ = std::fs::remove_dir_all(&root);
    }
}

#[test]
fn a_bracket_containing_file_name_is_read_literally() {
    let root = temp_root("bracket-file");
    let file = root.join("[rules].txt");
    write_file(&file, root.to_string_lossy().as_ref().as_bytes());
    let state = ExclusionState::load(&file, &fake_locations());
    assert!(!state.retain_all());
    assert!(state.is_excluded(&format!(r"{}\keep.txt", root.to_string_lossy())));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn check_path_with_exclusions_refuses_excluded_and_allows_similar() {
    let state = ExclusionState::from_patterns(vec![r"D:\Safe\keep".to_owned()]);
    assert_eq!(
        check_path_with_exclusions(
            r"D:\Safe\keep\data.bin",
            Purpose::Other,
            &fake_locations(),
            &state
        ),
        Err(RefusalReason::Excluded)
    );
    assert!(
        check_path_with_exclusions(
            r"D:\Safe\keep-other\data.bin",
            Purpose::Other,
            &fake_locations(),
            &state
        )
        .is_ok()
    );
    // Protection still wins first, as in the protected check.
    assert_eq!(
        check_path_with_exclusions(
            r"D:\Program Files\App\file.exe",
            Purpose::Other,
            &fake_locations(),
            &state
        ),
        Err(RefusalReason::ProtectedTree)
    );
}

fn make_junction(link: &str, target: &str) -> bool {
    std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", link, target])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

#[test]
fn a_junction_exclusion_matches_by_link_and_by_final_spelling() {
    let root = temp_root("junction");
    let target = root.join("target");
    std::fs::create_dir_all(&target).expect("create target");
    let link = root.join("link");
    let link_text = link.to_string_lossy().into_owned();
    let target_text = target.to_string_lossy().into_owned();
    if !make_junction(&link_text, &target_text) {
        eprintln!("SKIPPED: mklink refused junction creation");
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    // Mixed with a wildcard and a literal, in the order that
    // used to desynchronise the parallel matcher arrays.
    let state = ExclusionState::from_patterns(vec![
        link_text.clone(),
        format!(r"{}\*.keep", root.to_string_lossy()),
        root.join("literal").to_string_lossy().into_owned(),
    ]);
    // The target is named in both its short (8.3) spelling, as
    // PathBuf gives it, and its long final spelling. is_excluded
    // judges the spelling it is given, so the long form is what
    // the canonical alias row matches; the combined check
    // resolves a candidate before judging it.
    let resolved_target = match platform::final_path(&link_text) {
        Ok(platform::final_path::ResolvedPath::Resolved(resolved)) => resolved,
        other => panic!("link must resolve to its target, got {other:?}"),
    };
    assert!(state.is_excluded(&format!(r"{link_text}\registry")));
    assert!(state.is_excluded(&format!(r"{resolved_target}\registry")));
    let _ = target_text;
    assert!(state.is_excluded(&format!(r"{}\saved.keep", root.to_string_lossy())));
    assert!(!state.is_excluded(&format!(r"{}\ordinary.tmp", root.to_string_lossy())));
    assert!(!state.is_excluded(&format!(r"{}\literal-other\child", root.to_string_lossy())));
    // Through the combined check as well: the resolved spelling
    // of the link child falls under the canonical alias row.
    assert_eq!(
        check_path_with_exclusions(
            &format!(r"{link_text}\registry"),
            Purpose::Other,
            &fake_locations(),
            &state
        ),
        Err(RefusalReason::Excluded)
    );
    let _ = std::process::Command::new("cmd")
        .args(["/c", "rmdir", &link_text])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let _ = std::fs::remove_dir_all(&root);
}
