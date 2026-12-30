//! Environment expansion and pre-use normalisation for
//! exclusion lines. Both are pure string work except
//! `EnvLookup::from_process`, which snapshots the process
//! environment once per load. The licence and reference notes
//! live in the module doc of `[crate::exclusions]`.

use crate::exclusions::location_value;
use crate::lexical::fold_case;
use crate::locations::SystemLocations;

/// Where `%NAME%` values come from for one load: the known
/// [`SystemLocations`] plus either a snapshot of the process
/// environment (known locations first, as in
/// [`ExclusionState::load`]) or caller-supplied values
/// (supplied values first, as in
/// [`ExclusionState::load_with_env`]). Name matching folds
/// every letter, so `%LocalAppData%` and `%LOCALAPPDATA%` are
/// the same variable.
pub(crate) struct EnvLookup {
    locations: SystemLocations,
    custom: Vec<(String, String)>,
    custom_first: bool,
}

impl EnvLookup {
    pub(crate) fn from_process(locations: &SystemLocations) -> Self {
        let custom = std::env::vars_os()
            .filter_map(|(name, value)| Some((name.into_string().ok()?, value.into_string().ok()?)))
            .collect();
        Self {
            locations: locations.clone(),
            custom,
            custom_first: false,
        }
    }

    pub(crate) fn from_supplied(locations: &SystemLocations, env: &[(&str, &str)]) -> Self {
        Self {
            locations: locations.clone(),
            custom: env
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            custom_first: true,
        }
    }

    fn lookup(&self, name: &str) -> Option<String> {
        if self.custom_first {
            if let Some(value) = self.custom_lookup(name) {
                return Some(value);
            }
            return location_value(name, &self.locations);
        }
        location_value(name, &self.locations).or_else(|| self.custom_lookup(name))
    }

    fn custom_lookup(&self, name: &str) -> Option<String> {
        self.custom
            .iter()
            .find(|(candidate, _)| fold_case(candidate) == fold_case(name))
            .filter(|(_, value)| !value.trim().is_empty())
            .map(|(_, value)| value.clone())
    }
}

/// Prepare one user line before use: strip surrounding quotes,
/// expand every `%NAME%`, strip quotes again, and normalize
/// the spelling. `Err(())` when the line still has an unknown
/// variable, is not a full path, or cannot be used; the caller
/// then treats the whole list as unreadable.
pub(crate) fn prepare_user_line(line: &str, lookup: &EnvLookup) -> Result<String, ()> {
    let expanded = expand_env_vars(strip_surrounding_quotes(line), lookup)?;
    normalize_exclusion_pattern(strip_surrounding_quotes(&expanded))
}

/// Strip one pair of surrounding double quotes, when the line
/// both starts and ends with one.
fn strip_surrounding_quotes(text: &str) -> &str {
    if text.len() >= 2 && text.starts_with('"') && text.ends_with('"') {
        &text[1..text.len() - 1]
    } else {
        text
    }
}

/// Expand every `%NAME%` in `text` through `lookup`, as Mole's
/// `[Environment]::ExpandEnvironmentVariables` does, except
/// that an unknown name, a `%` with no closing `%`, or an
/// empty name (`%%`) is an error: the line is unreadable, never
/// left half-expanded. Expanded values are not re-scanned.
fn expand_env_vars(text: &str, lookup: &EnvLookup) -> Result<String, ()> {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find('%') {
        out.push_str(&rest[..open]);
        let after = &rest[open + 1..];
        let Some(close) = after.find('%') else {
            return Err(());
        };
        if close == 0 {
            return Err(());
        }
        let value = lookup.lookup(&after[..close]).ok_or(())?;
        out.push_str(&value);
        rest = &after[close + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

/// Normalize an expanded pattern before use: `/` becomes `\`,
/// a `\\?\` (or `\\.\` / `\??\`) device prefix is removed, and
/// `.` and `..` segments are resolved. `Err(())` when the
/// result is not a full drive-letter path with at least one
/// folder below the root: relative, drive-relative, network,
/// alternate-data-stream, NUL- or `%`-bearing spellings, a drive
/// root alone, and a `..` that escapes the drive root all
/// count as unusable. Wildcard characters are ordinary
/// segment characters here and survive untouched.
pub(crate) fn normalize_exclusion_pattern(text: &str) -> Result<String, ()> {
    if text.contains('\0') || text.contains('%') {
        return Err(());
    }
    let slashed = text.replace('/', "\\");
    let body = strip_device_prefix(&slashed).ok_or(())?;
    let mut segments = body.split('\\');
    let drive = segments.next().ok_or(())?;
    let drive_bytes = drive.as_bytes();
    if drive_bytes.len() != 2 || !drive_bytes[0].is_ascii_alphabetic() || drive_bytes[1] != b':' {
        return Err(());
    }
    let mut parts: Vec<&str> = Vec::new();
    for segment in segments {
        match segment {
            "" | "." => {}
            ".." => {
                if parts.pop().is_none() {
                    return Err(());
                }
            }
            segment if segment.contains(':') => return Err(()),
            segment => parts.push(segment),
        }
    }
    if parts.is_empty() {
        return Err(());
    }
    Ok(format!("{drive}\\{}", parts.join("\\")))
}

/// Strip a device prefix (`\\?\`, `\\.\` or `\??\`), comparing
/// ASCII case-insensitively. `None` when the text is a bare
/// prefix with nothing after it.
fn strip_device_prefix(text: &str) -> Option<&str> {
    for prefix in [r"\\?\", r"\\.\", r"\??\"] {
        if let Some(rest) = strip_prefix_ci(text, prefix) {
            return if rest.is_empty() { None } else { Some(rest) };
        }
    }
    Some(text)
}

fn strip_prefix_ci<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) {
        text.get(prefix.len()..)
    } else {
        None
    }
}
