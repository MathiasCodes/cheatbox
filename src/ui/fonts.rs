//! System fonts: the user interface uses the platform's UI and monospace fonts,
//! with egui's built-in fonts as fallback for missing glyphs.

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use egui::{Context, FontData, FontDefinitions, FontFamily};

const UI_FONT: &str = "system-ui";
const MONO_FONT: &str = "system-mono";

/// The system fonts, loaded once and shared by all windows.
struct SystemFonts {
    ui: Option<Arc<FontData>>,
    mono: Option<Arc<FontData>>,
}

/// Installs the system fonts in `ctx`; keeps egui's fonts where none is found.
pub fn install(ctx: &Context) {
    static FONTS: OnceLock<SystemFonts> = OnceLock::new();
    let fonts = FONTS.get_or_init(|| SystemFonts {
        ui: load(&ui_font_candidates()),
        mono: load(&mono_font_candidates()),
    });
    if fonts.ui.is_none() && fonts.mono.is_none() {
        return;
    }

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

/// The first readable font file of `candidates`.
fn load(candidates: &[PathBuf]) -> Option<Arc<FontData>> {
    candidates
        .iter()
        .find_map(|path| std::fs::read(path).ok())
        .map(|bytes| Arc::new(FontData::from_owned(bytes)))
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
