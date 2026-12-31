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
use crate::op_log::{LogAction, read_log};
use crate::program_folder::{
    InventorySource, ProgramFolderClaim, ProgramFolderRefusal, RegisteredApp, UninstallEntryState,
    check_program_folder_for_test,
};
use crate::program_folder_content::ContentRefusal;
use crate::program_folder_recycle::{
    ProgramFolderError, record_error, recycle_program_folder, recycle_program_folder_with_recycle,
};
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
    reads: Mutex<usize>,
    pending_on_read: Mutex<Option<(usize, RegisteredApp)>>,
}

impl FakeInventory {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            apps: Mutex::new(Vec::new()),
            apps_error: Mutex::new(None),
            states: Mutex::new(HashMap::new()),
            reads: Mutex::new(0),
            pending_on_read: Mutex::new(None),
        })
    }

    /// Register `app` on the `nth` inventory read from now,
    /// so a test can register an app *during* a recycle: the
    /// initial check is read 1, the pre-walk recheck is read
    /// 2, and the after-walk recheck is read 3.
    fn register_on_inventory_read(&self, nth: usize, app: RegisteredApp) {
        *self.pending_on_read.lock().expect("lock pending_on_read") = Some((nth, app));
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
        let mut reads = self.reads.lock().expect("lock reads");
        *reads += 1;
        let nth = *reads;
        drop(reads);
        let pending = {
            let mut guard = self.pending_on_read.lock().expect("lock pending_on_read");
            if guard.as_ref().is_some_and(|(target, _)| *target == nth) {
                guard.take()
            } else {
                None
            }
        };
        if let Some((_, app)) = pending {
            self.apps.lock().expect("lock apps").push(app);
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
fn record_error_always_logs_the_permission_path_for_every_error_type() {
    // Every error type must record the permission's own path,
    // never an empty path and never a path embedded in the
    // error itself (an entry's path, a child entry's path).
    let tree = TempTree::new();
    let log_path = tree.path("ops.log");
    let ctx = crate::test_support::context_with_log(&log_path);
    let permission_path = tree.path(r"Program Files\Vendor\App");
    let embedded = r"C:\Embedded\Other";
    let errors: Vec<(ProgramFolderError, LogAction)> = vec![
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::Path(RefusalReason::ProtectedTree)),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::NotInsideProgramFiles {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::SharedOrSystemFolder {
                path: embedded.to_owned(),
                segment: "Microsoft".to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::SteamLibrary {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::NotADirectory {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::IsLink {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::ContentNotFree {
                path: embedded.to_owned(),
                reason: ContentRefusal::GameFolder {
                    name: "saves".to_owned(),
                },
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::UninstallEntryStillPresent {
                key: "K".to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::UninstallEntryUnreadable {
                key: "K".to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::InventoryUnreadable {
                entry: "E".to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::InstallPathUnresolvable {
                entry: "E".to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::OwnedByAnother {
                entry: "E".to_owned(),
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::IconPointsInside {
                entry: "E".to_owned(),
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::CommandPointsInside {
                entry: "E".to_owned(),
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::InventoryChanged {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Refused(ProgramFolderRefusal::IdentityUnavailable {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Removal(RemovalError::Refused(RefusalReason::Excluded)),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Removal(RemovalError::Changed {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Removal(RemovalError::OwnerRunning {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Removal(RemovalError::Cancelled {
                path: embedded.to_owned(),
            }),
            LogAction::Skipped,
        ),
        (
            ProgramFolderError::Removal(RemovalError::Platform(PlatformError::with_code(
                "recycle", embedded, 5,
            ))),
            LogAction::Failed,
        ),
        (
            ProgramFolderError::Removal(RemovalError::PartialFailure {
                removed: 0,
                total: 1,
                bytes_removed: None,
                stopped_at: embedded.to_owned(),
                cause: Box::new(RemovalError::Refused(RefusalReason::ProtectedTree)),
            }),
            LogAction::Failed,
        ),
    ];
    for (err, _) in &errors {
        record_error(&ctx, &permission_path, err);
    }
    let read = read_log(Path::new(&log_path)).expect("read back every error record");
    assert_eq!(read.records.len(), errors.len());
    for (record, (_, expected_action)) in read.records.iter().zip(errors.iter()) {
        assert_eq!(
            record.path, permission_path,
            "record for {expected_action:?} must carry the permission path"
        );
        assert_eq!(record.action, *expected_action);
    }
}

#[test]
fn a_vendor_folder_containing_steam_steamapps_refuses_on_content() {
    // `steamapps` is a game-folder name in Mole's
    // Test-MoleInstallContentFree list. A vendor folder that
    // contains `Steam\steamapps` (as a child of an immediate
    // child directory) holds a Steam library, not one app.
    let fx = Fixture::make();
    let vendor = fx.dir(r"Vendor");
    fx.dir(r"Vendor\Steam\steamapps");
    assert_eq!(
        check(
            &fx,
            &vendor,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::ContentNotFree {
            path: vendor.clone(),
            reason: ContentRefusal::GameFolder {
                name: "steamapps".to_owned()
            },
        })
    );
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
fn recycle_keeps_a_folder_when_an_app_is_registered_during_the_walk() {
    // The app appears only on the after-walk recheck (read 3:
    // initial check, pre-walk recheck, after-walk recheck).
    // A recycle that rechecked only before the walk would
    // recycle the folder under a newly registered owner.
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    let permission =
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv).expect("check must pass");
    inv.register_on_inventory_read(3, app("LateDuringWalk", Some(&folder)));
    let err = recycle(&fx, permission).expect_err("app registered during the walk must block it");
    assert!(matches!(
        err,
        ProgramFolderError::Refused(ProgramFolderRefusal::OwnedByAnother { .. })
            | ProgramFolderError::Refused(ProgramFolderRefusal::InventoryChanged { .. })
    ));
    assert!(fx.exists(r"Vendor\App"), "folder must be kept");
}

#[test]
fn a_failed_recycle_call_keeps_the_program_folder_and_logs_failed() {
    // The recycle call itself fails after every check passes.
    // The folder must be kept: no fallback to permanent
    // deletion, and the failure must be logged as `failed`
    // with the permission's path.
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
    let failing = |path: &str, _snapshot: &platform::PathSnapshot| {
        Err(PlatformError::with_code("recycle", path, 5))
    };
    let err = recycle_program_folder_with_recycle(
        &fx.ctx,
        permission,
        OwnerGuard::NoOwner,
        &|| false,
        &failing,
    )
    .expect_err("a failed recycle call must surface as an error");
    assert!(
        matches!(err, ProgramFolderError::Removal(RemovalError::Platform(_))),
        "a failed recycle call must surface as a platform error, got {err:?}"
    );
    assert!(fx.exists(r"Vendor\App"), "folder must be kept");
    let read = read_log(fx.ctx.log_path()).expect("read back the failure record");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Failed);
    assert_eq!(read.records[0].path, folder);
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
    // An empty list proves nothing, so every uninstall root
    // that exists must return exactly as many entries as it
    // has subkeys, and every Store package must have a folder:
    // a package read through the wrong value name (or a root
    // opened through the wrong view) fails here, not silently.
    let counts = platform::uninstall_root_counts().expect("count real uninstall roots");
    assert!(
        !counts.is_empty(),
        "at least one uninstall root must exist on a real PC"
    );
    let entries = platform::read_uninstall_entries().expect("read real uninstall entries");
    for count in &counts {
        let actual = entries
            .iter()
            .filter(|entry| entry.key.hive == count.hive && entry.key.view == count.view)
            .count();
        assert_eq!(
            actual, count.subkey_count,
            "uninstall root {count:?} must return as many entries as it has subkeys"
        );
    }
    assert!(
        !entries.is_empty(),
        "the real uninstall list must not be empty"
    );
    // Every distinct key the inventory saw before the
    // HKCU fix is still here, and no key is seen twice:
    // HKCU's plain path is read once and its 32-bit
    // view reads the literal WOW6432Node path, so the
    // two HKCU views no longer return the same keys.
    let mut paths: Vec<String> = entries.iter().map(|entry| entry.key.to_string()).collect();
    let distinct = paths.len();
    paths.sort();
    paths.dedup();
    assert_eq!(paths.len(), distinct, "uninstall entries must be distinct");
    let packages = platform::read_store_packages().expect("read real Store packages");
    assert!(
        !packages.is_empty(),
        "the real Store package list must not be empty"
    );
    for package in &packages {
        assert!(!package.package.is_empty());
        assert!(
            !package.package_root_folder.trim().is_empty(),
            "Store package {package:?} must have a folder"
        );
    }
}

/// Why `safety` cannot resolve one install folder: the
/// same steps as `owner_spellings` in `program_folder.rs`,
/// `normalize_folder_path` then `platform::final_path`, and
/// `Some` whenever no resolved spelling comes back. A
/// missing folder counts here even though the ownership
/// check judges it by its written spelling; an existing
/// but unresolvable one, or a read error, is the form that
/// refuses every program folder.
fn install_folder_unreadable(raw: &str) -> Option<String> {
    let Some(normalized) = crate::program_folder_inventory::normalize_folder_path(raw) else {
        return Some(format!(
            "install folder {raw:?} is not a drive-letter path safety can parse"
        ));
    };
    match platform::final_path(&normalized) {
        Ok(platform::ResolvedPath::NotFound) => Some(format!(
            "install folder {raw:?} does not exist (final path not found)"
        )),
        Ok(platform::ResolvedPath::Resolved(resolved)) => {
            match crate::lexical::normalize_lexical(&resolved) {
                Ok(_) => None,
                Err(reason) => Some(format!(
                    "install folder {raw:?} resolves to an unusable spelling ({reason:?})"
                )),
            }
        }
        Ok(platform::ResolvedPath::Unresolvable) => Some(format!(
            "install folder {raw:?} exists but its final path cannot be resolved"
        )),
        Err(err) => Some(format!("install folder {raw:?} could not be read: {err}")),
    }
}

#[test]
fn real_every_registered_install_folder_is_readable() {
    // Read-only: enumerate the real uninstall entries and
    // Store packages and report every install folder
    // `safety` cannot resolve, by name and reason. Such an
    // entry blocks every program-folder check
    // (`InstallPathUnresolvable`), so the list is printed
    // for the user instead of failing the test.
    let entries = platform::read_uninstall_entries().expect("read real uninstall entries");
    assert!(
        !entries.is_empty(),
        "the real uninstall list must not be empty"
    );
    let packages = platform::read_store_packages().expect("read real Store packages");
    let mut unreadable = Vec::new();
    for entry in &entries {
        if let Some(raw) = &entry.install_location
            && !raw.trim().is_empty()
            && let Some(reason) = install_folder_unreadable(raw)
        {
            unreadable.push(format!("{}: {reason}", entry.key));
        }
    }
    for package in &packages {
        if let Some(reason) = install_folder_unreadable(&package.package_root_folder) {
            unreadable.push(format!("Store package {}: {reason}", package.package));
        }
    }
    for line in &unreadable {
        println!("UNREADABLE INSTALL FOLDER: {line}");
    }
    eprintln!(
        "real install folders: {} unreadable of {} uninstall entries and {} Store packages",
        unreadable.len(),
        entries.len(),
        packages.len()
    );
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

#[test]
fn review_a_store_package_owning_the_folder_is_refused() {
    // A Store package is a RegisteredApp with only an install
    // location, exactly as RealInventorySource builds it. It
    // must refuse just like an uninstall entry.
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let inv = FakeInventory::with_apps(vec![app(
        "Microsoft.WindowsApp_1.0.0.0_x64__package",
        Some(&folder),
    )]);
    assert!(matches!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::OwnedByAnother { .. })
    ));
}

#[test]
fn review_install_location_spellings_still_own_the_folder() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    for spelling in [
        format!("{folder}\\"),
        format!(r#""{folder}""#),
        folder.replace('\\', "/"),
        folder.to_uppercase(),
        folder.to_lowercase(),
    ] {
        let inv = FakeInventory::with_apps(vec![app("SpelledApp", Some(&spelling))]);
        assert!(
            matches!(
                check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
                Err(ProgramFolderRefusal::OwnedByAnother { .. })
            ),
            "install location spelling {spelling:?} must still own the folder"
        );
    }
}

#[test]
fn review_install_location_through_a_junction_still_owns_the_folder() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\app.exe", "app");
    let link = fx.tree.path("owner-link");
    if !crate::test_support::make_junction(&link, &folder) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let inv = FakeInventory::with_apps(vec![app("JunctionOwner", Some(&link))]);
    let result = check(&fx, &folder, ProgramFolderClaim::Orphan, &inv);
    crate::test_support::remove_junction(&link);
    assert!(
        matches!(result, Err(ProgramFolderRefusal::OwnedByAnother { .. })),
        "an owner reachable only through its final spelling must refuse, got {result:?}"
    );
}

#[test]
fn review_icon_with_an_index_suffix_and_quotes_still_owns_the_folder() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    for icon in [
        format!(r#""{folder}\app.ico,0""#),
        format!(r"{folder}\app.ico,1"),
    ] {
        let inv =
            FakeInventory::with_apps(vec![app_with("IconApp", None, Some(&icon), None, None)]);
        assert!(
            matches!(
                check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
                Err(ProgramFolderRefusal::IconPointsInside { .. })
            ),
            "icon {icon:?} must own the folder"
        );
    }
}

#[test]
fn review_quiet_command_and_unquoted_command_still_own_the_folder() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let quiet = format!(r#""{folder}\unins.exe" /SILENT"#);
    let inv = FakeInventory::with_apps(vec![app_with("QuietApp", None, None, None, Some(&quiet))]);
    assert!(matches!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::CommandPointsInside { .. })
    ));
    // An unquoted first token, and a folder named as an argument.
    let inv = FakeInventory::with_apps(vec![app_with(
        "UnquotedApp",
        None,
        None,
        Some(&format!("{folder}\\uninstall.exe /quiet")),
        None,
    )]);
    assert!(matches!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::CommandPointsInside { .. })
    ));
    let inv = FakeInventory::with_apps(vec![app_with(
        "ArgApp",
        None,
        None,
        Some(&format!(r#"C:\Tools\unins.exe --dir "{folder}""#)),
        None,
    )]);
    assert!(matches!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::CommandPointsInside { .. })
    ));
}

#[test]
fn review_the_folder_itself_as_a_junction_is_refused() {
    let fx = Fixture::make();
    // The target stays inside the fake Program Files, so the
    // spelling checks pass and the link check itself fires.
    let target = fx.dir(r"Vendor\RealApp");
    fx.file(r"Vendor\App\app.exe", "app");
    let link = folder_dir(&fx, r"Vendor\LinkApp");
    if !crate::test_support::make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let result = check(
        &fx,
        &link,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    );
    crate::test_support::remove_junction(&link);
    assert_eq!(result, Err(ProgramFolderRefusal::IsLink { path: link }));
}

#[test]
fn review_a_candidate_through_a_junction_whose_final_spelling_is_outside_is_refused() {
    let fx = Fixture::make();
    let outside = fx.tree.dir("outside-app");
    fx.file(r"outside-app\app.exe", "app");
    let link = fx.tree.path(r"Program Files\link");
    if !crate::test_support::make_junction(&link, &outside) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let candidate = format!(r"{link}\app.exe");
    let candidate_dir = link.clone();
    let result = check(
        &fx,
        &candidate_dir,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    );
    crate::test_support::remove_junction(&link);
    assert!(
        matches!(
            result,
            Err(ProgramFolderRefusal::NotInsideProgramFiles { .. })
                | Err(ProgramFolderRefusal::IsLink { .. })
        ),
        "a candidate whose final spelling leaves Program Files must refuse, got {result:?}"
    );
    let _ = candidate;
}

#[test]
fn review_trailing_dot_spelling_of_a_program_folder_is_refused() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    assert!(matches!(
        check(
            &fx,
            &format!("{folder}."),
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::Path(RefusalReason::UnsafeAlias))
    ));
    assert!(matches!(
        check(
            &fx,
            &format!("{folder} "),
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::Path(RefusalReason::UnsafeAlias))
    ));
}

#[test]
fn review_game_record_and_virtual_disk_files_refuse_on_content() {
    for name in ["goggame-123.info", "galaxy-2.0.db", "disk.VHD"] {
        let fx = Fixture::make();
        let folder = fx.dir(r"Vendor\App");
        fx.file(&format!(r"Vendor\App\{name}"), "data");
        assert!(
            matches!(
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
            ),
            "{name} must refuse on content"
        );
    }
    // `libraryfolder.vdf` refuses earlier, as a Steam library
    // root, before the content check runs.
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.file(r"Vendor\App\libraryfolder.vdf", "data");
    assert!(matches!(
        check(
            &fx,
            &folder,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::SteamLibrary { .. })
    ));
    // A game folder one level below the root is seen in the
    // immediate child directories.
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    fx.dir(r"Vendor\App\data\saves");
    assert!(matches!(
        check(
            &fx,
            &folder,
            ProgramFolderClaim::Orphan,
            &FakeInventory::new()
        ),
        Err(ProgramFolderRefusal::ContentNotFree {
            reason: ContentRefusal::GameFolder { .. },
            ..
        })
    ));
}

#[test]
fn review_exactly_256_child_folders_is_allowed() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    for n in 0..256 {
        fx.dir(&format!(r"Vendor\App\sub{n}"));
    }
    check(
        &fx,
        &folder,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("257 folders in total, including the root, is the limit, not over it");
}

#[test]
fn review_recycle_refuses_when_the_root_itself_is_excluded() {
    let fx = Fixture::with_setup(|tree| {
        let excluded = tree.path(r"Program Files\Vendor\App");
        vec![excluded]
    });
    let folder = folder_dir(&fx, r"Vendor\App");
    fx.file(r"Vendor\App\app.exe", "app");
    let permission = check(
        &fx,
        &folder,
        ProgramFolderClaim::Orphan,
        &FakeInventory::new(),
    )
    .expect("check must pass: exclusions apply at recycle, not at check");
    let err = recycle(&fx, permission).expect_err("excluded root must block the recycle");
    assert_eq!(
        err,
        ProgramFolderError::Removal(RemovalError::Refused(RefusalReason::Excluded))
    );
    assert!(fx.exists(r"Vendor\App"), "folder must be kept");
}

#[test]
fn review_orphan_claim_does_not_require_an_uninstall_entry() {
    let fx = Fixture::make();
    fx.file(r"Vendor\App\app.exe", "app");
    let inv = FakeInventory::new();
    inv.set_state(
        &leftover_key(),
        present(Some("Still Installed"), Some("unins.exe"), None),
    );
    // The entry is present, but an orphan claim makes no
    // leftover claim, and no registered app owns the folder.
    check(
        &fx,
        &folder_dir(&fx, r"Vendor\App"),
        ProgramFolderClaim::Orphan,
        &inv,
    )
    .expect("orphan check must not consult the leftover entry");
}

#[test]
fn acme_tools_folder_is_owned_by_unquoted_and_argument_commands() {
    // A folder with a space in its name, named in an uninstall
    // command anywhere in the text: as a rundll32 argument with
    // a `,Uninstall` suffix, as the `/c` argument after a quoted
    // interpreter, with forward slashes, and as a `--dir=` value
    // at the end of the command. Each must refuse.
    let fx = Fixture::make();
    let folder = fx.dir(r"Acme Tools");
    for command in [
        format!(r"C:\Windows\System32\rundll32.exe {folder}\x.dll,Uninstall"),
        format!(r#""C:\Windows\System32\cmd.exe" /c {folder}\un.bat"#),
        folder.replace('\\', "/") + "/un.exe",
        format!(r"un.exe --dir={folder}"),
    ] {
        let inv =
            FakeInventory::with_apps(vec![app_with("AcmeApp", None, None, Some(&command), None)]);
        assert!(
            matches!(
                check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
                Err(ProgramFolderRefusal::CommandPointsInside { .. })
            ),
            "command {command:?} must own {folder}"
        );
    }
    // The same-named sibling with a digit appended is a
    // different folder and must stay allowed.
    let sibling = fx.dir(r"Acme Tools2");
    let inv = FakeInventory::with_apps(vec![app_with(
        "SiblingApp",
        None,
        None,
        Some(&format!(r"{sibling}\un.exe")),
        None,
    )]);
    check(&fx, &folder, ProgramFolderClaim::Orphan, &inv)
        .expect("Acme Tools2 must not own Acme Tools");
}

#[test]
fn acme_tools_folder_is_owned_by_a_programfiles_variable() {
    // `%ProgramFiles%` expands before the folder is searched for.
    let fx = Fixture::make();
    let folder = fx.dir(r"Acme Tools");
    let expand = {
        let pf = fx.pf.clone();
        move |text: &str| {
            text.replace("%ProgramFiles%", &pf)
                .replace("%PROGRAMFILES%", &pf)
        }
    };
    let found = crate::program_folder::command_points_inside_with(
        r"%ProgramFiles%\Acme Tools\un.exe /S",
        std::slice::from_ref(&folder),
        &expand,
        &|_| None,
    );
    // The offending path as found after expansion, not the
    // candidate spelling: the drive-path scan now runs
    // before the substring fallback.
    assert_eq!(
        found.as_deref(),
        Some(format!(r"{}\Acme Tools\un.exe", fx.pf).as_str())
    );
}

#[test]
fn acme_tools_folder_is_owned_by_a_short_8_3_path_argument() {
    // A short 8.3 argument resolves to the long folder through
    // the final-path resolver, even though the long name never
    // appears in the command text.
    let fx = Fixture::make();
    let folder = fx.dir(r"Acme Tools");
    // Every long segment is shortened, so the argument has no
    // space and stays one token: `C:\PROGRA~1\ACME_T~1`.
    let short = format!(r"{}\PROGRA~1\ACME_T~1", &fx.pf[..2]);
    let resolve = {
        let short = short.clone();
        let folder = folder.clone();
        move |path: &str| {
            if path == short {
                Some(folder.clone())
            } else {
                None
            }
        }
    };
    let found = crate::program_folder::command_points_inside_with(
        &format!(r"un.exe --dir={short}"),
        std::slice::from_ref(&folder),
        &|text: &str| text.to_owned(),
        &resolve,
    );
    // The offending token is returned as read: the short form.
    assert_eq!(found.as_deref(), Some(short.as_str()));
}

#[test]
fn review_reserved_install_location_is_unresolvable_and_refuses() {
    let fx = Fixture::make();
    let folder = fx.dir(r"Vendor\App");
    let inv = FakeInventory::with_apps(vec![app("ReservedApp", Some(r"D:\Safe\NUL"))]);
    assert!(matches!(
        check(&fx, &folder, ProgramFolderClaim::Orphan, &inv),
        Err(ProgramFolderRefusal::InstallPathUnresolvable { .. })
    ));
}

/// A resolver that only knows paths that exist, as written:
/// the two short-name folders and the one live DLL. The mixed
/// spelling `C:\PROGRA~1\Acme Tools`, the deleted file and the
/// uninstaller itself do not resolve, so only resolving the
/// longest existing parent and putting the rest back can judge
/// these three commands.
fn short_name_resolver(path: &str) -> Option<String> {
    match path {
        r"C:\PROGRA~1" => Some(r"C:\Program Files".to_owned()),
        r"C:\PROGRA~1\ACMETO~1" => Some(r"C:\Program Files\Acme Tools".to_owned()),
        r"C:\PROGRA~1\ACMETO~1\x.dll" => Some(r"C:\Program Files\Acme Tools\x.dll".to_owned()),
        _ => None,
    }
}

#[test]
fn short_name_rundll_command_with_suffix_points_inside() {
    let candidate = r"C:\Program Files\Acme Tools";
    let found = crate::program_folder::command_points_inside_with(
        r"rundll32.exe C:\PROGRA~1\ACMETO~1\x.dll,Uninstall",
        std::slice::from_ref(&candidate.to_owned()),
        &|text: &str| text.to_owned(),
        &short_name_resolver,
    );
    assert_eq!(found.as_deref(), Some(r"C:\PROGRA~1\ACMETO~1\x.dll"));
}

#[test]
fn short_name_command_for_deleted_file_points_inside() {
    let candidate = r"C:\Program Files\Acme Tools";
    let found = crate::program_folder::command_points_inside_with(
        r"C:\PROGRA~1\ACMETO~1\deleted.exe /S",
        std::slice::from_ref(&candidate.to_owned()),
        &|text: &str| text.to_owned(),
        &short_name_resolver,
    );
    assert_eq!(found.as_deref(), Some(r"C:\PROGRA~1\ACMETO~1\deleted.exe"));
}

#[test]
fn short_name_unquoted_three_word_folder_command_points_inside() {
    // Every possible ending at a space must be tried: the
    // folder name has three words, so a spelling that
    // stops after one or two words never reaches the
    // real folder.
    let candidate = r"C:\Program Files\Acme Tools Pro";
    let resolve = |path: &str| match path {
        r"C:\PROGRA~1" => Some(r"C:\Program Files".to_owned()),
        _ => None,
    };
    let found = crate::program_folder::command_points_inside_with(
        r"C:\PROGRA~1\Acme Tools Pro\un.exe /S",
        std::slice::from_ref(&candidate.to_owned()),
        &|text: &str| text.to_owned(),
        &resolve,
    );
    assert_eq!(
        found.as_deref(),
        Some(r"C:\PROGRA~1\Acme Tools Pro\un.exe")
    );
}

#[test]
fn short_name_unquoted_spaced_folder_command_points_inside() {
    let candidate = r"C:\Program Files\Acme Tools";
    let found = crate::program_folder::command_points_inside_with(
        r"C:\PROGRA~1\Acme Tools\un.exe /S",
        std::slice::from_ref(&candidate.to_owned()),
        &|text: &str| text.to_owned(),
        &short_name_resolver,
    );
    assert_eq!(found.as_deref(), Some(r"C:\PROGRA~1\Acme Tools\un.exe"));
}
