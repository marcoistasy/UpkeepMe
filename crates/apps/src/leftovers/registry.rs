//! The app's settings left in the registry under
//! `Software`.
//!
//! Behaviour port of `SoftwareRegKeyScanner` in
//! `ref/bcu/source/UninstallTools/Junk/Finders/Registry/SoftwareRegKeyScanner.cs`,
//! of `TryGetValueNames` and `GetStringSafe` in
//! `ref/bcu/source/KlocTools/Extensions/RegistryKeyExtensions.cs`
//! and of `SubPathIsInsideBasePath` in
//! `ref/bcu/source/KlocTools/Tools/PathTools.cs`
//! (BCU, Apache-2.0). The rating reuses the ports of
//! `ConfidenceGenerators` and `TestForSimilarNames` from
//! steps 5b and 5c, so a key's reasons come in BCU's
//! order: the match record, the depth record (kept as
//! [`Leftover::unnamed_score`]), the company-name records,
//! `ExplicitConnection`, and finally the similar-name
//! penalty.
//!
//! Every limit in the reference, in the order the code
//! checks it:
//!
//! 1. The starting places are BCU's `SoftwareRegKeys`, in
//!    order: machine and user `SOFTWARE`, then the
//!    `VirtualStore\MACHINE\SOFTWARE` places under
//!    `Classes` for the current user and the machine, then
//!    the four `Wow6432Node` places (machine and user,
//!    then the two VirtualStore ones). The `Wow6432Node`
//!    places are searched only when `include_32_bit` is
//!    set (BCU's `ProcessTools.Is64BitProcess`), so a
//!    32-bit run searches the first four only. Every place
//!    is a literal subpath opened in the 64-bit view, as
//!    BCU opens them; the 32-bit places are the literal
//!    `Wow6432Node` subpaths, never a 32-bit view flag on
//!    the plain `SOFTWARE` path, which would give the
//!    same keys again under the same display path.
//! 2. A root is visited at level -1 and is never rated. A
//!    key is rated only at level 0, 1 or 2, and subkeys
//!    are entered only while `level <= 1`, so the search
//!    goes two keys below a root and no more.
//! 3. Subkeys named in `KEY_BLACKLIST` (BCU's list) are
//!    not entered at all, so neither they nor anything
//!    below them is rated. The list, next to ours, is
//!    documented below.
//! 4. A key is listed when `generate_confidence` gives it
//!    any record, or when one of its values points into
//!    the app's install folder (`ExplicitConnection`), as
//!    in BCU's `if (confidence.Any())`. A key whose name
//!    is in `NEVER_LISTED_KEY_NAMES`, or whose name is the
//!    publisher's own name, is never listed, whatever its
//!    values say; the publisher's key holds other
//!    products, and its children are still searched.
//! 5. Value names in the three lists below are matched
//!    case-insensitively. An `InstallDir` name and any
//!    other value match when the text value is at or below
//!    the install folder, by whole path parts. An exe-path
//!    name matches when the value's folder is at or below
//!    it. An exe-or-dir name matches when the value itself
//!    is at or below it. BCU's `File.Exists` fork for the
//!    last kind collapses to that one test: the folder of
//!    an exe inside the install folder is inside it too.
//!    Only text values can match. BCU's catch-all branch
//!    re-read the default value for every other value name
//!    (`GetStringSafe(null)`); this port reads the value
//!    being tested, so a named value can give the explicit
//!    connection.
//! 6. `TestForSimilarNames` runs once per rated key, as in
//!    BCU, where each recursive call is given only the key
//!    it added itself.
//! 7. After the main search, `ScanRelatedKeys`: for each
//!    key found, the same relative name is probed under
//!    every other root. A probe that was already found
//!    gets the source key's reasons it does not already
//!    have; a probe that exists but was not found is added
//!    with the source key's reasons. BCU stripped only the
//!    four plain roots by substring, which mis-relativised
//!    VirtualStore keys; this port strips the longest
//!    matching root by whole segments.
//! 8. A place that could not be read is a problem with
//!    its reason, and the other places are still searched.
//!    A key that could not be listed is a problem, but its
//!    own rating by name still stands. The same place is
//!    reported only once. A failed value read means the
//!    explicit connection is unknown for that value, not
//!    that there is none.
//! 9. Each place is read once: a key already visited, by
//!    whole-segment identity, is not visited again, and
//!    the final list has no key twice.
//!
//! The search reads only through [`RegistrySearchSource`]
//! (step 5e), so a pretend registry answers it in tests.
//! An unknown or blank app name is a problem and nothing
//! is searched, as in the drive-folder search; an unknown
//! publisher is treated as an empty one.

use crate::path_is_at_or_below;
use crate::{ReadOutcome, RegistryKeyPath, RegistrySearchSource, RegistryValueData, ScanProblem};
use std::collections::HashSet;
use upkeepme_core::app::{KnownOrUnknown, RegistryHive, RegistryView};
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};
use upkeepme_core::name_match::{generate_confidence, match_string_to_product_name};
use upkeepme_core::similar_names::{NamedLeftover, OtherApp, test_for_similar_names};

use super::before::AppSnapshot;

/// BCU's `KeyBlacklist` in `SoftwareRegKeyScanner`: subkey
/// names that are stepped over when scanning, never entered.
/// BCU's list, next to this port's, in the same order:
/// "Microsoft", "Wow6432Node", "Windows", "Classes",
/// "Clients", `KeynameRegisteredApps` ("RegisteredApplications").
pub const KEY_BLACKLIST: &[&str] = &[
    "Microsoft",
    "Wow6432Node",
    "Windows",
    "Classes",
    "Clients",
    "RegisteredApplications",
];

/// Key names that are never listed themselves, case-
/// insensitively. BCU's blacklist above already keeps
/// `Microsoft`, `Classes`, `Wow6432Node` and
/// `RegisteredApplications` from being entered, so this
/// list adds `Software` and `Policies`, and guards the
/// rating itself for the rest. `Policies` and `Software`
/// are still entered, so a product key below them can be
/// listed; the container key itself never is.
pub const NEVER_LISTED_KEY_NAMES: &[&str] = &[
    "Software",
    "Microsoft",
    "Classes",
    "Policies",
    "Wow6432Node",
    "RegisteredApplications",
];

/// BCU's `InstallDirKeyNames`: values that always point at
/// the program's directory.
pub const INSTALL_DIR_KEY_NAMES: &[&str] = &[
    "InstallDir",
    "Install_Dir",
    "Install Directory",
    "InstDir",
    "ApplicationPath",
    "Install folder",
    "Last Stable Install Path",
    "TARGETDIR",
    "JavaHome",
];

/// BCU's `ExePathKeyNames`: values that always point at
/// the program's main executable.
pub const EXE_PATH_KEY_NAMES: &[&str] = &["exe64", "exe32", "Executable", "PathToExe", "ExePath"];

/// BCU's `ExeOrDirPathKeyNames`: values that can point at
/// the program's executable or its directory.
pub const EXE_OR_DIR_PATH_KEY_NAMES: &[&str] = &["Path", "Path64", "pth", "PlayerPath", "AppPath"];

/// What one Software-key search found: the leftovers, and
/// one problem per place that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SoftwareRegistryResult {
    pub leftovers: Vec<Leftover>,
    pub problems: Vec<ScanProblem>,
}

/// BCU's `SoftwareRegKeys`, in order, as literal subpaths
/// in the 64-bit view: the first four always, the four
/// `Wow6432Node` places only when `include_32_bit` is set.
pub fn software_roots(include_32_bit: bool) -> Vec<RegistryKeyPath> {
    let mut roots = vec![
        root(RegistryHive::LocalMachine, r"SOFTWARE"),
        root(RegistryHive::CurrentUser, r"SOFTWARE"),
        root(
            RegistryHive::CurrentUser,
            r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE",
        ),
        root(
            RegistryHive::LocalMachine,
            r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE",
        ),
    ];
    if include_32_bit {
        roots.extend([
            root(RegistryHive::LocalMachine, r"SOFTWARE\Wow6432Node"),
            root(RegistryHive::CurrentUser, r"SOFTWARE\Wow6432Node"),
            root(
                RegistryHive::CurrentUser,
                r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node",
            ),
            root(
                RegistryHive::LocalMachine,
                r"SOFTWARE\Classes\VirtualStore\MACHINE\SOFTWARE\Wow6432Node",
            ),
        ]);
    }
    roots
}

fn root(hive: RegistryHive, subpath: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive,
        view: RegistryView::View64,
        subpath: subpath.to_owned(),
    }
}

/// Find Software registry keys for `target` in the roots
/// given by `include_32_bit` (see [`software_roots`]).
/// `others` supply the similar-name penalty.
pub fn find_software_registry_keys(
    source: &dyn RegistrySearchSource,
    target: &AppSnapshot,
    others: &[AppSnapshot],
    include_32_bit: bool,
) -> SoftwareRegistryResult {
    let Some(name) = target
        .app
        .name
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|name| !name.is_empty())
    else {
        return SoftwareRegistryResult {
            leftovers: Vec::new(),
            problems: vec![ScanProblem::new(
                "registry",
                target.app.id.clone(),
                "app name is unknown, so registry key names cannot be matched",
            )],
        };
    };
    let publisher = target
        .app
        .publisher
        .as_known()
        .map(|value: &String| value.trim())
        .unwrap_or_default();
    let mut context = Context {
        source,
        name,
        publisher,
        install_folder: known_trimmed(&target.install_folder),
        target_id: target.app.id.clone(),
        other_apps: others
            .iter()
            .filter(|other| other.app.id != target.app.id)
            .filter_map(|other| {
                other.app.name.as_known().map(|name| OtherApp {
                    display_name: name.trim(),
                    install_location: other.install_folder.as_known().map(|folder| folder.trim()),
                })
            })
            .filter(|other| !other.display_name.is_empty())
            .collect(),
        leftovers: Vec::new(),
        problems: Vec::new(),
        visited: HashSet::new(),
    };
    let roots = software_roots(include_32_bit);
    for root in &roots {
        visit(&mut context, root, -1);
    }
    scan_related(&mut context, &roots);
    SoftwareRegistryResult {
        leftovers: dedup_by_location(context.leftovers),
        problems: context.problems,
    }
}

struct Context<'a> {
    source: &'a dyn RegistrySearchSource,
    name: &'a str,
    publisher: &'a str,
    install_folder: Option<String>,
    target_id: String,
    other_apps: Vec<OtherApp<'a>>,
    leftovers: Vec<Leftover>,
    problems: Vec<ScanProblem>,
    visited: HashSet<String>,
}

impl Context<'_> {
    /// Record one problem per place, however many reads of
    /// that place failed.
    fn record_problem(&mut self, target: String, reason: String) {
        if !self.problems.iter().any(|problem| problem.target == target) {
            self.problems
                .push(ScanProblem::new("registry", target, reason));
        }
    }
}

fn visit(context: &mut Context<'_>, key: &RegistryKeyPath, level: i32) {
    if !context.visited.insert(key.full_path().to_lowercase()) {
        return;
    }
    if level > -1 {
        rate(context, key, level);
    }
    if level > 1 {
        return;
    }
    match context.source.subkeys(key) {
        ReadOutcome::Found(names) => {
            for name in names {
                if KEY_BLACKLIST
                    .iter()
                    .any(|listed| listed.eq_ignore_ascii_case(&name))
                {
                    continue;
                }
                let child = child_key(key, &name);
                visit(context, &child, level + 1);
            }
        }
        ReadOutcome::NotThere => {}
        ReadOutcome::Unreadable { reason } => {
            context.record_problem(key.full_path(), reason);
        }
    }
}

/// Rate one key, and list it when it earns a record or an
/// explicit connection.
fn rate(context: &mut Context<'_>, key: &RegistryKeyPath, level: i32) {
    let Some(key_name) = key_name(key) else {
        return;
    };
    if NEVER_LISTED_KEY_NAMES
        .iter()
        .any(|listed| listed.eq_ignore_ascii_case(key_name))
        || is_publisher_key(key_name, context.name, context.publisher)
    {
        return;
    }
    let Some(parent) = parent_key(key) else {
        return;
    };
    let similarity = match_string_to_product_name(context.name, context.publisher, key_name);
    let records = generate_confidence(
        key_name,
        context.name,
        context.publisher,
        similarity,
        Some(&parent.full_path()),
        level,
        false,
    );
    let (explicit, problem) = explicit_connection(context, key);
    if records.is_empty() && !explicit {
        if let Some((target, reason)) = problem {
            context.record_problem(target, reason);
        }
        return;
    }
    let mut leftover = Leftover::new(
        LeftoverKind::RegistryKey,
        key.full_path(),
        context.target_id.clone(),
        records.iter().filter_map(|record| record.reason),
    );
    leftover.set_unnamed_score(
        records
            .iter()
            .filter(|record| record.reason.is_none())
            .map(|record| record.change)
            .sum(),
    );
    if explicit {
        leftover.add_reason(ConfidenceReason::ExplicitConnection);
    } else if let Some((target, reason)) = problem {
        context.record_problem(target, reason);
    }
    let mut named = [NamedLeftover {
        item_name: key_name,
        leftover: &mut leftover,
    }];
    test_for_similar_names(context.name, &context.other_apps, &mut named);
    context.leftovers.push(leftover);
}

/// Whether any value of `key` points into the install
/// folder, and the first value-read failure, when there
/// was one and no value hit.
fn explicit_connection(
    context: &Context<'_>,
    key: &RegistryKeyPath,
) -> (bool, Option<(String, String)>) {
    let names = match context.source.value_names(key) {
        ReadOutcome::Found(names) => names,
        ReadOutcome::NotThere => return (false, None),
        ReadOutcome::Unreadable { reason } => {
            return (false, Some((key.full_path(), reason)));
        }
    };
    let mut first_failure: Option<(String, String)> = None;
    for value_name in names {
        let name = if value_name.is_empty() {
            None
        } else {
            Some(value_name.as_str())
        };
        match context.source.read_value(key, name) {
            ReadOutcome::Found(value) => {
                if let RegistryValueData::Text(text) = value.data
                    && value_matches(name, context.install_folder.as_deref(), &text)
                {
                    return (true, None);
                }
            }
            ReadOutcome::NotThere => {}
            ReadOutcome::Unreadable { reason } => {
                if first_failure.is_none() {
                    first_failure = Some((key.full_path(), reason));
                }
            }
        }
    }
    (false, first_failure)
}

/// BCU's `TestValueForMatches`, by whole path parts.
fn value_matches(name: Option<&str>, install_folder: Option<&str>, text: &str) -> bool {
    let Some(install_folder) = install_folder.filter(|folder| !folder.trim().is_empty()) else {
        return false;
    };
    if text.trim().is_empty() {
        return false;
    }
    let category = name.unwrap_or("");
    if EXE_PATH_KEY_NAMES
        .iter()
        .any(|listed| listed.eq_ignore_ascii_case(category))
    {
        return parent_of(text).is_some_and(|parent| path_is_at_or_below(parent, install_folder));
    }
    // Install-dir, exe-or-dir and every other value: the
    // value itself must be at or below the install folder.
    path_is_at_or_below(text, install_folder)
}

/// BCU's `ScanRelatedKeys`, with segment-aware stripping
/// of the longest matching root.
fn scan_related(context: &mut Context<'_>, roots: &[RegistryKeyPath]) {
    let initial = context.leftovers.clone();
    for source_leftover in &initial {
        let Some((hive, segments)) = location_segments(&source_leftover.location) else {
            continue;
        };
        let Some(root) = roots
            .iter()
            .filter(|root| root.hive == hive)
            .filter(|root| {
                let root_segments = segments_of(&root.subpath);
                !root_segments.is_empty()
                    && root_segments.len() < segments.len()
                    && root_segments
                        .iter()
                        .zip(&segments)
                        .all(|(root_segment, segment)| root_segment.eq_ignore_ascii_case(segment))
            })
            .max_by_key(|root| segments_of(&root.subpath).len())
        else {
            continue;
        };
        let remainder = &segments[segments_of(&root.subpath).len()..];
        for other_root in roots {
            if other_root.hive == root.hive
                && other_root.subpath.eq_ignore_ascii_case(&root.subpath)
            {
                continue;
            }
            let candidate = RegistryKeyPath {
                hive: other_root.hive,
                view: RegistryView::View64,
                subpath: format!(
                    "{}\\{}",
                    other_root.subpath.trim_end_matches('\\'),
                    remainder.join("\\")
                ),
            };
            let location = candidate.full_path();
            if let Some(existing) = context
                .leftovers
                .iter_mut()
                .find(|leftover| leftover.location.eq_ignore_ascii_case(&location))
            {
                for reason in &source_leftover.reasons {
                    existing.add_reason(*reason);
                }
                continue;
            }
            let leaf = remainder.last().map(String::as_str).unwrap_or("");
            if NEVER_LISTED_KEY_NAMES
                .iter()
                .any(|listed| listed.eq_ignore_ascii_case(leaf))
                || is_publisher_key(leaf, context.name, context.publisher)
            {
                continue;
            }
            match context.source.key_exists(&candidate) {
                ReadOutcome::Found(()) => {
                    let mut leftover = Leftover::new(
                        LeftoverKind::RegistryKey,
                        location,
                        context.target_id.clone(),
                        source_leftover.reasons.clone(),
                    );
                    leftover.set_unnamed_score(source_leftover.unnamed_score);
                    context.leftovers.push(leftover);
                }
                ReadOutcome::NotThere => {}
                ReadOutcome::Unreadable { reason } => {
                    context.record_problem(location, reason);
                }
            }
        }
    }
}

/// The final list with no key twice, keeping the first
/// spelling of each.
fn dedup_by_location(leftovers: Vec<Leftover>) -> Vec<Leftover> {
    let mut kept: Vec<Leftover> = Vec::new();
    for leftover in leftovers {
        if !kept
            .iter()
            .any(|seen| seen.location.eq_ignore_ascii_case(&leftover.location))
        {
            kept.push(leftover);
        }
    }
    kept
}

/// Whether `key_name` is the publisher's own name, as
/// distinct from the app's name: such a key holds other
/// products and is never listed.
fn is_publisher_key(key_name: &str, display_name: &str, publisher: &str) -> bool {
    !publisher.is_empty()
        && !publisher.eq_ignore_ascii_case(display_name)
        && key_name.eq_ignore_ascii_case(publisher)
}

fn child_key(parent: &RegistryKeyPath, name: &str) -> RegistryKeyPath {
    RegistryKeyPath {
        hive: parent.hive,
        view: parent.view,
        subpath: format!("{}\\{name}", parent.subpath.trim_end_matches('\\')),
    }
}

fn key_name(key: &RegistryKeyPath) -> Option<&str> {
    key.subpath
        .rsplit(['\\', '/'])
        .next()
        .filter(|name| !name.is_empty())
}

fn parent_key(key: &RegistryKeyPath) -> Option<RegistryKeyPath> {
    let index = key.subpath.rfind(['\\', '/'])?;
    let parent = &key.subpath[..index];
    (!parent.is_empty()).then(|| RegistryKeyPath {
        hive: key.hive,
        view: key.view,
        subpath: parent.to_owned(),
    })
}

/// The segments of a subpath, in order.
fn segments_of(subpath: &str) -> Vec<&str> {
    subpath
        .split(['\\', '/'])
        .filter(|segment| !segment.is_empty())
        .collect()
}

/// `(hive, segments)` for a full registry display path,
/// or `None` when the hive prefix is not one of the two.
fn location_segments(location: &str) -> Option<(RegistryHive, Vec<String>)> {
    let (hive, rest) = location.split_once('\\')?;
    let hive = match hive {
        "HKEY_LOCAL_MACHINE" => RegistryHive::LocalMachine,
        "HKEY_CURRENT_USER" => RegistryHive::CurrentUser,
        _ => return None,
    };
    Some((
        hive,
        segments_of(rest).into_iter().map(str::to_owned).collect(),
    ))
}

/// The folder part of a filesystem path, or `None` for a
/// bare file name, as `Path.GetDirectoryName` returns an
/// empty string there.
fn parent_of(path: &str) -> Option<&str> {
    let trimmed = path.trim_end_matches(['\\', '/']);
    let index = trimmed.rfind(['\\', '/'])?;
    (!trimmed[..index].is_empty()).then_some(&trimmed[..index])
}

/// The known value, trimmed, when it is non-empty.
fn known_trimmed(value: &KnownOrUnknown<String>) -> Option<String> {
    value
        .as_known()
        .map(|value: &String| value.trim())
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}
