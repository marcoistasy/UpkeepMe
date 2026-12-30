//! Demo controller for the Storage page: the map, the folder list that
//! matches it, the breadcrumb trail and the largest files. Every value
//! comes from `upkeepme_core::demo_storage`; no real drive is read.

use std::collections::BTreeSet;

use upkeepme_core::demo::format_size;
use upkeepme_core::demo_storage::{
    DRIVE_TOTAL, DemoNode, FileKind, PROFILE, Protection, demo_drive,
};

use crate::basket::{Fate, Group, Origin, TrayItem};
use crate::demo_state::DemoState;
use crate::rows::{ListPage, Picks, Scan, ScanWords, blank, matches, partial, scan_view};
use crate::treemap::layout;
use crate::{
    Crumb, IconName, ListEvent, ListItem, PageCommand, PageView, RowControl, Tile, TileKind,
};

/// The most tiles drawn; the rest become one "Smaller items" tile.
pub const MAX_TILES: usize = 400;
const LARGEST_FILES: usize = 100;

const WORDS: ScanWords = ScanWords {
    looking: "Measuring drive C:",
    empty: ("This folder is empty", "There is nothing here to measure."),
    no_match: "Nothing here matches",
    partial: (
        "Some folders could not be measured",
        "3 folders refused access, so the sizes here may be too small.",
    ),
    failed: (
        "UpkeepMe could not read drive C:",
        "Check that the drive is connected and unlocked, then scan again.",
    ),
    admin: (
        "Some folders need administrator rights to measure",
        "Their sizes are left out until then.",
    ),
};

pub struct StoragePage {
    nodes: Vec<DemoNode>,
    children: Vec<Vec<usize>>,
    gone: BTreeSet<usize>,
    here: usize,
    tab: i32,
    picks: Picks,
    scan: Scan,
    search: String,
    focused: [Option<i32>; 2],
    map: (f32, f32),
}

impl StoragePage {
    pub fn new(state: DemoState) -> Self {
        let nodes = demo_drive();
        let mut children = vec![Vec::new(); nodes.len()];
        for (index, node) in nodes.iter().enumerate() {
            if let Some(parent) = node.parent {
                children[parent].push(index);
            }
        }
        Self {
            nodes,
            children,
            gone: BTreeSet::new(),
            here: 0,
            tab: 0,
            picks: Picks::default(),
            scan: Scan::new(state),
            search: String::new(),
            focused: [None; 2],
            map: (900.0, 240.0),
        }
    }

    /// What is in the open folder, largest first.
    fn inside(&self, folder: usize) -> Vec<usize> {
        let mut inside: Vec<usize> = self.children[folder]
            .iter()
            .copied()
            .filter(|index| !self.gone.contains(index))
            .collect();
        inside.sort_by_key(|&index| std::cmp::Reverse(self.nodes[index].size));
        inside.truncate(self.scan.found(inside.len()));
        inside
    }

    fn largest(&self) -> Vec<usize> {
        let mut files: Vec<usize> = (0..self.nodes.len())
            .filter(|&index| !self.nodes[index].folder && !self.is_gone(index))
            .collect();
        files.sort_by_key(|&index| std::cmp::Reverse(self.nodes[index].size));
        files.truncate(LARGEST_FILES);
        files.truncate(self.scan.found(files.len()));
        files
    }

    fn parents(&self, index: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(self.nodes[index].parent, |&up| self.nodes[up].parent)
    }

    fn is_gone(&self, index: usize) -> bool {
        self.gone.contains(&index) || self.parents(index).any(|up| self.gone.contains(&up))
    }

    fn is_ticked(&self, index: usize) -> bool {
        self.picks.has(index as i32) || self.parents(index).any(|up| self.picks.has(up as i32))
    }

    fn can_tick(&self, index: usize) -> bool {
        self.nodes[index].protection == Protection::None
    }

    fn below(&self, index: usize) -> Vec<usize> {
        let mut found = self.children[index].clone();
        let mut at = 0;
        while let Some(&next) = found.get(at) {
            found.extend(&self.children[next]);
            at += 1;
        }
        found
    }

    fn tick(&mut self, index: usize) {
        if self.can_tick(index) && !self.is_ticked(index) {
            // The folder takes everything in it, so ticks inside it go.
            for child in self.below(index) {
                self.picks.set(child as i32, false);
            }
            self.picks.set(index as i32, true);
        }
    }

    /// Unticks one item. If it was ticked as part of a folder, the folder
    /// is unticked too and everything else in it stays ticked.
    fn untick_node(&mut self, index: usize) {
        if self.picks.has(index as i32) {
            self.picks.set(index as i32, false);
            return;
        }
        let Some(folder) = self.parents(index).find(|&up| self.picks.has(up as i32)) else {
            return;
        };
        self.picks.set(folder as i32, false);
        let mut keep_out = index;
        while keep_out != folder {
            let Some(parent) = self.nodes[keep_out].parent else {
                break;
            };
            for child in self.children[parent].clone() {
                if child != keep_out && !self.gone.contains(&child) {
                    self.picks.set(child as i32, true);
                }
            }
            keep_out = parent;
        }
    }

    fn row(&self, index: usize) -> ListItem {
        let node = &self.nodes[index];
        let ticked_inside = node.folder
            && self
                .picks
                .ids()
                .any(|id| self.parents(id as usize).any(|up| up == index));
        let subtitle = match (node.protection, node.folder) {
            _ if self.tab == 1 => self.location(index),
            (Protection::Tree, _) => "Windows or your apps need this".to_string(),
            (Protection::Itself, true) => "Open it to pick what is inside".to_string(),
            _ => String::new(),
        };
        ListItem {
            control: if self.can_tick(index) {
                RowControl::Tick
            } else {
                RowControl::Locked
            },
            icon: if node.folder {
                IconName::Folder
            } else {
                IconName::File
            },
            title: node.name.as_str().into(),
            subtitle: subtitle.into(),
            middle: if node.folder {
                thousands(node.files)
            } else if self.tab == 1 {
                node.changed.to_string()
            } else {
                String::new()
            }
            .into(),
            size: format_size(node.size).into(),
            checked: if self.is_ticked(index) {
                1
            } else {
                partial(usize::from(ticked_inside), 2)
            },
            ..blank(index as i32)
        }
    }

    /// Where an item is, without the drive and the profile folder:
    /// `Videos\Projects`, or `C:\Games`.
    fn location(&self, index: usize) -> String {
        let mut names: Vec<&str> = self
            .parents(index)
            .take_while(|&up| self.nodes[up].name != PROFILE)
            .map(|up| self.nodes[up].name.as_str())
            .collect();
        names.reverse();
        names.join("\\")
    }

    pub fn crumbs(&self) -> Vec<Crumb> {
        if self.scan.found(1) == 0 && self.scan.state == DemoState::Failed {
            return Vec::new();
        }
        let mut crumbs: Vec<Crumb> = std::iter::once(self.here)
            .chain(self.parents(self.here))
            .map(|index| Crumb {
                id: index as i32,
                name: self.nodes[index].name.as_str().into(),
            })
            .collect();
        crumbs.reverse();
        crumbs
    }

    /// The map of the open folder. A search narrows the list, not the map.
    pub fn tiles(&self) -> Vec<Tile> {
        if self.tab != 0 {
            return Vec::new();
        }
        let inside = self.inside(self.here);
        let drawn = if inside.len() > MAX_TILES {
            MAX_TILES - 1
        } else {
            inside.len()
        };
        let (own, small) = inside.split_at(drawn);
        let rest: u64 = small.iter().map(|&index| self.nodes[index].size).sum();
        let mut sizes: Vec<u64> = own.iter().map(|&index| self.nodes[index].size).collect();
        if !small.is_empty() {
            sizes.push(rest);
        }
        let areas = layout(&sizes, self.map.0, self.map.1);
        areas
            .iter()
            .enumerate()
            .map(|(at, area)| {
                let node = own.get(at).map(|&index| (index, &self.nodes[index]));
                Tile {
                    id: node.map_or(-1, |(index, _)| index as i32),
                    kind: tile_kind(node.map_or(FileKind::Other, |(_, node)| node.kind)),
                    x: area.x,
                    y: area.y,
                    w: area.w,
                    h: area.h,
                    name: node
                        .map_or("Smaller items", |(_, node)| node.name.as_str())
                        .into(),
                    size: format_size(sizes[at]).into(),
                    ticked: node.is_some_and(|(index, _)| self.is_ticked(index)),
                }
            })
            .collect()
    }

    pub fn resized(&mut self, width: f32, height: f32) -> bool {
        let changed = width > 1.0 && height > 1.0 && self.map != (width, height);
        if changed {
            self.map = (width, height);
        }
        changed
    }

    pub fn open_folder(&mut self, id: i32) {
        let Ok(index) = usize::try_from(id) else {
            return;
        };
        if self.nodes.get(index).is_some_and(|node| node.folder) {
            // Going up puts the focus on the folder you came from.
            let came_from = self.here;
            self.here = index;
            self.search.clear();
            let back = std::iter::once(came_from)
                .chain(self.parents(came_from))
                .find(|&at| self.nodes[at].parent == Some(index))
                .map(|at| at as i32);
            self.focused[0] = back;
        }
    }

    fn toggle(&mut self, id: i32) {
        let Ok(index) = usize::try_from(id) else {
            return;
        };
        if self.is_ticked(index) {
            self.untick_node(index);
        } else {
            self.tick(index);
        }
    }

    fn range(&mut self, id: i32) {
        let order: Vec<(i32, bool)> = self
            .rows()
            .iter()
            .map(|row| {
                (
                    row.id,
                    row.control == RowControl::Tick && row.checked != 1 || self.picks.has(row.id),
                )
            })
            .collect();
        self.picks.range(id, &order);
        // A folder ticked by the range takes over from ticks inside it.
        let inner: Vec<i32> = self
            .picks
            .ids()
            .filter(|&id| {
                self.parents(id as usize)
                    .any(|up| self.picks.has(up as i32))
            })
            .collect();
        inner.into_iter().for_each(|id| self.picks.set(id, false));
    }

    /// Space left on the drive. Files a run moved to the Recycle Bin
    /// still take up space, so the drive's own total never shrinks here.
    pub fn free(&self) -> u64 {
        DRIVE_TOTAL.saturating_sub(self.nodes[0].size)
    }
}

/// "1,201".
fn thousands(number: u32) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

fn tile_kind(kind: FileKind) -> TileKind {
    match kind {
        FileKind::Media => TileKind::Media,
        FileKind::Apps => TileKind::Apps,
        FileKind::Archives => TileKind::Archives,
        FileKind::Documents => TileKind::Documents,
        FileKind::System => TileKind::System,
        FileKind::Other => TileKind::Other,
    }
}

impl ListPage for StoragePage {
    fn rows(&self) -> Vec<ListItem> {
        let found = if self.tab == 0 {
            self.inside(self.here)
        } else {
            self.largest()
        };
        found
            .into_iter()
            .filter(|&index| matches(&self.search, &[&self.nodes[index].name]))
            .map(|index| self.row(index))
            .collect()
    }

    fn view(&self, rows: &[ListItem]) -> PageView {
        let searching = !self.search.trim().is_empty();
        let mut scan = scan_view(&self.scan, &WORDS, rows.len(), searching);
        if scan.state == 1 && rows.is_empty() {
            scan = scan_view(&Scan::new(DemoState::Empty), &WORDS, 0, false);
        }
        PageView {
            scan,
            summary: if self.scan.state == DemoState::Failed {
                String::new()
            } else {
                format!(
                    "Drive C: {} free of {}",
                    format_size(self.free()),
                    format_size(DRIVE_TOTAL)
                )
            }
            .into(),
            placeholder: if self.tab == 0 {
                "Search this folder"
            } else {
                "Search largest files"
            }
            .into(),
            ..Default::default()
        }
    }

    fn list_event(&mut self, event: ListEvent, id: i32) {
        match event {
            // -1 is the "Smaller items" tile, which has no row.
            ListEvent::Moved if id >= 0 => self.set_focused(id),
            ListEvent::Toggle => self.toggle(id),
            ListEvent::Range => {
                self.focused[self.tab as usize] = Some(id);
                self.range(id);
            }
            ListEvent::Open | ListEvent::Expand if self.tab == 0 => self.open_folder(id),
            ListEvent::Collapse if self.tab == 0 => {
                if let Some(up) = self.nodes[self.here].parent {
                    self.open_folder(up as i32);
                }
            }
            ListEvent::All => {
                for row in self.rows() {
                    self.tick(row.id as usize);
                }
            }
            _ => {}
        }
    }

    fn command(&mut self, command: PageCommand) {
        match command {
            PageCommand::Refresh => self.scan.start(),
            PageCommand::ScanAction => match self.scan.state {
                DemoState::Scanning => self.scan.stop(),
                _ if !self.search.is_empty() && self.rows().is_empty() => self.search.clear(),
                DemoState::Admin => self.scan.finish(),
                _ => self.scan.start(),
            },
            _ => {}
        }
    }

    fn tick(&mut self) -> bool {
        let running = self.scan.is_running();
        self.scan.tick();
        running
    }

    fn search(&self) -> &str {
        &self.search
    }

    fn set_search(&mut self, text: String) {
        self.search = text;
    }

    fn set_tab(&mut self, tab: i32) {
        self.tab = tab.clamp(0, 1);
    }

    fn focused(&self) -> Option<i32> {
        self.focused[self.tab as usize]
    }

    fn set_focused(&mut self, id: i32) {
        self.focused[self.tab as usize] = Some(id);
        self.picks.moved_to(id);
    }

    fn tray_items(&self) -> Vec<TrayItem> {
        self.picks
            .ids()
            .map(|id| {
                let node = &self.nodes[id as usize];
                TrayItem {
                    origin: Origin::Storage,
                    id,
                    rebuilds: false,
                    group: if node.folder {
                        Group::Folder
                    } else {
                        Group::File
                    },
                    fate: Fate::RecycleBin,
                    name: node.name.clone(),
                    detail: self.location(id as usize),
                    warning: String::new(),
                    size: node.size,
                    icon: if node.folder {
                        IconName::Folder
                    } else {
                        IconName::File
                    },
                }
            })
            .collect()
    }

    fn untick(&mut self, id: i32) {
        self.picks.set(id, false);
    }

    fn clear_ticks(&mut self) {
        self.picks.clear();
    }

    fn removed(&mut self, id: i32) {
        self.untick(id);
        let index = id as usize;
        self.gone.insert(index);
        // Folders above it are smaller now. The drive itself is not: see
        // `free`.
        let (size, files) = (self.nodes[index].size, self.nodes[index].files);
        let above: Vec<usize> = self.parents(index).filter(|&up| up != 0).collect();
        for up in above {
            self.nodes[up].size -= size;
            self.nodes[up].files -= files;
        }
        if self.is_gone(self.here) {
            self.here = 0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page() -> StoragePage {
        StoragePage::new(DemoState::Results)
    }

    fn find(page: &StoragePage, name: &str) -> usize {
        page.nodes
            .iter()
            .position(|node| node.name == name)
            .expect("a node")
    }

    #[test]
    fn a_folder_with_900_files_draws_400_tiles() {
        let mut page = page();
        page.open_folder(find(&page, "Camera") as i32);
        let tiles = page.tiles();
        assert_eq!(tiles.len(), MAX_TILES);
        assert_eq!(tiles[MAX_TILES - 1].name, "Smaller items");
        assert_eq!(page.rows().len(), 900, "the list still has them all");
    }

    #[test]
    fn unticking_a_file_in_a_ticked_folder_keeps_the_rest() {
        let mut page = page();
        let folder = find(&page, "Projects");
        let file = find(&page, "field-recording-raw.wav");
        page.toggle(folder as i32);
        assert!(page.is_ticked(file));
        page.toggle(file as i32);
        assert!(!page.is_ticked(file) && !page.is_ticked(folder));
        let others = page.children[folder].len() - 1;
        assert_eq!(page.tray_items().len(), others);
    }

    #[test]
    fn ticking_a_folder_replaces_ticks_inside_it() {
        let mut page = page();
        page.toggle(find(&page, "field-recording-raw.wav") as i32);
        page.toggle(find(&page, "Projects") as i32);
        assert_eq!(page.tray_items().len(), 1, "nothing is counted twice");
    }

    #[test]
    fn protected_folders_open_but_never_tick() {
        let mut page = page();
        for name in ["Windows", "Program Files", "System32", "Videos", "C:"] {
            page.toggle(find(&page, name) as i32);
        }
        page.list_event(ListEvent::All, -1);
        assert!(
            page.tray_items()
                .iter()
                .all(|item| page.nodes[item.id as usize].protection == Protection::None)
        );
        page.open_folder(find(&page, "Windows") as i32);
        assert!(!page.rows().is_empty());
    }

    #[test]
    fn locations_read_like_the_review_picture() {
        let page = page();
        let file = find(&page, "field-recording-raw.wav");
        assert_eq!(page.location(file), r"Videos\Projects");
        assert_eq!(page.location(find(&page, "Old mods")), r"C:\Games");
    }
}
