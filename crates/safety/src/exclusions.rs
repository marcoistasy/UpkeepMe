//! Exclusions: PLAN section 7, rule 10.
//!
//! Port of `DefaultWhitelistPatterns` (16 entries,
//! `lib/core/base.ps1:167`), `Test-WhitelistPattern` and
//! `Get-WhitelistState` / `Test-Whitelisted`
//! (`lib/core/base.ps1:701` and `763`), and the whitelist half of
//! `Test-SafePath` (`lib/core/file_ops.ps1:105`). Mole is GPL-3.0;
//! this is a behaviour port, not a translation of the PowerShell.
//!
//! An exclusion covers the folder itself and everything below it.
//! The user list is read once into an [`ExclusionState`]; callers
//! check many paths against that one state, as Mole's tree walks
//! do. A missing file means no user patterns. A file that exists
//! but cannot be read sets [`ExclusionState::retain_all`], which
//! excludes every path: rule 10, an unreadable list means nothing
//! is deleted. Where Mole falls back to the ANSI code page for a
//! file that is not UTF-8, this port has no code-page decoder,
//! so a file that is not a recognised BOM'd UTF-16 or strict UTF-8
//! text is treated as unreadable and retains everything, rather
//! than risking a garbled reading that protects nothing. That is
//! stricter than Mole, in the same direction as the drive-root
//! rule in step 2b.
//!
//! Before use, each user line is stripped of surrounding quotes,
//! has `/` turned into `\`, loses a `\\?\` prefix, has `.` and
//! `..` segments resolved, and has every `%NAME%` expanded. Variable
//! names match in any letter case, and any variable that exists is
//! expanded, as Mole's `[Environment]::ExpandEnvironmentVariables`
//! does: [`ExclusionState::load`] reads the process environment,
//! while [`ExclusionState::load_with_env`] takes the values from
//! the caller, so tests supply their own values instead of
//! depending on the real machine. A line that still has an unknown
//! variable, is not a full drive-letter path, or cannot be used
//! makes the whole list unreadable (`retain_all`, with the line
//! number recorded in [`ExclusionState::unreadable_line`]) rather
//! than silently protecting nothing. So does a literal exclusion
//! that exists but whose final path cannot be resolved, because
//! its final spelling is unknown.
//!
//! Matching judges the literal spelling before wildcard syntax,
//! so a copied path containing real brackets is protected. A
//! literal (non-wildcard) root that exists is also added in its
//! final spelling, so a candidate reached through the junction
//! itself or through its target is excluded either way. A
//! wildcard pattern is checked against the path and each of its
//! parents, so a wildcard exclusion covers everything below
//! what it matches.
//!
//! This step builds exclusions only: nothing here deletes or
//! recycles anything, and the delete/recycle door that calls
//! these checks arrives later.

use crate::exclusions_env::{EnvLookup, normalize_exclusion_pattern, prepare_user_line};
use crate::exclusions_text::{decode_user_text, split_lines};
use crate::lexical::fold_case;
use crate::locations::SystemLocations;
use std::path::Path;

/// Re-exported: the wildcard matcher is part of the exclusions API.
/// See [`crate::exclusions_text`].
pub use crate::exclusions_text::wildcard_match;

/// One entry of Mole's `$script:DefaultWhitelistPatterns`, before
/// environment expansion. The expansion uses the caller's
/// [`SystemLocations`], never process-wide state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExclusionSource {
    /// A whole environment variable, e.g. `LOCALAPPDATA`.
    Env(&'static str),
    /// An environment variable joined to a fixed subpath.
    EnvSubpath {
        /// The environment variable name.
        var: &'static str,
        /// The subpath below it.
        subpath: &'static str,
    },
}

/// Mole's `$script:DefaultWhitelistPatterns`, all 16 entries in
/// list order. The `.gradle` and JetBrains entries are wildcards;
/// `.cargo\registry\cache` and `.rustup\downloads` are
/// deliberately absent, because those are the parts the cleaner
/// takes.
pub const DEFAULT_EXCLUSION_SOURCES: [ExclusionSource; 16] = [
    ExclusionSource::EnvSubpath {
        var: "LOCALAPPDATA",
        subpath: r"Microsoft\Windows\Explorer",
    },
    ExclusionSource::EnvSubpath {
        var: "LOCALAPPDATA",
        subpath: r"Microsoft\Windows\Fonts",
    },
    ExclusionSource::EnvSubpath {
        var: "APPDATA",
        subpath: r"Microsoft\Windows\Recent",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".vscode\extensions",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".nuget",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".cargo\bin",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".cargo\registry\index",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".cargo\registry\src",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".cargo\git",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".rustup\toolchains",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".rustup\update-hashes",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".m2\repository",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".gradle\caches\modules-2\files-*",
    },
    ExclusionSource::EnvSubpath {
        var: "USERPROFILE",
        subpath: r".ollama\models",
    },
    ExclusionSource::EnvSubpath {
        var: "LOCALAPPDATA",
        subpath: r"JetBrains\*\LocalHistory*",
    },
    ExclusionSource::EnvSubpath {
        var: "LOCALAPPDATA",
        subpath: r"JetBrains\Toolbox",
    },
];

/// Expand every [`DEFAULT_EXCLUSION_SOURCES`] entry under
/// `locations`. A location that is empty leaves the `%VAR%`
/// placeholder in the pattern, which then matches nothing rather
/// than expanding to a root that covers the whole drive.
pub fn default_exclusion_patterns(locations: &SystemLocations) -> Vec<String> {
    DEFAULT_EXCLUSION_SOURCES
        .iter()
        .map(|source| expand_source(source, locations))
        .collect()
}

fn expand_source(source: &ExclusionSource, locations: &SystemLocations) -> String {
    let (var, subpath) = match source {
        ExclusionSource::Env(var) => (*var, None),
        ExclusionSource::EnvSubpath { var, subpath } => (*var, Some(*subpath)),
    };
    match location_value(var, locations) {
        Some(value) => match subpath {
            Some(sub) => format!("{}\\{sub}", value.trim_end_matches('\\')),
            None => value.to_owned(),
        },
        None => match subpath {
            Some(sub) => format!("%{var}%\\{sub}"),
            None => format!("%{var}%"),
        },
    }
}

/// The value of a known location variable, matching the name in
/// any letter case. An empty value counts as absent, never as a
/// root that covers a whole drive.
pub(crate) fn location_value(var: &str, locations: &SystemLocations) -> Option<String> {
    let value = match fold_case(var).as_str() {
        "systemroot" => &locations.system_root,
        "windir" => &locations.windir,
        "programfiles" => &locations.program_files,
        "programfiles(x86)" => &locations.program_files_x86,
        "programdata" => &locations.program_data,
        "userprofile" => &locations.user_profile,
        "localappdata" => &locations.local_appdata,
        "appdata" => &locations.appdata,
        _ => return None,
    };
    if value.trim().is_empty() {
        None
    } else {
        Some(value.clone())
    }
}

/// One exclusion row: the pattern as written, its root with
/// trailing backslashes removed, its directory prefix, and whether
/// wildcard syntax can match beyond the literal test. The four
/// stay in one struct, so adding a canonical alias row can never
/// desynchronise them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusionPattern {
    /// The pattern as written, for diagnostics.
    pub pattern: String,
    /// The pattern with trailing backslashes removed.
    pub root: String,
    /// `root` plus a backslash: the directory-prefix test.
    pub prefix: String,
    /// Whether the pattern contains `*`, `?`, `[` or a backtick.
    pub has_wildcard: bool,
}

/// One pattern ready to build, with the 1-based user-file line
/// it came from, when it came from the file. Defaults and
/// [`ExclusionState::from_patterns`] patterns have no line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PatternInput {
    /// The pattern, already expanded and normalized.
    pub pattern: String,
    /// The user-file line number, or `None` for defaults.
    pub line: Option<usize>,
}

/// Build rows from already-normalized patterns, adding the final
/// spelling of every literal root that exists. The resolver
/// returns `Ok(Some(final))` when the root exists and resolves,
/// `Ok(None)` when it does not exist, and `Err(())` when it
/// exists but its final path cannot be read: that last case sets
/// `retain_all` and records the pattern's line, if it has one.
/// Production uses [`canonical_root`]; tests inject a resolver
/// so the unresolvable branch is deterministic.
pub(crate) fn build_with_resolver(
    inputs: Vec<PatternInput>,
    retain_all: bool,
    unreadable_line: Option<usize>,
    resolver: &dyn Fn(&str) -> Result<Option<String>, ()>,
) -> ExclusionState {
    let mut rows: Vec<ExclusionPattern> = Vec::new();
    let mut retain_all = retain_all;
    let mut unreadable_line = unreadable_line;
    for input in &inputs {
        if input.pattern.trim_end_matches('\\').is_empty() {
            continue;
        }
        rows.push(make_row(&input.pattern));
        if has_wildcard(&input.pattern) {
            continue;
        }
        match resolver(&input.pattern) {
            Ok(Some(canonical)) if !folded_eq(&canonical, input.pattern.trim_end_matches('\\')) => {
                rows.push(make_row(&canonical));
            }
            Ok(_) => {}
            Err(()) => {
                retain_all = true;
                if unreadable_line.is_none() {
                    unreadable_line = input.line;
                }
            }
        }
    }
    ExclusionState {
        retain_all,
        unreadable_line,
        patterns: rows,
    }
}

/// The exclusion state read once for a run or a tree walk.
/// [`retain_all`] is set when a user file existed but could not
/// be read, when a line in it cannot be used, or when an
/// excluded folder exists but its final path cannot be resolved;
/// then every path is excluded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusionState {
    retain_all: bool,
    unreadable_line: Option<usize>,
    patterns: Vec<ExclusionPattern>,
}

impl ExclusionState {
    /// Load the defaults for `locations`, then the user patterns
    /// from `file`, expanding `%NAME%` from the process
    /// environment. A missing file adds nothing. A file that
    /// exists but cannot be read, or is not a recognised text
    /// encoding, sets `retain_all`: the defaults are still
    /// present, but every path is excluded.
    pub fn load(file: &Path, locations: &SystemLocations) -> Self {
        Self::load_with_lookup(file, locations, EnvLookup::from_process(locations))
    }

    /// Load as [`ExclusionState::load`], but take every
    /// `%NAME%` value from `env` (a name and a value) instead
    /// of the process environment. A supplied value wins over
    /// the known locations, so a test can give `%LocalAppData%`
    /// its own value; a variable that is neither supplied nor
    /// known makes the line unreadable. This is how tests supply
    /// their own values without mutating process-wide state.
    pub fn load_with_env(file: &Path, locations: &SystemLocations, env: &[(&str, &str)]) -> Self {
        Self::load_with_lookup(file, locations, EnvLookup::from_supplied(locations, env))
    }

    fn load_with_lookup(file: &Path, locations: &SystemLocations, lookup: EnvLookup) -> Self {
        let mut inputs: Vec<PatternInput> = Vec::new();
        let mut retain_all = false;
        for pattern in default_exclusion_patterns(locations) {
            match normalize_exclusion_pattern(&pattern) {
                Ok(normalized) => inputs.push(PatternInput {
                    pattern: normalized,
                    line: None,
                }),
                Err(()) => retain_all = true,
            }
        }
        let mut unreadable_line: Option<usize> = None;
        match std::fs::read(file) {
            Ok(bytes) => match decode_user_text(&bytes) {
                Some(text) => {
                    for (index, raw_line) in split_lines(&text).into_iter().enumerate() {
                        let line = raw_line.trim();
                        if line.is_empty() || line.starts_with('#') {
                            continue;
                        }
                        match prepare_user_line(line, &lookup) {
                            Ok(pattern) => inputs.push(PatternInput {
                                pattern,
                                line: Some(index + 1),
                            }),
                            Err(()) => {
                                // One unusable line makes the
                                // whole list unreadable: record
                                // the first such line and stop.
                                retain_all = true;
                                unreadable_line = Some(index + 1);
                                break;
                            }
                        }
                    }
                }
                None => retain_all = true,
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => retain_all = true,
        }
        Self::build_with(inputs, retain_all, unreadable_line)
    }

    /// Build a state from patterns already expanded. Each is
    /// normalized before use, as in [`ExclusionState::load`],
    /// and a pattern that cannot be normalized makes the state
    /// retain everything, with no line to record. Literal roots
    /// that exist are canonicalised, as in
    /// [`ExclusionState::load`].
    pub fn from_patterns(patterns: Vec<String>) -> Self {
        let mut inputs: Vec<PatternInput> = Vec::new();
        let mut retain_all = false;
        for pattern in patterns {
            if pattern.trim().is_empty() {
                continue;
            }
            match normalize_exclusion_pattern(&pattern) {
                Ok(normalized) => inputs.push(PatternInput {
                    pattern: normalized,
                    line: None,
                }),
                Err(()) => retain_all = true,
            }
        }
        Self::build_with(inputs, retain_all, None)
    }

    /// Whether the exclusion list could not be read, or a line
    /// in it could not be used, or an excluded folder exists but
    /// its final path cannot be resolved. When true,
    /// [`is_excluded`](Self::is_excluded) is true for every
    /// path and nothing may be deleted.
    pub fn retain_all(&self) -> bool {
        self.retain_all
    }

    /// The 1-based line number in the user file that made the
    /// list unreadable, when a bad line (or a line whose folder
    /// cannot be resolved) caused it. `None` when the list is
    /// readable, or when the file itself could not be read or
    /// decoded, or when the cause had no line: the app shows
    /// this number so the user can find the line to fix.
    pub fn unreadable_line(&self) -> Option<usize> {
        self.unreadable_line
    }

    /// Whether `path` is at or below any exclusion, or any
    /// exclusion when the user list was unreadable. Case folding
    /// covers non-ASCII letters, and the literal test runs before
    /// wildcard interpretation.
    pub fn is_excluded(&self, path: &str) -> bool {
        if self.retain_all {
            return true;
        }
        let trimmed = path.trim_end_matches('\\');
        for row in &self.patterns {
            if folded_eq(trimmed, &row.root) || folded_prefix(path, &row.prefix) {
                return true;
            }
            if row.has_wildcard && wildcard_matches_self_or_parent(&row.pattern, trimmed) {
                return true;
            }
        }
        false
    }

    /// The rows built from the patterns, including canonical
    /// aliases. Exposed for tests and diagnostics.
    pub fn patterns(&self) -> &[ExclusionPattern] {
        &self.patterns
    }

    fn build_with(
        inputs: Vec<PatternInput>,
        retain_all: bool,
        unreadable_line: Option<usize>,
    ) -> Self {
        build_with_resolver(inputs, retain_all, unreadable_line, &|root| {
            canonical_root(root)
        })
    }
}

fn make_row(pattern: &str) -> ExclusionPattern {
    let root = pattern.trim_end_matches('\\').to_owned();
    ExclusionPattern {
        pattern: pattern.to_owned(),
        prefix: format!("{root}\\"),
        has_wildcard: has_wildcard(pattern),
        root,
    }
}

fn has_wildcard(pattern: &str) -> bool {
    pattern.chars().any(|c| matches!(c, '*' | '?' | '[' | '`'))
}

/// The final spelling of a literal exclusion root, when it
/// exists and resolves. `Ok(None)` when the root does not exist;
/// `Err(())` when it exists but its final path cannot be read
/// (or the spelling cannot be resolved at all), so the caller
/// treats the whole list as unreadable instead of trusting a
/// spelling it cannot see through.
fn canonical_root(root: &str) -> Result<Option<String>, ()> {
    let trimmed = root.trim_end_matches('\\');
    if trimmed.is_empty() {
        return Ok(None);
    }
    match platform::final_path(trimmed) {
        Ok(platform::final_path::ResolvedPath::Resolved(resolved)) => {
            Ok(Some(resolved.trim_end_matches('\\').to_owned()))
        }
        Ok(platform::final_path::ResolvedPath::NotFound) => Ok(None),
        Ok(platform::final_path::ResolvedPath::Unresolvable) | Err(_) => Err(()),
    }
}

fn folded_eq(a: &str, b: &str) -> bool {
    fold_case(a) == fold_case(b)
}

fn folded_prefix(path: &str, prefix: &str) -> bool {
    fold_case(path).starts_with(&fold_case(prefix))
}

/// Whether `pattern` matches `path` itself or any of its
/// parents, down to the drive root: a wildcard exclusion
/// covers everything below what it matches. Literal patterns
/// already cover their descendants through the prefix test.
fn wildcard_matches_self_or_parent(pattern: &str, path: &str) -> bool {
    if wildcard_match(pattern, path) {
        return true;
    }
    // Ancestors are the prefixes ending at each separator:
    // `D:\a\b` gives `D:\` (drive root, separator kept) and
    // `D:\a` (separator dropped, so a pattern ending in a
    // segment name can match it).
    for (index, ch) in path.char_indices() {
        if ch == '\\' && index >= 2 {
            let ancestor = if index == 2 {
                &path[..=index]
            } else {
                &path[..index]
            };
            if wildcard_match(pattern, ancestor) {
                return true;
            }
        }
    }
    false
}
