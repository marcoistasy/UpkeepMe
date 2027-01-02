//! Tests for step 5p: `remove_leftovers`, the second,
//! separate step that removes the leftovers the user
//! ticked.
//!
//! Every file test works in a fresh temporary folder the
//! test created, and every registry test makes its own
//! key under the current user through `platform`'s test
//! fixture, backs it up with step 5n and removes it
//! through step 5o. Nothing real is touched. The
//! success tests use the real recycle (as the removal
//! door's own tests do); the failed-recycle test uses a
//! failing stub, so it is deterministic.

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use platform::{
    Lookup, PlatformError, RegistryHive, RegistryView, TestRegistryKey, UninstallKey, snapshot,
};
use upkeepme_core::leftovers::LeftoverKind;

use crate::SystemLocations;
use crate::exclusions::ExclusionState;
use crate::leftover_removal::{
    LeftoverItemOutcome, LeftoverRequest, remove_leftovers, remove_leftovers_with_recycle,
    remove_leftovers_with_recycle_and_inventory,
};
use crate::op_log::{LogAction, read_log};
use crate::program_folder::{InventorySource, RegisteredApp, UninstallEntryState};
use crate::registry_backup::{backup_registry_key, backup_registry_value};
use crate::removal::{OwnerCheck, OwnerGuard, RemovalContext};
use crate::test_support::{TempTree, fake_locations, no_exclusions};

fn context_with_log_in(tree: &TempTree) -> RemovalContext {
    RemovalContext::for_test_with_log(
        fake_locations(),
        no_exclusions(),
        Path::new(&tree.path("ops.log")),
        "test-run",
    )
    .expect("build test removal context with log")
}

fn shown(tree: &TempTree, rel: &str) -> platform::PathSnapshot {
    snapshot(&tree.path(rel), false).expect("snapshot the shown item")
}

fn file_request(tree: &TempTree, rel: &str) -> LeftoverRequest {
    LeftoverRequest::file_system(LeftoverKind::File, tree.path(rel), shown(tree, rel), None)
}

fn folder_request(tree: &TempTree, rel: &str) -> LeftoverRequest {
    LeftoverRequest::file_system(LeftoverKind::Folder, tree.path(rel), shown(tree, rel), None)
}

fn backups_dir(tree: &TempTree) -> std::path::PathBuf {
    crate::registry_backups_dir(&tree.root)
}

fn registry_exists(address: &platform::RegistryKeyAddress) -> bool {
    matches!(platform::registry_key_exists(address), Lookup::Found(()))
}

fn registry_value_exists(address: &platform::RegistryKeyAddress, name: Option<&str>) -> bool {
    matches!(platform::registry_value(address, name), Lookup::Found(_))
}

struct RunningOwner;

impl OwnerCheck for RunningOwner {
    fn owner_running(&self) -> Option<bool> {
        Some(true)
    }
}

#[test]
fn a_ticked_file_is_recycled_and_never_counted_as_freed() {
    let tree = TempTree::new();
    let file = tree.file("leftover.txt", "data");
    let ctx = context_with_log_in(&tree);
    let report = remove_leftovers(
        &ctx,
        vec![file_request(&tree, "leftover.txt")],
        OwnerGuard::NoOwner,
        &|| false,
    );
    assert_eq!(report.recycled, 1);
    assert_eq!((report.registry_removed, report.kept), (0, 0));
    // Recycled, not freed: the outcome reports no freed
    // bytes, and the report's only byte total is recycled.
    let LeftoverItemOutcome::Recycled(outcome) = &report.results[0] else {
        panic!("expected a recycled outcome, got {:?}", report.results[0]);
    };
    assert_eq!(outcome.path, file);
    assert_eq!(outcome.bytes_freed, None);
    assert_eq!(outcome.bytes_recycled, Some(4));
    assert!(outcome.recycled_to.is_some());
    assert_eq!(report.bytes_recycled, Some(4));
    assert!(!Path::new(&file).exists(), "source is in the Recycle Bin");
    let read = read_log(Path::new(&tree.path("ops.log"))).expect("read operation log");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Recycled);
}

#[test]
fn a_ticked_folder_is_recycled_as_a_whole() {
    let tree = TempTree::new();
    tree.file(r"leftover\inside.txt", "inside");
    let ctx = context_with_log_in(&tree);
    let report = remove_leftovers(
        &ctx,
        vec![folder_request(&tree, "leftover")],
        OwnerGuard::NoOwner,
        &|| false,
    );
    assert_eq!(report.recycled, 1);
    let LeftoverItemOutcome::Recycled(outcome) = &report.results[0] else {
        panic!("expected a recycled outcome, got {:?}", report.results[0]);
    };
    assert_eq!(outcome.bytes_freed, None);
    assert_eq!(outcome.bytes_recycled, Some(6));
    assert!(
        !tree.exists("leftover"),
        "source folder is in the Recycle Bin"
    );
}

#[test]
fn a_file_replaced_since_it_was_shown_is_kept() {
    let tree = TempTree::new();
    let file = tree.file("leftover.txt", "old");
    let request = file_request(&tree, "leftover.txt");
    // Replace the file: a new identity at the same path.
    std::fs::remove_file(&file).expect("remove the shown file");
    tree.file("leftover.txt", "new contents");
    let ctx = context_with_log_in(&tree);
    let report = remove_leftovers(&ctx, vec![request], OwnerGuard::NoOwner, &|| false);
    assert_eq!((report.recycled, report.kept), (0, 1));
    let LeftoverItemOutcome::Kept { target, reason } = &report.results[0] else {
        panic!("expected a kept outcome, got {:?}", report.results[0]);
    };
    assert_eq!(target, &file);
    assert!(
        reason.contains("changed since the list was shown"),
        "{reason}"
    );
    assert_eq!(
        std::fs::read_to_string(&file).expect("replacement survives"),
        "new contents"
    );
}

#[test]
fn a_folder_replaced_since_it_was_shown_is_kept() {
    let tree = TempTree::new();
    tree.file(r"leftover\inside.txt", "old");
    let request = folder_request(&tree, "leftover");
    std::fs::remove_dir_all(tree.root.join("leftover")).expect("remove the shown folder");
    tree.file(r"leftover\inside.txt", "new contents");
    let ctx = context_with_log_in(&tree);
    let report = remove_leftovers(&ctx, vec![request], OwnerGuard::NoOwner, &|| false);
    assert_eq!((report.recycled, report.kept), (0, 1));
    assert!(matches!(
        report.results[0],
        LeftoverItemOutcome::Kept { .. }
    ));
    assert_eq!(
        std::fs::read_to_string(tree.path(r"leftover\inside.txt")).expect("replacement survives"),
        "new contents"
    );
}

#[test]
fn an_item_in_use_is_kept() {
    let tree = TempTree::new();
    let file = tree.file("leftover.txt", "data");
    let ctx = context_with_log_in(&tree);
    let report = remove_leftovers(
        &ctx,
        vec![file_request(&tree, "leftover.txt")],
        OwnerGuard::Check(&RunningOwner),
        &|| false,
    );
    assert_eq!((report.recycled, report.kept), (0, 1));
    assert!(matches!(
        report.results[0],
        LeftoverItemOutcome::Kept { .. }
    ));
    assert_eq!(
        std::fs::read_to_string(&file).expect("in-use file survives"),
        "data"
    );
    let read = read_log(Path::new(&tree.path("ops.log"))).expect("read operation log");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

#[test]
fn a_failed_recycle_keeps_the_item_and_says_so() {
    let tree = TempTree::new();
    let file = tree.file("leftover.txt", "data");
    let ctx = context_with_log_in(&tree);
    let failing = |path: &str, _snapshot: &platform::PathSnapshot| {
        Err(PlatformError::with_code("recycle", path, 5))
    };
    let report = remove_leftovers_with_recycle(
        &ctx,
        vec![file_request(&tree, "leftover.txt")],
        OwnerGuard::NoOwner,
        &|| false,
        &failing,
    );
    assert_eq!((report.recycled, report.kept), (0, 1));
    let LeftoverItemOutcome::Kept { target, reason } = &report.results[0] else {
        panic!("expected a kept outcome, got {:?}", report.results[0]);
    };
    assert_eq!(target, &file);
    assert!(!reason.is_empty(), "the failure must be reported");
    assert_eq!(
        std::fs::read_to_string(&file).expect("file survives a failed recycle"),
        "data"
    );
    let read = read_log(Path::new(&tree.path("ops.log"))).expect("read operation log");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Failed);
}

#[test]
fn a_registry_key_changed_since_its_backup_is_kept() {
    let key = TestRegistryKey::new("5p-key-changed");
    key.set_text("Name", "before");
    let child = key.create_child("Child");
    child.set_text("Name", "child value");

    let tree = TempTree::new();
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup");
    // Change the tree after the backup: a child value is added.
    child.set_text("Extra", "added after the backup");
    let ctx = context_with_log_in(&tree);
    let report = remove_leftovers(
        &ctx,
        vec![LeftoverRequest::registry(backup)],
        OwnerGuard::NoOwner,
        &|| false,
    );
    assert_eq!((report.registry_removed, report.kept), (0, 1));
    assert!(matches!(
        report.results[0],
        LeftoverItemOutcome::Kept { .. }
    ));
    assert!(registry_exists(&key.address()), "changed key survives");
    assert!(registry_exists(&child.address()), "changed child survives");
    let read = read_log(Path::new(&tree.path("ops.log"))).expect("read operation log");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

#[test]
fn a_backed_up_registry_key_is_removed_through_step_5o() {
    let key = TestRegistryKey::new("5p-key");
    key.set_text("Name", "Acme");
    let child = key.create_child("Child");
    child.set_text("Name", "child value");

    let tree = TempTree::new();
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    let report = remove_leftovers(
        &ctx,
        vec![LeftoverRequest::registry(backup)],
        OwnerGuard::NoOwner,
        &|| false,
    );
    assert_eq!(
        (report.recycled, report.registry_removed, report.kept),
        (0, 1, 0)
    );
    assert_eq!(report.bytes_recycled, Some(0));
    let LeftoverItemOutcome::RegistryRemoved(outcome) = &report.results[0] else {
        panic!("expected a registry outcome, got {:?}", report.results[0]);
    };
    assert_eq!(outcome.target, key.address().full_path());
    assert_eq!((outcome.entries_removed, outcome.entries_total), (4, 4));
    assert!(!registry_exists(&key.address()));
    assert!(!registry_exists(&child.address()));
}

#[test]
fn a_registry_value_changed_since_its_backup_is_kept() {
    let key = TestRegistryKey::new("5p-changed");
    key.set_text("Name", "before");

    let tree = TempTree::new();
    let backup =
        backup_registry_value(&key.address(), Some("Name"), &backups_dir(&tree)).expect("backup");
    key.set_text("Name", "after");
    let ctx = context_with_log_in(&tree);
    let report = remove_leftovers(
        &ctx,
        vec![LeftoverRequest::registry(backup)],
        OwnerGuard::NoOwner,
        &|| false,
    );
    assert_eq!((report.registry_removed, report.kept), (0, 1));
    assert!(matches!(
        report.results[0],
        LeftoverItemOutcome::Kept { .. }
    ));
    assert!(registry_value_exists(&key.address(), Some("Name")));
    let read = read_log(Path::new(&tree.path("ops.log"))).expect("read operation log");
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

#[test]
fn one_failure_does_not_stop_the_other_items() {
    let tree = TempTree::new();
    let failing_file = tree.file("failing.txt", "data");
    let key = TestRegistryKey::new("5p-batch");
    key.set_text("Name", "Acme");
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    let failing = |path: &str, _snapshot: &platform::PathSnapshot| {
        Err(PlatformError::with_code("recycle", path, 5))
    };
    let report = remove_leftovers_with_recycle(
        &ctx,
        vec![
            file_request(&tree, "failing.txt"),
            LeftoverRequest::registry(backup),
        ],
        OwnerGuard::NoOwner,
        &|| false,
        &failing,
    );
    assert_eq!(
        (report.recycled, report.registry_removed, report.kept),
        (0, 1, 1)
    );
    assert!(matches!(
        report.results[0],
        LeftoverItemOutcome::Kept { .. }
    ));
    assert!(matches!(
        report.results[1],
        LeftoverItemOutcome::RegistryRemoved(_)
    ));
    assert_eq!(
        std::fs::read_to_string(&failing_file).expect("failed item survives"),
        "data"
    );
    assert!(!registry_exists(&key.address()), "later item still removed");
}

// ---------------------------------------------------------------------------
// Program Files leftovers, through the permission and the
// fake inventory, so no real registered app is read.
// ---------------------------------------------------------------------------

struct PfFixture {
    tree: TempTree,
    ctx: RemovalContext,
}

impl PfFixture {
    fn make() -> Self {
        let tree = TempTree::new();
        let pf = tree.path(r"Program Files");
        std::fs::create_dir_all(&pf).expect("create fake Program Files");
        let locations = SystemLocations {
            system_root: tree.path("SysRoot"),
            windir: tree.path("WinDir"),
            program_files: pf,
            program_files_x86: tree.path(r"Program Files (x86)"),
            program_data: tree.path("ProgramData"),
            user_profile: tree.path(r"Users\tester"),
            local_appdata: tree.path(r"Users\tester\AppData\Local"),
            appdata: tree.path(r"Users\tester\AppData\Roaming"),
        };
        let ctx = RemovalContext::for_test(locations, ExclusionState::from_patterns(Vec::new()))
            .expect("build test removal context");
        Self { tree, ctx }
    }

    fn folder(&self, rel: &str) -> String {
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

struct FakeInventory {
    apps: Mutex<Vec<RegisteredApp>>,
    states: Mutex<HashMap<String, UninstallEntryState>>,
}

impl FakeInventory {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            apps: Mutex::new(Vec::new()),
            states: Mutex::new(HashMap::new()),
        })
    }

    fn with_apps(apps: Vec<RegisteredApp>) -> Arc<Self> {
        let inv = Self::new();
        *inv.apps.lock().expect("lock apps") = apps;
        inv
    }

    fn entry_gone(&self, key: &UninstallKey) {
        self.states
            .lock()
            .expect("lock states")
            .insert(key.to_string(), UninstallEntryState::NotFound);
    }
}

impl InventorySource for FakeInventory {
    fn read_inventory(&self) -> Result<Vec<RegisteredApp>, PlatformError> {
        Ok(self.apps.lock().expect("lock apps").clone())
    }

    fn uninstall_entry_state(
        &self,
        key: &UninstallKey,
    ) -> Result<UninstallEntryState, PlatformError> {
        Ok(self
            .states
            .lock()
            .expect("lock states")
            .get(&key.to_string())
            .cloned()
            .unwrap_or(UninstallEntryState::NotFound))
    }
}

fn pf_request(fx: &PfFixture, rel: &str) -> LeftoverRequest {
    let path = fx.folder(rel);
    LeftoverRequest::file_system(
        LeftoverKind::Folder,
        path.clone(),
        snapshot(&path, false).expect("snapshot the shown folder"),
        Some(leftover_key()),
    )
}

#[test]
fn a_program_files_leftover_recycles_through_its_permission() {
    let fx = PfFixture::make();
    fx.tree.file(r"Program Files\Acme\app.exe", "app");
    let inv = FakeInventory::new();
    inv.entry_gone(&leftover_key());
    // The stub stands in for the shell recycle: it proves
    // the permission path was taken, without moving the
    // test folder into the real Recycle Bin.
    let report = remove_leftovers_with_recycle_and_inventory(
        &fx.ctx,
        vec![pf_request(&fx, r"Program Files\Acme")],
        OwnerGuard::NoOwner,
        &|| false,
        &|path: &str, _snapshot: &platform::PathSnapshot| Ok(format!(r"Recycled\{path}")),
        inv,
    );
    assert_eq!(report.recycled, 1);
    let LeftoverItemOutcome::Recycled(outcome) = &report.results[0] else {
        panic!("expected a recycled outcome, got {:?}", report.results[0]);
    };
    assert_eq!(outcome.bytes_freed, None);
    assert_eq!(outcome.bytes_recycled, Some(3));
    assert_eq!(outcome.entries_removed, 1);
}

fn set_entry_present(inv: &FakeInventory, key: &UninstallKey) {
    inv.states.lock().expect("lock states").insert(
        key.to_string(),
        UninstallEntryState::Present {
            display_name: Some("Acme".to_owned()),
            uninstall_string: Some(r"C:\Acme\unins.exe".to_owned()),
            quiet_uninstall_string: None,
        },
    );
}

#[test]
fn an_app_reinstalled_while_a_program_files_leftover_is_shown_is_kept() {
    // The entry was gone when the list was shown; it is
    // back, with a name and a command, when removal runs.
    let fx = PfFixture::make();
    fx.tree.file(r"Program Files\Acme\app.exe", "app");
    let inv = FakeInventory::new();
    set_entry_present(&inv, &leftover_key());
    let called = Arc::new(AtomicBool::new(false));
    let called_for_recycle = called.clone();
    let report = remove_leftovers_with_recycle_and_inventory(
        &fx.ctx,
        vec![pf_request(&fx, r"Program Files\Acme")],
        OwnerGuard::NoOwner,
        &|| false,
        &move |path: &str, _snapshot: &platform::PathSnapshot| {
            called_for_recycle.store(true, Ordering::Relaxed);
            Ok(format!(r"Recycled\{path}"))
        },
        inv,
    );
    assert_eq!((report.recycled, report.kept), (0, 1));
    assert!(
        !called.load(Ordering::Relaxed),
        "the recycle call must not run for a reinstalled app"
    );
    let LeftoverItemOutcome::Kept { reason, .. } = &report.results[0] else {
        panic!("expected a kept outcome, got {:?}", report.results[0]);
    };
    assert!(
        reason.contains("still present"),
        "the reason must say the entry is back: {reason}"
    );
    assert!(fx.tree.exists(r"Program Files\Acme\app.exe"));
}

#[test]
fn an_app_reinstalled_while_a_leftover_outside_program_files_is_shown_is_kept() {
    let fx = PfFixture::make();
    fx.tree.file(r"Apps\Acme\app.exe", "app");
    let inv = FakeInventory::new();
    set_entry_present(&inv, &leftover_key());
    let path = fx.folder(r"Apps\Acme");
    let request = LeftoverRequest::file_system(
        LeftoverKind::Folder,
        path.clone(),
        snapshot(&path, false).expect("snapshot the shown folder"),
        Some(leftover_key()),
    );
    let called = Arc::new(AtomicBool::new(false));
    let called_for_recycle = called.clone();
    let report = remove_leftovers_with_recycle_and_inventory(
        &fx.ctx,
        vec![request],
        OwnerGuard::NoOwner,
        &|| false,
        &move |path: &str, _snapshot: &platform::PathSnapshot| {
            called_for_recycle.store(true, Ordering::Relaxed);
            Ok(format!(r"Recycled\{path}"))
        },
        inv,
    );
    assert_eq!((report.recycled, report.kept), (0, 1));
    assert!(
        !called.load(Ordering::Relaxed),
        "the recycle call must not run for a reinstalled app"
    );
    assert!(matches!(
        report.results[0],
        LeftoverItemOutcome::Kept { .. }
    ));
    assert!(fx.tree.exists(r"Apps\Acme\app.exe"));
}

#[test]
fn a_program_files_folder_owned_by_another_app_is_kept() {
    let fx = PfFixture::make();
    let folder = fx.folder(r"Program Files\Acme");
    fx.tree.file(r"Program Files\Acme\app.exe", "app");
    let inv = FakeInventory::with_apps(vec![RegisteredApp {
        id: "AcmeOther".to_owned(),
        install_location: Some(folder),
        display_icon: None,
        uninstall_string: None,
        quiet_uninstall_string: None,
    }]);
    let called = Arc::new(AtomicBool::new(false));
    let called_for_recycle = called.clone();
    let report = remove_leftovers_with_recycle_and_inventory(
        &fx.ctx,
        vec![pf_request(&fx, r"Program Files\Acme")],
        OwnerGuard::NoOwner,
        &|| false,
        &move |path: &str, _snapshot: &platform::PathSnapshot| {
            called_for_recycle.store(true, Ordering::Relaxed);
            Ok(format!(r"Recycled\{path}"))
        },
        inv,
    );
    assert_eq!((report.recycled, report.kept), (0, 1));
    assert!(
        !called.load(Ordering::Relaxed),
        "the recycle call must not run for a folder another app owns"
    );
    assert!(matches!(
        report.results[0],
        LeftoverItemOutcome::Kept { .. }
    ));
    assert!(fx.tree.exists(r"Program Files\Acme\app.exe"));
}
