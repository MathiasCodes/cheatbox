//! Cheatbox: launcher popup for keyboard shortcuts and shell commands.

// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod platform;
mod ui;

use std::process::ExitCode;

use cheatbox::core::Config;

fn main() -> ExitCode {
    let (config, config_error) = Config::load();
    match ui::run(&config, config_error) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("cheatbox: {error}");
            ExitCode::FAILURE
        }
    }
}
