//! Tests for the Scoop scan in [`crate::scan_scoop`]:
//! the Scoop entry, user and global apps, problems
//! from a bad manifest, and the not-installed case.

use crate::{ScanProblem, ScoopApp, ScoopListing, ScoopSource, scan_scoop};
use upkeepme_core::app::{AppSource, KnownOrUnknown, UninstallerType};

struct FakeScoopSource {
    listing: ScoopListing,
}

impl FakeScoopSource {
    fn with(listing: ScoopListing) -> Self {
        Self { listing }
    }

    fn installed(games: Vec<ScoopApp>) -> Self {
        Self::with(ScoopListing {
            installed: true,
            user_root: Some(r"C:\Users\tester\scoop".to_owned()),
            global_root: Some(r"C:\ProgramData\scoop".to_owned()),
            apps: games,
            problems: Vec::new(),
        })
    }
}

impl ScoopSource for FakeScoopSource {
    fn listing(&self) -> ScoopListing {
        self.listing.clone()
    }
}

fn app(name: &str, version: Option<&str>, global: bool) -> ScoopApp {
    ScoopApp {
        name: name.to_owned(),
        version: version.map(str::to_owned),
        global,
        homepage: Some(format!("https://example.invalid/{name}")),
        install_dir: Some(format!(r"C:\scoop\apps\{name}")),
    }
}

#[test]
fn scoop_itself_and_its_apps_are_listed() {
    let result = scan_scoop(&FakeScoopSource::installed(vec![
        app("acme", Some("1.2.3"), false),
        app("globalapp", Some("2.0"), true),
    ]));
    assert!(result.problems.is_empty());
    assert_eq!(result.apps.len(), 3);

    let scoop = &result.apps[0];
    assert_eq!(scoop.id, "Scoop");
    assert_eq!(scoop.rating_id.as_deref(), Some("Scoop"));
    assert_eq!(scoop.source, AppSource::Scoop);
    assert_eq!(scoop.uninstaller_type, UninstallerType::PowerShell);
    assert_eq!(
        scoop.install_folder,
        KnownOrUnknown::known(r"C:\Users\tester\scoop".to_owned())
    );
    assert_eq!(
        scoop.uninstall_command,
        KnownOrUnknown::known(
            r#"powershell.exe -NoProfile -ex unrestricted "C:\Users\tester\scoop\shims\scoop.ps1" uninstall scoop"#.to_owned()
        )
    );
    assert_eq!(
        scoop.web_link,
        KnownOrUnknown::known("https://github.com/ScoopInstaller/Scoop".to_owned())
    );

    let acme = &result.apps[1];
    assert_eq!(acme.id, "Scoop acme");
    assert_eq!(acme.rating_id.as_deref(), Some("Scoop acme"));
    assert_eq!(acme.name, KnownOrUnknown::known("acme".to_owned()));
    assert_eq!(acme.version, KnownOrUnknown::known("1.2.3".to_owned()));
    assert_eq!(
        acme.uninstall_command,
        KnownOrUnknown::known(
            r#"powershell.exe -NoProfile -ex unrestricted "C:\Users\tester\scoop\shims\scoop.ps1" uninstall acme"#.to_owned()
        )
    );

    let global = &result.apps[2];
    assert_eq!(
        global.uninstall_command,
        KnownOrUnknown::known(
            r#"powershell.exe -NoProfile -ex unrestricted "C:\Users\tester\scoop\shims\scoop.ps1" uninstall globalapp --global"#.to_owned()
        )
    );
}

#[test]
fn scoop_not_installed_gives_an_empty_result_with_no_problem() {
    let result = scan_scoop(&FakeScoopSource::with(ScoopListing::default()));
    assert!(result.apps.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_bad_manifest_problem_does_not_lose_the_apps() {
    let mut listing = ScoopListing {
        installed: true,
        user_root: Some(r"C:\Users\tester\scoop".to_owned()),
        global_root: None,
        apps: vec![app("acme", None, false)],
        problems: Vec::new(),
    };
    listing.problems = vec![ScanProblem::new(
        "scoop",
        r"C:\Users\tester\scoop\apps\acme\current\manifest.json",
        "manifest could not be read",
    )];
    let result = scan_scoop(&FakeScoopSource::with(listing));
    assert_eq!(result.apps.len(), 2, "Scoop and acme still list");
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "scoop");
}

#[test]
fn without_a_user_root_the_uninstall_command_is_unknown_not_guessed() {
    let listing = ScoopListing {
        installed: true,
        user_root: None,
        global_root: Some(r"C:\ProgramData\scoop".to_owned()),
        apps: vec![app("acme", None, true)],
        problems: Vec::new(),
    };
    let result = scan_scoop(&FakeScoopSource::with(listing));
    assert_eq!(result.apps.len(), 1, "no Scoop entry without a user root");
    assert!(!result.apps[0].uninstall_command.is_known());
}
