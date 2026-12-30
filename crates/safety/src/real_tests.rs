//! Path-check cases that need the real environment: real
//! protected folders, 8.3 short names and a junction. Nothing
//! is deleted; a junction is created and removed only in a
//! folder the test made under `%TEMP%`.

use crate::check::check_path_with_locations;
use crate::{Purpose, RefusalReason, SystemLocations};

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

#[test]
fn real_environment_protects_real_protected_folders() {
    assert_eq!(
        crate::check_path(r"C:\Windows", Purpose::Other),
        Err(RefusalReason::ProtectedTree)
    );
    let locations = SystemLocations::from_env().expect("real system locations");
    assert_eq!(
        check_path_with_locations(r"C:\Windows\System32", Purpose::Other, &locations),
        Err(RefusalReason::ProtectedTree)
    );
    assert_eq!(
        check_path_with_locations(&locations.user_profile, Purpose::Other, &locations),
        Err(RefusalReason::ProfileRoot)
    );
    let probe = std::env::temp_dir().join("upkeepme-safety-safe-probe");
    assert!(
        check_path_with_locations(probe.to_string_lossy().as_ref(), Purpose::Other, &locations)
            .is_ok()
    );
}

#[test]
fn short_name_spelling_of_a_protected_tree_is_judged_by_its_final_path() {
    if !std::path::Path::new(r"C:\PROGRA~1").exists() {
        eprintln!("SKIPPED: volume does not create 8.3 short names");
        return;
    }
    let locations = SystemLocations::from_env().expect("real system locations");
    assert_eq!(
        check_path_with_locations(r"C:\PROGRA~1\SomeApp\file.exe", Purpose::Other, &locations),
        Err(RefusalReason::ProtectedTree)
    );
    // The other direction: the protected list stores the short
    // name, and a long candidate still matches its resolved form.
    let mut short_locations = fake_locations();
    short_locations.program_files = r"C:\PROGRA~1".to_owned();
    assert_eq!(
        check_path_with_locations(
            r"C:\Program Files\SomeApp\file.exe",
            Purpose::Other,
            &short_locations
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
fn a_junction_into_a_protected_tree_is_judged_by_its_final_path() {
    let root =
        std::env::temp_dir().join(format!("upkeepme-safety-junction-{}", std::process::id()));
    std::fs::create_dir_all(&root).expect("create temp root");
    let link = format!(r"{}\win-link", root.to_string_lossy());
    if !make_junction(&link, r"C:\Windows") {
        eprintln!("SKIPPED: mklink refused junction creation");
        let _ = std::fs::remove_dir_all(&root);
        return;
    }
    let locations = SystemLocations::from_env().expect("real system locations");
    assert_eq!(
        check_path_with_locations(&format!(r"{link}\System32"), Purpose::Other, &locations),
        Err(RefusalReason::ProtectedTree)
    );
    let _ = std::process::Command::new("cmd")
        .args(["/c", "rmdir", &link])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    let _ = std::fs::remove_dir_all(&root);
}
