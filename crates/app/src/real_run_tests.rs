//! Real Run tests, over a pretend `Outside`.
//!
//! The scan is fake, the Review factory and the Run factory
//! both return a pretend PC, and no program is started. The
//! pretend clock advances only when the run waits, so half an
//! hour passes at once. The run is driven through the real
//! `MainWindow`: tick, Review, Run, then the row states the
//! events produce.

use std::time::Duration;

#[path = "real_run_tests/controls_tests.rs"]
mod controls;
#[path = "real_run_tests/fake_pc_tests.rs"]
mod fake_pc;
#[path = "real_run_tests/finished_tests.rs"]
mod finished;
#[path = "real_run_tests/lifecycle_tests.rs"]
mod lifecycle;
#[allow(clippy::disallowed_methods)]
#[path = "real_run_tests/log_tests.rs"]
mod log;
#[path = "real_run_tests/outcomes_tests.rs"]
mod outcomes;
#[path = "real_run_tests/outside_tests.rs"]
mod outside;
#[path = "real_run_tests/pretend_pc_tests.rs"]
mod pretend_pc;
#[path = "real_run_tests/pure_tests.rs"]
mod pure;
#[path = "real_run_tests/rows_tests.rs"]
mod rows;
#[path = "real_run_tests/setup_tests.rs"]
mod setup;

pub(crate) use fake_pc::act;
pub(crate) use pretend_pc::PcState;
pub(crate) use setup::{
    Setup, drain, one_app_setup, registry_app, run_item, start_run, start_setup, wait_finished,
    wait_run,
};
pub(crate) const PLAYER: &str = "Acme.Player_1.2.3.0_x64__8wekyb3d8bbwe";
pub(crate) const SECOND: Duration = Duration::from_secs(1);
pub(crate) const NEVER: Duration = Duration::from_secs(1_000_000);
