//! The program-folder permission: PLAN section 7, rule 3,
//! first exception.
//!
//! Port of `Test-MoleInstallFolder`,
//! `Test-MoleInstallContentFree`, `Get-MoleInstallOwners`,
//! `Test-UninstallEntryGone` and `Test-MoleLeftoverOwnership`
//! in `ref/mole/bin/uninstall.ps1`. Mole is GPL-3.0; this is
//! a behaviour port. Mole never recycles Program Files
//! folders, so its ownership functions only ever answer
//! "may this be shown as a leftover"; here the same proof
//! mints a [`ProgramFolderPermission`], the only thing that
//! can authorise recycling one folder.
//!
//! Stricter than Mole, as instructed: the folder must be
//! strictly inside Program Files or Program Files (x86) in
//! both its written and final spellings; anything below
//! `Common Files`, `WindowsApps`, `ModifiableWindowsApps` or
//! any Windows-owned folder on Mole's name lists refuses,
//! not only those folders themselves; owner comparison uses
//! both spellings, and an entry with no install folder still
//! refuses when its icon or uninstall command points inside
//! the folder. `safety` reads the registered apps itself
//! through the read-only `platform` wrappers, never from a
//! caller-supplied list. The permission's fields are private,
//! it is not `Clone` and is not serialisable, and only the
//! ownership check in this module can create one. There is
//! no flag and no `Purpose` that turns protection off: the
//! recycle in [`crate::program_folder_recycle`] lifts only
//! the Program Files tree refusal, only for the folder and
//! what is inside it, and repeats the full ownership check
//! first.

use crate::RefusalReason;
use crate::check::{program_file_forms, resolve_candidate};
use crate::lexical::{
    fold_case, folded_eq, is_at_or_below, normalize_lexical, segments_of, trimmed_variant,
};
use crate::program_folder_content::{ContentRefusal, check_content_free};
use crate::program_folder_inventory::{
    RealInventorySource, expand_environment, first_path_token, normalize_folder_path,
};
use crate::program_folder_rules::{
    check_install_folder_names, check_steam_segments, steam_library_on_disk,
};
use crate::removal::RemovalContext;
use platform::{PathSnapshot, PlatformError, UninstallKey};
use std::fmt;
use std::sync::Arc;

/// Which case the caller claims for a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramFolderClaim {
    /// The folder was left behind by an app whose uninstall
    /// registry entry must be confirmed gone.
    Leftover {
        /// The uninstall registry key to check.
        registry_key: UninstallKey,
    },
    /// The user picked an unregistered folder by hand.
    Orphan,
}

/// One registered app as read from the inventory, raw as
/// written. `id` names the entry for refusal messages: a
/// full registry key path for uninstall entries, or the
/// package name for Store packages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct RegisteredApp {
    pub id: String,
    pub install_location: Option<String>,
    pub display_icon: Option<String>,
    pub uninstall_string: Option<String>,
    pub quiet_uninstall_string: Option<String>,
}

/// Whether an uninstall key is gone, as read for a
/// leftover check.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum UninstallEntryState {
    /// The key does not exist.
    NotFound,
    /// The key exists; `None` means the value is absent.
    Present {
        display_name: Option<String>,
        uninstall_string: Option<String>,
        quiet_uninstall_string: Option<String>,
    },
}

/// The registered-app inventory, read fresh on every call.
/// The production implementation is
/// [`RealInventorySource`](crate::program_folder_inventory::RealInventorySource);
/// tests use a fake that only exists in test code.
pub(crate) trait InventorySource: Send + Sync {
    /// Every uninstall entry and Store package, or an error
    /// naming the entry that could not be read.
    fn read_inventory(&self) -> Result<Vec<RegisteredApp>, PlatformError>;
    /// The state of one uninstall key. A read error is an
    /// error, never "not found".
    fn uninstall_entry_state(
        &self,
        key: &UninstallKey,
    ) -> Result<UninstallEntryState, PlatformError>;
}

/// Why a program folder was refused. Each variant names the
/// folder or the entry responsible, so the app can explain
/// the refusal in its own words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProgramFolderRefusal {
    /// A lexical, resolution or other path refusal, from
    /// the shared path rules.
    Path(RefusalReason),
    /// The folder is not strictly inside Program Files or
    /// Program Files (x86) in the spelling named.
    NotInsideProgramFiles {
        /// The spelling that is outside.
        path: String,
    },
    /// A segment of the folder is a shared, system or
    /// Windows-owned folder name from Mole's lists.
    SharedOrSystemFolder {
        /// The spelling refused.
        path: String,
        /// The segment that matched, as read.
        segment: String,
    },
    /// The folder is a Steam library, a `steamapps` folder,
    /// or outside a single game's `steamapps\common\<Game>`.
    SteamLibrary {
        /// The spelling refused.
        path: String,
    },
    /// The path is not a directory.
    NotADirectory {
        /// The path refused.
        path: String,
    },
    /// The folder itself is a junction or symbolic link.
    IsLink {
        /// The link's path.
        path: String,
    },
    /// The folder's contents do not prove it holds one app.
    ContentNotFree {
        /// The folder refused.
        path: String,
        /// The content reason.
        reason: ContentRefusal,
    },
    /// A leftover's uninstall entry is still present.
    UninstallEntryStillPresent {
        /// The registry key still present.
        key: String,
    },
    /// A leftover's uninstall entry could not be read, which
    /// counts as still there.
    UninstallEntryUnreadable {
        /// The registry key that could not be read.
        key: String,
    },
    /// The registered-app inventory could not be read
    /// completely.
    InventoryUnreadable {
        /// The entry or root that could not be read.
        entry: String,
    },
    /// An entry's install folder cannot be resolved.
    InstallPathUnresolvable {
        /// The entry responsible.
        entry: String,
    },
    /// Another app is at, above or below the folder.
    OwnedByAnother {
        /// The entry responsible.
        entry: String,
        /// The owner spelling that overlaps the folder.
        path: String,
    },
    /// An entry's icon points inside the folder.
    IconPointsInside {
        /// The entry responsible.
        entry: String,
        /// The icon path, as read.
        path: String,
    },
    /// An entry's uninstall command points inside the folder.
    CommandPointsInside {
        /// The entry responsible.
        entry: String,
        /// The command token that points inside, as read.
        path: String,
    },
    /// The registered-app inventory changed since the
    /// permission was checked.
    InventoryChanged {
        /// The folder kept.
        path: String,
    },
    /// The folder's identity could not be bound.
    IdentityUnavailable {
        /// The path that could not be bound.
        path: String,
    },
}

impl fmt::Display for ProgramFolderRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path(reason) => write!(f, "program folder refused ({reason:?})"),
            Self::NotInsideProgramFiles { path } => {
                write!(f, "not strictly inside Program Files: {path}")
            }
            Self::SharedOrSystemFolder { path, segment } => {
                write!(f, "shared or system folder {segment} in: {path}")
            }
            Self::SteamLibrary { path } => write!(f, "Steam library folder: {path}"),
            Self::NotADirectory { path } => write!(f, "not a directory: {path}"),
            Self::IsLink { path } => write!(f, "folder is a link: {path}"),
            Self::ContentNotFree { path, reason } => {
                write!(f, "contents do not prove one app ({reason:?}): {path}")
            }
            Self::UninstallEntryStillPresent { key } => {
                write!(f, "uninstall entry still present: {key}")
            }
            Self::UninstallEntryUnreadable { key } => {
                write!(f, "uninstall entry unreadable: {key}")
            }
            Self::InventoryUnreadable { entry } => {
                write!(f, "registered-app inventory unreadable at: {entry}")
            }
            Self::InstallPathUnresolvable { entry } => {
                write!(f, "install path unresolvable for: {entry}")
            }
            Self::OwnedByAnother { entry, path } => {
                write!(f, "owned by another app ({entry}): {path}")
            }
            Self::IconPointsInside { entry, path } => {
                write!(f, "icon of {entry} points inside: {path}")
            }
            Self::CommandPointsInside { entry, path } => {
                write!(f, "uninstall command of {entry} points inside: {path}")
            }
            Self::InventoryChanged { path } => {
                write!(f, "registered apps changed since the check: {path}")
            }
            Self::IdentityUnavailable { path } => {
                write!(f, "identity could not be bound: {path}")
            }
        }
    }
}

impl std::error::Error for ProgramFolderRefusal {}

/// Proof that one folder may be recycled, and nothing else.
/// The fields are private: the path and identity bound by
/// the ownership check, the claim made for it, the inventory
/// source to re-read at recycle time, and the fingerprint
/// of the inventory that was read. It is deliberately not
/// `Clone` and not serialisable, so a permission cannot be
/// duplicated, stored, or replayed later; the only way to
/// get one is [`check_program_folder`], and the only way
/// to use one is to hand it to
/// [`recycle_program_folder`](crate::program_folder_recycle::recycle_program_folder),
/// which consumes it and repeats the full check.
pub struct ProgramFolderPermission {
    path: String,
    snapshot: PathSnapshot,
    claim: ProgramFolderClaim,
    inventory: Arc<dyn InventorySource>,
    fingerprint: Vec<String>,
}

impl fmt::Debug for ProgramFolderPermission {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProgramFolderPermission")
            .field("path", &self.path)
            .field("claim", &self.claim)
            .finish_non_exhaustive()
    }
}

impl ProgramFolderPermission {
    /// The normalized path the permission was checked for.
    pub fn path(&self) -> &str {
        &self.path
    }

    pub(crate) fn snapshot(&self) -> &PathSnapshot {
        &self.snapshot
    }

    pub(crate) fn claim(&self) -> &ProgramFolderClaim {
        &self.claim
    }

    pub(crate) fn inventory(&self) -> &Arc<dyn InventorySource> {
        &self.inventory
    }

    pub(crate) fn fingerprint(&self) -> &[String] {
        &self.fingerprint
    }
}

/// Run the full ownership check for `path` under the real
/// inventory, reading the registered apps through
/// `platform`. On success the returned permission is the
/// only authorisation to recycle this one folder; see
/// [`ProgramFolderPermission`].
pub fn check_program_folder(
    ctx: &RemovalContext,
    path: &str,
    claim: ProgramFolderClaim,
) -> Result<ProgramFolderPermission, ProgramFolderRefusal> {
    check_with_source(ctx, path, claim, Arc::new(RealInventorySource))
}

/// The test-only form of [`check_program_folder`]: the
/// inventory source is supplied by the test, so tests never
/// read the real registry to build a permission.
#[cfg(test)]
pub(crate) fn check_program_folder_for_test(
    ctx: &RemovalContext,
    path: &str,
    claim: ProgramFolderClaim,
    source: Arc<dyn InventorySource>,
) -> Result<ProgramFolderPermission, ProgramFolderRefusal> {
    check_with_source(ctx, path, claim, source)
}

/// Re-run the full ownership check with the inventory source
/// a permission was checked against. The program-folder
/// recycle calls this immediately before recycling, so the
/// repeated check reads the same source (real in production,
/// fake in tests) as the original check.
pub(crate) fn recheck_program_folder(
    ctx: &RemovalContext,
    path: &str,
    claim: ProgramFolderClaim,
    inventory: Arc<dyn InventorySource>,
) -> Result<ProgramFolderPermission, ProgramFolderRefusal> {
    check_with_source(ctx, path, claim, inventory)
}

fn check_with_source(
    ctx: &RemovalContext,
    path: &str,
    claim: ProgramFolderClaim,
    inventory: Arc<dyn InventorySource>,
) -> Result<ProgramFolderPermission, ProgramFolderRefusal> {
    let normalized = normalize_lexical(path).map_err(ProgramFolderRefusal::Path)?;
    match trimmed_variant(&normalized) {
        Ok(None) => {}
        Ok(Some(_)) => return Err(ProgramFolderRefusal::Path(RefusalReason::UnsafeAlias)),
        Err(err) => return Err(ProgramFolderRefusal::Path(err)),
    }
    let pf_forms = program_file_forms(ctx.locations()).map_err(ProgramFolderRefusal::Path)?;
    let final_spelling = resolve_candidate(&normalized).map_err(ProgramFolderRefusal::Path)?;
    let mut spellings = vec![normalized.clone()];
    if !folded_eq(&final_spelling, &normalized) {
        spellings.push(final_spelling);
    }
    for spelling in &spellings {
        let Some(root) = pf_forms
            .iter()
            .find(|root| is_at_or_below(spelling, root) && !folded_eq(spelling, root))
        else {
            return Err(ProgramFolderRefusal::NotInsideProgramFiles {
                path: spelling.clone(),
            });
        };
        // Name and Steam checks apply only to the segments
        // below the Program Files root: ancestors above it
        // (a test's temporary folder, say) are not this
        // folder's segments.
        let below = segments_of(root).len();
        check_install_folder_names(spelling, below)?;
        check_steam_segments(spelling, below)?;
    }
    for spelling in &spellings {
        if steam_library_on_disk(spelling) {
            return Err(ProgramFolderRefusal::SteamLibrary {
                path: spelling.clone(),
            });
        }
    }
    let metadata = std::fs::symlink_metadata(&normalized).map_err(|_| {
        ProgramFolderRefusal::NotADirectory {
            path: normalized.clone(),
        }
    })?;
    if metadata.file_type().is_symlink() {
        return Err(ProgramFolderRefusal::IsLink {
            path: normalized.clone(),
        });
    }
    if !metadata.is_dir() {
        return Err(ProgramFolderRefusal::NotADirectory {
            path: normalized.clone(),
        });
    }
    check_content_free(&normalized).map_err(|reason| ProgramFolderRefusal::ContentNotFree {
        path: normalized.clone(),
        reason,
    })?;
    if let ProgramFolderClaim::Leftover { registry_key } = &claim {
        check_entry_gone(&inventory, registry_key)?;
    }
    let apps =
        inventory
            .read_inventory()
            .map_err(|err| ProgramFolderRefusal::InventoryUnreadable {
                entry: err.target.clone(),
            })?;
    for app in &apps {
        check_app_ownership(app, &spellings)?;
    }
    let snapshot = platform::snapshot(&normalized, false).map_err(|_| {
        ProgramFolderRefusal::IdentityUnavailable {
            path: normalized.clone(),
        }
    })?;
    Ok(ProgramFolderPermission {
        path: normalized,
        snapshot,
        claim,
        inventory,
        fingerprint: inventory_fingerprint(&apps),
    })
}

/// Port of `Test-UninstallEntryGone`: the key is gone when
/// it does not exist, when its `DisplayName` is blank, or
/// when both uninstall strings are blank. Any read error
/// counts as still there.
fn check_entry_gone(
    inventory: &Arc<dyn InventorySource>,
    key: &UninstallKey,
) -> Result<(), ProgramFolderRefusal> {
    match inventory.uninstall_entry_state(key) {
        Ok(UninstallEntryState::NotFound) => Ok(()),
        Ok(UninstallEntryState::Present {
            display_name,
            uninstall_string,
            quiet_uninstall_string,
        }) => {
            let display_blank = display_name
                .as_deref()
                .is_none_or(|value| value.trim().is_empty());
            let commands_blank = uninstall_string
                .as_deref()
                .is_none_or(|value| value.trim().is_empty())
                && quiet_uninstall_string
                    .as_deref()
                    .is_none_or(|value| value.trim().is_empty());
            if display_blank || commands_blank {
                Ok(())
            } else {
                Err(ProgramFolderRefusal::UninstallEntryStillPresent {
                    key: key.to_string(),
                })
            }
        }
        Err(_) => Err(ProgramFolderRefusal::UninstallEntryUnreadable {
            key: key.to_string(),
        }),
    }
}

/// Whether one registered app owns the folder, by its
/// install folder, its icon, or its uninstall command.
fn check_app_ownership(
    app: &RegisteredApp,
    spellings: &[String],
) -> Result<(), ProgramFolderRefusal> {
    if let Some(raw) = &app.install_location
        && !raw.trim().is_empty()
    {
        let Some(normalized) = normalize_folder_path(raw) else {
            return Err(ProgramFolderRefusal::InstallPathUnresolvable {
                entry: app.id.clone(),
            });
        };
        let owner_spellings = owner_spellings(&normalized, &app.id)?;
        if let Some(overlap) = overlapping_spelling(&owner_spellings, spellings) {
            return Err(ProgramFolderRefusal::OwnedByAnother {
                entry: app.id.clone(),
                path: overlap,
            });
        }
    }
    if let Some(icon) = &app.display_icon
        && let Some(path) = icon_points_inside(icon, spellings)
    {
        return Err(ProgramFolderRefusal::IconPointsInside {
            entry: app.id.clone(),
            path,
        });
    }
    for command in [&app.uninstall_string, &app.quiet_uninstall_string]
        .into_iter()
        .flatten()
    {
        if let Some(path) = command_points_inside(command, spellings) {
            return Err(ProgramFolderRefusal::CommandPointsInside {
                entry: app.id.clone(),
                path,
            });
        }
    }
    Ok(())
}

/// The written spelling of an install folder plus its final
/// spelling. A folder that exists but cannot be resolved
/// refuses, naming the entry.
fn owner_spellings(normalized: &str, entry: &str) -> Result<Vec<String>, ProgramFolderRefusal> {
    match platform::final_path(normalized) {
        Ok(platform::ResolvedPath::NotFound) => Ok(vec![normalized.to_owned()]),
        Ok(platform::ResolvedPath::Resolved(resolved)) => {
            let resolved = normalize_lexical(&resolved).map_err(ProgramFolderRefusal::Path)?;
            if folded_eq(&resolved, normalized) {
                Ok(vec![normalized.to_owned()])
            } else {
                Ok(vec![normalized.to_owned(), resolved])
            }
        }
        Ok(platform::ResolvedPath::Unresolvable) | Err(_) => {
            Err(ProgramFolderRefusal::InstallPathUnresolvable {
                entry: entry.to_owned(),
            })
        }
    }
}

/// The first owner spelling that is at, above or below any
/// candidate spelling.
fn overlapping_spelling(owner: &[String], candidate: &[String]) -> Option<String> {
    owner
        .iter()
        .find(|owner_spelling| {
            candidate.iter().any(|candidate_spelling| {
                is_at_or_below(owner_spelling, candidate_spelling)
                    || is_at_or_below(candidate_spelling, owner_spelling)
            })
        })
        .cloned()
}

/// Whether an icon value points inside the folder, by its
/// written or final spelling. Returns the icon path as
/// read. A value that is not an absolute path cannot be
/// proved inside and is skipped.
fn icon_points_inside(icon: &str, spellings: &[String]) -> Option<String> {
    let token = first_path_token(icon)?;
    let normalized = normalize_folder_path(&token)?;
    for spelling in token_spellings(&normalized) {
        if spellings
            .iter()
            .any(|candidate| is_at_or_below(&spelling, candidate))
        {
            return Some(token);
        }
    }
    None
}

/// Whether an uninstall command points inside the folder:
/// any path token inside it, or the folder itself named
/// anywhere in the command. Returns the offending token as
/// read, or the candidate spelling for a substring match.
fn command_points_inside(command: &str, spellings: &[String]) -> Option<String> {
    let resolve = |path: &str| match platform::final_path(path) {
        Ok(platform::ResolvedPath::Resolved(resolved)) => Some(resolved),
        _ => None,
    };
    command_points_inside_with(command, spellings, &expand_environment, &resolve)
}

/// [`command_points_inside`] with the environment expansion
/// and the final-path resolver supplied, so tests can expand
/// `%ProgramFiles%` to a fake root and resolve an 8.3 short
/// name without touching the real machine.
pub(crate) fn command_points_inside_with(
    command: &str,
    spellings: &[String],
    expand: &dyn Fn(&str) -> String,
    resolve: &dyn Fn(&str) -> Option<String>,
) -> Option<String> {
    for token in extract_command_tokens(command) {
        if token_points_inside(&token, spellings, resolve) {
            return Some(token);
        }
    }
    let expanded = expand(command).replace('/', "\\");
    for candidate in spellings {
        if contains_expanded_path(&expanded, candidate) {
            return Some(candidate.clone());
        }
    }
    None
}

/// Whether a path token is inside any candidate folder, by
/// its written spelling or by the final spelling `resolve`
/// returns for it (which is how a short 8.3 argument is
/// judged). Unresolvable tokens are judged on what was
/// written only.
fn token_points_inside(
    token: &str,
    spellings: &[String],
    resolve: &dyn Fn(&str) -> Option<String>,
) -> bool {
    let Some(normalized) = normalize_folder_path(token) else {
        return false;
    };
    let mut candidates = vec![normalized.clone()];
    if let Some(resolved) = resolve(&normalized)
        && let Ok(resolved) = normalize_lexical(&resolved)
        && !folded_eq(&resolved, &normalized)
    {
        candidates.push(resolved);
    }
    candidates.iter().any(|spelling| {
        spellings
            .iter()
            .any(|candidate| is_at_or_below(spelling, candidate))
    })
}

/// The tokens of an uninstall command: whitespace-delimited
/// pieces, with quoted strings kept whole and `=` splitting
/// a switch from its value, so `--dir=<path>` yields the
/// path as its own token. Quotes are stripped; everything
/// else is kept as written.
fn extract_command_tokens(command: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    for ch in command.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            _ if !in_quotes && ch.is_whitespace() => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ if !in_quotes && ch == '=' => {
                if !current.is_empty() {
                    tokens.push(std::mem::take(&mut current));
                }
            }
            _ => current.push(ch),
        }
    }
    if !current.is_empty() {
        tokens.push(current);
    }
    tokens
}

/// Whether already-expanded, backslash-only `text` names
/// `candidate` anywhere, ignoring letter case. The match
/// must be followed by a separator, a quote, a space, a
/// comma or the end of the text, so a longer segment such as
/// `Acme Tools2` is a different folder. A match followed by
/// anything else cannot be proved to be a different folder,
/// so it refuses: when unsure, refuse.
fn contains_expanded_path(text: &str, candidate: &str) -> bool {
    let folded_text = fold_case(text);
    let folded_candidate = fold_case(candidate);
    let mut start = 0;
    while let Some(offset) = folded_text[start..].find(&folded_candidate) {
        let end = start + offset + folded_candidate.len();
        match folded_text[end..].chars().next() {
            None => return true,
            Some(c) if matches!(c, '\\' | '"' | '\'' | ' ' | '\t' | ',') => return true,
            Some(c) if c.is_alphanumeric() || c == '_' => {
                // A longer segment name: a different folder.
                start = end;
            }
            Some(_) => return true,
        }
    }
    false
}

/// The written spelling of a path token plus its final
/// spelling when it resolves. Unresolvable tokens fall back
/// to the written spelling only: an icon or command that
/// cannot be resolved is judged on what was written.
fn token_spellings(normalized: &str) -> Vec<String> {
    match platform::final_path(normalized) {
        Ok(platform::ResolvedPath::Resolved(resolved)) => match normalize_lexical(&resolved) {
            Ok(resolved) if !folded_eq(&resolved, normalized) => {
                vec![normalized.to_owned(), resolved]
            }
            _ => vec![normalized.to_owned()],
        },
        _ => vec![normalized.to_owned()],
    }
}

/// A canonical, order-independent fingerprint of the
/// inventory as read: every entry's raw fields, sorted.
/// Any app added, removed or changed changes it.
fn inventory_fingerprint(apps: &[RegisteredApp]) -> Vec<String> {
    let mut lines: Vec<String> = apps
        .iter()
        .map(|app| {
            format!(
                "{}|{}|{}|{}|{}",
                app.id,
                app.install_location.as_deref().unwrap_or(""),
                app.display_icon.as_deref().unwrap_or(""),
                app.uninstall_string.as_deref().unwrap_or(""),
                app.quiet_uninstall_string.as_deref().unwrap_or(""),
            )
        })
        .collect();
    lines.sort();
    lines
}

impl PartialEq for ProgramFolderPermission {
    fn eq(&self, other: &Self) -> bool {
        self.path == other.path
            && self.snapshot == other.snapshot
            && self.claim == other.claim
            && self.fingerprint == other.fingerprint
    }
}
