//! The launcher popup: context chip, search field, entry list and error area.

use std::path::PathBuf;

use cheatbox::core::{
    Config, EntryKind, Environment, KeySpec, LoadError, Os, Query, Searcher, load_dir,
};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, CornerRadius, Frame, Key, Label, Layout, Modifiers, RichText, ScrollArea,
    Sense, Stroke, StrokeKind, TextEdit, TextStyle, Ui,
};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowLevel};

use super::display::{
    EntryList, EntryRef, KeyToken, Segment, copy_text, entry_location, entry_name, error_line,
    group_entries, key_tokens, move_selection, search_entries, split_placeholders,
};
use super::edit_window::EditRequest;
use super::theme;

const TITLE: &str = "Cheatbox";
/// Logical size of the popup.
const SIZE: LogicalSize<f64> = LogicalSize::new(720.0, 480.0);
/// Width of the name column.
const NAME_WIDTH: f32 = 260.0;
/// Width of the environment and category column in the search results.
const LOCATION_WIDTH: f32 = 150.0;
/// Rows moved by `Page Up` and `Page Down`.
const PAGE_ROWS: isize = 10;
/// Maximum height of the error area.
const ERROR_AREA_HEIGHT: f32 = 72.0;

/// What the application should do after a frame of the popup.
pub enum PopupAction {
    None,
    Hide,
    /// Open the edit window.
    Edit(Box<EditRequest>),
}

/// State of the popup.
pub struct Popup {
    data_dir: PathBuf,
    os: Os,
    environments: Vec<Environment>,
    /// Entries without search term, grouped; restricted to the context, if any.
    list: EntryList,
    /// Entries shown: `list.entries` without search term, else the ranked matches.
    shown: Vec<EntryRef>,
    /// Errors of the configuration and the platform (hotkey, request server).
    fixed_errors: Vec<String>,
    /// Errors of the last load of the data files.
    load_errors: Vec<String>,
    /// Error of the last action, for example copying to the clipboard.
    action_error: Option<String>,
    search: String,
    query: Query,
    searcher: Searcher,
    /// Index into `environments` of the environment the list is restricted to.
    context: Option<usize>,
    /// Index into `shown`.
    selected: usize,
    focus_search: bool,
    scroll_to_selected: bool,
    /// Created on first use and kept for the lifetime of the process.
    clipboard: Option<arboard::Clipboard>,
}

impl Popup {
    /// Loads the data files; `config_error` is shown together with load errors.
    pub fn new(config: &Config, config_error: Option<LoadError>) -> Self {
        let mut popup = Popup {
            data_dir: config.data_dir.clone(),
            os: Os::current(),
            environments: Vec::new(),
            list: EntryList::default(),
            shown: Vec::new(),
            fixed_errors: Vec::new(),
            load_errors: Vec::new(),
            action_error: None,
            search: String::new(),
            query: Query::new(""),
            searcher: Searcher::default(),
            context: None,
            selected: 0,
            focus_search: true,
            scroll_to_selected: false,
            clipboard: None,
        };
        popup.fixed_errors = config_error
            .iter()
            .map(|error| error_line(error, &popup.data_dir))
            .collect();
        popup.load();
        popup
    }

    /// Adds an error of the platform integration to the error area.
    pub fn add_platform_error(&mut self, error: String) {
        self.fixed_errors.push(error);
    }

    /// Prepares the popup after it was shown: reloads the data files, clears the
    /// search and restricts the list to the environment that detects `context`.
    pub fn activate(&mut self, context: Option<&str>) {
        self.load();
        self.reset();
        self.context = context.and_then(|application| {
            self.environments
                .iter()
                .position(|environment| environment.detects(self.os, application))
        });
        self.refresh();
    }

    /// Clears the search, the context and the selection, so the popup opens
    /// without stale content.
    pub fn reset(&mut self) {
        self.search.clear();
        self.query = Query::new("");
        self.context = None;
        self.action_error = None;
        self.refresh();
        self.selected = 0;
        self.scroll_to_selected = true;
        self.focus_search = true;
    }

    /// Puts the keyboard focus into the search field on the next frame.
    pub fn focus_search(&mut self) {
        self.focus_search = true;
    }

    /// (Re)loads all data files.
    fn load(&mut self) {
        match load_dir(&self.data_dir) {
            Ok(result) => {
                self.environments = result.environments;
                self.load_errors = result
                    .errors
                    .iter()
                    .map(|error| error_line(error, &self.data_dir))
                    .collect();
            }
            Err(err) => {
                self.environments.clear();
                let error = LoadError {
                    path: err.path,
                    line: None,
                    message: format!("cannot read data directory: {}", err.source),
                };
                self.load_errors = vec![error_line(&error, &self.data_dir)];
            }
        }
        self.context = None;
        self.refresh();
    }

    /// Rebuilds the shown entries from data, context and search; keeps the
    /// selection within the list.
    fn refresh(&mut self) {
        self.list = group_entries(&self.environments, self.os, self.context);
        self.shown = if self.query.is_empty() {
            self.list.entries.clone()
        } else {
            search_entries(
                &self.environments,
                &self.list.entries,
                &self.query,
                &mut self.searcher,
                self.os,
            )
        };
        self.selected = move_selection(self.selected, 0, self.shown.len());
    }

    /// The selected entry: environment index, kind and index in its list.
    fn selected_entry(&self) -> Option<(usize, EntryKind, usize)> {
        match *self.shown.get(self.selected)? {
            EntryRef::Shortcut { environment, index } => {
                Some((environment, EntryKind::Shortcut, index))
            }
            EntryRef::Command { environment, index } => {
                Some((environment, EntryKind::Command, index))
            }
        }
    }

    /// Request to edit the selected entry.
    fn edit_request(&self) -> Option<EditRequest> {
        let entry = self.selected_entry()?;
        Some(EditRequest {
            data_dir: self.data_dir.clone(),
            environments: self.environments.clone(),
            entry: Some(entry),
            environment: Some(entry.0),
            kind: entry.1,
        })
    }

    /// Request for a new entry in the current context: the environment of the
    /// context chip, else that of the selected entry; the kind of the selected
    /// entry, else a shortcut.
    fn new_entry_request(&self) -> EditRequest {
        let selected = self.selected_entry();
        EditRequest {
            data_dir: self.data_dir.clone(),
            environments: self.environments.clone(),
            entry: None,
            environment: self
                .context
                .or(selected.map(|(environment, _, _)| environment)),
            kind: selected.map_or(EntryKind::Shortcut, |(_, kind, _)| kind),
        }
    }

    /// Copies the selected entry to the clipboard.
    fn copy_selected(&mut self) -> Result<(), String> {
        let Some(&entry) = self.shown.get(self.selected) else {
            return Err("nothing selected".to_string());
        };
        let text = copy_text(&self.environments, entry, self.os);
        let clipboard = match &mut self.clipboard {
            Some(clipboard) => clipboard,
            None => self.clipboard.insert(
                arboard::Clipboard::new()
                    .map_err(|error| format!("cannot open the clipboard: {error}"))?,
            ),
        };
        clipboard
            .set_text(text)
            .map_err(|error| format!("cannot copy to the clipboard: {error}"))
    }

    /// Window attributes: borderless, fixed size, above other windows, not in the
    /// task bar, initially hidden (shown after the first frame), centred on the
    /// primary monitor if known.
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
            attributes = attributes.with_name(crate::platform::APP_ID, crate::platform::APP_ID);
        }
        #[cfg(windows)]
        {
            use winit::platform::windows::WindowAttributesExtWindows as _;
            attributes = attributes.with_skip_taskbar(true);
        }
        attributes
    }

    /// Builds one frame.
    pub fn ui(&mut self, ui: &mut Ui) -> PopupAction {
        // Keys with a popup-wide meaning are consumed before the search field sees them.
        let remove_context = self.context.is_some() && self.search.is_empty();
        let (escape, enter, backspace, delta) = ui.input_mut(|input| {
            let mut count = |key| input.count_and_consume_key(Modifiers::NONE, key) as isize;
            let escape = count(Key::Escape) > 0;
            let enter = count(Key::Enter) > 0;
            let backspace = remove_context && count(Key::Backspace) > 0;
            let delta = count(Key::ArrowDown) - count(Key::ArrowUp)
                + PAGE_ROWS * (count(Key::PageDown) - count(Key::PageUp));
            (escape, enter, backspace, delta)
        });
        if escape {
            return PopupAction::Hide;
        }
        let (edit, new) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::COMMAND, Key::E),
                input.consume_key(Modifiers::COMMAND, Key::N),
            )
        });
        if new {
            return PopupAction::Edit(Box::new(self.new_entry_request()));
        }
        if edit {
            match self.edit_request() {
                Some(request) => return PopupAction::Edit(Box::new(request)),
                None => self.action_error = Some("nothing selected".to_string()),
            }
        }
        if enter {
            match self.copy_selected() {
                Ok(()) => return PopupAction::Hide,
                Err(error) => self.action_error = Some(error),
            }
        }
        if backspace {
            self.context = None;
            self.refresh();
        }
        if delta != 0 {
            self.selected = move_selection(self.selected, delta, self.shown.len());
            self.scroll_to_selected = true;
        }

        let window_rect = ui.max_rect();
        let panel_frame = Frame::new()
            .fill(ui.visuals().panel_fill)
            .inner_margin(theme::margin(theme::M, theme::M));
        egui::Panel::top("search")
            .frame(panel_frame)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(context) = self.context {
                        context_chip(ui, &self.environments[context].name);
                    }
                    let response = ui.add(
                        TextEdit::singleline(&mut self.search)
                            .hint_text("Search")
                            .desired_width(f32::INFINITY),
                    );
                    if response.changed() {
                        self.query = Query::new(&self.search);
                        self.selected = 0;
                        self.refresh();
                        self.scroll_to_selected = true;
                    }
                    if std::mem::take(&mut self.focus_search) {
                        response.request_focus();
                    }
                });
            });

        let errors: Vec<&String> = self
            .fixed_errors
            .iter()
            .chain(&self.load_errors)
            .chain(&self.action_error)
            .collect();
        if !errors.is_empty() {
            egui::Panel::bottom("errors")
                .frame(panel_frame)
                .show(ui, |ui| {
                    ScrollArea::vertical()
                        .max_height(ERROR_AREA_HEIGHT)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            let color = ui.visuals().error_fg_color;
                            for line in errors {
                                ui.label(RichText::new(line).small().color(color));
                            }
                        });
                });
        }

        egui::CentralPanel::default_margins()
            .frame(panel_frame)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.query.is_empty() {
                            self.grouped_list(ui);
                        } else {
                            self.result_list(ui);
                        }
                    });
            });
        // The window is borderless; its edge separates it from what is behind it.
        ui.painter().rect_stroke(
            window_rect,
            0.0,
            Stroke::new(1.0, theme::palette(ui).border),
            StrokeKind::Inside,
        );
        self.scroll_to_selected = false;
        PopupAction::None
    }

    /// The entries without search term, under muted group headings.
    fn grouped_list(&mut self, ui: &mut Ui) {
        if self.shown.is_empty() {
            ui.label(RichText::new("No entries").weak());
            return;
        }
        ui.spacing_mut().item_spacing.y = theme::XS;
        for group_index in 0..self.list.groups.len() {
            let group = &self.list.groups[group_index];
            let environment = &self.environments[group.environment];
            let header = match &group.category {
                Some(category) => format!("{} · {category}", environment.name),
                None => environment.name.clone(),
            };
            let entries = group.entries.clone();
            if group_index > 0 {
                ui.add_space(theme::L);
            }
            ui.horizontal(|ui| {
                ui.add_space(theme::M);
                ui.label(RichText::new(header).text_style(theme::group()));
            });
            for index in entries {
                self.row(ui, index, false);
            }
        }
    }

    /// The ranked search results, each with its environment and category.
    fn result_list(&mut self, ui: &mut Ui) {
        if self.shown.is_empty() {
            ui.label(RichText::new("No matches").weak());
            return;
        }
        ui.spacing_mut().item_spacing.y = theme::XS;
        for index in 0..self.shown.len() {
            self.row(ui, index, true);
        }
    }

    /// The row of `shown[index]`; clicking selects it.
    fn row(&mut self, ui: &mut Ui, index: usize, with_location: bool) {
        let selected = index == self.selected;
        let entry = self.shown[index];
        let location = with_location.then(|| entry_location(&self.environments, entry));
        let response = entry_row(
            ui,
            &self.environments,
            entry,
            selected,
            location.as_deref(),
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

/// The active context in front of the search field.
fn context_chip(ui: &mut Ui, name: &str) {
    let palette = theme::palette(ui);
    Frame::new()
        .fill(palette.accent)
        .corner_radius(theme::RADIUS_PILL)
        .inner_margin(theme::margin(theme::M, theme::XS))
        .show(ui, |ui| {
            ui.label(RichText::new(name).color(palette.on_accent));
        });
}

/// One row: name, then key caps or the command, then the muted `location`, if
/// given. All text of the selected row is in the selection's text colour.
fn entry_row(
    ui: &mut Ui,
    environments: &[Environment],
    entry: EntryRef,
    selected: bool,
    location: Option<&str>,
    os: Os,
) -> egui::Response {
    let palette = theme::palette(ui);
    let fill = if selected {
        palette.selection
    } else {
        Color32::TRANSPARENT
    };
    Frame::new()
        .fill(fill)
        .corner_radius(theme::RADIUS_SMALL)
        .inner_margin(theme::margin(theme::M, theme::S))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if selected {
                let visuals = ui.visuals_mut();
                visuals.override_text_color = Some(palette.on_selection);
                visuals.weak_text_color = Some(palette.on_selection);
            }
            ui.horizontal(|ui| {
                let height = ui.spacing().interact_size.y;
                let spacing = ui.spacing().item_spacing.x;
                column(ui, NAME_WIDTH, height, |ui| {
                    ui.add(Label::new(entry_name(environments, entry)).truncate());
                });
                let location_width = if location.is_some() {
                    LOCATION_WIDTH + spacing
                } else {
                    0.0
                };
                let middle = (ui.available_width() - location_width).max(0.0);
                column(ui, middle, height, |ui| match entry {
                    EntryRef::Shortcut { environment, index } => {
                        key_caps(ui, &environments[environment].shortcuts[index].keys, os);
                    }
                    EntryRef::Command { environment, index } => {
                        command_text(ui, &environments[environment].commands[index].command);
                    }
                });
                if let Some(location) = location {
                    column(ui, LOCATION_WIDTH, height, |ui| {
                        ui.add(Label::new(RichText::new(location).small().weak()).truncate());
                    });
                }
            });
        })
        .response
        .interact(Sense::click())
}

/// A left-aligned column of fixed width; content beyond it is clipped.
fn column(ui: &mut Ui, width: f32, height: f32, add_contents: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(width, height),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_width(width);
            ui.shrink_clip_rect(ui.max_rect());
            add_contents(ui);
        },
    );
}

/// Keys as key caps with plain-text separators; unparsable keys as plain text.
fn key_caps(ui: &mut Ui, keys: &str, os: Os) {
    match KeySpec::parse(keys) {
        Ok(spec) => key_spec_caps(ui, &spec, os),
        Err(_) => {
            ui.add(Label::new(RichText::new(keys).monospace()).truncate());
        }
    }
}

/// Parsed keys as key caps with plain-text separators. Key caps keep their own
/// colours, also in a selected row.
pub(super) fn key_spec_caps(ui: &mut Ui, spec: &KeySpec, os: Os) {
    ui.spacing_mut().item_spacing.x = 0.0;
    let palette = theme::palette(ui);
    for token in key_tokens(spec, os) {
        match token {
            KeyToken::Cap(label) => {
                Frame::new()
                    .fill(palette.field)
                    .stroke(Stroke::new(1.0, palette.border))
                    .corner_radius(CornerRadius::same(theme::RADIUS_SMALL))
                    .inner_margin(theme::margin(theme::S, theme::XS))
                    .show(ui, |ui| {
                        ui.label(RichText::new(label).monospace().color(palette.text));
                    });
            }
            KeyToken::Separator(separator) => {
                ui.label(RichText::new(separator).monospace().weak());
            }
        }
    }
}

/// A command in monospace with highlighted placeholders; in a selected row,
/// whose text colour is overridden, placeholders are not highlighted.
fn command_text(ui: &mut Ui, command: &str) {
    let font_id = TextStyle::Monospace.resolve(ui.style());
    let text_color = ui.visuals().text_color();
    let placeholder_color = ui
        .visuals()
        .override_text_color
        .unwrap_or(theme::palette(ui).highlight);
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
