//! The pretend `Outside` and the factories that make it.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use apps::types::{StoreManifest, StorePackage};
use apps::uninstall::Outside;
use apps::uninstall::command::Files;
use apps::uninstall::helper::Line;
use apps::uninstall::one_app::{EntryRead, Family, FeatureRead, PackageRead, StartFailure};
use upkeepme_core::app::RegistryKeyRef;

use crate::real_review::OutsideFactory;
use crate::real_run::RunFactory;

use super::fake_pc::{ClosedLine, DoneLine, HelperKind};
use super::pretend_pc::PcState;

#[derive(Default)]
pub(super) struct FakeFiles {
    files: std::collections::HashSet<String>,
}

impl FakeFiles {
    fn with(files: &[&str]) -> Self {
        let mut set: std::collections::HashSet<String> =
            files.iter().map(|file| file.to_lowercase()).collect();
        set.insert(r"C:\Windows\System32\msiexec.exe".to_lowercase());
        set.insert(r"C:\Windows\System32\Dism.exe".to_lowercase());
        Self { files: set }
    }
}

impl Files for FakeFiles {
    fn is_file(&self, path: &str) -> bool {
        self.files.contains(&path.to_lowercase())
    }

    fn has_nsis_mark(&self, _path: &str) -> bool {
        false
    }

    fn variable(&self, _name: &str) -> Option<String> {
        None
    }

    fn system_folder(&self) -> Option<String> {
        Some(r"C:\Windows\System32".to_owned())
    }
}

struct FakeOutside {
    pc: Arc<PcState>,
    files: FakeFiles,
}

impl Outside for FakeOutside {
    fn read_entry(&self, key: &RegistryKeyRef) -> EntryRead {
        let count = {
            let mut counts = self.pc.read_counts.lock().unwrap();
            let count = counts.entry(key.subkey.clone()).or_insert(0);
            *count += 1;
            *count
        };
        let result = if count >= 2
            && let Some(read) = self.pc.second_read.lock().unwrap().get(&key.subkey)
        {
            read.clone()
        } else {
            self.pc
                .entries
                .lock()
                .unwrap()
                .get(&key.subkey)
                .cloned()
                .unwrap_or(EntryRead::Gone)
        };
        *self.pc.review_reads.lock().unwrap() += 1;
        let gate = {
            let mut used = self.pc.review_gate_used.lock().unwrap();
            let gate = self.pc.review_gate.lock().unwrap().clone();
            if *used || gate.is_none() {
                None
            } else {
                *used = true;
                gate
            }
        };
        if let Some(gate) = gate {
            gate.wait();
        }
        result
    }

    fn read_package(&self, full_name: &str) -> PackageRead {
        self.pc
            .packages
            .lock()
            .unwrap()
            .get(full_name)
            .cloned()
            .unwrap_or(PackageRead::Gone { names: Vec::new() })
    }

    fn read_feature(&self, _name: &str) -> FeatureRead {
        self.pc.feature.lock().unwrap().clone()
    }

    fn files(&self) -> &dyn Files {
        &self.files
    }

    fn installer_busy(&self) -> bool {
        *self.pc.clock.lock().unwrap() < *self.pc.installer_busy_until.lock().unwrap()
    }

    fn start(&self, launch: &apps::uninstall::Launch) -> Result<Box<dyn Family>, StartFailure> {
        if let Some(gate) = self.pc.gate.lock().unwrap().clone() {
            gate.wait();
        }
        self.pc.started.lock().unwrap().push(launch.program.clone());
        let name = launch.program.split('\\').nth(1).unwrap_or("other");
        let act = self
            .pc
            .acts
            .lock()
            .unwrap()
            .get(&name.to_lowercase())
            .cloned()
            .ok_or_else(|| StartFailure::Other {
                reason: "no pretend act".to_owned(),
                code: None,
            })?;
        if let Some(failure) = &act.start_failure {
            return Err(failure.clone());
        }
        self.pc.begin(name, act)
    }

    fn start_with_prompt(
        &self,
        launch: &apps::uninstall::Launch,
    ) -> Result<Box<dyn Family>, StartFailure> {
        if let Some(gate) = self.pc.prompt_gate.lock().unwrap().clone() {
            gate.wait();
        }
        self.pc
            .started
            .lock()
            .unwrap()
            .push(format!("prompt {}", launch.program));
        let name = launch.program.split('\\').nth(1).unwrap_or("other");
        let act = self
            .pc
            .acts
            .lock()
            .unwrap()
            .get(&name.to_lowercase())
            .cloned()
            .ok_or_else(|| StartFailure::Other {
                reason: "no pretend act".to_owned(),
                code: None,
            })?;
        if let Some(failure) = &act.prompt_failure {
            return Err(failure.clone());
        }
        self.pc.begin(name, act)
    }

    fn helper(&self) -> Result<Arc<dyn Line>, StartFailure> {
        match *self.pc.helper_kind.lock().unwrap() {
            HelperKind::PromptDeclined => Err(StartFailure::PromptDeclined),
            HelperKind::NeedsAdministrator => Err(StartFailure::NeedsAdministrator),
            HelperKind::NeedsOwnPrompt => Err(StartFailure::NeedsOwnPrompt),
            HelperKind::NotInstalledInProgramFiles => Err(StartFailure::NotInstalledInProgramFiles),
            HelperKind::ClosedLine => Ok(Arc::new(ClosedLine)),
            HelperKind::DoneLine => Ok(Arc::new(DoneLine {
                calls: Mutex::new(0),
            })),
        }
    }

    fn remove_package(&self, full_name: &str) -> Result<Box<dyn Family>, StartFailure> {
        self.pc
            .started
            .lock()
            .unwrap()
            .push(format!("remove {full_name}"));
        let act = self
            .pc
            .acts
            .lock()
            .unwrap()
            .get("store")
            .cloned()
            .ok_or_else(|| StartFailure::Other {
                reason: "no pretend act".to_owned(),
                code: None,
            })?;
        self.pc.begin("store", act)
    }

    fn now(&self) -> Duration {
        *self.pc.clock.lock().unwrap()
    }

    fn wait(&self, time: Duration) {
        self.pc.advance(time);
    }
}

pub(crate) fn fake_files() -> FakeFiles {
    FakeFiles::with(&[
        r"C:\a\un.exe",
        r"C:\b\un.exe",
        r"C:\c\un.exe",
        r"C:\d\un.exe",
        r"C:\steam\steam.exe",
    ])
}

pub(crate) fn make_outside(pc: Arc<PcState>) -> Box<dyn Outside> {
    Box::new(FakeOutside {
        pc,
        files: fake_files(),
    }) as Box<dyn Outside>
}

pub(crate) fn review_factory(pc: Arc<PcState>) -> OutsideFactory {
    Arc::new(move |_window: isize| make_outside(Arc::clone(&pc)))
}

pub(crate) fn run_factory(pc: Arc<PcState>) -> RunFactory {
    Arc::new(move |_window: isize| {
        *pc.factory_calls.lock().unwrap() += 1;
        pc.factory_threads
            .lock()
            .unwrap()
            .push(std::thread::current().id());
        make_outside(Arc::clone(&pc))
    })
}

pub(crate) fn delayed_run_factory(pc: Arc<PcState>, delay: Duration) -> RunFactory {
    Arc::new(move |_window: isize| {
        std::thread::sleep(delay);
        *pc.factory_calls.lock().unwrap() += 1;
        make_outside(Arc::clone(&pc))
    })
}

pub(crate) fn store_package(full_name: &str) -> StorePackage {
    StorePackage {
        package_name: full_name.to_owned(),
        short_name: full_name.split('_').next().unwrap_or("").to_owned(),
        display_name: None,
        resolved_display_name: None,
        publisher: None,
        display_version: None,
        install_location: Some(format!(r"C:\Program Files\WindowsApps\{full_name}")),
        icon_source: None,
        uninstall_command: None,
        is_framework: false,
        is_resource_package: false,
        is_bundle: false,
        signature_system: false,
        status_unavailable: false,
        manifest: StoreManifest::Removable,
    }
}
