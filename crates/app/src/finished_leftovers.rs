//! The Finished screen's leftover list: one state shared by
//! the demo and the real run, turning a found list into the
//! rows the window shows.
//!
//! The rules are step 5r's, from `docs/phases/steps/PHASE5-STEPS.md`:
//!
//! - A rating is how likely a match is, not a permission. An
//!   item is ticked beforehand only when it is Good or better
//!   *and* `tickable` (the step 5m ownership check passed, and
//!   the item was not refused for another reason). Questionable,
//!   Uncertain and Unknown items are never ticked beforehand.
//! - Uncertain items (confidence `Bad`) stay hidden until the
//!   user turns on "Show uncertain items".
//! - An unreadable list (`unreadable`) means unknown: every
//!   item is shown without a tick box and nothing is ticked
//!   beforehand, whatever its rating.
//! - The action button names what it does and is enabled only
//!   while `Feature::Leftovers` is on and at least one item is
//!   ticked.
//!
//! The state holds every item, in found order. The window is
//! pushed only the visible ones, and a toggle or expand command
//! names a visible index: the state maps it back to the item
//! in the full list, so hiding items never shifts a tick onto
//! the wrong row.

use upkeepme_core::demo::DemoLeftover;
use upkeepme_core::leftovers::{ConfidenceLevel, Leftover, LeftoverKind};

use crate::leftover_capture::{Captured, LeftoverCapture};
use crate::leftover_remove::LeftoverRemovalResult;
use crate::{IconName, LeftoverItem};

/// One leftover, ready for the window. `size_bytes` is kept for
/// the record the demo writes when the user is done; the
/// window shows `Unknown` when it is `None`, never `0`.
#[derive(Clone, Debug, PartialEq)]
pub struct FinishedLeftover {
    pub path: String,
    pub icon: IconName,
    pub level: ConfidenceLevel,
    /// Every reason in plain words, in found order.
    pub reasons: Vec<String>,
    pub size_bytes: Option<u64>,
    /// `tickable` from the found item, and `false` when the
    /// list was unreadable.
    pub tickable: bool,
    /// A Program Files orphan (step 5s): never ticked
    /// beforehand, whatever its rating.
    pub orphan: bool,
    pub selected: bool,
    pub expanded: bool,
    /// Confidence `Bad`: hidden until "Show uncertain items".
    pub uncertain: bool,
    /// The found kind, for the record.
    pub kind: LeftoverKind,
    /// The app the item may belong to, from the found list.
    pub app_id: String,
    /// The removed app's uninstall key, when the run's
    /// before-run snapshot knew one: the proof step 5m
    /// and the helper need that the entry is gone.
    pub uninstall_key: Option<platform::UninstallKey>,
    /// The item as shown, captured when the list was
    /// shown (step 5p). `None` until capture runs, and
    /// for the demo, which removes nothing.
    pub captured: Option<Captured>,
}

impl FinishedLeftover {
    /// The one-line reason under the path: the first reason,
    /// the refusal reason when untickable, or that there was
    /// no reason at all.
    fn summary(&self) -> String {
        if let Some(first) = self.reasons.first() {
            return first.clone();
        }
        "No reasons given".to_owned()
    }

    /// Mark the item untickable, with `reason` shown as
    /// one of its reasons and its tick taken off.
    fn mark_untickable(&mut self, reason: String) {
        self.tickable = false;
        self.selected = false;
        self.reasons.push(reason);
    }

    /// The rating number the window uses: 0 Very good, 1 Good,
    /// 2 Questionable, 3 Uncertain, 4 Unknown.
    fn rating(&self) -> i32 {
        match self.level {
            ConfidenceLevel::VeryGood => 0,
            ConfidenceLevel::Good => 1,
            ConfidenceLevel::Questionable => 2,
            ConfidenceLevel::Bad => 3,
            ConfidenceLevel::Unknown => 4,
        }
    }

    /// Whether this item may be ticked beforehand: Good or
    /// better, and tickable. Questionable and Uncertain items
    /// are never ticked beforehand.
    fn pre_ticked(level: ConfidenceLevel, tickable: bool) -> bool {
        tickable && matches!(level, ConfidenceLevel::Good | ConfidenceLevel::VeryGood)
    }

    fn row(&self) -> LeftoverItem {
        LeftoverItem {
            path: self.path.as_str().into(),
            reason: self.summary().into(),
            reasons: self.reasons.join("; ").into(),
            icon: self.icon,
            rating: self.rating(),
            size: size_text(self.size_bytes).into(),
            selected: self.selected,
            expanded: self.expanded,
            uncertain: self.uncertain,
            locked: !self.tickable,
        }
    }
}

fn size_text(size: Option<u64>) -> String {
    match size {
        Some(bytes) => upkeepme_core::demo::format_size(bytes),
        None => "Unknown".to_owned(),
    }
}

impl From<&Leftover> for FinishedLeftover {
    fn from(leftover: &Leftover) -> Self {
        let level = leftover.confidence();
        let mut item = Self {
            path: leftover.location.clone(),
            icon: icon_for(leftover.kind),
            level,
            reasons: leftover
                .reasons
                .iter()
                .map(|reason| reason.reason().to_owned())
                .collect(),
            size_bytes: None,
            tickable: leftover.tickable,
            orphan: leftover.orphan,
            selected: false,
            expanded: false,
            uncertain: level == ConfidenceLevel::Bad,
            kind: leftover.kind,
            app_id: leftover.app_id.clone(),
            uninstall_key: None,
            captured: None,
        };
        // An untickable item shows why, beside its reasons.
        if !item.tickable
            && let Some(reason) = &leftover.untickable_reason
        {
            item.reasons.push(reason.clone());
        }
        // Orphans are never ticked beforehand (step 5s),
        // however good their rating: the user asks for
        // this search and chooses each folder by hand.
        item.selected = !item.orphan && Self::pre_ticked(level, item.tickable);
        item
    }
}

fn icon_for(kind: LeftoverKind) -> IconName {
    match kind {
        LeftoverKind::RegistryKey | LeftoverKind::RegistryValue => IconName::Registry,
        _ => IconName::Folder,
    }
}

impl From<&DemoLeftover> for FinishedLeftover {
    fn from(demo: &DemoLeftover) -> Self {
        // The demo's ratings: 0 Very good, 1 Good, 2 Questionable,
        // 3 In use (the row that stays, shown as Uncertain).
        let level = match demo.rating {
            0 => ConfidenceLevel::VeryGood,
            1 => ConfidenceLevel::Good,
            2 => ConfidenceLevel::Questionable,
            _ => ConfidenceLevel::Bad,
        };
        let tickable = !demo.locked;
        Self {
            path: demo.path.clone(),
            icon: if demo.kind == "registry" {
                IconName::Registry
            } else {
                IconName::Folder
            },
            level,
            reasons: vec![demo.reason.clone()],
            size_bytes: demo.size_bytes,
            tickable,
            orphan: false,
            selected: FinishedLeftover::pre_ticked(level, tickable),
            expanded: false,
            uncertain: level == ConfidenceLevel::Bad,
            kind: if demo.kind == "registry" {
                LeftoverKind::RegistryKey
            } else {
                LeftoverKind::Folder
            },
            app_id: String::new(),
            uninstall_key: None,
            captured: None,
        }
    }
}

/// The Finished leftover list, in found order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FinishedLeftovers {
    pub items: Vec<FinishedLeftover>,
    pub show_uncertain: bool,
    /// `Feature::Leftovers` is on for this start.
    pub leftovers_on: bool,
    /// The list could not be read completely, so it is unknown.
    pub unreadable: bool,
}

impl FinishedLeftovers {
    /// An empty list, for a run whose search has not run yet.
    pub fn empty(leftovers_on: bool) -> Self {
        Self {
            leftovers_on,
            ..Self::default()
        }
    }

    /// From a step 5l list, as found. When `unreadable`, every
    /// item loses its tick box and its pre-tick, whatever its
    /// rating: a list that could not be read is unknown.
    /// Tests only: the run uses `from_leftovers_with_keys`.
    #[cfg(test)]
    pub fn from_leftovers(leftovers: &[Leftover], leftovers_on: bool, unreadable: bool) -> Self {
        Self::from_leftovers_with_keys(leftovers, leftovers_on, unreadable, &[])
    }

    /// From a step 5l list, with the removed app's uninstall
    /// key for each app ID (`keys`), as the before-run
    /// snapshot knew it. An ID with no key keeps `None`:
    /// the item stays listed, and removal keeps it.
    pub fn from_leftovers_with_keys(
        leftovers: &[Leftover],
        leftovers_on: bool,
        unreadable: bool,
        keys: &[(String, Option<platform::UninstallKey>)],
    ) -> Self {
        let mut items: Vec<FinishedLeftover> =
            leftovers.iter().map(FinishedLeftover::from).collect();
        for item in &mut items {
            item.uninstall_key = keys
                .iter()
                .find(|(app_id, _)| *app_id == item.app_id)
                .and_then(|(_, key)| key.clone());
        }
        if unreadable {
            for item in &mut items {
                item.tickable = false;
                item.selected = false;
            }
        }
        Self {
            items,
            show_uncertain: false,
            leftovers_on,
            unreadable,
        }
    }

    /// Capture every tickable item as shown, through
    /// `capture`. A capture failure shows the item without
    /// a tick box and with the failure as a reason: the
    /// item is unknown, never ready to remove.
    pub fn capture_all(&mut self, capture: &dyn LeftoverCapture) {
        for item in &mut self.items {
            if !item.tickable || item.captured.is_some() {
                continue;
            }
            match capture.capture(item.kind, &item.path) {
                Ok(captured) => item.captured = Some(captured),
                Err(reason) => item.mark_untickable(reason),
            }
        }
    }

    /// The ticked, tickable items, in list order: what a
    /// Remove asks for.
    pub fn selected_items(&self) -> Vec<FinishedLeftover> {
        self.items
            .iter()
            .filter(|item| item.selected && item.tickable)
            .cloned()
            .collect()
    }

    /// Apply a removal's results, paired in order with
    /// [`selected_items`]: removed items leave the list,
    /// kept items stay but are unticked. A result list
    /// that does not match the selection changes nothing.
    pub fn apply_removal(&mut self, results: &[LeftoverRemovalResult]) {
        if results.len() != self.selected_items().len() {
            return;
        }
        let mut index = 0;
        self.items.retain_mut(|item| {
            if !item.selected || !item.tickable {
                return true;
            }
            let removed = matches!(results.get(index), Some(LeftoverRemovalResult::Removed));
            index += 1;
            if removed {
                false
            } else {
                item.selected = false;
                true
            }
        });
    }

    /// From the demo's five leftovers.
    pub fn from_demo(leftovers: &[DemoLeftover]) -> Self {
        // Demo mode only: the button never removes anything, it
        // only records the pretend run, so the list is shown
        // as if leftovers were on.
        Self {
            items: leftovers.iter().map(FinishedLeftover::from).collect(),
            show_uncertain: false,
            leftovers_on: true,
            unreadable: false,
        }
    }

    /// Whether any item is an Uncertain one.
    pub fn has_uncertain(&self) -> bool {
        self.items.iter().any(|item| item.uncertain)
    }

    /// The full-list indexes of the items the window shows
    /// now: Uncertain items only when "Show uncertain items"
    /// is on.
    pub fn visible(&self) -> Vec<usize> {
        self.items
            .iter()
            .enumerate()
            .filter(|(_, item)| self.show_uncertain || !item.uncertain)
            .map(|(index, _)| index)
            .collect()
    }

    /// The rows the window shows now, in full-list order.
    pub fn visible_rows(&self) -> Vec<LeftoverItem> {
        self.visible()
            .into_iter()
            .filter_map(|index| self.items.get(index))
            .map(FinishedLeftover::row)
            .collect()
    }

    /// How many items are ticked, hidden ones included.
    pub fn selected_count(&self) -> usize {
        self.items
            .iter()
            .filter(|item| item.selected && item.tickable)
            .count()
    }

    /// The action button's text: it names what it does.
    pub fn remove_label(&self) -> String {
        if self.items.is_empty() {
            return String::new();
        }
        let count = self.selected_count();
        format!(
            "Move {} {} to the Recycle Bin",
            count,
            if count == 1 { "item" } else { "items" }
        )
    }

    /// The action button is enabled only while
    /// `Feature::Leftovers` is on and at least one item is
    /// ticked.
    pub fn remove_enabled(&self) -> bool {
        self.leftovers_on && self.selected_count() > 0
    }

    /// The note under the list title: an unreadable list says
    /// so, and that nothing here can be ticked.
    pub fn note(&self) -> String {
        if self.unreadable {
            "Some of this list could not be read, so it is unknown. Every item is shown without a tick box.".to_owned()
        } else if self.items.iter().any(|item| item.orphan) {
            "Nothing here is removed until you choose. The rating shows how sure UpkeepMe is that an orphan folder belongs to no installed app.".to_owned()
        } else {
            "Nothing here is removed until you choose. The rating shows how sure UpkeepMe is that an item belongs to a removed app.".to_owned()
        }
    }

    fn at_visible(&mut self, visible_index: i32) -> Option<&mut FinishedLeftover> {
        let visible = self.visible();
        let full = *visible.get(usize::try_from(visible_index).ok()?)?;
        self.items.get_mut(full)
    }

    /// Ticks or unticks the item at a visible index. An
    /// untickable item never changes.
    pub fn toggle_visible(&mut self, visible_index: i32) {
        if let Some(item) = self.at_visible(visible_index)
            && item.tickable
        {
            item.selected = !item.selected;
        }
    }

    /// Opens or closes the item at a visible index, to show
    /// its reasons.
    pub fn expand_visible(&mut self, visible_index: i32) {
        if let Some(item) = self.at_visible(visible_index) {
            item.expanded = !item.expanded;
        }
    }

    /// Turns "Show uncertain items" on or off.
    pub fn toggle_uncertain(&mut self) {
        self.show_uncertain = !self.show_uncertain;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use upkeepme_core::demo::demo_leftovers;
    use upkeepme_core::leftovers::ConfidenceReason;

    fn leftover(location: &str, reasons: Vec<ConfidenceReason>, tickable: bool) -> Leftover {
        let mut item = Leftover::new(
            LeftoverKind::Folder,
            location.to_owned(),
            "app-1".to_owned(),
            reasons,
        );
        item.set_tickable(tickable);
        item
    }

    /// Very good (5+), Good (2 to 4), Questionable (0 to 1)
    /// and Uncertain (below 0) by total.
    fn rated(location: &str, total: i32) -> Leftover {
        match total {
            5 => leftover(
                location,
                vec![
                    ConfidenceReason::ProductNamePerfectMatch,
                    ConfidenceReason::IsEmptyFolder,
                ],
                true,
            ),
            3 => leftover(
                location,
                vec![ConfidenceReason::ProductNamePerfectMatch],
                true,
            ),
            1 => leftover(location, vec![ConfidenceReason::FilesArePresent], true),
            -1 => leftover(location, vec![ConfidenceReason::DirectoryStillUsed], true),
            _ => unreachable!("test helper only builds the four totals above"),
        }
    }

    #[test]
    fn pre_ticked_only_good_or_better_and_tickable() {
        let list = FinishedLeftovers::from_leftovers(
            &[
                rated(r"C:\a", 5),
                rated(r"C:\b", 3),
                rated(r"C:\c", 1),
                rated(r"C:\d", -1),
            ],
            true,
            false,
        );
        let selected: Vec<&str> = list
            .items
            .iter()
            .filter(|item| item.selected)
            .map(|item| item.path.as_str())
            .collect();
        assert_eq!(selected, vec![r"C:\a", r"C:\b"]);
        assert_eq!(list.selected_count(), 2);
        assert_eq!(list.remove_label(), "Move 2 items to the Recycle Bin");
        assert!(list.remove_enabled());
    }

    #[test]
    fn orphans_are_never_ticked_beforehand() {
        let mut orphan = rated(r"C:\Program Files\EmptyApp", 5);
        orphan.orphan = true;
        let list = FinishedLeftovers::from_leftovers(&[orphan], true, false);
        assert!(list.items[0].orphan);
        assert!(list.items[0].tickable, "the user may tick it by hand");
        assert!(
            !list.items[0].selected,
            "an orphan is never ticked beforehand, however good"
        );
        assert_eq!(list.selected_count(), 0);
        assert!(!list.remove_enabled());
        assert!(list.note().contains("orphan folder"));
    }

    #[test]
    fn a_good_item_that_failed_the_ownership_check_is_never_ticked() {
        let mut item = rated(r"C:\a", 5);
        item.mark_untickable("owned by another app");
        let list = FinishedLeftovers::from_leftovers(&[item], true, false);
        assert!(!list.items[0].selected);
        assert!(!list.items[0].tickable);
        assert!(list.items[0].row().locked);
        assert_eq!(
            list.items[0].reasons.last().map(String::as_str),
            Some("owned by another app")
        );
        assert_eq!(list.selected_count(), 0);
        assert!(!list.remove_enabled());
    }

    #[test]
    fn unknown_items_are_never_ticked() {
        let list =
            FinishedLeftovers::from_leftovers(&[leftover(r"C:\a", Vec::new(), true)], true, false);
        assert_eq!(list.items[0].level, ConfidenceLevel::Unknown);
        assert!(!list.items[0].selected);
        assert_eq!(list.items[0].row().rating, 4);
        assert_eq!(list.items[0].row().reason.as_str(), "No reasons given");
    }

    #[test]
    fn uncertain_items_are_hidden_until_shown() {
        let list = FinishedLeftovers::from_leftovers(
            &[rated(r"C:\a", 5), rated(r"C:\b", -1), rated(r"C:\c", 3)],
            true,
            false,
        );
        assert!(list.has_uncertain());
        assert_eq!(list.visible(), vec![0, 2]);
        let mut shown = list.clone();
        shown.toggle_uncertain();
        assert_eq!(shown.visible(), vec![0, 1, 2]);
        // Toggling the second visible row while the Uncertain
        // one is hidden unticks the Good item, not the
        // Uncertain one.
        let mut hidden = list.clone();
        assert!(hidden.items[2].selected, "pre-ticked");
        hidden.toggle_visible(1);
        assert!(!hidden.items[2].selected);
        assert!(!hidden.items[1].selected);
    }

    #[test]
    fn an_unreadable_list_is_unknown_and_ticks_nothing() {
        let list =
            FinishedLeftovers::from_leftovers(&[rated(r"C:\a", 5), rated(r"C:\b", 3)], true, true);
        assert!(list.unreadable);
        assert!(
            list.items
                .iter()
                .all(|item| !item.tickable && !item.selected)
        );
        assert!(list.items.iter().all(|item| item.row().locked));
        assert!(!list.remove_enabled());
        assert!(list.note().contains("could not be read"));
    }

    #[test]
    fn the_button_is_enabled_only_while_leftovers_is_on() {
        let items = vec![rated(r"C:\a", 5)];
        assert!(!FinishedLeftovers::from_leftovers(&items, false, false).remove_enabled());
        assert!(FinishedLeftovers::from_leftovers(&items, true, false).remove_enabled());
        assert_eq!(
            FinishedLeftovers::from_leftovers(&items, true, false).remove_label(),
            "Move 1 item to the Recycle Bin"
        );
        assert_eq!(
            FinishedLeftovers::from_leftovers(&[], true, false).remove_label(),
            ""
        );
    }

    /// A recording capture: captures file-system items with
    /// a dummy snapshot, and fails for every other kind.
    struct RecordingCapture {
        calls: std::sync::Mutex<Vec<String>>,
    }

    impl crate::leftover_capture::LeftoverCapture for RecordingCapture {
        fn capture(
            &self,
            kind: LeftoverKind,
            path: &str,
        ) -> Result<crate::leftover_capture::Captured, String> {
            self.calls.lock().unwrap().push(path.to_owned());
            match kind {
                LeftoverKind::Folder | LeftoverKind::File => {
                    Ok(crate::leftover_capture::Captured::FileSystem {
                        shown: platform::PathSnapshot {
                            path: path.to_owned(),
                            entries: Vec::new(),
                            allow_leaf_link: false,
                        },
                    })
                }
                _ => Err(format!("cannot capture {path}")),
            }
        }
    }

    #[test]
    fn capture_all_marks_a_failed_capture_untickable() {
        let mut item = rated(r"C:\Apps\Acme", 5);
        item.kind = LeftoverKind::RegistryKey;
        let mut list = FinishedLeftovers::from_leftovers(&[item], true, false);
        assert!(list.items[0].selected, "pre-ticked before capture");
        list.capture_all(&RecordingCapture {
            calls: std::sync::Mutex::new(Vec::new()),
        });
        assert!(!list.items[0].tickable);
        assert!(!list.items[0].selected);
        assert_eq!(
            list.items[0].reasons.last().map(String::as_str),
            Some(r"cannot capture C:\Apps\Acme")
        );
        assert!(!list.remove_enabled());
    }

    #[test]
    fn capture_all_keeps_a_captured_item_ticked() {
        let mut list = FinishedLeftovers::from_leftovers(&[rated(r"C:\Apps\Acme", 5)], true, false);
        list.capture_all(&RecordingCapture {
            calls: std::sync::Mutex::new(Vec::new()),
        });
        assert!(list.items[0].captured.is_some());
        assert!(list.items[0].selected);
    }

    #[test]
    fn apply_removal_drops_removed_items_and_unticks_kept() {
        let mut list =
            FinishedLeftovers::from_leftovers(&[rated(r"C:\a", 5), rated(r"C:\b", 3)], true, false);
        assert_eq!(list.selected_items().len(), 2);
        list.apply_removal(&[
            LeftoverRemovalResult::Removed,
            LeftoverRemovalResult::Kept {
                reason: "still in use".to_owned(),
            },
        ]);
        assert_eq!(list.items.len(), 1);
        assert_eq!(list.items[0].path, r"C:\b");
        assert!(!list.items[0].selected);
        // A result list that does not match the selection
        // changes nothing.
        list.items[0].selected = true;
        list.apply_removal(&[]);
        assert!(list.items[0].selected);
    }

    #[test]
    fn expand_shows_the_reasons() {
        let mut list = FinishedLeftovers::from_leftovers(&[rated(r"C:\a", 5)], true, false);
        let row = &list.visible_rows()[0];
        assert!(!row.expanded);
        assert_eq!(row.reason.as_str(), "Its name matches exactly");
        assert!(
            row.reasons.as_str().contains("The folder is empty"),
            "all reasons are kept for when the row opens: {}",
            row.reasons
        );
        list.expand_visible(0);
        assert!(list.visible_rows()[0].expanded);
    }

    #[test]
    fn demo_leftovers_keep_their_pre_ticks_and_ratings() {
        let list = FinishedLeftovers::from_demo(&demo_leftovers());
        let selected: Vec<&str> = list
            .items
            .iter()
            .filter(|item| item.selected)
            .map(|item| item.path.as_str())
            .collect();
        assert_eq!(selected.len(), 3);
        assert!(!list.items[3].selected, "Questionable is never pre-ticked");
        assert!(
            list.items[4].uncertain,
            "the In use row hides behind the toggle"
        );
        assert_eq!(list.visible().len(), 4);
    }
}
