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
//! Matching judges the literal spelling before wildcard syntax,
//! so a copied path containing real brackets is protected. A
//! literal (non-wildcard) root that exists is also added in its
//! final spelling, so a candidate reached through the junction
//! itself or through its target is excluded either way.
//!
//! This step builds exclusions only: nothing here deletes or
//! recycles anything, and the delete/recycle door that calls
//! these checks arrives later.

use crate::lexical::fold_case;
use crate::locations::SystemLocations;
use std::path::Path;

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

fn location_value(var: &str, locations: &SystemLocations) -> Option<String> {
    let value = match var {
        "SYSTEMROOT" => &locations.system_root,
        "WINDIR" => &locations.windir,
        "ProgramFiles" => &locations.program_files,
        "ProgramFiles(x86)" => &locations.program_files_x86,
        "ProgramData" => &locations.program_data,
        "USERPROFILE" => &locations.user_profile,
        "LOCALAPPDATA" => &locations.local_appdata,
        "APPDATA" => &locations.appdata,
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

/// The exclusion state read once for a run or a tree walk.
/// [`retain_all`] is set only when a user file existed but could
/// not be read; then every path is excluded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExclusionState {
    retain_all: bool,
    patterns: Vec<ExclusionPattern>,
}

impl ExclusionState {
    /// Load the defaults for `locations`, then the user patterns
    /// from `file`. A missing file adds nothing. A file that
    /// exists but cannot be read, or is not a recognised text
    /// encoding, sets `retain_all`: the defaults are still
    /// present, but every path is excluded.
    pub fn load(file: &Path, locations: &SystemLocations) -> Self {
        let mut patterns = default_exclusion_patterns(locations);
        let mut retain_all = false;
        match std::fs::read(file) {
            Ok(bytes) => match decode_user_text(&bytes) {
                Some(text) => {
                    for line in split_lines(&text) {
                        let line = line.trim();
                        if line.is_empty() || line.starts_with('#') {
                            continue;
                        }
                        patterns.push(line.to_owned());
                        let expanded = expand_env_vars(line, locations);
                        if expanded != line {
                            patterns.push(expanded);
                        }
                    }
                }
                None => retain_all = true,
            },
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => retain_all = true,
        }
        Self::build(patterns, retain_all)
    }

    /// Build a state from patterns already expanded, with no
    /// `retain_all`. Literal roots that exist are canonicalised,
    /// as in [`ExclusionState::load`].
    pub fn from_patterns(patterns: Vec<String>) -> Self {
        Self::build(patterns, false)
    }

    /// Whether an existing user file could not be read. When
    /// true, [`is_excluded`](Self::is_excluded) is true for
    /// every path and nothing may be deleted.
    pub fn retain_all(&self) -> bool {
        self.retain_all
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
            if row.has_wildcard && wildcard_match(&row.pattern, path) {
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

    fn build(patterns: Vec<String>, retain_all: bool) -> Self {
        let mut rows: Vec<ExclusionPattern> = Vec::new();
        for pattern in patterns {
            if pattern.trim_end_matches('\\').is_empty() {
                continue;
            }
            rows.push(make_row(&pattern));
            if !has_wildcard(&pattern)
                && let Some(canonical) = canonical_root(&pattern)
                && !folded_eq(&canonical, pattern.trim_end_matches('\\'))
            {
                rows.push(make_row(&canonical));
            }
        }
        Self {
            retain_all,
            patterns: rows,
        }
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
/// exists and resolves. A root that is missing or cannot be
/// resolved contributes only its written spelling.
fn canonical_root(root: &str) -> Option<String> {
    let trimmed = root.trim_end_matches('\\');
    if trimmed.is_empty() {
        return None;
    }
    match platform::final_path(trimmed) {
        Ok(platform::final_path::ResolvedPath::Resolved(resolved)) => {
            Some(resolved.trim_end_matches('\\').to_owned())
        }
        _ => None,
    }
}

fn folded_eq(a: &str, b: &str) -> bool {
    fold_case(a) == fold_case(b)
}

fn folded_prefix(path: &str, prefix: &str) -> bool {
    fold_case(path).starts_with(&fold_case(prefix))
}

/// Expand `%NAME%` references from `locations`, as Mole's
/// `[Environment]::ExpandEnvironmentVariables` does for the
/// variables it knows. An unknown name, or a `%` with no closing
/// `%`, is left as written. An empty name (`%%`) yields one
/// literal `%`.
fn expand_env_vars(text: &str, locations: &SystemLocations) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('%') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        match after.find('%') {
            Some(close) if close > 0 => {
                let name = &after[..close];
                match location_value(name, locations) {
                    Some(value) => out.push_str(&value),
                    None => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[close + 1..];
            }
            Some(_) => {
                out.push('%');
                rest = &after[1..];
            }
            None => {
                out.push('%');
                out.push_str(after);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// Decode a hand-edited user text file: a UTF-16 BOM (either
/// endianness) or strict UTF-8, with the BOM stripped. Returns
/// `None` for anything else, including a NUL byte in a
/// BOM-less file, so the caller retains everything rather
/// than judging a garbled reading.
fn decode_user_text(bytes: &[u8]) -> Option<String> {
    if bytes.len() >= 2 && bytes[0] == 0xFF && bytes[1] == 0xFE {
        return decode_utf16(&bytes[2..], true);
    }
    if bytes.len() >= 2 && bytes[0] == 0xFE && bytes[1] == 0xFF {
        return decode_utf16(&bytes[2..], false);
    }
    if bytes.contains(&0) {
        return None;
    }
    let text = std::str::from_utf8(bytes).ok()?;
    Some(text.strip_prefix('\u{FEFF}').unwrap_or(text).to_owned())
}

fn decode_utf16(bytes: &[u8], little_endian: bool) -> Option<String> {
    if bytes.len() % 2 != 0 {
        return None;
    }
    let mut units = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        units.push(if little_endian {
            u16::from_le_bytes([pair[0], pair[1]])
        } else {
            u16::from_be_bytes([pair[0], pair[1]])
        });
    }
    String::from_utf16(&units).ok()
}

/// Split on CRLF, LF and lone CR, as Mole's line reader does.
fn split_lines(text: &str) -> Vec<&str> {
    text.split(['\r', '\n']).collect()
}

/// PowerShell `-like` matching, case-folded: `*` any sequence
/// (including backslashes), `?` any single character, `[...]` a
/// class with `a-z` ranges and a leading `!` negating it, and a
/// backtick escaping the next character. An unclosed `[` is a
/// literal `[`, so a malformed pattern still matches deterministically.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let tokens = tokenize(pattern);
    let chars: Vec<char> = fold_case(text).chars().collect();
    // Dynamic programming over tokens x characters: dp[i][j]
    // means tokens[..i] match chars[..j].
    let mut dp = vec![vec![false; chars.len() + 1]; tokens.len() + 1];
    dp[0][0] = true;
    for i in 1..=tokens.len() {
        dp[i][0] = dp[i - 1][0] && matches!(tokens[i - 1], Token::AnySequence);
    }
    for i in 1..=tokens.len() {
        for j in 1..=chars.len() {
            dp[i][j] = match &tokens[i - 1] {
                Token::AnySequence => dp[i - 1][j] || dp[i][j - 1],
                Token::AnyChar => dp[i - 1][j - 1],
                Token::Literal(c) => dp[i - 1][j - 1] && *c == chars[j - 1],
                Token::Class { negated, ranges } => {
                    dp[i - 1][j - 1]
                        && ((*negated)
                            != ranges
                                .iter()
                                .any(|(lo, hi)| *lo <= chars[j - 1] && chars[j - 1] <= *hi))
                }
            };
        }
    }
    dp[tokens.len()][chars.len()]
}

enum Token {
    AnySequence,
    AnyChar,
    Literal(char),
    Class {
        negated: bool,
        ranges: Vec<(char, char)>,
    },
}

fn tokenize(pattern: &str) -> Vec<Token> {
    let chars: Vec<char> = fold_case(pattern).chars().collect();
    let mut tokens = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '*' => {
                tokens.push(Token::AnySequence);
                i += 1;
            }
            '?' => {
                tokens.push(Token::AnyChar);
                i += 1;
            }
            '`' if i + 1 < chars.len() => {
                tokens.push(Token::Literal(chars[i + 1]));
                i += 2;
            }
            '`' => {
                tokens.push(Token::Literal('`'));
                i += 1;
            }
            '[' => match parse_class(&chars, i) {
                Some((token, next)) => {
                    tokens.push(token);
                    i = next;
                }
                None => {
                    tokens.push(Token::Literal('['));
                    i += 1;
                }
            },
            c => {
                tokens.push(Token::Literal(c));
                i += 1;
            }
        }
    }
    tokens
}

/// Parse a `[...]` class starting at `start`. Returns the token
/// and the index just past the closing `]`, or `None` when the
/// class is never closed.
fn parse_class(chars: &[char], start: usize) -> Option<(Token, usize)> {
    let mut i = start + 1;
    let mut negated = false;
    if i < chars.len() && chars[i] == '!' {
        negated = true;
        i += 1;
    }
    let mut ranges: Vec<(char, char)> = Vec::new();
    let mut first = true;
    while i < chars.len() {
        if chars[i] == ']' && !first {
            return Some((Token::Class { negated, ranges }, i + 1));
        }
        first = false;
        let lo = chars[i];
        if i + 2 < chars.len() && chars[i + 1] == '-' && chars[i + 2] != ']' {
            ranges.push((lo, chars[i + 2]));
            i += 3;
        } else {
            ranges.push((lo, lo));
            i += 1;
        }
    }
    None
}
