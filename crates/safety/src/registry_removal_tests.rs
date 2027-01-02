//! Tests for the registry-removal door in
//! [`crate::registry_removal`] (step 5o).
//!
//! Every integration test makes its own keys under the
//! current user, through `platform`'s test fixture, backs
//! them up with step 5n, and removes them through the door.
//! Nothing else on the machine is touched. The allowlist
//! tests are pure: they name addresses only, and make no
//! registry call, so the 5j and 5k parents under the
//! machine hive are covered without touching it.

use std::path::Path;

use platform::{Lookup, RegistryHive, RegistryKeyAddress, RegistryView, TestRegistryKey};

use crate::op_log::{LogAction, read_log};
use crate::registry_backup::{backup_registry_key, backup_registry_value};
use crate::registry_removal::{
    RegistryItemKind, RegistryRemovalError, RegistryRemovalRefusal, check_allowed,
    remove_registry_item,
};
use crate::removal::RemovalContext;
use crate::test_support::{TempTree, fake_locations, no_exclusions};

fn backups_dir(tree: &TempTree) -> std::path::PathBuf {
    crate::registry_backups_dir(&tree.root)
}

fn exists(address: &RegistryKeyAddress) -> bool {
    matches!(platform::registry_key_exists(address), Lookup::Found(()))
}

fn value_exists(address: &RegistryKeyAddress, name: Option<&str>) -> bool {
    matches!(platform::registry_value(address, name), Lookup::Found(_))
}

fn context_with_log_in(tree: &TempTree) -> RemovalContext {
    RemovalContext::for_test_with_log(
        fake_locations(),
        no_exclusions(),
        Path::new(&tree.path("ops.log")),
        "test-run",
    )
    .expect("build test removal context with log")
}

fn read_records(tree: &TempTree) -> crate::op_log::LogRead {
    read_log(Path::new(&tree.path("ops.log"))).expect("read operation log")
}

#[test]
fn removing_a_backed_up_key_removes_its_whole_tree() {
    let key = TestRegistryKey::new("tree");
    key.set_text("Name", "Acme");
    key.set_dword("Flag", 7);
    let child = key.create_child("Child");
    child.set_text("Name", "child value");
    let _grandchild = child.create_child("Grandchild");
    let sibling = TestRegistryKey::new("sibling");
    sibling.set_text("Name", "keep me");

    let tree = TempTree::new();
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    let outcome = remove_registry_item(&ctx, &backup).expect("remove backed-up tree");
    assert_eq!(outcome.target, key.address().full_path());
    // Root (1 key + 2 values), child (1 + 1), grandchild (1).
    assert_eq!((outcome.entries_removed, outcome.entries_total), (6, 6));
    assert!(outcome.log_written);
    assert!(!exists(&key.address()));
    assert!(!exists(&child.address()));
    assert!(
        exists(&sibling.address()),
        "an unrelated test key must stay"
    );

    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Removed);
    assert_eq!(read.records[0].path, key.address().full_path());
    assert_eq!(
        (
            read.records[0].entries_removed,
            read.records[0].entries_total
        ),
        (6, 6)
    );
}

#[test]
fn removing_a_backed_up_value_removes_only_that_value() {
    let key = TestRegistryKey::new("value");
    key.set_text("Kept", "yes");
    key.set_text("Gone", "no");
    key.set_default_text("default value");

    let tree = TempTree::new();
    let backup =
        backup_registry_value(&key.address(), Some("Gone"), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    let outcome = remove_registry_item(&ctx, &backup).expect("remove backed-up value");
    assert_eq!((outcome.entries_removed, outcome.entries_total), (1, 1));
    assert!(exists(&key.address()));
    assert!(value_exists(&key.address(), Some("Kept")));
    assert!(value_exists(&key.address(), None));
    assert!(!value_exists(&key.address(), Some("Gone")));
}

#[test]
fn removing_the_backed_up_default_value_removes_only_it() {
    let key = TestRegistryKey::new("default");
    key.set_default_text("default value");
    key.set_text("Named", "kept");

    let tree = TempTree::new();
    let backup = backup_registry_value(&key.address(), None, &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    remove_registry_item(&ctx, &backup).expect("remove backed-up default value");
    assert!(exists(&key.address()));
    assert!(!value_exists(&key.address(), None));
    assert!(value_exists(&key.address(), Some("Named")));
}

#[test]
fn an_empty_backed_up_key_is_removed() {
    let key = TestRegistryKey::new("empty");

    let tree = TempTree::new();
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    let outcome = remove_registry_item(&ctx, &backup).expect("remove empty key");
    assert_eq!((outcome.entries_removed, outcome.entries_total), (1, 1));
    assert!(!exists(&key.address()));
}

#[test]
fn removing_a_value_whose_name_holds_a_backslash_removes_only_it() {
    let key = TestRegistryKey::new("backslash-value");
    key.set_text(r"C:\Apps\Acme\data", "path value");
    key.set_text("Kept", "yes");
    key.set_default_text("default value");

    let tree = TempTree::new();
    let backup = backup_registry_value(
        &key.address(),
        Some(r"C:\Apps\Acme\data"),
        &backups_dir(&tree),
    )
    .expect("backup the backslash-named value");
    let ctx = context_with_log_in(&tree);
    let outcome = remove_registry_item(&ctx, &backup).expect("remove the backslash-named value");
    assert_eq!((outcome.entries_removed, outcome.entries_total), (1, 1));
    assert!(exists(&key.address()));
    assert!(!value_exists(&key.address(), Some(r"C:\Apps\Acme\data")));
    assert!(value_exists(&key.address(), Some("Kept")));
    assert!(value_exists(&key.address(), None));
}

#[test]
fn a_changed_value_is_kept_and_logged_skipped() {
    let key = TestRegistryKey::new("changed-value");
    key.set_text("Name", "before");

    let tree = TempTree::new();
    let backup =
        backup_registry_value(&key.address(), Some("Name"), &backups_dir(&tree)).expect("backup");
    key.set_text("Name", "after");
    let ctx = context_with_log_in(&tree);
    let result = remove_registry_item(&ctx, &backup);
    assert!(
        matches!(result, Err(RegistryRemovalError::Changed { .. })),
        "a value changed since the backup must be kept: {result:?}"
    );
    assert!(value_exists(&key.address(), Some("Name")));
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

#[test]
fn a_changed_tree_is_kept() {
    let key = TestRegistryKey::new("changed-tree");
    key.set_text("Name", "Acme");
    let child = key.create_child("Child");
    child.set_text("Name", "child value");

    let tree = TempTree::new();
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup");
    child.set_text("Extra", "added after the backup");
    let ctx = context_with_log_in(&tree);
    let result = remove_registry_item(&ctx, &backup);
    assert!(
        matches!(result, Err(RegistryRemovalError::Changed { .. })),
        "a tree changed since the backup must be kept: {result:?}"
    );
    assert!(exists(&key.address()));
    assert!(exists(&child.address()));
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

#[test]
fn a_missing_backup_file_is_refused_and_the_key_stays() {
    let key = TestRegistryKey::new("missing-backup");
    key.set_text("Name", "Acme");

    let tree = TempTree::new();
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup");
    std::fs::remove_file(&backup.path).expect("delete the backup file");
    let ctx = context_with_log_in(&tree);
    let result = remove_registry_item(&ctx, &backup);
    assert!(
        matches!(result, Err(RegistryRemovalError::Refused { .. })),
        "no backup file means no delete: {result:?}"
    );
    assert!(exists(&key.address()));
    assert!(value_exists(&key.address(), Some("Name")));
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

#[test]
fn a_second_removal_of_the_same_backup_is_kept() {
    let key = TestRegistryKey::new("twice");
    key.set_text("Name", "Acme");

    let tree = TempTree::new();
    let backup = backup_registry_key(&key.address(), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    remove_registry_item(&ctx, &backup).expect("first removal");
    assert!(!exists(&key.address()));
    let result = remove_registry_item(&ctx, &backup);
    assert!(
        matches!(result, Err(RegistryRemovalError::Changed { .. })),
        "the key is gone, so the backup no longer matches: {result:?}"
    );
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 2, "every call logs one record");
    assert_eq!(read.records[0].action, LogAction::Removed);
    assert_eq!(read.records[1].action, LogAction::Skipped);
}

#[test]
fn a_key_below_the_5i_depth_is_refused() {
    let key = TestRegistryKey::new("depth");
    // The fixture key is three segments below SOFTWARE;
    // its child is four, below the depth step 5i rates.
    let child = key.create_child("TooDeep");
    child.set_text("Name", "kept");

    let tree = TempTree::new();
    let backup = backup_registry_key(&child.address(), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    let result = remove_registry_item(&ctx, &backup);
    assert!(
        matches!(result, Err(RegistryRemovalError::Refused { .. })),
        "a key below the 5i depth must be refused: {result:?}"
    );
    assert!(exists(&child.address()));
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1, "a refused removal logs one record");
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

fn address(hive: RegistryHive, view: RegistryView, subpath: &str) -> RegistryKeyAddress {
    RegistryKeyAddress {
        hive,
        view,
        subpath: subpath.to_owned(),
    }
}

fn key_ok(subpath: &str) -> bool {
    check_allowed(
        &address(RegistryHive::CurrentUser, RegistryView::View64, subpath),
        RegistryItemKind::Key,
    )
    .is_ok()
}

#[test]
fn the_5i_software_rule_allows_only_rated_keys_below_the_roots() {
    // Below one of the eight roots, one to three segments,
    // no blacklisted segment, and no never-listed leaf.
    assert!(key_ok(r"SOFTWARE\Acme"));
    assert!(key_ok(r"Software\Acme\App\Settings"));
    assert!(key_ok(
        r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Acme"
    ));
    assert!(key_ok(r"SOFTWARE\WOW6432Node\Acme"));
    assert!(key_ok(r"SOFTWARE\Policies\Acme"));
    assert!(key_ok(r"SOFTWARE\Acme\Policies\Settings"));
    // The root itself, a never-listed leaf, and the depth
    // limit: step 5i rates levels 0 to 2 below a root.
    assert!(!key_ok(r"SOFTWARE"));
    assert!(!key_ok(r"SOFTWARE\Policies"));
    assert!(!key_ok(r"SOFTWARE\Acme\B\C\D"));
    // Every blacklisted segment below the root, wherever
    // it appears. `Wow6432Node` is a root of its own, so
    // it is refused only below another segment.
    for segment in [
        "Microsoft",
        "Windows",
        "Classes",
        "Clients",
        "RegisteredApplications",
    ] {
        assert!(!key_ok(&format!(r"SOFTWARE\{segment}\Acme")), "{segment}");
        assert!(!key_ok(&format!(r"SOFTWARE\Acme\{segment}")), "{segment}");
    }
    assert!(!key_ok(r"SOFTWARE\Acme\Wow6432Node"));
    // A value of a key step 5i would list is allowed; a
    // value of the root itself or of a blacklisted key is
    // not.
    assert!(
        check_allowed(
            &address(
                RegistryHive::CurrentUser,
                RegistryView::View64,
                r"SOFTWARE\Acme"
            ),
            RegistryItemKind::Value,
        )
        .is_ok()
    );
    for subpath in [
        r"SOFTWARE",
        r"SOFTWARE\Microsoft\Acme",
        r"SOFTWARE\Acme\B\C\D",
    ] {
        assert!(
            check_allowed(
                &address(RegistryHive::CurrentUser, RegistryView::View64, subpath),
                RegistryItemKind::Value,
            )
            .is_err(),
            "{subpath}"
        );
    }
    // The machine hive is the same rule; a 32-bit HKLM
    // view is not one of the roots step 5i opens.
    assert!(
        check_allowed(
            &address(
                RegistryHive::LocalMachine,
                RegistryView::View64,
                r"SOFTWARE\Acme"
            ),
            RegistryItemKind::Key,
        )
        .is_ok()
    );
    assert!(
        check_allowed(
            &address(
                RegistryHive::LocalMachine,
                RegistryView::View32,
                r"SOFTWARE\Acme"
            ),
            RegistryItemKind::Key,
        )
        .is_err()
    );
    // A 32-bit HKCU view opens through WOW6432Node, as
    // the registry reads do, so it is the same root.
    assert!(
        check_allowed(
            &address(
                RegistryHive::CurrentUser,
                RegistryView::View32,
                r"SOFTWARE\Acme"
            ),
            RegistryItemKind::Key,
        )
        .is_ok()
    );
}

#[test]
fn blacklist_and_never_listed_checks_are_case_insensitive() {
    // The registry is case-insensitive, so a different spelling
    // of a blacklisted or never-listed segment must refuse the
    // same way. The two reported spellings first, with the
    // refusal reason they must give.
    for (subpath, reason) in [
        (
            r"SOFTWARE\microsoft\Acme",
            crate::registry_removal::RegistryRemovalRefusal::BlacklistedSegment,
        ),
        (
            r"SOFTWARE\Acme\policies",
            crate::registry_removal::RegistryRemovalRefusal::NeverListed,
        ),
    ] {
        assert_eq!(
            check_allowed(
                &address(RegistryHive::CurrentUser, RegistryView::View64, subpath),
                RegistryItemKind::Key,
            ),
            Err(reason),
            "{subpath}"
        );
    }
    // Every blacklisted segment, in other spellings, in either
    // position below the root. `Wow6432Node` first below
    // `SOFTWARE` is a root of its own, so it is only checked
    // below another segment.
    for segment in [
        "microsoft",
        "MICROSOFT",
        "mIcRoSoFt",
        "windows",
        "WINDOWS",
        "classes",
        "CLASSES",
        "clients",
        "CLIENTS",
        "registeredapplications",
        "REGISTEREDAPPLICATIONS",
    ] {
        assert!(!key_ok(&format!(r"SOFTWARE\{segment}\Acme")), "{segment}");
        assert!(!key_ok(&format!(r"SOFTWARE\Acme\{segment}")), "{segment}");
    }
    assert!(!key_ok(r"SOFTWARE\Acme\wow6432node"));
    assert!(!key_ok(r"SOFTWARE\Acme\WOW6432NODE"));
    // Every never-listed leaf name, in other spellings.
    for leaf in ["software", "SOFTWARE", "policies", "POLICIES", "Policies"] {
        assert!(!key_ok(&format!(r"SOFTWARE\Acme\{leaf}")), "{leaf}");
        assert!(!key_ok(&format!(r"SOFTWARE\{leaf}")), "{leaf}");
    }
    for leaf in [
        "microsoft",
        "classes",
        "wow6432node",
        "registeredapplications",
    ] {
        assert!(!key_ok(&format!(r"SOFTWARE\Acme\{leaf}")), "{leaf}");
    }
}

#[test]
fn the_5j_and_5k_lists_allow_exactly_the_children_they_list() {
    let key = |hive: RegistryHive, view: RegistryView, subpath: &str| {
        check_allowed(&address(hive, view, subpath), RegistryItemKind::Key).is_ok()
    };
    let value = |hive: RegistryHive, view: RegistryView, subpath: &str| {
        check_allowed(&address(hive, view, subpath), RegistryItemKind::Value).is_ok()
    };
    let hkml = RegistryHive::LocalMachine;
    let hkcu = RegistryHive::CurrentUser;
    let v64 = RegistryView::View64;
    let v32 = RegistryView::View32;

    // 5j: an uninstall leaf key, in either view spelling.
    assert!(key(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{ABC}"
    ));
    assert!(key(
        hkcu,
        v32,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{ABC}"
    ));
    assert!(key(
        hkcu,
        v64,
        r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall\{ABC}"
    ));
    assert!(!key(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"
    ));
    assert!(!key(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{ABC}\Sub"
    ));
    assert!(!value(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{ABC}"
    ));
    // 5j: RegisteredApplications values, AppCompatFlags
    // values, UserAssist Count values.
    assert!(value(hkcu, v64, r"SOFTWARE\RegisteredApplications"));
    assert!(value(hkml, v64, r"SOFTWARE\RegisteredApplications"));
    assert!(!key(hkcu, v64, r"SOFTWARE\RegisteredApplications"));
    assert!(value(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers"
    ));
    assert!(value(
        hkcu,
        v64,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Compatibility Assistant\Store"
    ));
    assert!(!key(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\AppCompatFlags\Layers"
    ));
    for guid in [
        "{75048700-EF1F-11D0-9888-006097DEACF9}",
        "{5E6AB780-7743-11CF-A12B-00AA004AE837",
        "{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}",
        "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}}",
    ] {
        let path =
            format!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{guid}\Count");
        assert!(value(hkcu, v64, &path), "{guid}");
    }
    assert!(!value(
        hkcu,
        v64,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{11111111-1111-1111-1111-111111111111}\Count"
    ));
    assert!(!value(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\UserAssist\{75048700-EF1F-11D0-9888-006097DEACF9}\Count"
    ));
    // 5k: FirewallRules values, and one leaf key below
    // EventLog, Tracing, HeapLeakDetection and
    // AudioPolicyConfig.
    assert!(value(
        hkml,
        v64,
        r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules"
    ));
    assert!(!key(
        hkml,
        v64,
        r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\FirewallRules"
    ));
    assert!(key(
        hkml,
        v64,
        r"SYSTEM\CurrentControlSet\Services\EventLog\Application\Acme"
    ));
    assert!(key(hkml, v64, r"SOFTWARE\Microsoft\Tracing\Acme_RASAPI32"));
    assert!(!key(hkml, v64, r"SOFTWARE\Microsoft\Tracing\Acme\Sub"));
    assert!(key(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\RADAR\HeapLeakDetection\DiagnosedApplications\app.exe"
    ));
    assert!(key(
        hkcu,
        v64,
        r"SOFTWARE\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore\Record"
    ));
    assert!(!key(
        hkml,
        v64,
        r"SOFTWARE\Microsoft\Internet Explorer\LowRegistry\Audio\PolicyConfig\PropertyStore\Record"
    ));
}

#[test]
fn windows_installer_bookkeeping_is_never_allowed() {
    // Steps 5j lists these without a tick box, so the
    // door refuses them even though step 5j found them.
    let key = |subpath| {
        check_allowed(
            &address(RegistryHive::LocalMachine, RegistryView::View64, subpath),
            RegistryItemKind::Key,
        )
        .is_ok()
    };
    let value = |subpath| {
        check_allowed(
            &address(RegistryHive::LocalMachine, RegistryView::View64, subpath),
            RegistryItemKind::Value,
        )
        .is_ok()
    };
    assert!(!key(r"SOFTWARE\Classes\Installer\Products\{ABC}"));
    assert!(!key(r"SOFTWARE\Classes\Installer\Features\{ABC}"));
    assert!(!key(r"SOFTWARE\Classes\Installer\Patches\{ABC}"));
    assert!(!key(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\UserData\S-1-5-21-1\Products\{ABC}"
    ));
    assert!(!value(
        r"SOFTWARE\Microsoft\Windows\CurrentVersion\Installer\Folders"
    ));
}

#[test]
fn a_hk_lm_32_bit_value_is_refused() {
    assert!(
        check_allowed(
            &address(
                RegistryHive::LocalMachine,
                RegistryView::View32,
                r"SOFTWARE\Acme"
            ),
            RegistryItemKind::Value,
        )
        .is_err()
    );
}

#[test]
fn malformed_addresses_are_refused() {
    for subpath in [
        "",
        r"SOFTWARE",
        r"\SOFTWARE\Acme",
        r"SOFTWARE\Acme\",
        r"SOFTWARE\\Acme",
        r"SOFTWARE/Acme",
        r"SOFTWARE\..\Acme",
        r"SOFTWARE\.\Acme",
        r"SYSTEM\CurrentControlSet\Services\Other",
        r"Classes\Acme",
    ] {
        assert!(!key_ok(subpath), "{subpath:?} must be refused");
    }
}

#[test]
fn removing_a_link_key_keeps_its_target() {
    // A real symbolic link, at the same depth as a fixture
    // key so the allowlist lets it through: reading the
    // link reads the target, so a removal that deletes
    // the link's values would delete the target's.
    let target = TestRegistryKey::new("link-target");
    target.set_text("KeepMe", "target value");
    target.set_dword("Flag", 42);
    let link = TestRegistryKey::link_to(&target, "direct");
    assert!(
        value_exists(&link.address(), Some("KeepMe")),
        "the link must follow to its target"
    );
    assert_eq!(
        platform::registry_key_is_link(&link.address()),
        Lookup::Found(true),
        "the link must be recognised as a link"
    );
    assert_eq!(
        platform::registry_key_is_link(&target.address()),
        Lookup::Found(false),
        "the target must not be mistaken for a link"
    );

    let tree = TempTree::new();
    let backup = backup_registry_key(&link.address(), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    let result = remove_registry_item(&ctx, &backup);
    assert!(
        matches!(
            result,
            Err(RegistryRemovalError::Refused {
                reason: RegistryRemovalRefusal::SymbolicLink,
                ..
            })
        ),
        "removing a link must be refused as a symbolic link: {result:?}"
    );
    assert!(exists(&target.address()), "the target key must stay");
    assert!(
        value_exists(&target.address(), Some("KeepMe")),
        "the target's values must stay"
    );
    assert!(
        value_exists(&target.address(), Some("Flag")),
        "the target's values must stay"
    );
    assert!(exists(&link.address()), "the link itself must stay");
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

#[test]
fn removing_a_tree_with_a_link_child_keeps_the_target() {
    // The link is below the tree being removed, so the
    // deepest-first walk reaches it first: deleting its
    // values would delete the target's before the link
    // itself is ever removed.
    let target = TestRegistryKey::new("nested-link-target");
    target.set_text("KeepMe", "target value");
    let parent = TestRegistryKey::new("link-tree");
    parent.set_text("Own", "parent value");
    let link = parent.create_child_link("Linked", &target);
    assert!(
        value_exists(&link.address(), Some("KeepMe")),
        "the link must follow to its target"
    );

    let tree = TempTree::new();
    let backup = backup_registry_key(&parent.address(), &backups_dir(&tree)).expect("backup");
    let ctx = context_with_log_in(&tree);
    let result = remove_registry_item(&ctx, &backup);
    assert!(
        matches!(
            result,
            Err(RegistryRemovalError::Refused {
                reason: RegistryRemovalRefusal::SymbolicLink,
                ..
            })
        ),
        "removing a tree with a link child must be refused as a symbolic link: {result:?}"
    );
    assert!(exists(&parent.address()), "the parent key must stay");
    assert!(
        value_exists(&parent.address(), Some("Own")),
        "the parent's own values must stay"
    );
    assert!(exists(&target.address()), "the target key must stay");
    assert!(
        value_exists(&target.address(), Some("KeepMe")),
        "the target's values must stay"
    );
    assert!(exists(&link.address()), "the link itself must stay");
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}

#[test]
fn removing_a_value_through_a_link_keeps_the_target() {
    let target = TestRegistryKey::new("value-link-target");
    target.set_text("KeepMe", "target value");
    target.set_text("Other", "kept");
    let link = TestRegistryKey::link_to(&target, "value");
    assert!(
        value_exists(&link.address(), Some("KeepMe")),
        "the link must follow to its target"
    );

    let tree = TempTree::new();
    let backup = backup_registry_value(&link.address(), Some("KeepMe"), &backups_dir(&tree))
        .expect("backup");
    let ctx = context_with_log_in(&tree);
    let result = remove_registry_item(&ctx, &backup);
    assert!(
        matches!(
            result,
            Err(RegistryRemovalError::Refused {
                reason: RegistryRemovalRefusal::SymbolicLink,
                ..
            })
        ),
        "removing a value through a link must be refused as a symbolic link: {result:?}"
    );
    assert!(
        value_exists(&target.address(), Some("KeepMe")),
        "the target's value must stay"
    );
    assert!(value_exists(&target.address(), Some("Other")));
    assert!(exists(&link.address()), "the link itself must stay");
    let read = read_records(&tree);
    assert_eq!(read.records.len(), 1);
    assert_eq!(read.records[0].action, LogAction::Skipped);
}
