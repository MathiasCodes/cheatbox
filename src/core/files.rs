//! Naming of data files.

/// Characters that are invalid in file names on Windows or Linux.
const INVALID_CHARS: &[char] = &['<', '>', ':', '"', '/', '\\', '|', '?', '*'];

/// File name for a new environment's data file: the name in lower case with spaces
/// replaced by hyphens, characters invalid on Windows or Linux removed, repeated
/// hyphens collapsed, hyphens and dots trimmed at both ends and `.toml` appended.
/// Falls back to `environment.toml` if nothing is left.
pub fn file_name_for_environment(name: &str) -> String {
    let mut stem = String::with_capacity(name.len());
    for c in name.to_lowercase().chars() {
        let c = if c == ' ' { '-' } else { c };
        if c.is_control() || INVALID_CHARS.contains(&c) {
            continue;
        }
        if c == '-' && stem.ends_with('-') {
            continue;
        }
        stem.push(c);
    }
    let stem = stem.trim_matches(|c| c == '-' || c == '.');
    if stem.is_empty() {
        "environment.toml".to_string()
    } else {
        format!("{stem}.toml")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lower_case_with_hyphens() {
        assert_eq!(
            file_name_for_environment("Visual Studio Code"),
            "visual-studio-code.toml"
        );
        assert_eq!(file_name_for_environment("yazi"), "yazi.toml");
    }

    #[test]
    fn keeps_valid_special_characters() {
        assert_eq!(
            file_name_for_environment("Islands & Trains"),
            "islands-&-trains.toml"
        );
        assert_eq!(file_name_for_environment("Übersicht"), "übersicht.toml");
    }

    #[test]
    fn removes_invalid_characters() {
        assert_eq!(file_name_for_environment("a/b"), "ab.toml");
        assert_eq!(file_name_for_environment("a / b"), "a-b.toml");
        assert_eq!(file_name_for_environment("<a>:\"b\"|c?*\\"), "abc.toml");
        assert_eq!(file_name_for_environment("a\tb\u{7f}"), "ab.toml");
    }

    #[test]
    fn collapses_and_trims() {
        assert_eq!(file_name_for_environment("  a  -  b  "), "a-b.toml");
        assert_eq!(file_name_for_environment(".hidden."), "hidden.toml");
        assert_eq!(file_name_for_environment("Node.js"), "node.js.toml");
    }

    #[test]
    fn falls_back_when_nothing_is_left() {
        assert_eq!(file_name_for_environment("..."), "environment.toml");
        assert_eq!(file_name_for_environment(""), "environment.toml");
        assert_eq!(file_name_for_environment(" / "), "environment.toml");
    }
}
