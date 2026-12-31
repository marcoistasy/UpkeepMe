//! The real Steam source: `platform`'s registry and
//! `libraryfolders.vdf` / `appmanifest` reading behind
//! the [`SteamSource`] trait. A failed registry read is
//! a problem for the whole scan; a library or manifest
//! that cannot be read is a problem in the listing, and
//! the games that did read are still returned.

use crate::{ScanProblem, SteamGame, SteamListing, SteamSource};

/// Steam games, read through `platform`.
pub struct PlatformSteamSource;

impl SteamSource for PlatformSteamSource {
    fn listing(&self) -> Result<SteamListing, ScanProblem> {
        let enumeration = platform::enumerate_steam().map_err(|err| {
            ScanProblem::new(
                "steam",
                "Steam",
                format!("{}: {}", err.operation, err.target),
            )
        })?;
        Ok(SteamListing {
            root: enumeration.steam_root,
            games: enumeration
                .games
                .into_iter()
                .map(|game| SteamGame {
                    app_id: game.app_id,
                    name: game.name,
                    size_on_disk: game.size_on_disk,
                    install_dir: game.install_dir,
                })
                .collect(),
            problems: enumeration
                .problems
                .into_iter()
                .map(|err| {
                    ScanProblem::new(
                        "steam",
                        err.target.clone(),
                        format!("{}: {}", err.operation, err.target),
                    )
                })
                .collect(),
        })
    }
}
