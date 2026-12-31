//! Test helpers for the file wrappers.
//!
//! Every test that touches the filesystem works inside a fresh
//! temporary directory that the test itself creates (see
//! `TempTree`). Nothing here writes outside `%TEMP%`, and nothing
//! touches the real machine's files. Tests that need a junction or a
//! short name report `#[ignore]` or skip when the machine does not
//! allow them, never a pass.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A fresh directory under `%TEMP%`, removed on drop (best effort:
/// a test that left a lock behind must not fail the whole run).
pub(crate) struct TempTree {
    root: PathBuf,
}

impl TempTree {
    pub(crate) fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        // The process ID matters when each test runs in its own
        // process: the counter then starts at 0 every time.
        let process = std::process::id();
        let root = std::env::temp_dir().join(format!("upkeepme-2a-{stamp}-{process}-{n}"));
        std::fs::create_dir_all(&root).expect("create temp tree root");
        Self { root }
    }

    /// The root path, as a string.
    pub(crate) fn root(&self) -> &str {
        self.root.to_str().expect("temp path is valid UTF-16")
    }

    /// Join `parts` under the root, creating the leaf directory.
    pub(crate) fn dir(&self, parts: &str) -> String {
        let path = self.root.join(parts);
        std::fs::create_dir_all(&path).expect("create temp directory");
        path.to_str().expect("temp path is valid UTF-16").to_owned()
    }

    /// Create a file under the root with the given contents.
    pub(crate) fn file(&self, parts: &str, contents: &str) -> String {
        let path = self.root.join(parts);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent directory");
        }
        std::fs::write(&path, contents).expect("write temp file");
        path.to_str().expect("temp path is valid UTF-16").to_owned()
    }

    /// Whether `parts` still exists under the root.
    pub(crate) fn exists(&self, parts: &str) -> bool {
        self.root.join(parts).exists()
    }
}

impl Drop for TempTree {
    fn drop(&mut self) {
        // Best effort: a leftover tree in %TEMP% is harmless, and a
        // locked child must not panic the test process.
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

/// Create a junction at `link` pointing at `target` with `mklink`,
/// which needs no elevation. Returns `false` when the machine
/// refuses (no junction support, or the caller is not allowed),
/// so tests can report a skip instead of a pass.
pub(crate) fn make_junction(link: &str, target: &str) -> bool {
    let status = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J", link, target])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
    status.is_ok_and(|s| s.success())
}

/// Remove a junction itself (never its target). Uses `rmdir`
/// without `/s`, which removes only the link; a recursive removal
/// would delete the target's contents.
pub(crate) fn remove_junction(link: &str) {
    let _ = std::process::Command::new("cmd")
        .args(["/c", "rmdir", link])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Whether this volume creates 8.3 short names: a directory whose
/// long name differs from its short name. Probes by creating a
/// long-named directory and checking the generated 8.3 form.
/// Returns `false` when the volume does not generate short names,
/// which is common for modern SSD volumes; tests then skip.
pub(crate) fn short_names_available(tree: &TempTree) -> bool {
    let dir = tree.dir("ShortName Probe Directory");
    let mut trimmed = dir.trim_end_matches('\\');
    let Some(index) = trimmed.rfind('\\') else {
        return false;
    };
    trimmed = &trimmed[..=index];
    std::path::Path::new(&format!("{trimmed}SHORTN~1")).exists()
}
