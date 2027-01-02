//! Plain types, the tray and run plan, settings, formatting and scoring rules. No Windows calls and no file access.

pub mod app;
pub mod demo;
pub mod demo_care;
pub mod demo_clean;
pub mod demo_storage;
pub mod export;
#[cfg(test)]
mod export_tests;
pub mod leftovers;
#[cfg(test)]
mod leftovers_tests;
pub mod merge;
#[cfg(test)]
mod merge_tests;
pub mod name_match;
#[cfg(test)]
mod name_match_tests;
pub mod sift4;
#[cfg(test)]
mod sift4_tests;
pub mod similar_names;
#[cfg(test)]
mod similar_names_tests;
