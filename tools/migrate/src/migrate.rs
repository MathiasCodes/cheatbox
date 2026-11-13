//! Reading of the old YAML entries, conversion and writing of the TOML files.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use cheatbox::core::{file_name_for_environment, load_dir, normalise_keys};
use serde::Deserialize;
use serde::de::IgnoredAny;

use crate::render::{DetectSpec, render};

/// Sample entries from the old agent instructions; not migrated.
const SAMPLE_FILES: &[&str] = &["docker-ps.yaml", "npm-install.yaml", "vscode-format.yaml"];

/// `detect` tables for known environments (exact environment name). Only these
/// environments get one; everything else is left for manual editing.
const DETECT: &[(&str, DetectSpec)] = &[
    (
        "Firefox",
        DetectSpec {
            windows: &["firefox.exe"],
            kde: &["firefox"],
        },
    ),
    (
        "Visual Studio Code",
        DetectSpec {
            windows: &["Code.exe"],
            kde: &["code"],
        },
    ),
    (
        "Teams",
        DetectSpec {
            windows: &["ms-teams.exe"],
            kde: &[],
        },
    ),
    (
        "WezTerm",
        DetectSpec {
            windows: &["wezterm-gui.exe"],
            kde: &["org.wezfurlong.wezterm"],
        },
    ),
    (
        "Kitty",
        DetectSpec {
            windows: &[],
            kde: &["kitty"],
        },
    ),
];

/// One entry of the old format; field names as in the Go/Wails implementation.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct OldEntry {
    #[serde(default)]
    category: Option<String>,
    #[serde(default)]
    command: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    environment: Option<String>,
    #[serde(default)]
    #[allow(dead_code)]
    id: Option<IgnoredAny>,
    #[serde(default)]
    #[allow(dead_code)]
    modified: Option<IgnoredAny>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
    #[serde(rename = "type", default)]
    kind: Option<String>,
}

/// A converted entry; `value` holds the keys of a shortcut or the command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub value: String,
    pub category: Option<String>,
    pub description: Option<String>,
    pub keywords: Vec<String>,
}

/// All entries of one environment, written to one file.
#[derive(Debug)]
pub struct Group {
    pub environment: String,
    pub file_name: String,
    pub shortcuts: Vec<Entry>,
    pub commands: Vec<Entry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Shortcut,
    Command,
}

/// Result of a migration run: normal output, warnings and errors. The migration
/// failed if there are errors.
#[derive(Debug, Default)]
pub struct Outcome {
    pub lines: Vec<String>,
    pub warnings: Vec<String>,
    pub errors: Vec<String>,
}

/// Migrates `source` (with `Commands/` and `Shortcuts/`) into `target`, which must
/// not exist or be empty. Nothing is written if reading or converting fails.
pub fn migrate(source: &Path, target: &Path) -> Outcome {
    let mut outcome = Outcome::default();

    if let Err(message) = check_target(target) {
        outcome.errors.push(message);
        return outcome;
    }

    let mut groups: BTreeMap<String, Group> = BTreeMap::new();
    let mut found_folder = false;
    for (folder, folder_kind) in [("Commands", Kind::Command), ("Shortcuts", Kind::Shortcut)] {
        let dir = source.join(folder);
        if !dir.is_dir() {
            outcome
                .warnings
                .push(format!("folder {} not found", dir.display()));
            continue;
        }
        found_folder = true;
        let files = match yaml_files(&dir) {
            Ok(files) => files,
            Err(message) => {
                outcome.errors.push(message);
                continue;
            }
        };
        for path in files {
            let is_sample = path
                .file_name()
                .is_some_and(|name| SAMPLE_FILES.iter().any(|sample| name == *sample));
            if is_sample {
                outcome
                    .lines
                    .push(format!("Skipped sample file {}", path.display()));
                continue;
            }
            match read_entry(&path, folder_kind, &mut outcome.warnings) {
                Ok((environment, kind, entry)) => {
                    let group = groups.entry(environment.clone()).or_insert_with(|| Group {
                        file_name: file_name_for_environment(&environment),
                        environment,
                        shortcuts: Vec::new(),
                        commands: Vec::new(),
                    });
                    match kind {
                        Kind::Shortcut => group.shortcuts.push(entry),
                        Kind::Command => group.commands.push(entry),
                    }
                }
                Err(message) => outcome.errors.push(message),
            }
        }
    }
    if !found_folder {
        outcome.errors.push(format!(
            "{} contains neither Commands nor Shortcuts",
            source.display()
        ));
    }

    let mut groups: Vec<Group> = groups.into_values().collect();
    groups.sort_by(|a, b| a.file_name.cmp(&b.file_name));
    for pair in groups.windows(2) {
        if pair[0].file_name == pair[1].file_name {
            outcome.errors.push(format!(
                "environments \"{}\" and \"{}\" both map to file name {}",
                pair[0].environment, pair[1].environment, pair[0].file_name
            ));
        }
    }
    if !outcome.errors.is_empty() {
        return outcome;
    }

    for group in &mut groups {
        sort_entries(&mut group.shortcuts);
        sort_entries(&mut group.commands);
    }
    if let Err(message) = write_groups(&groups, target, &mut outcome.lines) {
        outcome.errors.push(message);
        return outcome;
    }
    self_check(&groups, target, &mut outcome);
    outcome
}

/// The target directory must not exist or be empty.
fn check_target(target: &Path) -> Result<(), String> {
    if !target.exists() {
        return Ok(());
    }
    if !target.is_dir() {
        return Err(format!(
            "{} exists and is not a directory",
            target.display()
        ));
    }
    let mut entries =
        fs::read_dir(target).map_err(|err| format!("cannot read {}: {err}", target.display()))?;
    if entries.next().is_some() {
        return Err(format!(
            "target directory {} is not empty; refusing to overwrite",
            target.display()
        ));
    }
    Ok(())
}

/// `*.yaml` and `*.yml` files directly in `dir`, sorted by name.
fn yaml_files(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let entries =
        fs::read_dir(dir).map_err(|err| format!("cannot read {}: {err}", dir.display()))?;
    let mut files = Vec::new();
    for entry in entries {
        let path = entry
            .map_err(|err| format!("cannot read {}: {err}", dir.display()))?
            .path();
        let is_yaml = path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("yaml") || ext.eq_ignore_ascii_case("yml"));
        if is_yaml && path.is_file() {
            files.push(path);
        }
    }
    files.sort();
    Ok(files)
}

/// Reads and converts one old entry; returns its environment, kind and entry.
fn read_entry(
    path: &Path,
    folder_kind: Kind,
    warnings: &mut Vec<String>,
) -> Result<(String, Kind, Entry), String> {
    let file = path.display();
    let content = fs::read_to_string(path).map_err(|err| format!("{file}: cannot read: {err}"))?;
    let old: OldEntry =
        serde_saphyr::from_str(&content).map_err(|err| format!("{file}: invalid YAML: {err}"))?;

    let kind = match trimmed(old.kind).as_deref() {
        Some("Command") => Kind::Command,
        Some("Shortcut") => Kind::Shortcut,
        Some(other) => return Err(format!("{file}: unknown type \"{other}\"")),
        None => return Err(format!("{file}: missing type")),
    };
    if kind != folder_kind {
        warnings.push(format!(
            "{file}: type {kind:?} does not match its folder; using {kind:?}"
        ));
    }
    let required = |value: Option<String>, field: &str| {
        trimmed(value).ok_or_else(|| format!("{file}: missing or empty {field}"))
    };
    let environment = required(old.environment, "environment")?;
    let name = required(old.name, "name")?;
    let mut value = required(old.command, "command")?;

    if kind == Kind::Shortcut {
        match normalise_keys(&value) {
            Ok(keys) => value = keys,
            Err(err) => warnings.push(format!(
                "{file}: keys \"{value}\" cannot be normalised ({err}); kept unchanged"
            )),
        }
    }

    let keywords = old
        .tags
        .unwrap_or_default()
        .into_iter()
        .filter_map(|tag| trimmed(Some(tag)))
        .collect();
    let entry = Entry {
        name,
        value,
        category: trimmed(old.category),
        description: trimmed(old.description),
        keywords,
    };
    Ok((environment, kind, entry))
}

/// Trims a value with normalised line endings; `None` if nothing is left.
fn trimmed(value: Option<String>) -> Option<String> {
    let value = value?.replace("\r\n", "\n");
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_string())
}

/// Sorts by category, then name (case-insensitive, stable); entries without
/// category come first.
fn sort_entries(entries: &mut [Entry]) {
    entries.sort_by_cached_key(|entry| {
        (
            entry.category.as_deref().map(sort_key),
            sort_key(&entry.name),
        )
    });
}

/// Case-insensitive sort key that sorts German umlauts with their base letters.
fn sort_key(value: &str) -> String {
    value
        .to_lowercase()
        .replace('ä', "a")
        .replace('ö', "o")
        .replace('ü', "u")
        .replace('ß', "ss")
}

fn write_groups(groups: &[Group], target: &Path, lines: &mut Vec<String>) -> Result<(), String> {
    fs::create_dir_all(target)
        .map_err(|err| format!("cannot create {}: {err}", target.display()))?;
    for group in groups {
        let detect = DETECT
            .iter()
            .find(|(name, _)| *name == group.environment)
            .map(|(_, spec)| spec);
        let path = target.join(&group.file_name);
        fs::write(&path, render(group, detect))
            .map_err(|err| format!("cannot write {}: {err}", path.display()))?;
        lines.push(format!(
            "{} -> {}: {} shortcuts, {} commands",
            group.environment,
            group.file_name,
            group.shortcuts.len(),
            group.commands.len()
        ));
    }
    Ok(())
}

/// Loads the written files with the library loader and compares the counts.
fn self_check(groups: &[Group], target: &Path, outcome: &mut Outcome) {
    let result = match load_dir(target) {
        Ok(result) => result,
        Err(err) => {
            outcome.errors.push(format!("self-check: {err}"));
            return;
        }
    };
    for error in &result.errors {
        outcome.errors.push(format!("self-check: {error}"));
    }
    let count = |shortcuts: usize, commands: usize| shortcuts + commands;
    let migrated: usize = groups
        .iter()
        .map(|g| count(g.shortcuts.len(), g.commands.len()))
        .sum();
    let loaded: usize = result
        .environments
        .iter()
        .map(|env| count(env.shortcuts.len(), env.commands.len()))
        .sum();
    if loaded != migrated || result.environments.len() != groups.len() {
        outcome.errors.push(format!(
            "self-check: migrated {migrated} entries in {} files, but loaded {loaded} entries in {} files",
            groups.len(),
            result.environments.len()
        ));
    }
    if outcome.errors.is_empty() {
        let shortcuts: usize = groups.iter().map(|g| g.shortcuts.len()).sum();
        outcome.lines.push(format!(
            "Migrated {migrated} entries ({shortcuts} shortcuts, {} commands) into {} files; self-check passed.",
            migrated - shortcuts,
            groups.len()
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cheatbox::core::LoadResult;
    use tempfile::TempDir;

    fn source(files: &[(&str, &str)]) -> TempDir {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("Commands")).unwrap();
        fs::create_dir(dir.path().join("Shortcuts")).unwrap();
        for (path, content) in files {
            fs::write(dir.path().join(path), content).unwrap();
        }
        dir
    }

    fn shortcut(environment: &str, name: &str, keys: &str, category: &str) -> String {
        format!(
            "category: {category}\ncommand: \"{keys}\"\ndescription: \"\"\nenvironment: {environment}\nid: 1\nname: {name}\ntype: Shortcut\n"
        )
    }

    fn run(source: &TempDir) -> (Outcome, PathBuf, TempDir) {
        let out = tempfile::tempdir().unwrap();
        let target = out.path().join("data");
        let outcome = migrate(source.path(), &target);
        (outcome, target, out)
    }

    fn assert_ok(outcome: &Outcome) {
        assert!(outcome.errors.is_empty(), "errors: {:?}", outcome.errors);
    }

    fn load(target: &Path) -> LoadResult {
        let result = load_dir(target).unwrap();
        assert!(result.errors.is_empty(), "errors: {:?}", result.errors);
        result
    }

    #[test]
    fn groups_by_environment_with_file_names() {
        let a = shortcut("Visual Studio Code", "A", "Ctrl + A", "x");
        let b = shortcut("Git", "B", "B", "x");
        let c = "command: git status\nenvironment: Git\nname: Status\ntype: Command\n";
        let src = source(&[
            ("Shortcuts/a.yaml", &a),
            ("Shortcuts/b.yaml", &b),
            ("Commands/c.yaml", c),
        ]);
        let (outcome, target, _out) = run(&src);
        assert_ok(&outcome);
        assert!(target.join("visual-studio-code.toml").is_file());
        assert!(target.join("git.toml").is_file());
        assert!(
            outcome
                .lines
                .contains(&"Git -> git.toml: 1 shortcuts, 1 commands".to_string())
        );

        let result = load(&target);
        let names: Vec<&str> = result
            .environments
            .iter()
            .map(|e| e.name.as_str())
            .collect();
        assert_eq!(names, ["Git", "Visual Studio Code"]);
        assert_eq!(result.environments[1].detect.windows, ["Code.exe"]);
        assert!(result.environments[0].detect.windows.is_empty());
    }

    #[test]
    fn orders_by_category_then_name() {
        let files = [
            ("Shortcuts/1.yaml", shortcut("E", "b", "B", "Zeta")),
            ("Shortcuts/2.yaml", shortcut("E", "A", "A", "zeta")),
            ("Shortcuts/3.yaml", shortcut("E", "c", "C", "alpha")),
            ("Shortcuts/4.yaml", shortcut("E", "d", "D", "\"\"")),
            ("Shortcuts/5.yaml", shortcut("E", "a", "E", "Zeta")),
        ];
        let refs: Vec<(&str, &str)> = files.iter().map(|(p, c)| (*p, c.as_str())).collect();
        let src = source(&refs);
        let (outcome, target, _out) = run(&src);
        assert_ok(&outcome);
        let result = load(&target);
        let order: Vec<(&str, Option<&str>)> = result.environments[0]
            .shortcuts
            .iter()
            .map(|s| (s.name.as_str(), s.category.as_deref()))
            .collect();
        assert_eq!(
            order,
            [
                ("d", None),
                ("c", Some("alpha")),
                ("A", Some("zeta")),
                ("a", Some("Zeta")),
                ("b", Some("Zeta")),
            ]
        );
    }

    #[test]
    fn sorts_umlauts_with_base_letters() {
        let mut entries: Vec<Entry> = ["Zeta", "Änderungen", "Branching"]
            .into_iter()
            .map(|category| Entry {
                name: "n".to_string(),
                value: "v".to_string(),
                category: Some(category.to_string()),
                description: None,
                keywords: Vec::new(),
            })
            .collect();
        sort_entries(&mut entries);
        let order: Vec<_> = entries
            .iter()
            .filter_map(|e| e.category.as_deref())
            .collect();
        assert_eq!(order, ["Änderungen", "Branching", "Zeta"]);
    }

    #[test]
    fn normalises_keys_and_keeps_invalid_ones() {
        let src = source(&[
            ("Shortcuts/a.yaml", &shortcut("E", "A", "Shift+Alt+F", "x")),
            ("Shortcuts/b.yaml", &shortcut("E", "B", "Ctrl +", "x")),
        ]);
        let (outcome, target, _out) = run(&src);
        assert!(
            outcome
                .warnings
                .iter()
                .any(|w| w.contains("\"Ctrl +\"") && w.contains("kept unchanged"))
        );
        // The invalid keys make the self-check fail.
        assert!(outcome.errors.iter().any(|e| e.starts_with("self-check")));
        let text = fs::read_to_string(target.join("e.toml")).unwrap();
        assert!(text.contains("keys = \"Alt + Shift + F\""), "{text}");
        assert!(text.contains("keys = \"Ctrl +\""), "{text}");
    }

    #[test]
    fn converts_fields_and_tags() {
        let yaml = "\
category: \"  Docker \"
command: \"docker ps\"
description: |-
  First line
  second line
environment: Shell
id: \"abc\"
modified: 2025-05-27T11:30:56.4842596+02:00
name: List containers
tags: [docker, \" containers \", \"\"]
type: Command
";
        let src = source(&[("Commands/a.yaml", yaml)]);
        let (outcome, target, _out) = run(&src);
        assert_ok(&outcome);
        let result = load(&target);
        let command = &result.environments[0].commands[0];
        assert_eq!(command.name, "List containers");
        assert_eq!(command.command, "docker ps");
        assert_eq!(command.category.as_deref(), Some("Docker"));
        assert_eq!(
            command.description.as_deref(),
            Some("First line\nsecond line")
        );
        assert_eq!(command.keywords, ["docker", "containers"]);
    }

    #[test]
    fn omits_empty_description_and_category() {
        let yaml = "category: \"\"\ncommand: ls\ndescription: \"\"\nenvironment: zsh\nname: List\ntype: Command\n";
        let src = source(&[("Commands/a.yaml", yaml)]);
        let (outcome, target, _out) = run(&src);
        assert_ok(&outcome);
        let text = fs::read_to_string(target.join("zsh.toml")).unwrap();
        assert_eq!(
            text,
            "name = \"zsh\"\n\n[[commands]]\nname = \"List\"\ncommand = \"ls\"\n"
        );
    }

    #[test]
    fn skips_sample_files() {
        let sample = "command: \"docker ps -a\"\nenvironment: terminal\nname: x\ntype: Command\n";
        let src = source(&[
            ("Commands/docker-ps.yaml", sample),
            ("Commands/npm-install.yaml", sample),
            (
                "Shortcuts/vscode-format.yaml",
                &shortcut("vscode", "F", "A", "x"),
            ),
            ("Shortcuts/a.yaml", &shortcut("E", "A", "A", "x")),
        ]);
        let (outcome, target, _out) = run(&src);
        assert_ok(&outcome);
        let skipped = outcome
            .lines
            .iter()
            .filter(|line| line.starts_with("Skipped sample file"))
            .count();
        assert_eq!(skipped, 3);
        let files: Vec<_> = fs::read_dir(&target).unwrap().collect();
        assert_eq!(files.len(), 1);
    }

    #[test]
    fn quotes_commands_readably() {
        let yaml = r#"command: git log -S"term" -- C:\path
environment: Git
name: Search
type: Command
"#;
        let mixed = r#"command: fd -x pwsh -Command "(Get-Item '{}')"
environment: Git
name: Mixed
type: Command
"#;
        let src = source(&[("Commands/a.yaml", yaml), ("Commands/b.yaml", mixed)]);
        let (outcome, target, _out) = run(&src);
        assert_ok(&outcome);
        let text = fs::read_to_string(target.join("git.toml")).unwrap();
        assert!(
            text.contains(r#"command = 'git log -S"term" -- C:\path'"#),
            "{text}"
        );
        assert!(
            text.contains(r#"command = "fd -x pwsh -Command \"(Get-Item '{}')\"""#),
            "{text}"
        );
        let result = load(&target);
        assert_eq!(
            result.environments[0].commands[1].command,
            r#"git log -S"term" -- C:\path"#
        );
    }

    #[test]
    fn type_wins_over_folder() {
        let src = source(&[("Commands/a.yaml", &shortcut("E", "A", "A", "x"))]);
        let (outcome, target, _out) = run(&src);
        assert_ok(&outcome);
        assert!(
            outcome
                .warnings
                .iter()
                .any(|w| w.contains("does not match"))
        );
        assert_eq!(load(&target).environments[0].shortcuts.len(), 1);
    }

    #[test]
    fn refuses_non_empty_target() {
        let src = source(&[("Shortcuts/a.yaml", &shortcut("E", "A", "A", "x"))]);
        let out = tempfile::tempdir().unwrap();
        fs::write(out.path().join("keep.toml"), "name = \"Keep\"\n").unwrap();
        let outcome = migrate(src.path(), out.path());
        assert!(
            outcome.errors[0].contains("not empty"),
            "{:?}",
            outcome.errors
        );
        assert!(!out.path().join("e.toml").exists());
        assert_eq!(
            fs::read_to_string(out.path().join("keep.toml")).unwrap(),
            "name = \"Keep\"\n"
        );
    }

    #[test]
    fn accepts_existing_empty_target() {
        let src = source(&[("Shortcuts/a.yaml", &shortcut("E", "A", "A", "x"))]);
        let out = tempfile::tempdir().unwrap();
        let outcome = migrate(src.path(), out.path());
        assert_ok(&outcome);
        assert!(out.path().join("e.toml").is_file());
    }

    #[test]
    fn colliding_file_names_are_an_error() {
        let src = source(&[
            ("Shortcuts/a.yaml", &shortcut("A/B", "A", "A", "x")),
            ("Shortcuts/b.yaml", &shortcut("AB", "B", "B", "x")),
        ]);
        let (outcome, target, _out) = run(&src);
        assert!(
            outcome.errors[0].contains("ab.toml"),
            "{:?}",
            outcome.errors
        );
        assert!(!target.exists());
    }

    #[test]
    fn missing_fields_and_invalid_yaml_are_errors() {
        let src = source(&[
            (
                "Commands/a.yaml",
                "command: ls\nenvironment: zsh\ntype: Command\n",
            ),
            ("Commands/b.yaml", "name: [unclosed\n"),
            (
                "Commands/c.yaml",
                "command: ls\nenvironment: zsh\nname: x\ntype: Other\n",
            ),
        ]);
        let (outcome, target, _out) = run(&src);
        assert_eq!(outcome.errors.len(), 3, "{:?}", outcome.errors);
        assert!(!target.exists());
    }

    #[test]
    fn round_trip_through_loader() {
        let src = source(&[
            (
                "Shortcuts/a.yaml",
                &shortcut("Firefox", "Open add-ons", "ctrl+shift+a", "Misc"),
            ),
            (
                "Shortcuts/b.yaml",
                &shortcut("Firefox", "Next", ",, A", "Misc"),
            ),
            (
                "Commands/c.yaml",
                "command: 'explorer.exe \"%APPDATA%\\Mozilla\"'\nenvironment: Firefox\nname: Profile\ntype: Command\ntags:\n  - settings\n",
            ),
        ]);
        let (outcome, target, _out) = run(&src);
        assert_ok(&outcome);
        assert!(outcome.lines.last().unwrap().contains("self-check passed"));
        let result = load(&target);
        let env = &result.environments[0];
        assert_eq!(env.name, "Firefox");
        assert_eq!(env.detect.kde, ["firefox"]);
        assert_eq!(env.shortcuts[0].keys, ",, A");
        assert_eq!(env.shortcuts[1].keys, "Ctrl + Shift + A");
        assert_eq!(
            env.commands[0].command,
            "explorer.exe \"%APPDATA%\\Mozilla\""
        );
        assert_eq!(env.commands[0].keywords, ["settings"]);
        let text = fs::read_to_string(target.join("firefox.toml")).unwrap();
        assert!(text.ends_with("\"]\n") && !text.ends_with("\n\n"), "{text}");
        assert!(!text.contains('\r'));
    }
}
