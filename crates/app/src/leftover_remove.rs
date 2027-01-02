//! Removing the leftovers the user ticked, in a second,
//! separate step (steps 5p and 5q).
//!
//! Local items go through `safety::remove_leftovers` with
//! the snapshot or backup captured when the list was shown.
//! Items only the helper may touch — a folder in Program
//! Files, or an item in the machine's registry — go
//! through the helper's leftover requests, which re-prove
//! everything themselves. An item whose capture is missing
//! is kept: the list was never shown as ready to remove
//! it. A failure on one item keeps that item and does not
//! stop the others; recycled items are never counted as
//! freed space.

use std::path::Path;

use apps::uninstall::helper::{ask_leftover_folder, ask_leftover_registry};
use apps::uninstall::{
    LeftoverFolderRequest, LeftoverOutcome, LeftoverRegistryItem, LeftoverRegistryRequest,
};
use safety::{LeftoverRequest, OwnerGuard, RemovalContext, remove_leftovers};

use crate::finished_leftovers::FinishedLeftover;
use crate::leftover_capture::{Captured, HelperTarget};
use crate::real_run::RunFactory;

/// What happened to one ticked item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LeftoverRemovalResult {
    /// Removed: recycled to the Recycle Bin, or a registry
    /// item removed through step 5o or the helper.
    Removed,
    /// Kept, with the reason in plain words.
    Kept { reason: String },
}

/// Removes ticked leftovers. The real implementation
/// touches the PC through the `safety` and helper doors;
/// tests substitute a recording one.
pub trait LeftoverRemover: Send + Sync {
    /// Remove `items` (in order), answering one result per
    /// item in the same order. `window_id` is the window
    /// Windows' prompts belong to, for the helper.
    fn remove(&self, window_id: isize, items: &[FinishedLeftover]) -> Vec<LeftoverRemovalResult>;
}

/// A remover that removes nothing: when no run factory was
/// supplied, there is nothing to remove with.
#[derive(Debug, Default)]
pub struct NoopLeftoverRemover;

impl LeftoverRemover for NoopLeftoverRemover {
    fn remove(&self, _window_id: isize, items: &[FinishedLeftover]) -> Vec<LeftoverRemovalResult> {
        items
            .iter()
            .map(|_| LeftoverRemovalResult::Kept {
                reason: "no removal is available".to_owned(),
            })
            .collect()
    }
}

/// The real remover, over `safety` and the helper.
pub struct RealLeftoverRemover {
    factory: RunFactory,
}

impl RealLeftoverRemover {
    pub fn new(factory: RunFactory) -> Self {
        Self { factory }
    }
}

impl LeftoverRemover for RealLeftoverRemover {
    fn remove(&self, window_id: isize, items: &[FinishedLeftover]) -> Vec<LeftoverRemovalResult> {
        let mut results: Vec<Option<LeftoverRemovalResult>> = vec![None; items.len()];
        let helper: Vec<usize> = items
            .iter()
            .enumerate()
            .filter(|(_, item)| matches!(item.captured, Some(Captured::Helper(_))))
            .map(|(index, _)| index)
            .collect();
        let local: Vec<usize> = (0..items.len())
            .filter(|index| !helper.contains(index))
            .collect();
        for (index, outcome) in self.remove_local(items, &local).into_iter().enumerate() {
            results[local[index]] = Some(outcome);
        }
        for (index, outcome) in self
            .remove_via_helper(window_id, items, &helper)
            .into_iter()
            .enumerate()
        {
            results[helper[index]] = Some(outcome);
        }
        results
            .into_iter()
            .map(|result| {
                result.unwrap_or(LeftoverRemovalResult::Kept {
                    reason: "item was not removed".to_owned(),
                })
            })
            .collect()
    }
}

impl RealLeftoverRemover {
    fn remove_local(
        &self,
        items: &[FinishedLeftover],
        local: &[usize],
    ) -> Vec<LeftoverRemovalResult> {
        // One slot per local item, in `local` order: a
        // request, or the kept reason for an item that was
        // never captured as shown.
        let mut slots: Vec<Option<LeftoverRequest>> = Vec::new();
        let mut kept: Vec<Option<LeftoverRemovalResult>> = Vec::new();
        for &index in local {
            let item = &items[index];
            match &item.captured {
                Some(Captured::FileSystem { shown }) => {
                    slots.push(Some(LeftoverRequest::file_system(
                        item.kind,
                        item.path.clone(),
                        shown.clone(),
                        item.uninstall_key.clone(),
                    )));
                    kept.push(None);
                }
                Some(Captured::Registry { backup }) => {
                    slots.push(Some(LeftoverRequest::registry(backup.clone())));
                    kept.push(None);
                }
                _ => {
                    slots.push(None);
                    kept.push(Some(LeftoverRemovalResult::Kept {
                        reason: "the item was not captured as shown".to_owned(),
                    }));
                }
            }
        }
        let requests: Vec<LeftoverRequest> = slots.into_iter().flatten().collect();
        let Some(context) = removal_context() else {
            return kept
                .into_iter()
                .map(|outcome| {
                    outcome.unwrap_or(LeftoverRemovalResult::Kept {
                        reason: "removal context could not be built".to_owned(),
                    })
                })
                .collect();
        };
        let report = remove_leftovers(&context, requests, OwnerGuard::NoOwner, &|| false);
        let mut report_results = report.results.into_iter();
        kept.into_iter()
            .map(|outcome| {
                outcome.unwrap_or_else(|| match report_results.next() {
                    Some(safety::LeftoverItemOutcome::Recycled(_))
                    | Some(safety::LeftoverItemOutcome::RegistryRemoved(_)) => {
                        LeftoverRemovalResult::Removed
                    }
                    Some(safety::LeftoverItemOutcome::Kept { reason, .. }) => {
                        LeftoverRemovalResult::Kept { reason }
                    }
                    None => LeftoverRemovalResult::Kept {
                        reason: "no removal result for the item".to_owned(),
                    },
                })
            })
            .collect()
    }

    fn remove_via_helper(
        &self,
        window_id: isize,
        items: &[FinishedLeftover],
        helper: &[usize],
    ) -> Vec<LeftoverRemovalResult> {
        let line = (self.factory)(window_id).helper().ok();
        helper
            .iter()
            .map(|&index| {
                let Some(line) = &line else {
                    return LeftoverRemovalResult::Kept {
                        reason: "the helper could not be started".to_owned(),
                    };
                };
                let item = &items[index];
                let Some(key) = &item.uninstall_key else {
                    return LeftoverRemovalResult::Kept {
                        reason: "no uninstall key to prove the entry gone".to_owned(),
                    };
                };
                let outcome = match &item.captured {
                    Some(Captured::Helper(HelperTarget::Folder)) => ask_leftover_folder(
                        line.as_ref(),
                        &LeftoverFolderRequest {
                            path: item.path.clone(),
                            uninstall_key: key.clone(),
                        },
                    ),
                    Some(Captured::Helper(HelperTarget::Registry { address, item })) => {
                        ask_leftover_registry(
                            line.as_ref(),
                            &LeftoverRegistryRequest {
                                address: address.clone(),
                                item: match item {
                                    apps::leftovers::RegistryTargetItem::Key => {
                                        LeftoverRegistryItem::Key
                                    }
                                    apps::leftovers::RegistryTargetItem::Value(name) => {
                                        LeftoverRegistryItem::Value(name.clone())
                                    }
                                },
                                uninstall_key: key.clone(),
                            },
                        )
                    }
                    _ => {
                        return LeftoverRemovalResult::Kept {
                            reason: "the item was not captured as shown".to_owned(),
                        };
                    }
                };
                match outcome {
                    LeftoverOutcome::Recycled | LeftoverOutcome::RegistryRemoved => {
                        LeftoverRemovalResult::Removed
                    }
                    LeftoverOutcome::Kept { reason } => LeftoverRemovalResult::Kept { reason },
                }
            })
            .collect()
    }
}

/// A removal context for the real PC: the user exclusions
/// beside the operation log when the file exists, and the
/// default exclusions always. The same file the helper's
/// leftover door uses.
fn removal_context() -> Option<RemovalContext> {
    let profile = std::env::var_os("USERPROFILE").filter(|value| !value.is_empty())?;
    let exclusion_file = Path::new(&profile)
        .join(".config")
        .join("upkeepme")
        .join("exclusions.txt");
    RemovalContext::from_real(&exclusion_file).ok()
}
