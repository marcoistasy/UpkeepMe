//! Tests for reading Windows Installer's component list.

use std::time::{Duration, UNIX_EPOCH};

use crate::msi_folders::{component_file, local_day, msi_product_files, packed_product_code};

#[test]
fn a_product_code_is_packed_the_way_installer_stores_it() {
    // Each digit group is distinct, so any wrong order shows.
    assert_eq!(
        packed_product_code("{12345678-9ABC-DEF0-1234-56789abcdef0}").as_deref(),
        Some("87654321CBA90FED21436587A9CBED0F")
    );
    for other in [
        "",
        "Git_is1",
        "{12345678-9ABC-DEF0-1234-56789abcdef0}_is1",
        "12345678-9ABC-DEF0-1234-56789abcdef0",
        "{1234567-89ABC-DEF0-1234-56789abcdef0}",
        "{12345678-9ABC-DEF0-1234-56789abcdeg0}",
        "{é2345678-9ABC-DEF0-1234-56789abcdef0}",
    ] {
        assert_eq!(packed_product_code(other), None, "{other}");
    }
}

#[test]
fn only_a_file_on_a_drive_counts() {
    let file = |value| component_file(value);
    assert_eq!(
        file(r"C:\Program Files\nodejs\node.exe").as_deref(),
        Some(r"C:\Program Files\nodejs\node.exe")
    );
    assert_eq!(file(r"C?\a\é.dll").as_deref(), Some(r"C:\a\é.dll"));
    for other in [
        r"02:\SOFTWARE\Node.js\InstallPath",
        r"22:\SOFTWARE\Node.js\",
        r"C:\Program Files\nodejs\",
        r"\\nas\share\a.exe",
        "C:",
        "",
        "é:\\a",
    ] {
        assert_eq!(file(other), None, "{other}");
    }
}

#[test]
fn the_local_day_is_midnight_and_within_a_day() {
    for hours in 0..72 {
        // 29 February to 2 March 2024, then a year's end.
        for start in [1_709_164_800, 1_703_894_400] {
            let time = UNIX_EPOCH + Duration::from_secs(start + hours * 3600);
            let day = local_day(time).expect("a day");
            let seconds = day
                .duration_since(UNIX_EPOCH)
                .expect("after 1970")
                .as_secs();
            assert_eq!(seconds % 86_400, 0);
            let from = start + hours * 3600;
            assert!(seconds <= from + 14 * 3600 && from < seconds + 86_400 + 12 * 3600);
        }
    }
}

#[test]
fn real_installer_files_are_read_without_error() {
    // Read-only. Counts only, never names.
    let codes: Vec<String> = crate::list_uninstall_keys()
        .0
        .into_iter()
        .map(|key| key.subkey)
        .filter(|key| packed_product_code(key).is_some())
        .collect();
    let started = std::time::Instant::now();
    let files = msi_product_files(&codes, &|| false).expect("read the component list");
    let expand = |path: &str| {
        let user = std::env::var("APPDATA").unwrap_or_default();
        path.replace("%APPDATA%", &user)
    };
    let icons: Vec<String> = codes
        .iter()
        .filter_map(|code| crate::msi_product_icon(code))
        .map(|path| expand(&path))
        .collect();
    let by_windows = icons
        .iter()
        .filter(|path| crate::icon::extract_with_windows(path, 0, 48).is_some())
        .count();
    let in_all = icons
        .iter()
        .filter(|path| crate::extract_icon(path, 0, 48).is_some())
        .count();
    println!(
        "real installer icons: {} named, {by_windows} read by Windows alone, {in_all} in all",
        icons.len()
    );
    println!(
        "real installer files took {:?}: {} products asked, {} with files, {} files",
        started.elapsed(),
        codes.len(),
        files.len(),
        files.values().map(Vec::len).sum::<usize>()
    );
}
