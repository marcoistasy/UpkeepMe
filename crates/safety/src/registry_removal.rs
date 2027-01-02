//! The one function that deletes a registry item: PLAN
//! section 7, rules 1 and 13, after step 5n's backup.
//!
//! [`remove_registry_item`] takes a finished
//! [`RegistryBackup`] and nothing else that could name a
//! target, so a caller with no backup cannot delete
//! anything. It rechecks the allowlist, then reads the
//! item again and compares it with the backup's snapshot
//! before deleting. A difference keeps the item. A key
//! tree is deleted deepest first, one value or one empty
//! key at a time, each key by parent handle and leaf name
//! through the `platform` primitives, never as a whole
//! tree. A key that is a symbolic link, or that has one
//! below it, is refused before any delete: reading or
//! deleting through a link reaches its target, so a
//! value or subkey of the link is the target's, not
//! the link's. Every call, kept or removed, writes one
//! operation-log record through the [`RemovalContext`].
//!
//! The allowlist mirrors what the searches list. Below
//! one of step 5i's eight `Software` roots, a key, and
//! a value of such a key, is allowed at one to three
//! segments below the root, with no blacklisted segment
//! below the root and a leaf that step 5i would not skip:
//! the roots are the plain roots, the two
//! `Classes\VirtualStore` roots and the four
//! `Wow6432Node` roots of `software_roots`, the blacklist
//! is `KEY_BLACKLIST` and the never-listed leaf names are
//! `NEVER_LISTED_KEY_NAMES` in `crates/apps`' `registry`.
//! A publisher key cannot be refused here: the door has
//! no app facts, only the address and the backup. Steps
//! 5j and 5k add the exact parents they list items
//! under, including parents step 5i steps over. The
//! Windows Installer bookkeeping step 5j lists without
//! a tick box is refused, so the door is stricter than
//! the search there. Every other address is refused.

use std::fmt;
use std::path::Path;

use platform::{
    Lookup, PlatformError, RegistryHive, RegistryKeyAddress, RegistryValue, RegistryView,
    delete_registry_subkey, delete_registry_value, registry_key_is_link, registry_subkeys,
    registry_value, registry_value_names,
};

use crate::op_log::LogAction;
use crate::registry_backup::{BackupItem, RegistryBackup};
use crate::removal::RemovalContext;

const MAX_DEPTH: usize = 256;

/// What one deletion is asked to remove.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RegistryItemKind {
    Key,
    Value,
}

/// Why an address is not on the allowlist.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RegistryRemovalRefusal {
    /// The subpath is empty, has an empty, `.` or `..`
    /// segment, a `/`, or a control character.
    BadPath,
    /// A 32-bit view of the machine hive: step 5i opens
    /// its roots in the 64-bit view.
    WrongView,
    /// The root itself, or a leaf step 5i never lists.
    NeverListed,
    /// A segment below a `Software` root that step 5i
    /// steps over.
    BlacklistedSegment,
    /// More than three segments below a `Software` root.
    TooDeep,
    /// Not below a `Software` root and not one of the
    /// exact 5j or 5k parents.
    NotListed,
    /// The backup file is missing, not a file, or empty.
    BackupMissing,
    /// The backup does not describe the item it claims to.
    BackupMismatch,
    /// The item, or a key below it, is a symbolic link to
    /// another key. Deleting its values or subkeys would
    /// delete the target's, through the link.
    SymbolicLink,
}

/// Why a registry removal did not happen, or stopped
/// part-way.
#[derive(Debug)]
pub enum RegistryRemovalError {
    /// The allowlist, or the backup itself, refused it.
    /// Nothing was removed.
    Refused {
        /// The registry path that was refused.
        target: String,
        /// Why it was refused.
        reason: RegistryRemovalRefusal,
    },
    /// The item differs from the backup, so it was kept.
    /// Nothing was removed.
    Changed {
        /// The registry path that was kept.
        target: String,
        /// What differed, in plain words.
        detail: String,
    },
    /// A Windows call failed. The operation, target and
    /// Windows error code are preserved from `platform`.
    Platform(PlatformError),
    /// Some entries were removed before the removal
    /// stopped. The entries already removed stay removed;
    /// the rest stays.
    Partial {
        /// How many entries were removed before the failure.
        removed: usize,
        /// The total to remove: every value plus every key.
        total: usize,
        /// The path the removal stopped at.
        stopped_at: String,
        /// Why it stopped.
        cause: Box<RegistryRemovalError>,
    },
}

impl fmt::Display for RegistryRemovalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Refused { target, reason } => {
                write!(f, "registry removal refused ({reason:?}): {target}")
            }
            Self::Changed { target, detail } => {
                write!(
                    f,
                    "registry item changed since its backup: {target} ({detail})"
                )
            }
            Self::Platform(err) => write!(f, "{err}"),
            Self::Partial {
                removed,
                total,
                stopped_at,
                cause,
            } => write!(
                f,
                "registry removal stopped at {stopped_at} after removing {removed} of {total} entries: {cause}"
            ),
        }
    }
}

impl std::error::Error for RegistryRemovalError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Platform(err) => Some(err),
            Self::Partial { cause, .. } => Some(cause),
            _ => None,
        }
    }
}

/// What one successful registry removal did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryRemovalOutcome {
    /// The registry path that was removed.
    pub target: String,
    /// How many single entries were removed: every value
    /// plus every key, or one for a value.
    pub entries_removed: usize,
    /// The total to remove.
    pub entries_total: usize,
    /// Whether the operation-log record was written. A
    /// failed log write does not fail the removal.
    pub log_written: bool,
}

/// Remove one registry item through the door, only after
/// its finished backup. The backup names the item, its
/// hive and view, and the contents it was taken from;
/// this function rechecks the allowlist, re-reads the
/// item and compares it with the snapshot before
/// deleting. Exactly one operation-log record is written
/// for the call, whatever the result.
pub fn remove_registry_item(
    ctx: &RemovalContext,
    backup: &RegistryBackup,
) -> Result<RegistryRemovalOutcome, RegistryRemovalError> {
    let result = remove_inner(backup);
    let (action, removed, total, detail) = match &result {
        Ok(outcome) => (
            LogAction::Removed,
            outcome.entries_removed,
            outcome.entries_total,
            "registry item removed after its backup".to_owned(),
        ),
        Err(err) => (
            match err {
                RegistryRemovalError::Refused { .. } | RegistryRemovalError::Changed { .. } => {
                    LogAction::Skipped
                }
                RegistryRemovalError::Platform(_) | RegistryRemovalError::Partial { .. } => {
                    LogAction::Failed
                }
            },
            match err {
                RegistryRemovalError::Partial { removed, .. } => *removed,
                _ => 0,
            },
            match err {
                RegistryRemovalError::Partial { total, .. } => *total,
                _ => 0,
            },
            err.to_string(),
        ),
    };
    let log_written = ctx.record_operation(action, &backup.target, None, removed, total, detail);
    match result {
        Ok(mut outcome) => {
            outcome.log_written = log_written;
            Ok(outcome)
        }
        Err(err) => Err(err),
    }
}

fn remove_inner(backup: &RegistryBackup) -> Result<RegistryRemovalOutcome, RegistryRemovalError> {
    let address = backup.address();
    if address.full_path() != backup.target {
        return Err(RegistryRemovalError::Refused {
            target: backup.target.clone(),
            reason: RegistryRemovalRefusal::BackupMismatch,
        });
    }
    let backup_file = Path::new(&backup.path);
    if !backup_file
        .metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.len() > 0)
    {
        return Err(RegistryRemovalError::Refused {
            target: backup.target.clone(),
            reason: RegistryRemovalRefusal::BackupMissing,
        });
    }
    let kind = match backup.item() {
        BackupItem::Key => RegistryItemKind::Key,
        BackupItem::Value(_) => RegistryItemKind::Value,
    };
    check_allowed(address, kind).map_err(|reason| RegistryRemovalError::Refused {
        target: backup.target.clone(),
        reason,
    })?;
    match backup.item() {
        BackupItem::Key => remove_key_tree(address, backup.snapshot()),
        BackupItem::Value(name) => remove_value(address, name, backup.snapshot()),
    }
}

/// Refuse when `address` is a symbolic link. A missing
/// key is not a refusal here: the caller's ordinary
/// not-there handling keeps it. An unreadable link
/// check is a platform error, never a guess that the
/// key is not a link.
fn refuse_link(address: &RegistryKeyAddress) -> Result<(), RegistryRemovalError> {
    match registry_key_is_link(address) {
        Lookup::Found(true) => Err(RegistryRemovalError::Refused {
            target: address.full_path(),
            reason: RegistryRemovalRefusal::SymbolicLink,
        }),
        Lookup::Found(false) | Lookup::NotThere => Ok(()),
        Lookup::Unreadable(err) => Err(RegistryRemovalError::Platform(err)),
    }
}

fn remove_value(
    address: &RegistryKeyAddress,
    name: &Option<String>,
    snapshot: &crate::registry_backup::RegistrySnapshot,
) -> Result<RegistryRemovalOutcome, RegistryRemovalError> {
    refuse_link(address)?;
    let Some(section) = snapshot.sections.first() else {
        return Err(RegistryRemovalError::Refused {
            target: address.full_path(),
            reason: RegistryRemovalRefusal::BackupMismatch,
        });
    };
    let [expected] = section.1.as_slice() else {
        return Err(RegistryRemovalError::Refused {
            target: address.full_path(),
            reason: RegistryRemovalRefusal::BackupMismatch,
        });
    };
    let wanted = normalize_name(name);
    if wanted != expected.0 {
        return Err(RegistryRemovalError::Refused {
            target: address.full_path(),
            reason: RegistryRemovalRefusal::BackupMismatch,
        });
    }
    match registry_value(address, wanted.as_deref()) {
        Lookup::NotThere => Err(RegistryRemovalError::Changed {
            target: address.full_path(),
            detail: "value is not there".to_owned(),
        }),
        Lookup::Unreadable(err) => Err(RegistryRemovalError::Platform(err)),
        Lookup::Found(current) => {
            if current != expected.1 {
                return Err(RegistryRemovalError::Changed {
                    target: address.full_path(),
                    detail: "value differs from the backup".to_owned(),
                });
            }
            delete_registry_value(address, wanted.as_deref())
                .map_err(RegistryRemovalError::Platform)?;
            Ok(RegistryRemovalOutcome {
                target: address.full_path(),
                entries_removed: 1,
                entries_total: 1,
                log_written: false,
            })
        }
    }
}

fn remove_key_tree(
    address: &RegistryKeyAddress,
    snapshot: &crate::registry_backup::RegistrySnapshot,
) -> Result<RegistryRemovalOutcome, RegistryRemovalError> {
    let collected = match collect_current(address, 0) {
        Ok(collected) => collected,
        Err(CollectError::NotThere) => {
            return Err(RegistryRemovalError::Changed {
                target: address.full_path(),
                detail: "key is not there".to_owned(),
            });
        }
        Err(CollectError::Unreadable(err)) => {
            return Err(RegistryRemovalError::Platform(err));
        }
    };
    // Every key in the tree, not only the top one: a
    // link below it would be walked deepest first and
    // its values deleted through it.
    for (key_address, _) in &collected {
        refuse_link(key_address)?;
    }
    if !snapshots_match(snapshot, &collected) {
        return Err(RegistryRemovalError::Changed {
            target: address.full_path(),
            detail: "key tree differs from the backup".to_owned(),
        });
    }
    let total: usize = collected.iter().map(|(_, values)| 1 + values.len()).sum();
    // Deepest first, so each key is empty when its turn
    // comes. The order among keys at one depth does not
    // matter; the walk order is kept for those.
    let mut plan: Vec<&CollectedEntry> = collected.iter().collect();
    plan.sort_by_key(|(address, _)| std::cmp::Reverse(depth_of(address)));
    let mut removed = 0usize;
    for (key_address, values) in plan {
        for (name, _) in values {
            let wanted = normalize_name(name);
            if let Err(err) = delete_registry_value(key_address, wanted.as_deref()) {
                return Err(partial(
                    removed,
                    total,
                    key_address,
                    RegistryRemovalError::Platform(err),
                ));
            }
            removed += 1;
        }
        let Some((parent, leaf)) = parent_and_leaf(key_address) else {
            return Err(partial(
                removed,
                total,
                key_address,
                RegistryRemovalError::Platform(PlatformError::new(
                    "delete registry subkey",
                    format!("{} has no parent key", key_address.full_path()),
                )),
            ));
        };
        if let Err(err) = delete_registry_subkey(&parent, &leaf) {
            return Err(partial(
                removed,
                total,
                key_address,
                RegistryRemovalError::Platform(err),
            ));
        }
        removed += 1;
    }
    Ok(RegistryRemovalOutcome {
        target: address.full_path(),
        entries_removed: removed,
        entries_total: total,
        log_written: false,
    })
}

fn partial(
    removed: usize,
    total: usize,
    stopped_at: &RegistryKeyAddress,
    cause: RegistryRemovalError,
) -> RegistryRemovalError {
    RegistryRemovalError::Partial {
        removed,
        total,
        stopped_at: stopped_at.full_path(),
        cause: Box::new(cause),
    }
}

enum CollectError {
    NotThere,
    Unreadable(PlatformError),
}

type CollectedEntry = (RegistryKeyAddress, Vec<(Option<String>, RegistryValue)>);

type Collected = Vec<CollectedEntry>;

/// One key and everything below it, as read now, in the
/// same shape step 5n backed up.
fn collect_current(address: &RegistryKeyAddress, depth: usize) -> Result<Collected, CollectError> {
    if depth > MAX_DEPTH {
        return Err(CollectError::Unreadable(PlatformError::new(
            "read registry key",
            format!(
                "{} (registry tree deeper than the supported limit)",
                address.full_path()
            ),
        )));
    }
    let mut out: Collected = Vec::new();
    let names = match registry_value_names(address) {
        Lookup::Found(names) => names,
        Lookup::NotThere => return Err(CollectError::NotThere),
        Lookup::Unreadable(err) => return Err(CollectError::Unreadable(err)),
    };
    let mut values = Vec::new();
    for name in names {
        let read_name = if name.is_empty() {
            None
        } else {
            Some(name.as_str())
        };
        match registry_value(address, read_name) {
            Lookup::Found(value) => {
                values.push((read_name.map(str::to_owned), value));
            }
            Lookup::NotThere => return Err(CollectError::NotThere),
            Lookup::Unreadable(err) => return Err(CollectError::Unreadable(err)),
        }
    }
    out.push((address.clone(), values));
    let subkeys = match registry_subkeys(address) {
        Lookup::Found(names) => names,
        Lookup::NotThere => return Err(CollectError::NotThere),
        Lookup::Unreadable(err) => return Err(CollectError::Unreadable(err)),
    };
    for subkey in subkeys {
        if subkey.is_empty() {
            return Err(CollectError::Unreadable(PlatformError::new(
                "enumerate registry subkeys",
                address.full_path(),
            )));
        }
        let child = RegistryKeyAddress {
            hive: address.hive,
            view: address.view,
            subpath: format!("{}\\{subkey}", address.subpath.trim_end_matches('\\')),
        };
        out.extend(collect_current(&child, depth + 1)?);
    }
    Ok(out)
}

/// Whether the current read is exactly the backup's
/// snapshot: the same keys, and under each the same
/// values, by name (case-insensitively) and by type and
/// data. Order does not matter.
fn snapshots_match(
    snapshot: &crate::registry_backup::RegistrySnapshot,
    collected: &Collected,
) -> bool {
    if snapshot.sections.len() != collected.len() {
        return false;
    }
    for (path, expected_values) in &snapshot.sections {
        let Some((_, current_values)) = collected
            .iter()
            .find(|(address, _)| address.full_path().eq_ignore_ascii_case(path))
        else {
            return false;
        };
        if expected_values.len() != current_values.len() {
            return false;
        }
        for (name, expected) in expected_values {
            let wanted = normalize_name(name);
            let Some((_, current)) = current_values
                .iter()
                .find(|(current_name, _)| normalize_name(current_name) == wanted)
            else {
                return false;
            };
            if current != expected {
                return false;
            }
        }
    }
    true
}

fn normalize_name(name: &Option<String>) -> Option<String> {
    name.clone().filter(|name| !name.is_empty())
}

fn depth_of(address: &RegistryKeyAddress) -> usize {
    address
        .subpath
        .split('\\')
        .filter(|segment| !segment.is_empty())
        .count()
}

fn parent_and_leaf(address: &RegistryKeyAddress) -> Option<(RegistryKeyAddress, String)> {
    let index = address.subpath.rfind('\\')?;
    let parent = &address.subpath[..index];
    let leaf = &address.subpath[index + 1..];
    (!parent.is_empty() && !leaf.is_empty()).then(|| {
        (
            RegistryKeyAddress {
                hive: address.hive,
                view: address.view,
                subpath: parent.to_owned(),
            },
            leaf.to_owned(),
        )
    })
}

// ---------------------------------------------------------------------------
// The allowlist
// ---------------------------------------------------------------------------

/// Segments of a `Software` root in step 5i's order:
/// the plain roots, the two `Classes\VirtualStore`
/// roots, then the four `Wow6432Node` roots.
const ROOTS: &[&[&str]] = &[
    &["SOFTWARE"],
    &["SOFTWARE", "Classes", "VirtualStore", "MACHINE", "SOFTWARE"],
    &["SOFTWARE", "Wow6432Node"],
    &[
        "SOFTWARE",
        "Classes",
        "VirtualStore",
        "MACHINE",
        "SOFTWARE",
        "Wow6432Node",
    ],
];

/// BCU's `KeyBlacklist` in `SoftwareRegKeyScanner`, as
/// ported in `crates/apps`' `registry`.
const BLACKLIST: &[&str] = &[
    "Microsoft",
    "Wow6432Node",
    "Windows",
    "Classes",
    "Clients",
    "RegisteredApplications",
];

/// `NEVER_LISTED_KEY_NAMES` in `crates/apps`' `registry`:
/// the leaf names step 5i never lists.
const NEVER_LISTED: &[&str] = &[
    "Software",
    "Microsoft",
    "Classes",
    "Policies",
    "Wow6432Node",
    "RegisteredApplications",
];

struct ListedParent {
    hive: Option<RegistryHive>,
    view: Option<RegistryView>,
    parent: &'static [&'static str],
    /// 0 when the listed item is a value of the parent
    /// itself, 1 when it is one leaf key below it.
    leaf_count: usize,
    kind: RegistryItemKind,
}

const LISTED_PARENTS: &[ListedParent] = &[
    // Step 5j: the app's uninstall keys, one leaf below
    // an uninstall root in either view spelling.
    ListedParent {
        hive: None,
        view: None,
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "Windows",
            "CurrentVersion",
            "Uninstall",
        ],
        leaf_count: 1,
        kind: RegistryItemKind::Key,
    },
    ListedParent {
        hive: None,
        view: None,
        parent: &[
            "SOFTWARE",
            "Wow6432Node",
            "Microsoft",
            "Windows",
            "CurrentVersion",
            "Uninstall",
        ],
        leaf_count: 1,
        kind: RegistryItemKind::Key,
    },
    // Step 5j: values of `Software\RegisteredApplications`.
    ListedParent {
        hive: None,
        view: Some(RegistryView::View64),
        parent: &["Software", "RegisteredApplications"],
        leaf_count: 0,
        kind: RegistryItemKind::Value,
    },
    // Step 5j: AppCompatFlags values.
    ListedParent {
        hive: None,
        view: Some(RegistryView::View64),
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "Windows NT",
            "CurrentVersion",
            "AppCompatFlags",
            "Layers",
        ],
        leaf_count: 0,
        kind: RegistryItemKind::Value,
    },
    ListedParent {
        hive: None,
        view: Some(RegistryView::View64),
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "Windows NT",
            "CurrentVersion",
            "AppCompatFlags",
            "Compatibility Assistant",
            "Store",
        ],
        leaf_count: 0,
        kind: RegistryItemKind::Value,
    },
    // Step 5j: UserAssist `Count` values, one per GUID
    // in BCU's list, spelled exactly as step 5j spells
    // them, typos included.
    ListedParent {
        hive: Some(RegistryHive::CurrentUser),
        view: Some(RegistryView::View64),
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "Windows",
            "CurrentVersion",
            "Explorer",
            "UserAssist",
            "{75048700-EF1F-11D0-9888-006097DEACF9}",
            "Count",
        ],
        leaf_count: 0,
        kind: RegistryItemKind::Value,
    },
    ListedParent {
        hive: Some(RegistryHive::CurrentUser),
        view: Some(RegistryView::View64),
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "Windows",
            "CurrentVersion",
            "Explorer",
            "UserAssist",
            "{5E6AB780-7743-11CF-A12B-00AA004AE837",
            "Count",
        ],
        leaf_count: 0,
        kind: RegistryItemKind::Value,
    },
    ListedParent {
        hive: Some(RegistryHive::CurrentUser),
        view: Some(RegistryView::View64),
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "Windows",
            "CurrentVersion",
            "Explorer",
            "UserAssist",
            "{CEBFF5CD-ACE2-4F4F-9178-9926F41749EA}",
            "Count",
        ],
        leaf_count: 0,
        kind: RegistryItemKind::Value,
    },
    ListedParent {
        hive: Some(RegistryHive::CurrentUser),
        view: Some(RegistryView::View64),
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "Windows",
            "CurrentVersion",
            "Explorer",
            "UserAssist",
            "{F4E57C4B-2036-45F0-A9AB-443BCFE33D9F}}",
            "Count",
        ],
        leaf_count: 0,
        kind: RegistryItemKind::Value,
    },
    // Step 5k: FirewallRules values.
    ListedParent {
        hive: Some(RegistryHive::LocalMachine),
        view: Some(RegistryView::View64),
        parent: &[
            "SYSTEM",
            "CurrentControlSet",
            "Services",
            "SharedAccess",
            "Parameters",
            "FirewallPolicy",
            "FirewallRules",
        ],
        leaf_count: 0,
        kind: RegistryItemKind::Value,
    },
    // Step 5k: one leaf key below each of these parents.
    ListedParent {
        hive: Some(RegistryHive::LocalMachine),
        view: Some(RegistryView::View64),
        parent: &[
            "SYSTEM",
            "CurrentControlSet",
            "Services",
            "EventLog",
            "Application",
        ],
        leaf_count: 1,
        kind: RegistryItemKind::Key,
    },
    ListedParent {
        hive: Some(RegistryHive::LocalMachine),
        view: Some(RegistryView::View64),
        parent: &["SOFTWARE", "Microsoft", "Tracing"],
        leaf_count: 1,
        kind: RegistryItemKind::Key,
    },
    ListedParent {
        hive: Some(RegistryHive::LocalMachine),
        view: Some(RegistryView::View64),
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "RADAR",
            "HeapLeakDetection",
            "DiagnosedApplications",
        ],
        leaf_count: 1,
        kind: RegistryItemKind::Key,
    },
    ListedParent {
        hive: Some(RegistryHive::CurrentUser),
        view: Some(RegistryView::View64),
        parent: &[
            "SOFTWARE",
            "Microsoft",
            "Internet Explorer",
            "LowRegistry",
            "Audio",
            "PolicyConfig",
            "PropertyStore",
        ],
        leaf_count: 1,
        kind: RegistryItemKind::Key,
    },
];

/// Whether `address` is one of the exact items steps
/// 5j and 5k list, of `kind`.
fn listed_parent_matches(
    address: &RegistryKeyAddress,
    segments: &[&str],
    kind: RegistryItemKind,
) -> bool {
    LISTED_PARENTS.iter().any(|listed| {
        listed.kind == kind
            && listed.hive.is_none_or(|hive| hive == address.hive)
            && listed.view.is_none_or(|view| view == address.view)
            && segments.len() == listed.parent.len() + listed.leaf_count
            && listed
                .parent
                .iter()
                .zip(segments.iter())
                .all(|(parent, segment)| parent.eq_ignore_ascii_case(segment))
    })
}

/// The allowlist: step 5i's rated keys below its roots,
/// and the exact parents steps 5j and 5k list. Anything
/// else is refused.
pub(crate) fn check_allowed(
    address: &RegistryKeyAddress,
    kind: RegistryItemKind,
) -> Result<(), RegistryRemovalRefusal> {
    let segments = parse_segments(&address.subpath)?;
    if listed_parent_matches(address, &segments, kind) {
        return Ok(());
    }
    if address.view == RegistryView::View32 && address.hive == RegistryHive::LocalMachine {
        return Err(RegistryRemovalRefusal::WrongView);
    }
    let effective = effective_segments(address, &segments);
    let Some(root_len) = longest_root_match(&effective) else {
        return Err(RegistryRemovalRefusal::NotListed);
    };
    let relative = &effective[root_len..];
    if relative.is_empty() {
        return Err(RegistryRemovalRefusal::NeverListed);
    }
    if relative.len() > 3 {
        return Err(RegistryRemovalRefusal::TooDeep);
    }
    if relative.iter().any(|segment| {
        BLACKLIST
            .iter()
            .any(|listed| listed.eq_ignore_ascii_case(segment))
    }) {
        return Err(RegistryRemovalRefusal::BlacklistedSegment);
    }
    if relative.last().is_some_and(|leaf| {
        NEVER_LISTED
            .iter()
            .any(|listed| listed.eq_ignore_ascii_case(leaf))
    }) {
        return Err(RegistryRemovalRefusal::NeverListed);
    }
    Ok(())
}

fn parse_segments(subpath: &str) -> Result<Vec<&str>, RegistryRemovalRefusal> {
    if subpath.is_empty() || subpath.contains('/') || subpath.chars().any(is_control) {
        return Err(RegistryRemovalRefusal::BadPath);
    }
    let segments: Vec<&str> = subpath.split('\\').collect();
    if segments
        .iter()
        .any(|segment| segment.is_empty() || *segment == "." || *segment == "..")
    {
        return Err(RegistryRemovalRefusal::BadPath);
    }
    Ok(segments)
}

fn is_control(ch: char) -> bool {
    (ch as u32) < 0x20 || ch as u32 == 0x7f
}

/// The segments as the reads open them: a current-user
/// 32-bit view under `Software` opens through the
/// literal `Wow6432Node` path, as
/// `RegistryKeyAddress::open_path` does.
fn effective_segments(address: &RegistryKeyAddress, segments: &[&str]) -> Vec<String> {
    let mut effective: Vec<String> = segments
        .iter()
        .map(|segment| (*segment).to_owned())
        .collect();
    if address.hive == RegistryHive::CurrentUser
        && address.view == RegistryView::View32
        && let Some(first) = effective.first_mut()
        && first.eq_ignore_ascii_case("Software")
    {
        effective.insert(1, "Wow6432Node".to_owned());
    }
    effective
}

fn longest_root_match(effective: &[String]) -> Option<usize> {
    ROOTS
        .iter()
        .filter_map(|root| {
            let matches = root.len() <= effective.len()
                && root
                    .iter()
                    .zip(effective.iter())
                    .all(|(root_segment, segment)| root_segment.eq_ignore_ascii_case(segment));
            matches.then_some(root.len())
        })
        .max()
}
