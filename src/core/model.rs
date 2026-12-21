//! Data model: one environment per data file with its shortcuts and commands.

use std::path::PathBuf;

use serde::Deserialize;

/// Operating system an entry applies to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    Linux,
}

impl Os {
    /// Name used in data files.
    pub fn name(self) -> &'static str {
        match self {
            Os::Windows => "windows",
            Os::Linux => "linux",
        }
    }

    /// The operating system Cheatbox is running on; everything except Windows counts as Linux.
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else {
            Os::Linux
        }
    }
}

/// Applications and window titles that select an environment as context.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Detect {
    /// Process image names on Windows, for example `firefox.exe`.
    #[serde(default)]
    pub windows: Vec<String>,
    /// Window resource classes on KDE, for example `firefox`.
    #[serde(default)]
    pub kde: Vec<String>,
    /// Window title patterns on all platforms, for example `Yazi: *`.
    #[serde(default)]
    pub title: Vec<String>,
}

/// The window that was in the foreground before the popup was shown.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Foreground {
    /// The process image name on Windows, for example `Code.exe`, the window
    /// resource class on KDE, for example `code`; empty if unknown.
    pub application: String,
    /// The window title; empty if unknown.
    pub title: String,
}

/// An environment, read from one data file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Environment {
    /// Display name; unique across all files (case-insensitive).
    pub name: String,
    #[serde(default)]
    pub description: Option<String>,
    /// Default operating system for all entries.
    #[serde(default)]
    pub os: Option<Os>,
    #[serde(default)]
    pub detect: Detect,
    #[serde(default)]
    pub shortcuts: Vec<Shortcut>,
    #[serde(default)]
    pub commands: Vec<Command>,
    /// The data file the environment was loaded from; not part of the file content.
    #[serde(skip)]
    pub source: PathBuf,
}

/// A keyboard shortcut.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Shortcut {
    pub name: String,
    /// Keys as written in the file; validated against the key notation when loaded.
    pub keys: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub os: Option<Os>,
    #[serde(default)]
    pub keywords: Vec<String>,
}

/// A shell command.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub name: String,
    /// The command; placeholders are written as `<name>`.
    pub command: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub os: Option<Os>,
    #[serde(default)]
    pub keywords: Vec<String>,
}

impl Environment {
    /// Effective operating system of an entry with its own `os`:
    /// the entry's, else the environment's; `None` means all operating systems.
    pub fn effective_os(&self, entry_os: Option<Os>) -> Option<Os> {
        entry_os.or(self.os)
    }

    /// Whether an entry with its own `os` applies to `os`.
    pub fn entry_applies_to(&self, entry_os: Option<Os>, os: Os) -> bool {
        self.effective_os(entry_os)
            .is_none_or(|effective| effective == os)
    }

    /// Whether the `detect` section names `application` (case-insensitive): a process
    /// image name in `detect.windows` on Windows, a window resource class in
    /// `detect.kde` on Linux.
    pub fn detects(&self, os: Os, application: &str) -> bool {
        let names = match os {
            Os::Windows => &self.detect.windows,
            Os::Linux => &self.detect.kde,
        };
        let application = application.to_lowercase();
        names.iter().any(|name| name.to_lowercase() == application)
    }

    /// Whether a `detect.title` pattern matches `title`.
    pub fn detects_title(&self, title: &str) -> bool {
        self.detect
            .title
            .iter()
            .any(|pattern| title_matches(pattern, title))
    }
}

/// Indices of the environments that `foreground` selects as context, in data
/// order: all whose title patterns match the title, else all that name the
/// application.
pub fn context_of(environments: &[Environment], os: Os, foreground: &Foreground) -> Vec<usize> {
    let matching = |detects: &dyn Fn(&Environment) -> bool| -> Vec<usize> {
        environments
            .iter()
            .enumerate()
            .filter(|(_, environment)| detects(environment))
            .map(|(index, _)| index)
            .collect()
    };
    let by_title = if foreground.title.is_empty() {
        Vec::new()
    } else {
        matching(&|environment| environment.detects_title(&foreground.title))
    };
    if !by_title.is_empty() || foreground.application.is_empty() {
        return by_title;
    }
    matching(&|environment| environment.detects(os, &foreground.application))
}

/// Whether `pattern` matches the whole of `title`, ignoring case; `*` stands for
/// any number of characters, including none.
fn title_matches(pattern: &str, title: &str) -> bool {
    let pattern: Vec<char> = pattern.to_lowercase().chars().collect();
    let title: Vec<char> = title.to_lowercase().chars().collect();
    // Greedy matching that backtracks only to the most recent `*`.
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < title.len() {
        if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if p < pattern.len() && pattern[p] == title[t] {
            p += 1;
            t += 1;
        } else if let Some((star_p, star_t)) = star {
            p = star_p + 1;
            t = star_t + 1;
            star = Some((star_p, t));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

impl Shortcut {
    /// Effective operating system within `environment`; `None` means all.
    pub fn effective_os(&self, environment: &Environment) -> Option<Os> {
        environment.effective_os(self.os)
    }

    /// Whether the shortcut applies to `os` within `environment`.
    pub fn applies_to(&self, environment: &Environment, os: Os) -> bool {
        environment.entry_applies_to(self.os, os)
    }
}

impl Command {
    /// Effective operating system within `environment`; `None` means all.
    pub fn effective_os(&self, environment: &Environment) -> Option<Os> {
        environment.effective_os(self.os)
    }

    /// Whether the command applies to `os` within `environment`.
    pub fn applies_to(&self, environment: &Environment, os: Os) -> bool {
        environment.entry_applies_to(self.os, os)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn environment(os: Option<Os>) -> Environment {
        Environment {
            name: "Test".to_string(),
            os,
            ..Environment::default()
        }
    }

    #[test]
    fn effective_os_prefers_entry_then_environment() {
        let shortcut = Shortcut {
            os: Some(Os::Linux),
            ..Shortcut::default()
        };
        assert_eq!(
            shortcut.effective_os(&environment(Some(Os::Windows))),
            Some(Os::Linux)
        );

        let shortcut = Shortcut::default();
        assert_eq!(
            shortcut.effective_os(&environment(Some(Os::Windows))),
            Some(Os::Windows)
        );
        assert_eq!(shortcut.effective_os(&environment(None)), None);
    }

    #[test]
    fn applies_to_all_without_os() {
        let command = Command::default();
        let env = environment(None);
        assert!(command.applies_to(&env, Os::Windows));
        assert!(command.applies_to(&env, Os::Linux));

        let env = environment(Some(Os::Linux));
        assert!(!command.applies_to(&env, Os::Windows));
        assert!(command.applies_to(&env, Os::Linux));
    }

    #[test]
    fn detects_application_per_os_case_insensitively() {
        let env = Environment {
            detect: Detect {
                windows: vec!["Code.exe".to_string()],
                kde: vec!["code".to_string()],
                ..Detect::default()
            },
            ..environment(None)
        };
        assert!(env.detects(Os::Windows, "code.EXE"));
        assert!(!env.detects(Os::Windows, "code"));
        assert!(env.detects(Os::Linux, "Code"));
        assert!(!env.detects(Os::Linux, "firefox"));
    }

    #[test]
    fn detects_only_with_the_list_of_the_os() {
        let env = Environment {
            detect: Detect {
                windows: vec!["firefox".to_string()],
                ..Detect::default()
            },
            ..environment(None)
        };
        assert!(env.detects(Os::Windows, "Firefox"));
        assert!(!env.detects(Os::Linux, "firefox"));
        assert!(!environment(None).detects(Os::Linux, ""));
    }

    #[test]
    fn title_pattern_matches_whole_title_ignoring_case() {
        assert!(title_matches("Yazi: *", "yazi: ~/Downloads"));
        assert!(title_matches("Yazi: *", "Yazi: "));
        assert!(!title_matches("Yazi: *", "nvim - Yazi: ~"));
        assert!(title_matches("* - Lazygit", "cheatbox-rust - Lazygit"));
        assert!(!title_matches("* - Lazygit", "cheatbox-rust - Lazygit <2>"));
        assert!(title_matches("Sinota", "SINOTA"));
        assert!(!title_matches("Sinota", "Sinota 2"));
    }

    #[test]
    fn title_pattern_backtracks_over_stars() {
        assert!(title_matches("*a*b", "xaxab"));
        assert!(title_matches("a**b", "ab"));
        assert!(title_matches("*", ""));
        assert!(!title_matches("*a*b", "xaxa"));
        assert!(title_matches("* - Ä*", "x - äb"));
    }

    fn detecting(name: &str, kde: &[&str], title: &[&str]) -> Environment {
        Environment {
            name: name.to_string(),
            detect: Detect {
                kde: kde.iter().map(ToString::to_string).collect(),
                title: title.iter().map(ToString::to_string).collect(),
                ..Detect::default()
            },
            ..Environment::default()
        }
    }

    fn foreground(application: &str, title: &str) -> Foreground {
        Foreground {
            application: application.to_string(),
            title: title.to_string(),
        }
    }

    #[test]
    fn context_prefers_title_over_application() {
        let environments = [
            detecting("Kitty", &["kitty"], &[]),
            detecting("yazi", &[], &["Yazi: *"]),
        ];
        let context = |application, title| {
            context_of(&environments, Os::Linux, &foreground(application, title))
        };
        assert_eq!(context("kitty", "Yazi: ~"), [1]);
        assert_eq!(context("kitty", "~/src"), [0]);
        assert_eq!(context("", "Yazi: ~"), [1]);
        assert_eq!(context("firefox", "Mozilla Firefox"), []);
        assert_eq!(context("", ""), []);
    }

    #[test]
    fn context_takes_all_matching_environments() {
        let environments = [
            detecting("Kitty", &["kitty"], &[]),
            detecting("Lazygit", &[], &["* - Lazygit"]),
            detecting("Shell", &["kitty", "konsole"], &[]),
            detecting("Git", &["kitty"], &["*Lazygit*"]),
        ];
        let context = |title| context_of(&environments, Os::Linux, &foreground("kitty", title));
        assert_eq!(context("repo - Lazygit"), [1, 3]);
        assert_eq!(context("~/src"), [0, 2, 3]);
    }

    #[test]
    fn current_os_matches_target() {
        assert_eq!(Os::current() == Os::Windows, cfg!(windows));
    }
}
