//! Mapping of the `hotkey` setting to a `global-hotkey` hotkey.

use cheatbox::core::{KeySpec, Modifier, Os};
use global_hotkey::hotkey::{Code, HotKey, Modifiers};

/// Parses the `hotkey` setting, for example `Super+Y` or `Ctrl + Alt + F12`.
/// It must be exactly one combination of modifiers (not `AltGr`) and a letter,
/// digit, `F1` to `F24`, `Space`, an arrow or another named key, or punctuation.
/// Punctuation other than `+`, `,`, `-` and `.` refers to the key positions of the
/// US layout.
pub fn parse_hotkey(setting: &str) -> Result<HotKey, String> {
    let error = |reason: String| format!("hotkey \"{setting}\": {reason}");
    let spec = KeySpec::parse(setting).map_err(|err| error(err.to_string()))?;
    let combination = match spec.alternatives.as_slice() {
        [sequence] => match sequence.as_slice() {
            [combination] => combination,
            _ => return Err(error("must be a single combination, not a sequence".into())),
        },
        _ => {
            return Err(error(
                "must be a single combination, not alternatives".into(),
            ));
        }
    };

    let mut modifiers = Modifiers::empty();
    for modifier in &combination.modifiers {
        modifiers |= match modifier {
            Modifier::Ctrl => Modifiers::CONTROL,
            Modifier::Alt => Modifiers::ALT,
            Modifier::Shift => Modifiers::SHIFT,
            Modifier::Super => Modifiers::META,
            Modifier::AltGr => return Err(error("AltGr is not supported".into())),
        };
    }
    let code = key_code(&combination.key).ok_or_else(|| {
        error(format!(
            "unsupported key \"{}\"",
            combination.key_label(Os::Windows)
        ))
    })?;
    Ok(HotKey::new(
        (!modifiers.is_empty()).then_some(modifiers),
        code,
    ))
}

/// Code of a key in canonical notation.
fn key_code(key: &str) -> Option<Code> {
    const LETTERS: [Code; 26] = [
        Code::KeyA,
        Code::KeyB,
        Code::KeyC,
        Code::KeyD,
        Code::KeyE,
        Code::KeyF,
        Code::KeyG,
        Code::KeyH,
        Code::KeyI,
        Code::KeyJ,
        Code::KeyK,
        Code::KeyL,
        Code::KeyM,
        Code::KeyN,
        Code::KeyO,
        Code::KeyP,
        Code::KeyQ,
        Code::KeyR,
        Code::KeyS,
        Code::KeyT,
        Code::KeyU,
        Code::KeyV,
        Code::KeyW,
        Code::KeyX,
        Code::KeyY,
        Code::KeyZ,
    ];
    const DIGITS: [Code; 10] = [
        Code::Digit0,
        Code::Digit1,
        Code::Digit2,
        Code::Digit3,
        Code::Digit4,
        Code::Digit5,
        Code::Digit6,
        Code::Digit7,
        Code::Digit8,
        Code::Digit9,
    ];
    const FUNCTION_KEYS: [Code; 24] = [
        Code::F1,
        Code::F2,
        Code::F3,
        Code::F4,
        Code::F5,
        Code::F6,
        Code::F7,
        Code::F8,
        Code::F9,
        Code::F10,
        Code::F11,
        Code::F12,
        Code::F13,
        Code::F14,
        Code::F15,
        Code::F16,
        Code::F17,
        Code::F18,
        Code::F19,
        Code::F20,
        Code::F21,
        Code::F22,
        Code::F23,
        Code::F24,
    ];

    let mut chars = key.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        return match c {
            'A'..='Z' => Some(LETTERS[usize::from(c as u8 - b'A')]),
            '0'..='9' => Some(DIGITS[usize::from(c as u8 - b'0')]),
            '←' => Some(Code::ArrowLeft),
            '→' => Some(Code::ArrowRight),
            '↑' => Some(Code::ArrowUp),
            '↓' => Some(Code::ArrowDown),
            '+' | '=' => Some(Code::Equal),
            ',' => Some(Code::Comma),
            '-' => Some(Code::Minus),
            '.' => Some(Code::Period),
            ';' => Some(Code::Semicolon),
            '/' => Some(Code::Slash),
            '`' => Some(Code::Backquote),
            '[' => Some(Code::BracketLeft),
            '\\' => Some(Code::Backslash),
            ']' => Some(Code::BracketRight),
            '\'' => Some(Code::Quote),
            _ => None,
        };
    }
    if let Some(n) = key.strip_prefix('F').and_then(|n| n.parse::<usize>().ok())
        && (1..=24).contains(&n)
    {
        return Some(FUNCTION_KEYS[n - 1]);
    }
    match key {
        "Space" => Some(Code::Space),
        "Enter" => Some(Code::Enter),
        "Tab" => Some(Code::Tab),
        "Esc" => Some(Code::Escape),
        "Backspace" => Some(Code::Backspace),
        "Delete" => Some(Code::Delete),
        "Insert" => Some(Code::Insert),
        "Home" => Some(Code::Home),
        "End" => Some(Code::End),
        "PageUp" => Some(Code::PageUp),
        "PageDown" => Some(Code::PageDown),
        "Pause" => Some(Code::Pause),
        "PrintScreen" => Some(Code::PrintScreen),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hotkey(modifiers: Modifiers, code: Code) -> HotKey {
        HotKey::new(Some(modifiers), code)
    }

    #[test]
    fn parses_default_with_and_without_spaces() {
        let expected = hotkey(Modifiers::META, Code::KeyY);
        assert_eq!(parse_hotkey("Super+Y"), Ok(expected));
        assert_eq!(parse_hotkey("Super + Y"), Ok(expected));
        assert_eq!(parse_hotkey("win+y"), Ok(expected));
    }

    #[test]
    fn maps_modifiers() {
        assert_eq!(
            parse_hotkey("Ctrl + Alt + Shift + F12"),
            Ok(hotkey(
                Modifiers::CONTROL | Modifiers::ALT | Modifiers::SHIFT,
                Code::F12
            ))
        );
        assert_eq!(parse_hotkey("F24"), Ok(HotKey::new(None, Code::F24)));
    }

    #[test]
    fn maps_named_keys_digits_and_punctuation() {
        let cases = [
            ("Ctrl + Space", Code::Space),
            ("Ctrl + 7", Code::Digit7),
            ("Ctrl + Left", Code::ArrowLeft),
            ("Ctrl + ↓", Code::ArrowDown),
            ("Ctrl + PgUp", Code::PageUp),
            ("Ctrl + Escape", Code::Escape),
            ("Ctrl + +", Code::Equal),
            ("Ctrl + ,", Code::Comma),
            ("Ctrl + .", Code::Period),
            ("Ctrl + -", Code::Minus),
        ];
        for (setting, code) in cases {
            assert_eq!(
                parse_hotkey(setting),
                Ok(hotkey(Modifiers::CONTROL, code)),
                "{setting}"
            );
        }
    }

    #[test]
    fn rejects_unsupported_settings() {
        for setting in [
            "",
            "Ctrl + K, Ctrl + C",
            "Ctrl + A / Ctrl + B",
            "AltGr + Y",
            "Super + Ü",
            "Ctrl + F25",
            "Ctrl + Shift",
            "Ctrl + Ctrl + A",
        ] {
            let result = parse_hotkey(setting);
            assert!(result.is_err(), "{setting}: {result:?}");
        }
        let message = parse_hotkey("Super + Ü").unwrap_err();
        assert!(message.contains("unsupported key \"Ü\""), "{message}");
    }
}
