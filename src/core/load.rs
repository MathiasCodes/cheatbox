//! Loading of all data files in the data directory.

use std::collections::HashMap;
use std::fmt;
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::Deserialize;
use toml::Spanned;

use super::keys::KeySpec;
use super::model::Environment;

/// Result of loading the data directory: all valid environments and the errors of
/// the skipped files.
#[derive(Debug, Default)]
pub struct LoadResult {
    /// Environments in file name order (case-insensitive); entries keep file order.
    pub environments: Vec<Environment>,
    pub errors: Vec<LoadError>,
}

/// An error in a data file (the file is skipped) or in the configuration file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadError {
    pub path: PathBuf,
    /// 1-based line, if known.
    pub line: Option<usize>,
    pub message: String,
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.line {
            Some(line) => write!(f, "{}:{}: {}", self.path.display(), line, self.message),
            None => write!(f, "{}: {}", self.path.display(), self.message),
        }
    }
}

impl std::error::Error for LoadError {}

/// The data directory itself cannot be read, for example because it does not exist.
#[derive(Debug)]
pub struct DataDirError {
    pub path: PathBuf,
    pub source: io::Error,
}

impl fmt::Display for DataDirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cannot read data directory {}: {}",
            self.path.display(),
            self.source
        )
    }
}

impl std::error::Error for DataDirError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.source)
    }
}

/// Loads all `*.toml` files directly in `dir`. Files with errors are skipped and
/// reported in [`LoadResult::errors`]; an unreadable directory is an error.
pub fn load_dir(dir: &Path) -> Result<LoadResult, DataDirError> {
    let entries = fs::read_dir(dir).map_err(|source| DataDirError {
        path: dir.to_path_buf(),
        source,
    })?;

    let mut result = LoadResult::default();
    let mut files = Vec::new();
    for entry in entries {
        match entry {
            Ok(entry) => {
                let path = entry.path();
                if is_toml_file(&path) {
                    files.push(path);
                }
            }
            Err(err) => result.errors.push(LoadError {
                path: dir.to_path_buf(),
                line: None,
                message: format!("cannot read directory entry: {err}"),
            }),
        }
    }
    files.sort_by_cached_key(|path| {
        let name = path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        (name.to_lowercase(), name)
    });

    // Lower-case environment name -> file that defined it first.
    let mut defined: HashMap<String, PathBuf> = HashMap::new();
    for path in files {
        match load_file(&path) {
            Ok((environment, name_line)) => {
                let key = environment.name.to_lowercase();
                if let Some(first) = defined.get(&key) {
                    result.errors.push(LoadError {
                        path,
                        line: Some(name_line),
                        message: format!(
                            "environment \"{}\" is already defined in {}",
                            environment.name,
                            first.display()
                        ),
                    });
                } else {
                    defined.insert(key, path);
                    result.environments.push(environment);
                }
            }
            Err(errors) => result.errors.extend(errors),
        }
    }
    Ok(result)
}

fn is_toml_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
        && path.is_file()
}

/// Loads one data file; returns the environment and the line of its name.
fn load_file(path: &Path) -> Result<(Environment, usize), Vec<LoadError>> {
    let content = fs::read_to_string(path).map_err(|err| {
        vec![LoadError {
            path: path.to_path_buf(),
            line: None,
            message: format!("cannot read file: {err}"),
        }]
    })?;
    parse_environment(path, &content)
}

/// Spans needed for error lines after the structure has been validated.
#[derive(Deserialize)]
struct EnvironmentSpans {
    name: Spanned<String>,
    #[serde(default)]
    detect: DetectSpans,
    #[serde(default)]
    shortcuts: Vec<EntrySpans>,
    #[serde(default)]
    commands: Vec<EntrySpans>,
}

#[derive(Default, Deserialize)]
struct DetectSpans {
    #[serde(default)]
    title: Vec<Spanned<String>>,
}

#[derive(Deserialize)]
struct EntrySpans {
    name: Spanned<String>,
    keys: Option<Spanned<String>>,
}

fn parse_environment(path: &Path, content: &str) -> Result<(Environment, usize), Vec<LoadError>> {
    let error = |span: Option<Range<usize>>, message: String| LoadError {
        path: path.to_path_buf(),
        line: span.map(|span| line_of(content, span.start)),
        message,
    };
    let toml_error = |err: toml::de::Error| vec![error(err.span(), err.message().to_string())];

    let mut environment: Environment = toml::from_str(content).map_err(toml_error)?;
    let spans: EnvironmentSpans = toml::from_str(content).map_err(toml_error)?;

    let mut errors = Vec::new();
    if environment.name.trim().is_empty() {
        errors.push(error(
            Some(spans.name.span()),
            "environment name must not be empty".to_string(),
        ));
    }
    for span in &spans.detect.title {
        if span.get_ref().trim().is_empty() {
            errors.push(error(
                Some(span.span()),
                "title pattern must not be empty".to_string(),
            ));
        }
    }
    for (shortcut, span) in environment.shortcuts.iter().zip(&spans.shortcuts) {
        if shortcut.name.trim().is_empty() {
            errors.push(error(
                Some(span.name.span()),
                "shortcut name must not be empty".to_string(),
            ));
        }
        if let Err(err) = KeySpec::parse(&shortcut.keys) {
            errors.push(error(
                span.keys.as_ref().map(Spanned::span),
                format!(
                    "invalid keys \"{}\" in shortcut \"{}\": {err}",
                    shortcut.keys, shortcut.name
                ),
            ));
        }
    }
    for (command, span) in environment.commands.iter().zip(&spans.commands) {
        if command.name.trim().is_empty() {
            errors.push(error(
                Some(span.name.span()),
                "command name must not be empty".to_string(),
            ));
        }
    }

    if errors.is_empty() {
        environment.source = path.to_path_buf();
        Ok((environment, line_of(content, spans.name.span().start)))
    } else {
        Err(errors)
    }
}

/// 1-based line of a byte offset.
pub(super) fn line_of(content: &str, offset: usize) -> usize {
    let end = offset.min(content.len());
    content.as_bytes()[..end]
        .iter()
        .filter(|&&b| b == b'\n')
        .count()
        + 1
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::model::Os;
    use tempfile::TempDir;

    const FIREFOX: &str = r#"name = "Firefox"
description = "Web browser"   # optional

[detect]                      # optional
windows = ["firefox.exe"]
kde = ["firefox"]

[[shortcuts]]
name = "Open add-ons"
keys = "Ctrl + Shift + A"
category = "Miscellaneous"
description = "Opens the add-ons and themes manager."

[[shortcuts]]
name = "Close tab"
keys = "Ctrl + W"
os = "windows"

[[commands]]
name = "Show profile directory"
command = 'explorer.exe "%APPDATA%\Mozilla\Firefox\Profiles"'
os = "windows"
keywords = ["settings"]
"#;

    fn data_dir(files: &[(&str, &str)]) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        for (name, content) in files {
            fs::write(dir.path().join(name), content).unwrap();
        }
        dir
    }

    fn load(dir: &TempDir) -> LoadResult {
        load_dir(dir.path()).unwrap()
    }

    fn names(result: &LoadResult) -> Vec<&str> {
        result
            .environments
            .iter()
            .map(|env| env.name.as_str())
            .collect()
    }

    fn single_error(result: &LoadResult) -> &LoadError {
        assert_eq!(result.errors.len(), 1, "errors: {:?}", result.errors);
        &result.errors[0]
    }

    #[test]
    fn loads_spec_example() {
        let dir = data_dir(&[("firefox.toml", FIREFOX)]);
        let result = load(&dir);
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);
        assert_eq!(result.environments.len(), 1);

        let env = &result.environments[0];
        assert_eq!(env.name, "Firefox");
        assert_eq!(env.description.as_deref(), Some("Web browser"));
        assert_eq!(env.os, None);
        assert_eq!(env.detect.windows, ["firefox.exe"]);
        assert_eq!(env.detect.kde, ["firefox"]);
        assert_eq!(env.source, dir.path().join("firefox.toml"));

        let names: Vec<&str> = env.shortcuts.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["Open add-ons", "Close tab"]);
        assert_eq!(env.shortcuts[0].keys, "Ctrl + Shift + A");
        assert_eq!(env.shortcuts[0].category.as_deref(), Some("Miscellaneous"));
        assert_eq!(env.shortcuts[1].os, Some(Os::Windows));
        assert!(env.shortcuts[1].keywords.is_empty());

        let command = &env.commands[0];
        assert_eq!(
            command.command,
            r#"explorer.exe "%APPDATA%\Mozilla\Firefox\Profiles""#
        );
        assert_eq!(command.keywords, ["settings"]);
    }

    #[test]
    fn effective_os_uses_environment_default() {
        let content = r#"name = "Bash"
os = "linux"

[[commands]]
name = "List"
command = "ls"

[[commands]]
name = "Dir"
command = "dir"
os = "windows"
"#;
        let dir = data_dir(&[("bash.toml", content)]);
        let result = load(&dir);
        let env = &result.environments[0];
        assert_eq!(env.commands[0].effective_os(env), Some(Os::Linux));
        assert_eq!(env.commands[1].effective_os(env), Some(Os::Windows));
        assert!(!env.commands[0].applies_to(env, Os::Windows));
    }

    #[test]
    fn unknown_field_is_reported_with_line() {
        let content =
            "name = \"Test\"\n\n[[shortcuts]]\nname = \"A\"\nkeys = \"A\"\ncatgory = \"x\"\n";
        let dir = data_dir(&[("test.toml", content)]);
        let result = load(&dir);
        assert!(result.environments.is_empty());
        let error = single_error(&result);
        assert_eq!(error.path, dir.path().join("test.toml"));
        assert_eq!(error.line, Some(6));
        assert!(error.message.contains("catgory"), "{}", error.message);
    }

    #[test]
    fn missing_keys_is_reported() {
        let content = "name = \"Test\"\n\n[[shortcuts]]\nname = \"A\"\n";
        let dir = data_dir(&[("test.toml", content)]);
        let result = load(&dir);
        assert!(result.environments.is_empty());
        let error = single_error(&result);
        assert!(error.message.contains("keys"), "{}", error.message);
        assert!(error.line.is_some());
    }

    #[test]
    fn missing_environment_name_is_reported() {
        let dir = data_dir(&[("test.toml", "description = \"x\"\n")]);
        let result = load(&dir);
        assert!(single_error(&result).message.contains("name"));
    }

    #[test]
    fn wrong_type_is_reported_with_line() {
        let content = "name = \"Test\"\nos = 3\n";
        let dir = data_dir(&[("test.toml", content)]);
        let result = load(&dir);
        assert_eq!(single_error(&result).line, Some(2));
    }

    #[test]
    fn invalid_keys_are_reported_with_line() {
        let content = "name = \"Test\"\n\n[[shortcuts]]\nname = \"A\"\nkeys = \"A\"\n\n[[shortcuts]]\nname = \"B\"\nkeys = \"Ctrl + \"\n";
        let dir = data_dir(&[("test.toml", content)]);
        let result = load(&dir);
        assert!(result.environments.is_empty());
        let error = single_error(&result);
        assert_eq!(error.line, Some(9));
        assert!(error.message.contains("\"B\""), "{}", error.message);
    }

    #[test]
    fn empty_names_are_reported() {
        let content = "name = \" \"\n\n[[commands]]\nname = \"\"\ncommand = \"ls\"\n";
        let dir = data_dir(&[("test.toml", content)]);
        let result = load(&dir);
        let lines: Vec<Option<usize>> = result.errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, [Some(1), Some(4)]);
    }

    #[test]
    fn empty_title_patterns_are_reported() {
        let content = "name = \"yazi\"\n\n[detect]\ntitle = [\n  \"Yazi: *\",\n  \"\",\n]\n";
        let dir = data_dir(&[("test.toml", content)]);
        let result = load(&dir);
        let lines: Vec<Option<usize>> = result.errors.iter().map(|e| e.line).collect();
        assert_eq!(lines, [Some(6)]);
    }

    #[test]
    fn title_patterns_are_loaded() {
        let content = "name = \"yazi\"\n\n[detect]\ntitle = [\"Yazi: *\"]\n";
        let dir = data_dir(&[("test.toml", content)]);
        let result = load(&dir);
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);
        assert_eq!(result.environments[0].detect.title, ["Yazi: *"]);
    }

    #[test]
    fn duplicate_environment_name_skips_later_file() {
        let dir = data_dir(&[
            ("a.toml", "name = \"Firefox\"\n"),
            ("b.toml", "# second\nname = \"firefox\"\n"),
        ]);
        let result = load(&dir);
        assert_eq!(names(&result), ["Firefox"]);
        let error = single_error(&result);
        assert_eq!(error.path, dir.path().join("b.toml"));
        assert_eq!(error.line, Some(2));
    }

    #[test]
    fn other_files_and_subdirectories_are_ignored() {
        let dir = data_dir(&[
            ("a.toml", "name = \"A\"\n"),
            ("readme.md", "not toml"),
            ("config.yaml", "name: x"),
        ]);
        let sub = dir.path().join("sub.toml");
        fs::create_dir(&sub).unwrap();
        fs::write(sub.join("b.toml"), "name = \"B\"\n").unwrap();
        let result = load(&dir);
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);
        assert_eq!(names(&result), ["A"]);
    }

    #[test]
    fn files_are_loaded_in_case_insensitive_name_order() {
        let dir = data_dir(&[
            ("c.toml", "name = \"C\"\n"),
            ("B.toml", "name = \"B\"\n"),
            ("a.toml", "name = \"A\"\n"),
        ]);
        assert_eq!(names(&load(&dir)), ["A", "B", "C"]);
    }

    #[test]
    fn faulty_file_does_not_stop_others() {
        let dir = data_dir(&[
            ("a.toml", "name = \"A\"\n"),
            ("b.toml", "name = \n"),
            ("c.toml", "name = \"C\"\n"),
        ]);
        let result = load(&dir);
        assert_eq!(names(&result), ["A", "C"]);
        assert_eq!(single_error(&result).line, Some(1));
    }

    #[test]
    fn missing_directory_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("missing");
        let err = load_dir(&missing).unwrap_err();
        assert_eq!(err.path, missing);
        assert_eq!(err.source.kind(), io::ErrorKind::NotFound);
    }

    #[test]
    fn line_of_counts_from_one() {
        assert_eq!(line_of("a\nb\nc", 0), 1);
        assert_eq!(line_of("a\nb\nc", 2), 2);
        assert_eq!(line_of("a\r\nb", 3), 2);
        assert_eq!(line_of("a", 99), 1);
    }
}
