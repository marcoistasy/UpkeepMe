//! Demo controller for the Installers tab: old downloads, and the unused
//! Windows Installer files from the "Screen" section of
//! section 11 of docs/PLAN.md. The check here is pretend. The real one is
//! Phase 10; nothing in this file looks at or moves a real file.

use std::collections::BTreeSet;

use upkeepme_core::demo::format_size;
use upkeepme_core::demo_clean::{
    DemoDownload, DemoInstallerFile, demo_downloads, demo_held_installers, demo_kept_installers,
    demo_unused_installers,
};

use crate::basket::{Fate, Group, Origin, TrayItem};
use crate::demo_clean::summary_of;
use crate::rows::{Picks, blank, count, matches};
use crate::{ConfirmView, IconName, ListItem, RowControl, RowKind, Tone};

// Row ids, each a base plus the place in its list.
pub const INSTALLERS: i32 = 10_000;
const DOWNLOADS: i32 = INSTALLERS;
const UNUSED: i32 = INSTALLERS + 100;
const KEPT: i32 = INSTALLERS + 200;
const HELD: i32 = INSTALLERS + 300;
const DOWNLOADS_HEADING: i32 = INSTALLERS + 900;
const UNUSED_HEADING: i32 = INSTALLERS + 901;
const WARNING_NOTE: i32 = INSTALLERS + 902;
const KEPT_HEADING: i32 = INSTALLERS + 903;
const HELD_HEADING: i32 = INSTALLERS + 904;

const CHECK_TICKS: u32 = 12;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Check {
    NotYet,
    Running(u32),
    Done,
    /// Something could not be read, so nothing at all is offered.
    StoppedEarly,
}

pub struct Installers {
    downloads: Vec<DemoDownload>,
    unused: Vec<DemoInstallerFile>,
    kept: Vec<DemoInstallerFile>,
    held: Vec<DemoInstallerFile>,
    check: Check,
    // `--demo-state partial`: the first check stops early.
    fails_once: bool,
    open: BTreeSet<i32>,
    picks: Picks,
    gone: BTreeSet<i32>,
    // Waiting for the confirmation: places in `held`.
    to_delete: Vec<usize>,
    notice: String,
}

impl Installers {
    pub fn new(fails_once: bool) -> Self {
        Self {
            downloads: demo_downloads(),
            unused: demo_unused_installers(),
            kept: demo_kept_installers(),
            held: demo_held_installers(),
            check: Check::NotYet,
            fails_once,
            // Kept starts closed, as the specification asks.
            open: BTreeSet::from([DOWNLOADS_HEADING, UNUSED_HEADING, HELD_HEADING]),
            picks: Picks::default(),
            gone: BTreeSet::new(),
            to_delete: Vec::new(),
            notice: String::new(),
        }
    }

    pub fn open(&mut self) -> &mut BTreeSet<i32> {
        &mut self.open
    }

    pub fn notice(&self) -> String {
        self.notice.clone()
    }

    pub fn rows(&self, query: &str) -> Vec<ListItem> {
        let mut rows = Vec::new();
        self.push_downloads(&mut rows, query);
        self.push_unused(&mut rows, query);
        self.push_kept(&mut rows, query);
        self.push_held(&mut rows, query);
        rows
    }

    fn present<'a, T>(
        &'a self,
        list: &'a [T],
        base: i32,
        fits: impl Fn(&T) -> bool + 'a,
    ) -> Vec<(i32, &'a T)> {
        list.iter()
            .enumerate()
            .map(|(index, item)| (base + index as i32, item))
            .filter(|(id, item)| !self.gone.contains(id) && fits(item))
            .collect()
    }

    fn heading(&self, id: i32, title: &str, detail: String, size: u64) -> ListItem {
        ListItem {
            kind: RowKind::Heading,
            title: title.into(),
            subtitle: detail.into(),
            size: if size > 0 {
                format_size(size)
            } else {
                String::new()
            }
            .into(),
            openable: true,
            open: self.open.contains(&id),
            ..blank(id)
        }
    }

    fn push_downloads(&self, rows: &mut Vec<ListItem>, query: &str) {
        let shown = self.present(&self.downloads, DOWNLOADS, |file| {
            matches(query, &[file.name, file.detail])
        });
        if shown.is_empty() {
            return;
        }
        rows.push(self.heading(
            DOWNLOADS_HEADING,
            "Old downloads",
            ".msi files in Downloads, 14 days old or more".to_string(),
            shown.iter().map(|(_, file)| file.size).sum(),
        ));
        if !self.open.contains(&DOWNLOADS_HEADING) {
            return;
        }
        rows.extend(shown.into_iter().map(|(id, file)| ListItem {
            control: RowControl::Tick,
            depth: 1,
            icon: IconName::File,
            title: file.name.into(),
            subtitle: file.detail.into(),
            middle: file.date.into(),
            size: format_size(file.size).into(),
            checked: i32::from(self.picks.has(id)),
            ..blank(id)
        }));
    }

    fn push_unused(&self, rows: &mut Vec<ListItem>, query: &str) {
        let title = "Unused Windows Installer files";
        if self.check != Check::Done {
            // Searching looks through files, and there are none yet.
            if query.trim().is_empty() {
                self.push_unchecked(rows, title);
            }
            return;
        }
        let shown = self.present(&self.unused, UNUSED, |file| fits(file, query));
        if shown.is_empty() && !query.trim().is_empty() {
            return;
        }
        let detail = if shown.is_empty() {
            "None found. Every file here is still needed".to_string()
        } else {
            summary_of(shown.len(), shown.iter().map(|(_, file)| file.size).sum())
        };
        let mut heading = self.heading(UNUSED_HEADING, title, detail, 0);
        heading.openable = !shown.is_empty();
        heading.action = "Check again".into();
        rows.push(heading);
        if shown.is_empty() || !self.open.contains(&UNUSED_HEADING) {
            return;
        }
        rows.push(ListItem {
            kind: RowKind::Note,
            depth: 1,
            tone: Tone::Attention,
            title: "If one of these turns out to be needed, an app may not update or uninstall. You can put files back.".into(),
            ..blank(WARNING_NOTE)
        });
        rows.extend(shown.into_iter().map(|(id, file)| ListItem {
            control: RowControl::Tick,
            depth: 1,
            icon: IconName::File,
            title: file.name.into(),
            subtitle: format!("{}, {}. {}", file.app, file.publisher, file.note).into(),
            middle: file.date.into(),
            size: format_size(file.size).into(),
            checked: i32::from(self.picks.has(id)),
            ..blank(id)
        }));
    }

    /// The group before a check, during one, and after one that stopped.
    fn push_unchecked(&self, rows: &mut Vec<ListItem>, title: &str) {
        let heading = |detail: &str, action: &str| ListItem {
            kind: RowKind::Heading,
            title: title.into(),
            subtitle: detail.into(),
            action: action.into(),
            ..blank(UNUSED_HEADING)
        };
        match self.check {
            Check::Running(_) => rows.push(heading("Checking which files are still needed", "")),
            Check::StoppedEarly => {
                rows.push(heading("The check stopped early", "Check again"));
                rows.push(ListItem {
                    kind: RowKind::Note,
                    depth: 1,
                    tone: Tone::Attention,
                    title: "UpkeepMe could not read the full list of installed apps, so it is not offering any files. Reason: Windows refused access to another user's apps.".into(),
                    ..blank(WARNING_NOTE)
                });
            }
            _ => {
                rows.push(heading("", "Check"));
                rows.push(ListItem {
                    kind: RowKind::Note,
                    depth: 1,
                    title: "Windows keeps installers for apps you have removed. Checking needs administrator permission.".into(),
                    ..blank(WARNING_NOTE)
                });
            }
        }
    }

    fn push_kept(&self, rows: &mut Vec<ListItem>, query: &str) {
        if self.check != Check::Done {
            return;
        }
        let shown = self.present(&self.kept, KEPT, |file| fits(file, query));
        if shown.is_empty() {
            return;
        }
        rows.push(self.heading(
            KEPT_HEADING,
            "Kept",
            format!(
                "{} not in Windows' list, but not proven unused",
                count(shown.len(), "file", "files")
            ),
            0,
        ));
        if !self.open.contains(&KEPT_HEADING) {
            return;
        }
        rows.extend(shown.into_iter().map(|(id, file)| ListItem {
            control: RowControl::Locked,
            depth: 1,
            icon: IconName::File,
            title: file.name.into(),
            subtitle: format!("{}, {}. {}", file.app, file.publisher, file.note).into(),
            middle: file.date.into(),
            size: format_size(file.size).into(),
            ..blank(id)
        }));
    }

    fn push_held(&self, rows: &mut Vec<ListItem>, query: &str) {
        let shown = self.present(&self.held, HELD, |file| fits(file, query));
        if shown.is_empty() {
            return;
        }
        let mut heading = self.heading(
            HELD_HEADING,
            "Held files",
            "In the holding folder since the date shown. They still take up space".to_string(),
            shown.iter().map(|(_, file)| file.size).sum(),
        );
        if shown.len() > 1 {
            heading.second_action = "Delete all permanently".into();
        }
        rows.push(heading);
        if !self.open.contains(&HELD_HEADING) {
            return;
        }
        rows.extend(shown.into_iter().map(|(id, file)| ListItem {
            depth: 1,
            icon: IconName::File,
            title: file.name.into(),
            subtitle: format!("{}, {}", file.app, file.publisher).into(),
            middle: file.date.into(),
            size: format_size(file.size).into(),
            action: "Put back".into(),
            second_action: "Delete permanently".into(),
            ..blank(id)
        }));
    }

    pub fn action(&mut self, id: i32) {
        if id == UNUSED_HEADING {
            self.picks.clear();
            self.notice.clear();
            self.check = Check::Running(0);
        } else if let Some(file) = self.held_file(id).cloned() {
            self.gone.insert(id);
            self.notice = format!("{} is back where it was", file.name);
            // It was proven unused before, so it is offered again.
            self.unused.push(DemoInstallerFile {
                note: "No longer installed for anyone on this PC",
                ..file
            });
        }
    }

    /// Delete permanently, for one held file or all of them. The window
    /// asks first; see `question` and `delete_confirmed`.
    pub fn second_action(&mut self, id: i32) {
        self.to_delete = if id == HELD_HEADING {
            self.present(&self.held, HELD, |_| true)
                .iter()
                .map(|(id, _)| (id - HELD) as usize)
                .collect()
        } else if self.held_file(id).is_some() {
            vec![(id - HELD) as usize]
        } else {
            Vec::new()
        };
    }

    /// The one confirmation for the batch.
    pub fn question(&self) -> Option<ConfirmView> {
        if self.to_delete.is_empty() {
            return None;
        }
        let number = self.to_delete.len();
        let size: u64 = self.to_delete.iter().map(|&at| self.held[at].size).sum();
        let (one, them) = if number == 1 {
            ("it", "it")
        } else {
            ("one", "them")
        };
        Some(ConfirmView {
            title: format!("Delete {} permanently?", count(number, "file", "files")).into(),
            message: format!(
                "This frees {}. If an app turns out to need {one}, it may not update or uninstall, and UpkeepMe cannot put {them} back.",
                format_size(size),
            )
            .into(),
            action: "Delete permanently".into(),
            keep: format!("Keep {them}").into(),
        })
    }

    pub fn delete_confirmed(&mut self) {
        let mut size = 0;
        for at in std::mem::take(&mut self.to_delete) {
            size += self.held[at].size;
            self.gone.insert(HELD + at as i32);
        }
        self.notice = format!("Freed {}", format_size(size));
    }

    pub fn tick(&mut self) -> bool {
        let Check::Running(ticks) = self.check else {
            return false;
        };
        self.check = if ticks < CHECK_TICKS {
            Check::Running(ticks + 1)
        } else if std::mem::take(&mut self.fails_once) {
            Check::StoppedEarly
        } else {
            Check::Done
        };
        true
    }

    fn held_file(&self, id: i32) -> Option<&DemoInstallerFile> {
        self.held.get(usize::try_from(id - HELD).ok()?)
    }

    pub fn moved_to(&mut self, id: i32) {
        self.picks.moved_to(id);
    }

    pub fn set_ticked(&mut self, id: i32, on: bool) {
        self.picks.set(id, on);
    }

    pub fn range(&mut self, id: i32, order: &[(i32, bool)]) {
        self.picks.range(id, order);
    }

    pub fn clear_ticks(&mut self) {
        self.picks.clear();
    }

    pub fn tray_items(&self) -> Vec<TrayItem> {
        self.picks
            .ids()
            .filter_map(|id| {
                if let Some(file) = self.downloads.get((id - DOWNLOADS) as usize) {
                    return Some(TrayItem {
                        origin: Origin::Clean,
                        id,
                        group: Group::File,
                        fate: Fate::RecycleBin,
                        name: file.name.to_string(),
                        detail: "Downloads".to_string(),
                        warning: String::new(),
                        size: file.size,
                        icon: IconName::File,
                        rebuilds: false,
                    });
                }
                let file = self.unused.get(usize::try_from(id - UNUSED).ok()?)?;
                Some(TrayItem {
                    origin: Origin::Clean,
                    id,
                    group: Group::InstallerFile,
                    fate: Fate::Holding,
                    name: file.name.to_string(),
                    detail: file.app.to_string(),
                    warning: String::new(),
                    size: file.size,
                    icon: IconName::File,
                    rebuilds: false,
                })
            })
            .collect()
    }

    /// A run dealt with this file: downloads are gone, and Windows
    /// Installer files turn up under Held files.
    pub fn removed(&mut self, id: i32) {
        self.gone.insert(id);
        let unused = usize::try_from(id - UNUSED)
            .ok()
            .and_then(|at| self.unused.get(at));
        if let Some(file) = unused {
            self.held.push(DemoInstallerFile {
                date: "Today",
                ..file.clone()
            });
        }
    }
}

fn fits(file: &DemoInstallerFile, query: &str) -> bool {
    matches(query, &[file.name, file.app, file.publisher])
}
