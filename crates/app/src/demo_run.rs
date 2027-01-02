//! Demo controller for the Run view and the Finished screen. A timer
//! plays the run over the items that were in the tray: Lumen Photo Editor
//! fails and Orbit Meetings stalls, so every state can be seen. Nothing is
//! uninstalled, moved or deleted.
//!
//! Order, from PLAN.md section 8: uninstalls, leftover search, caches,
//! files.

use slint::{ModelRc, VecModel};
use upkeepme_core::demo::{demo_leftovers, format_size};
use upkeepme_core::demo_care::{Outcome, RunRecord, RunRecordItem};

use crate::basket::{Fate, Origin, TrayItem, run_label};
use crate::demo_apps::AppsController;
use crate::rows::count;
use crate::{
    FailureItem, FinishedCommand, FinishedStatus, IconName, MainWindow, RunCommand, RunItem,
    RunRowState, RunStatus,
};

/// Steps before the demo skips a stuck app by itself, so an unattended
/// demo still ends. At 700 ms a step this leaves time to choose. The real
/// runner waits for the user.
const STUCK_STEPS: u32 = 10;
const DENIED: &str = "Its uninstaller closed with error 5: access denied.";

/// What a run did to one item, for the page it came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    App(usize),
    Tray(Origin, i32),
}

struct Step {
    source: Source,
    name: String,
    detail: String,
    letter: String,
    icon: IconName,
    size: u64,
    fate: Option<Fate>,
    state: RunRowState,
}

impl Step {
    fn is_app(&self) -> bool {
        matches!(self.source, Source::App(_))
    }

    fn outcome(&self) -> Outcome {
        match (self.state, self.fate) {
            (RunRowState::Failed, _) => Outcome::Failed,
            (RunRowState::Done, None) => Outcome::Uninstalled,
            (RunRowState::Done, Some(Fate::Permanent)) => Outcome::Deleted,
            (RunRowState::Done, Some(Fate::RecycleBin)) => Outcome::InRecycleBin,
            (RunRowState::Done, Some(Fate::Holding)) => Outcome::InHoldingFolder,
            _ => Outcome::Skipped,
        }
    }
}

#[derive(Default)]
pub struct RunController {
    steps: Vec<Step>,
    title: String,
    paused: bool,
    pause_asked: bool,
    stopping: bool,
    stuck_for: u32,
    // Keep waiting was pressed, or the app was retried in its own window.
    helped: Vec<usize>,
    leftovers: crate::finished_leftovers::FinishedLeftovers,
}

impl RunController {
    /// Takes the tray over. Returns false when there is nothing to do.
    pub fn start(&mut self, apps: &AppsController, items: &[TrayItem]) -> bool {
        let mut steps: Vec<Step> = apps
            .ticked()
            .map(|(index, app)| Step {
                source: Source::App(index),
                name: app.name.clone(),
                detail: String::new(),
                letter: app.icon_letter.clone(),
                icon: IconName::None,
                size: app.size_bytes,
                fate: None,
                state: RunRowState::Waiting,
            })
            .collect();
        let number = steps.len();
        let mut rest: Vec<&TrayItem> = items.iter().collect();
        rest.sort_by_key(|item| item.group);
        steps.extend(rest.into_iter().map(|item| Step {
            source: Source::Tray(item.origin, item.id),
            name: item.name.clone(),
            detail: item.detail.clone(),
            letter: String::new(),
            icon: item.icon,
            size: item.size,
            fate: Some(item.fate),
            state: RunRowState::Waiting,
        }));
        *self = Self {
            title: past_tense(&run_label(number, items)),
            steps,
            ..Self::default()
        };
        !self.steps.is_empty()
    }

    /// One step of the timer. Returns true when the run is over.
    pub fn tick(&mut self) -> bool {
        if self.paused {
            return false;
        }
        let active = self
            .steps
            .iter()
            .position(|step| matches!(step.state, RunRowState::Removing | RunRowState::Stuck));
        let Some(at) = active else {
            return self.start_next();
        };
        let helped = self.helped.contains(&at);
        let next = match (self.steps[at].state, self.steps[at].name.as_str()) {
            (RunRowState::Stuck, _) if !helped => {
                self.stuck_for += 1;
                if self.stuck_for < STUCK_STEPS {
                    return false;
                }
                RunRowState::Skipped
            }
            (_, "Lumen Photo Editor") if !helped => RunRowState::Failed,
            (_, "Orbit Meetings") if !helped => {
                self.stuck_for = 0;
                RunRowState::Stuck
            }
            _ => RunRowState::Done,
        };
        self.steps[at].state = next;
        if next != RunRowState::Stuck {
            self.settled()
        } else {
            false
        }
    }

    /// An item is finished: stop or pause here if that was asked for.
    fn settled(&mut self) -> bool {
        if self.stopping {
            return true;
        }
        if self.pause_asked && self.waiting() {
            self.paused = true;
            self.pause_asked = false;
        }
        !self.waiting()
    }

    fn waiting(&self) -> bool {
        self.steps
            .iter()
            .any(|step| step.state == RunRowState::Waiting)
    }

    fn start_next(&mut self) -> bool {
        let next = self
            .steps
            .iter_mut()
            .find(|step| step.state == RunRowState::Waiting);
        match next {
            Some(step) if !self.stopping => {
                step.state = RunRowState::Removing;
                false
            }
            _ => true,
        }
    }

    /// Rows count from the top of the list, where the note about
    /// leftovers sits after the apps.
    fn step_at(&self, row: i32) -> Option<usize> {
        let row = usize::try_from(row).ok()?;
        let apps = self.steps.iter().filter(|step| step.is_app()).count();
        match apps {
            0 => Some(row),
            _ if row < apps => Some(row),
            _ if row == apps => None,
            _ => Some(row - 1),
        }
        .filter(|&at| at < self.steps.len())
    }

    /// Returns true when the run is over.
    pub fn command(&mut self, command: RunCommand, row: i32) -> bool {
        match command {
            RunCommand::Pause if self.paused => self.paused = false,
            RunCommand::Pause => self.pause_asked = !self.pause_asked,
            RunCommand::Stop => {
                self.stopping = true;
                self.paused = false;
                // Nothing is under way, so there is nothing to finish.
                let busy = self
                    .steps
                    .iter()
                    .any(|step| matches!(step.state, RunRowState::Removing | RunRowState::Stuck));
                return !busy;
            }
            _ => {
                let Some(at) = self.step_at(row) else {
                    return false;
                };
                match command {
                    RunCommand::KeepWaiting => {
                        self.helped.push(at);
                        self.steps[at].state = RunRowState::Removing;
                    }
                    RunCommand::TryWindow => {
                        self.helped.push(at);
                        self.steps[at].state = RunRowState::Waiting;
                    }
                    _ => {
                        self.steps[at].state = RunRowState::Skipped;
                        return self.settled();
                    }
                }
            }
        }
        false
    }

    pub fn push(&self, window: &MainWindow) {
        let mut rows: Vec<RunItem> = self
            .steps
            .iter()
            .map(|step| RunItem {
                name: step.name.as_str().into(),
                size: format_size(step.size).into(),
                icon_letter: step.letter.as_str().into(),
                icon: step.icon,
                state: step.state,
                detail: match step.state {
                    RunRowState::Failed => format!("{DENIED} The app is still installed."),
                    RunRowState::Stuck => {
                        "No activity for 40 seconds. It may be waiting for an answer in another window."
                            .to_string()
                    }
                    _ => String::new(),
                }
                .into(),
                // The demo keeps what it has always shown: every
                // stuck row offers Skip and End, and a failed row
                // offers its own window.
                word: String::new().into(),
                can_skip: true,
                can_end: true,
                can_try_window: step.state == RunRowState::Failed,
            })
            .collect();
        let apps = self.steps.iter().filter(|step| step.is_app()).count();
        if apps > 0 {
            rows.insert(
                apps,
                RunItem {
                    name: "Then UpkeepMe looks for anything these apps left behind.".into(),
                    icon: IconName::Search,
                    state: RunRowState::Note,
                    ..Default::default()
                },
            );
        }
        crate::demo::sync_runs(window, rows);
        window.set_run_status(self.status());
    }

    fn number(&self, state: RunRowState) -> usize {
        self.steps.iter().filter(|step| step.state == state).count()
    }

    fn status(&self) -> RunStatus {
        let (done, failed, skipped) = (
            self.number(RunRowState::Done),
            self.number(RunRowState::Failed),
            self.number(RunRowState::Skipped),
        );
        let settled = done + failed + skipped;
        let total = self.steps.len();
        let counts = [(done, "done"), (failed, "failed"), (skipped, "skipped")]
            .into_iter()
            .filter(|(number, _)| *number > 0)
            .map(|(number, word)| format!("{number} {word}"))
            .collect::<Vec<_>>()
            .join(", ");
        RunStatus {
            title: if self.paused {
                format!("Paused before item {} of {total}", settled + 1)
            } else {
                format!("Removing item {} of {total}", (settled + 1).min(total))
            }
            .into(),
            counts: counts.into(),
            progress: settled as f32 / total.max(1) as f32,
            note: if self.stopping {
                "Stopping after this item. The rest stay as they are."
            } else if self.pause_asked {
                "Pausing after this item."
            } else {
                ""
            }
            .into(),
            paused: self.paused,
            pause_asked: self.pause_asked,
            stopping: self.stopping,
        }
    }

    /// Collects the leftovers of the apps that are really gone.
    pub fn finish(&mut self) {
        let apps: Vec<&str> = self
            .steps
            .iter()
            .filter(|step| step.state == RunRowState::Done)
            .map(|step| step.name.as_str())
            .collect();
        let found: Vec<upkeepme_core::demo::DemoLeftover> = demo_leftovers()
            .into_iter()
            .filter(|leftover| apps.contains(&leftover.app.as_str()))
            .collect();
        self.leftovers = crate::finished_leftovers::FinishedLeftovers::from_demo(&found);
    }

    /// Everything the run removed, for the pages to take off their lists.
    pub fn removed(&self) -> Vec<Source> {
        self.steps
            .iter()
            .filter(|step| step.state == RunRowState::Done)
            .map(|step| step.source)
            .collect()
    }

    fn bytes(&self, outcomes: &[Outcome]) -> u64 {
        self.steps
            .iter()
            .filter(|step| outcomes.contains(&step.outcome()))
            .map(|step| step.size)
            .sum()
    }

    fn summary(&self) -> String {
        let apps = self
            .steps
            .iter()
            .filter(|step| step.outcome() == Outcome::Uninstalled)
            .count();
        let freed = self.bytes(&[Outcome::Uninstalled, Outcome::Deleted]);
        let done = self.number(RunRowState::Done);
        let text = match (apps, freed) {
            _ if done == 0 => "Nothing was removed".to_string(),
            (0, 0) => format!("Moved {}", count(done, "item", "items")),
            (0, _) => format!("Freed {}", format_size(freed)),
            _ => format!(
                "Removed {} and freed {}",
                count(apps, "app", "apps"),
                format_size(freed)
            ),
        };
        if self.stopping {
            format!("Stopped early. {text}")
        } else {
            text
        }
    }

    /// Space that is not free yet, and why.
    fn space_note(&self) -> String {
        let mut notes = Vec::new();
        let bin = self.bytes(&[Outcome::InRecycleBin]);
        if bin > 0 {
            notes.push(format!(
                "Another {} is in the Recycle Bin. That space is freed when you empty it.",
                format_size(bin)
            ));
        }
        let held = self.bytes(&[Outcome::InHoldingFolder]);
        if held > 0 {
            notes.push(format!(
                "{} moved to the holding folder. That space is freed when you delete the files permanently.",
                format_size(held)
            ));
        }
        notes.join(" ")
    }

    pub fn push_finished(&self, window: &MainWindow) {
        let keys = self.leftovers.items.iter().any(|item| {
            matches!(
                item.kind,
                upkeepme_core::leftovers::LeftoverKind::RegistryKey
            )
        });
        window.set_finished_status(FinishedStatus {
            summary: self.summary().into(),
            space_note: self.space_note().into(),
            leftovers_title: format!(
                "These apps left {} behind",
                count(self.leftovers.items.len(), "thing", "things")
            )
            .into(),
            leftovers_note: self.leftovers.note().into(),
            footer_note: match (self.leftovers.items.is_empty(), keys) {
                (true, _) => "This run is saved in Activity.",
                (false, true) => {
                    "Folders go to the Recycle Bin. The registry key is backed up first."
                }
                (false, false) => "Folders go to the Recycle Bin.",
            }
            .into(),
            remove_label: self.leftovers.remove_label().into(),
            show_uncertain: self.leftovers.show_uncertain,
            has_uncertain: self.leftovers.has_uncertain(),
            remove_enabled: self.leftovers.remove_enabled(),
        });
        let failures: Vec<FailureItem> = self
            .steps
            .iter()
            .filter(|step| step.state == RunRowState::Failed)
            .map(|step| FailureItem {
                name: format!("{} is still installed.", step.name).into(),
                detail: DENIED.into(),
                can_try_window: true,
            })
            .collect();
        window.set_finished_failures(ModelRc::new(VecModel::from(failures)));
        window.set_finished_leftovers(ModelRc::new(VecModel::from(self.leftovers.visible_rows())));
    }

    /// Returns the finished record once the user is done with the screen.
    pub fn finished_command(&mut self, command: FinishedCommand, row: i32) -> Option<RunRecord> {
        match command {
            FinishedCommand::Toggle => {
                self.leftovers.toggle_visible(row);
                None
            }
            FinishedCommand::Expand => {
                self.leftovers.expand_visible(row);
                None
            }
            FinishedCommand::ShowUncertain => {
                self.leftovers.toggle_uncertain();
                None
            }
            FinishedCommand::TryWindow => {
                let failed = self
                    .steps
                    .iter_mut()
                    .filter(|step| step.state == RunRowState::Failed)
                    .nth(row as usize);
                if let Some(step) = failed {
                    step.state = RunRowState::Done;
                }
                None
            }
            FinishedCommand::Remove => Some(self.record(true)),
            FinishedCommand::Leave => Some(self.record(false)),
        }
    }

    fn record(&self, with_leftovers: bool) -> RunRecord {
        let mut items: Vec<RunRecordItem> = self
            .steps
            .iter()
            .map(|step| RunRecordItem {
                name: step.name.clone(),
                detail: match step.state {
                    RunRowState::Failed => DENIED.trim_end_matches('.').to_string(),
                    _ => step.detail.clone(),
                },
                outcome: step.outcome(),
                size: Some(step.size),
            })
            .collect();
        if with_leftovers {
            items.extend(
                self.leftovers
                    .items
                    .iter()
                    .filter(|left| left.selected && left.tickable)
                    .map(|left| {
                        let key = matches!(
                            left.kind,
                            upkeepme_core::leftovers::LeftoverKind::RegistryKey
                                | upkeepme_core::leftovers::LeftoverKind::RegistryValue
                        );
                        RunRecordItem {
                            name: left.path.clone(),
                            detail: if key {
                                "Leftover registry key"
                            } else {
                                "Leftover folder"
                            }
                            .to_string(),
                            outcome: if key {
                                Outcome::BackedUp
                            } else {
                                Outcome::InRecycleBin
                            },
                            size: left.size_bytes,
                        }
                    }),
            );
        }
        RunRecord {
            day: "Today".to_string(),
            time: "Just now".to_string(),
            title: self.title.clone(),
            items,
        }
    }
}

/// "Uninstall 6 apps and remove 5 items" becomes the title in Activity.
fn past_tense(label: &str) -> String {
    [
        ("Uninstall ", "Uninstalled "),
        ("Permanently delete ", "Permanently deleted "),
        ("Move ", "Moved "),
        ("Remove ", "Removed "),
        (" remove ", " removed "),
    ]
    .iter()
    .fold(label.to_string(), |text, (from, to)| text.replace(from, to))
}
