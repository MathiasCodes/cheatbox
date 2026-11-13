//! Key notation of the `keys` field: parsing, canonical formatting and display.
//!
//! `KeySpec` = alternatives (`" / "`) of sequences (`", "`) of combinations (`" + "`).
//! Separators always contain spaces, so `+`, `,` and `/` remain usable as keys.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use super::model::Os;

/// A modifier key. The declaration order is the canonical display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Modifier {
    Ctrl,
    Alt,
    AltGr,
    Shift,
    Super,
}

impl Modifier {
    /// Parses a modifier name case-insensitively, including the aliases
    /// `Control`, `AltGraph`, `Win` and `Meta`.
    pub fn from_name(name: &str) -> Option<Modifier> {
        match name.to_lowercase().as_str() {
            "ctrl" | "control" => Some(Modifier::Ctrl),
            "alt" => Some(Modifier::Alt),
            "altgr" | "altgraph" => Some(Modifier::AltGr),
            "shift" => Some(Modifier::Shift),
            "super" | "win" | "meta" => Some(Modifier::Super),
            _ => None,
        }
    }

    /// Canonical name used in data files.
    pub fn name(self) -> &'static str {
        match self {
            Modifier::Ctrl => "Ctrl",
            Modifier::Alt => "Alt",
            Modifier::AltGr => "AltGr",
            Modifier::Shift => "Shift",
            Modifier::Super => "Super",
        }
    }

    /// Name shown to the user on `os`: `Super` is `Win` on Windows and `Meta` on Linux.
    pub fn label(self, os: Os) -> &'static str {
        match (self, os) {
            (Modifier::Super, Os::Windows) => "Win",
            (Modifier::Super, Os::Linux) => "Meta",
            _ => self.name(),
        }
    }
}

impl fmt::Display for Modifier {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Keys pressed together: a set of modifiers and one key.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Combination {
    /// Modifiers; iteration yields them in canonical order.
    pub modifiers: BTreeSet<Modifier>,
    /// Canonical key name; may itself be a modifier name (`Ctrl` alone).
    pub key: String,
}

impl Combination {
    /// Key name shown to the user on `os` (a `Super` key becomes `Win` or `Meta`).
    pub fn key_label(&self, os: Os) -> &str {
        match Modifier::from_name(&self.key) {
            Some(modifier) => modifier.label(os),
            None => &self.key,
        }
    }

    fn render(&self, os: Option<Os>) -> String {
        let mut parts: Vec<&str> = self
            .modifiers
            .iter()
            .map(|m| os.map_or(m.name(), |os| m.label(os)))
            .collect();
        parts.push(os.map_or(self.key.as_str(), |os| self.key_label(os)));
        parts.join(" + ")
    }
}

/// Combinations pressed one after the other.
pub type Sequence = Vec<Combination>;

/// Parsed value of a `keys` field: alternatives of sequences of combinations.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeySpec {
    pub alternatives: Vec<Sequence>,
}

/// Error in a `keys` value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    /// The value is empty.
    Empty,
    /// A key is missing before or after a separator.
    EmptyPart,
    /// The same modifier appears twice in one combination.
    DuplicateModifier(Modifier),
    /// An element other than the last one of a combination is not a modifier.
    NotAModifier(String),
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KeyError::Empty => f.write_str("keys must not be empty"),
            KeyError::EmptyPart => f.write_str("a key is missing before or after a separator"),
            KeyError::DuplicateModifier(m) => {
                write!(f, "modifier {m} appears twice in one combination")
            }
            KeyError::NotAModifier(name) => write!(
                f,
                "\"{name}\" is not a modifier; only the last key of a combination can be another key"
            ),
        }
    }
}

impl std::error::Error for KeyError {}

impl KeySpec {
    /// Parses a value in key notation.
    pub fn parse(input: &str) -> Result<KeySpec, KeyError> {
        Parser::default().parse(input)
    }

    /// Renders the keys for display on `os`, with `Super` shown as `Win` or `Meta`.
    pub fn display_for(&self, os: Os) -> String {
        self.render(Some(os))
    }

    fn render(&self, os: Option<Os>) -> String {
        self.alternatives
            .iter()
            .map(|sequence| {
                sequence
                    .iter()
                    .map(|combination| combination.render(os))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

/// Canonical notation, as written to data files.
impl fmt::Display for KeySpec {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.render(None))
    }
}

impl FromStr for KeySpec {
    type Err = KeyError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        KeySpec::parse(s)
    }
}

/// Parses `input` and returns it in canonical notation.
pub fn normalise_keys(input: &str) -> Result<String, KeyError> {
    KeySpec::parse(input).map(|spec| spec.to_string())
}

/// Word-based parser: operands and separators alternate. After a separator the next
/// word is always an operand, even if it looks like a separator (`Ctrl + +`).
/// A word in separator position that is no separator continues the operand
/// (`Page Up`).
#[derive(Default)]
struct Parser<'a> {
    alternatives: Vec<Sequence>,
    sequence: Sequence,
    elements: Vec<String>,
    operand: Vec<&'a str>,
}

impl<'a> Parser<'a> {
    fn parse(mut self, input: &'a str) -> Result<KeySpec, KeyError> {
        let words: Vec<&str> = input.split_whitespace().collect();
        if words.is_empty() {
            return Err(KeyError::Empty);
        }
        let trailing_space = input.ends_with(char::is_whitespace);
        let mut expect_operand = true;

        for (index, &word) in words.iter().enumerate() {
            if expect_operand {
                expect_operand = false;
            } else {
                match word {
                    "+" => {
                        self.finish_operand();
                        expect_operand = true;
                        continue;
                    }
                    "/" => {
                        self.finish_operand();
                        self.finish_combination()?;
                        self.finish_sequence();
                        expect_operand = true;
                        continue;
                    }
                    _ => {
                        // Continuing an operand that is only a separator character means
                        // that a key is missing next to a separator (`, A`, `+ A`).
                        if matches!(self.operand.first(), Some(&("+" | "/" | ","))) {
                            return Err(KeyError::EmptyPart);
                        }
                    }
                }
            }

            // A trailing comma ends the combination when a sequence follows: another
            // word that is not a separator between two operands (`A, / B` keeps the
            // key `A,`), or trailing white space (an empty part).
            let next = words.get(index + 1).copied();
            let next_is_separator =
                matches!(next, Some("+" | "/")) && words.get(index + 2).is_some();
            let stripped = word.strip_suffix(',').filter(|s| !s.is_empty());
            match stripped {
                Some(stripped) if next.is_some() && !next_is_separator => {
                    self.operand.push(stripped);
                    self.finish_operand();
                    self.finish_combination()?;
                    expect_operand = true;
                }
                Some(_) if next.is_none() && trailing_space => return Err(KeyError::EmptyPart),
                _ => self.operand.push(word),
            }
        }

        if expect_operand {
            return Err(KeyError::EmptyPart);
        }
        self.finish_operand();
        self.finish_combination()?;
        self.finish_sequence();
        Ok(KeySpec {
            alternatives: self.alternatives,
        })
    }

    fn finish_operand(&mut self) {
        self.elements.push(self.operand.join(" "));
        self.operand.clear();
    }

    fn finish_combination(&mut self) -> Result<(), KeyError> {
        let elements = std::mem::take(&mut self.elements);
        let Some((key, modifier_names)) = elements.split_last() else {
            return Err(KeyError::EmptyPart);
        };
        let mut modifiers = BTreeSet::new();
        for name in modifier_names {
            let modifier =
                Modifier::from_name(name).ok_or_else(|| KeyError::NotAModifier(name.clone()))?;
            add_modifier(&mut modifiers, modifier)?;
        }
        let key = match split_compact(key) {
            Some((compact_modifiers, compact_key)) => {
                for modifier in compact_modifiers {
                    add_modifier(&mut modifiers, modifier)?;
                }
                compact_key
            }
            None => key.as_str(),
        };
        self.sequence.push(Combination {
            modifiers,
            key: canonical_key(key),
        });
        Ok(())
    }

    fn finish_sequence(&mut self) {
        self.alternatives.push(std::mem::take(&mut self.sequence));
    }
}

fn add_modifier(modifiers: &mut BTreeSet<Modifier>, modifier: Modifier) -> Result<(), KeyError> {
    if modifiers.insert(modifier) {
        Ok(())
    } else {
        Err(KeyError::DuplicateModifier(modifier))
    }
}

/// Splits a compact combination without spaces such as `Shift+Alt+F`: at least two
/// non-empty parts, all but the last of them modifier names.
fn split_compact(token: &str) -> Option<(Vec<Modifier>, &str)> {
    if token.contains(char::is_whitespace) {
        return None;
    }
    let parts: Vec<&str> = token.split('+').collect();
    if parts.len() < 2 || parts.iter().any(|part| part.is_empty()) {
        return None;
    }
    let (key, modifier_names) = parts.split_last()?;
    let modifiers = modifier_names
        .iter()
        .map(|name| Modifier::from_name(name))
        .collect::<Option<Vec<_>>>()?;
    Some((modifiers, key))
}

/// Canonical name of a key (`a` becomes `A`, `Escape` becomes `Esc`, `Left`
/// becomes `←`); unknown names are kept verbatim.
pub fn canonical_key(key: &str) -> String {
    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        let mut upper = c.to_uppercase();
        return match (upper.next(), upper.next()) {
            // `ß` would become `SS`, so only single-character upper cases are used.
            (Some(u), None) if c.is_alphabetic() => u.to_string(),
            _ => key.to_string(),
        };
    }

    if let Some(modifier) = Modifier::from_name(key) {
        return modifier.name().to_string();
    }

    let lower = key.to_lowercase();
    let named = match lower.as_str() {
        "left" | "arrowleft" => "←",
        "right" | "arrowright" => "→",
        "up" | "arrowup" => "↑",
        "down" | "arrowdown" => "↓",
        "del" | "delete" => "Delete",
        "esc" | "escape" => "Esc",
        "enter" | "return" => "Enter",
        "pgup" | "pageup" | "page up" => "PageUp",
        "pgdn" | "pgdown" | "pagedown" | "page down" => "PageDown",
        "space" => "Space",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "home" => "Home",
        "end" => "End",
        "ins" | "insert" => "Insert",
        _ => "",
    };
    if !named.is_empty() {
        return named.to_string();
    }

    if let Some(number) = lower.strip_prefix('f')
        && let Ok(n @ 1..=24) = number.parse::<u8>()
        && !number.starts_with('0')
    {
        return format!("F{n}");
    }

    key.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Modifier::*;

    fn combo(modifiers: &[Modifier], key: &str) -> Combination {
        Combination {
            modifiers: modifiers.iter().copied().collect(),
            key: key.to_string(),
        }
    }

    fn single(modifiers: &[Modifier], key: &str) -> KeySpec {
        KeySpec {
            alternatives: vec![vec![combo(modifiers, key)]],
        }
    }

    fn normalised(input: &str) -> String {
        match normalise_keys(input) {
            Ok(value) => value,
            Err(err) => panic!("{input:?} failed: {err}"),
        }
    }

    #[test]
    fn parses_combination() {
        assert_eq!(
            KeySpec::parse("Ctrl + Shift + A"),
            Ok(single(&[Ctrl, Shift], "A"))
        );
    }

    #[test]
    fn separator_characters_are_keys() {
        assert_eq!(
            KeySpec::parse("Ü, +"),
            Ok(KeySpec {
                alternatives: vec![vec![combo(&[], "Ü"), combo(&[], "+")]]
            })
        );
        assert_eq!(
            KeySpec::parse(",, A"),
            Ok(KeySpec {
                alternatives: vec![vec![combo(&[], ","), combo(&[], "A")]]
            })
        );
        assert_eq!(KeySpec::parse("Shift + ;"), Ok(single(&[Shift], ";")));
        assert_eq!(KeySpec::parse("Ctrl + -"), Ok(single(&[Ctrl], "-")));
        assert_eq!(KeySpec::parse("Ctrl + +"), Ok(single(&[Ctrl], "+")));
        assert_eq!(KeySpec::parse("Ctrl + /"), Ok(single(&[Ctrl], "/")));
        assert_eq!(normalised("Ctrl + / / F1"), "Ctrl + / / F1");
        assert_eq!(normalised("A, ,, B"), "A, ,, B");
        assert_eq!(normalised("A, ,"), "A, ,");
    }

    #[test]
    fn opaque_key_names_are_kept() {
        assert_eq!(KeySpec::parse("1..9"), Ok(single(&[], "1..9")));
        assert_eq!(normalised("Ctrl + Mouse wheel"), "Ctrl + Mouse wheel");
        assert_eq!(normalised("C++"), "C++");
        assert_eq!(normalised("Ctrl+"), "Ctrl+");
        assert_eq!(normalised("Foo+A"), "Foo+A");
    }

    #[test]
    fn parses_real_data_cases() {
        assert_eq!(normalised("Ctrl + K, Ctrl + C"), "Ctrl + K, Ctrl + C");
        assert_eq!(
            KeySpec::parse("F1 / Shift + `"),
            Ok(KeySpec {
                alternatives: vec![vec![combo(&[], "F1")], vec![combo(&[Shift], "`")]]
            })
        );
        assert_eq!(normalised("Ctrl + Super + ArrowRight"), "Ctrl + Super + →");
        assert_eq!(normalised("Shift + Alt + F"), "Alt + Shift + F");
        assert_eq!(normalised("Shift + ß"), "Shift + ß");
        assert_eq!(normalised("Ö, Ä"), "Ö, Ä");
        assert_eq!(normalised("ß, `"), "ß, `");
        assert_eq!(normalised("J / ↓"), "J / ↓");
        assert_eq!(normalised("G, G"), "G, G");
    }

    #[test]
    fn modifiers_use_aliases_and_canonical_order() {
        assert_eq!(
            normalised("super + shift + altgr + alt + control + x"),
            "Ctrl + Alt + AltGr + Shift + Super + X"
        );
        assert_eq!(normalised("Win + E"), "Super + E");
        assert_eq!(normalised("Meta + E"), "Super + E");
    }

    #[test]
    fn last_element_is_always_the_key() {
        assert_eq!(KeySpec::parse("Ctrl"), Ok(single(&[], "Ctrl")));
        assert_eq!(KeySpec::parse("Ctrl + Shift"), Ok(single(&[Ctrl], "Shift")));
        assert_eq!(normalised("control"), "Ctrl");
    }

    #[test]
    fn compact_combination_is_accepted() {
        assert_eq!(
            KeySpec::parse("Shift+Alt+F"),
            Ok(single(&[Alt, Shift], "F"))
        );
        assert_eq!(normalised("Ctrl+K, Ctrl+C"), "Ctrl + K, Ctrl + C");
    }

    #[test]
    fn key_names_are_canonical() {
        let cases = [
            ("a", "A"),
            ("ä", "Ä"),
            ("ö", "Ö"),
            ("ü", "Ü"),
            ("Left", "←"),
            ("ArrowLeft", "←"),
            ("right", "→"),
            ("Up", "↑"),
            ("ArrowDown", "↓"),
            ("Del", "Delete"),
            ("delete", "Delete"),
            ("Escape", "Esc"),
            ("esc", "Esc"),
            ("Return", "Enter"),
            ("enter", "Enter"),
            ("PgUp", "PageUp"),
            ("PgDn", "PageDown"),
            ("Page Up", "PageUp"),
            ("space", "Space"),
            ("tab", "Tab"),
            ("backspace", "Backspace"),
            ("home", "Home"),
            ("end", "End"),
            ("insert", "Insert"),
            ("f5", "F5"),
            ("F24", "F24"),
            ("f25", "f25"),
            ("F01", "F01"),
            ("ß", "ß"),
        ];
        for (input, expected) in cases {
            assert_eq!(normalised(input), expected, "input {input:?}");
        }
    }

    #[test]
    fn surrounding_white_space_is_ignored() {
        assert_eq!(normalised("  Ctrl  +  A  "), "Ctrl + A");
    }

    #[test]
    fn rejects_invalid_values() {
        assert_eq!(KeySpec::parse(""), Err(KeyError::Empty));
        assert_eq!(KeySpec::parse("   "), Err(KeyError::Empty));
        assert_eq!(KeySpec::parse("Ctrl + "), Err(KeyError::EmptyPart));
        assert_eq!(KeySpec::parse("Ctrl +"), Err(KeyError::EmptyPart));
        assert_eq!(KeySpec::parse("A, "), Err(KeyError::EmptyPart));
        assert_eq!(KeySpec::parse("A /"), Err(KeyError::EmptyPart));
        assert_eq!(KeySpec::parse(", A"), Err(KeyError::EmptyPart));
        assert_eq!(KeySpec::parse("+ A"), Err(KeyError::EmptyPart));
        assert_eq!(
            KeySpec::parse("Ctrl + Control + A"),
            Err(KeyError::DuplicateModifier(Ctrl))
        );
        assert_eq!(
            KeySpec::parse("Shift + Shift+A"),
            Err(KeyError::DuplicateModifier(Shift))
        );
        assert_eq!(
            KeySpec::parse("Foo + A"),
            Err(KeyError::NotAModifier("Foo".to_string()))
        );
    }

    #[test]
    fn format_round_trips() {
        let inputs = [
            "Ctrl + Shift + A",
            "Ü, +",
            ",, A",
            "Shift + ;",
            "Ctrl + -",
            "1..9",
            "Ctrl + K, Ctrl + C",
            "F1 / Shift + `",
            "Ctrl + Super + ArrowRight",
            "Shift + Alt + F",
            "Shift + ß",
            "Ö, Ä",
            "ß, `",
            "Ctrl + / / F1",
            "A, ,, B",
            "A,, B / C",
            "Ctrl + Mouse wheel",
            "Shift+Alt+F",
            "Ctrl + Shift",
            "A, / B",
            "Ü, /",
        ];
        for input in inputs {
            let spec = KeySpec::parse(input).unwrap();
            let formatted = spec.to_string();
            assert_eq!(KeySpec::parse(&formatted), Ok(spec), "input {input:?}");
            assert_eq!(normalised(&formatted), formatted, "input {input:?}");
        }
    }

    #[test]
    fn displays_super_per_os() {
        let spec = KeySpec::parse("Super + Shift + S / Super").unwrap();
        assert_eq!(spec.display_for(Os::Windows), "Shift + Win + S / Win");
        assert_eq!(spec.display_for(Os::Linux), "Shift + Meta + S / Meta");
        assert_eq!(spec.to_string(), "Shift + Super + S / Super");
    }
}
