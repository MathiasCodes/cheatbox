//! Reusable widgets, as described in `docs/ui-styleguide.md`.
//!
//! Depends on egui and the theme module only, so that it can be copied into
//! other applications together with it.

use egui::{
    Button, Color32, CompletionPopup, Context, CornerRadius, Frame, Id, Key, Label, Layout, Margin,
    Modal, Modifiers, Response, RichText, Sense, Shape, Stroke, Suggestion, TextEdit, TextStyle,
    Ui, epaint::RectShape,
};

use super::theme;

const CANCEL: &str = "Cancel";
/// Starts every error in a status line or message area.
const ERROR_PREFIX: &str = "Error:";

/// The button of the main action of a window or dialog.
pub fn primary_button(ui: &Ui, text: &str) -> Button<'static> {
    let palette = theme::palette(ui);
    Button::new(RichText::new(text).color(palette.on_accent)).fill(palette.accent)
}

/// The button of an action that destroys data or discards changes.
pub fn danger_button(ui: &Ui, text: &str) -> Button<'static> {
    Button::new(RichText::new(text).color(theme::palette(ui).danger))
}

/// A form field with its label above the control and, below it, the error or
/// else the hint, if any. `add_control` gets the id of the label, for
/// `labelled_by`.
pub fn form_field<R>(
    ui: &mut Ui,
    label: &str,
    hint: Option<&str>,
    error: Option<&str>,
    add_control: impl FnOnce(&mut Ui, Id) -> R,
) -> R {
    ui.add_space(theme::L);
    let label = ui.label(label);
    let result = add_control(ui, label.id);
    if let Some(error) = error {
        ui.label(
            RichText::new(error)
                .small()
                .color(theme::palette(ui).danger),
        );
    } else if let Some(hint) = hint {
        ui.label(RichText::new(hint).small().weak());
    }
    result
}

/// The result of [`suggestion_field`].
pub struct SuggestionField {
    pub response: Response,
    /// Whether the list of suggestions is open. egui does not count it as an
    /// open popup, so a window that handles `Esc` itself must check this.
    pub is_open: bool,
}

/// A single-line text field that offers the `choices` matching its text,
/// compared case-insensitively. The list opens while typing and with `↓`;
/// a text equal to a choice shows no list until `↓` is pressed.
pub fn suggestion_field(
    ui: &mut Ui,
    id: Id,
    value: &mut String,
    choices: &[&str],
    hint: &str,
) -> SuggestionField {
    // Whether `↓` asked for all choices; reset when the field loses the focus.
    let show_all_id = id.with("show_all");
    let focused = ui.memory(|memory| memory.has_focus(id));
    let mut show_all = focused && ui.data(|data| data.get_temp(show_all_id).unwrap_or(false));
    if focused && ui.input(|input| input.key_pressed(Key::ArrowDown)) {
        show_all = true;
    }

    let text_edit = TextEdit::singleline(value)
        .hint_text(hint)
        .desired_width(f32::INFINITY);
    let output = CompletionPopup::new(id)
        // The whole text is one word.
        .word_boundary(|_| false)
        .show(ui, text_edit, |query| {
            suggestions(choices, query.text, show_all)
        });
    let response = output.text_edit.response.response;
    if output.accepted.is_some() || response.changed() {
        show_all = false;
    }
    let keep_show_all = show_all && response.has_focus();
    ui.data_mut(|data| data.insert_temp(show_all_id, keep_show_all));
    SuggestionField {
        response,
        is_open: output.is_open,
    }
}

/// The choices offered for `text`: all of them if `show_all`, else those that
/// contain it, unless it equals one of them.
fn suggestions(choices: &[&str], text: &str, show_all: bool) -> Vec<Suggestion> {
    let text = text.trim().to_lowercase();
    let exact = choices.iter().any(|choice| choice.to_lowercase() == text);
    if !show_all && (text.is_empty() || exact) {
        return Vec::new();
    }
    choices
        .iter()
        .filter(|choice| show_all || choice.to_lowercase().contains(&text))
        .map(|choice| Suggestion::new(*choice))
        .collect()
}

/// An error in a message area: in the danger colour and with the error prefix,
/// so that it is recognisable without colour.
pub fn error_message(ui: &mut Ui, message: &str) {
    ui.label(RichText::new(format!("{ERROR_PREFIX} {message}")).color(theme::palette(ui).danger));
}

/// A muted text centred in the remaining area, saying why it is empty.
pub fn empty_state(ui: &mut Ui, text: &str) {
    ui.centered_and_justified(|ui| {
        ui.label(RichText::new(text).weak());
    });
}

/// A pill for an active filter or context.
pub fn chip(ui: &mut Ui, text: &str) -> Response {
    let palette = theme::palette(ui);
    Frame::new()
        .fill(palette.accent)
        .corner_radius(theme::RADIUS_PILL)
        .inner_margin(chip_margin())
        .show(ui, |ui| {
            ui.label(RichText::new(text).color(palette.on_accent));
        })
        .response
}

/// The width of a [`chip`] with `text`, for deciding how many chips fit.
pub fn chip_width(ui: &Ui, text: &str) -> f32 {
    let font = TextStyle::Body.resolve(ui.style());
    let text_width = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER)
        .size()
        .x;
    text_width + chip_margin().sum().x
}

fn chip_margin() -> Margin {
    theme::margin(theme::M, theme::XS)
}

/// One key of a keyboard shortcut; keeps its colours in a selected row.
pub fn key_cap(ui: &mut Ui, label: &str) {
    let palette = theme::palette(ui);
    Frame::new()
        .fill(palette.field)
        .stroke(Stroke::new(1.0, palette.border))
        .corner_radius(CornerRadius::same(theme::RADIUS_SMALL))
        .inner_margin(theme::margin(theme::S, theme::XS))
        .show(ui, |ui| {
            ui.label(RichText::new(label).monospace().color(palette.text));
        });
}

/// A separator between key caps, such as `+`.
pub fn key_separator(ui: &mut Ui, separator: &str) {
    ui.label(RichText::new(separator).monospace().weak());
}

/// A clickable list row of the full width; all text of a selected row is in
/// the selection's text colour.
pub fn list_row(ui: &mut Ui, selected: bool, add_contents: impl FnOnce(&mut Ui)) -> Response {
    let palette = theme::palette(ui);
    // The fill depends on the hover state, known only after the contents.
    let background = ui.painter().add(Shape::Noop);
    let frame = Frame::new()
        .inner_margin(theme::margin(theme::M, theme::S))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if selected {
                let visuals = ui.visuals_mut();
                visuals.override_text_color = Some(palette.on_selection);
                visuals.weak_text_color = Some(palette.on_selection);
            }
            add_contents(ui);
        });
    let response = frame.response.interact(Sense::click());
    let fill = if selected {
        palette.selection
    } else if response.hovered() {
        palette.field_hover
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().set(
        background,
        RectShape::filled(response.rect, CornerRadius::same(theme::RADIUS_SMALL), fill),
    );
    response
}

/// The heading of a group in a list, lined up with the text of the rows.
pub fn group_heading(ui: &mut Ui, text: &str) {
    ui.horizontal(|ui| {
        ui.add_space(theme::M);
        ui.add(Label::new(RichText::new(text).text_style(theme::group())).truncate());
    });
}

/// A modal question before a destructive action: `Some(true)` when the danger
/// button `confirm` is clicked, `Some(false)` when cancelled with the "Cancel"
/// button, `Esc`, `Enter` or a click outside, `None` while open.
pub fn confirmation(ctx: &Context, id: Id, question: &str, confirm: &str) -> Option<bool> {
    let mut answer = None;
    // egui's default is the popup frame, whose margin is that of menus.
    let frame = Frame::popup(&ctx.global_style()).inner_margin(theme::margin(theme::XL, theme::L));
    let modal = Modal::new(id).frame(frame).show(ctx, |ui| {
        ui.set_max_width(theme::DIALOG_MAX_WIDTH);
        // `Enter` would click a focused button; here it only cancels.
        if ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter)) {
            answer = Some(false);
        }
        ui.label(question);
        ui.add_space(theme::M);
        ui.with_layout(Layout::right_to_left(egui::Align::Min), |ui| {
            if ui.button(CANCEL).clicked() {
                answer = Some(false);
            }
            if ui.add(danger_button(ui, confirm)).clicked() {
                answer = Some(true);
            }
        });
    });
    if modal.should_close() && answer.is_none() {
        answer = Some(false);
    }
    answer
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inserts(suggestions: &[Suggestion]) -> Vec<&str> {
        suggestions
            .iter()
            .map(|suggestion| suggestion.insert.as_str())
            .collect()
    }

    #[test]
    fn arrow_down_opens_focused_environment_and_category_suggestions() {
        for (name, choices) in [
            ("environment", &["Firefox", "Git"][..]),
            ("category", &["Navigation", "Editing"][..]),
        ] {
            let ctx = Context::default();
            let id = Id::unique(name);
            let mut value = String::new();

            let first = ctx.run_ui(Default::default(), |ui| {
                let field = suggestion_field(ui, id, &mut value, choices, "Existing or new");
                assert!(!field.is_open, "{name} should start closed");
                field.response.request_focus();
            });
            first.drop_without_applying_deltas();
            assert!(
                ctx.memory(|memory| memory.has_focus(id)),
                "{name} has focus"
            );

            let input = egui::RawInput {
                events: vec![egui::Event::Key {
                    key: Key::ArrowDown,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::NONE,
                }],
                ..Default::default()
            };
            let second = ctx.run_ui(input, |ui| {
                let field = suggestion_field(ui, id, &mut value, choices, "Existing or new");
                assert!(field.response.has_focus(), "{name} keeps focus");
                assert!(field.is_open, "{name} suggestions open on ArrowDown");
            });
            second.drop_without_applying_deltas();
            assert_eq!(
                ctx.data(|data| data.get_temp::<bool>(id.with("show_all"))),
                Some(true),
                "{name} remembers that ArrowDown requested all choices"
            );
        }
    }

    #[test]
    fn suggestions_contain_the_text() {
        let choices = ["Firefox", "Git", "Visual Studio Code"];
        assert_eq!(
            inserts(&suggestions(&choices, "i", false)),
            ["Firefox", "Git", "Visual Studio Code"]
        );
        assert_eq!(inserts(&suggestions(&choices, " FIRE", false)), ["Firefox"]);
        assert!(suggestions(&choices, "zsh", false).is_empty());
    }

    #[test]
    fn empty_or_chosen_text_needs_show_all() {
        let choices = ["Firefox", "Git"];
        assert!(suggestions(&choices, "", false).is_empty());
        assert!(suggestions(&choices, "git", false).is_empty());
        assert_eq!(
            inserts(&suggestions(&choices, "", true)),
            ["Firefox", "Git"]
        );
        assert_eq!(
            inserts(&suggestions(&choices, "git", true)),
            ["Firefox", "Git"]
        );
    }
}
