//! Display logic without GUI dependencies: grouping, search results, key caps,
//! placeholders, errors.

use std::ops::Range;
use std::path::Path;

use cheatbox::core::{
    Environment, Field, KeySpec, LoadError, Os, Query, Searcher, command_fields, rank,
    shortcut_fields,
};

/// Reference to an entry of an environment, by position.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryRef {
    Shortcut { environment: usize, index: usize },
    Command { environment: usize, index: usize },
}

impl EntryRef {
    /// Index of the entry's environment.
    pub fn environment(self) -> usize {
        match self {
            EntryRef::Shortcut { environment, .. } | EntryRef::Command { environment, .. } => {
                environment
            }
        }
    }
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

/// Groups the entries applying to `os` by environment and category, restricted to
/// the environments with the indices in `context`, unless it is empty.
/// Environments keep their order; categories appear in the order of their first
/// entry (shortcuts before commands) and entries keep their file order.
pub fn group_entries(environments: &[Environment], os: Os, context: &[usize]) -> EntryList {
    let mut list = EntryList::default();
    for (env_index, environment) in environments.iter().enumerate() {
        if !context.is_empty() && !context.contains(&env_index) {
            continue;
        }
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

/// Searchable fields of an entry.
fn entry_fields(environments: &[Environment], entry: EntryRef, os: Os) -> Vec<Field<'_>> {
    match entry {
        EntryRef::Shortcut { environment, index } => {
            let environment = &environments[environment];
            shortcut_fields(environment, &environment.shortcuts[index], os)
        }
        EntryRef::Command { environment, index } => {
            let environment = &environments[environment];
            command_fields(environment, &environment.commands[index])
        }
    }
}

/// The search results: the matches of the context first, then those of the
/// other environments.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchResult {
    pub entries: Vec<EntryRef>,
    /// Index into `entries` of the first match of another environment, if the
    /// context is not empty and there is such a match.
    pub others: Option<usize>,
}

/// The `entries` matching `query`, ranked by score; equal scores keep their order.
/// The matches of the environments in `context` come first, ranked among
/// themselves, then those of all other environments.
pub fn search_entries(
    environments: &[Environment],
    entries: &[EntryRef],
    context: &[usize],
    query: &Query,
    searcher: &mut Searcher,
    os: Os,
) -> SearchResult {
    let (in_context, others): (Vec<EntryRef>, Vec<EntryRef>) = entries
        .iter()
        .copied()
        .partition(|entry| context.contains(&entry.environment()));
    let mut score =
        |entry: &EntryRef| searcher.score(query, &entry_fields(environments, *entry, os));
    let mut result = rank(in_context, &mut score);
    let others = rank(others, &mut score);
    let start = result.len();
    result.extend(others);
    SearchResult {
        others: (!context.is_empty() && result.len() > start).then_some(start),
        entries: result,
    }
}

/// Prefix of a search word that selects an environment.
pub const ENVIRONMENT_PREFIX: char = '@';

/// The text after `@` of the last word of `search`, if that word selects an
/// environment and is still being typed (no white space after it).
pub fn environment_word(search: &str) -> Option<&str> {
    if search.ends_with(char::is_whitespace) {
        return None;
    }
    search
        .split_whitespace()
        .next_back()?
        .strip_prefix(ENVIRONMENT_PREFIX)
}

/// `search` without its last word, which chooses an environment.
pub fn without_environment_word(search: &str) -> String {
    let end = search
        .trim_end()
        .char_indices()
        .rfind(|&(_, c)| c.is_whitespace())
        .map_or(0, |(index, c)| index + c.len_utf8());
    search[..end].to_string()
}

/// Indices of the environments outside `context` whose names contain `text`,
/// ignoring case, in data order.
pub fn environment_suggestions(
    environments: &[Environment],
    context: &[usize],
    text: &str,
) -> Vec<usize> {
    let text = text.to_lowercase();
    environments
        .iter()
        .enumerate()
        .filter(|(index, environment)| {
            !context.contains(index) && environment.name.to_lowercase().contains(&text)
        })
        .map(|(index, _)| index)
        .collect()
}

/// How many chips of `widths` fit into `budget`, together with the chip for the
/// hidden ones, whose width for `hidden` chips is `more_width(hidden)`.
pub fn fitting_chips(widths: &[f32], more_width: impl Fn(usize) -> f32, budget: f32) -> usize {
    let mut shown: f32 = widths.iter().sum();
    for count in (0..=widths.len()).rev() {
        let hidden = widths.len() - count;
        let more = if hidden > 0 { more_width(hidden) } else { 0.0 };
        if shown + more <= budget {
            return count;
        }
        if count > 0 {
            shown -= widths[count - 1];
        }
    }
    0
}

/// Number of shortcuts and commands of an environment.
pub fn entries_of(environment: &Environment) -> usize {
    environment.shortcuts.len() + environment.commands.len()
}

/// Number of entries of an environment, as shown with its file, for example
/// "42 entries".
pub fn entry_count(environment: &Environment) -> String {
    match entries_of(environment) {
        1 => "1 entry".to_string(),
        count => format!("{count} entries"),
    }
}

/// Name of an entry.
pub fn entry_name(environments: &[Environment], entry: EntryRef) -> &str {
    match entry {
        EntryRef::Shortcut { environment, index } => {
            &environments[environment].shortcuts[index].name
        }
        EntryRef::Command { environment, index } => &environments[environment].commands[index].name,
    }
}

/// Environment and category of an entry, as shown in the search results.
pub fn entry_location(environments: &[Environment], entry: EntryRef) -> String {
    let (environment, category) = match entry {
        EntryRef::Shortcut { environment, index } => {
            let env = &environments[environment];
            (env, env.shortcuts[index].category.as_deref())
        }
        EntryRef::Command { environment, index } => {
            let env = &environments[environment];
            (env, env.commands[index].category.as_deref())
        }
    };
    match category.map(str::trim).filter(|c| !c.is_empty()) {
        Some(category) => format!("{} · {category}", environment.name),
        None => environment.name.clone(),
    }
}

/// Text copied to the clipboard for an entry: the command, or the keys of a
/// shortcut as displayed on `os` (unparsable keys verbatim).
pub fn copy_text(environments: &[Environment], entry: EntryRef, os: Os) -> String {
    match entry {
        EntryRef::Shortcut { environment, index } => {
            let keys = &environments[environment].shortcuts[index].keys;
            KeySpec::parse(keys).map_or_else(|_| keys.clone(), |spec| spec.display_for(os))
        }
        EntryRef::Command { environment, index } => {
            environments[environment].commands[index].command.clone()
        }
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

/// `path` for messages: inside the data directory shortened to the file name,
/// else in full.
pub fn short_path(path: &Path, data_dir: &Path) -> String {
    match path.strip_prefix(data_dir) {
        Ok(short) if !short.as_os_str().is_empty() => short.display().to_string(),
        _ => path.display().to_string(),
    }
}

/// The technical cause of a load error: the line, if known, and the message.
pub fn load_cause(error: &LoadError) -> String {
    match error.line {
        Some(line) => format!("line {line}: {}", error.message),
        None => error.message.clone(),
    }
}

/// `text` ending with a full stop, unless it already ends with a sentence mark.
pub fn sentence(text: &str) -> String {
    let text = text.trim_end();
    if text.ends_with(['.', '!', '?']) {
        text.to_string()
    } else {
        format!("{text}.")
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
        let list = group_entries(&environments, Os::Linux, &[]);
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
        let list = group_entries(&environments, Os::Linux, &[]);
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
        assert_eq!(
            group_entries(&environments, Os::Windows, &[]).entries.len(),
            3
        );
    }

    #[test]
    fn blank_category_counts_as_none() {
        let environments = vec![Environment {
            name: "A".to_string(),
            shortcuts: vec![shortcut("1", Some(" "), None), shortcut("2", None, None)],
            ..Environment::default()
        }];
        assert_eq!(
            groups(&group_entries(&environments, Os::Linux, &[])),
            [(0, None, 2)]
        );
    }

    fn sample() -> Vec<Environment> {
        vec![
            Environment {
                name: "Firefox".to_string(),
                shortcuts: vec![
                    Shortcut {
                        name: "Close tab".to_string(),
                        keys: "Ctrl + W".to_string(),
                        category: Some("Tabs".to_string()),
                        ..Shortcut::default()
                    },
                    Shortcut {
                        name: "Open add-ons".to_string(),
                        keys: "Super + Shift + A".to_string(),
                        ..Shortcut::default()
                    },
                ],
                ..Environment::default()
            },
            Environment {
                name: "Git".to_string(),
                commands: vec![Command {
                    name: "Switch tab".to_string(),
                    command: "git switch <branch>".to_string(),
                    keywords: vec!["close".to_string()],
                    ..Command::default()
                }],
                ..Environment::default()
            },
        ]
    }

    const CLOSE_TAB: EntryRef = EntryRef::Shortcut {
        environment: 0,
        index: 0,
    };
    const ADD_ONS: EntryRef = EntryRef::Shortcut {
        environment: 0,
        index: 1,
    };
    const SWITCH: EntryRef = EntryRef::Command {
        environment: 1,
        index: 0,
    };

    #[test]
    fn context_restricts_to_one_environment() {
        let environments = sample();
        let list = group_entries(&environments, Os::Linux, &[1]);
        assert_eq!(list.entries, [SWITCH]);
        assert_eq!(groups(&list), [(1, None, 1)]);
    }

    fn search_in(query: &str, entries: &[EntryRef], context: &[usize]) -> SearchResult {
        let environments = sample();
        let mut searcher = Searcher::default();
        search_entries(
            &environments,
            entries,
            context,
            &Query::new(query),
            &mut searcher,
            Os::Windows,
        )
    }

    fn search(query: &str, entries: &[EntryRef]) -> Vec<EntryRef> {
        let result = search_in(query, entries, &[]);
        assert_eq!(result.others, None);
        result.entries
    }

    #[test]
    fn search_puts_context_matches_first() {
        let all = [CLOSE_TAB, ADD_ONS, SWITCH];
        // Without context, the name match of the shortcut ranks first.
        let result = search_in("close tab", &all, &[1]);
        assert_eq!(result.entries, [SWITCH, CLOSE_TAB]);
        assert_eq!(result.others, Some(1));
        let result = search_in("add-ons", &all, &[1]);
        assert_eq!(result.entries, [ADD_ONS]);
        assert_eq!(result.others, Some(0));
        let result = search_in("git", &all, &[1]);
        assert_eq!(result.entries, [SWITCH]);
        assert_eq!(result.others, None);
    }

    #[test]
    fn environment_word_is_the_last_word_being_typed() {
        assert_eq!(environment_word("@gi"), Some("gi"));
        assert_eq!(environment_word("close @"), Some(""));
        assert_eq!(environment_word("@git "), None);
        assert_eq!(environment_word("close"), None);
        assert_eq!(environment_word(""), None);
        assert_eq!(without_environment_word("close @gi"), "close ");
        assert_eq!(without_environment_word("close\u{a0}@gi"), "close\u{a0}");
        assert_eq!(without_environment_word("@gi"), "");
    }

    #[test]
    fn chips_fit_with_the_chip_for_hidden_ones() {
        let more = |_| 2.0;
        assert_eq!(fitting_chips(&[3.0, 3.0, 3.0], more, 9.0), 3);
        assert_eq!(fitting_chips(&[3.0, 3.0, 3.0], more, 8.9), 2);
        assert_eq!(fitting_chips(&[3.0, 3.0, 3.0], more, 7.9), 1);
        assert_eq!(fitting_chips(&[3.0, 3.0, 3.0], more, 1.0), 0);
        assert_eq!(fitting_chips(&[], more, 0.0), 0);
    }

    #[test]
    fn suggests_environments_outside_the_context() {
        let environments = sample();
        assert_eq!(environment_suggestions(&environments, &[], "i"), [0, 1]);
        assert_eq!(environment_suggestions(&environments, &[0], ""), [1]);
        assert_eq!(environment_suggestions(&environments, &[], "GIT"), [1]);
        assert_eq!(entry_count(&environments[0]), "2 entries");
        assert_eq!(entry_count(&environments[1]), "1 entry");
    }

    #[test]
    fn search_ranks_name_matches_first() {
        let all = [CLOSE_TAB, ADD_ONS, SWITCH];
        // "close tab" matches the name of the shortcut, but only a keyword and
        // the name of the command.
        assert_eq!(search("close tab", &all), [CLOSE_TAB, SWITCH]);
        assert_eq!(search("git", &all), [SWITCH]);
        assert_eq!(search("zzz", &all), []);
    }

    #[test]
    fn search_matches_keys_as_displayed() {
        assert_eq!(search("win shift", &[CLOSE_TAB, ADD_ONS]), [ADD_ONS]);
    }

    #[test]
    fn search_keeps_data_order_for_equal_scores() {
        assert_eq!(
            search("firefox", &[ADD_ONS, CLOSE_TAB]),
            [ADD_ONS, CLOSE_TAB]
        );
    }

    #[test]
    fn copy_text_uses_display_form_of_keys() {
        let environments = sample();
        assert_eq!(
            copy_text(&environments, ADD_ONS, Os::Windows),
            "Shift + Win + A"
        );
        assert_eq!(
            copy_text(&environments, SWITCH, Os::Windows),
            "git switch <branch>"
        );
        let mut environments = sample();
        environments[0].shortcuts[0].keys = "Ctrl + ".to_string();
        assert_eq!(copy_text(&environments, CLOSE_TAB, Os::Linux), "Ctrl + ");
    }

    #[test]
    fn entry_location_and_name() {
        let environments = sample();
        assert_eq!(entry_location(&environments, CLOSE_TAB), "Firefox · Tabs");
        assert_eq!(entry_location(&environments, SWITCH), "Git");
        assert_eq!(entry_name(&environments, SWITCH), "Switch tab");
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
    fn short_path_shortens_data_files_only() {
        let data_dir = PathBuf::from("/home/user/Cheatbox-Data");
        assert_eq!(
            short_path(&data_dir.join("firefox.toml"), &data_dir),
            "firefox.toml"
        );
        let other = PathBuf::from("/etc/config.toml");
        assert_eq!(short_path(&other, &data_dir), other.display().to_string());
        assert_eq!(
            short_path(&data_dir, &data_dir),
            data_dir.display().to_string()
        );
    }

    #[test]
    fn load_cause_names_the_line_if_known() {
        let mut error = LoadError {
            path: PathBuf::from("firefox.toml"),
            line: Some(3),
            message: "bad".to_string(),
        };
        assert_eq!(load_cause(&error), "line 3: bad");
        error.line = None;
        assert_eq!(load_cause(&error), "bad");
    }

    #[test]
    fn sentence_ends_with_one_full_stop() {
        assert_eq!(sentence("It failed"), "It failed.");
        assert_eq!(sentence("Access is denied. "), "Access is denied.");
        assert_eq!(sentence("Really?"), "Really?");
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
