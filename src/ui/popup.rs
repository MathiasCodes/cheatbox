//! The launcher popup: search field, entry list and error area.

use std::path::PathBuf;

use cheatbox::core::{Config, Environment, KeySpec, LoadError, Os, load_dir};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, Frame, Key, Label, Layout, Margin, Modifiers, RichText, ScrollArea, Sense,
    TextEdit, TextStyle, Ui,
};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowLevel};

use super::display::{
    EntryList, EntryRef, KeyToken, Segment, error_line, group_entries, key_tokens, move_selection,
    split_placeholders,
};

/// Wayland app id; KWin reports it as the window's resource class.
#[cfg(target_os = "linux")]
const APP_ID: &str = "cheatbox";
const TITLE: &str = "Cheatbox";
/// Logical size of the popup.
const SIZE: LogicalSize<f64> = LogicalSize::new(720.0, 480.0);
/// Width of the name column.
const NAME_WIDTH: f32 = 260.0;
/// Rows moved by `Page Up` and `Page Down`.
const PAGE_ROWS: isize = 10;
/// Maximum height of the error area.
const ERROR_AREA_HEIGHT: f32 = 72.0;

/// What the application should do after a frame of the popup.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupAction {
    None,
    Close,
}

/// State of the popup.
pub struct Popup {
    data_dir: PathBuf,
    os: Os,
    environments: Vec<Environment>,
    list: EntryList,
    /// Configuration and load errors, formatted for display.
    errors: Vec<String>,
    /// Search text; does not filter yet.
    search: String,
    /// Index into `list.entries`.
    selected: usize,
    focus_search: bool,
    scroll_to_selected: bool,
}

impl Popup {
    /// Loads the data files; `config_error` is shown together with load errors.
    pub fn new(config: &Config, config_error: Option<LoadError>) -> Self {
        let mut popup = Popup {
            data_dir: config.data_dir.clone(),
            os: Os::current(),
            environments: Vec::new(),
            list: EntryList::default(),
            errors: Vec::new(),
            search: String::new(),
            selected: 0,
            focus_search: true,
            scroll_to_selected: false,
        };
        popup.load(config_error);
        popup
    }

    /// (Re)loads all data files and resets the selection.
    fn load(&mut self, config_error: Option<LoadError>) {
        let mut errors: Vec<LoadError> = config_error.into_iter().collect();
        match load_dir(&self.data_dir) {
            Ok(result) => {
                self.environments = result.environments;
                errors.extend(result.errors);
            }
            Err(err) => {
                self.environments.clear();
                errors.push(LoadError {
                    path: err.path,
                    line: None,
                    message: format!("cannot read data directory: {}", err.source),
                });
            }
        }
        self.list = group_entries(&self.environments, self.os);
        self.errors = errors
            .iter()
            .map(|error| error_line(error, &self.data_dir))
            .collect();
        self.selected = 0;
    }

    /// Window attributes: borderless, fixed size, above other windows, initially
    /// hidden (shown after the first frame), centred on the primary monitor if known.
    pub fn window_attributes(event_loop: &ActiveEventLoop) -> WindowAttributes {
        let mut attributes = Window::default_attributes()
            .with_title(TITLE)
            .with_inner_size(SIZE)
            .with_resizable(false)
            .with_decorations(false)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_visible(false);
        if let Some(monitor) = event_loop.primary_monitor() {
            let window: PhysicalSize<u32> = SIZE.to_physical(monitor.scale_factor());
            let position = centre(monitor.position(), monitor.size(), window);
            attributes = attributes.with_position(position);
        }
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland as _;
            attributes = attributes.with_name(APP_ID, APP_ID);
        }
        attributes
    }

    /// Builds one frame.
    pub fn ui(&mut self, ui: &mut Ui) -> PopupAction {
        // Navigation keys are consumed before the search field sees them.
        let (escape, delta) = ui.input_mut(|input| {
            let mut count = |key| input.count_and_consume_key(Modifiers::NONE, key) as isize;
            let escape = count(Key::Escape) > 0;
            let delta = count(Key::ArrowDown) - count(Key::ArrowUp)
                + PAGE_ROWS * (count(Key::PageDown) - count(Key::PageUp));
            (escape, delta)
        });
        if escape {
            return PopupAction::Close;
        }
        if delta != 0 {
            self.selected = move_selection(self.selected, delta, self.list.entries.len());
            self.scroll_to_selected = true;
        }

        egui::Panel::top("search").show(ui, |ui| {
            ui.add_space(4.0);
            let response = ui.add(
                TextEdit::singleline(&mut self.search)
                    .hint_text("Search")
                    .desired_width(f32::INFINITY),
            );
            if std::mem::take(&mut self.focus_search) {
                response.request_focus();
            }
            ui.add_space(2.0);
        });

        if !self.errors.is_empty() {
            egui::Panel::bottom("errors").show(ui, |ui| {
                ScrollArea::vertical()
                    .max_height(ERROR_AREA_HEIGHT)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        let color = ui.visuals().error_fg_color;
                        for line in &self.errors {
                            ui.label(RichText::new(line).small().color(color));
                        }
                    });
            });
        }

        egui::CentralPanel::default_margins().show(ui, |ui| {
            ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| self.entry_list(ui));
        });
        self.scroll_to_selected = false;
        PopupAction::None
    }

    fn entry_list(&mut self, ui: &mut Ui) {
        if self.list.entries.is_empty() {
            ui.label(RichText::new("No entries").weak());
            return;
        }
        ui.spacing_mut().item_spacing.y = 2.0;
        for group in &self.list.groups {
            let environment = &self.environments[group.environment];
            let header = match &group.category {
                Some(category) => format!("{} · {category}", environment.name),
                None => environment.name.clone(),
            };
            ui.add_space(6.0);
            ui.label(RichText::new(header).small().weak());
            for index in group.entries.clone() {
                let selected = index == self.selected;
                let response = entry_row(
                    ui,
                    &self.environments,
                    self.list.entries[index],
                    selected,
                    self.os,
                );
                if response.clicked() {
                    self.selected = index;
                    self.focus_search = true;
                }
                if selected && self.scroll_to_selected {
                    response.scroll_to_me(None);
                }
            }
        }
    }
}

/// One row: name, then key caps or the command.
fn entry_row(
    ui: &mut Ui,
    environments: &[Environment],
    entry: EntryRef,
    selected: bool,
    os: Os,
) -> egui::Response {
    let fill = if selected {
        ui.visuals().selection.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    Frame::new()
        .fill(fill)
        .corner_radius(4)
        .inner_margin(Margin::symmetric(6, 3))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let height = ui.spacing().interact_size.y;
                let name = match entry {
                    EntryRef::Shortcut { environment, index } => {
                        &environments[environment].shortcuts[index].name
                    }
                    EntryRef::Command { environment, index } => {
                        &environments[environment].commands[index].name
                    }
                };
                ui.allocate_ui_with_layout(
                    egui::vec2(NAME_WIDTH, height),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_width(NAME_WIDTH);
                        ui.add(Label::new(name.as_str()).truncate());
                    },
                );
                match entry {
                    EntryRef::Shortcut { environment, index } => {
                        let keys = &environments[environment].shortcuts[index].keys;
                        key_caps(ui, keys, os);
                    }
                    EntryRef::Command { environment, index } => {
                        command_text(ui, &environments[environment].commands[index].command);
                    }
                }
            });
        })
        .response
        .interact(Sense::click())
}

/// Keys as key caps with plain-text separators; unparsable keys as plain text.
fn key_caps(ui: &mut Ui, keys: &str, os: Os) {
    let Ok(spec) = KeySpec::parse(keys) else {
        ui.add(Label::new(RichText::new(keys).monospace()).truncate());
        return;
    };
    ui.spacing_mut().item_spacing.x = 0.0;
    let visuals = ui.visuals().clone();
    for token in key_tokens(&spec, os) {
        match token {
            KeyToken::Cap(label) => {
                Frame::new()
                    .fill(visuals.extreme_bg_color)
                    .stroke(visuals.widgets.noninteractive.bg_stroke)
                    .corner_radius(3)
                    .inner_margin(Margin::symmetric(5, 0))
                    .show(ui, |ui| {
                        ui.label(RichText::new(label).monospace());
                    });
            }
            KeyToken::Separator(separator) => {
                ui.label(RichText::new(separator).monospace().weak());
            }
        }
    }
}

/// A command in monospace with highlighted placeholders.
fn command_text(ui: &mut Ui, command: &str) {
    let font_id = TextStyle::Monospace.resolve(ui.style());
    let text_color = ui.visuals().text_color();
    let placeholder_color = ui.visuals().warn_fg_color;
    let mut job = LayoutJob::default();
    for segment in split_placeholders(command) {
        let (text, color) = match segment {
            Segment::Text(text) => (text, text_color),
            Segment::Placeholder(text) => (text, placeholder_color),
        };
        job.append(text, 0.0, TextFormat::simple(font_id.clone(), color));
    }
    ui.add(Label::new(job).truncate());
}

/// Position that centres a window of `window` size on a monitor.
fn centre(
    monitor_position: PhysicalPosition<i32>,
    monitor_size: PhysicalSize<u32>,
    window: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    let offset = |monitor: u32, window: u32| (i64::from(monitor) - i64::from(window)) / 2;
    let x = i64::from(monitor_position.x) + offset(monitor_size.width, window.width);
    let y = i64::from(monitor_position.y) + offset(monitor_size.height, window.height);
    // Monitor coordinates fit into i32, so the centre does as well.
    PhysicalPosition::new(
        i32::try_from(x).unwrap_or(monitor_position.x),
        i32::try_from(y).unwrap_or(monitor_position.y),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centres_on_monitor() {
        let position = centre(
            PhysicalPosition::new(1920, 0),
            PhysicalSize::new(1920, 1080),
            PhysicalSize::new(720, 480),
        );
        assert_eq!(position, PhysicalPosition::new(1920 + 600, 300));
    }

    #[test]
    fn larger_window_starts_before_monitor() {
        let position = centre(
            PhysicalPosition::new(0, 0),
            PhysicalSize::new(600, 400),
            PhysicalSize::new(720, 480),
        );
        assert_eq!(position, PhysicalPosition::new(-60, -40));
    }
}
