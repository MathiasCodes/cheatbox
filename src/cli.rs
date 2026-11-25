//! Command line: `cheatbox [show|quit]`, `--help` and `--version`.

use crate::platform::Request;

pub const USAGE: &str = "\
Usage: cheatbox [COMMAND]

Without a command, starts Cheatbox in the background with the popup hidden;
if Cheatbox is already running, shows the popup instead.

Commands:
  show    Show the popup, starting Cheatbox if it is not running
  quit    Ask the running instance to exit

Options:
  -h, --help     Show this help and exit
  -V, --version  Show the version and exit
";

/// What the command line asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cli {
    /// Start or reach the running instance; `None` starts with the popup hidden.
    Run(Option<Request>),
    Help,
    Version,
}

/// Parses the arguments without the program name.
pub fn parse(args: impl IntoIterator<Item = String>) -> Result<Cli, String> {
    let args: Vec<String> = args.into_iter().collect();
    match args.as_slice() {
        [] => Ok(Cli::Run(None)),
        [arg] if arg == "-h" || arg == "--help" => Ok(Cli::Help),
        [arg] if arg == "-V" || arg == "--version" => Ok(Cli::Version),
        [arg] => Request::from_name(arg)
            .map(|request| Cli::Run(Some(request)))
            .ok_or_else(|| format!("unknown command \"{arg}\"")),
        _ => Err("too many arguments".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_args(args: &[&str]) -> Result<Cli, String> {
        parse(args.iter().map(|arg| arg.to_string()))
    }

    #[test]
    fn parses_commands() {
        assert_eq!(parse_args(&[]), Ok(Cli::Run(None)));
        assert_eq!(parse_args(&["show"]), Ok(Cli::Run(Some(Request::Show))));

        assert_eq!(parse_args(&["quit"]), Ok(Cli::Run(Some(Request::Quit))));
        assert_eq!(parse_args(&["--help"]), Ok(Cli::Help));
        assert_eq!(parse_args(&["-h"]), Ok(Cli::Help));
        assert_eq!(parse_args(&["--version"]), Ok(Cli::Version));
        assert_eq!(parse_args(&["-V"]), Ok(Cli::Version));
    }

    #[test]
    fn rejects_unknown_and_extra_arguments() {
        assert_eq!(
            parse_args(&["toggle"]),
            Err("unknown command \"toggle\"".to_string())
        );
        assert!(!USAGE.contains("toggle"));
        assert!(parse_args(&["start"]).is_err());
        assert!(parse_args(&["show", "toggle"]).is_err());
        assert!(parse_args(&["--version", "show"]).is_err());
    }
}
