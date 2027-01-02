//! Tests for step 5m: `check_leftover_folder`, the
//! ownership gate for leftover folders outside Program
//! Files, and its Program Files branch through
//! `check_program_folder`.
//!
//! Every test works inside a fresh temporary folder the test
//! created, with fake system locations inside it and a fake
//! registered-app inventory. Nothing here reads or changes
//! the real Program Files, and no test writes to the real
//! registry.

use crate::exclusions::ExclusionState;
use crate::leftover_folder::{LeftoverFolderRefusal, check_leftover_folder_for_test};
use crate::program_folder::{InventorySource, RegisteredApp, UninstallEntryState};
use crate::test_support::TempTree;
use crate::{RefusalReason, SystemLocations};
use platform::{PlatformError, RegistryHive, RegistryView, UninstallKey};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

struct Fixture {
    tree: TempTree,
    ctx: crate::removal::RemovalContext,
}

impl Fixture {
    fn make() -> Self {
        let tree = TempTree::new();
        let pf = tree.path(r"Program Files");
        std::fs::create_dir_all(&pf).expect("create fake Program Files");
        let locations = SystemLocations {
            system_root: tree.path("SysRoot"),
            windir: tree.path("WinDir"),
            program_files: pf.clone(),
            program_files_x86: tree.path(r"Program Files (x86)"),
            program_data: tree.path("ProgramData"),
            user_profile: tree.path("Users\\tester"),
            local_appdata: tree.path(r"Users\tester\AppData\Local"),
            appdata: tree.path(r"Users\tester\AppData\Roaming"),
        };
        let ctx = crate::removal::RemovalContext::for_test(
            locations,
            ExclusionState::from_patterns(Vec::new()),
        )
        .expect("build test removal context");
        Self { tree, ctx }
    }

    fn dir(&self, rel: &str) -> String {
        self.tree.dir(rel)
    }

    fn file(&self, rel: &str, contents: &str) -> String {
        self.tree.file(rel, contents)
    }

    fn path(&self, rel: &str) -> String {
        self.tree.path(rel)
    }
}

fn leftover_key() -> UninstallKey {
    UninstallKey {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: "{2F-TEST-KEY}".to_owned(),
    }
}

enum FakeState {
    NotFound,
    Present {
        display_name: Option<String>,
        uninstall_string: Option<String>,
        quiet_uninstall_string: Option<String>,
    },
}

struct FakeInventory {
    apps: Mutex<Vec<RegisteredApp>>,
    apps_error: Mutex<Option<PlatformError>>,
    states: Mutex<HashMap<String, FakeState>>,
}

impl FakeInventory {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            apps: Mutex::new(Vec::new()),
            apps_error: Mutex::new(None),
            states: Mutex::new(HashMap::new()),
        })
    }

    fn with_apps(apps: Vec<RegisteredApp>) -> Arc<Self> {
        let inv = Self::new();
        *inv.apps.lock().expect("lock apps") = apps;
        inv
    }

    fn fail_apps(&self, target: &str) {
        *self.apps_error.lock().expect("lock apps_error") = Some(PlatformError::with_code(
            "read uninstall entries",
            target,
            5,
        ));
    }

    fn set_state(&self, key: &UninstallKey, state: FakeState) {
        self.states
            .lock()
            .expect("lock states")
            .insert(key.to_string(), state);
    }
}

impl InventorySource for FakeInventory {
    fn read_inventory(&self) -> Result<Vec<RegisteredApp>, PlatformError> {
        if let Some(err) = self.apps_error.lock().expect("lock apps_error").clone() {
            return Err(err);
        }
        Ok(self.apps.lock().expect("lock apps").clone())
    }

    fn uninstall_entry_state(
        &self,
        key: &UninstallKey,
    ) -> Result<UninstallEntryState, PlatformError> {
        match self
            .states
            .lock()
            .expect("lock states")
            .get(&key.to_string())
        {
            None | Some(FakeState::NotFound) => Ok(UninstallEntryState::NotFound),
            Some(FakeState::Present {
                display_name,
                uninstall_string,
                quiet_uninstall_string,
            }) => Ok(UninstallEntryState::Present {
                display_name: display_name.clone(),
                uninstall_string: uninstall_string.clone(),
                quiet_uninstall_string: quiet_uninstall_string.clone(),
            }),
        }
    }
}

fn app(id: &str, install: Option<&str>) -> RegisteredApp {
    RegisteredApp {
        id: id.to_owned(),
        install_location: install.map(str::to_owned),
        display_icon: None,
        uninstall_string: None,
        quiet_uninstall_string: None,
    }
}

fn check(
    fx: &Fixture,
    path: &str,
    key: Option<&UninstallKey>,
    source: &Arc<FakeInventory>,
) -> Result<(), LeftoverFolderRefusal> {
    let source: Arc<dyn InventorySource> = source.clone();
    check_leftover_folder_for_test(&fx.ctx, path, key, source)
}

#[test]
fn a_plain_folder_elsewhere_is_allowed() {
    let fx = Fixture::make();
    fx.file(r"Apps\Acme\App\app.exe", "app");
    check(&fx, &fx.path(r"Apps\Acme\App"), None, &FakeInventory::new())
        .expect("plain leftover folder must be allowed");
}

#[test]
fn two_apps_from_one_publisher_refuse_the_shared_publisher_folder() {
    let fx = Fixture::make();
    let other = fx.dir(r"Apps\Acme\OtherApp");
    let inv = FakeInventory::with_apps(vec![app("AcmeOther", Some(&other))]);
    assert_eq!(
        check(&fx, &fx.path(r"Apps\Acme"), None, &inv),
        Err(LeftoverFolderRefusal::OwnedByAnother {
            entry: "AcmeOther".to_owned(),
            path: other,
        })
    );
}

#[test]
fn a_folder_below_another_app_is_refused() {
    let fx = Fixture::make();
    let vendor = fx.dir(r"Apps\Vendor");
    fx.file(r"Apps\Vendor\Removed\App\app.exe", "app");
    let inv = FakeInventory::with_apps(vec![app("Vendor", Some(&vendor))]);
    assert_eq!(
        check(&fx, &fx.path(r"Apps\Vendor\Removed\App"), None, &inv),
        Err(LeftoverFolderRefusal::OwnedByAnother {
            entry: "Vendor".to_owned(),
            path: vendor,
        })
    );
}

#[test]
fn a_shared_folder_at_the_same_place_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Apps\Shared");
    let inv = FakeInventory::with_apps(vec![app("OtherApp", Some(&folder))]);
    assert!(matches!(
        check(&fx, &folder, None, &inv),
        Err(LeftoverFolderRefusal::OwnedByAnother { .. })
    ));
}

#[test]
fn a_prefix_sibling_is_not_another_app() {
    let fx = Fixture::make();
    fx.file(r"Apps\AcmeApp\app.exe", "app");
    let other = fx.dir(r"Apps\AcmeApp2");
    let inv = FakeInventory::with_apps(vec![app("AcmeApp2", Some(&other))]);
    check(&fx, &fx.path(r"Apps\AcmeApp"), None, &inv)
        .expect("a whole-segment comparison must not match a prefix sibling");
}

#[test]
fn an_app_whose_icon_points_inside_the_folder_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Apps\Acme\App");
    let icon = format!(r"{folder}\app.ico,0");
    let inv = FakeInventory::with_apps(vec![RegisteredApp {
        id: "AcmeOther".to_owned(),
        install_location: None,
        display_icon: Some(icon),
        uninstall_string: None,
        quiet_uninstall_string: None,
    }]);
    // The `,0` resource index is stripped, as in
    // `program_folder.rs`: the refusal names the file.
    assert_eq!(
        check(&fx, &folder, None, &inv),
        Err(LeftoverFolderRefusal::IconPointsInside {
            entry: "AcmeOther".to_owned(),
            path: format!(r"{folder}\app.ico"),
        })
    );
}

#[test]
fn an_uninstall_command_pointing_inside_the_folder_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Apps\Acme\App");
    let command = format!(r#""{folder}\unins000.exe" /S"#);
    let inv = FakeInventory::with_apps(vec![RegisteredApp {
        id: "AcmeOther".to_owned(),
        install_location: None,
        display_icon: None,
        uninstall_string: Some(command),
        quiet_uninstall_string: None,
    }]);
    assert!(matches!(
        check(&fx, &folder, None, &inv),
        Err(LeftoverFolderRefusal::CommandPointsInside { .. })
    ));
}

#[test]
fn a_steam_library_root_is_refused() {
    let fx = Fixture::make();
    let steam = fx.dir(r"Steam");
    fx.dir(r"Steam\steamapps");
    assert_eq!(
        check(&fx, &steam, None, &FakeInventory::new()),
        Err(LeftoverFolderRefusal::SteamLibrary { path: steam })
    );
}

#[test]
fn a_steamapps_folder_is_refused() {
    let fx = Fixture::make();
    let steamapps = fx.dir(r"Steam\steamapps");
    assert_eq!(
        check(&fx, &steamapps, None, &FakeInventory::new()),
        Err(LeftoverFolderRefusal::SteamLibrary { path: steamapps })
    );
}

#[test]
fn an_app_installed_directly_into_program_files_uses_the_program_folder_check() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Program Files\Acme");
    let key = leftover_key();
    let inv = FakeInventory::new();
    inv.set_state(&key, FakeState::NotFound);
    check(&fx, &folder, Some(&key), &inv)
        .expect("a single-segment Program Files leftover with its entry gone must be allowed");

    let inv = FakeInventory::new();
    inv.set_state(
        &key,
        FakeState::Present {
            display_name: Some("Acme".to_owned()),
            uninstall_string: Some(r"C:\Acme\unins.exe".to_owned()),
            quiet_uninstall_string: None,
        },
    );
    assert_eq!(
        check(&fx, &folder, Some(&key), &inv),
        Err(LeftoverFolderRefusal::UninstallEntryStillPresent {
            key: key.to_string()
        })
    );

    assert_eq!(
        check(&fx, &folder, None, &FakeInventory::new()),
        Err(LeftoverFolderRefusal::MissingUninstallKey {
            path: folder.clone()
        })
    );
}

#[test]
fn a_program_files_leftover_owned_by_another_app_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Program Files\Acme");
    let key = leftover_key();
    let inv = FakeInventory::with_apps(vec![app("AcmeOther", Some(&folder))]);
    assert!(matches!(
        check(&fx, &folder, Some(&key), &inv),
        Err(LeftoverFolderRefusal::OwnedByAnother { .. })
    ));
}

#[test]
fn an_unreadable_app_list_refuses() {
    let fx = Fixture::make();
    fx.file(r"Apps\Acme\App\app.exe", "app");
    let inv = FakeInventory::new();
    inv.fail_apps(r"HKLM uninstall");
    assert_eq!(
        check(&fx, &fx.path(r"Apps\Acme\App"), None, &inv),
        Err(LeftoverFolderRefusal::InventoryUnreadable {
            entry: "HKLM uninstall".to_owned()
        })
    );
}

#[test]
fn an_uninstall_entry_still_present_refuses_elsewhere() {
    let fx = Fixture::make();
    fx.file(r"Apps\Acme\App\app.exe", "app");
    let key = leftover_key();
    let inv = FakeInventory::new();
    inv.set_state(
        &key,
        FakeState::Present {
            display_name: Some("Acme".to_owned()),
            uninstall_string: Some(r"C:\Acme\unins.exe".to_owned()),
            quiet_uninstall_string: None,
        },
    );
    assert_eq!(
        check(&fx, &fx.path(r"Apps\Acme\App"), Some(&key), &inv),
        Err(LeftoverFolderRefusal::UninstallEntryStillPresent {
            key: key.to_string()
        })
    );
}

#[test]
fn a_protected_path_refuses_through_check_path() {
    let fx = Fixture::make();
    let folder = fx.dir(r"WinDir\Acme");
    assert_eq!(
        check(&fx, &folder, None, &FakeInventory::new()),
        Err(LeftoverFolderRefusal::Path(RefusalReason::ProtectedTree))
    );
}

#[test]
fn a_junction_into_documents_is_refused_and_its_target_survives() {
    // A junction at the leftover's place, pointing into a
    // Documents folder: the gate refuses the link itself
    // and never treats the target as the leftover.
    let fx = Fixture::make();
    let documents = fx.dir(r"Users\tester\Documents");
    fx.file(r"Users\tester\Documents\keep.txt", "keep");
    let link = fx.path(r"Apps\Acme");
    if !crate::test_support::make_junction(&link, &documents) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let result = check(&fx, &link, None, &FakeInventory::new());
    crate::test_support::remove_junction(&link);
    assert_eq!(
        result,
        Err(LeftoverFolderRefusal::IsLink { path: link }),
        "a junction into Documents must be refused as a link"
    );
    assert_eq!(
        std::fs::read_to_string(fx.path(r"Users\tester\Documents\keep.txt"))
            .expect("Documents target survives"),
        "keep"
    );
}

#[test]
fn a_missing_folder_refuses() {
    let fx = Fixture::make();
    let path = fx.path(r"Apps\Acme\Missing");
    assert_eq!(
        check(&fx, &path, None, &FakeInventory::new()),
        Err(LeftoverFolderRefusal::NotADirectory { path })
    );
}
