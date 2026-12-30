//! Tests for the step 2b path checks. Path checks only: nothing
//! here deletes anything, so real protected folders may be named.
//! Fake locations keep most cases off the real machine; a few
//! cases use the real environment to prove 8.3, junction and
//! `\\?\` resolution against real protected trees.

use crate::check::{build_protected_forms, check_path_with_locations};
use crate::lists::{
    CLEAN_PROTECTED_PATH_SEGMENTS, EXACT_PROTECTED_PATH_SOURCES, PROTECTED_PATH_SEGMENTS,
    PROTECTED_PATH_SOURCES, protected_paths,
};
use crate::{Purpose, RefusalReason, SystemLocations};

/// Distinct, mostly non-existent locations, so protected forms
/// are their typed spellings and no real folder is involved.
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

fn check(path: &str, purpose: Purpose) -> Result<(), RefusalReason> {
    check_path_with_locations(path, purpose, &fake_locations())
}

fn refuse(path: &str, purpose: Purpose) -> RefusalReason {
    check(path, purpose).expect_err("path must be refused")
}

#[test]
fn list_counts_match_mole_before_deduplication() {
    assert_eq!(PROTECTED_PATH_SOURCES.len(), 15);
    assert_eq!(EXACT_PROTECTED_PATH_SOURCES.len(), 1);
    assert_eq!(PROTECTED_PATH_SEGMENTS.len(), 6);
    assert_eq!(CLEAN_PROTECTED_PATH_SEGMENTS.len(), 40);
    let expanded = protected_paths(&fake_locations()).expect("expand protected paths");
    assert_eq!(
        expanded.len(),
        15,
        "15 entries before duplicates are removed"
    );
    assert_eq!(expanded[0], r"C:\Windows");
    assert_eq!(expanded[8], r"D:\SysRoot");
    assert_eq!(expanded[14], r"D:\ProgramData\Microsoft\Windows Defender");
    let forms = build_protected_forms(&fake_locations()).expect("build forms");
    assert_eq!(forms.trees.len(), 15, "all fake locations are distinct");
    assert_eq!(forms.exact.len(), 1);
    assert_eq!(forms.packages.len(), 1);
}

#[test]
fn segment_lists_match_mole_in_full() {
    assert_eq!(
        PROTECTED_PATH_SEGMENTS,
        [
            r"Microsoft\Credentials",
            r"Microsoft\Protect",
            r"Microsoft\Crypto",
            r"Microsoft\Vault",
            r"Microsoft\SystemCertificates",
            r"Microsoft\Windows\Start Menu",
        ]
    );
    assert_eq!(
        CLEAN_PROTECTED_PATH_SEGMENTS,
        [
            ".ssh",
            ".gnupg",
            ".aws",
            ".azure",
            ".kube",
            ".docker",
            "Login Data",
            "Cookies",
            "Web Data",
            "Local Storage",
            "Session Storage",
            "IndexedDB",
            "Sessions",
            "Local Extension Settings",
            "Sync Extension Settings",
            "Managed Extension Settings",
            "Extension State",
            "Extension Rules",
            "Extension Scripts",
            r"Service Worker\ScriptCache",
            r"Service Worker\Database",
            "Sync Data",
            r"Service Worker\CacheStorage",
            r"Adobe\Common\Team Projects Cache",
            r"pypoetry\Cache\virtualenvs",
            r".yarn\cache",
            r".yarn\berry\cache",
            r"Yarn\Berry\cache",
            r"User\History",
            r".claude\projects",
            r".claude\file-history",
            r".claude\history.jsonl",
            r".claude\plans",
            r".claude\tasks",
            r".claude\plugins",
            r".claude\skills",
            r".codex\sessions",
            r".codex\archived_sessions",
            r".codex\auth.json",
            r".codex\history.jsonl",
        ]
    );
}

#[test]
fn duplicate_protected_entries_are_removed_when_forms_are_built() {
    let mut locations = fake_locations();
    locations.system_root = r"C:\Windows".to_owned();
    locations.windir = r"C:\Windows".to_owned();
    locations.program_files = r"C:\Windows".to_owned();
    locations.program_files_x86 = r"C:\Windows".to_owned();
    locations.program_data = r"C:\Windows".to_owned();
    assert_eq!(protected_paths(&locations).expect("expand").len(), 15);
    let forms = build_protected_forms(&locations).expect("build forms");
    // The eight literals stay distinct; only the environment
    // entries collapse onto C:\Windows and each other.
    assert_eq!(forms.trees.len(), 10);
}

#[test]
fn rule_2_empty_relative_and_drive_relative_are_refused() {
    assert_eq!(refuse("", Purpose::Other), RefusalReason::EmptyPath);
    assert_eq!(refuse("   ", Purpose::Other), RefusalReason::EmptyPath);
    assert_eq!(
        refuse(r"relative\file.txt", Purpose::Other),
        RefusalReason::RelativePath
    );
    assert_eq!(
        refuse(r"C:file.txt", Purpose::Other),
        RefusalReason::RelativePath
    );
    // The allowed case is asserted directly: a plain path under a
    // fake root is fine.
    assert!(check(r"D:\Safe\cache\file.txt", Purpose::Other).is_ok());
}

#[test]
fn rule_2_missing_system_location_refuses_everything() {
    let mut locations = fake_locations();
    locations.user_profile = String::new();
    assert_eq!(
        check_path_with_locations(r"D:\Safe\file.txt", Purpose::Other, &locations),
        Err(RefusalReason::SystemLocationUnavailable {
            location: "USERPROFILE"
        })
    );
    let mut locations = fake_locations();
    locations.local_appdata = "   ".to_owned();
    assert_eq!(
        check_path_with_locations(r"D:\Safe\file.txt", Purpose::Other, &locations),
        Err(RefusalReason::SystemLocationUnavailable {
            location: "LOCALAPPDATA"
        })
    );
    let mut locations = fake_locations();
    locations.system_root = String::new();
    assert_eq!(
        check_path_with_locations(r"D:\Safe\file.txt", Purpose::Other, &locations),
        Err(RefusalReason::SystemLocationUnavailable {
            location: "SYSTEMROOT"
        })
    );
}

#[test]
fn rule_3_protected_trees_refuse_and_prefix_siblings_are_allowed() {
    assert_eq!(
        refuse(r"D:\Program Files\SomeApp\file.exe", Purpose::Other),
        RefusalReason::ProtectedTree
    );
    assert_eq!(
        refuse(r"D:\SysRoot\System32\kernel32.dll", Purpose::Other),
        RefusalReason::ProtectedTree
    );
    assert_eq!(
        refuse(
            r"D:\ProgramData\Microsoft\Windows Defender\Scan\file",
            Purpose::Other
        ),
        RefusalReason::ProtectedTree
    );
    assert!(check(r"D:\Program Files2\SomeApp\file.exe", Purpose::Other).is_ok());
    assert!(check(r"D:\SysRoot2\file.txt", Purpose::Other).is_ok());
    assert!(check(r"D:\My Program Files\file.exe", Purpose::Other).is_ok());
}

#[test]
fn rule_3_protected_segments_match_whole_segments_only() {
    assert_eq!(
        refuse(
            r"C:\Users\tester\AppData\Roaming\Microsoft\Crypto\RSA\k",
            Purpose::Other
        ),
        RefusalReason::ProtectedSegment
    );
    assert_eq!(
        refuse(
            r"C:\Users\tester\Microsoft\Windows\Start Menu\Programs\App.lnk",
            Purpose::Cleaning
        ),
        RefusalReason::ProtectedSegment
    );
    assert!(
        check(
            r"C:\Users\tester\AppData\Roaming\Microsoft\Cryptography\x",
            Purpose::Other
        )
        .is_ok()
    );
    assert!(
        check(
            r"C:\Users\tester\AppData\Local\Microsoft\VaultCache\x",
            Purpose::Other
        )
        .is_ok()
    );
}

#[test]
fn rule_4_profile_root_is_exact_but_children_are_allowed() {
    assert_eq!(
        refuse(r"C:\Users\tester", Purpose::Other),
        RefusalReason::ProfileRoot
    );
    assert!(check(r"C:\Users\tester\Documents\file.txt", Purpose::Other).is_ok());
    assert!(
        check(
            r"C:\Users\tester\AppData\Local\Temp\file.txt",
            Purpose::Other
        )
        .is_ok()
    );
}

#[test]
fn rule_5_clean_only_segments_apply_only_while_cleaning() {
    assert_eq!(
        refuse(r"C:\Users\tester\.ssh\id_ed25519", Purpose::Cleaning),
        RefusalReason::CleanProtectedSegment
    );
    assert_eq!(
        refuse(
            r"C:\Users\tester\AppData\Local\Google\Chrome\User Data\Default\Cookies",
            Purpose::Cleaning
        ),
        RefusalReason::CleanProtectedSegment
    );
    assert!(check(r"C:\Users\tester\.ssh\id_ed25519", Purpose::Other).is_ok());
    assert!(check(r"C:\Users\tester\.sshd-cache\file", Purpose::Cleaning).is_ok());
    assert!(
        check(
            r"C:\Users\tester\project\node_modules\Cookies\index.js",
            Purpose::Other
        )
        .is_ok()
    );
    assert_eq!(
        refuse(
            r"C:\Users\tester\project\node_modules\Cookies\index.js",
            Purpose::Cleaning
        ),
        RefusalReason::CleanProtectedSegment
    );
}

#[test]
fn every_clean_only_segment_is_clean_only() {
    for entry in CLEAN_PROTECTED_PATH_SEGMENTS {
        let path = format!(r"C:\Users\tester\probe\{entry}\file");
        assert_eq!(
            refuse(&path, Purpose::Cleaning),
            RefusalReason::CleanProtectedSegment,
            "{entry} must refuse while cleaning"
        );
        assert!(
            check(&path, Purpose::Other).is_ok(),
            "{entry} must allow otherwise"
        );
    }
}

#[test]
fn every_protected_segment_refuses_for_every_purpose() {
    for entry in PROTECTED_PATH_SEGMENTS {
        let path = format!(r"C:\Users\tester\probe\{entry}\file");
        assert_eq!(
            refuse(&path, Purpose::Other),
            RefusalReason::ProtectedSegment,
            "{entry}"
        );
        assert_eq!(
            refuse(&path, Purpose::Cleaning),
            RefusalReason::ProtectedSegment,
            "{entry}"
        );
    }
}

#[test]
fn packages_are_protected_with_only_the_teams_cache_exception() {
    let packages = r"C:\Users\tester\AppData\Local\Packages";
    assert_eq!(
        refuse(&format!(r"{packages}\App\LocalState\file"), Purpose::Other),
        RefusalReason::Packages
    );
    assert_eq!(
        refuse(
            &format!(r"{packages}\App\LocalState\file"),
            Purpose::Cleaning
        ),
        RefusalReason::Packages
    );
    let teams = format!(r"{packages}\MSTeams_8wekyb3d8bbwe\LocalCache\Microsoft\MSTeams\EBWebView");
    for leaf in [
        r"Default\Cache\entry",
        r"Default\Code Cache\entry",
        r"Default\GPUCache",
    ] {
        assert!(
            check(&format!(r"{teams}\{leaf}"), Purpose::Cleaning).is_ok(),
            "{leaf} must be allowed while cleaning"
        );
        assert_eq!(
            refuse(&format!(r"{teams}\{leaf}"), Purpose::Other),
            RefusalReason::Packages,
            "{leaf} must refuse outside cleaning"
        );
    }
    assert_eq!(
        refuse(
            &format!(r"{teams}\Default\CacheStorage\offline"),
            Purpose::Cleaning
        ),
        RefusalReason::Packages
    );
    assert_eq!(
        refuse(&format!(r"{teams}\Cache\entry"), Purpose::Cleaning),
        RefusalReason::Packages
    );
    assert_eq!(
        refuse(
            r"C:\Users\tester\AppData\Local\Packages\Other_app\LocalCache\Default\Cache\entry",
            Purpose::Cleaning
        ),
        RefusalReason::Packages
    );
}

#[test]
fn drive_root_and_parent_of_protected_are_refused() {
    assert_eq!(refuse(r"C:\", Purpose::Other), RefusalReason::DriveRoot);
    assert_eq!(refuse(r"D:\", Purpose::Other), RefusalReason::DriveRoot);
    assert_eq!(
        refuse(r"C:\Users", Purpose::Other),
        RefusalReason::ParentOfProtected
    );
    assert_eq!(
        refuse(r"D:\ProgramData", Purpose::Other),
        RefusalReason::ParentOfProtected
    );
    assert!(check(r"C:\Users\tester\Documents", Purpose::Other).is_ok());
    assert!(check(r"D:\ProgramData2\file", Purpose::Other).is_ok());
}

#[test]
fn rule_7_prefix_ads_network_and_trailing_alias_spellings_are_judged() {
    assert_eq!(
        refuse(r"\\?\C:\Windows\System32", Purpose::Other),
        RefusalReason::ProtectedTree
    );
    assert_eq!(
        refuse(r"\\server\share\file.txt", Purpose::Other),
        RefusalReason::NetworkPath
    );
    assert_eq!(
        refuse(r"\\?\UNC\server\share\file.txt", Purpose::Other),
        RefusalReason::NetworkPath
    );
    assert_eq!(
        refuse(
            r"\\?\GLOBALROOT\Device\HarddiskVolume1\Windows",
            Purpose::Other
        ),
        RefusalReason::UnsafeAlias
    );
    assert_eq!(
        refuse(r"\\?", Purpose::Other),
        RefusalReason::InvalidSpelling
    );
    assert_eq!(
        refuse(r"C:\Users\tester\file:stream", Purpose::Other),
        RefusalReason::UnsafeAlias
    );
    assert_eq!(
        refuse(r"D:\Program Files.\App", Purpose::Other),
        RefusalReason::ProtectedTree
    );
    assert_eq!(
        refuse(r"D:\SysRoot \System32", Purpose::Other),
        RefusalReason::ProtectedTree
    );
    assert_eq!(
        refuse(r"C:\Users\tester\...\foo", Purpose::Other),
        RefusalReason::UnsafeAlias
    );
    assert_eq!(
        refuse(r"D:\Safe\foo.\bar", Purpose::Other),
        RefusalReason::UnsafeAlias
    );
    assert!(check(r"D:\Safe\foo\bar", Purpose::Other).is_ok());
    assert!(check(r"\\?\D:\Safe\file.txt", Purpose::Other).is_ok());
}

#[test]
fn case_folding_covers_non_ascii_letters() {
    let mut locations = fake_locations();
    locations.user_profile = r"C:\Users\Zoë".to_owned();
    assert_eq!(
        check_path_with_locations(r"C:\Users\ZOË", Purpose::Other, &locations),
        Err(RefusalReason::ProfileRoot)
    );
    assert!(
        check_path_with_locations(r"C:\Users\Zoë\Documents", Purpose::Other, &locations).is_ok()
    );
    assert!(check_path_with_locations(r"C:\Users\Zoe", Purpose::Other, &locations).is_ok());
    assert_eq!(
        refuse(r"d:\program files\someapp", Purpose::Other),
        RefusalReason::ProtectedTree
    );
}

#[test]
fn dot_dot_expands_before_judging() {
    assert_eq!(
        refuse(r"D:\Program Files\..\Program Files\App", Purpose::Other),
        RefusalReason::ProtectedTree
    );
    assert!(check(r"C:\Users\tester\..\tester\Documents", Purpose::Other).is_ok());
}
