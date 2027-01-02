//! Tests for the real leftover-search adapters in
//! `leftover_sources.rs`, against a temporary folder a
//! test created. The registry adapter is checked for
//! not-there only here: creating a test key needs the
//! Windows registry APIs, which `apps` does not link;
//! the platform reader's found and unreadable cases are
//! tested in `platform::leftover_reads_tests` on a key
//! under the current user.

use crate::leftover_sources::{
    PlatformLeftoverFileSystem, PlatformRegistrySearchSource, PlatformShortcutSource,
};
use crate::{
    EntryKind, LeftoverFileSystem, ReadOutcome, RegistryKeyPath, RegistrySearchSource,
    ShortcutSource,
};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use upkeepme_core::app::{RegistryHive, RegistryView};

static COUNTER: AtomicU64 = AtomicU64::new(0);

struct TempTree {
    root: PathBuf,
}

impl TempTree {
    fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let root =
            std::env::temp_dir().join(format!("upkeepme-5e-{}-{}-{n}", stamp, std::process::id()));
        std::fs::create_dir_all(&root).expect("create temp tree root");
        Self { root }
    }

    fn path(&self, parts: &str) -> String {
        self.root
            .join(parts)
            .to_str()
            .expect("temp path")
            .to_owned()
    }

    fn dir(&self, parts: &str) -> String {
        let path = self.root.join(parts);
        std::fs::create_dir_all(&path).expect("create temp directory");
        self.path(parts)
    }

    fn file(&self, parts: &str, contents: &str) -> String {
        let path = self.root.join(parts);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent directory");
        }
        std::fs::write(&path, contents).expect("write temp file");
        self.path(parts)
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

#[test]
fn the_real_file_system_reads_a_temp_folder() {
    let tree = TempTree::new();
    let dir = tree.dir(r"Acme\Sub");
    let file = tree.file(r"Acme\Acme.exe", "exe");
    let missing = tree.path(r"Acme\Missing");
    let source = PlatformLeftoverFileSystem;
    assert_eq!(
        source.entry_kind(&dir),
        ReadOutcome::found(EntryKind::Directory)
    );
    assert_eq!(
        source.entry_kind(&file),
        ReadOutcome::found(EntryKind::File)
    );
    assert_eq!(source.entry_kind(&missing), ReadOutcome::not_there());
    let entries = match source.list_folder(&tree.path("Acme")) {
        ReadOutcome::Found(entries) => entries,
        other => panic!("expected Found entries, got {other:?}"),
    };
    let names: Vec<&str> = entries.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["Acme.exe", "Sub"]);
    assert_eq!(source.list_folder(&missing), ReadOutcome::not_there());
    assert!(matches!(
        source.list_folder(&file),
        ReadOutcome::Unreadable { .. }
    ));
}

#[test]
fn the_real_shortcut_source_answers_not_there_for_a_missing_link() {
    let tree = TempTree::new();
    let source = PlatformShortcutSource;
    assert_eq!(
        source.resolve(&tree.path(r"Acme\Nope.lnk")),
        ReadOutcome::not_there()
    );
}

#[test]
fn the_real_shortcut_source_answers_unreadable_for_a_plain_file() {
    let tree = TempTree::new();
    let plain = tree.file(r"Acme\plain.lnk", "not a shell link");
    assert!(matches!(
        PlatformShortcutSource.resolve(&plain),
        ReadOutcome::Unreadable { .. }
    ));
}

#[test]
fn the_real_registry_source_answers_not_there_for_a_missing_key() {
    let source = PlatformRegistrySearchSource;
    let key = RegistryKeyPath {
        hive: RegistryHive::CurrentUser,
        view: RegistryView::View64,
        subpath: format!(r"Software\UpkeepMe\Tests\5e-missing-{}", std::process::id()),
    };
    assert_eq!(source.key_exists(&key), ReadOutcome::not_there());
    assert_eq!(source.subkeys(&key), ReadOutcome::not_there());
    assert_eq!(source.value_names(&key), ReadOutcome::not_there());
    assert_eq!(
        source.read_value(&key, Some("DisplayName")),
        ReadOutcome::not_there()
    );
}
