//! Recording of key combinations from raw key events, without GUI dependencies.
//!
//! The events are an own small type, converted from winit by a thin adapter, so
//! the rules of the shortcut editor can be tested without a window.

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use cheatbox::core::{Combination, KeySpec, Modifier, canonical_key};

/// A combination pressed within this time after the previous one is appended
/// to the sequence. When this time has passed after the last combination,
/// recording pauses; after resuming, the next combination replaces the value.
pub const SEQUENCE_TIMEOUT: Duration = Duration::from_secs(2);

/// A key as reported by the windowing library.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawKey {
    /// A key producing text, for example `a`, `ß` or `1`.
    Character(String),
    Named(NamedKey),
    /// A dead key with the character it represents, if known.
    Dead(Option<char>),
    /// A key that was not identified; on Linux the raw xkb keysym, if known.
    Unidentified(Option<u32>),
}

/// Keys without text that the shortcut editor distinguishes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NamedKey {
    Control,
    Alt,
    AltGraph,
    Shift,
    /// `Super`, `Meta` and `Hyper`.
    Super,
    Fn,
    Escape,
    Enter,
    Space,
    Tab,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    /// Function key `F1` and so on.
    F(u8),
    /// Any other key, by its name, for example `PrintScreen`.
    Other(String),
}

/// Where a key is on the keyboard; distinguishes left and right modifiers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum KeyLocation {
    #[default]
    Standard,
    Left,
    Right,
    Numpad,
}

/// A raw key event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawKeyEvent {
    pub pressed: bool,
    pub repeat: bool,
    /// The key with the current modifiers applied.
    pub logical: RawKey,
    /// The key without modifiers; the label of the recorded key.
    pub without_modifiers: RawKey,
    pub location: KeyLocation,
    /// Synthesised by the windowing library, for example for keys held when the
    /// window gets the focus.
    pub synthetic: bool,
    pub time: Instant,
}

/// The modifier state reported by the windowing library.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ModifierState {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
}

/// Records combinations into a [`KeySpec`].
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    value: Option<KeySpec>,
    modifiers: ModifierState,
    /// `AltGr` is held: from its press until its release.
    altgr: bool,
    /// When the last combination was recorded.
    last: Option<Instant>,
    /// The next combination starts a new alternative.
    alternative_armed: bool,
    /// Recording is paused: key events are not recorded until [`Recorder::resume`].
    paused: bool,
}

impl Recorder {
    pub fn new(value: Option<KeySpec>) -> Self {
        Recorder {
            value,
            ..Recorder::default()
        }
    }

    /// The recorded keys; `None` if empty.
    pub fn value(&self) -> Option<&KeySpec> {
        self.value.as_ref()
    }

    /// Replaces the value, for example after editing it as text.
    pub fn set_value(&mut self, value: Option<KeySpec>) {
        self.value = value;
        self.last = None;
        self.alternative_armed = false;
    }

    pub fn clear(&mut self) {
        self.set_value(None);
    }

    /// The next combination starts a new alternative instead of replacing the
    /// value. Resumes recording, which then waits for that combination.
    pub fn arm_alternative(&mut self) {
        self.resume();
        self.alternative_armed = true;
    }

    pub fn is_alternative_armed(&self) -> bool {
        self.alternative_armed
    }

    /// Forgets held keys and the sequence timing and records again, for example
    /// when the control gets or loses the focus.
    pub fn reset_input(&mut self) {
        self.resume();
    }

    /// Records again after a pause. Recording waits for the next combination,
    /// which replaces the value unless an alternative is armed.
    pub fn resume(&mut self) {
        self.paused = false;
        self.altgr = false;
        self.last = None;
    }

    /// When recording pauses: [`SEQUENCE_TIMEOUT`] after the last combination.
    /// `None` while paused and before the first combination after (re)starting,
    /// when recording waits indefinitely.
    pub fn pause_deadline(&self) -> Option<Instant> {
        if self.paused {
            return None;
        }
        self.last
            .and_then(|last| last.checked_add(SEQUENCE_TIMEOUT))
    }

    /// Whether key events are recorded at `now`.
    pub fn is_recording_at(&self, now: Instant) -> bool {
        !self.paused && self.pause_deadline().is_none_or(|deadline| now < deadline)
    }

    /// Pauses recording if the deadline has passed; returns `true` if it paused now.
    pub fn update(&mut self, now: Instant) -> bool {
        if self.paused || self.is_recording_at(now) {
            return false;
        }
        self.paused = true;
        self.altgr = false;
        true
    }

    pub fn is_paused(&self) -> bool {
        self.paused
    }

    pub fn set_modifiers(&mut self, modifiers: ModifierState) {
        self.modifiers = modifiers;
    }

    /// Handles a key event; returns `true` if the value changed.
    pub fn handle(&mut self, event: &RawKeyEvent) -> bool {
        self.update(event.time);
        if event.synthetic || self.paused {
            return false;
        }
        if is_altgr(&event.logical) || is_altgr(&event.without_modifiers) {
            if !event.repeat {
                self.altgr = event.pressed;
            }
            return false;
        }
        // Release events are ignored; on Linux they carry text as well.
        if !event.pressed || event.repeat {
            return false;
        }
        // Modifiers alone do not complete a combination. This includes the
        // synthetic left `Ctrl` that Windows sends before `AltGr`.
        if is_modifier(&event.logical) || is_modifier(&event.without_modifiers) {
            return false;
        }
        let Some(key) = self.key_name(event) else {
            return false;
        };
        let combination = Combination {
            modifiers: self.current_modifiers(),
            key,
        };
        self.add(combination, event.time);
        true
    }

    /// Modifiers of the next combination. While `AltGr` is held, `Ctrl` and `Alt`
    /// are not taken from the modifier state, since Windows emulates `AltGr`
    /// with them.
    fn current_modifiers(&self) -> BTreeSet<Modifier> {
        let state = self.modifiers;
        let mut modifiers = BTreeSet::new();
        if self.altgr {
            modifiers.insert(Modifier::AltGr);
        } else {
            if state.ctrl {
                modifiers.insert(Modifier::Ctrl);
            }
            if state.alt {
                modifiers.insert(Modifier::Alt);
            }
        }
        if state.shift {
            modifiers.insert(Modifier::Shift);
        }
        if state.super_key {
            modifiers.insert(Modifier::Super);
        }
        modifiers
    }

    /// Canonical name of the pressed key, taken from the key without modifiers.
    fn key_name(&self, event: &RawKeyEvent) -> Option<String> {
        if let Some(c) = self.dead_key_char(event) {
            return Some(canonical_key(&c.to_string()));
        }
        name_of(&event.without_modifiers).or_else(|| name_of(&event.logical))
    }

    /// The character of a dead key. The key without modifiers is preferred, so
    /// `Shift` does not change the label; on Linux it is a raw keysym, so the
    /// character of the logical key is used instead when no level modifier
    /// (`Shift`, `AltGr`) is held, and the keysym table otherwise.
    fn dead_key_char(&self, event: &RawKeyEvent) -> Option<char> {
        let logical = match event.logical {
            RawKey::Dead(Some(c)) => Some(c),
            _ => None,
        };
        let level_shifted = self.modifiers.shift || self.altgr;
        match event.without_modifiers {
            RawKey::Dead(Some(c)) => Some(c),
            RawKey::Dead(None) | RawKey::Unidentified(_) if logical.is_some() && !level_shifted => {
                logical
            }
            RawKey::Unidentified(Some(keysym)) => dead_keysym_char(keysym).or(logical),
            RawKey::Dead(None) | RawKey::Unidentified(None) => logical,
            _ => None,
        }
    }

    /// Appends the combination to the sequence if the previous one was recorded
    /// within [`SEQUENCE_TIMEOUT`], starts a new alternative if armed, and
    /// replaces the value otherwise.
    fn add(&mut self, combination: Combination, time: Instant) {
        let within = self
            .last
            .is_some_and(|last| time.saturating_duration_since(last) <= SEQUENCE_TIMEOUT);
        match &mut self.value {
            Some(spec) if self.alternative_armed => spec.alternatives.push(vec![combination]),
            Some(spec) if within => match spec.alternatives.last_mut() {
                Some(sequence) => sequence.push(combination),
                None => spec.alternatives.push(vec![combination]),
            },
            _ => {
                self.value = Some(KeySpec {
                    alternatives: vec![vec![combination]],
                })
            }
        }
        self.alternative_armed = false;
        self.last = Some(time);
    }
}

fn is_altgr(key: &RawKey) -> bool {
    matches!(key, RawKey::Named(NamedKey::AltGraph))
}

fn is_modifier(key: &RawKey) -> bool {
    matches!(
        key,
        RawKey::Named(
            NamedKey::Control
                | NamedKey::Alt
                | NamedKey::AltGraph
                | NamedKey::Shift
                | NamedKey::Super
                | NamedKey::Fn
        )
    )
}

/// Canonical name of a key that is not a dead key; `None` if it has no usable name.
fn name_of(key: &RawKey) -> Option<String> {
    match key {
        RawKey::Character(text) if text == " " => Some("Space".to_string()),
        RawKey::Character(text) => {
            let text = text.trim();
            if text.is_empty() || text.chars().any(char::is_control) {
                None
            } else {
                Some(canonical_key(text))
            }
        }
        RawKey::Named(named) => Some(named_key_name(named)),
        RawKey::Dead(_) | RawKey::Unidentified(_) => None,
    }
}

/// Canonical name of a named key.
fn named_key_name(key: &NamedKey) -> String {
    let name = match key {
        NamedKey::Control => "Ctrl",
        NamedKey::Alt => "Alt",
        NamedKey::AltGraph => "AltGr",
        NamedKey::Shift => "Shift",
        NamedKey::Super => "Super",
        NamedKey::Fn => "Fn",
        NamedKey::Escape => "Esc",
        NamedKey::Enter => "Enter",
        NamedKey::Space => "Space",
        NamedKey::Tab => "Tab",
        NamedKey::Backspace => "Backspace",
        NamedKey::Delete => "Delete",
        NamedKey::Insert => "Insert",
        NamedKey::Home => "Home",
        NamedKey::End => "End",
        NamedKey::PageUp => "PageUp",
        NamedKey::PageDown => "PageDown",
        NamedKey::ArrowLeft => "←",
        NamedKey::ArrowRight => "→",
        NamedKey::ArrowUp => "↑",
        NamedKey::ArrowDown => "↓",
        NamedKey::F(n) => return format!("F{n}"),
        NamedKey::Other(name) => name,
    };
    name.to_string()
}

/// Character of an xkb dead keysym, as reported on Linux as the key without
/// modifiers of a dead key.
fn dead_keysym_char(keysym: u32) -> Option<char> {
    let c = match keysym {
        0xFE50 => '`',
        0xFE51 => '´',
        0xFE52 => '^',
        0xFE53 => '~',
        0xFE54 => '¯',
        0xFE55 => '˘',
        0xFE56 => '˙',
        0xFE57 => '¨',
        0xFE58 => '°',
        0xFE59 => '˝',
        0xFE5A => 'ˇ',
        0xFE5B => '¸',
        _ => return None,
    };
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Builds events relative to a start time.
    struct Keyboard {
        start: Instant,
        recorder: Recorder,
    }

    fn chr(text: &str) -> RawKey {
        RawKey::Character(text.to_string())
    }

    fn named(key: NamedKey) -> RawKey {
        RawKey::Named(key)
    }

    impl Keyboard {
        fn new() -> Self {
            Keyboard {
                start: Instant::now(),
                recorder: Recorder::default(),
            }
        }

        fn event(&self, ms: u64, pressed: bool, logical: RawKey, without: RawKey) -> RawKeyEvent {
            RawKeyEvent {
                pressed,
                repeat: false,
                logical,
                without_modifiers: without,
                location: KeyLocation::Standard,
                synthetic: false,
                time: self.start + Duration::from_millis(ms),
            }
        }

        fn press(&mut self, ms: u64, logical: RawKey, without: RawKey) -> bool {
            let event = self.event(ms, true, logical, without);
            self.recorder.handle(&event)
        }

        fn release(&mut self, ms: u64, logical: RawKey, without: RawKey) -> bool {
            let event = self.event(ms, false, logical, without);
            self.recorder.handle(&event)
        }

        /// Presses a key with the same logical key and key without modifiers.
        fn key(&mut self, ms: u64, key: RawKey) -> bool {
            self.press(ms, key.clone(), key)
        }

        fn modifiers(&mut self, ctrl: bool, alt: bool, shift: bool, super_key: bool) {
            self.recorder.set_modifiers(ModifierState {
                ctrl,
                alt,
                shift,
                super_key,
            });
        }

        fn value(&self) -> String {
            self.recorder
                .value()
                .map(ToString::to_string)
                .unwrap_or_default()
        }
    }

    #[test]
    fn records_combination_in_canonical_modifier_order() {
        let mut kb = Keyboard::new();
        kb.modifiers(true, true, true, true);
        assert!(kb.key(0, chr("x")));
        assert_eq!(kb.value(), "Ctrl + Alt + Shift + Super + X");
    }

    #[test]
    fn modifiers_alone_do_not_complete_a_combination() {
        let mut kb = Keyboard::new();
        kb.modifiers(true, false, false, false);
        assert!(!kb.key(0, named(NamedKey::Control)));
        kb.modifiers(true, false, true, false);
        assert!(!kb.key(10, named(NamedKey::Shift)));
        assert!(!kb.key(20, named(NamedKey::Super)));
        assert!(!kb.key(30, named(NamedKey::Alt)));
        assert_eq!(kb.recorder.value(), None);
        assert!(kb.key(40, chr("k")));
        assert_eq!(kb.value(), "Ctrl + Shift + K");
    }

    #[test]
    fn second_combination_within_timeout_is_appended() {
        let mut kb = Keyboard::new();
        kb.modifiers(true, false, false, false);
        kb.key(0, chr("k"));
        kb.key(1500, chr("c"));
        kb.modifiers(false, false, false, false);
        kb.key(3000, chr("x"));
        assert_eq!(kb.value(), "Ctrl + K, Ctrl + C, X");
    }

    #[test]
    fn combination_after_timeout_replaces_value() {
        let mut kb = Keyboard::new();
        kb.key(0, chr("g"));
        kb.key(100, chr("g"));
        assert_eq!(kb.value(), "G, G");
        // Recording has paused; the key is not recorded.
        assert!(!kb.key(2200, chr("j")));
        assert_eq!(kb.value(), "G, G");
        kb.recorder.resume();
        assert!(kb.key(2300, chr("j")));
        assert_eq!(kb.value(), "J");
    }

    #[test]
    fn existing_value_is_replaced_by_first_combination() {
        let mut kb = Keyboard::new();
        kb.recorder = Recorder::new(Some(KeySpec::parse("Ctrl + A").unwrap()));
        kb.key(0, chr("b"));
        assert_eq!(kb.value(), "B");
    }

    #[test]
    fn armed_alternative_starts_new_alternative() {
        let mut kb = Keyboard::new();
        kb.recorder = Recorder::new(Some(KeySpec::parse("J").unwrap()));
        kb.recorder.arm_alternative();
        assert!(kb.recorder.is_alternative_armed());
        kb.key(5000, named(NamedKey::ArrowDown));
        assert!(!kb.recorder.is_alternative_armed());
        assert_eq!(kb.value(), "J / ↓");
        // Within the timeout the new alternative becomes a sequence.
        kb.key(5500, named(NamedKey::ArrowDown));
        assert_eq!(kb.value(), "J / ↓, ↓");
        kb.recorder.arm_alternative();
        kb.key(5600, chr("n"));
        assert_eq!(kb.value(), "J / ↓, ↓ / N");
    }

    #[test]
    fn armed_alternative_on_empty_value_records_normally() {
        let mut kb = Keyboard::new();
        kb.recorder.arm_alternative();
        kb.key(0, chr("a"));
        assert_eq!(kb.value(), "A");
    }

    #[test]
    fn special_keys_are_recordable() {
        let cases = [
            (NamedKey::Escape, "Esc"),
            (NamedKey::Backspace, "Backspace"),
            (NamedKey::Delete, "Delete"),
            (NamedKey::Enter, "Enter"),
            (NamedKey::Space, "Space"),
            (NamedKey::Tab, "Tab"),
            (NamedKey::ArrowLeft, "←"),
            (NamedKey::ArrowRight, "→"),
            (NamedKey::ArrowUp, "↑"),
            (NamedKey::ArrowDown, "↓"),
            (NamedKey::PageUp, "PageUp"),
            (NamedKey::F(5), "F5"),
            (NamedKey::Other("PrintScreen".to_string()), "PrintScreen"),
        ];
        for (key, expected) in cases {
            let mut kb = Keyboard::new();
            assert!(kb.key(0, named(key)));
            assert_eq!(kb.value(), expected);
        }
        let mut kb = Keyboard::new();
        kb.key(0, chr(" "));
        assert_eq!(kb.value(), "Space");
    }

    #[test]
    fn letters_and_umlauts_are_upper_case() {
        let mut kb = Keyboard::new();
        kb.key(0, chr("ö"));
        kb.key(10, chr("ä"));
        kb.key(20, chr("ü"));
        kb.key(30, chr("ß"));
        assert_eq!(kb.value(), "Ö, Ä, Ü, ß");
    }

    #[test]
    fn shift_digit_records_the_digit() {
        let mut kb = Keyboard::new();
        kb.modifiers(false, false, true, false);
        assert!(kb.press(0, chr("!"), chr("1")));
        assert_eq!(kb.value(), "Shift + 1");
    }

    #[test]
    fn shift_sharp_s_records_sharp_s() {
        let mut kb = Keyboard::new();
        kb.modifiers(false, false, true, false);
        assert!(kb.press(0, chr("?"), chr("ß")));
        assert_eq!(kb.value(), "Shift + ß");
    }

    #[test]
    fn separator_characters_are_keys() {
        let mut kb = Keyboard::new();
        kb.modifiers(true, false, false, false);
        kb.key(0, chr("+"));
        kb.key(10, chr(","));
        kb.key(20, chr("/"));
        assert_eq!(kb.value(), "Ctrl + +, Ctrl + ,, Ctrl + /");
        assert_eq!(
            KeySpec::parse(&kb.value()).as_ref(),
            Ok(kb.recorder.value().unwrap())
        );
    }

    #[test]
    fn windows_altgr_sequence() {
        // Windows: synthetic left Ctrl, then AltGraph; the modifier state does not
        // report Ctrl while AltGr is held.
        let mut kb = Keyboard::new();
        let mut ctrl = kb.event(0, true, named(NamedKey::Control), named(NamedKey::Control));
        ctrl.location = KeyLocation::Left;
        assert!(!kb.recorder.handle(&ctrl));
        kb.modifiers(true, false, false, false);
        let mut altgr = kb.event(
            0,
            true,
            named(NamedKey::AltGraph),
            named(NamedKey::AltGraph),
        );
        altgr.location = KeyLocation::Right;
        assert!(!kb.recorder.handle(&altgr));
        kb.modifiers(false, false, false, false);
        assert!(kb.press(50, chr("@"), chr("q")));
        assert_eq!(kb.value(), "AltGr + Q");
        // Held until released.
        kb.release(80, named(NamedKey::AltGraph), named(NamedKey::AltGraph));
        kb.recorder.resume();
        kb.key(5000, chr("q"));
        assert_eq!(kb.value(), "Q");
    }

    #[test]
    fn altgr_ignores_ctrl_and_alt_from_state() {
        let mut kb = Keyboard::new();
        kb.key(0, named(NamedKey::AltGraph));
        kb.modifiers(true, true, true, false);
        kb.press(10, chr("²"), chr("2"));
        assert_eq!(kb.value(), "AltGr + Shift + 2");
    }

    #[test]
    fn windows_dead_keys_are_recorded_immediately() {
        let mut kb = Keyboard::new();
        assert!(kb.key(0, RawKey::Dead(Some('^'))));
        assert_eq!(kb.value(), "^");
        kb.modifiers(false, false, true, false);
        // Shift + ´ is ` on the German layout; the label is the unshifted key.
        assert!(kb.press(100, RawKey::Dead(Some('`')), RawKey::Dead(Some('´'))));
        assert_eq!(kb.value(), "^, Shift + ´");
    }

    #[test]
    fn linux_dead_key_raw_keysym() {
        let mut kb = Keyboard::new();
        assert!(kb.press(
            0,
            RawKey::Dead(Some('^')),
            RawKey::Unidentified(Some(0xFE52))
        ));
        assert_eq!(kb.value(), "^");
        assert!(kb.press(
            100,
            RawKey::Dead(Some('´')),
            RawKey::Unidentified(Some(0xFE51))
        ));
        assert_eq!(kb.value(), "^, ´");
        // With Shift, the keysym table gives the unshifted key.
        kb.modifiers(false, false, true, false);
        assert!(kb.press(
            200,
            RawKey::Dead(Some('`')),
            RawKey::Unidentified(Some(0xFE51))
        ));
        assert_eq!(kb.value(), "^, ´, Shift + ´");
        // Shift + ^ is ° (not a dead key) on the German layout.
        assert!(kb.press(300, chr("°"), RawKey::Unidentified(Some(0xFE52))));
        assert_eq!(kb.value(), "^, ´, Shift + ´, Shift + ^");
    }

    #[test]
    fn unknown_keysym_falls_back_to_logical_key() {
        let mut kb = Keyboard::new();
        assert!(kb.press(0, chr("x"), RawKey::Unidentified(Some(0x1234))));
        assert_eq!(kb.value(), "X");
        assert!(!kb.press(10, RawKey::Unidentified(None), RawKey::Unidentified(None)));
    }

    #[test]
    fn repeat_release_and_synthetic_events_are_ignored() {
        let mut kb = Keyboard::new();
        assert!(!kb.release(0, chr("a"), chr("a")));
        let mut repeat = kb.event(10, true, chr("b"), chr("b"));
        repeat.repeat = true;
        assert!(!kb.recorder.handle(&repeat));
        let mut synthetic = kb.event(20, true, chr("c"), chr("c"));
        synthetic.synthetic = true;
        assert!(!kb.recorder.handle(&synthetic));
        assert_eq!(kb.recorder.value(), None);
    }

    #[test]
    fn super_combination() {
        let mut kb = Keyboard::new();
        kb.modifiers(false, false, true, true);
        kb.press(0, chr("S"), chr("s"));
        assert_eq!(kb.value(), "Shift + Super + S");
    }

    #[test]
    fn clear_and_reset() {
        let mut kb = Keyboard::new();
        kb.key(0, chr("a"));
        kb.recorder.clear();
        assert_eq!(kb.recorder.value(), None);
        kb.key(100, chr("b"));
        kb.recorder.reset_input();
        kb.key(200, chr("c"));
        assert_eq!(kb.value(), "C");
    }

    fn at(kb: &Keyboard, ms: u64) -> Instant {
        kb.start + Duration::from_millis(ms)
    }

    #[test]
    fn pauses_two_seconds_after_last_combination() {
        let mut kb = Keyboard::new();
        kb.key(0, chr("g"));
        kb.key(1000, chr("g"));
        assert_eq!(kb.recorder.pause_deadline(), Some(at(&kb, 3000)));
        assert!(kb.recorder.is_recording_at(at(&kb, 2999)));
        assert!(!kb.recorder.update(at(&kb, 2999)));
        assert!(!kb.recorder.is_recording_at(at(&kb, 3000)));
        assert!(kb.recorder.update(at(&kb, 3000)));
        assert!(kb.recorder.is_paused());
        assert_eq!(kb.recorder.pause_deadline(), None);
        assert!(!kb.recorder.update(at(&kb, 4000)));
        assert!(!kb.key(3500, chr("x")));
        assert_eq!(kb.value(), "G, G");
    }

    #[test]
    fn no_pause_before_first_combination() {
        let mut kb = Keyboard::new();
        assert_eq!(kb.recorder.pause_deadline(), None);
        assert!(!kb.recorder.update(at(&kb, 60_000)));
        assert!(kb.recorder.is_recording_at(at(&kb, 60_000)));
        assert!(kb.key(60_000, chr("a")));
        assert_eq!(kb.value(), "A");
    }

    #[test]
    fn modifiers_alone_do_not_start_the_pause_timer() {
        let mut kb = Keyboard::new();
        kb.modifiers(true, false, false, false);
        kb.key(0, named(NamedKey::Control));
        assert_eq!(kb.recorder.pause_deadline(), None);
        assert!(kb.recorder.is_recording_at(at(&kb, 10_000)));
        assert!(kb.key(10_000, chr("s")));
        assert_eq!(kb.value(), "Ctrl + S");
    }

    #[test]
    fn resume_replaces_value_and_waits() {
        let mut kb = Keyboard::new();
        kb.key(0, chr("a"));
        kb.recorder.update(at(&kb, 2500));
        kb.recorder.resume();
        assert!(!kb.recorder.is_paused());
        assert_eq!(kb.recorder.pause_deadline(), None);
        assert!(kb.key(30_000, chr("b")));
        assert_eq!(kb.value(), "B");
    }

    #[test]
    fn add_alternative_resumes_armed() {
        let mut kb = Keyboard::new();
        kb.key(0, chr("j"));
        kb.recorder.update(at(&kb, 2500));
        assert!(kb.recorder.is_paused());
        kb.recorder.arm_alternative();
        assert!(!kb.recorder.is_paused());
        assert_eq!(kb.recorder.pause_deadline(), None);
        assert!(kb.key(30_000, named(NamedKey::ArrowDown)));
        assert_eq!(kb.value(), "J / ↓");
    }

    #[test]
    fn focus_change_restarts_recording() {
        let mut kb = Keyboard::new();
        kb.key(0, chr("a"));
        kb.recorder.update(at(&kb, 5000));
        kb.recorder.reset_input();
        assert!(!kb.recorder.is_paused());
        assert!(kb.key(6000, chr("b")));
        assert_eq!(kb.value(), "B");
    }
}
