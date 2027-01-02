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

use upkeepme_core::leftovers::{Leftover, LeftoverKind};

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
