//! The real Scoop source: `platform`'s file reading
//! behind the [`ScoopSource`] trait. Scoop is a
//! file-based source with no whole-scan failure: a
//! missing shim means not installed, and a damaged
//! manifest is a problem in the listing.

use crate::{ScanProblem, ScoopApp, ScoopListing, ScoopSource};

/// Scoop apps, read through `platform`.
pub struct PlatformScoopSource;

impl ScoopSource for PlatformScoopSource {
    fn listing(&self) -> ScoopListing {
        let enumeration = platform::enumerate_scoop();
        ScoopListing {
            installed: enumeration.installed,
            user_root: enumeration.user_root,
            global_root: enumeration.global_root,
            apps: enumeration
                .apps
                .into_iter()
                .map(|app| ScoopApp {
                    name: app.name,
                    version: app.version,
                    global: app.global,
                    homepage: app.homepage,
                    install_dir: app.install_dir,
                })
                .collect(),
            problems: enumeration
                .problems
                .into_iter()
                .map(|err| {
                    ScanProblem::new(
                        "scoop",
                        err.target.clone(),
                        format!("{}: {}", err.operation, err.target),
                    )
                })
                .collect(),
        }
    }
}
