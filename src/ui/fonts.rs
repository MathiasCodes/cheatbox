//! System fonts: the user interface uses the platform's UI, bold and monospace
//! fonts, with egui's built-in fonts as fallback for missing glyphs.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use egui::{Context, FontData, FontDefinitions, FontFamily};

use super::theme::BOLD_FAMILY;

const UI_FONT: &str = "system-ui";
const BOLD_FONT: &str = "system-bold";
const MONO_FONT: &str = "system-mono";

/// The system fonts, loaded once and shared by all windows.
struct SystemFonts {
    ui: Option<Arc<FontData>>,
    bold: Option<Arc<FontData>>,
    mono: Option<Arc<FontData>>,
}

/// Installs the system fonts in `ctx`; keeps egui's fonts where none is found.
/// The bold family always exists; without a bold font it is the regular one.
pub fn install(ctx: &Context) {
    static FONTS: OnceLock<SystemFonts> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| SystemFonts {
        ui: load(&ui_font_candidates()),
        bold: load(&bold_font_candidates()),
        mono: load(&mono_font_candidates()),
    });

    let mut definitions = FontDefinitions::default();
    if let Some(ui) = &fonts.ui {
        definitions
            .font_data
            .insert(UI_FONT.to_owned(), Arc::clone(ui));
        prepend(&mut definitions, FontFamily::Proportional, UI_FONT);
    }
    if let Some(mono) = &fonts.mono {
        definitions
            .font_data
            .insert(MONO_FONT.to_owned(), Arc::clone(mono));
        prepend(&mut definitions, FontFamily::Monospace, MONO_FONT);
    }
    let regular = definitions.families[&FontFamily::Proportional].clone();
    let bold = FontFamily::Name(BOLD_FAMILY.into());
    definitions.families.insert(bold.clone(), regular);
    if let Some(font) = &fonts.bold {
        definitions
            .font_data
            .insert(BOLD_FONT.to_owned(), Arc::clone(font));
        prepend(&mut definitions, bold, BOLD_FONT);
    }
    ctx.set_fonts(definitions);
}

/// Puts `font` first in the fallback chain of `family`.
fn prepend(definitions: &mut FontDefinitions, family: FontFamily, font: &str) {
    definitions
        .families
        .entry(family)
        .or_default()
        .insert(0, font.to_owned());
}

/// The first readable font file of `candidates`. A file that is not a font is
/// skipped, because egui panics on it when it lays out the first text.
fn load(candidates: &[PathBuf]) -> Option<Arc<FontData>> {
    candidates
        .iter()
        .filter_map(|path| std::fs::read(path).ok())
        .find(|bytes| is_font(bytes))
        .map(|bytes| Arc::new(FontData::from_owned(bytes)))
}

/// Whether egui can load `bytes` as a font; the same check egui makes.
fn is_font(bytes: &[u8]) -> bool {
    skrifa::FontRef::from_index(bytes, 0).is_ok()
}

#[cfg(windows)]
fn windows_fonts(files: &[&str]) -> Vec<PathBuf> {
    let dir = std::env::var_os("WINDIR")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("Fonts");
    files.iter().map(|file| dir.join(file)).collect()
}

/// Segoe UI, the Windows UI font.
#[cfg(windows)]
fn ui_font_candidates() -> Vec<PathBuf> {
    windows_fonts(&["segoeui.ttf"])
}

/// Segoe UI Semibold, else Segoe UI Bold.
#[cfg(windows)]
fn bold_font_candidates() -> Vec<PathBuf> {
    windows_fonts(&["seguisb.ttf", "segoeuib.ttf"])
}

/// Cascadia Mono (Windows 11), else Consolas.
#[cfg(windows)]
fn mono_font_candidates() -> Vec<PathBuf> {
    windows_fonts(&["CascadiaMono.ttf", "consola.ttf"])
}

/// The desktop's sans-serif font as configured in fontconfig (on KDE the
/// general font, usually Noto Sans).
#[cfg(not(windows))]
fn ui_font_candidates() -> Vec<PathBuf> {
    fontconfig_match("sans-serif").into_iter().collect()
}

/// The bold variant of the desktop's sans-serif font.
#[cfg(not(windows))]
fn bold_font_candidates() -> Vec<PathBuf> {
    fontconfig_match("sans-serif:bold").into_iter().collect()
}

/// The desktop's monospace font as configured in fontconfig.
#[cfg(not(windows))]
fn mono_font_candidates() -> Vec<PathBuf> {
    fontconfig_match("monospace").into_iter().collect()
}

/// The file of the font fontconfig chooses for `pattern`, via `fc-match`.
#[cfg(not(windows))]
fn fontconfig_match(pattern: &str) -> Option<PathBuf> {
    let output = std::process::Command::new("fc-match")
        .args(["--format=%{file}", pattern])
        .output()
        .ok()?;
    let path = String::from_utf8(output.stdout).ok()?;
    let path = path.trim();
    (output.status.success() && !path.is_empty()).then(|| PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn egui_fonts_are_fonts() {
        let definitions = FontDefinitions::default();
        assert!(
            definitions
                .font_data
                .values()
                .all(|font| is_font(font.bytes()))
        );
    }

    #[test]
    fn other_data_is_not_a_font() {
        assert!(!is_font(b"not a font"));
        assert!(!is_font(&[]));
    }
}
