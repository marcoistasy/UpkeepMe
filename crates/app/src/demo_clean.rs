//! Demo controller for the Clean page: Caches and Projects here, the
//! Installers tab in `demo_installers.rs`. Every value comes from
//! `upkeepme_core::demo_clean`. Nothing here reads or deletes a file.

use std::collections::BTreeSet;

use upkeepme_core::demo::format_size;
use upkeepme_core::demo_clean::{CACHE_GROUPS, DemoCache, DemoProject, demo_caches, demo_projects};

use crate::basket::{Fate, Group, Origin, TrayItem};
use crate::demo_installers::{INSTALLERS, Installers};
use crate::demo_state::DemoState;
use crate::rows::{ListPage, Picks, Scan, ScanWords, blank, count, matches, partial, scan_view};
use crate::{IconName, ListEvent, ListItem, PageCommand, PageView, RowControl, RowKind};

// Row ids. Items are their place in the demo list plus their tab's base;
// installer rows start at `INSTALLERS`.
const PROJECTS: i32 = 100;
const GROUPS: i32 = 200;
const PATHS: i32 = 1_000;

const WORDS: ScanWords = ScanWords {
    looking: "Looking for things to clean",
    empty: (
        "Nothing to clean",
        "No caches, build folders or old installers were found.",
    ),
    no_match: "Nothing here matches",
    partial: (
        "Some folders could not be read",
        "3 folders refused access, so some of these sizes may be too small.",
    ),
    failed: (
        "UpkeepMe could not read your cache folders",
        "Windows refused access to AppData. Check that you are signed in to your own account, then scan again.",
    ),
    admin: (
        "System items need administrator rights to show",
        "Everything else is listed below.",
    ),
};

pub struct CleanPage {
    caches: Vec<DemoCache>,
    projects: Vec<DemoProject>,
    installers: Installers,
    tab: i32,
    open: BTreeSet<i32>,
    picks: Picks,
    gone: BTreeSet<i32>,
    // The owning app was closed, after Check again.
    closed: BTreeSet<i32>,
    scan: Scan,
    search: String,
    focused: [Option<i32>; 3],
    notice: String,
}

impl CleanPage {
    pub fn new(state: DemoState) -> Self {
        Self {
            caches: demo_caches(),
            projects: demo_projects(),
            installers: Installers::new(state == DemoState::Partial),
            tab: 0,
            // Groups start open: closed, the page would show six names
            // and no reason to pick any of them.
            open: (0..CACHE_GROUPS.len() as i32).map(|g| GROUPS + g).collect(),
            picks: Picks::default(),
            gone: BTreeSet::new(),
            closed: BTreeSet::new(),
            scan: Scan::new(state),
            search: String::new(),
            focused: [None; 3],
            notice: String::new(),
        }
    }

    pub fn installers(&mut self) -> &mut Installers {
        &mut self.installers
    }

    pub fn total(&self) -> u64 {
        self.present().map(|(_, cache)| cache.size()).sum()
    }

    fn present(&self) -> impl Iterator<Item = (i32, &DemoCache)> {
        let shown = self.scan.found(self.caches.len());
        let admin = self.scan.state == DemoState::Admin;
        self.caches
            .iter()
            .enumerate()
            .take(shown)
            .map(|(index, cache)| (index as i32, cache))
            .filter(move |(id, cache)| !self.gone.contains(id) && !(admin && cache.needs_admin))
    }

    fn is_running(&self, id: i32, cache: &DemoCache) -> bool {
        cache.running.is_some() && !self.closed.contains(&id)
    }

    /// Items in a group that a tick on the group takes with it. Running
    /// apps cannot be cleaned, and items with a cost are ticked by hand.
    fn group_items(&self, group: usize) -> Vec<i32> {
        self.present()
            .filter(|(id, cache)| {
                cache.group == group && cache.cost.is_empty() && !self.is_running(*id, cache)
            })
            .map(|(id, _)| id)
            .collect()
    }

    fn toggle_group(&mut self, group: usize) {
        let mut items = self.group_items(group);
        if items.is_empty() || items.iter().all(|id| self.picks.has(*id)) {
            // Turning the group off also unticks what was added by hand.
            let ticked = self
                .present()
                .any(|(id, cache)| cache.group == group && self.picks.has(id));
            if ticked {
                items = self
                    .present()
                    .filter(|(_, cache)| cache.group == group)
                    .map(|(id, _)| id)
                    .collect();
            }
            items.iter().for_each(|id| self.picks.set(*id, false));
        } else {
            items.iter().for_each(|id| self.picks.set(*id, true));
        }
    }

    fn cache_rows(&self) -> Vec<ListItem> {
        let mut rows = Vec::new();
        let searching = !self.search.trim().is_empty();
        for (group, name) in CACHE_GROUPS.iter().enumerate() {
            let all: Vec<_> = self
                .present()
                .filter(|(_, cache)| cache.group == group)
                .collect();
            let shown: Vec<_> = all
                .iter()
                .filter(|(_, cache)| matches(&self.search, &[cache.name, cache.detail, name]))
                .collect();
            if shown.is_empty() {
                continue;
            }
            let id = GROUPS + group as i32;
            let open = searching || self.open.contains(&id);
            let ticked = all.iter().filter(|(id, _)| self.picks.has(*id)).count();
            let can_tick = all.iter().any(|(id, cache)| !self.is_running(*id, cache));
            rows.push(ListItem {
                kind: RowKind::Heading,
                control: if can_tick {
                    RowControl::Tick
                } else {
                    RowControl::Locked
                },
                title: (*name).into(),
                size: format_size(all.iter().map(|(_, cache)| cache.size()).sum()).into(),
                checked: partial(ticked, all.len()),
                openable: true,
                open,
                ..blank(id)
            });
            if open {
                for (id, cache) in shown {
                    self.push_cache(&mut rows, *id, cache);
                }
            }
        }
        rows
    }

    fn push_cache(&self, rows: &mut Vec<ListItem>, id: i32, cache: &DemoCache) {
        let running = self.is_running(id, cache);
        let open = self.open.contains(&id);
        let warning = match cache.running {
            Some(app) if running => format!("Close {app} to clean this"),
            _ => cache.cost.to_string(),
        };
        let subtitle = if cache.needs_admin {
            format!("{}. Needs administrator rights", cache.detail)
        } else {
            cache.detail.to_string()
        };
        rows.push(ListItem {
            control: if running {
                RowControl::Locked
            } else {
                RowControl::Tick
            },
            depth: 1,
            title: cache.name.into(),
            subtitle: subtitle.into(),
            warning: warning.into(),
            size: format_size(cache.size()).into(),
            checked: i32::from(self.picks.has(id)),
            openable: true,
            open,
            action: if running { "Check again" } else { "" }.into(),
            ..blank(id)
        });
        if open {
            for (index, (path, size)) in cache.paths.iter().enumerate() {
                rows.push(ListItem {
                    kind: RowKind::Detail,
                    depth: 4,
                    title: (*path).into(),
                    size: format_size(*size).into(),
                    ..blank(PATHS + id * 10 + index as i32)
                });
            }
        }
    }

    fn project_rows(&self) -> Vec<ListItem> {
        let shown = self.scan.found(self.projects.len());
        self.projects
            .iter()
            .enumerate()
            .take(shown)
            .map(|(index, project)| (PROJECTS + index as i32, project))
            .filter(|(id, project)| {
                !self.gone.contains(id)
                    && matches(
                        &self.search,
                        &[project.name, project.project, project.makes],
                    )
            })
            .map(|(id, project)| ListItem {
                control: RowControl::Tick,
                icon: IconName::Folder,
                title: project.name.into(),
                subtitle: format!("{} in {}", project.makes, project.project).into(),
                middle: project.changed.into(),
                size: format_size(project.size).into(),
                checked: i32::from(self.picks.has(id)),
                ..blank(id)
            })
            .collect()
    }

    fn select_all(&mut self) {
        for row in self.rows() {
            // A heading's tick stands for its items, which are in the
            // list themselves. Items with a cost are ticked by hand.
            if row.control == RowControl::Tick
                && row.kind == RowKind::Item
                && row.warning.is_empty()
            {
                self.set_ticked(row.id, true);
            }
        }
    }

    fn set_ticked(&mut self, id: i32, on: bool) {
        if id >= INSTALLERS {
            self.installers.set_ticked(id, on);
        } else {
            self.picks.set(id, on);
        }
    }

    fn toggle(&mut self, id: i32) {
        if (GROUPS..GROUPS + CACHE_GROUPS.len() as i32).contains(&id) {
            self.toggle_group((id - GROUPS) as usize);
            return;
        }
        let row = self.rows().into_iter().find(|row| row.id == id);
        if let Some(row) = row
            && row.control == RowControl::Tick
        {
            self.set_ticked(id, row.checked != 1);
        }
    }

    /// Opens or closes a row. `want` is None to flip it.
    fn set_open(&mut self, id: i32, want: Option<bool>) {
        let openable = self.rows().iter().any(|row| row.id == id && row.openable);
        if !openable {
            return;
        }
        let set = if id >= INSTALLERS {
            self.installers.open()
        } else {
            &mut self.open
        };
        if want.unwrap_or(!set.contains(&id)) {
            set.insert(id);
        } else {
            set.remove(&id);
        }
    }

    fn range(&mut self, id: i32) {
        let order: Vec<(i32, bool)> = self
            .rows()
            .iter()
            .map(|row| {
                let tickable = row.control == RowControl::Tick && row.kind == RowKind::Item;
                (row.id, tickable)
            })
            .collect();
        if self.tab == 2 {
            self.installers.range(id, &order);
        } else {
            self.picks.range(id, &order);
        }
    }
}

impl ListPage for CleanPage {
    fn rows(&self) -> Vec<ListItem> {
        match self.tab {
            0 => self.cache_rows(),
            1 => self.project_rows(),
            _ if matches!(self.scan.state, DemoState::Empty | DemoState::Failed) => Vec::new(),
            _ => self.installers.rows(&self.search),
        }
    }

    fn view(&self, rows: &[ListItem]) -> PageView {
        let searching = !self.search.trim().is_empty();
        let mut scan = scan_view(&self.scan, &WORDS, rows.len(), searching);
        // Everything on a tab has been removed.
        if scan.state == 1 && rows.is_empty() {
            scan = scan_view(&Scan::new(DemoState::Empty), &WORDS, 0, false);
        }
        let summary = match self.tab {
            0 if self.total() > 0 => format!("{} in caches", format_size(self.total())),
            1 => "Your tools rebuild these when you next need them".to_string(),
            _ => String::new(),
        };
        PageView {
            scan,
            summary: summary.into(),
            placeholder: match self.tab {
                0 => "Search caches",
                1 => "Search projects",
                _ => "Search installers",
            }
            .into(),
            notice: if self.tab == 2 {
                self.installers.notice()
            } else {
                self.notice.clone()
            }
            .into(),
            ..Default::default()
        }
    }

    fn list_event(&mut self, event: ListEvent, id: i32) {
        match event {
            ListEvent::Moved => self.set_focused(id),
            ListEvent::Toggle => self.toggle(id),
            ListEvent::Range => {
                self.focused[self.tab as usize] = Some(id);
                self.range(id);
            }
            ListEvent::All => self.select_all(),
            ListEvent::Expand => self.set_open(id, Some(true)),
            ListEvent::Collapse => self.set_open(id, Some(false)),
            ListEvent::Open => self.set_open(id, None),
            // A click on a row opens it if it can, and ticks it if not.
            ListEvent::Clicked => {
                if self.rows().iter().any(|row| row.id == id && row.openable) {
                    self.set_open(id, None);
                } else {
                    self.toggle(id);
                }
            }
            ListEvent::Action if id >= INSTALLERS => self.installers.action(id),
            ListEvent::SecondAction => self.installers.second_action(id),
            ListEvent::Action => {
                // Check again: in the demo, Chrome has been closed.
                self.closed.insert(id);
                self.notice = "Chrome is closed now".to_string();
            }
        }
    }

    fn command(&mut self, command: PageCommand) {
        match command {
            PageCommand::Refresh => {
                self.notice.clear();
                self.scan.start();
            }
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
        self.installers.tick() || running
    }

    fn search(&self) -> &str {
        &self.search
    }

    fn set_search(&mut self, text: String) {
        self.search = text;
    }

    fn set_tab(&mut self, tab: i32) {
        self.tab = tab.clamp(0, 2);
    }

    fn focused(&self) -> Option<i32> {
        self.focused[self.tab as usize]
    }

    fn set_focused(&mut self, id: i32) {
        self.focused[self.tab as usize] = Some(id);
        self.picks.moved_to(id);
        self.installers.moved_to(id);
    }

    fn tray_items(&self) -> Vec<TrayItem> {
        let caches = self.picks.ids().filter_map(|id| {
            let cache = self.caches.get(id as usize)?;
            Some(TrayItem {
                origin: Origin::Clean,
                id,
                group: Group::Cache,
                fate: Fate::Permanent,
                name: cache.name.to_string(),
                detail: cache.detail.to_string(),
                warning: if cache.needs_admin {
                    "Needs administrator rights".to_string()
                } else {
                    cache.cost.to_string()
                },
                size: cache.size(),
                icon: IconName::Folder,
                rebuilds: cache.rebuilds,
            })
        });
        let projects = self.picks.ids().filter_map(|id| {
            let project = self.projects.get(usize::try_from(id - PROJECTS).ok()?)?;
            Some(TrayItem {
                origin: Origin::Clean,
                id,
                group: Group::Project,
                fate: Fate::Permanent,
                name: project.name.to_string(),
                detail: project.project.to_string(),
                warning: String::new(),
                size: project.size,
                icon: IconName::Folder,
                rebuilds: true,
            })
        });
        let mut items: Vec<TrayItem> = caches.chain(projects).collect();
        items.extend(self.installers.tray_items());
        items
    }

    fn untick(&mut self, id: i32) {
        self.set_ticked(id, false);
    }

    fn clear_ticks(&mut self) {
        self.picks.clear();
        self.installers.clear_ticks();
    }

    fn removed(&mut self, id: i32) {
        self.untick(id);
        if id >= INSTALLERS {
            self.installers.removed(id);
        } else {
            self.gone.insert(id);
        }
    }
}

pub fn summary_of(files: usize, size: u64) -> String {
    format!("{}, {}", count(files, "file", "files"), format_size(size))
}
