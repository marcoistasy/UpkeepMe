//! Shared fixtures for the removal-door tests. Test-only:
//! fake locations and hand-made exclusions are built here and
//! handed to [`crate::removal::RemovalContext::for_test`], never
//! to production code.

use crate::exclusions::ExclusionState;
use crate::removal::{OwnerGuard, RemovalContext, RemovalKind, remove_item};
use crate::{Purpose, SystemLocations};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh directory under `%TEMP%`, removed on drop.
pub struct TempTree {
    pub root: PathBuf,
}

impl TempTree {
    pub fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // The process ID matters when each test runs in its own
        // process: the counter then starts at 0 every time.
        let process = std::process::id();
        let root = std::env::temp_dir().join(format!("upkeepme-2d-{stamp}-{process}-{n}"));
        std::fs::create_dir_all(&root).expect("create temp tree root");
        Self { root }
    }

    pub fn path(&self, parts: &str) -> String {
        self.root
            .join(parts)
            .to_str()
            .expect("temp path is valid UTF-16")
            .to_owned()
    }

    pub fn dir(&self, parts: &str) -> String {
        let path = self.root.join(parts);
        std::fs::create_dir_all(&path).expect("create temp directory");
        self.path(parts)
    }

    pub fn file(&self, parts: &str, contents: &str) -> String {
        let path = self.root.join(parts);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent directory");
        }
        std::fs::write(&path, contents).expect("write temp file");
        self.path(parts)
    }

    pub fn exists(&self, parts: &str) -> bool {
        self.root.join(parts).exists()
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

pub fn fake_locations() -> SystemLocations {
    SystemLocations {
        system_root: r"D:\SysRoot".to_owned(),
        windir: r"D:\WinDir".to_owned(),
        program_files: r"D:\Program Files".to_owned(),
        program_files_x86: r"D:\Program Files (x86)".to_owned(),
        program_data: r"D:\ProgramData".to_owned(),
        user_profile: r"C:\Users\tester".to_owned(),
        local_appdata: r"C:\Users\tester\AppData\Local".to_owned(),
        appdata: r"C:\Users\tester\AppData\Roaming".to_owned(),
    }
}

pub fn no_exclusions() -> ExclusionState {
    ExclusionState::from_patterns(Vec::new())
}

/// A test context from fake locations and no exclusions.
pub fn test_context() -> RemovalContext {
    RemovalContext::for_test(fake_locations(), no_exclusions()).expect("build test removal context")
}

/// A test context from fake locations and hand-made exclusions.
pub fn context_with_exclusions(exclusions: ExclusionState) -> RemovalContext {
    RemovalContext::for_test(fake_locations(), exclusions).expect("build test removal context")
}

/// A test context from the given locations and no exclusions.
pub fn context_with_locations(locations: SystemLocations) -> RemovalContext {
    RemovalContext::for_test(locations, no_exclusions()).expect("build test removal context")
}

/// A test context with a log in the caller's own temporary folder
/// and a fixed run ID, for the operation-log tests.
pub fn context_with_log(log_path: &str) -> RemovalContext {
    RemovalContext::for_test_with_log(
        fake_locations(),
        no_exclusions(),
        std::path::Path::new(log_path),
        "test-run",
    )
    .expect("build test removal context with log")
}

/// Remove with no owner and a cancel signal that never fires.
pub fn remove(
    ctx: &RemovalContext,
    path: &str,
    kind: RemovalKind,
) -> Result<crate::removal::RemovalOutcome, crate::removal::RemovalError> {
    remove_item(
        ctx,
        path,
        kind,
        Purpose::Other,
        OwnerGuard::NoOwner,
        &|| false,
    )
}

pub fn make_junction(link: &str, target: &str) -> bool {
    std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", link, target])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .is_ok_and(|status| status.success())
}

pub fn remove_junction(link: &str) {
    let _ = std::process::Command::new("cmd")
        .args(["/c", "rmdir", link])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}
