//! Every fake source joined into one list: no two
//! apps may share a stable ID. IDs are the merge and
//! identity keys, so a collision in one source would
//! silently merge two different apps.

use crate::fakes::{FakeFeatureSource, FakeRegistrySource, FakeStoreSource};
use crate::{
    ChocolateyApp, ChocolateyListing, ChocolateySource, RegistryEntry, ScoopApp, ScoopListing,
    ScoopSource, SteamGame, SteamListing, SteamSource, StoreManifest, StorePackage,
    WindowsFeature, scan_chocolatey, scan_features, scan_registry, scan_scoop, scan_steam,
    scan_store,
};
use upkeepme_core::app::{RegistryHive, RegistryKeyRef, RegistryView, UninstallerType};

struct FakeSteamSource {
    listing: SteamListing,
}

impl SteamSource for FakeSteamSource {
    fn listing(&self) -> Result<SteamListing, crate::ScanProblem> {
        Ok(self.listing.clone())
    }
}

struct FakeScoopSource {
    listing: ScoopListing,
}

impl ScoopSource for FakeScoopSource {
    fn listing(&self) -> ScoopListing {
        self.listing.clone()
    }
}

struct FakeChocolateySource {
    listing: ChocolateyListing,
}

impl ChocolateySource for FakeChocolateySource {
    fn listing(&self) -> ChocolateyListing {
        self.listing.clone()
    }
}

fn registry_entry(subkey: &str, name: &str) -> RegistryEntry {
    RegistryEntry {
        key: RegistryKeyRef {
            hive: RegistryHive::LocalMachine,
            view: RegistryView::View64,
            subkey: subkey.to_owned(),
        },
        display_name: Some(name.to_owned()),
        publisher: Some("Acme".to_owned()),
        display_version: Some("1.0".to_owned()),
        estimated_size: None,
        install_date: None,
        install_location: Some(format!(r"C:\Apps\{name}")),
        display_icon: None,
        uninstall_string: Some(format!(r"C:\Apps\{name}\un.exe")),
        quiet_uninstall_string: None,
        modify_path: None,
        about_url: None,
        system_component: Some(false),
        is_update: Some(false),
        protected: Some(false),
        uninstaller_type: UninstallerType::Unknown,
        field_problems: Vec::new(),
    }
}

fn store_package(short: &str) -> StorePackage {
    StorePackage {
        package_name: format!("{short}_1.0.0.0_x64__abc"),
        short_name: short.to_owned(),
        display_name: Some(short.to_owned()),
        resolved_display_name: None,
        publisher: Some("Acme".to_owned()),
        display_version: Some("1.0.0.0".to_owned()),
        install_location: Some(format!(r"C:\Program Files\WindowsApps\{short}")),
        icon_source: None,
        uninstall_command: None,
        is_framework: false,
        is_resource_package: false,
        is_bundle: false,
        signature_system: false,
        status_unavailable: false,
        manifest: StoreManifest::Removable,
    }
}

#[test]
fn joining_every_fake_source_gives_no_duplicate_ids() {
    let mut joined: Vec<upkeepme_core::app::App> = Vec::new();

    let registry = scan_registry(&FakeRegistrySource::with_entries(vec![
        registry_entry("{REGISTRY1}", "Registry One"),
        registry_entry("{REGISTRY2}", "Registry Two"),
    ]));
    joined.extend(registry.apps);

    let store = scan_store(
        &FakeStoreSource::with_packages(vec![store_package("Acme.App")]),
        Some(r"C:\Windows"),
    );
    joined.extend(store.apps);

    let steam = scan_steam(&FakeSteamSource {
        listing: SteamListing {
            root: Some(r"C:\Steam".to_owned()),
            games: vec![SteamGame {
                app_id: 10,
                name: Some("Counter-Strike".to_owned()),
                size_on_disk: Some(123),
                install_dir: Some(r"C:\Steam\steamapps\common\Counter-Strike".to_owned()),
            }],
            problems: Vec::new(),
        },
    });
    joined.extend(steam.apps);

    let scoop = scan_scoop(&FakeScoopSource {
        listing: ScoopListing {
            installed: true,
            user_root: Some(r"C:\Users\tester\scoop".to_owned()),
            global_root: None,
            apps: vec![ScoopApp {
                name: "acme".to_owned(),
                version: Some("1.0".to_owned()),
                global: false,
                homepage: None,
                install_dir: Some(r"C:\Users\tester\scoop\apps\acme".to_owned()),
            }],
            problems: Vec::new(),
        },
    });
    joined.extend(scoop.apps);

    let choco = scan_chocolatey(&FakeChocolateySource {
        listing: ChocolateyListing {
            installed: true,
            executable: Some(r"C:\ProgramData\chocolatey\bin\choco.exe".to_owned()),
            apps: vec![ChocolateyApp {
                id: "acme".to_owned(),
                title: Some("Acme".to_owned()),
                version: Some("1.0".to_owned()),
                authors: Some("Acme".to_owned()),
                summary: None,
                description: None,
                project_url: None,
                install_dir: None,
                is_itself: false,
            }],
            problems: Vec::new(),
        },
    });
    joined.extend(choco.apps);

    let features = scan_features(&FakeFeatureSource::with_features(vec![WindowsFeature {
        feature_name: "AcmeFeature".to_owned(),
        display_name: Some("Acme Feature".to_owned()),
        installed: true,
        version: None,
    }]));
    joined.extend(features.apps);

    // Every source contributed at least one app.
    assert_eq!(joined.len(), 9, "registry 2, store 1, steam 2, scoop 2, choco 1, features 1");
    for expected in [
        "Steam",
        "Steam App 10",
        "Scoop",
        "Scoop acme",
        "Choco acme",
        "WindowsFeature_AcmeFeature",
    ] {
        assert!(
            joined.iter().any(|app| app.id == expected),
            "missing expected ID {expected}"
        );
    }
    assert!(
        joined
            .iter()
            .any(|app| app.id.contains("{REGISTRY1}")),
        "registry IDs are full key paths"
    );

    let mut ids: Vec<&str> = joined.iter().map(|app| app.id.as_str()).collect();
    ids.sort_unstable();
    assert!(
        ids.windows(2).all(|pair| pair[0] != pair[1]),
        "two apps share an ID: {ids:?}"
    );
}
