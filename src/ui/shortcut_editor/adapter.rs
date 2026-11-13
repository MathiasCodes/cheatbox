//! Conversion of winit keyboard events into the recorder's own event type.

use std::time::Instant;

use winit::event::{ElementState, KeyEvent, Modifiers};
use winit::keyboard::{Key, KeyLocation as WinitLocation, NamedKey as WinitNamed, NativeKey};
#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
use winit::platform::modifier_supplement::KeyEventExtModifierSupplement as _;

use super::recorder::{KeyLocation, ModifierState, NamedKey, RawKey, RawKeyEvent};

/// Converts a winit key event received now.
pub fn raw_key_event(event: &KeyEvent, synthetic: bool) -> RawKeyEvent {
    RawKeyEvent {
        pressed: event.state == ElementState::Pressed,
        repeat: event.repeat,
        logical: raw_key(&event.logical_key),
        without_modifiers: raw_key(&key_without_modifiers(event)),
        location: match event.location {
            WinitLocation::Standard => KeyLocation::Standard,
            WinitLocation::Left => KeyLocation::Left,
            WinitLocation::Right => KeyLocation::Right,
            WinitLocation::Numpad => KeyLocation::Numpad,
        },
        synthetic,
        time: Instant::now(),
    }
}

/// Converts the winit modifier state.
pub fn modifier_state(modifiers: &Modifiers) -> ModifierState {
    let state = modifiers.state();
    ModifierState {
        ctrl: state.control_key(),
        alt: state.alt_key(),
        shift: state.shift_key(),
        super_key: state.super_key(),
    }
}

#[cfg(any(windows, target_os = "linux", target_os = "macos"))]
fn key_without_modifiers(event: &KeyEvent) -> Key {
    event.key_without_modifiers()
}

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
fn key_without_modifiers(event: &KeyEvent) -> Key {
    event.logical_key.clone()
}

fn raw_key(key: &Key) -> RawKey {
    match key {
        Key::Character(text) => RawKey::Character(text.to_string()),
        Key::Named(named) => RawKey::Named(named_key(*named)),
        Key::Dead(c) => RawKey::Dead(*c),
        Key::Unidentified(NativeKey::Xkb(keysym)) => RawKey::Unidentified(Some(*keysym)),
        Key::Unidentified(_) => RawKey::Unidentified(None),
    }
}

fn named_key(key: WinitNamed) -> NamedKey {
    match key {
        WinitNamed::Control => NamedKey::Control,
        WinitNamed::Alt => NamedKey::Alt,
        WinitNamed::AltGraph => NamedKey::AltGraph,
        WinitNamed::Shift => NamedKey::Shift,
        WinitNamed::Super | WinitNamed::Meta | WinitNamed::Hyper => NamedKey::Super,
        WinitNamed::Fn | WinitNamed::FnLock => NamedKey::Fn,
        WinitNamed::Escape => NamedKey::Escape,
        WinitNamed::Enter => NamedKey::Enter,
        WinitNamed::Space => NamedKey::Space,
        WinitNamed::Tab => NamedKey::Tab,
        WinitNamed::Backspace => NamedKey::Backspace,
        WinitNamed::Delete => NamedKey::Delete,
        WinitNamed::Insert => NamedKey::Insert,
        WinitNamed::Home => NamedKey::Home,
        WinitNamed::End => NamedKey::End,
        WinitNamed::PageUp => NamedKey::PageUp,
        WinitNamed::PageDown => NamedKey::PageDown,
        WinitNamed::ArrowLeft => NamedKey::ArrowLeft,
        WinitNamed::ArrowRight => NamedKey::ArrowRight,
        WinitNamed::ArrowUp => NamedKey::ArrowUp,
        WinitNamed::ArrowDown => NamedKey::ArrowDown,
        other => {
            // Function keys are `F1` to `F35`; everything else keeps winit's name.
            let name = format!("{other:?}");
            match name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
                Some(n) => NamedKey::F(n),
                None => NamedKey::Other(name),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_keys() {
        assert_eq!(
            raw_key(&Key::Character("ß".into())),
            RawKey::Character("ß".to_string())
        );
        assert_eq!(raw_key(&Key::Dead(Some('^'))), RawKey::Dead(Some('^')));
        assert_eq!(
            raw_key(&Key::Unidentified(NativeKey::Xkb(0xFE52))),
            RawKey::Unidentified(Some(0xFE52))
        );
        assert_eq!(
            raw_key(&Key::Unidentified(NativeKey::Windows(0x15))),
            RawKey::Unidentified(None)
        );
    }

    #[test]
    fn converts_named_keys() {
        assert_eq!(named_key(WinitNamed::Meta), NamedKey::Super);
        assert_eq!(named_key(WinitNamed::F12), NamedKey::F(12));
        assert_eq!(named_key(WinitNamed::F35), NamedKey::F(35));
        assert_eq!(named_key(WinitNamed::Fn), NamedKey::Fn);
        assert_eq!(
            named_key(WinitNamed::PrintScreen),
            NamedKey::Other("PrintScreen".to_string())
        );
    }
}
