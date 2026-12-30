//! Demo controller for the Home page. The readings are fixed waves from
//! `upkeepme_core::demo_care`; no performance counter is read.

use slint::{ModelRc, VecModel};
use upkeepme_core::demo::format_size;
use upkeepme_core::demo_care::demo_reading;

use crate::demo_state::DemoState;
use crate::{HomeView, MainWindow, ProcessItem, Reading, Suggestion};

const SECONDS: u64 = 60;
/// Drive C: gets its own sentence below this much free space.
const LOW_SPACE: u64 = 20_000_000_000;

/// Where a suggestion leads. The wiring opens the page and sets it up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lead {
    Caches,
    UnusedFolders,
    Startup,
    LargestFiles,
}

pub struct HomePage {
    second: u64,
    leads: Vec<Lead>,
    waiting: bool,
}

/// What Home needs to know from the other pages.
pub struct Overview {
    pub free: u64,
    pub caches: u64,
    pub unused_folders: usize,
    pub startup: usize,
}

impl HomePage {
    pub fn new(state: DemoState) -> Self {
        Self {
            second: SECONDS,
            leads: Vec::new(),
            waiting: state == DemoState::Scanning,
        }
    }

    pub fn lead(&self, index: i32) -> Option<Lead> {
        self.leads.get(index as usize).copied()
    }

    /// Pushes the sentence, the suggestions and the score.
    pub fn refresh(&mut self, seen: &Overview, window: &MainWindow) {
        let mut suggestions = Vec::new();
        self.leads.clear();
        let mut suggest = |lead, title: String, detail: &str, action: &str| {
            self.leads.push(lead);
            suggestions.push(Suggestion {
                title: title.into(),
                detail: detail.into(),
                action: action.into(),
            });
        };
        if seen.free < LOW_SPACE {
            suggest(
                Lead::LargestFiles,
                "Make room on drive C:".to_string(),
                "Your largest files are the quickest way.",
                "See largest files",
            );
        }
        if seen.caches > 1_000_000_000 {
            suggest(
                Lead::Caches,
                format!("Clean {} of caches", format_size(seen.caches)),
                "Apps rebuild these when they need them.",
                "Review caches",
            );
        }
        if seen.unused_folders > 0 {
            suggest(
                Lead::UnusedFolders,
                format!("Look at {} unused program folders", seen.unused_folders),
                "Their apps are gone, but the folders stayed.",
                "Show folders",
            );
        }
        if seen.startup > 5 {
            suggest(
                Lead::Startup,
                format!("{} apps start with Windows", seen.startup),
                "Switching some off can make signing in faster.",
                "Review startup",
            );
        }
        let low = seen.free < LOW_SPACE;
        let mut reasons = vec![format!(
            "Drive C: has {} free. {}",
            format_size(seen.free),
            if low {
                "Windows needs about 20 GB to update."
            } else {
                "That is plenty."
            }
        )];
        let mut score = if low { 62 } else { 90 };
        if seen.startup > 5 {
            score -= 6;
            reasons.push(format!(
                "{} apps start with Windows, which slows signing in.",
                seen.startup
            ));
        }
        reasons.push("Memory, processor and drive health are all fine.".to_string());
        window.set_home_view(HomeView {
            headline: if low {
                "Drive C: is almost full"
            } else {
                "This PC is in good shape"
            }
            .into(),
            detail: if suggestions.is_empty() {
                "Nothing needs doing."
            } else {
                "Nothing is urgent. These would help."
            }
            .into(),
            score: format!("{score} out of 100").into(),
            // No score without the readings it is based on.
            reasons: model(
                if self.waiting { Vec::new() } else { reasons }
                    .into_iter()
                    .map(Into::into)
                    .collect(),
            ),
            waiting: if self.waiting {
                "Waiting for the first readings"
            } else {
                ""
            }
            .into(),
        });
        window.set_suggestions(model(suggestions));
        self.push_readings(window);
    }

    /// One second later.
    pub fn tick(&mut self, window: &MainWindow) {
        self.second += 1;
        self.push_readings(window);
    }

    fn push_readings(&self, window: &MainWindow) {
        if self.waiting {
            return;
        }
        let first = self.second - SECONDS;
        let last = |which| demo_reading(which, self.second);
        let reading = |which, name: &str, value: String, detail: &str| Reading {
            name: name.into(),
            value: value.into(),
            detail: detail.into(),
            values: model(
                (first..=self.second)
                    .map(|s| demo_reading(which, s))
                    .collect(),
            ),
        };
        window.set_readings(model(vec![
            reading(0, "Processor", format!("{:.0}%", last(0) * 100.0), ""),
            reading(1, "Memory", format!("{:.1} GB", last(1) * 16.0), "of 16 GB"),
            reading(2, "Drive", format!("{:.0} MB/s", last(2) * 500.0), "C:"),
            reading(3, "Network", format!("{:.0} Mbps", last(3) * 100.0), ""),
        ]));
        let busy = last(0) * 100.0;
        let process = |name: &str, share: f32, memory: &str| ProcessItem {
            name: name.into(),
            processor: format!("{:.0}%", busy * share).into(),
            memory: memory.into(),
        };
        window.set_processes(model(vec![
            process("Orbit Meetings", 0.36, "1.2 GB"),
            process("Chrome", 0.27, "2.4 GB"),
            process("Cadence Studio 12", 0.14, "860 MB"),
            process("Harbor Mail", 0.08, "310 MB"),
            process("Tidewater VPN", 0.05, "96 MB"),
        ]));
    }
}

fn model<T: Clone + 'static>(values: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(values))
}
