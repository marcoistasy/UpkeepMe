//! Tests for step 3g's icon search.

use std::path::PathBuf;

use crate::engine::icons::{
    DiskIconLoader, IconJob, IconLoader, main_programs, own_uninstaller, parse_icon_source, penalty,
};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("upkeepme-icons-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("make the test folder");
        Self(path)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("make a folder");
        std::fs::write(&path, bytes).expect("write a file");
        path.to_string_lossy().into_owned()
    }

    fn path(&self) -> String {
        self.0.to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A 16 by 16 icon of one colour.
fn ico(blue: u8) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0];
    out.extend((40u32 + 16 * 16 * 4 + 16 * 4).to_le_bytes());
    out.extend(22u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(16i32.to_le_bytes());
    out.extend(32i32.to_le_bytes());
    out.extend([1, 0, 32, 0]);
    out.extend([0; 24]);
    for _ in 0..16 * 16 {
        out.extend([blue, 0, 0, 255]);
    }
    out.extend([0; 16 * 4]);
    out
}

fn job(icon: Option<&str>, folder: Option<&str>, name: &str) -> IconJob {
    IconJob {
        id: name.to_owned(),
        name: name.to_owned(),
        icon_source: icon.map(str::to_owned),
        install_folder: folder.map(str::to_owned),
        uninstall_command: None,
    }
}

#[test]
fn icon_values_are_split_into_a_file_and_a_number() {
    let lookup = |name: &str| (name == "ProgramFiles").then(|| r"C:\Program Files".to_owned());
    for (raw, path, index) in [
        (r"C:\A B\a.exe", r"C:\A B\a.exe", 0),
        (r"C:\A B\a.exe,3", r"C:\A B\a.exe", 3),
        (r"C:\A B\a.exe, -101", r"C:\A B\a.exe", -101),
        (r#""C:\A B\a.exe",2"#, r"C:\A B\a.exe", 2),
        (r#""C:\A B\a.exe,2""#, r"C:\A B\a.exe", 2),
        (r#""C:\A, B\a.exe""#, r"C:\A, B\a.exe", 0),
        (r"C:\A, B\a.exe", r"C:\A, B\a.exe", 0),
        (r"%ProgramFiles%\a.ico", r"C:\Program Files\a.ico", 0),
        ("C:/x/a.ico", r"C:\x\a.ico", 0),
        (r#""C:\open.exe"#, r"C:\open.exe", 0),
        (r"C:\é\日本.exe,1", r"C:\é\日本.exe", 1),
    ] {
        assert_eq!(
            parse_icon_source(raw, &lookup),
            Some((path.to_owned(), index)),
            "{raw}"
        );
    }
    for empty in ["", "  ", "\"\"", ",0"] {
        assert_eq!(parse_icon_source(empty, &lookup), None, "{empty:?}");
    }
}

#[test]
fn uninstallers_and_crash_reporters_are_penalised_as_in_bcu() {
    assert_eq!(penalty("unins000.exe", "Acme"), 20);
    assert_eq!(penalty("Uninstall.exe", "Acme"), 20);
    assert_eq!(penalty("AcmeCrashHandler.exe", "Acme"), 10);
    assert_eq!(penalty("CrashPlan.exe", "CrashPlan"), 0);
    assert_eq!(penalty("BugReport.exe", "Acme"), 10);
    assert_eq!(penalty("AcmeUninstaller.exe", "Acme"), 4);
    assert_eq!(penalty("AcmeUnins.exe", "Acme"), 2);
    assert_eq!(penalty("Acme.exe", "Acme"), 0);
}

#[test]
fn the_main_program_is_the_closest_name_and_not_the_uninstaller() {
    let folder = Folder::new("main");
    for name in ["Uninstall.exe", "acme-helper-service.exe", "Acme.exe"] {
        folder.file(name, b"MZ");
    }
    let found = main_programs(&folder.path(), "Acme 3.1");
    assert_eq!(found.len(), 3);
    assert!(found[0].ends_with(r"\Acme.exe"), "{found:?}");
    assert!(found[2].ends_with(r"\Uninstall.exe"), "{found:?}");
    let empty = Folder::new("none");
    assert!(main_programs(&empty.path(), "Acme").is_empty());
    assert!(main_programs(r"\\nas\share\Acme", "Acme").is_empty());
}

#[test]
fn the_registered_icon_wins_and_the_main_program_is_the_fallback() {
    let folder = Folder::new("load");
    let registered = folder.file("registered.ico", &ico(200));
    // Windows finds an icon by content, so an icon file named
    // as a program stands in for one.
    folder.file(r"App\Acme.exe", &ico(90));
    let install = folder.0.join("App").to_string_lossy().into_owned();
    let blue = |job: IconJob| {
        DiskIconLoader.load(&job).map(|image| {
            assert_eq!((image.width, image.height), (48, 48));
            image.rgba[(24 * 48 + 24) * 4 + 2]
        })
    };
    // Windows may round a colour by one when it scales an
    // icon, so near enough is right.
    let is_near = |found: Option<u8>, expected: u8| {
        assert!(
            found.is_some_and(|found| found.abs_diff(expected) <= 3),
            "{found:?} is not near {expected}"
        );
    };
    is_near(blue(job(Some(&registered), Some(&install), "Acme")), 200);
    // A wrong number falls back to the first icon.
    is_near(
        blue(job(Some(&format!("{registered},7")), None, "Acme")),
        200,
    );
    let missing = folder.0.join("gone.ico").to_string_lossy().into_owned();
    is_near(blue(job(Some(&missing), Some(&install), "Acme")), 90);
    assert_eq!(blue(job(Some(&missing), None, "Acme")), None);
}

#[test]
fn every_fallback_is_tried_in_bcu_order() {
    let folder = Folder::new("order");
    let command = format!("\"{}\" /S", folder.file(r"Setup\un.exe", &ico(40)));
    folder.file(r"App\Acme.exe", b"MZ, but no icon");
    let mut wanted = job(None, Some(&format!(r"{}\App", folder.path())), "Acme");
    let blue = |job: &IconJob| {
        let found = DiskIconLoader.load(job).expect("an icon");
        // Rounded to tens, because scaling may shift a colour.
        (u32::from(found.rgba[(24 * 48 + 24) * 4 + 2]) + 5) / 10 * 10
    };
    assert_eq!(DiskIconLoader.load(&wanted), None);
    // Each better choice is added and must win.
    wanted.uninstall_command = Some(command);
    assert_eq!(blue(&wanted), 40, "the uninstaller itself");
    folder.file(r"App\AcmeHelperTool.exe", &ico(80));
    assert_eq!(blue(&wanted), 80, "the second program");
    folder.file(r"Setup\logo.ico", &ico(120));
    assert_eq!(blue(&wanted), 120, "a known name by the uninstaller");
    folder.file(r"App\app.ico", &ico(160));
    assert_eq!(blue(&wanted), 160, "a known name in the app's folder");
    wanted.icon_source = Some(folder.file("own.ico", &ico(200)));
    assert_eq!(blue(&wanted), 200, "the registered icon");
}

#[test]
fn a_program_of_windows_is_never_the_apps_uninstaller() {
    let lookup = |name: &str| match name {
        "SystemRoot" => Some(r"C:\Windows".to_owned()),
        "ProgramFiles" => Some(r"C:\Program Files".to_owned()),
        _ => None,
    };
    for command in [
        "MsiExec.exe /X{ABC}",
        r"C:\Windows\System32\msiexec.exe /X{ABC}",
        r"%SystemRoot%\System32\rundll32.exe x.dll,Uninstall",
        r"D:\Copy\msiexec.exe /X{ABC}",
        r"\\nas\share\un.exe /S",
        "un.exe",
        "",
    ] {
        assert_eq!(own_uninstaller(command, &lookup), None, "{command}");
    }
    for (command, path) in [
        (
            r"%ProgramFiles%\A B\un.exe /S",
            r"C:\Program Files\A B\un.exe",
        ),
        (
            r#""C:\Windows Tools\un.exe" /S"#,
            r"C:\Windows Tools\un.exe",
        ),
    ] {
        assert_eq!(own_uninstaller(command, &lookup).as_deref(), Some(path));
    }
}

#[test]
fn a_network_icon_is_never_opened() {
    let started = std::time::Instant::now();
    let icon = job(Some(r"\\203.0.113.1\share\a.ico"), None, "Acme");
    assert_eq!(DiskIconLoader.load(&icon), None);
    assert!(started.elapsed() < std::time::Duration::from_secs(1));
}
