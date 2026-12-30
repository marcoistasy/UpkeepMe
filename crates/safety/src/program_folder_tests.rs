//! Tests for step 2f: the program-folder permission
//! (PLAN section 7, rule 3, first exception).
//!
//! Every test works inside a fresh temporary folder the test
//! created: a fake `Program Files` and a fake `Program Files (x86)`
//! live inside it, and a fake registered-app list answers the
//! ownership questions. Nothing here reads or changes the real
//! Program Files, and no test writes to the real registry. The
//! one exception is [`real_app_list_can_be_read_without_changing_anything`],
//! which only reads the real inventory through the platform
//! wrappers.

use crate::exclusions::ExclusionState;
use crate::program_folder::{
    InventorySource, ProgramFolderClaim, ProgramFolderRefusal, RegisteredApp, UninstallEntryState,
    check_program_folder_for_test,
};
use crate::program_folder_content::ContentRefusal;
use crate::program_folder_recycle::{ProgramFolderError, recycle_program_folder};
use crate::removal::{OwnerCheck, OwnerGuard, RemovalError, RemovalKind, RemovalOutcome};
use crate::test_support::TempTree;
use crate::{RefusalReason, SystemLocations};
use platform::{PlatformError, RegistryHive, RegistryView, UninstallKey};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

struct Fixture {
    tree: TempTree,
    ctx: crate::removal::RemovalContext,
    pf: String,
    pf86: String,
}

impl Fixture {
    fn make() -> Self {
        Self::with_setup(|_| Vec::new())
    }

    fn with_setup<F>(setup: F) -> Self
    where
        F: FnOnce(&TempTree) -> Vec<String>,
    {
        let tree = TempTree::new();
        let pf = tree.path(r"Program Files");
        let pf86 = tree.path(r"Program Files (x86)");
        std::fs::create_dir_all(&pf).expect("create fake Program Files");
        std::fs::create_dir_all(&pf86).expect("create fake Program Files (x86)");
        // Setup runs before the context is built, so a test can
        // create the files it wants excluded and hand their paths
        // to the exclusion state.
        let patterns = setup(&tree);
        let locations = SystemLocations {
            system_root: tree.path("SysRoot"),
            windir: tree.path("WinDir"),
            program_files: pf.clone(),
            program_files_x86: pf86.clone(),
            program_data: tree.path("ProgramData"),
            user_profile: r"C:\Users\tester".to_owned(),
            local_appdata: r"C:\Users\tester\AppData\Local".to_owned(),
            appdata: r"C:\Users\tester\AppData\Roaming".to_owned(),
        };
        let ctx = crate::removal::RemovalContext::for_test(
            locations,
            ExclusionState::from_patterns(patterns),
        )
        .expect("build test removal context");
        Self {
            tree,
            ctx,
            pf,
            pf86,
        }
    }

    fn dir(&self, rel: &str) -> String {
        self.tree.dir(&format!(r"Program Files\{rel}"))
    }

    fn file(&self, rel: &str, contents: &str) -> String {
        self.tree.file(&format!(r"Program Files\{rel}"), contents)
    }

    fn exists(&self, rel: &str) -> bool {
        self.tree.exists(&format!(r"Program Files\{rel}"))
    }
}

fn leftover_key() -> UninstallKey {
    UninstallKey {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: "{2F-TEST-KEY}".to_owned(),
    }
}

fn present(display_name: Option<&str>, uninstall: Option<&str>, quiet: Option<&str>) -> FakeState {
    FakeState::Present {
        display_name: display_name.map(str::to_owned),
        uninstall_string: uninstall.map(str::to_owned),
        quiet_uninstall_string: quiet.map(str::to_owned),
    }
}

enum FakeState {
    NotFound,
    Present {
        display_name: Option<String>,
        uninstall_string: Option<String>,
        quiet_uninstall_string: Option<String>,
    },
    Error,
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

    fn set_state(&self, key: &UninstallKey, state: FakeState) {
        self.states
            .lock()
            .expect("lock states")
            .insert(key.to_string(), state);
    }

    fn add_app(&self, app: RegisteredApp) {
        self.apps.lock().expect("lock apps").push(app);
    }

    fn fail_apps(&self, target: &str) {
        *self.apps_error.lock().expect("lock apps_error") = Some(PlatformError::with_code(
            "read uninstall entries",
            target,
            5,
        ));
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
            Some(FakeState::Error) => Err(PlatformError::with_code(
                "read uninstall entry",
                key.to_string(),
                5,
            )),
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

fn app_with(
    id: &str,
    install: Option<&str>,
    icon: Option<&str>,
    uninstall: Option<&str>,
    quiet: Option<&str>,
) -> RegisteredApp {
    RegisteredApp {
        id: id.to_owned(),
        install_location: install.map(str::to_owned),
        display_icon: icon.map(str::to_owned),
        uninstall_string: uninstall.map(str::to_owned),
        quiet_uninstall_string: quiet.map(str::to_owned),
    }
}

fn check(
    fx: &Fixture,
    path: &str,
    claim: ProgramFolderClaim,
    source: &Arc<FakeInventory>,
) -> Result<crate::program_folder::ProgramFolderPermission, ProgramFolderRefusal> {
    let source: Arc<dyn InventorySource> = source.clone();
    check_program_folder_for_test(&fx.ctx, path, claim, source)
}

fn recycle(
    fx: &Fixture,
    permission: crate::program_folder::ProgramFolderPermission,
) -> Result<RemovalOutcome, ProgramFolderError> {
    recycle_program_folder(&fx.ctx, permission, OwnerGuard::NoOwner, &|| false)
}

struct RunningOwner;

impl OwnerCheck for RunningOwner {
    fn owner_running(&self) -> Option<bool> {
        Some(true)
    }
}

#[test]
fn a_normal_leftover_is_allowed_when_its_entry_is_gone() {
    let fx = Fixture::make();
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    inv.set_state(&leftover_key(), FakeState::NotFound);
    let permission = check(
        &fx,
        &folder_dir(&fx, r"Vendor\App"),
        ProgramFolderClaim::Leftover {
            registry_key: leftover_key(),
        },
        &inv,
    )
    .expect("normal leftover must be allowed");
    assert!(
        permission
            .path()
            .eq_ignore_ascii_case(&folder_dir(&fx, r"Vendor\App"))
    );
}

fn folder_dir(fx: &Fixture, rel: &str) -> String {
    fx.tree.path(&format!(r"Program Files\{rel}"))
}

#[test]
fn a_normal_orphan_is_allowed() {
    let fx = Fixture::make();
    fx.file(r"Vendor\App\app.exe", "app");
    let permission = check(
        &fx,
        &folder_dir(&fx, r"Vendor\App"),
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("normal orphan must be allowed");
    assert!(
        permission
            .path()
            .eq_ignore_ascii_case(&folder_dir(&fx, r"Vendor\App"))
    );
}

#[test]
fn a_folder_in_program_files_x86_is_allowed() {
    let fx = Fixture::make();
    fx.tree
        .file(r"Program Files (x86)\Vendor\App\app.exe", "app");
    check(
        &fx,
        &fx.tree.path(r"Program Files (x86)\Vendor\App"),
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("Program Files (x86) orphan must be allowed");
}

#[test]
fn the_program_files_root_is_refused() {
    let fx = Fixture::make();
    assert_eq!(
        check(
            &fx,
            &fx.pf,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::NotInsideProgramFiles {
            path: fx.pf.clone()
        })
    );
    assert_eq!(
        check(
            &fx,
            &fx.pf86,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::NotInsideProgramFiles {
            path: fx.pf86.clone()
        })
    );
}

#[test]
fn a_folder_outside_program_files_is_refused() {
    let fx = Fixture::make();
    fx.tree.dir("Elsewhere\\App");
    let path = fx.tree.path(r"Elsewhere\App");
    assert_eq!(
        check(
            &fx,
            &path,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::NotInsideProgramFiles { path })
    );
}

#[test]
fn a_vendor_folder_holding_another_app_is_refused() {
    let fx = Fixture::make();
    let vendor = fx.dir(r"Vendor");
    fx.file(r"Vendor\Other\app.exe", "app");
    let inv = FakeInventory::with_apps(vec![app(
        "OtherApp",
        Some(&folder_dir(&fx, r"Vendor\Other")),
    )]);
    assert_eq!(
        check(&fx, &vendor, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::OwnedByAnother {
            entry: "OtherApp".to_owned(),
            path: folder_dir(&fx, r"Vendor\Other"),
        })
    );
}

#[test]
fn a_folder_inside_another_app_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let inv = FakeInventory::with_apps(vec![app("Vendor", Some(&folder_dir(&fx, r"Vendor")))]);
    assert_eq!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::OwnedByAnother {
            entry: "Vendor".to_owned(),
            path: folder_dir(&fx, r"Vendor"),
        })
    );
}

#[test]
fn an_orphan_equal_to_a_registered_app_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let inv = FakeInventory::with_apps(vec![app("VendorApp", Some(&folder))]);
    assert!(matches!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::OwnedByAnother { .. })
    ));
}

#[test]
fn common_files_vendor_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Common Files\Vendor");
    assert_eq!(
        check(
            &fx,
            &folder,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::SharedOrSystemFolder {
            path: folder.clone(),
            segment: "Common Files".to_owned(),
        })
    );
}

#[test]
fn anything_below_windowsapps_or_modifiablewindowsapps_is_refused() {
    let fx = Fixture::make();
    let windows_apps = fx.dir(r"WindowsApps\Vendor");
    assert!(matches!(
        check(&fx, &windows_apps, ProgramFolderClaim::Orphan, &FakeInventory::new()),
        Err(ProgramFolderRefusal::SharedOrSystemFolder { segment, .. })
            if segment == "WindowsApps"
    ));
    let modifiable = fx.dir(r"ModifiableWindowsApps\Vendor");
    assert!(matches!(
        check(&fx, &modifiable, ProgramFolderClaim::Orphan, &FakeInventory::new()),
        Err(ProgramFolderRefusal::SharedOrSystemFolder { segment, .. })
            if segment == "ModifiableWindowsApps"
    ));
}

#[test]
fn anything_below_a_windows_owned_folder_on_moles_lists_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Microsoft\Vendor");
    assert!(matches!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &FakeInventory::new()),
        Err(ProgramFolderRefusal::SharedOrSystemFolder { segment, .. }) if segment == "Microsoft"
    ));
}

#[test]
fn a_leftover_entry_with_only_an_uninstall_command_is_still_present() {
    let fx = Fixture::make();
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    inv.set_state(
        &leftover_key(),
        present(Some("Vendor App"), Some("unins.exe"), None),
    );
    assert_eq!(
        check(
            &fx,
            &folder_dir(&fx, r"Vendor\App"),
            ProgramFolderClaim::Leftover {
                registry_key: leftover_key()
            },
            &inv,
        ),
        Err(ProgramFolderRefusal::UninstallEntryStillPresent {
            key: leftover_key().to_string()
        })
    );
}

#[test]
fn a_leftover_entry_with_only_a_quiet_command_is_still_present() {
    let fx = Fixture::make();
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    inv.set_state(
        &leftover_key(),
        present(Some("Vendor App"), None, Some("unins.exe /S")),
    );
    assert!(matches!(
        check(
            &fx,
            &folder_dir(&fx, r"Vendor\App"),
            ProgramFolderClaim::Leftover {
                registry_key: leftover_key()
            },
            &inv,
        ),
        Err(ProgramFolderRefusal::UninstallEntryStillPresent { .. })
    ));
}

#[test]
fn a_leftover_entry_without_a_display_name_counts_as_gone() {
    let fx = Fixture::make();
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    inv.set_state(&leftover_key(), present(None, Some("unins.exe"), None));
    check(
        &fx,
        &folder_dir(&fx, r"Vendor\App"),
        ProgramFolderClaim::Leftover {
            registry_key: leftover_key(),
        },
        &inv,
    )
    .expect("blank DisplayName means the entry is gone");
}

#[test]
fn a_leftover_entry_without_any_uninstall_command_counts_as_gone() {
    let fx = Fixture::make();
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    inv.set_state(&leftover_key(), present(Some("Vendor App"), None, None));
    check(
        &fx,
        &folder_dir(&fx, r"Vendor\App"),
        ProgramFolderClaim::Leftover {
            registry_key: leftover_key(),
        },
        &inv,
    )
    .expect("no uninstall command means the entry is gone");
}

#[test]
fn an_unreadable_uninstall_entry_counts_as_still_there() {
    let fx = Fixture::make();
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    inv.set_state(&leftover_key(), FakeState::Error);
    assert_eq!(
        check(
            &fx,
            &folder_dir(&fx, r"Vendor\App"),
            ProgramFolderClaim::Leftover {
                registry_key: leftover_key()
            },
            &inv,
        ),
        Err(ProgramFolderRefusal::UninstallEntryUnreadable {
            key: leftover_key().to_string()
        })
    );
}

#[test]
fn an_entry_with_only_an_uninstall_command_pointing_inside_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let command = format!(r#""{folder}\uninstall.exe" /S"#);
    let inv = FakeInventory::with_apps(vec![app_with(
        "SilentApp",
        None,
        None,
        Some(&command),
        None,
    )]);
    assert_eq!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::CommandPointsInside {
            entry: "SilentApp".to_owned(),
            path: format!(r"{folder}\uninstall.exe"),
        })
    );
}

#[test]
fn an_entry_with_only_an_icon_pointing_inside_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let icon = format!(r"{folder}\app.ico");
    let inv = FakeInventory::with_apps(vec![app_with("IconApp", None, Some(&icon), None, None)]);
    assert_eq!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::IconPointsInside {
            entry: "IconApp".to_owned(),
            path: icon,
        })
    );
}

#[test]
fn an_unresolvable_install_path_refuses_and_names_the_entry() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let inv = FakeInventory::with_apps(vec![app("BrokenApp", Some("not a path"))]);
    assert_eq!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::InstallPathUnresolvable {
            entry: "BrokenApp".to_owned()
        })
    );
}

#[test]
fn a_failed_registry_read_refuses_and_names_the_entry() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let inv = FakeInventory::new();
    inv.fail_apps(r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall");
    assert_eq!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::InventoryUnreadable {
            entry: r"HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall".to_owned()
        })
    );
}

#[test]
fn a_missing_folder_is_refused() {
    let fx = Fixture::make();
    let path = folder_dir(&fx, r"Vendor\Gone");
    assert_eq!(
        check(
            &fx,
            &path,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::NotADirectory { path })
    );
}

#[test]
fn a_file_instead_of_a_folder_is_refused() {
    let fx = Fixture::make();
    let file = fx.file(r"Vendor\plain.txt", "data");
    assert_eq!(
        check(
            &fx,
            &file,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::NotADirectory { path: file })
    );
}

#[test]
fn a_game_folder_inside_refuses_on_content() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.dir(r"Vendor\App\saves");
    assert_eq!(
        check(
            &fx,
            &folder,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::ContentNotFree {
            path: folder.clone(),
            reason: ContentRefusal::GameFolder {
                name: "saves".to_owned()
            },
        })
    );
}

#[test]
fn a_virtual_disk_inside_refuses_on_content() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\ext4.vhdx", "disk");
    assert!(matches!(
        check(
            &fx,
            &folder,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::ContentNotFree {
            reason: ContentRefusal::MediaFile { .. },
            ..
        })
    ));
}

#[test]
fn a_steam_library_root_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Steam");
    fx.dir(r"Steam\steamapps");
    assert!(matches!(
        check(
            &fx,
            &folder,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::SteamLibrary { .. })
    ));
}

#[test]
fn a_steamapps_folder_is_refused_but_one_game_inside_common_is_allowed() {
    let fx = Fixture::make();
    let steamapps = fx.dir(r"Steam\steamapps");
    assert!(matches!(
        check(
            &fx,
            &steamapps,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::SteamLibrary { .. })
    ));
    let game = fx.dir(r"Steam\steamapps\common\Game");
    fx.file(r"Steam\steamapps\common\Game\game.exe", "game");
    check(
        &fx,
        &game,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("one game inside steamapps\\common is allowed");
}

#[test]
fn the_257_folder_limit_refuses() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    for n in 0..257 {
        fx.dir(&format!(r"Vendor\App\sub{n}"));
    }
    assert!(matches!(
        check(
            &fx,
            &folder,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::ContentNotFree {
            reason: ContentRefusal::LimitExceeded,
            ..
        })
    ));
}

#[test]
fn the_4096_entry_limit_refuses() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    for n in 0..4097 {
        fx.file(&format!(r"Vendor\App\file{n}.txt"), "x");
    }
    assert!(matches!(
        check(
            &fx,
            &folder,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::ContentNotFree {
            reason: ContentRefusal::LimitExceeded,
            ..
        })
    ));
}

#[test]
fn recycle_moves_a_permitted_orphan_to_the_recycle_bin() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\app.exe", "app");
    let permission = check(
        &fx,
        &folder,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("orphan must be permitted");
    let outcome = recycle(&fx, permission).expect("recycle must succeed");
    assert_eq!(outcome.kind, RemovalKind::Recycle);
    assert!(outcome.recycled_to.is_some());
    assert!(outcome.log_written);
    assert!(!Path::new(&folder).exists(), "folder must be gone");
}

#[test]
fn recycle_refuses_when_a_file_inside_is_excluded() {
    let folder_rel = r"Vendor\App";
    let fx = Fixture::with_setup(|tree| {
        let excluded = tree.file(r"Program Files\Vendor\App\keep.txt", "keep");
        vec![excluded]
    });
    let folder = folder_dir(&fx, folder_rel);
    let permission = check(
        &fx,
        &folder,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("check must pass: exclusions apply at recycle, not at check");
    let err = recycle(&fx, permission).expect_err("excluded file must block the recycle");
    assert_eq!(
        err,
        ProgramFolderError::Removal(RemovalError::Refused(RefusalReason::Excluded))
    );
    assert!(fx.exists(folder_rel), "folder must be kept");
}

#[test]
fn recycle_refuses_a_protected_segment_added_after_the_check() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\app.exe", "app");
    let permission = check(
        &fx,
        &folder,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("check must pass");
    fx.file(r"Vendor\App\Microsoft\Crypto\key", "key");
    let err = recycle(&fx, permission).expect_err("protected segment must block the recycle");
    assert_eq!(
        err,
        ProgramFolderError::Removal(RemovalError::Refused(RefusalReason::ProtectedSegment))
    );
    assert!(fx.exists(r"Vendor\App"), "folder must be kept");
}

#[test]
fn recycle_keeps_a_folder_replaced_after_the_check() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\original.txt", "original");
    let permission = check(
        &fx,
        &folder,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("check must pass");
    std::fs::remove_dir_all(&folder).expect("replace the folder");
    fx.file(r"Vendor\App\replacement.txt", "replacement");
    let err = recycle(&fx, permission).expect_err("replaced folder must be kept");
    assert!(matches!(
        err,
        ProgramFolderError::Removal(RemovalError::Changed { .. })
    ));
    assert_eq!(
        std::fs::read_to_string(format!(r"{folder}\replacement.txt")).expect("new folder kept"),
        "replacement"
    );
}

#[test]
fn recycle_keeps_a_folder_when_an_app_is_registered_after_the_check() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    let permission =
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv).expect("check must pass");
    inv.add_app(app("LateApp", Some(&folder)));
    let err = recycle(&fx, permission).expect_err("new owner must block the recycle");
    assert!(matches!(
        err,
        ProgramFolderError::Refused(ProgramFolderRefusal::OwnedByAnother { .. })
    ));
    assert!(fx.exists(r"Vendor\App"), "folder must be kept");
}

#[test]
fn recycle_blocks_when_the_owner_is_running() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\app.exe", "app");
    let permission = check(
        &fx,
        &folder,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("check must pass");
    let err = recycle_program_folder(
        &fx.ctx,
        permission,
        OwnerGuard::Check(&RunningOwner),
        &|| false,
    )
    .expect_err("running owner must block the recycle");
    assert!(matches!(
        err,
        ProgramFolderError::Removal(RemovalError::OwnerRunning { .. })
    ));
    assert!(fx.exists(r"Vendor\App"), "folder must be kept");
}

#[test]
fn real_app_list_can_be_read_without_changing_anything() {
    // Read-only: enumerate the real uninstall entries and Store
    // packages. Nothing is written, and no folder is touched.
    let entries = platform::read_uninstall_entries().expect("read real uninstall entries");
    for entry in &entries {
        assert!(!entry.key.to_string().is_empty());
        assert!(!entry.key.subkey.is_empty());
    }
    let packages = platform::read_store_packages().expect("read real Store packages");
    for package in &packages {
        assert!(!package.package.is_empty());
    }
}

#[test]
fn a_junction_child_refuses_on_content() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let target = fx.tree.dir("target");
    let link = format!(r"{folder}\link");
    if !crate::test_support::make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let result = check(
        &fx,
        &folder,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    );
    crate::test_support::remove_junction(&link);
    assert!(matches!(
        result,
        Err(ProgramFolderRefusal::ContentNotFree {
            reason: ContentRefusal::ReparsePoint { .. },
            ..
        })
    ));
}
