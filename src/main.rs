//! Cheatbox: launcher popup for keyboard shortcuts and shell commands.

// No console window in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod cli;
mod platform;
mod ui;

use std::process::ExitCode;

use cheatbox::core::Config;

use cli::Cli;
use platform::{Instance, Request};

fn main() -> ExitCode {
    let request = match cli::parse(std::env::args().skip(1)) {
        Ok(Cli::Run(request)) => request,
        Ok(Cli::Help) => {
            platform::attach_console();
            print!("{}", cli::USAGE);
            return ExitCode::SUCCESS;
        }
        Ok(Cli::Version) => {
            platform::attach_console();
            println!("cheatbox {}", cheatbox::VERSION);
            return ExitCode::SUCCESS;
        }
        Err(error) => {
            platform::attach_console();
            eprintln!("cheatbox: {error}\n\n{}", cli::USAGE);
            return ExitCode::from(2);
        }
    };

    // Held until the process exits.
    let _guard = match platform::acquire_instance() {
        Ok(Instance::Primary(guard)) => guard,
        Ok(Instance::Secondary) => {
            // A plain start while running shows the popup.
            let request = request.unwrap_or(Request::Show);
            return match platform::forward(request) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(&error),
            };
        }
        Err(error) => return fail(&error),
    };
    if request == Some(Request::Quit) {
        platform::attach_console();
        eprintln!("cheatbox: not running");
        return ExitCode::SUCCESS;
    }

    let (config, config_error) = Config::load();
    match ui::run(&config, config_error, request.is_some()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => fail(&error),
    }
}

fn fail(error: &str) -> ExitCode {
    platform::attach_console();
    eprintln!("cheatbox: {error}");
    ExitCode::FAILURE
}
