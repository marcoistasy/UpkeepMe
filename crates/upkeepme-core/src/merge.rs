//! Duplicate merging: pure code over [`App`], no Windows
//! calls.
//!
//! Behaviour ports, in the order the factories run them.
//! Within the registry list, Mole's `Merge-InstalledApps`
//! in `ref/mole/bin/uninstall.ps1` (GPL-3.0): merge when
//! folder and name match, when the uninstall command
//! matches, or when name, version and publisher all
//! match; the richer entry wins (4 points for an install
//! folder, 2 for a checked size). Between lists, BCU's
//! `ApplicationEntryTools.AreEntriesRelated` and
//! `ApplicationUninstallerFactory.MergeResults` in
//! `ref/bcu/source/UninstallTools/Factory/` (Apache-2.0):
//! the scoring table below, best score of 1 or more is a
//! match. Mole's extra rule comes before any score: two
//! entries that both have an install folder, and whose
//! folders differ, never merge.
//!
//! Merging fills missing details only and never overwrites
//! a known one; every registry key and package name from
//! both entries is kept, a merged entry is protected
//! if either one was. When both entries are hidden (a
//! system component or an update), the result stays
//! hidden and keeps both flags; when one is visible, a
//! visible entry is always the one kept, whatever its
//! richness, and both flags clear. An unregistered
//! folder never replaces the entry it merges into: the
//! registered entry (or Store app) keeps its ID, source
//! and flags, and the folder only fills missing details.
//! Both merge functions sort their
//! input by a canonical key (id, name, folder) and return
//! their result in that order, so the result does not
//! depend on the order entries were read in. Unregistered
//! folders are merged last by the caller, through
//! [`merge_into_base`], as BCU merges drive results last.
//!
//! One BCU input is not carried by [`App`], so its row
//! can never fire here and is kept as a no-op with the
//! same fail/unsure/success values: `InstallSource` (the
//! row is guarded on it, so BCU skips it too). A
//! factory-set `RatingId` is carried on [`App`] and
//! [`rating_id`] uses it before the registry key name.
//! The uninstaller directory used by the
//! orphan rules is derived from the uninstall command.
//!
//! How [`merge_pair`] treats every field of [`App`]
//! (the two merge functions only choose which entry is
//! the kept one; the field rules below are all here):
//!
//! | Field | Treatment |
//! |---|---|
//! | `id` | The kept entry's; never changed by `merge_pair`. Between lists, a visible entry that takes over a hidden one keeps the hidden one's ID, so a row never changes its ID. |
//! | `name`, `publisher`, `version`, `size`, `install_date`, `install_folder`, `icon_source`, `web_link` | Filled only when the kept entry is `Unknown` and the donor is known. |
//! | `uninstall_command`, `quiet_command`, `modify_command`, `uninstaller_type` | Move as one set, only when the kept entry has no uninstall command at all. |
//! | `source` | The kept entry's; never changed. |
//! | `architecture` | Replaced only when the kept entry is `Unknown` and the donor is not. |
//! | `rating_id` | Taken from the donor only when the kept entry has none. |
//! | `is_update`, `system_component` | If exactly one entry is an unregistered folder, the other entry's flags are kept. If both are hidden, both flags are ORed. Otherwise both flags survive only if both entries had them (AND), so a visible entry clears them. |
//! | `protected` | OR: set if either entry had it. |
//! | `protected_never_unlock` | OR: set if either entry had it, so a locked Store package stays locked. |
//! | `external_content_unknown` | OR: stays "cannot tell" if either entry was unknown (see the note in `merge_pair`). |
//! | `not_registered` | AND: set only when both entries are folders. |
//! | `current_user_only` | AND: set only when both entries are current-user only. |
//! | `registry_keys`, `package_names` | Union, de-duplicated, kept entry first. |

use crate::app::{App, AppArchitecture, KnownOrUnknown};
use crate::sift4::simplest_distance;
use std::time::{SystemTime, UNIX_EPOCH};

/// The whole segments of a path, ignoring separators, quotes
/// and Unicode spaces at either end.
fn path_segments(path: &str) -> impl Iterator<Item = &str> + '_ {
    path.trim_matches(is_path_trim_char)
        .split(['\\', '/'])
        .filter(|segment| !segment.is_empty())
}

/// The whole segments of a path, ignoring separators, quotes
/// and spaces at either end (for `path_is_at_or_below`).
fn path_segments_plain(path: &str) -> impl Iterator<Item = &str> + '_ {
    path.trim_matches(|c| matches!(c, '\\' | '/' | '"' | ' '))
        .split(['\\', '/'])
        .filter(|segment| !segment.is_empty())
}

/// BCU's `PathTools.PathsEqual`: both present and non-empty,
/// trimmed of separators, quotes and Unicode spaces at
/// either end, then compared case-insensitively, segment
/// by segment, so `C:/Apps/Acme/` and `C:\Apps\Acme` are
/// the same folder. Two empty paths are not equal, and a
/// path with no segment (`C:\` alone) is not equal to
/// anything by segment alone; see the drive-root guard in
/// [`score_with_names`].
pub fn paths_equal(a: Option<&str>, b: Option<&str>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    if a.is_empty() || b.is_empty() {
        return false;
    }
    let (mut a, mut b) = (path_segments(a), path_segments(b));
    let mut any = false;
    loop {
        match (a.next(), b.next()) {
            (Some(a), Some(b)) => {
                any = true;
                if !segments_equal(a, b) {
                    return false;
                }
            }
            (None, None) => return any,
            _ => return false,
        }
    }
}

fn segments_equal(a: &str, b: &str) -> bool {
    if a.is_ascii() && b.is_ascii() {
        a.eq_ignore_ascii_case(b)
    } else {
        a.to_lowercase() == b.to_lowercase()
    }
}

fn is_path_trim_char(c: char) -> bool {
    matches!(
        c,
        '\\' | '/' | '"' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200a}' | '\u{202f}' | '\u{205f}' | '\u{3000}'
    )
}

/// A known, non-empty text value, as BCU's `!IsNullOrEmpty`
/// checks see it.
fn present(value: &KnownOrUnknown<String>) -> Option<&str> {
    value
        .as_known()
        .filter(|text| !text.is_empty())
        .map(|text| text.as_str())
}

/// BCU's `RatingId`: the factory-set value when the
/// entry carries one (Steam, Scoop, Chocolatey,
/// Windows Features), else the registry key name
/// when the entry has a key (BCU's fallback),
/// otherwise the package name up to its first `_`
/// (BCU's `StoreAppFactory`).
fn rating_id(app: &App) -> Option<&str> {
    if let Some(rating_id) = app.rating_id.as_deref()
        && !rating_id.is_empty()
    {
        return Some(rating_id);
    }
    if let Some(key) = app.registry_keys.first() {
        return (!key.subkey.is_empty()).then_some(key.subkey.as_str());
    }
    app.package_names
        .first()
        .and_then(|package| package.split('_').next())
        .filter(|prefix| !prefix.is_empty())
}

/// The full directory of the uninstaller named by
/// `command`, as BCU's `UninstallerLocation` derives
/// it from the parsed file name. An unquoted path with
/// spaces (`C:\Games\Foo Bar\un.exe`) is taken whole:
/// a word after a space joins the path only when it
/// continues it with a separator, so a switch such as
/// `/S` ends the path.
pub fn uninstaller_directory(command: Option<&str>) -> Option<String> {
    let file = uninstaller_file(command?);
    let cut = file.rfind(['\\', '/'])?;
    (cut > 0).then(|| file[..cut].to_owned())
}

/// The program `command` starts, without its switches. Read
/// as [`uninstaller_directory`] describes.
pub fn uninstaller_file(command: &str) -> String {
    let command = command.trim();
    if let Some(rest) = command.strip_prefix('"') {
        rest.split('"').next().unwrap_or("").to_owned()
    } else {
        let mut words = command.split_whitespace();
        let mut file = words.next().unwrap_or("").to_owned();
        for word in words {
            if word.starts_with(['/', '-']) || is_drive_start_word(word) {
                break;
            }
            if word.contains(['\\', '/']) {
                file.push(' ');
                file.push_str(word);
            } else {
                break;
            }
        }
        file
    }
}

fn is_drive_start_word(word: &str) -> bool {
    let mut chars = word.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic())
        && chars.next() == Some(':')
        && chars.next().is_some_and(|next| matches!(next, '\\' | '/'))
}

/// Whether `path` is `prefix` itself or below it, comparing
/// whole segments case-insensitively: `C:\Games\Foo` is
/// at or below `C:\Games`, but not below `C:\Games\Foobar`
/// or above it. BCU's substring `Contains`/`StartsWith`
/// checks do not do this; see `docs/PARITY.md`.
fn path_is_at_or_below(path: &str, prefix: &str) -> bool {
    let (mut path, mut prefix) = (path_segments_plain(path), path_segments_plain(prefix));
    let mut any = false;
    loop {
        match (prefix.next(), path.next()) {
            (Some(prefix), Some(path)) => {
                any = true;
                if !segments_equal(prefix, path) {
                    return false;
                }
            }
            (None, _) => return any,
            (Some(_), None) => return false,
        }
    }
}

/// Whether `command` names `folder` as a whole path part:
/// the folder appears in the command, followed by a
/// separator, quote or whitespace, never by another
/// name character, so `C:\Games\Foo` does not occur in
/// `C:\Games\Foobar\un.exe`.
fn command_contains_folder(command: &str, folder: &str) -> bool {
    let command = command.to_lowercase();
    let folder = folder
        .trim_matches(|c| matches!(c, '\\' | '/' | '"' | ' '))
        .to_lowercase();
    if folder.is_empty() {
        return false;
    }
    let mut start = 0;
    while let Some(offset) = command[start..].find(&folder) {
        let at = start + offset;
        let before_ok = at == 0
            || matches!(
                command[..at].chars().last(),
                Some('"') | Some(' ') | Some('\t') | Some('=') | Some('(') | Some(';')
            );
        let after = command[at + folder.len()..].chars().next();
        let after_ok = matches!(
            after,
            None | Some('\\') | Some('/') | Some('"') | Some(' ') | Some('\t') | Some(',')
        );
        if before_ok && after_ok {
            return true;
        }
        start = at + 1;
    }
    false
}

/// BCU's `CompareDates`: `None` (unsure) when either date
/// is unknown or the dates are more than 40 hours apart;
/// `true` within one hour; otherwise `None` when either
/// date is at midnight (no time part to compare), else
/// `false`. Dates are absolute times here, so the
/// one-hour test is the same; the midnight test uses the
/// UTC time of day.
fn compare_dates(a: Option<SystemTime>, b: Option<SystemTime>) -> Option<bool> {
    let (Some(a), Some(b)) = (a, b) else {
        return None;
    };
    let diff_secs = (epoch_seconds(a) - epoch_seconds(b)).unsigned_abs();
    let diff_hours = diff_secs as f64 / 3600.0;
    if diff_hours > 40.0 {
        return None;
    }
    if diff_hours <= 1.0 {
        return Some(true);
    }
    if epoch_seconds(a).rem_euclid(86400) < 1 || epoch_seconds(b).rem_euclid(86400) < 1 {
        return None;
    }
    Some(diff_hours <= 1.0)
}

fn epoch_seconds(when: SystemTime) -> i64 {
    match when.duration_since(UNIX_EPOCH) {
        Ok(duration) => i64::try_from(duration.as_secs()).unwrap_or(i64::MAX),
        Err(before) => i64::try_from(before.duration().as_secs()).map_or(i64::MIN, |s| -s),
    }
}

/// BCU's `CompareStrings`: `None` when either side is
/// missing or shorter than 5 characters (4 when relaxed);
/// a relaxed prefix match wins; otherwise the Sift4
/// distance must be 0 or less than one sixth of the
/// first string's length.
fn compare_strings(
    a: Option<&str>,
    b: Option<&str>,
    relax_match_requirement: bool,
) -> Option<bool> {
    let (Some(a), Some(b)) = (a, b) else {
        return None;
    };
    let requirement = if relax_match_requirement { 4 } else { 5 };
    if a.chars().count() < requirement || b.chars().count() < requirement {
        return None;
    }
    if relax_match_requirement && (a.starts_with(b) || b.starts_with(a)) {
        return Some(true);
    }
    let distance = simplest_distance(a, b);
    Some(distance == 0 || distance < a.chars().count() / 6)
}

fn add_score(score: &mut i32, fail: i32, unsure: i32, success: i32, test: Option<bool>) {
    *score += match test {
        Some(true) => success,
        Some(false) => fail,
        None => unsure,
    };
}

fn trimmed_name(app: &App) -> Option<String> {
    present(&app.name).map(strip_string_from_version_number)
}

/// BCU's `AreEntriesRelated`, with Mole's folder veto
/// before any score. `None` means the two entries must
/// never merge; `Some(score)` is the BCU score, where 1
/// or more is a match. Rows, in BCU order, as
/// fail / unsure / success:
///
/// | Test | Fail | Unsure | Success |
/// |---|---|---|---|
/// | RatingId equal | -5 | 0 | +10 |
/// | base folder contains other's folder | -8 | 0 | -3 |
/// | 64-bit equal | -5 | 0 | +3 |
/// | install dates | -3 | -1 | +5 |
/// | version (relaxed) | -2 | 0 | +5 |
/// | publisher | -5 | 0 | +5 |
/// | InstallSource contains other's folder | 0 | 0 | +5 |
/// | display name | -5 | -2 | +8 |
/// | trimmed display name | -5 | -2 | +8 |
/// | name (or trimmed) vs other's folder name | -2 | -2 | +5 |
///
/// The 100 short-circuits (equal folders, equal uninstall
/// commands, and the two orphan rules) come first, as in
/// BCU, after the veto.
pub fn related_score(base: &App, other: &App) -> Option<i32> {
    let (base_trimmed, other_trimmed) = (trimmed_name(base), trimmed_name(other));
    score_with_names(
        base,
        base_trimmed.as_deref(),
        other,
        other_trimmed.as_deref(),
    )
}

/// [`related_score`] with both trimmed names worked out
/// beforehand. Trimming is the slowest part of a
/// comparison, so a merge does it once per entry, not once
/// per pair.
fn score_with_names(
    base: &App,
    base_trimmed: Option<&str>,
    other: &App,
    other_trimmed: Option<&str>,
) -> Option<i32> {
    let base_folder = present(&base.install_folder);
    let other_folder = present(&other.install_folder);
    if let (Some(base_folder), Some(other_folder)) = (base_folder, other_folder)
        && !paths_equal(Some(base_folder), Some(other_folder))
    {
        return None;
    }
    if paths_equal(base_folder, other_folder)
        // A drive root alone (`C:\`) names no app: two
        // different apps can both report it. Only a folder
        // below the drive letter is one app's place.
        && base_folder
            .is_some_and(|folder| folder.split(['\\', '/']).filter(|s| !s.is_empty()).count() > 1)
    {
        return Some(100);
    }
    let base_command = present(&base.uninstall_command);
    if let Some(base_command) = base_command
        && paths_equal(Some(base_command), present(&other.uninstall_command))
    {
        return Some(100);
    }
    if other.not_registered
        && let (Some(base_command), Some(other_folder)) = (base_command, other_folder)
        && command_contains_folder(base_command, other_folder)
    {
        return Some(100);
    }
    if other.not_registered
        && let (Some(directory), Some(other_folder)) =
            (uninstaller_directory(base_command), other_folder)
        && path_is_at_or_below(&directory, other_folder)
    {
        return Some(100);
    }

    let mut score: i32 = 0;
    let (base_rating, other_rating) = (rating_id(base), rating_id(other));
    if let (Some(base_rating), Some(other_rating)) = (base_rating, other_rating) {
        add_score(&mut score, -5, 0, 10, Some(base_rating == other_rating));
    }
    if let (Some(base_folder), Some(other_folder)) = (base_folder, other_folder) {
        add_score(
            &mut score,
            -8,
            0,
            -3,
            Some(path_is_at_or_below(base_folder, other_folder)),
        );
    }
    let architecture = match (&base.architecture, &other.architecture) {
        (AppArchitecture::Unknown { .. }, _) | (_, AppArchitecture::Unknown { .. }) => None,
        (a, b) => Some(a == b),
    };
    add_score(&mut score, -5, 0, 3, architecture);
    add_score(
        &mut score,
        -3,
        -1,
        5,
        compare_dates(
            base.install_date.as_known().copied(),
            other.install_date.as_known().copied(),
        ),
    );
    add_score(
        &mut score,
        -2,
        0,
        5,
        compare_strings(present(&base.version), present(&other.version), true),
    );
    add_score(
        &mut score,
        -5,
        0,
        5,
        compare_strings(present(&base.publisher), present(&other.publisher), false),
    );
    // InstallSource row: App has no InstallSource, so
    // BCU's guard never fires and the score is unchanged
    // (fail 0, unsure 0, success 5).
    let name_similarity = compare_strings(present(&base.name), present(&other.name), false);
    add_score(&mut score, -5, -2, 8, name_similarity);
    if name_similarity.is_none_or(|similar| !similar) {
        add_score(
            &mut score,
            -5,
            -2,
            8,
            compare_strings(base_trimmed, other_trimmed, false),
        );
    }
    let base_text = base_trimmed
        .filter(|trimmed| trimmed.chars().count() >= 5)
        .or_else(|| present(&base.name));
    let folder_name = other_folder.and_then(|folder| {
        let name = folder.rsplit(['\\', '/']).next().unwrap_or("");
        (!name.is_empty()).then(|| name.to_owned())
    });
    add_score(
        &mut score,
        -2,
        -2,
        5,
        compare_strings(base_text, folder_name.as_deref(), false),
    );
    Some(score)
}

/// Whether two entries are related enough to merge:
/// a score of 1 or more, as in BCU's `MergeResults`.
pub fn are_related(base: &App, other: &App) -> bool {
    related_score(base, other).is_some_and(|score| score >= 1)
}

/// BCU's `StringTools.StripStringFromVersionNumber`:
/// strips a trailing version number (and a bracketed
/// suffix, a trailing `v`, `Application`/`Helper`/`CE`)
/// until nothing more comes off. `"MyApp 1.023.1"` becomes
/// `"MyApp"`.
pub fn strip_string_from_version_number(input: &str) -> String {
    let mut input = input.to_owned();
    loop {
        let previous_len = input.len();
        input = input.trim().to_owned();
        if input.is_empty() {
            return String::new();
        }
        if input.ends_with(')')
            && let Some(open) = input.rfind('(')
            // `(` is ASCII, so `open` is a char boundary.
            && input.get(..open).is_some_and(|prefix| prefix.chars().count() > 4)
        {
            input = input.get(..open).unwrap_or_default().trim_end().to_owned();
        }
        input = extended_trim_end_any(
            &input,
            &[
                "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", ".", ",", "-", "_",
            ],
        );
        // `get` returns `None` when the cut would split a
        // multi-byte character, instead of panicking.
        if input.len() >= 2
            && input
                .get(input.len() - 2..)
                .is_some_and(|suffix| suffix.eq_ignore_ascii_case(" v"))
        {
            input.truncate(input.len() - 2);
        }
        input = extended_trim_end_any(&input, &["Application", "Helper", " v", " CE"]);
        input = input.trim_end().to_owned();
        if previous_len == input.len() {
            return input;
        }
    }
}

/// BCU's `ExtendedTrimEndAny`: trims whitespace and
/// `,`/`.` at the end, then repeatedly cuts a trailing
/// item (case-insensitive), re-trimming after each cut.
fn extended_trim_end_any(input: &str, trimmers: &[&str]) -> String {
    let mut result = input
        .trim()
        .trim_matches(|c| matches!(c, ',' | '.' | ' '))
        .to_owned();
    loop {
        let mut cut = false;
        for trimmer in trimmers {
            // Every trimmer is ASCII, but the cut must still
            // be checked with `get`: a byte offset into a
            // multi-byte character panics on slicing.
            let Some(suffix) =
                (result.len() >= trimmer.len()).then(|| result.get(result.len() - trimmer.len()..))
            else {
                continue;
            };
            if suffix.is_some_and(|suffix| suffix.eq_ignore_ascii_case(trimmer)) {
                let cut_num = result.len() - trimmer.len();
                if cut_num == 0 {
                    return String::new();
                }
                result = result
                    .get(..cut_num)
                    .unwrap_or_default()
                    .trim()
                    .trim_matches(|c| matches!(c, ',' | '.' | ' '))
                    .to_owned();
                cut = true;
                break;
            }
        }
        if !cut {
            return result;
        }
    }
}

fn same_text(a: &KnownOrUnknown<String>, b: &KnownOrUnknown<String>) -> bool {
    match (present(a), present(b)) {
        (Some(a), Some(b)) => a.trim().eq_ignore_ascii_case(b.trim()),
        _ => false,
    }
}

/// Mole's within-registry match: folder and name, the
/// uninstall command, or name, version and publisher.
/// Two entries with both folders present and different
/// never match; two empty folders or two empty commands
/// are not equal.
pub fn registry_entries_match(a: &App, b: &App) -> bool {
    let a_folder = present(&a.install_folder);
    let b_folder = present(&b.install_folder);
    if let (Some(a_folder), Some(b_folder)) = (a_folder, b_folder)
        && !paths_equal(Some(a_folder), Some(b_folder))
    {
        return false;
    }
    let same_name = same_text(&a.name, &b.name);
    if let (Some(a_folder), Some(b_folder)) = (a_folder, b_folder)
        && paths_equal(Some(a_folder), Some(b_folder))
        && same_name
    {
        return true;
    }
    if same_text(&a.uninstall_command, &b.uninstall_command) {
        return true;
    }
    same_name && same_text(&a.version, &b.version) && same_text(&a.publisher, &b.publisher)
}

/// Mole's richness: 4 points for an install folder, 2
/// for a checked size. A known size stands in for
/// Mole's `SizeChecked` (the registry value passed the
/// outlier check or was measured); [`App`] carries no
/// separate checked flag.
fn richness(app: &App) -> i32 {
    i32::from(present(&app.install_folder).is_some()) * 4 + i32::from(app.size.is_known()) * 2
}

fn fill<T: Clone>(target: &mut KnownOrUnknown<T>, donor: &KnownOrUnknown<T>) {
    if !target.is_known() && donor.is_known() {
        *target = donor.clone();
    }
}

/// Whether an entry is hidden in Mole's sense: a system
/// component or an update.
fn is_hidden(app: &App) -> bool {
    app.system_component || app.is_update
}

/// Merge `donor` into `base`, filling missing details
/// only. Never overwrites a known value; keeps every
/// registry key and package name from both; protected is
/// set if either entry had it. When exactly one entry is
/// an unregistered folder, the other entry's system
/// component and update flags are kept as they were;
/// when both are hidden, both flags are kept (either
/// entry's); otherwise both flags survive only if both
/// entries had them, so a visible entry clears them.
fn merge_pair(base: &mut App, donor: &App) {
    fill(&mut base.name, &donor.name);
    fill(&mut base.publisher, &donor.publisher);
    fill(&mut base.version, &donor.version);
    fill(&mut base.size, &donor.size);
    fill(&mut base.install_date, &donor.install_date);
    fill(&mut base.install_folder, &donor.install_folder);
    // The command set (uninstall, quiet and modify
    // commands and the uninstaller type) moves as one,
    // as in BCU's `CopyMissingInformation`: it is taken
    // from the donor only when the kept entry has no
    // uninstall command at all. Taking parts of two sets
    // would pair a command with the wrong type or quiet
    // switch, and an incoming type is ignored when the
    // kept entry can already be uninstalled
    // (`MergeResults`).
    if present(&base.uninstall_command).is_none() {
        base.uninstall_command = donor.uninstall_command.clone();
        base.quiet_command = donor.quiet_command.clone();
        base.modify_command = donor.modify_command.clone();
        base.uninstaller_type = donor.uninstaller_type;
    }
    fill(&mut base.icon_source, &donor.icon_source);
    fill(&mut base.web_link, &donor.web_link);
    if base.rating_id.is_none() {
        base.rating_id = donor.rating_id.clone();
    }
    if matches!(base.architecture, AppArchitecture::Unknown { .. })
        && !matches!(donor.architecture, AppArchitecture::Unknown { .. })
    {
        base.architecture = donor.architecture.clone();
    }
    // Flag rules, judged before `not_registered` is
    // combined below. A folder has no flags of its own,
    // so the registered entry's flags are authoritative
    // when exactly one side is a folder.
    let (base_system, base_update, base_folder) =
        (base.system_component, base.is_update, base.not_registered);
    let (donor_system, donor_update, donor_folder) = (
        donor.system_component,
        donor.is_update,
        donor.not_registered,
    );
    let (is_update, system_component) = if base_folder && !donor_folder {
        (donor_update, donor_system)
    } else if donor_folder && !base_folder {
        (base_update, base_system)
    } else if (base_system || base_update) && (donor_system || donor_update) {
        (base_update || donor_update, base_system || donor_system)
    } else {
        (base_update && donor_update, base_system && donor_system)
    };
    base.is_update = is_update;
    base.system_component = system_component;
    base.protected |= donor.protected;
    // Both Store-only flags are ORs, like `protected`.
    // `protected_never_unlock` must survive any merge
    // or a locked Store package could be unlocked
    // through a duplicate. `external_content_unknown`
    // also stays when either entry was unknown: the
    // other entry's `false` is not evidence about this
    // package's manifest, and most non-Store entries
    // are `false` by construction, so AND would erase
    // the "cannot tell" mark whenever anything merged.
    base.protected_never_unlock |= donor.protected_never_unlock;
    base.external_content_unknown |= donor.external_content_unknown;
    base.not_registered = base.not_registered && donor.not_registered;
    base.current_user_only = base.current_user_only && donor.current_user_only;
    for key in &donor.registry_keys {
        if !base.registry_keys.contains(key) {
            base.registry_keys.push(key.clone());
        }
    }
    for package in &donor.package_names {
        if !base.package_names.contains(package) {
            base.package_names.push(package.clone());
        }
    }
}

fn canonical_key(app: &App) -> (String, String, String) {
    (
        app.id.clone(),
        app.name.as_known().cloned().unwrap_or_default(),
        app.install_folder.as_known().cloned().unwrap_or_default(),
    )
}

fn sort_canonical(apps: &mut [App]) {
    apps.sort_by_key(canonical_key);
}

/// A folder as one key, so the same folder in different
/// spellings (`C:/Apps/Acme/` and `C:\Apps\Acme`) land in
/// the same place. An index key only narrows the search:
/// every candidate is still checked with
/// [`registry_entries_match`] or [`score_with_names`].
fn folder_key(folder: &str) -> String {
    path_segments(folder)
        .map(|segment| segment.to_lowercase())
        .collect::<Vec<_>>()
        .join("\\")
}

/// A command as one key, separators unified.
fn command_key(command: &str) -> String {
    command.trim().replace('/', "\\").to_lowercase()
}

fn index_insert(
    index: &mut std::collections::HashMap<String, Vec<usize>>,
    key: String,
    position: usize,
) {
    index.entry(key).or_default().push(position);
}

fn index_remove(
    index: &mut std::collections::HashMap<String, Vec<usize>>,
    key: &str,
    position: usize,
) {
    if let Some(positions) = index.get_mut(key) {
        positions.retain(|candidate| *candidate != position);
        if positions.is_empty() {
            index.remove(key);
        }
    }
}

/// The registry match keys of one entry, for the index.
/// Text is trimmed as [`same_text`] does: a key that is
/// stricter than the check would hide a match from it.
fn registry_keys(app: &App) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut folder_name = Vec::new();
    if let (Some(folder), Some(name)) = (present(&app.install_folder), present(&app.name)) {
        folder_name.push(format!(
            "{}\u{1}{}",
            folder_key(folder),
            name.trim().to_lowercase()
        ));
    }
    let mut commands = Vec::new();
    if let Some(text) = present(&app.uninstall_command) {
        commands.push(command_key(text));
    }
    let mut triple = Vec::new();
    if let (Some(name), Some(version), Some(publisher)) = (
        present(&app.name),
        present(&app.version),
        present(&app.publisher),
    ) {
        triple.push(format!(
            "{}\u{1}{}\u{1}{}",
            name.trim().to_lowercase(),
            version.trim().to_lowercase(),
            publisher.trim().to_lowercase()
        ));
    }
    (folder_name, commands, triple)
}

/// Merge the registry list with Mole's rules. The richer
/// entry is the representative; the other fills only its
/// missing details. The result is sorted by canonical
/// key, so it does not depend on read order.
///
/// Kept entries are indexed by the three match keys, so
/// each entry checks only the kept entries it can match
/// instead of every one; the check itself, and the
/// order of the kept entries, are unchanged.
pub fn merge_registry_entries(entries: Vec<App>) -> Vec<App> {
    let mut entries = entries;
    sort_canonical(&mut entries);
    let mut kept: Vec<App> = Vec::new();
    let mut by_folder_name: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    let mut by_command: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    let mut by_triple: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    for entry in entries {
        let mut candidate_positions: Vec<usize> = Vec::new();
        let push_candidates = |index: &std::collections::HashMap<String, Vec<usize>>,
                               key: &str,
                               out: &mut Vec<usize>| {
            if let Some(positions) = index.get(key) {
                out.extend(positions.iter().copied());
            }
        };
        let (folder_name, command, triple) = registry_keys(&entry);
        for key in &folder_name {
            push_candidates(&by_folder_name, key, &mut candidate_positions);
        }
        for key in &command {
            push_candidates(&by_command, key, &mut candidate_positions);
        }
        for key in &triple {
            push_candidates(&by_triple, key, &mut candidate_positions);
        }
        candidate_positions.sort_unstable();
        candidate_positions.dedup();
        let position = candidate_positions
            .into_iter()
            .find(|position| registry_entries_match(&kept[*position], &entry));
        if let Some(position) = position {
            // Re-index after the merge: filling in missing
            // details can give the kept entry new match keys.
            let before = registry_keys(&kept[position]);
            for key in &before.0 {
                index_remove(&mut by_folder_name, key, position);
            }
            for key in &before.1 {
                index_remove(&mut by_command, key, position);
            }
            for key in &before.2 {
                index_remove(&mut by_triple, key, position);
            }
            if kept[position].not_registered != entry.not_registered {
                // An unregistered folder never replaces
                // the entry it merges into, and a
                // registered entry always replaces a
                // folder, whatever the hidden flags.
                if kept[position].not_registered {
                    let old = std::mem::replace(&mut kept[position], entry);
                    merge_pair(&mut kept[position], &old);
                } else {
                    merge_pair(&mut kept[position], &entry);
                }
            } else if is_hidden(&kept[position]) != is_hidden(&entry) {
                // A visible entry merging with a system
                // component or update is always kept,
                // whatever its richness.
                if is_hidden(&kept[position]) {
                    let old = std::mem::replace(&mut kept[position], entry);
                    merge_pair(&mut kept[position], &old);
                } else {
                    merge_pair(&mut kept[position], &entry);
                }
            } else if richness(&entry) > richness(&kept[position]) {
                let old = std::mem::replace(&mut kept[position], entry);
                merge_pair(&mut kept[position], &old);
            } else {
                merge_pair(&mut kept[position], &entry);
            }
            let after = registry_keys(&kept[position]);
            for key in &after.0 {
                index_insert(&mut by_folder_name, key.clone(), position);
            }
            for key in &after.1 {
                index_insert(&mut by_command, key.clone(), position);
            }
            for key in &after.2 {
                index_insert(&mut by_triple, key.clone(), position);
            }
        } else {
            let position = kept.len();
            let keys = registry_keys(&entry);
            for key in &keys.0 {
                index_insert(&mut by_folder_name, key.clone(), position);
            }
            for key in &keys.1 {
                index_insert(&mut by_command, key.clone(), position);
            }
            for key in &keys.2 {
                index_insert(&mut by_triple, key.clone(), position);
            }
            kept.push(entry);
        }
    }
    sort_canonical(&mut kept);
    kept
}

/// Merge `incoming` into `base` with BCU's scoring, as
/// in `MergeResults`: each incoming entry joins the
/// best-scoring base entry at 1 or more, filling only
/// its missing details, or is added as new. The result
/// is sorted by canonical key, so it does not depend on
/// the order either list was read in.
pub fn merge_into_base(base: Vec<App>, incoming: Vec<App>) -> Vec<App> {
    let mut base = base;
    sort_canonical(&mut base);
    let mut incoming = incoming;
    sort_canonical(&mut incoming);
    let mut trimmed: Vec<Option<String>> = base.iter().map(trimmed_name).collect();
    // Base entries by install folder. An incoming entry with
    // a folder can only score against a base entry with the
    // same folder or no folder: any other folder is the Mole
    // veto, before any score. Entries with no folder are
    // scanned for every incoming entry.
    let mut by_folder: std::collections::HashMap<String, Vec<usize>> =
        std::collections::HashMap::new();
    let mut folderless: Vec<usize> = Vec::new();
    for (index, app) in base.iter().enumerate() {
        match present(&app.install_folder) {
            Some(folder) => index_insert(&mut by_folder, folder_key(folder), index),
            None => folderless.push(index),
        }
    }
    let mut to_add: Vec<App> = Vec::new();
    for entry in incoming {
        let entry_trimmed = trimmed_name(&entry);
        let candidates: Vec<usize> = match present(&entry.install_folder) {
            Some(folder) => {
                let mut candidates: Vec<usize> = by_folder
                    .get(&folder_key(folder))
                    .cloned()
                    .unwrap_or_default();
                candidates.extend(folderless.iter().copied());
                candidates.sort_unstable();
                candidates.dedup();
                candidates
            }
            None => (0..base.len()).collect(),
        };
        let mut best: Option<(usize, i32)> = None;
        for index in candidates {
            if let Some(score) = score_with_names(
                &base[index],
                trimmed[index].as_deref(),
                &entry,
                entry_trimmed.as_deref(),
            ) && score >= 1
                && best.is_none_or(|(_, best_score)| score > best_score)
            {
                best = Some((index, score));
            }
        }
        if let Some((index, _)) = best {
            let old_folder_key = present(&base[index].install_folder).map(folder_key);
            if entry.not_registered && !base[index].not_registered {
                // The folder only fills missing details;
                // it never replaces the entry, and so
                // never makes a hidden entry visible.
                merge_pair(&mut base[index], &entry);
            } else if !entry.not_registered && base[index].not_registered {
                // The registered entry replaces the
                // folder, whatever the hidden flags.
                let old = std::mem::replace(&mut base[index], entry);
                merge_pair(&mut base[index], &old);
            } else if is_hidden(&base[index]) && !is_hidden(&entry) {
                // The details change hands, but the ID does
                // not: the row may already be on screen, and
                // ticks and details hang on its ID.
                let mut old = std::mem::replace(&mut base[index], entry);
                base[index].id = std::mem::take(&mut old.id);
                merge_pair(&mut base[index], &old);
            } else {
                merge_pair(&mut base[index], &entry);
            }
            // The merge may have changed or filled the name,
            // or filled in a folder: keep the index true.
            trimmed[index] = trimmed_name(&base[index]);
            if let Some(old_folder_key) = &old_folder_key {
                index_remove(&mut by_folder, old_folder_key, index);
            } else {
                folderless.retain(|candidate| *candidate != index);
            }
            match present(&base[index].install_folder) {
                Some(folder) => index_insert(&mut by_folder, folder_key(folder), index),
                None => folderless.push(index),
            }
        } else {
            to_add.push(entry);
        }
    }
    base.extend(to_add);
    sort_canonical(&mut base);
    base
}
