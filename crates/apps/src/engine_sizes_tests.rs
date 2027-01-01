//! Tests for step 3g's size rules and folder measuring.

use std::path::PathBuf;
use std::time::Duration;

use upkeepme_core::app::{
    App, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource,
    SizeValue,
};

use crate::engine::real::folders_to_scan;
use crate::engine::sizes::{
    DiskMeasurer, FolderMeasurer, MEASURE_LIMIT, OUTLIER_BYTES, SystemFolders, plan_sizes,
    settle_size,
};

fn app(id: &str, folder: Option<&str>, size: Option<u64>) -> App {
    let mut app = App::from_registry_key(
        RegistryKeyRef {
            hive: RegistryHive::LocalMachine,
            view: RegistryView::View64,
            subkey: id.to_owned(),
        },
        KnownOrUnknown::known(id.to_owned()),
    );
    app.id = id.to_owned();
    if let Some(folder) = folder {
        app.install_folder = KnownOrUnknown::known(folder.to_owned());
    }
    if let Some(bytes) = size {
        app.size = KnownOrUnknown::known(registry(bytes));
    }
    app
}

fn registry(bytes: u64) -> SizeValue {
    SizeValue {
        bytes,
        source: SizeSource::Registry,
    }
}

fn system() -> SystemFolders {
    SystemFolders::from_env(&|name| {
        Some(
            match name {
                "SystemRoot" => r"C:\Windows",
                "ProgramFiles" => r"C:\Program Files",
                "ProgramFiles(x86)" => r"C:\Program Files (x86)",
                "ProgramData" => r"C:\ProgramData",
                "USERPROFILE" => r"C:\Users\Sam",
                "APPDATA" => r"C:\Users\Sam\AppData\Roaming",
                "LOCALAPPDATA" => r"C:\Users\Sam\AppData\Local",
                _ => return None,
            }
            .to_owned(),
        )
    })
}

fn measured(apps: &[App]) -> Vec<String> {
    plan_sizes(apps, &system())
        .jobs
        .into_iter()
        .map(|job| job.id)
        .collect()
}

#[test]
fn a_registry_size_up_to_ten_gigabytes_is_trusted() {
    assert_eq!(OUTLIER_BYTES, 10_737_418_240);
    let folder = Some(r"C:\Program Files\Acme");
    assert!(measured(&[app("a", folder, Some(OUTLIER_BYTES))]).is_empty());
    assert_eq!(
        measured(&[app("a", folder, Some(OUTLIER_BYTES + 1))]),
        ["a"]
    );
    assert_eq!(measured(&[app("a", folder, None)]), ["a"]);
}

#[test]
fn a_size_the_source_estimated_is_never_measured() {
    let mut steam = app("steam", Some(r"C:\Steam"), None);
    steam.source = AppSource::Steam;
    steam.size = KnownOrUnknown::known(SizeValue {
        bytes: OUTLIER_BYTES * 5,
        source: SizeSource::Estimated,
    });
    assert!(measured(&[steam]).is_empty());
}

#[test]
fn a_huge_size_loses_only_to_one_ten_times_smaller() {
    let claimed = registry(OUTLIER_BYTES * 2);
    let result = |bytes| settle_size(Some(&claimed), Ok(bytes)).as_known().cloned();
    let tenth = OUTLIER_BYTES * 2 / 10;
    assert_eq!(
        result(tenth),
        Some(SizeValue {
            bytes: tenth,
            source: SizeSource::Measured
        })
    );
    assert_eq!(result(tenth + 1), Some(claimed.clone()));
    assert_eq!(result(u64::MAX), Some(claimed.clone()), "no overflow");
    assert_eq!(result(0), Some(claimed.clone()), "empty proves nothing");
    let failed = settle_size(Some(&claimed), Err("denied".into()));
    assert_eq!(failed.as_known(), Some(&claimed));
}

#[test]
fn a_missing_size_becomes_the_measurement_or_a_reason_never_zero() {
    assert_eq!(
        settle_size(None, Ok(5)).as_known().map(|size| size.bytes),
        Some(5)
    );
    for failure in [Ok(0), Err("denied".to_owned())] {
        assert!(!settle_size(None, failure).is_known());
    }
}

#[test]
fn a_folder_shared_by_two_visible_apps_is_not_measured() {
    let apps = [
        app("a", Some(r"C:\Program Files\Acme"), None),
        app("b", Some(r#""c:/program files/ACME/""#), None),
        app("c", Some(r"C:\Program Files\Other"), None),
    ];
    let plan = plan_sizes(&apps, &system());
    assert_eq!(plan.jobs.len(), 1);
    assert_eq!(plan.jobs[0].id, "c");
    assert_eq!(plan.unknown.len(), 2);
}

#[test]
fn a_hidden_entry_with_the_same_folder_does_not_block_its_app() {
    let mut hidden = app("msi", Some(r"C:\Program Files\Acme"), None);
    hidden.system_component = true;
    let apps = [hidden, app("acme", Some(r"C:\Program Files\Acme"), None)];
    // The visible app is measured, and comes first. The hidden
    // entry sees a visible owner and is not measured.
    assert_eq!(measured(&apps), ["acme"]);
}

#[test]
fn a_folder_holding_another_app_is_not_measured_but_the_inner_one_is() {
    let apps = [
        app("vendor", Some(r"C:\Program Files\Vendor"), None),
        app("product", Some(r"C:\Program Files\Vendor\Product"), None),
        app("vendor2", Some(r"C:\Program Files\Vendor2"), None),
        app("vendor-x", Some(r"C:\Program Files\Vendor-X"), None),
    ];
    let mut ids = measured(&apps);
    ids.sort();
    assert_eq!(ids, ["product", "vendor-x", "vendor2"]);
}

#[test]
fn system_and_shared_folders_and_odd_paths_are_never_measured() {
    for folder in [
        r"C:\",
        r"C:",
        r"C:\Windows",
        r"C:\Windows\System32\Acme",
        r"C:\Program Files",
        r"C:\Users",
        r"C:\Users\Sam",
        r"C:\ProgramData",
        r"C:\Program Files\Common Files\Acme",
        r"C:\Program Files\WindowsApps",
        r"D:\Programs",
        r"\\nas\apps\Acme",
        r"\\?\C:\Acme",
        r"Acme",
        r"C:\Program Files\Acme\..",
        "",
    ] {
        let plan = plan_sizes(&[app("a", Some(folder), None)], &system());
        assert!(plan.jobs.is_empty(), "{folder:?} must not be measured");
        assert_eq!(plan.unknown.len(), 1, "{folder:?} needs a reason");
    }
    assert_eq!(
        measured(&[app("a", Some(r"C:\Windows2\Acme"), None)]),
        ["a"]
    );
}

#[test]
fn an_unusable_folder_keeps_a_doubtful_registry_size() {
    let plan = plan_sizes(
        &[app("a", Some(r"C:\Windows"), Some(OUTLIER_BYTES * 3))],
        &system(),
    );
    assert!(plan.jobs.is_empty() && plan.unknown.is_empty());
}

#[test]
fn planning_five_thousand_apps_is_quick() {
    let apps: Vec<App> = (0..5000)
        .map(|n| {
            app(
                &format!("app{n}"),
                Some(&format!(r"C:\Program Files\Vendor{}\App{n}", n / 7)),
                None,
            )
        })
        .collect();
    let started = std::time::Instant::now();
    assert_eq!(plan_sizes(&apps, &system()).jobs.len(), 5000);
    assert!(started.elapsed() < Duration::from_secs(2));
}

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("upkeepme-size-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("make the test folder");
        Self(path)
    }

    fn file(&self, name: &str, bytes: usize) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().expect("has a parent")).expect("make a folder");
        std::fs::write(path, vec![1u8; bytes]).expect("write a file");
    }

    fn measure(&self, name: &str) -> Result<u64, String> {
        let folder = self.0.join(name).to_string_lossy().into_owned();
        DiskMeasurer {
            limit: MEASURE_LIMIT,
        }
        .measure(&folder, &|| false)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_real_folder_is_added_up_through_its_subfolders() {
    let folder = Folder::new("sum");
    folder.file(r"App\a.bin", 1000);
    folder.file(r"App\deep\日本語\b.bin", 234);
    folder.file(r"App\deep\empty.bin", 0);
    folder.file(r"Beside\c.bin", 5000);
    assert_eq!(folder.measure("App"), Ok(1234));
}

#[test]
fn a_link_inside_is_not_followed_and_a_linked_folder_is_refused() {
    let folder = Folder::new("link");
    folder.file(r"App\a.bin", 10);
    folder.file(r"Elsewhere\big.bin", 9000);
    let link = |name: &str| {
        let made = std::process::Command::new("cmd")
            .args(["/c", "mklink", "/J"])
            .arg(folder.0.join(name))
            .arg(folder.0.join("Elsewhere"))
            .output();
        made.is_ok_and(|output| output.status.success())
            && std::fs::symlink_metadata(folder.0.join(name))
                .is_ok_and(|data| data.file_type().is_symlink())
    };
    if !link(r"App\inner") || !link("Outer") {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    assert_eq!(folder.measure("App"), Ok(10));
    assert!(folder.measure("Outer").is_err());
}

#[test]
fn the_folder_store_packages_share_is_never_searched_for_apps() {
    let folder = Folder::new("roots");
    let in_folder = |name: &str| {
        folder.file(&format!(r"{name}\a.bin"), 1);
        folder.0.join(name).to_string_lossy().into_owned()
    };
    let package = |name: &str| {
        let mut app = App::from_package(name, KnownOrUnknown::known(name.to_owned()));
        app.install_folder = KnownOrUnknown::known(in_folder(&format!(r"WindowsApps\{name}")));
        app
    };
    let apps = [
        package("One"),
        package("Two"),
        app("a", Some(&in_folder(r"Tools\A")), None),
        app("b", Some(&in_folder(r"Tools\B")), None),
    ];
    // A parent shared by two ordinary apps still counts.
    assert_eq!(
        folders_to_scan(&[], &apps, &[]),
        [folder.0.join("Tools").to_string_lossy().into_owned()]
    );
}

#[test]
fn a_steam_library_a_file_and_a_missing_folder_are_refused() {
    let folder = Folder::new("refuse");
    folder.file(r"Steam\steamapps\common\Game\game.bin", 100);
    folder.file("file.bin", 5);
    assert!(folder.measure("Steam").is_err());
    assert!(folder.measure("file.bin").is_err());
    assert!(folder.measure("missing").is_err());
    let measurer = DiskMeasurer {
        limit: MEASURE_LIMIT,
    };
    assert!(measurer.measure(r"\\nas\share\App", &|| false).is_err());
}

#[test]
fn a_folder_on_a_disconnected_drive_is_unknown_not_a_crash() {
    // `Z:` is not a drive on this PC. Even if it were a
    // removable drive, the folder is not there: either way
    // the measurement is an error, never a panic or zero.
    let measurer = DiskMeasurer {
        limit: MEASURE_LIMIT,
    };
    assert!(
        measurer
            .measure(r"Z:\Not Connected\Acme", &|| false)
            .is_err()
    );
}

#[test]
fn measuring_stops_at_its_limit_and_when_cancelled() {
    let folder = Folder::new("stop");
    folder.file(r"App\a.bin", 10);
    let path = folder.0.join("App").to_string_lossy().into_owned();
    let no_time = DiskMeasurer {
        limit: Duration::ZERO,
    };
    assert!(no_time.measure(&path, &|| false).is_err());
    let measurer = DiskMeasurer {
        limit: MEASURE_LIMIT,
    };
    assert!(measurer.measure(&path, &|| true).is_err());
}
