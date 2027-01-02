//! May a leftover folder be ticked? (step 5m)
//!
//! `safety` decides: a folder in Program Files through
//! `check_program_folder` with
//! `ProgramFolderClaim::Leftover`, a folder elsewhere
//! through `check_leftover_folder`. This module only
//! applies that decision to a found list. A folder that
//! fails keeps its rating and stays listed, marked
//! untickable with the refusal's reason to show beside
//! it; a folder that passes is left exactly as the
//! search found it. Non-folder items are not ownership
//! checked here, and no score is changed: a score is
//! how likely a match is, not a permission.
//!
//! Orphans (step 5s) go through the same shape with the
//! `Orphan` claim: [`apply_orphan_ownership`] checks
//! only items the orphan search marked `orphan`, and
//! never pre-ticks anything: the caller decides the
//! tick, the search does not.

use upkeepme_core::leftovers::{Leftover, LeftoverKind};

use safety::{ProgramFolderClaim, RemovalContext, check_program_folder};

/// Apply the ownership check to every folder in
/// `leftovers`. `check` is the caller's `safety` check
/// for one path, returning `Err` with the reason in
/// plain words when the folder may not be ticked. A
/// failure calls [`Leftover::mark_untickable`]; a pass
/// changes nothing.
pub fn apply_folder_ownership(
    leftovers: &mut [Leftover],
    check: &dyn Fn(&str) -> Result<(), String>,
) {
    for leftover in leftovers.iter_mut() {
        if leftover.kind != LeftoverKind::Folder {
            continue;
        }
        if let Err(reason) = check(&leftover.location) {
            leftover.mark_untickable(reason);
        }
    }
}

/// Apply the `Orphan` ownership check to every orphan
/// folder in `leftovers`. `check` is the caller's
/// `safety::check_program_folder` with
/// `ProgramFolderClaim::Orphan` for one path, returning
/// `Err` with the reason in plain words when the
/// folder may not be ticked. A failure calls
/// [`Leftover::mark_untickable`]; a pass changes
/// nothing, and no item is ticked here: orphans are
/// never ticked beforehand. Items the orphan search did
/// not mark `orphan` are not checked: leftovers go
/// through [`apply_folder_ownership`] instead.
pub fn apply_orphan_ownership(
    leftovers: &mut [Leftover],
    check: &dyn Fn(&str) -> Result<(), String>,
) {
    for leftover in leftovers.iter_mut() {
        if leftover.kind != LeftoverKind::Folder || !leftover.orphan {
            continue;
        }
        if let Err(reason) = check(&leftover.location) {
            leftover.mark_untickable(reason);
        }
    }
}

/// [`apply_orphan_ownership`] with the real `safety` check:
/// `check_program_folder` with `ProgramFolderClaim::Orphan`,
/// reading the complete registered-app inventory itself.
/// A caller that asks for the orphan search gates its
/// found list with this, and only with this claim.
pub fn gate_orphans(leftovers: &mut [Leftover], ctx: &RemovalContext) {
    apply_orphan_ownership(leftovers, &|path| {
        check_program_folder(ctx, path, ProgramFolderClaim::Orphan)
            .map(|_| ())
            .map_err(|err| err.to_string())
    });
}
