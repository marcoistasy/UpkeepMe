//! Tests for the Chocolatey scan in
//! [`crate::scan_chocolatey`]: fields from a `.nuspec`,
//! the Chocolatey entry, the not-installed case and a
//! damaged nuspec problem.

use crate::{ChocolateyApp, ChocolateyListing, ChocolateySource, scan_chocolatey};
use upkeepme_core::app::{AppSource, KnownOrUnknown, UninstallerType};

struct FakeChocolateySource {
    listing: ChocolateyListing,
}

impl ChocolateySource for FakeChocolateySource {
    fn listing(&self) -> ChocolateyListing {
        self.listing.clone()
    }
}

fn package(id: &str) -> ChocolateyApp {
    ChocolateyApp {
        id: id.to_owned(),
        title: Some(format!("{id} App")),
        version: Some("1.2.3".to_owned()),
        authors: Some("Acme".to_owned()),
        summary: None,
        description: None,
        project_url: Some(format!("https://example.invalid/{id}")),
        install_dir: None,
        is_itself: false,
    }
}

fn installed(apps: Vec<ChocolateyApp>) -> ChocolateyListing {
    ChocolateyListing {
        installed: true,
        executable: Some(r"C:\ProgramData\chocolatey\bin\choco.exe".to_owned()),
        apps,
        problems: Vec::new(),
    }
}

#[test]
fn packages_are_listed_with_chocolatey_fields() {
    let mut itself = package("chocolatey");
    itself.title = Some("Chocolatey".to_owned());
    itself.install_dir = Some(r"C:\ProgramData\chocolatey".to_owned());
    itself.is_itself = true;
    let result = scan_chocolatey(&FakeChocolateySource {
        listing: installed(vec![itself, package("acme")]),
    });
    assert!(result.problems.is_empty());
    assert_eq!(result.apps.len(), 2);

    let app = &result.apps[1];
    assert_eq!(app.id, "Choco acme");
    assert_eq!(app.rating_id.as_deref(), Some("Choco acme"));
    assert_eq!(app.source, AppSource::Chocolatey);
    assert_eq!(app.uninstaller_type, UninstallerType::Chocolatey);
    assert_eq!(app.name, KnownOrUnknown::known("acme App".to_owned()));
    assert_eq!(app.version, KnownOrUnknown::known("1.2.3".to_owned()));
    assert_eq!(app.publisher, KnownOrUnknown::known("Acme".to_owned()));
    assert_eq!(
        app.uninstall_command,
        KnownOrUnknown::known(
            r#""C:\ProgramData\chocolatey\bin\choco.exe" uninstall acme -y -r"#.to_owned()
        )
    );
    assert_eq!(
        app.install_folder,
        KnownOrUnknown::unknown("value is missing or blank")
    );

    let client = &result.apps[0];
    assert_eq!(
        client.install_folder,
        KnownOrUnknown::known(r"C:\ProgramData\chocolatey".to_owned())
    );
}

#[test]
fn a_package_without_a_title_uses_its_id_as_the_name() {
    let mut app = package("acme");
    app.title = None;
    let result = scan_chocolatey(&FakeChocolateySource {
        listing: installed(vec![app]),
    });
    assert_eq!(
        result.apps[0].name,
        KnownOrUnknown::known("acme".to_owned())
    );
}

#[test]
fn chocolatey_not_installed_gives_an_empty_result_with_no_problem() {
    let result = scan_chocolatey(&FakeChocolateySource {
        listing: ChocolateyListing::default(),
    });
    assert!(result.apps.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_damaged_nuspec_problem_does_not_lose_the_other_packages() {
    let mut listing = installed(vec![package("acme")]);
    listing.problems = vec![crate::ScanProblem::new(
        "chocolatey",
        r"C:\ProgramData\chocolatey\lib\broken\broken.nuspec",
        "nuspec could not be read",
    )];
    let result = scan_chocolatey(&FakeChocolateySource { listing });
    assert_eq!(result.apps.len(), 1);
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "chocolatey");
}
