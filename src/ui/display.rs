//! Display logic without GUI dependencies: grouping, key caps, placeholders, errors.

use std::ops::Range;
use std::path::Path;

use cheatbox::core::{Environment, KeySpec, LoadError, Os};

/// Reference to an entry of an environment, by position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryRef {
    Shortcut { environment: usize, index: usize },
    Command { environment: usize, index: usize },
}

/// Entries of one environment and category, as a range of [`EntryList::entries`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub environment: usize,
    pub category: Option<String>,
    pub entries: Range<usize>,
}

/// The entries shown in the popup, flat for the selection and grouped for display.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EntryList {
    pub entries: Vec<EntryRef>,
    pub groups: Vec<Group>,
}

/// Groups the entries applying to `os` by environment and category. Environments
/// keep their order; categories appear in the order of their first entry
/// (shortcuts before commands) and entries keep their file order.
pub fn group_entries(environments: &[Environment], os: Os) -> EntryList {
    let mut list = EntryList::default();
    for (env_index, environment) in environments.iter().enumerate() {
        let mut groups: Vec<(Option<&str>, Vec<EntryRef>)> = Vec::new();
        for (index, shortcut) in environment.shortcuts.iter().enumerate() {
            if shortcut.applies_to(environment, os) {
                let entry = EntryRef::Shortcut {
                    environment: env_index,
                    index,
                };
                add_to_group(&mut groups, shortcut.category.as_deref(), entry);
            }
        }
        for (index, command) in environment.commands.iter().enumerate() {
            if command.applies_to(environment, os) {
                let entry = EntryRef::Command {
                    environment: env_index,
                    index,
                };
                add_to_group(&mut groups, command.category.as_deref(), entry);
            }
        }
        for (category, entries) in groups {
            let start = list.entries.len();
            list.entries.extend(entries);
            list.groups.push(Group {
                environment: env_index,
                category: category.map(str::to_string),
                entries: start..list.entries.len(),
            });
        }
    }
    list
}

/// Adds an entry to the group of its category (a blank category counts as none).
fn add_to_group<'a>(
    groups: &mut Vec<(Option<&'a str>, Vec<EntryRef>)>,
    category: Option<&'a str>,
    entry: EntryRef,
) {
    let category = category.map(str::trim).filter(|c| !c.is_empty());
    match groups.iter_mut().find(|(c, _)| *c == category) {
        Some((_, entries)) => entries.push(entry),
        None => groups.push((category, vec![entry])),
    }
}

/// Part of the keys display: a key cap or a separator shown as plain text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyToken {
    Cap(String),
    Separator(&'static str),
}

/// Splits keys into key caps and separators (` + `, `, `, ` / `) for display on `os`.
pub fn key_tokens(spec: &KeySpec, os: Os) -> Vec<KeyToken> {
    let mut tokens = Vec::new();
    for (alt_index, sequence) in spec.alternatives.iter().enumerate() {
        if alt_index > 0 {
            tokens.push(KeyToken::Separator(" / "));
        }
        for (seq_index, combination) in sequence.iter().enumerate() {
            if seq_index > 0 {
                tokens.push(KeyToken::Separator(", "));
            }
            for modifier in &combination.modifiers {
                tokens.push(KeyToken::Cap(modifier.label(os).to_string()));
                tokens.push(KeyToken::Separator(" + "));
            }
            tokens.push(KeyToken::Cap(combination.key_label(os).to_string()));
        }
    }
    tokens
}

/// Part of a command: plain text or a placeholder such as `<branch>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Segment<'a> {
    Text(&'a str),
    /// Includes the angle brackets.
    Placeholder(&'a str),
}

/// Splits a command into text and placeholders. A placeholder is `<` and `>` around
/// a non-empty name without angle brackets, line breaks and surrounding white space,
/// so redirections such as `cat <in >out` stay plain text.
pub fn split_placeholders(command: &str) -> Vec<Segment<'_>> {
    let mut segments = Vec::new();
    let mut text_start = 0;
    let mut search_from = 0;
    while let Some(offset) = command[search_from..].find('<') {
        let open = search_from + offset;
        let rest = &command[open + 1..];
        let close = rest
            .find(['<', '>', '\n'])
            .filter(|&end| rest.as_bytes()[end] == b'>');
        match close {
            Some(end) if is_placeholder_name(&rest[..end]) => {
                if text_start < open {
                    segments.push(Segment::Text(&command[text_start..open]));
                }
                let after = open + 1 + end + 1;
                segments.push(Segment::Placeholder(&command[open..after]));
                text_start = after;
                search_from = after;
            }
            _ => search_from = open + 1,
        }
    }
    if text_start < command.len() {
        segments.push(Segment::Text(&command[text_start..]));
    }
    segments
}

fn is_placeholder_name(name: &str) -> bool {
    !name.is_empty() && name.trim() == name
}

/// One line of the error area: `file:line: message`, with paths inside the data
/// directory shortened to the file name.
pub fn error_line(error: &LoadError, data_dir: &Path) -> String {
    let path = error.path.strip_prefix(data_dir).unwrap_or(&error.path);
    let path = if path.as_os_str().is_empty() {
        &error.path
    } else {
        path
    };
    match error.line {
        Some(line) => format!("{}:{}: {}", path.display(), line, error.message),
        None => format!("{}: {}", path.display(), error.message),
    }
}

/// Moves a selection by `delta` rows within `len` rows, clamped at both ends.
pub fn move_selection(current: usize, delta: isize, len: usize) -> usize {
    if len == 0 {
        return 0;
    }
    current.saturating_add_signed(delta).min(len - 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use cheatbox::core::{Command, Shortcut};
    use std::path::PathBuf;

    fn shortcut(name: &str, category: Option<&str>, os: Option<Os>) -> Shortcut {
        Shortcut {
            name: name.to_string(),
            keys: "A".to_string(),
            category: category.map(str::to_string),
            os,
            ..Shortcut::default()
        }
    }

    fn command(name: &str, category: Option<&str>) -> Command {
        Command {
            name: name.to_string(),
            command: "ls".to_string(),
            category: category.map(str::to_string),
            ..Command::default()
        }
    }

    fn groups(list: &EntryList) -> Vec<(usize, Option<&str>, usize)> {
        list.groups
            .iter()
            .map(|g| (g.environment, g.category.as_deref(), g.entries.len()))
            .collect()
    }

    #[test]
    fn groups_by_environment_and_category_in_data_order() {
        let environments = vec![
            Environment {
                name: "A".to_string(),
                shortcuts: vec![
                    shortcut("1", Some("Edit"), None),
                    shortcut("2", None, None),
                    shortcut("3", Some("Edit"), None),
                ],
                commands: vec![command("4", Some("Shell")), command("5", None)],
                ..Environment::default()
            },
            Environment {
                name: "B".to_string(),
                commands: vec![command("6", Some("Edit"))],
                ..Environment::default()
            },
        ];
        let list = group_entries(&environments, Os::Linux);
        assert_eq!(
            groups(&list),
            [
                (0, Some("Edit"), 2),
                (0, None, 2),
                (0, Some("Shell"), 1),
                (1, Some("Edit"), 1)
            ]
        );
        assert_eq!(
            list.entries,
            [
                EntryRef::Shortcut {
                    environment: 0,
                    index: 0
                },
                EntryRef::Shortcut {
                    environment: 0,
                    index: 2
                },
                EntryRef::Shortcut {
                    environment: 0,
                    index: 1
                },
                EntryRef::Command {
                    environment: 0,
                    index: 1
                },
                EntryRef::Command {
                    environment: 0,
                    index: 0
                },
                EntryRef::Command {
                    environment: 1,
                    index: 0
                },
            ]
        );
    }

    #[test]
    fn filters_by_effective_os() {
        let environments = vec![
            Environment {
                name: "A".to_string(),
                shortcuts: vec![
                    shortcut("win", None, Some(Os::Windows)),
                    shortcut("all", None, None),
                    shortcut("linux", None, Some(Os::Linux)),
                ],
                ..Environment::default()
            },
            Environment {
                name: "Windows only".to_string(),
                os: Some(Os::Windows),
                shortcuts: vec![shortcut("x", None, None)],
                ..Environment::default()
            },
        ];
        let list = group_entries(&environments, Os::Linux);
        assert_eq!(
            list.entries,
            [
                EntryRef::Shortcut {
                    environment: 0,
                    index: 1
                },
                EntryRef::Shortcut {
                    environment: 0,
                    index: 2
                },
            ]
        );
        assert_eq!(groups(&list), [(0, None, 2)]);
        assert_eq!(group_entries(&environments, Os::Windows).entries.len(), 3);
    }

    #[test]
    fn blank_category_counts_as_none() {
        let environments = vec![Environment {
            name: "A".to_string(),
            shortcuts: vec![shortcut("1", Some(" "), None), shortcut("2", None, None)],
            ..Environment::default()
        }];
        assert_eq!(
            groups(&group_entries(&environments, Os::Linux)),
            [(0, None, 2)]
        );
    }

    fn caps(input: &str, os: Os) -> Vec<KeyToken> {
        key_tokens(&KeySpec::parse(input).unwrap(), os)
    }

    #[test]
    fn key_tokens_split_caps_and_separators() {
        use KeyToken::{Cap, Separator};
        let cap = |s: &str| Cap(s.to_string());
        assert_eq!(
            caps("Ctrl + K, Ctrl + C / F1", Os::Windows),
            [
                cap("Ctrl"),
                Separator(" + "),
                cap("K"),
                Separator(", "),
                cap("Ctrl"),
                Separator(" + "),
                cap("C"),
                Separator(" / "),
                cap("F1"),
            ]
        );
        assert_eq!(
            caps("Ü, +", Os::Linux),
            [cap("Ü"), Separator(", "), cap("+")]
        );
    }

    #[test]
    fn key_tokens_show_super_per_os() {
        use KeyToken::{Cap, Separator};
        let cap = |s: &str| Cap(s.to_string());
        assert_eq!(
            caps("Super + E", Os::Windows),
            [cap("Win"), Separator(" + "), cap("E")]
        );
        assert_eq!(
            caps("Super + E", Os::Linux),
            [cap("Meta"), Separator(" + "), cap("E")]
        );
        assert_eq!(caps("Super", Os::Linux), [cap("Meta")]);
    }

    #[test]
    fn splits_placeholders() {
        use Segment::{Placeholder, Text};
        assert_eq!(
            split_placeholders("git switch <branch>"),
            [Text("git switch "), Placeholder("<branch>")]
        );
        assert_eq!(
            split_placeholders("<a> and <b c>!"),
            [
                Placeholder("<a>"),
                Text(" and "),
                Placeholder("<b c>"),
                Text("!")
            ]
        );
        assert_eq!(split_placeholders("ls"), [Text("ls")]);
        assert_eq!(split_placeholders(""), []);
    }

    #[test]
    fn redirections_are_not_placeholders() {
        use Segment::{Placeholder, Text};
        assert_eq!(split_placeholders("cat <in >out"), [Text("cat <in >out")]);
        assert_eq!(split_placeholders("a <> b"), [Text("a <> b")]);
        assert_eq!(split_placeholders("a < b > c"), [Text("a < b > c")]);
        assert_eq!(
            split_placeholders("x <<y> z"),
            [Text("x <"), Placeholder("<y>"), Text(" z")]
        );
        assert_eq!(split_placeholders("a <b\nc>"), [Text("a <b\nc>")]);
    }

    #[test]
    fn placeholders_keep_multibyte_text() {
        use Segment::{Placeholder, Text};
        assert_eq!(
            split_placeholders("öffne <Datei ä> ü"),
            [Text("öffne "), Placeholder("<Datei ä>"), Text(" ü")]
        );
    }

    #[test]
    fn error_line_shortens_data_files() {
        let data_dir = PathBuf::from("/home/user/Cheatbox-Data");
        let error = LoadError {
            path: data_dir.join("firefox.toml"),
            line: Some(3),
            message: "bad".to_string(),
        };
        assert_eq!(error_line(&error, &data_dir), "firefox.toml:3: bad");

        let error = LoadError {
            path: PathBuf::from("/etc/config.toml"),
            line: None,
            message: "bad".to_string(),
        };
        assert_eq!(
            error_line(&error, &data_dir),
            format!("{}: bad", error.path.display())
        );

        let error = LoadError {
            path: data_dir.clone(),
            line: None,
            message: "missing".to_string(),
        };
        assert_eq!(
            error_line(&error, &data_dir),
            format!("{}: missing", data_dir.display())
        );
    }

    #[test]
    fn selection_is_clamped() {
        assert_eq!(move_selection(0, -1, 5), 0);
        assert_eq!(move_selection(0, 1, 5), 1);
        assert_eq!(move_selection(3, 10, 5), 4);
        assert_eq!(move_selection(4, -10, 5), 0);
        assert_eq!(move_selection(2, 1, 0), 0);
    }
}
