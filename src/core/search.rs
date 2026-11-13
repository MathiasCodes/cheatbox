//! Search: fuzzy matching of several words against the fields of an entry.
//!
//! Every word of the query must match at least one field. The score of an entry is
//! the sum over all words of the best weighted field score.

use std::borrow::Cow;

use nucleo_matcher::pattern::{Atom, AtomKind, CaseMatching, Normalization};
use nucleo_matcher::{Config, Matcher, Utf32Str};

use super::keys::KeySpec;
use super::model::{Command, Environment, Os, Shortcut};

/// Weight of the name; all other fields have the weight 1.
pub const NAME_WEIGHT: u32 = 2;

/// A searchable text of an entry with its weight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Field<'a> {
    pub text: Cow<'a, str>,
    pub weight: u32,
}

impl<'a> Field<'a> {
    fn new(text: impl Into<Cow<'a, str>>, weight: u32) -> Self {
        Field {
            text: text.into(),
            weight,
        }
    }
}

/// Searchable fields of a shortcut: name, description, keys as displayed on `os`,
/// category, environment name and keywords.
pub fn shortcut_fields<'a>(
    environment: &'a Environment,
    shortcut: &'a Shortcut,
    os: Os,
) -> Vec<Field<'a>> {
    let keys: Cow<'a, str> = match KeySpec::parse(&shortcut.keys) {
        Ok(spec) => Cow::Owned(spec.display_for(os)),
        Err(_) => Cow::Borrowed(&shortcut.keys),
    };
    entry_fields(
        environment,
        &shortcut.name,
        shortcut.description.as_deref(),
        keys,
        shortcut.category.as_deref(),
        &shortcut.keywords,
    )
}

/// Searchable fields of a command: name, description, command, category,
/// environment name and keywords.
pub fn command_fields<'a>(environment: &'a Environment, command: &'a Command) -> Vec<Field<'a>> {
    entry_fields(
        environment,
        &command.name,
        command.description.as_deref(),
        Cow::Borrowed(&command.command),
        command.category.as_deref(),
        &command.keywords,
    )
}

fn entry_fields<'a>(
    environment: &'a Environment,
    name: &'a str,
    description: Option<&'a str>,
    keys_or_command: Cow<'a, str>,
    category: Option<&'a str>,
    keywords: &'a [String],
) -> Vec<Field<'a>> {
    let mut fields = vec![
        Field::new(name, NAME_WEIGHT),
        Field::new(keys_or_command, 1),
        Field::new(environment.name.as_str(), 1),
    ];
    fields.extend(description.map(|text| Field::new(text, 1)));
    fields.extend(category.map(|text| Field::new(text, 1)));
    fields.extend(keywords.iter().map(|text| Field::new(text.as_str(), 1)));
    fields
}

/// A search query: whitespace-separated words, each matched fuzzily,
/// case-insensitively and with Unicode normalisation (`a` matches `ä`).
pub struct Query {
    atoms: Vec<Atom>,
}

impl Query {
    pub fn new(text: &str) -> Query {
        let atoms = text
            .split_whitespace()
            .map(|word| {
                Atom::new(
                    word,
                    CaseMatching::Ignore,
                    Normalization::Smart,
                    AtomKind::Fuzzy,
                    false,
                )
            })
            .collect();
        Query { atoms }
    }

    /// Whether the query has no words; an empty query matches nothing in particular.
    pub fn is_empty(&self) -> bool {
        self.atoms.is_empty()
    }
}

/// Scores entries against a query; keeps its buffers between calls.
pub struct Searcher {
    matcher: Matcher,
    buffer: Vec<char>,
}

impl Default for Searcher {
    fn default() -> Self {
        Searcher {
            matcher: Matcher::new(Config::DEFAULT),
            buffer: Vec::new(),
        }
    }
}

impl Searcher {
    /// Score of an entry with `fields`, or `None` if a word matches no field.
    pub fn score(&mut self, query: &Query, fields: &[Field<'_>]) -> Option<u32> {
        let mut total = 0;
        for atom in &query.atoms {
            let mut best = None;
            for field in fields {
                let haystack = Utf32Str::new(&field.text, &mut self.buffer);
                if let Some(score) = atom.score(haystack, &mut self.matcher) {
                    best = best.max(Some(u32::from(score) * field.weight));
                }
            }
            total += best?;
        }
        Some(total)
    }
}

/// Keeps the candidates that have a score, ordered by descending score;
/// candidates with the same score keep their order.
pub fn rank<T>(
    candidates: impl IntoIterator<Item = T>,
    mut score: impl FnMut(&T) -> Option<u32>,
) -> Vec<T> {
    let mut scored: Vec<(u32, T)> = candidates
        .into_iter()
        .filter_map(|candidate| score(&candidate).map(|score| (score, candidate)))
        .collect();
    // `sort_by_key` is stable.
    scored.sort_by_key(|&(score, _)| std::cmp::Reverse(score));
    scored.into_iter().map(|(_, candidate)| candidate).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fields(texts: &[(&'static str, u32)]) -> Vec<Field<'static>> {
        texts
            .iter()
            .map(|&(text, weight)| Field::new(text, weight))
            .collect()
    }

    fn score(query: &str, texts: &[(&'static str, u32)]) -> Option<u32> {
        Searcher::default().score(&Query::new(query), &fields(texts))
    }

    #[test]
    fn empty_query_matches_with_zero_score() {
        assert!(Query::new("  ").is_empty());
        assert_eq!(score("", &[("Close tab", 1)]), Some(0));
    }

    #[test]
    fn matches_fuzzily_and_case_insensitively() {
        assert!(score("cls", &[("Close tab", 1)]).is_some());
        assert!(score("CLOSE", &[("close tab", 1)]).is_some());
        assert!(score("xyz", &[("Close tab", 1)]).is_none());
    }

    #[test]
    fn normalises_unicode() {
        assert!(score("offne", &[("Öffne Datei", 1)]).is_some());
        assert!(score("öffne", &[("Öffne Datei", 1)]).is_some());
    }

    #[test]
    fn every_word_must_match_some_field() {
        let texts = [("Close tab", 2), ("Firefox", 1)];
        assert!(score("close firefox", &texts).is_some());
        assert!(score("close chrome", &texts).is_none());
    }

    #[test]
    fn sums_best_field_score_per_word() {
        let close = score("close", &[("Close tab", 1)]).unwrap();
        let tab = score("tab", &[("Close tab", 1)]).unwrap();
        assert_eq!(score("close tab", &[("Close tab", 1)]), Some(close + tab));
        assert_eq!(
            score("close", &[("Close tab", 1), ("Close tab", 2)]),
            Some(close * 2)
        );
    }

    #[test]
    fn name_weighs_more_than_other_fields() {
        let environment = Environment {
            name: "Firefox".to_string(),
            ..Environment::default()
        };
        let by_name = Shortcut {
            name: "Reload".to_string(),
            keys: "F5".to_string(),
            ..Shortcut::default()
        };
        let by_keyword = Shortcut {
            name: "Refresh page".to_string(),
            keys: "Ctrl + R".to_string(),
            keywords: vec!["reload".to_string()],
            ..Shortcut::default()
        };
        let query = Query::new("reload");
        let mut searcher = Searcher::default();
        let name_score = searcher.score(
            &query,
            &shortcut_fields(&environment, &by_name, Os::Windows),
        );
        let keyword_score = searcher.score(
            &query,
            &shortcut_fields(&environment, &by_keyword, Os::Windows),
        );
        assert!(
            name_score > keyword_score,
            "{name_score:?} {keyword_score:?}"
        );
    }

    #[test]
    fn shortcut_fields_cover_all_texts() {
        let environment = Environment {
            name: "Firefox".to_string(),
            ..Environment::default()
        };
        let shortcut = Shortcut {
            name: "Open add-ons".to_string(),
            keys: "Super + A".to_string(),
            description: Some("Opens the manager".to_string()),
            category: Some("Tools".to_string()),
            keywords: vec!["extensions".to_string()],
            ..Shortcut::default()
        };
        let texts: Vec<String> = shortcut_fields(&environment, &shortcut, Os::Windows)
            .into_iter()
            .map(|field| field.text.into_owned())
            .collect();
        assert_eq!(
            texts,
            [
                "Open add-ons",
                "Win + A",
                "Firefox",
                "Opens the manager",
                "Tools",
                "extensions"
            ]
        );
    }

    #[test]
    fn command_fields_include_the_command() {
        let environment = Environment {
            name: "Git".to_string(),
            ..Environment::default()
        };
        let command = Command {
            name: "Switch branch".to_string(),
            command: "git switch <branch>".to_string(),
            ..Command::default()
        };
        let fields = command_fields(&environment, &command);
        assert_eq!(fields[0], Field::new("Switch branch", NAME_WEIGHT));
        assert_eq!(fields[1], Field::new("git switch <branch>", 1));
        assert_eq!(fields.len(), 3);
    }

    #[test]
    fn rank_orders_by_score_and_keeps_ties_stable() {
        let candidates = [("a", 1), ("b", 3), ("c", 1), ("d", 0), ("e", 3)];
        let ranked = rank(candidates, |&(_, score)| (score > 0).then_some(score));
        let names: Vec<&str> = ranked.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, ["b", "e", "a", "c"]);
    }
}
