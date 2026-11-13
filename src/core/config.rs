//! Optional configuration file `config.toml`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Deserialize;

use super::load::{LoadError, line_of};

/// Name of the default data directory in the user's home directory.
const DEFAULT_DATA_DIR: &str = "Cheatbox-Data";
/// Default global hotkey (Windows only).
const DEFAULT_HOTKEY: &str = "Super+Y";
/// Directory of the configuration file below the platform's configuration directory.
const CONFIG_DIR: &str = if cfg!(windows) {
    "Cheatbox"
} else {
    "cheatbox"
};
const CONFIG_FILE: &str = "config.toml";

/// Settings of `config.toml`; every setting has a default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Config {
    /// Directory with the data files.
    pub data_dir: PathBuf,
    /// Global hotkey, not yet parsed (Windows only).
    pub hotkey: String,
    /// Whether the popup closes when it loses focus.
    pub hide_on_focus_loss: bool,
}

/// File content; missing settings take their defaults.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    data_dir: Option<String>,
    hotkey: Option<String>,
    hide_on_focus_loss: Option<bool>,
}

impl Config {
    /// Defaults; `home` is the user's home directory, if known.
    pub fn defaults(home: Option<&Path>) -> Config {
        Config {
            data_dir: home.map_or_else(
                || PathBuf::from(DEFAULT_DATA_DIR),
                |home| home.join(DEFAULT_DATA_DIR),
            ),
            hotkey: DEFAULT_HOTKEY.to_string(),
            hide_on_focus_loss: true,
        }
    }

    /// Loads the configuration from its platform-specific location.
    /// A missing file means defaults; an invalid file yields defaults and an error.
    pub fn load() -> (Config, Option<LoadError>) {
        let home = dirs::home_dir();
        match config_path() {
            Some(path) => Config::load_from(&path, home.as_deref()),
            None => (Config::defaults(home.as_deref()), None),
        }
    }

    /// Loads the configuration from `path`; see [`Config::load`].
    pub fn load_from(path: &Path, home: Option<&Path>) -> (Config, Option<LoadError>) {
        match fs::read_to_string(path) {
            Ok(content) => match Config::parse(&content, home) {
                Ok(config) => (config, None),
                Err((line, message)) => (
                    Config::defaults(home),
                    Some(LoadError {
                        path: path.to_path_buf(),
                        line,
                        message,
                    }),
                ),
            },
            Err(err) if err.kind() == io::ErrorKind::NotFound => (Config::defaults(home), None),
            Err(err) => (
                Config::defaults(home),
                Some(LoadError {
                    path: path.to_path_buf(),
                    line: None,
                    message: format!("cannot read configuration file: {err}"),
                }),
            ),
        }
    }

    /// Parses the file content; an error carries the 1-based line, if known.
    fn parse(content: &str, home: Option<&Path>) -> Result<Config, (Option<usize>, String)> {
        let raw: RawConfig = toml::from_str(content).map_err(|err| {
            let line = err.span().map(|span| line_of(content, span.start));
            (line, err.message().to_string())
        })?;
        let mut config = Config::defaults(home);
        if let Some(data_dir) = raw.data_dir {
            if data_dir.trim().is_empty() {
                let line = content
                    .lines()
                    .position(|line| line.trim_start().starts_with("data_dir"))
                    .map(|index| index + 1);
                return Err((line, "data_dir must not be empty".to_string()));
            }
            config.data_dir = expand_home(&data_dir, home);
        }
        if let Some(hotkey) = raw.hotkey {
            config.hotkey = hotkey;
        }
        if let Some(hide_on_focus_loss) = raw.hide_on_focus_loss {
            config.hide_on_focus_loss = hide_on_focus_loss;
        }
        Ok(config)
    }
}

/// Location of `config.toml`: `%APPDATA%\Cheatbox` on Windows,
/// `$XDG_CONFIG_HOME/cheatbox` (usually `~/.config/cheatbox`) on Linux.
pub fn config_path() -> Option<PathBuf> {
    dirs::config_dir().map(|dir| dir.join(CONFIG_DIR).join(CONFIG_FILE))
}

/// Expands a `~` at the start of `path` (alone or followed by `/` or `\`) to `home`.
fn expand_home(path: &str, home: Option<&Path>) -> PathBuf {
    let Some(home) = home else {
        return PathBuf::from(path);
    };
    match path.strip_prefix('~') {
        Some("") => home.to_path_buf(),
        Some(rest) if rest.starts_with(['/', '\\']) => {
            home.join(rest.trim_start_matches(['/', '\\']))
        }
        _ => PathBuf::from(path),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home() -> PathBuf {
        PathBuf::from("/home/user")
    }

    fn parse(content: &str) -> Result<Config, (Option<usize>, String)> {
        Config::parse(content, Some(&home()))
    }

    #[test]
    fn empty_file_gives_defaults() {
        let config = parse("").unwrap();
        assert_eq!(config, Config::defaults(Some(&home())));
        assert_eq!(config.data_dir, home().join("Cheatbox-Data"));
        assert_eq!(config.hotkey, "Super+Y");
        assert!(config.hide_on_focus_loss);
    }

    #[test]
    fn defaults_without_home_use_relative_data_dir() {
        assert_eq!(
            Config::defaults(None).data_dir,
            PathBuf::from("Cheatbox-Data")
        );
    }

    #[test]
    fn reads_all_settings() {
        let config = parse(
            "data_dir = \"/data/cheatbox\"\nhotkey = \"Ctrl+Alt+Y\"\nhide_on_focus_loss = false\n",
        )
        .unwrap();
        assert_eq!(config.data_dir, PathBuf::from("/data/cheatbox"));
        assert_eq!(config.hotkey, "Ctrl+Alt+Y");
        assert!(!config.hide_on_focus_loss);
    }

    #[test]
    fn expands_tilde_in_data_dir() {
        let config = parse("data_dir = \"~/notes/cheats\"\n").unwrap();
        assert_eq!(config.data_dir, home().join("notes/cheats"));
        let config = parse("data_dir = '~\\cheats'\n").unwrap();
        assert_eq!(config.data_dir, home().join("cheats"));
        let config = parse("data_dir = \"~\"\n").unwrap();
        assert_eq!(config.data_dir, home());
    }

    #[test]
    fn tilde_elsewhere_is_kept() {
        assert_eq!(
            expand_home("~other/x", Some(&home())),
            PathBuf::from("~other/x")
        );
        assert_eq!(
            expand_home("/a/~/b", Some(&home())),
            PathBuf::from("/a/~/b")
        );
        assert_eq!(expand_home("~/x", None), PathBuf::from("~/x"));
    }

    #[test]
    fn unknown_field_is_an_error_with_line() {
        let (line, message) = parse("hotkey = \"Super+Y\"\nhide_on_focus = false\n").unwrap_err();
        assert_eq!(line, Some(2));
        assert!(message.contains("hide_on_focus"), "{message}");
    }

    #[test]
    fn wrong_type_is_an_error_with_line() {
        let (line, _) = parse("\n\nhide_on_focus_loss = \"no\"\n").unwrap_err();
        assert_eq!(line, Some(3));
    }

    #[test]
    fn empty_data_dir_is_an_error() {
        let (line, message) = parse("hotkey = \"Super+Y\"\ndata_dir = \" \"\n").unwrap_err();
        assert_eq!(line, Some(2));
        assert!(message.contains("data_dir"), "{message}");
    }

    #[test]
    fn missing_file_gives_defaults_without_error() {
        let dir = tempfile::tempdir().unwrap();
        let (config, error) = Config::load_from(&dir.path().join("config.toml"), Some(&home()));
        assert_eq!(config, Config::defaults(Some(&home())));
        assert!(error.is_none());
    }

    #[test]
    fn invalid_file_gives_defaults_and_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "hotkey = \"Ctrl+Y\"\ndata_dir = 3\n").unwrap();
        let (config, error) = Config::load_from(&path, Some(&home()));
        assert_eq!(config, Config::defaults(Some(&home())));
        let error = error.unwrap();
        assert_eq!(error.path, path);
        assert_eq!(error.line, Some(2));
    }

    #[test]
    fn valid_file_is_loaded() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("config.toml");
        fs::write(&path, "hide_on_focus_loss = false\n").unwrap();
        let (config, error) = Config::load_from(&path, Some(&home()));
        assert!(error.is_none());
        assert!(!config.hide_on_focus_loss);
    }

    #[test]
    fn config_path_uses_platform_directory_name() {
        if let Some(path) = config_path() {
            assert!(path.ends_with(Path::new(CONFIG_DIR).join("config.toml")));
        }
    }
}
