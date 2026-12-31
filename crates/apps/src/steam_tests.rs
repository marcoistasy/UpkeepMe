//! Tests for the Steam scan in [`crate::scan_steam`]: games
//! and the Steam client, problems from a disconnected
//! library, the not-installed case, and merging a Steam
//! game with its registry entry.

use crate::fakes::FakeRegistrySource;
use crate::{
    RegistryEntry, ScanProblem, SteamGame, SteamListing, SteamSource, scan_registry, scan_steam,
};
use upkeepme_core::app::{
    AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource,
    UninstallerType,
};
use upkeepme_core::merge::{merge_into_base, merge_registry_entries};

struct FakeSteamSource {
    listing: Result<SteamListing, ScanProblem>,
}

impl FakeSteamSource {
    fn games(listing: SteamListing) -> Self {
        Self {
            listing: Ok(listing),
        }
    }

    fn failing(reason: &str) -> Self {
        Self {
            listing: Err(ScanProblem::new("steam", "Steam", reason)),
        }
    }
}

impl SteamSource for FakeSteamSource {
    fn listing(&self) -> Result<SteamListing, ScanProblem> {
        self.listing.clone()
    }
}

fn game(app_id: u32, name: &str, size: Option<u64>, install_dir: Option<&str>) -> SteamGame {
    SteamGame {
        app_id,
        name: Some(name.to_owned()),
        size_on_disk: size,
        install_dir: install_dir.map(str::to_owned),
    }
}

fn listing_with(games: Vec<SteamGame>) -> SteamListing {
    SteamListing {
        root: Some(r"C:\Steam".to_owned()),
        games,
        problems: Vec::new(),
    }
}

#[test]
fn steam_games_and_the_client_are_listed_with_steam_fields() {
    let result = scan_steam(&FakeSteamSource::games(listing_with(vec![game(
        10,
        "Counter-Strike",
        Some(123_456_789),
        Some(r"C:\Steam\steamapps\common\Counter-Strike"),
    )])));
    assert!(result.problems.is_empty());
    assert_eq!(result.apps.len(), 2, "one game plus the Steam client");

    let game_app = &result.apps[0];
    assert_eq!(game_app.id, "Steam App 10");
    assert_eq!(game_app.rating_id.as_deref(), Some("Steam App 10"));
    assert_eq!(game_app.source, AppSource::Steam);
    assert_eq!(game_app.uninstaller_type, UninstallerType::Steam);
    assert_eq!(
        game_app.name,
        KnownOrUnknown::known("Counter-Strike".to_owned())
    );
    assert_eq!(
        game_app.install_folder,
        KnownOrUnknown::known(r"C:\Steam\steamapps\common\Counter-Strike".to_owned())
    );
    assert_eq!(
        game_app.uninstall_command,
        KnownOrUnknown::known(r#""C:\Steam\Steam.exe" steam://uninstall/10"#.to_owned())
    );
    let size = game_app.size.as_known().expect("SizeOnDisk is known");
    assert_eq!(size.bytes, 123_456_789);
    assert_eq!(size.source, SizeSource::Estimated);
    assert!(!game_app.not_registered);

    let client = &result.apps[1];
    assert_eq!(client.id, "Steam");
    assert_eq!(client.rating_id.as_deref(), Some("Steam"));
    assert_eq!(client.name, KnownOrUnknown::known("Steam".to_owned()));
    assert_eq!(
        client.publisher,
        KnownOrUnknown::known("Valve Corporation".to_owned())
    );
    assert_eq!(client.uninstaller_type, UninstallerType::Nsis);
    assert_eq!(
        client.install_folder,
        KnownOrUnknown::known(r"C:\Steam".to_owned())
    );
    assert_eq!(
        client.uninstall_command,
        KnownOrUnknown::known(r"C:\Steam\uninstall.exe".to_owned())
    );
    assert_eq!(
        client.icon_source,
        KnownOrUnknown::known(r"C:\Steam\Steam.exe".to_owned())
    );
    assert_eq!(
        client.web_link,
        KnownOrUnknown::known("http://steampowered.com/".to_owned())
    );
    // The client folder contains the games, so its size is
    // BCU's fixed estimate, never a measurement.
    let client_size = client.size.as_known().expect("client size is estimated");
    assert_eq!(client_size.bytes, 700 * 1024 * 1024);
    assert_eq!(client_size.source, SizeSource::Estimated);
}

#[test]
fn a_missing_library_is_a_problem_and_the_other_games_and_client_still_list() {
    let mut listing = listing_with(vec![game(10, "Counter-Strike", None, None)]);
    listing.problems = vec![ScanProblem::new(
        "steam",
        r"Z:\Not Connected\steamapps",
        "library folder could not be read",
    )];
    let result = scan_steam(&FakeSteamSource::games(listing));
    assert_eq!(result.apps.len(), 2);
    assert_eq!(result.problems.len(), 1);
    assert_eq!(result.problems[0].source, "steam");
    assert!(result.problems[0].target.contains("Z:\\Not Connected"));
}

#[test]
fn steam_not_installed_gives_an_empty_result_with_no_problem() {
    let result = scan_steam(&FakeSteamSource::games(SteamListing {
        root: None,
        games: Vec::new(),
        problems: Vec::new(),
    }));
    assert!(result.apps.is_empty());
    assert!(result.problems.is_empty());
}

#[test]
fn a_failed_steam_read_is_one_problem_not_an_empty_success() {
    let result = scan_steam(&FakeSteamSource::failing(
        "the Steam registry key could not be read",
    ));
    assert!(result.apps.is_empty());
    assert_eq!(result.problems.len(), 1);
    assert!(result.problems[0].reason.contains("could not be read"));
}

fn registry_entry_for_steam_game() -> RegistryEntry {
    RegistryEntry {
        key: RegistryKeyRef {
            hive: RegistryHive::LocalMachine,
            view: RegistryView::View64,
            subkey: "Steam App 10".to_owned(),
        },
        display_name: Some("Counter-Strike".to_owned()),
        publisher: Some("Valve Corporation".to_owned()),
        display_version: None,
        estimated_size: None,
        install_date: None,
        install_location: Some(r"C:\Steam\steamapps\common\Counter-Strike".to_owned()),
        display_icon: None,
        uninstall_string: Some(r#""C:\Steam\Steam.exe" steam://uninstall/10"#.to_owned()),
        quiet_uninstall_string: None,
        modify_path: None,
        about_url: None,
        system_component: Some(false),
        is_update: Some(false),
        protected: Some(false),
        uninstaller_type: UninstallerType::Steam,
        field_problems: Vec::new(),
    }
}

#[test]
fn a_steam_game_that_is_also_in_the_registry_becomes_one_app() {
    let registry = scan_registry(&FakeRegistrySource::with_entries(vec![
        registry_entry_for_steam_game(),
    ]));
    assert_eq!(registry.apps.len(), 1);
    let steam = scan_steam(&FakeSteamSource::games(listing_with(vec![game(
        10,
        "Counter-Strike",
        Some(123_456_789),
        Some(r"C:\Steam\steamapps\common\Counter-Strike"),
    )])));
    let merged = merge_into_base(merge_registry_entries(registry.apps), steam.apps);
    let game_apps: Vec<_> = merged
        .iter()
        .filter(|app| {
            app.name
                .as_known()
                .is_some_and(|name| name == "Counter-Strike")
        })
        .collect();
    assert_eq!(
        game_apps.len(),
        1,
        "one app, not a registry and a Steam copy"
    );
    assert!(
        !game_apps[0].registry_keys.is_empty(),
        "the merged app keeps its registry key"
    );
    // The Steam size fills the registry entry, which had none.
    assert!(game_apps[0].size.is_known());
    // The Steam client is a separate app.
    assert!(merged.iter().any(|app| app.id == "Steam"));
}
