//! Demo controller for the Startup page. Switches change this list and
//! nothing else: no registry value, folder, task or service is touched.

use upkeepme_core::demo_care::{DemoStartupItem, demo_startup_items};

use crate::demo_state::DemoState;
use crate::rows::{ListPage, Scan, ScanWords, blank, count, matches, scan_view};
use crate::{ListEvent, ListItem, PageCommand, PageView, RowControl, Tone};

const WORDS: ScanWords = ScanWords {
    looking: "Looking for startup items",
    empty: (
        "Nothing starts with Windows",
        "No startup items were found besides Windows' own.",
    ),
    no_match: "No startup items match",
    partial: (
        "Some startup items may be missing",
        "Scheduled tasks could not be read. Everything else is listed.",
    ),
    failed: (
        "UpkeepMe could not read the startup items",
        "Windows refused access to the registry and the startup folders. Scan again, or restart as administrator.",
    ),
    admin: (
        "Services need administrator rights to change",
        "You can switch everything else on or off now.",
    ),
};

pub struct StartupPage {
    items: Vec<DemoStartupItem>,
    scan: Scan,
    search: String,
    focused: Option<i32>,
    // What Undo takes back.
    last: Option<usize>,
}

impl StartupPage {
    pub fn new(state: DemoState) -> Self {
        Self {
            items: demo_startup_items(),
            scan: Scan::new(state),
            search: String::new(),
            focused: None,
            last: None,
        }
    }

    fn needs_admin(&self, item: &DemoStartupItem) -> bool {
        self.scan.state == DemoState::Admin && item.source.starts_with("Service")
    }

    /// How many items start with Windows now.
    pub fn starting(&self) -> usize {
        self.items.iter().filter(|item| item.on).count()
    }

    fn flip(&mut self, id: i32) {
        let Some(item) = self.items.get(id as usize) else {
            return;
        };
        if !self.needs_admin(item) {
            self.items[id as usize].on = !self.items[id as usize].on;
            self.last = Some(id as usize);
        }
    }
}

impl ListPage for StartupPage {
    fn rows(&self) -> Vec<ListItem> {
        self.items
            .iter()
            .enumerate()
            .take(self.scan.found(self.items.len()))
            .filter(|(_, item)| {
                self.scan.state != DemoState::Partial || item.source != "Scheduled task"
            })
            .filter(|(_, item)| matches(&self.search, &[item.name, item.publisher, item.source]))
            .map(|(index, item)| ListItem {
                control: if self.needs_admin(item) {
                    RowControl::FixedSwitch
                } else {
                    RowControl::Switch
                },
                title: item.name.into(),
                subtitle: item.publisher.into(),
                middle: item.source.into(),
                status: if item.on { "Starts" } else { "Switched off" }.into(),
                tone: Tone::Normal,
                checked: i32::from(item.on),
                ..blank(index as i32)
            })
            .collect()
    }

    fn view(&self, rows: &[ListItem]) -> PageView {
        let last = self.last.map(|at| &self.items[at]);
        let settled = !matches!(self.scan.state, DemoState::Empty | DemoState::Failed);
        PageView {
            scan: scan_view(
                &self.scan,
                &WORDS,
                rows.len(),
                !self.search.trim().is_empty(),
            ),
            summary: if settled {
                format!(
                    "{} with Windows. Windows' own services are not listed",
                    count(self.starting(), "app starts", "apps start")
                )
            } else {
                String::new()
            }
            .into(),
            placeholder: "Search startup items".into(),
            notice: last
                .map(|item| {
                    let what = if item.on { "on" } else { "off" };
                    format!("Switched {what} {}", item.name)
                })
                .unwrap_or_default()
                .into(),
            notice_action: if last.is_some() { "Undo" } else { "" }.into(),
            ..Default::default()
        }
    }

    fn list_event(&mut self, event: ListEvent, id: i32) {
        match event {
            ListEvent::Moved => self.focused = Some(id),
            ListEvent::Toggle => self.flip(id),
            _ => {}
        }
    }

    fn command(&mut self, command: PageCommand) {
        match command {
            PageCommand::Refresh => self.scan.start(),
            PageCommand::NoticeAction => {
                if let Some(at) = self.last.take() {
                    self.items[at].on = !self.items[at].on;
                }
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
        running
    }

    fn search(&self) -> &str {
        &self.search
    }

    fn set_search(&mut self, text: String) {
        self.search = text;
    }

    fn focused(&self) -> Option<i32> {
        self.focused
    }

    fn set_focused(&mut self, id: i32) {
        self.focused = Some(id);
    }
}
