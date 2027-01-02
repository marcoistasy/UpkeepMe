//! Discovery, merging, uninstall commands, the queue,
//! leftovers and startup.
//!
//! Step 3a defined the record and the outside-world
//! traits; step 3b reads the uninstall registry through
//! them: [`PlatformRegistrySource`] adapts `platform`'s raw
//! entry reader, which handles hidden values, flags as
//! numbers or text, updates and protected names. Each
//! trait is per-entry, so one bad entry becomes a
//! [`ScanProblem`] and the other entries are still
//! returned. Store packages are read through
//! [`PlatformStoreSource`], Steam games through
//! [`PlatformSteamSource`] and Scoop through
//! [`PlatformScoopSource`]. Step 3g runs them all together:
//! see [`engine`].
//!
//! The types and traits live in [`types`], the scanners
//! in `scan_registry`, `scan_store` and `scan_other`, and
//! the shared pure helpers in `helpers`.

pub mod chocolatey_source;
pub mod directory;
mod directory_roots;
pub mod engine;
pub mod features_source;
pub mod leftover_sources;
pub mod leftovers;
pub mod registry_source;
pub mod scoop_source;
pub mod steam_source;
pub mod store_source;
pub mod uninstall;
pub use chocolatey_source::PlatformChocolateySource;
pub use features_source::PlatformFeatureSource;
pub use leftover_sources::{
    PlatformLeftoverFileSystem, PlatformRegistrySearchSource, PlatformShortcutSource,
};
pub use registry_source::PlatformRegistrySource;
pub use scoop_source::PlatformScoopSource;
pub use steam_source::PlatformSteamSource;
pub use store_source::PlatformStoreSource;

pub(crate) mod helpers;
mod scan_other;
mod scan_registry;
mod scan_store;
pub mod types;

pub use helpers::path_is_at_or_below;
pub use scan_other::{scan_chocolatey, scan_features, scan_scoop, scan_steam};
pub use scan_registry::scan_registry;
pub use scan_store::scan_store;
pub use types::*;

#[cfg(test)]
mod chocolatey_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod directory_roots_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod directory_tests;
#[cfg(test)]
mod engine_cache_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod engine_details_tests;
#[cfg(test)]
mod engine_fakes_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod engine_icons_tests;
#[cfg(test)]
mod engine_run_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod engine_sizes_tests;
#[cfg(test)]
mod engine_tests;
#[cfg(test)]
pub(crate) mod fakes;
#[cfg(test)]
mod features_tests;
#[cfg(test)]
mod ids_tests;
#[cfg(test)]
mod leftover_fakes_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod leftover_sources_tests;
#[cfg(test)]
mod leftovers_appcompat_flags_tests;
#[cfg(test)]
mod leftovers_audio_policy_tests;
#[cfg(test)]
mod leftovers_debug_tracing_tests;
#[cfg(test)]
mod leftovers_event_log_tests;
#[cfg(test)]
mod leftovers_firewall_tests;
#[cfg(test)]
mod leftovers_folders_tests;
#[cfg(test)]
mod leftovers_hard_cases_tests;
#[cfg(test)]
mod leftovers_heap_leak_tests;
#[cfg(test)]
mod leftovers_install_tests;
#[cfg(test)]
mod leftovers_installer_folders_tests;
#[cfg(test)]
mod leftovers_manager_tests;
#[cfg(test)]
mod leftovers_orphans_tests;
#[cfg(test)]
mod leftovers_ownership_tests;
#[cfg(test)]
mod leftovers_prefetch_tests;
#[cfg(test)]
mod leftovers_registered_applications_tests;
#[cfg(test)]
mod leftovers_registry_target_tests;
#[cfg(test)]
mod leftovers_registry_tests;
#[cfg(test)]
mod leftovers_shortcuts_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod leftovers_tests;
#[cfg(test)]
mod leftovers_tracing_tests;
#[cfg(test)]
mod leftovers_uninstaller_keys_tests;
#[cfg(test)]
mod leftovers_user_assist_tests;
#[cfg(test)]
mod leftovers_wer_tests;
#[cfg(test)]
mod real_tests;
#[cfg(test)]
mod registry_source_tests;
#[cfg(test)]
mod scanner_tests;
#[cfg(test)]
mod scoop_tests;
#[cfg(test)]
mod steam_tests;
#[cfg(test)]
mod store_tests;
#[cfg(test)]
mod uninstall_command_tests;
#[cfg(test)]
mod uninstall_helper_tests;
#[cfg(test)]
mod uninstall_other_tests;
#[cfg(test)]
#[allow(clippy::disallowed_methods)]
mod uninstall_process_tests;
#[cfg(test)]
mod uninstall_run_tests;
