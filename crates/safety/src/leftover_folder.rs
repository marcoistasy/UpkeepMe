//! The ownership gate for leftover folders (step 5m).
//!
//! Port of `Test-MoleLeftoverOwnership`,
//! `Get-MoleInstallOwners` and the non-Program-Files half of
//! `Test-MoleInstallFolder` in `ref/mole/bin/uninstall.ps1`.
//! Mole is GPL-3.0; this is a behaviour port. Mole's
//! function only answers "may this be shown as a leftover";
//! here a pass proves no other installed app or Store
//! package is at, above or below the folder, and a refusal
//! names the reason, so the caller can show the folder for
//! information only, with no tick box.
//!
//! A folder strictly inside Program Files or Program Files
//! (x86) is not judged here at all: [`check_leftover_folder`]
//! delegates to [`check_program_folder`] with
//! [`ProgramFolderClaim::Leftover`], unchanged, and needs
//! the app's uninstall key for that branch. A folder
//! elsewhere must pass [`check_path`] under
//! [`Purpose::Other`] (with the context's exclusions), be a
//! real directory, not a Steam library, and hold only one
//! app's files, and the registered-app inventory must read
//! completely before ownership is judged: an unreadable
//! list is unknown, never empty. Ownership itself reuses
//! [`check_app_ownership`] from [`crate::program_folder`]:
//! install folder, icon and uninstall command, compared by
//! whole path parts in both spellings, at, above or below
//! the folder. When an uninstall key is given, the entry
//! must also be gone, as in the Program Files branch.

use crate::Purpose;
use crate::RefusalReason;
use crate::check::{check_path_with_forms, program_file_forms, resolve_candidate};
use crate::lexical::{folded_eq, is_at_or_below, normalize_lexical, trimmed_variant};
use crate::program_folder::{
    InventorySource, ProgramFolderClaim, ProgramFolderRefusal, check_app_ownership,
    check_entry_gone, recheck_program_folder,
};
use crate::program_folder_content::{ContentRefusal, check_content_free};
use crate::program_folder_inventory::RealInventorySource;
use crate::program_folder_rules::{check_steam_segments, steam_library_on_disk};
use crate::removal::RemovalContext;
use platform::UninstallKey;
use std::fmt;
use std::sync::Arc;

/// Why a leftover folder was refused. Each variant names the
/// folder or the entry responsible, so the caller can show
/// the reason next to the folder. The first variants mirror
/// [`ProgramFolderRefusal`] one for one, because a folder in
/// Program Files is judged by [`check_program_folder`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftoverFolderRefusal {
    /// A lexical, resolution, protection or exclusion refusal
    /// from the shared path rules.
    Path(RefusalReason),
    /// The folder is not strictly inside Program Files or
    /// Program Files (x86) in the spelling named. Only the
    /// Program Files branch produces this, when a final
    /// spelling leads outside both roots.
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
    /// The folder is a Steam library, a `steamapps` folder, or
    /// outside a single game's `steamapps\common\<Game>`.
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
    /// A folder in Program Files was checked without the
    /// app's uninstall key, so its entry could not be
    /// proved gone.
    MissingUninstallKey {
        /// The folder refused.
        path: String,
    },
}

impl fmt::Display for LeftoverFolderRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Path(reason) => write!(f, "leftover folder refused ({reason:?})"),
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
            Self::MissingUninstallKey { path } => {
                write!(f, "no uninstall key to prove the entry gone: {path}")
            }
        }
    }
}

impl std::error::Error for LeftoverFolderRefusal {}

/// Check one leftover folder: in Program Files, through
/// [`check_program_folder`] with
/// [`ProgramFolderClaim::Leftover`] and `registry_key` (so a
/// key is required there); elsewhere, through
/// [`check_path`] and the ownership checks in this module.
/// The registered-app inventory is read fresh from
/// `platform` on every call.
pub fn check_leftover_folder(
    ctx: &RemovalContext,
    path: &str,
    registry_key: Option<&UninstallKey>,
) -> Result<(), LeftoverFolderRefusal> {
    check_with_source(ctx, path, registry_key, Arc::new(RealInventorySource))
}

/// The test-only form of [`check_leftover_folder`]: the
/// inventory source is supplied by the test, so tests never
/// read the real registry.
#[cfg(test)]
pub(crate) fn check_leftover_folder_for_test(
    ctx: &RemovalContext,
    path: &str,
    registry_key: Option<&UninstallKey>,
    source: Arc<dyn InventorySource>,
) -> Result<(), LeftoverFolderRefusal> {
    check_with_source(ctx, path, registry_key, source)
}

fn check_with_source(
    ctx: &RemovalContext,
    path: &str,
    registry_key: Option<&UninstallKey>,
    inventory: Arc<dyn InventorySource>,
) -> Result<(), LeftoverFolderRefusal> {
    let normalized = normalize_lexical(path).map_err(LeftoverFolderRefusal::Path)?;
    match trimmed_variant(&normalized) {
        Ok(None) => {}
        Ok(Some(_)) => return Err(LeftoverFolderRefusal::Path(RefusalReason::UnsafeAlias)),
        Err(err) => return Err(LeftoverFolderRefusal::Path(err)),
    }
    let final_spelling = resolve_candidate(&normalized).map_err(LeftoverFolderRefusal::Path)?;
    let mut spellings = vec![normalized.clone()];
    if !folded_eq(&final_spelling, &normalized) {
        spellings.push(final_spelling);
    }
    let pf_forms = program_file_forms(ctx.locations()).map_err(LeftoverFolderRefusal::Path)?;
    let inside_program_files = spellings.iter().any(|spelling| {
        pf_forms
            .iter()
            .any(|root| is_at_or_below(spelling, root) && !folded_eq(spelling, root))
    });
    if inside_program_files {
        let Some(key) = registry_key else {
            return Err(LeftoverFolderRefusal::MissingUninstallKey { path: normalized });
        };
        // The same full check `check_program_folder` runs,
        // with this call's inventory source.
        return recheck_program_folder(
            ctx,
            path,
            ProgramFolderClaim::Leftover {
                registry_key: key.clone(),
            },
            inventory,
        )
        .map(|_| ())
        .map_err(map_program_folder_refusal);
    }
    check_elsewhere(ctx, path, &normalized, &spellings, registry_key, &inventory)
}

fn check_elsewhere(
    ctx: &RemovalContext,
    path: &str,
    normalized: &str,
    spellings: &[String],
    registry_key: Option<&UninstallKey>,
    inventory: &Arc<dyn InventorySource>,
) -> Result<(), LeftoverFolderRefusal> {
    check_path_with_forms(path, Purpose::Other, ctx.forms(), ctx.exclusions())
        .map_err(LeftoverFolderRefusal::Path)?;
    let metadata = std::fs::symlink_metadata(normalized).map_err(|_| {
        LeftoverFolderRefusal::NotADirectory {
            path: normalized.to_owned(),
        }
    })?;
    if metadata.file_type().is_symlink() {
        return Err(LeftoverFolderRefusal::IsLink {
            path: normalized.to_owned(),
        });
    }
    if !metadata.is_dir() {
        return Err(LeftoverFolderRefusal::NotADirectory {
            path: normalized.to_owned(),
        });
    }
    for spelling in spellings {
        check_steam_segments(spelling, 0).map_err(map_program_folder_refusal)?;
        if steam_library_on_disk(spelling) {
            return Err(LeftoverFolderRefusal::SteamLibrary {
                path: spelling.clone(),
            });
        }
    }
    check_content_free(normalized).map_err(|reason| LeftoverFolderRefusal::ContentNotFree {
        path: normalized.to_owned(),
        reason,
    })?;
    if let Some(key) = registry_key {
        check_entry_gone(inventory, key).map_err(map_program_folder_refusal)?;
    }
    let apps =
        inventory
            .read_inventory()
            .map_err(|err| LeftoverFolderRefusal::InventoryUnreadable {
                entry: err.target.clone(),
            })?;
    for app in &apps {
        check_app_ownership(app, spellings).map_err(map_program_folder_refusal)?;
    }
    Ok(())
}

/// [`ProgramFolderRefusal`] to [`LeftoverFolderRefusal`],
/// one for one: the two checks share the same reasons.
fn map_program_folder_refusal(refusal: ProgramFolderRefusal) -> LeftoverFolderRefusal {
    match refusal {
        ProgramFolderRefusal::Path(reason) => LeftoverFolderRefusal::Path(reason),
        ProgramFolderRefusal::NotInsideProgramFiles { path } => {
            LeftoverFolderRefusal::NotInsideProgramFiles { path }
        }
        ProgramFolderRefusal::SharedOrSystemFolder { path, segment } => {
            LeftoverFolderRefusal::SharedOrSystemFolder { path, segment }
        }
        ProgramFolderRefusal::SteamLibrary { path } => LeftoverFolderRefusal::SteamLibrary { path },
        ProgramFolderRefusal::NotADirectory { path } => {
            LeftoverFolderRefusal::NotADirectory { path }
        }
        ProgramFolderRefusal::IsLink { path } => LeftoverFolderRefusal::IsLink { path },
        ProgramFolderRefusal::ContentNotFree { path, reason } => {
            LeftoverFolderRefusal::ContentNotFree { path, reason }
        }
        ProgramFolderRefusal::UninstallEntryStillPresent { key } => {
            LeftoverFolderRefusal::UninstallEntryStillPresent { key }
        }
        ProgramFolderRefusal::UninstallEntryUnreadable { key } => {
            LeftoverFolderRefusal::UninstallEntryUnreadable { key }
        }
        ProgramFolderRefusal::InventoryUnreadable { entry } => {
            LeftoverFolderRefusal::InventoryUnreadable { entry }
        }
        ProgramFolderRefusal::InstallPathUnresolvable { entry } => {
            LeftoverFolderRefusal::InstallPathUnresolvable { entry }
        }
        ProgramFolderRefusal::OwnedByAnother { entry, path } => {
            LeftoverFolderRefusal::OwnedByAnother { entry, path }
        }
        ProgramFolderRefusal::IconPointsInside { entry, path } => {
            LeftoverFolderRefusal::IconPointsInside { entry, path }
        }
        ProgramFolderRefusal::CommandPointsInside { entry, path } => {
            LeftoverFolderRefusal::CommandPointsInside { entry, path }
        }
        ProgramFolderRefusal::InventoryChanged { path } => {
            LeftoverFolderRefusal::InventoryChanged { path }
        }
        ProgramFolderRefusal::IdentityUnavailable { path } => {
            LeftoverFolderRefusal::IdentityUnavailable { path }
        }
    }
}
