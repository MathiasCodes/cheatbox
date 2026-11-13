//! TOML output of one environment, built with `toml_edit`.

use toml_edit::{Array, ArrayOfTables, DocumentMut, Item, Table, Value};

use crate::migrate::{Entry, Group};

/// Applications that select an environment as context.
pub struct DetectSpec {
    pub windows: &'static [&'static str],
    pub kde: &'static [&'static str],
}

/// Renders an environment as a data file. Field order follows the specification;
/// every table is preceded by a blank line and the text ends with one newline.
pub fn render(group: &Group, detect: Option<&DetectSpec>) -> String {
    let mut doc = DocumentMut::new();
    doc.insert("name", Item::Value(string_value(&group.environment)));

    let mut position = 0;
    let mut next_table = || {
        let mut table = Table::new();
        table.decor_mut().set_prefix("\n");
        table.set_position(Some(position));
        position += 1;
        table
    };

    if let Some(detect) = detect {
        let mut table = next_table();
        if !detect.windows.is_empty() {
            table.insert("windows", Item::Value(string_array(detect.windows)));
        }
        if !detect.kde.is_empty() {
            table.insert("kde", Item::Value(string_array(detect.kde)));
        }
        doc.insert("detect", Item::Table(table));
    }

    for (key, value_key, entries) in [
        ("shortcuts", "keys", &group.shortcuts),
        ("commands", "command", &group.commands),
    ] {
        if entries.is_empty() {
            continue;
        }
        let mut list = ArrayOfTables::new();
        for entry in entries {
            let mut table = next_table();
            fill_entry(&mut table, value_key, entry);
            list.push(table);
        }
        doc.insert(key, Item::ArrayOfTables(list));
    }
    doc.to_string()
}

fn fill_entry(table: &mut Table, value_key: &str, entry: &Entry) {
    table.insert("name", Item::Value(string_value(&entry.name)));
    table.insert(value_key, Item::Value(string_value(&entry.value)));
    if let Some(category) = &entry.category {
        table.insert("category", Item::Value(string_value(category)));
    }
    if let Some(description) = &entry.description {
        table.insert("description", Item::Value(string_value(description)));
    }
    if !entry.keywords.is_empty() {
        table.insert("keywords", Item::Value(string_array(&entry.keywords)));
    }
}

fn string_array<S: AsRef<str>>(values: &[S]) -> Value {
    let mut array = Array::new();
    for value in values {
        array.push_formatted(string_value(value.as_ref()));
    }
    Value::Array(array)
}

/// A string value with the representation chosen by [`string_repr`].
fn string_value(s: &str) -> Value {
    let mut value = string_repr(s)
        .parse::<Value>()
        .unwrap_or_else(|_| Value::from(s));
    value.decor_mut().clear();
    value
}

/// TOML representation of a string: a basic string, a literal string if the value
/// contains `\` or `"` but no `'` (so commands stay readable), or a multi-line basic
/// string if the value contains a newline.
pub fn string_repr(s: &str) -> String {
    if s.contains('\n') {
        return format!("\"\"\"\n{}\"\"\"", escape(s, true));
    }
    let needs_escapes = s.contains('\\') || s.contains('"');
    let literal_possible = !s.contains('\'') && !s.chars().any(|c| c.is_control() && c != '\t');
    if needs_escapes && literal_possible {
        format!("'{s}'")
    } else {
        format!("\"{}\"", escape(s, false))
    }
}

fn escape(s: &str, multiline: bool) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' if multiline => out.push('\n'),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push('\t'),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(name: &str, value: &str) -> Entry {
        Entry {
            name: name.to_string(),
            value: value.to_string(),
            category: None,
            description: None,
            keywords: Vec::new(),
        }
    }

    #[test]
    fn string_repr_prefers_basic_strings() {
        assert_eq!(string_repr("git status"), r#""git status""#);
        assert_eq!(string_repr("it's"), r#""it's""#);
    }

    #[test]
    fn string_repr_uses_literal_for_quotes_and_backslashes() {
        assert_eq!(
            string_repr(r#"git commit -m "Message""#),
            r#"'git commit -m "Message"'"#
        );
        assert_eq!(string_repr(r"cd C:\Temp"), r"'cd C:\Temp'");
    }

    #[test]
    fn string_repr_escapes_when_all_quotes_are_present() {
        assert_eq!(string_repr(r#"a "b" 'c' \d"#), r#""a \"b\" 'c' \\d""#);
    }

    #[test]
    fn string_repr_uses_multi_line_for_newlines() {
        assert_eq!(
            string_repr("one\ntwo \"x\""),
            "\"\"\"\none\ntwo \\\"x\\\"\"\"\""
        );
    }

    #[test]
    fn renders_spec_layout() {
        let mut first = entry("Open add-ons", "Ctrl + Shift + A");
        first.category = Some("Miscellaneous".to_string());
        first.description = Some("Opens the add-ons manager.".to_string());
        let mut command = entry("Show profile", r#"explorer.exe "%APPDATA%\Mozilla""#);
        command.keywords = vec!["settings".to_string(), "profile".to_string()];
        let group = Group {
            environment: "Firefox".to_string(),
            file_name: "firefox.toml".to_string(),
            shortcuts: vec![first, entry("Close tab", "Ctrl + W")],
            commands: vec![command],
        };
        let detect = DetectSpec {
            windows: &["firefox.exe"],
            kde: &["firefox"],
        };
        let expected = r#"name = "Firefox"

[detect]
windows = ["firefox.exe"]
kde = ["firefox"]

[[shortcuts]]
name = "Open add-ons"
keys = "Ctrl + Shift + A"
category = "Miscellaneous"
description = "Opens the add-ons manager."

[[shortcuts]]
name = "Close tab"
keys = "Ctrl + W"

[[commands]]
name = "Show profile"
command = 'explorer.exe "%APPDATA%\Mozilla"'
keywords = ["settings", "profile"]
"#;
        assert_eq!(render(&group, Some(&detect)), expected);
    }

    #[test]
    fn renders_without_detect_and_shortcuts() {
        let group = Group {
            environment: "Git".to_string(),
            file_name: "git.toml".to_string(),
            shortcuts: Vec::new(),
            commands: vec![entry("Status", "git status")],
        };
        let expected =
            "name = \"Git\"\n\n[[commands]]\nname = \"Status\"\ncommand = \"git status\"\n";
        assert_eq!(render(&group, None), expected);
    }

    #[test]
    fn renders_multi_line_description() {
        let mut shortcut = entry("A", "A");
        shortcut.description = Some("Line one\nLine two".to_string());
        let group = Group {
            environment: "X".to_string(),
            file_name: "x.toml".to_string(),
            shortcuts: vec![shortcut],
            commands: Vec::new(),
        };
        let text = render(&group, None);
        assert!(
            text.ends_with("description = \"\"\"\nLine one\nLine two\"\"\"\n"),
            "{text}"
        );
    }
}
