//! One-off migration of Cheatbox data from the Go/Wails YAML format (one file per
//! entry in `Commands/` and `Shortcuts/`) to one TOML file per environment.

mod migrate;
mod render;

use std::env;
use std::ffi::OsString;
use std::path::Path;
use std::process::ExitCode;

const USAGE: &str = "\
Usage: cheatbox-migrate <SOURCE_DIR> <TARGET_DIR>

Converts Cheatbox data from the old YAML format (one file per entry in
SOURCE_DIR/Commands and SOURCE_DIR/Shortcuts) to one TOML file per
environment in TARGET_DIR.

TARGET_DIR must not exist or must be empty; existing files are never
overwritten. After writing, TARGET_DIR is loaded again as a self-check.

Options:
  -h, --help  Show this help message and exit

Exit codes: 0 success, 1 migration failed, 2 invalid arguments.";

fn main() -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let is_option = |arg: &OsString| arg.to_string_lossy().starts_with('-');
    if args.len() != 2 || args.iter().any(is_option) {
        eprintln!("error: expected exactly two arguments\n\n{USAGE}");
        return ExitCode::from(2);
    }

    let outcome = migrate::migrate(Path::new(&args[0]), Path::new(&args[1]));
    for line in &outcome.lines {
        println!("{line}");
    }
    for warning in &outcome.warnings {
        eprintln!("warning: {warning}");
    }
    for error in &outcome.errors {
        eprintln!("error: {error}");
    }
    if outcome.errors.is_empty() {
        ExitCode::SUCCESS
    } else {
        eprintln!("Migration failed.");
        ExitCode::FAILURE
    }
}
