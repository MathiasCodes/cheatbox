//! The shortcut editor: records raw key events as key caps while it has the
//! focus, with text editing in the key notation as a fallback.

mod adapter;
mod recorder;

use cheatbox::core::{KeySpec, Os, normalise_keys};
use std::time::Instant;

use egui::{Align, Frame, Id, Layout, RichText, Sense, Stroke, TextEdit, TextStyle, Ui, vec2};
use winit::event::{KeyEvent, Modifiers};

use super::popup::key_spec_caps;
use super::theme;
use recorder::Recorder;

/// Id of the capture control; fixed, so the focus survives layout changes.
const CAPTURE_ID: &str = "shortcut_editor_capture";
const TEXT_ID: &str = "shortcut_editor_text";
/// Width of the outline of the capture control while it records.
const RECORDING_STROKE_WIDTH: f32 = 1.5;
/// Diameter of the recording indicator.
const RECORDING_DOT_SIZE: f32 = theme::M;
const REQUIRED: &str = "Required";
const RECORD_KEYS: &str = "Record keys";
const RECORD_KEYS_HINT: &str = "Record the keys by pressing them";
const ADD_ALTERNATIVE: &str = "Add alternative";
const ADD_ALTERNATIVE_HINT: &str = "The next combination is added as an alternative (/)";
const CLEAR: &str = "Clear";
const EDIT_AS_TEXT: &str = "Edit as text";
const EDIT_AS_TEXT_HINT: &str =
    "For combinations the operating system does not pass on, for example Win + Ctrl + →";
const PRESS_KEYS: &str = "Press keys";
const CLICK_TO_RECORD: &str = "Click to record keys";
const RECORDING: &str = "Recording";
const PAUSED_HINT: &str = "Paused – press Enter or Space, or click, to record again.";
const ALTERNATIVE_HINT: &str = "The next combination is added as an alternative.";
const SEQUENCE_HINT: &str =
    "Combinations within 2 s form a sequence; recording pauses 2 s after the last one.";
const TEXT_HINT: &str = "Ctrl + K, Ctrl + C / F1";

fn invalid_keys(error: impl std::fmt::Display) -> String {
    format!("Invalid keys: {error}")
}

/// State of the shortcut editor.
pub struct ShortcutEditor {
    recorder: Recorder,
    /// The capture control has the keyboard focus.
    focused: bool,
    /// Recording stopped since the last call of [`ShortcutEditor::take_stopped`].
    stopped: bool,
    /// Editing as text instead of recording.
    text_mode: bool,
    text: String,
    text_error: Option<String>,
    request_focus: bool,
    /// Last modifier state of the window.
    modifiers: Modifiers,
}

impl ShortcutEditor {
    /// An editor for `keys`; keys that cannot be parsed are shown as text.
    pub fn new(keys: &str) -> Self {
        let mut editor = ShortcutEditor {
            recorder: Recorder::default(),
            focused: false,
            stopped: false,
            text_mode: false,
            text: String::new(),
            text_error: None,
            request_focus: false,
            modifiers: Modifiers::default(),
        };
        if !keys.trim().is_empty() {
            match KeySpec::parse(keys) {
                Ok(spec) => editor.recorder = Recorder::new(Some(spec)),
                Err(_) => {
                    editor.text_mode = true;
                    editor.text = keys.to_string();
                    editor.validate_text();
                }
            }
        }
        editor
    }

    /// Whether raw key events should go to [`ShortcutEditor::handle_key`]
    /// instead of egui; not while recording is paused.
    pub fn is_recording(&self) -> bool {
        self.focused && !self.text_mode && self.recorder.is_recording_at(Instant::now())
    }

    /// Pauses recording when its time is up and schedules a repaint for that
    /// time, so the control shows the pause without further input.
    fn update_pause(&mut self, ui: &Ui) {
        if !self.focused || self.text_mode {
            return;
        }
        let now = Instant::now();
        if self.recorder.update(now) {
            // egui did not see the modifier changes while recording.
            self.stopped = true;
        }
        if let Some(deadline) = self.recorder.pause_deadline() {
            ui.ctx()
                .request_repaint_after(deadline.saturating_duration_since(now));
        }
    }

    /// Records a raw key event; returns `true` if the value changed.
    pub fn handle_key(&mut self, event: &KeyEvent, synthetic: bool) -> bool {
        self.recorder
            .handle(&adapter::raw_key_event(event, synthetic))
    }

    /// Takes the modifier state of the window; needed while recording and after.
    pub fn set_modifiers(&mut self, modifiers: &Modifiers) {
        self.modifiers = *modifiers;
        self.recorder
            .set_modifiers(adapter::modifier_state(modifiers));
    }

    /// The current modifier state if recording has stopped since the last call,
    /// so egui can be brought up to date with the modifiers it did not see.
    pub fn take_stopped(&mut self) -> Option<Modifiers> {
        std::mem::take(&mut self.stopped).then_some(self.modifiers)
    }

    /// The keys in canonical notation, or an error message for the field.
    pub fn keys(&self) -> Result<String, String> {
        if self.snapshot().is_empty() {
            return Err(REQUIRED.to_string());
        }
        if self.text_mode {
            normalise_keys(&self.text).map_err(invalid_keys)
        } else {
            Ok(self.snapshot())
        }
    }

    /// Whether the editor shows an error of the text it edits.
    pub fn shows_error(&self) -> bool {
        self.text_mode && self.text_error.is_some()
    }

    /// The value as compared for unsaved changes.
    pub fn snapshot(&self) -> String {
        if self.text_mode {
            normalise_keys(&self.text).unwrap_or_else(|_| self.text.trim().to_string())
        } else {
            self.recorder
                .value()
                .map(ToString::to_string)
                .unwrap_or_default()
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, os: Os) {
        self.update_pause(ui);
        if self.text_mode {
            self.text_ui(ui);
        } else {
            self.capture_ui(ui, os);
        }
        ui.horizontal(|ui| {
            if self.text_mode {
                if ui
                    .button(RECORD_KEYS)
                    .on_hover_text(RECORD_KEYS_HINT)
                    .clicked()
                {
                    self.leave_text_mode();
                }
            } else {
                if ui
                    .button(ADD_ALTERNATIVE)
                    .on_hover_text(ADD_ALTERNATIVE_HINT)
                    .clicked()
                {
                    self.recorder.arm_alternative();
                    self.request_focus = true;
                }
                if ui.button(CLEAR).clicked() {
                    self.recorder.clear();
                    self.request_focus = true;
                }
                if ui
                    .button(EDIT_AS_TEXT)
                    .on_hover_text(EDIT_AS_TEXT_HINT)
                    .clicked()
                {
                    self.enter_text_mode();
                }
            }
        });
        if self.request_focus {
            ui.ctx().request_repaint();
        }
    }

    /// The capture control: key caps in a frame that takes the focus on click.
    fn capture_ui(&mut self, ui: &mut Ui, os: Os) {
        let recording = self.is_recording();
        let paused = self.focused && self.recorder.is_paused();
        let palette = theme::palette(ui);
        let stroke = if recording {
            Stroke::new(RECORDING_STROKE_WIDTH, palette.danger)
        } else {
            Stroke::new(1.0, palette.border)
        };
        let frame = Frame::new()
            .fill(palette.field)
            .stroke(stroke)
            .corner_radius(theme::RADIUS_SMALL)
            .inner_margin(theme::margin(theme::M, theme::S))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.set_min_height(ui.spacing().interact_size.y);
                    match self.recorder.value() {
                        Some(spec) => key_spec_caps(ui, spec, os),
                        None => {
                            let hint = if recording {
                                PRESS_KEYS
                            } else {
                                CLICK_TO_RECORD
                            };
                            ui.label(RichText::new(hint).weak());
                        }
                    }
                    if recording {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(RichText::new(RECORDING).small().color(palette.danger));
                            ui.add_space(theme::S);
                            let size = vec2(RECORDING_DOT_SIZE, RECORDING_DOT_SIZE);
                            let (dot, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().circle_filled(
                                dot.center(),
                                RECORDING_DOT_SIZE / 2.0,
                                palette.danger,
                            );
                        });
                    }
                });
            });

        let response = ui.interact(frame.response.rect, Id::unique(CAPTURE_ID), Sense::click());
        // egui reports `Enter` and `Space` on the focused control as a click.
        if response.clicked() && paused {
            self.recorder.resume();
            ui.ctx().request_repaint();
        }
        if response.clicked() || std::mem::take(&mut self.request_focus) {
            response.request_focus();
        } else if response.clicked_elsewhere() && response.has_focus() {
            response.surrender_focus();
        }
        let focused = response.has_focus();
        if focused != self.focused {
            self.focused = focused;
            self.recorder.reset_input();
            if !focused {
                self.stopped = true;
            }
            ui.ctx().request_repaint();
        }

        let hint = if paused {
            Some(PAUSED_HINT)
        } else if !recording {
            None
        } else if self.recorder.is_alternative_armed() {
            Some(ALTERNATIVE_HINT)
        } else {
            Some(SEQUENCE_HINT)
        };
        if let Some(hint) = hint {
            ui.label(RichText::new(hint).small().weak());
        }
    }

    /// The text field with inline validation.
    fn text_ui(&mut self, ui: &mut Ui) {
        let response = ui.add(
            TextEdit::singleline(&mut self.text)
                .id(Id::unique(TEXT_ID))
                .font(TextStyle::Monospace)
                .hint_text(TEXT_HINT)
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut self.request_focus) {
            response.request_focus();
        }
        if response.changed() {
            self.validate_text();
        }
        if let Some(error) = &self.text_error {
            ui.label(
                RichText::new(error)
                    .small()
                    .color(theme::palette(ui).danger),
            );
        }
    }

    fn validate_text(&mut self) {
        self.text_error = if self.text.trim().is_empty() {
            None
        } else {
            KeySpec::parse(&self.text).err().map(invalid_keys)
        };
    }

    fn enter_text_mode(&mut self) {
        self.text = self.snapshot();
        self.text_error = None;
        self.text_mode = true;
        self.focused = false;
        self.request_focus = true;
    }

    /// Back to recording; stays in text mode while the text is invalid.
    fn leave_text_mode(&mut self) {
        let value = if self.text.trim().is_empty() {
            None
        } else {
            match KeySpec::parse(&self.text) {
                Ok(spec) => Some(spec),
                Err(error) => {
                    self.text_error = Some(invalid_keys(error));
                    return;
                }
            }
        };
        self.recorder.set_value(value);
        self.text_mode = false;
        self.text_error = None;
        self.request_focus = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_initial_keys() {
        let editor = ShortcutEditor::new("ctrl+k, ctrl+c");
        assert_eq!(editor.keys(), Ok("Ctrl + K, Ctrl + C".to_string()));
        assert_eq!(editor.snapshot(), "Ctrl + K, Ctrl + C");
        assert!(!editor.is_recording());
    }

    #[test]
    fn empty_keys_are_an_error() {
        let editor = ShortcutEditor::new("");
        assert!(editor.keys().is_err());
        assert_eq!(editor.snapshot(), "");
    }

    #[test]
    fn invalid_initial_keys_open_as_text() {
        let editor = ShortcutEditor::new("Foo + A");
        assert!(editor.text_mode);
        assert!(editor.text_error.is_some());
        assert!(editor.keys().is_err());
    }

    #[test]
    fn text_mode_round_trip() {
        let mut editor = ShortcutEditor::new("J");
        editor.enter_text_mode();
        assert_eq!(editor.text, "J");
        editor.text = "super + ctrl + right".to_string();
        editor.validate_text();
        assert_eq!(editor.text_error, None);
        assert_eq!(editor.keys(), Ok("Ctrl + Super + →".to_string()));
        editor.leave_text_mode();
        assert!(!editor.text_mode);
        assert_eq!(editor.keys(), Ok("Ctrl + Super + →".to_string()));
    }

    #[test]
    fn invalid_text_stays_in_text_mode() {
        let mut editor = ShortcutEditor::new("J");
        editor.enter_text_mode();
        editor.text = "Ctrl + ".to_string();
        editor.leave_text_mode();
        assert!(editor.text_mode);
        assert!(editor.text_error.is_some());
    }
}
