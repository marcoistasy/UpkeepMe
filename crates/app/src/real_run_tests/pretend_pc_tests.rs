//! The pretend PC: entries, packages, acts and the clock.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use apps::uninstall::command::Registered;
use apps::uninstall::one_app::StartFailure;
use apps::uninstall::one_app::{EntryRead, Family, FeatureRead, Look, PackageRead};

use super::fake_pc::{Act, Door, HelperKind};
use super::outside::store_package;

pub(crate) struct PcState {
    pub(super) entries: Mutex<HashMap<String, EntryRead>>,
    pub(super) packages: Mutex<HashMap<String, PackageRead>>,
    pub(super) feature: Mutex<FeatureRead>,
    pub(super) acts: Mutex<HashMap<String, Act>>,
    pub(super) started: Mutex<Vec<String>>,
    pub(super) end_calls: Mutex<usize>,
    pub(super) clock: Mutex<Duration>,
    pub(super) pending_removals: Mutex<Vec<(String, Duration)>>,
    pub(super) read_counts: Mutex<HashMap<String, usize>>,
    pub(super) second_read: Mutex<HashMap<String, EntryRead>>,
    pub(super) installer_busy_until: Mutex<Duration>,
    pub(super) helper_kind: Mutex<HelperKind>,
    pub(super) factory_calls: Mutex<usize>,
    pub(super) factory_threads: Mutex<Vec<std::thread::ThreadId>>,
    pub(super) attempts: Mutex<HashMap<String, usize>>,
    pub(super) gate: Mutex<Option<Arc<Door>>>,
    /// A gate for `start_with_prompt` only: the run waits
    /// inside Windows' prompt until it opens.
    pub(super) prompt_gate: Mutex<Option<Arc<Door>>>,
    /// A gate for `read_entry` only, holding the first read
    /// after it is set, so a check can be held while the
    /// sheet is closed or superseded. Later reads pass.
    pub(super) review_gate: Mutex<Option<Arc<Door>>>,
    pub(super) review_gate_used: Mutex<bool>,
    pub(super) review_reads: Mutex<usize>,
}

impl Default for PcState {
    fn default() -> Self {
        Self {
            entries: Mutex::new(HashMap::new()),
            packages: Mutex::new(HashMap::new()),
            feature: Mutex::new(FeatureRead::On),
            acts: Mutex::new(HashMap::new()),
            started: Mutex::new(Vec::new()),
            end_calls: Mutex::new(0),
            clock: Mutex::new(Duration::ZERO),
            pending_removals: Mutex::new(Vec::new()),
            read_counts: Mutex::new(HashMap::new()),
            second_read: Mutex::new(HashMap::new()),
            installer_busy_until: Mutex::new(Duration::ZERO),
            helper_kind: Mutex::new(HelperKind::PromptDeclined),
            factory_calls: Mutex::new(0),
            factory_threads: Mutex::new(Vec::new()),
            attempts: Mutex::new(HashMap::new()),
            gate: Mutex::new(None),
            prompt_gate: Mutex::new(None),
            review_gate: Mutex::new(None),
            review_gate_used: Mutex::new(false),
            review_reads: Mutex::new(0),
        }
    }
}

impl PcState {
    pub(crate) fn new() -> Arc<Self> {
        Arc::new(Self {
            feature: Mutex::new(FeatureRead::On),
            helper_kind: Mutex::new(HelperKind::PromptDeclined),
            ..Self::default()
        })
    }

    pub(crate) fn with_entry(self: &Arc<Self>, subkey: &str, read: EntryRead) -> Arc<Self> {
        self.entries.lock().unwrap().insert(subkey.to_owned(), read);
        Arc::clone(self)
    }

    pub(crate) fn with_command(self: &Arc<Self>, subkey: &str, command: &str) -> Arc<Self> {
        self.with_entry(
            subkey,
            EntryRead::Present(Registered {
                key_name: subkey.to_owned(),
                name: Some(subkey.to_owned()),
                uninstall: Some(command.to_owned()),
                ..Registered::default()
            }),
        )
    }

    pub(crate) fn with_second_read(self: &Arc<Self>, subkey: &str, read: EntryRead) -> Arc<Self> {
        self.second_read
            .lock()
            .unwrap()
            .insert(subkey.to_owned(), read);
        Arc::clone(self)
    }

    pub(crate) fn with_act(self: &Arc<Self>, name: &str, act: Act) -> Arc<Self> {
        self.acts.lock().unwrap().insert(name.to_lowercase(), act);
        Arc::clone(self)
    }

    pub(crate) fn with_package(self: &Arc<Self>, full_name: &str) -> Arc<Self> {
        self.packages.lock().unwrap().insert(
            full_name.to_owned(),
            PackageRead::Present(Box::new(store_package(full_name))),
        );
        Arc::clone(self)
    }

    pub(crate) fn with_gate(self: &Arc<Self>, gate: Arc<Door>) -> Arc<Self> {
        *self.gate.lock().unwrap() = Some(gate);
        Arc::clone(self)
    }

    pub(crate) fn with_prompt_gate(self: &Arc<Self>, gate: Arc<Door>) -> Arc<Self> {
        *self.prompt_gate.lock().unwrap() = Some(gate);
        Arc::clone(self)
    }

    pub(crate) fn with_review_gate(self: &Arc<Self>, gate: Arc<Door>) -> Arc<Self> {
        *self.review_gate.lock().unwrap() = Some(gate);
        Arc::clone(self)
    }

    pub(crate) fn review_reads(&self) -> usize {
        *self.review_reads.lock().unwrap()
    }

    pub(crate) fn with_helper(self: &Arc<Self>, kind: HelperKind) -> Arc<Self> {
        *self.helper_kind.lock().unwrap() = kind;
        Arc::clone(self)
    }

    pub(crate) fn busy_for(self: &Arc<Self>, until: Duration) -> Arc<Self> {
        *self.installer_busy_until.lock().unwrap() = until;
        Arc::clone(self)
    }

    pub(crate) fn started(&self) -> Vec<String> {
        self.started.lock().unwrap().clone()
    }

    pub(crate) fn end_calls(&self) -> usize {
        *self.end_calls.lock().unwrap()
    }

    pub(crate) fn advance(&self, time: Duration) {
        let now = {
            let mut clock = self.clock.lock().unwrap();
            *clock += time;
            *clock
        };
        std::thread::sleep(Duration::from_millis(1));
        let due: Vec<String> = self
            .pending_removals
            .lock()
            .unwrap()
            .extract_if(.., |(_, at)| *at <= now)
            .map(|(name, _)| name)
            .collect();
        for name in due {
            if name == "the feature" {
                *self.feature.lock().unwrap() = FeatureRead::Off;
            } else if self.packages.lock().unwrap().remove(&name).is_some() {
            } else {
                self.entries.lock().unwrap().remove(&name);
            }
        }
    }

    pub(crate) fn begin(
        self: &Arc<Self>,
        name: &str,
        act: Act,
    ) -> Result<Box<dyn Family>, StartFailure> {
        if act.panic {
            panic!("pretend panic");
        }
        let attempt = {
            let mut attempts = self.attempts.lock().unwrap();
            let count = attempts.entry(name.to_lowercase()).or_insert(0);
            let attempt = *count;
            *count += 1;
            attempt
        };
        if act.fail_once && attempt == 0 {
            return Err(StartFailure::Other {
                reason: "pretend".to_owned(),
                code: Some(42),
            });
        }
        let now = *self.clock.lock().unwrap();
        for (name, after) in &act.removes {
            self.pending_removals
                .lock()
                .unwrap()
                .push((name.clone(), now + *after));
        }
        Ok(Box::new(Pretend {
            act,
            since: now,
            pc: Arc::clone(self),
        }))
    }
}

struct Pretend {
    act: Act,
    since: Duration,
    pc: Arc<PcState>,
}

impl Family for Pretend {
    fn look(&mut self) -> Result<Look, String> {
        let elapsed = (*self.pc.clock.lock().unwrap()).saturating_sub(self.since);
        if elapsed < self.act.ends {
            Ok(Look {
                running: 1,
                exit_code: None,
                used: Some(if self.act.idle {
                    (Duration::ZERO, 0)
                } else {
                    (elapsed, elapsed.as_secs() * 1_000_000)
                }),
                sees_children: true,
            })
        } else {
            Ok(Look {
                running: 0,
                exit_code: Some(self.act.code),
                used: None,
                sees_children: true,
            })
        }
    }

    fn end(&mut self) -> Result<(), String> {
        *self.pc.end_calls.lock().unwrap() += 1;
        if self.act.end_fails {
            Err("pretend refusal".to_owned())
        } else {
            Ok(())
        }
    }
}
