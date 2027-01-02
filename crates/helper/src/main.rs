//! The elevated helper: the only part of UpkeepMe that runs with
//! administrator rights.
//!
//! The app starts it through Windows' prompt when a run needs it,
//! and it ends when the app closes the channel. It does nothing
//! without an app to talk to, and everything it may do is in
//! `apps::uninstall::helper`.

// No console window.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod arguments;
#[cfg(test)]
mod arguments_tests;

use std::process::ExitCode;

use apps::uninstall::helper::serve;
use apps::uninstall::leftover::SafetyLeftoverDoor;
use apps::uninstall::real::{ThisPc, elevated_rules};

use arguments::{Arguments, in_an_admin_folder, is_our_app};

// Nobody reads these but a person looking for a fault.
const NOT_FOR_YOU: u8 = 2;
const NOT_ELEVATED: u8 = 3;
const NO_CHANNEL: u8 = 4;
const NOT_OUR_APP: u8 = 5;
const NO_RULES: u8 = 6;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(code) => ExitCode::from(code),
    }
}

fn run() -> Result<(), u8> {
    let arguments = Arguments::read(std::env::args().skip(1)).ok_or(NOT_FOR_YOU)?;
    // Without the rights it is for, it would only fail later.
    if !platform::is_elevated().unwrap_or(false) {
        return Err(NOT_ELEVATED);
    }
    let (pipe, app) =
        platform::Pipe::connect(&arguments.pipe, arguments.app).map_err(|_| NO_CHANNEL)?;
    let own = std::env::current_exe().map_err(|_| NOT_OUR_APP)?;
    let own = own.to_string_lossy();
    if !is_our_app(&app, &own) || !in_an_admin_folder(&own) {
        return Err(NOT_OUR_APP);
    }
    let rules = elevated_rules().map_err(|_| NO_RULES)?;
    // An administrator can be a different user from the one
    // who uses the app. Leftover checks read that user's
    // apps, so they run only when the two users match; a
    // failed read counts as different, never as the same.
    let same_user = platform::current_user_sid()
        .is_ok_and(|own| platform::process_user_sid(arguments.app).is_ok_and(|other| other == own));
    serve(
        &pipe,
        &ThisPc::new(),
        &rules,
        &SafetyLeftoverDoor::new(),
        same_user,
    );
    Ok(())
}
