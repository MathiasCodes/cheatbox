//! Design tokens and the egui theme, as described in `docs/ui-styleguide.adoc`.
//!
//! Depends on egui only, so that it can be copied into other applications.

use egui::{
    Color32, Context, CornerRadius, FontFamily, FontId, Margin, Stroke, Style, TextStyle, Theme,
    ThemePreference, Ui, Visuals, vec2,
};

/// Spacing scale in logical pixels (4 px grid).
pub const XS: f32 = 2.0;
pub const S: f32 = 4.0;
pub const M: f32 = 8.0;
pub const L: f32 = 12.0;
pub const XL: f32 = 16.0;

/// Minimum height of buttons, text fields and list rows.
pub const CONTROL_HEIGHT: f32 = 24.0;
/// Maximum width of the content of modal dialogs.
pub const DIALOG_MAX_WIDTH: f32 = 480.0;

/// Corner radius of controls.
pub const RADIUS_SMALL: u8 = 4;
/// Corner radius of surfaces above other content.
pub const RADIUS_LARGE: u8 = 8;
/// Corner radius of chips; egui clamps it to half the height, which makes a pill.
pub const RADIUS_PILL: u8 = u8::MAX;

const BODY_SIZE: f32 = 14.0;
const MONOSPACE_SIZE: f32 = 13.0;
const SMALL_SIZE: f32 = 12.0;
const SECTION_SIZE: f32 = 14.0;
const GROUP_SIZE: f32 = 12.0;
const HEADING_SIZE: f32 = 18.0;

/// Font family of bold text; installed by `fonts::install`.
pub const BOLD_FAMILY: &str = "bold";
const SECTION_STYLE: &str = "section";
const GROUP_STYLE: &str = "group";

/// Colours by role; see the style guide for their use.
pub struct Palette {
    pub surface: Color32,
    pub field: Color32,
    pub field_hover: Color32,
    pub border: Color32,
    pub text: Color32,
    pub text_muted: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
    pub selection: Color32,
    pub on_selection: Color32,
    pub danger: Color32,
    pub highlight: Color32,
}

pub const DARK: Palette = Palette {
    surface: Color32::from_rgb(0x20, 0x20, 0x20),
    field: Color32::from_rgb(0x2B, 0x2B, 0x2B),
    field_hover: Color32::from_rgb(0x32, 0x32, 0x32),
    border: Color32::from_rgb(0x3D, 0x3D, 0x3D),
    text: Color32::from_rgb(0xE6, 0xE6, 0xE6),
    text_muted: Color32::from_rgb(0xA6, 0xA6, 0xA6),
    accent: Color32::from_rgb(0x2F, 0x6F, 0xB3),
    on_accent: Color32::WHITE,
    selection: Color32::from_rgb(0x2F, 0x6F, 0xB3),
    on_selection: Color32::WHITE,
    danger: Color32::from_rgb(0xFF, 0x8A, 0x80),
    highlight: Color32::from_rgb(0xF0, 0xB0, 0x4A),
};

pub const LIGHT: Palette = Palette {
    surface: Color32::from_rgb(0xF3, 0xF3, 0xF3),
    field: Color32::WHITE,
    field_hover: Color32::from_rgb(0xF9, 0xF9, 0xF9),
    border: Color32::from_rgb(0xC8, 0xC8, 0xC8),
    text: Color32::from_rgb(0x1A, 0x1A, 0x1A),
    text_muted: Color32::from_rgb(0x5E, 0x5E, 0x5E),
    accent: Color32::from_rgb(0x0F, 0x6C, 0xBD),
    on_accent: Color32::WHITE,
    selection: Color32::from_rgb(0xCC, 0xE4, 0xF7),
    on_selection: Color32::from_rgb(0x0A, 0x4A, 0x85),
    danger: Color32::from_rgb(0xC4, 0x2B, 0x1C),
    highlight: Color32::from_rgb(0x99, 0x5C, 0x00),
};

/// The palette of the current light or dark mode.
pub fn palette(ui: &Ui) -> &'static Palette {
    if ui.visuals().dark_mode {
        &DARK
    } else {
        &LIGHT
    }
}

/// Text style of group headings.
pub fn group() -> TextStyle {
    TextStyle::Name(GROUP_STYLE.into())
}

/// Symmetric margin from spacing tokens.
pub fn margin(x: f32, y: f32) -> Margin {
    // Tokens are small whole numbers.
    Margin::symmetric(x as i8, y as i8)
}

/// Writes the tokens into the light and the dark style of `ctx`; the system
/// decides between them, with the light style if it does not report its mode.
pub fn apply(ctx: &Context) {
    ctx.options_mut(|options| options.fallback_theme = Theme::Light);
    ctx.set_theme(ThemePreference::System);
    ctx.style_mut_of(Theme::Dark, |style| apply_to(style, &DARK, Visuals::dark()));
    ctx.style_mut_of(Theme::Light, |style| {
        apply_to(style, &LIGHT, Visuals::light());
    });
}

fn apply_to(style: &mut Style, palette: &Palette, base: Visuals) {
    use FontFamily::{Monospace, Proportional};
    let bold = || FontFamily::Name(BOLD_FAMILY.into());
    style.text_styles = [
        (TextStyle::Small, FontId::new(SMALL_SIZE, Proportional)),
        (TextStyle::Body, FontId::new(BODY_SIZE, Proportional)),
        (TextStyle::Button, FontId::new(BODY_SIZE, Proportional)),
        (TextStyle::Monospace, FontId::new(MONOSPACE_SIZE, Monospace)),
        (TextStyle::Heading, FontId::new(HEADING_SIZE, Proportional)),
        (
            TextStyle::Name(SECTION_STYLE.into()),
            FontId::new(SECTION_SIZE, bold()),
        ),
        (group(), FontId::new(GROUP_SIZE, bold())),
    ]
    .into();

    let spacing = &mut style.spacing;
    spacing.item_spacing = vec2(M, S);
    spacing.button_padding = vec2(M, S);
    spacing.interact_size.y = CONTROL_HEIGHT;
    spacing.window_margin = Margin::same(XL as i8);
    spacing.menu_margin = Margin::same(S as i8);

    // The text cursor only over text fields; over remote desktop connections
    // the inverted Windows text cursor is sometimes not shown at all.
    style.interaction.selectable_labels = false;

    style.visuals = visuals(palette, base);
}

fn visuals(palette: &Palette, mut visuals: Visuals) -> Visuals {
    visuals.panel_fill = palette.surface;
    visuals.window_fill = palette.surface;
    visuals.faint_bg_color = palette.surface;
    visuals.extreme_bg_color = palette.field;
    visuals.text_edit_bg_color = Some(palette.field);
    visuals.code_bg_color = palette.field;
    visuals.window_stroke = Stroke::new(1.0, palette.border);
    visuals.weak_text_color = Some(palette.text_muted);
    // egui uses the selection stroke for selected text and for the outline of a
    // focused text field.
    visuals.selection.bg_fill = palette.selection;
    visuals.selection.stroke = Stroke::new(1.0, palette.on_selection);
    visuals.hyperlink_color = palette.accent;
    visuals.error_fg_color = palette.danger;
    visuals.window_corner_radius = CornerRadius::same(RADIUS_LARGE);
    visuals.menu_corner_radius = CornerRadius::same(RADIUS_LARGE);

    let widgets = &mut visuals.widgets;
    for (state, fill, stroke) in [
        (&mut widgets.noninteractive, palette.surface, palette.border),
        (&mut widgets.inactive, palette.field, palette.border),
        (&mut widgets.hovered, palette.field_hover, palette.accent),
        (&mut widgets.active, palette.field_hover, palette.accent),
        (&mut widgets.open, palette.field_hover, palette.border),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke.color = stroke;
        state.bg_stroke.width = 1.0;
        state.fg_stroke.color = palette.text;
        state.corner_radius = CornerRadius::same(RADIUS_SMALL);
    }
    visuals
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn styles_follow_the_palettes() {
        let ctx = Context::default();
        apply(&ctx);
        for (theme, palette) in [(Theme::Dark, &DARK), (Theme::Light, &LIGHT)] {
            let style = ctx.style_of(theme);
            assert_eq!(style.visuals.panel_fill, palette.surface);
            assert_eq!(style.visuals.text_color(), palette.text);
            assert_eq!(style.visuals.weak_text_color(), palette.text_muted);
            assert_eq!(style.spacing.interact_size.y, CONTROL_HEIGHT);
            assert!(!style.interaction.selectable_labels);
            assert_eq!(style.text_styles[&TextStyle::Body].size, BODY_SIZE);
            assert!(style.text_styles.contains_key(&group()));
        }
        assert_eq!(
            ctx.options(|options| (options.theme_preference, options.fallback_theme)),
            (ThemePreference::System, Theme::Light)
        );
    }
}
