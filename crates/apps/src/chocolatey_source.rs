//! The real Chocolatey source: `platform`'s `.nuspec`
//! reading behind the [`ChocolateySource`] trait. No
//! `choco` process is started; a damaged `.nuspec` is a
//! problem in the listing.

use crate::{ChocolateyApp, ChocolateyListing, ChocolateySource, ScanProblem};

/// Chocolatey packages, read through `platform`.
pub struct PlatformChocolateySource;

impl ChocolateySource for PlatformChocolateySource {
    fn listing(&self) -> ChocolateyListing {
        let enumeration = platform::enumerate_chocolatey();
        ChocolateyListing {
            installed: enumeration.installed,
            executable: enumeration.executable,
            apps: enumeration
                .apps
                .into_iter()
                .map(|app| ChocolateyApp {
                    id: app.id,
                    title: app.title,
                    version: app.version,
                    authors: app.authors,
                    summary: app.summary,
                    description: app.description,
                    project_url: app.project_url,
                    install_dir: app.install_dir,
                    is_itself: app.is_itself,
                })
                .collect(),
            problems: enumeration
                .problems
                .into_iter()
                .map(|err| {
                    ScanProblem::new(
                        "chocolatey",
                        err.target.clone(),
                        format!("{}: {}", err.operation, err.target),
                    )
                })
                .collect(),
        }
    }
}
