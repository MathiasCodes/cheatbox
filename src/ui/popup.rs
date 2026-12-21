//! The launcher popup: context chip, search field, version, entry list and error area.

use std::path::{Path, PathBuf};

use cheatbox::core::{
    Config, DataDirError, EntryKind, Environment, Foreground, KeySpec, LoadError, Os, Query,
    Searcher, context_of, load_dir,
};
use egui::text::{LayoutJob, TextFormat};
use egui::{
    Align, Color32, FontId, Frame, Key, Label, Layout, Modifiers, RichText, ScrollArea, Stroke,
    StrokeKind, TextEdit, TextStyle, Ui,
};
use winit::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use winit::event_loop::ActiveEventLoop;
use winit::window::{Window, WindowAttributes, WindowLevel};

use super::display::{
    EntryList, EntryRef, KeyToken, Segment, copy_text, entry_count, entry_location, entry_name,
    environment_suggestions, environment_word, fitting_chips, group_entries, key_tokens,
    load_cause, move_selection, search_entries, sentence, short_path, split_placeholders,
    without_environment_word,
};
use super::edit_window::{EditRequest, EntryRequest};
use super::environment_editor::EnvironmentRequest;
use super::{theme, widgets};

const TITLE: &str = "Cheatbox";
const SEARCH_HINT: &str = "Search";
const NO_ENTRIES: &str = "No entries. Press Ctrl+N to add one.";
const NOTHING_SELECTED: &str = "No entry is selected.";
const OTHER_ENVIRONMENTS: &str = "Other environments";
const COPY_FAILED: &str = "The entry could not be copied";
const EDIT_WINDOW_FAILED: &str = "The edit window could not be opened";
const REQUESTS_FAILED: &str = "Cheatbox cannot receive requests, for example from the command line";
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
/// Width kept free for the search field and the version when chips are shown.
const MIN_SEARCH_WIDTH: f32 = 260.0;

fn no_matches(search: &str) -> String {
    format!("No matches for ‘{}’.", search.trim())
}

fn no_environment_matches(text: &str) -> String {
    if text.is_empty() {
        "All environments are in the context.".to_string()
    } else {
        format!("No other environment matches ‘{text}’.")
    }
}

/// Label of the chip that stands for `count` chips that do not fit.
fn more_chips(count: usize) -> String {
    format!("+{count}")
}

fn config_message(error: &LoadError) -> String {
    format!(
        "The configuration file {} could not be loaded: {} The default settings are used.",
        error.path.display(),
        sentence(&load_cause(error))
    )
}

fn data_file_message(error: &LoadError, data_dir: &Path) -> String {
    format!(
        "The file {} could not be loaded: {}",
        short_path(&error.path, data_dir),
        sentence(&load_cause(error))
    )
}

fn data_dir_message(error: &DataDirError) -> String {
    format!(
        "The data directory {} could not be read: {} Check data_dir in the configuration file.",
        error.path.display(),
        sentence(&error.source.to_string())
    )
}

fn hotkey_message(hotkey: &str, cause: &str) -> String {
    format!(
        "The hotkey ‘{hotkey}’ could not be registered: {} Check hotkey in the configuration file.",
        sentence(cause)
    )
}

/// `what` failed for `cause`, as a sentence.
fn failure_message(what: &str, cause: &str) -> String {
    sentence(&format!("{what}: {cause}"))
}

/// What the keys shown in the status line depend on.
#[derive(Debug, Clone, Copy)]
struct KeyState {
    /// Environments are suggested for a word starting with `@`.
    suggesting: bool,
    /// The list shows entries, so there is one to copy or edit.
    has_entries: bool,
    /// `Backspace` removes the last chip.
    removes_chip: bool,
}

/// The keys that apply in `state`, each with its action.
fn key_hints(state: KeyState) -> Vec<(&'static str, &'static str)> {
    if state.suggesting {
        return vec![
            ("↑/↓", "Choose"),
            ("Enter/Tab", "Add environment"),
            ("Esc", "Close list"),
        ];
    }
    let mut hints = Vec::new();
    if state.has_entries {
        hints.extend([("Enter", "Copy"), ("Ctrl+E", "Edit")]);
    }
    hints.extend([
        ("Ctrl+N", "New"),
        ("Ctrl+Shift+E", "Environment"),
        ("@", "Add environment"),
    ]);
    if state.removes_chip {
        hints.push(("Backspace", "Remove chip"));
    }
    hints.push(("Esc", "Close"));
    hints
}

/// The status line: each key in `key_color` followed by its action in
/// `action_color`, with a wide gap between the hints.
fn status_job(
    hints: &[(&str, &str)],
    font: &FontId,
    key_color: Color32,
    action_color: Color32,
) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (index, (key, action)) in hints.iter().enumerate() {
        let gap = if index > 0 { theme::XL } else { 0.0 };
        job.append(key, gap, TextFormat::simple(font.clone(), key_color));
        job.append(
            &format!(" {action}"),
            0.0,
            TextFormat::simple(font.clone(), action_color),
        );
    }
    job
}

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
    /// Entries of all environments, for the search.
    all: Vec<EntryRef>,
    /// Entries shown: `list.entries` without search term, else the ranked matches.
    shown: Vec<EntryRef>,
    /// Index into `shown` of the first match outside the context, if any.
    others: Option<usize>,
    /// Indices into `environments` offered while a word starting with `@` is typed.
    suggestions: Vec<usize>,
    /// Index into `suggestions`.
    suggestion: usize,
    /// `Esc` closed the suggestions; they open again when the search changes.
    suggestions_closed: bool,
    /// Errors of the configuration and the platform (hotkey, request server).
    fixed_errors: Vec<String>,
    /// Errors of the last load of the data files.
    load_errors: Vec<String>,
    /// Error of the last action, for example copying to the clipboard.
    action_error: Option<String>,
    search: String,
    query: Query,
    searcher: Searcher,
    /// Indices into `environments` of the environments of the context, in data
    /// order; shown as chips.
    context: Vec<usize>,
    /// The window that was in the foreground when the popup opened.
    foreground: Option<Foreground>,
    /// Index into `shown`.
    selected: usize,
    focus_search: bool,
    scroll_to_selected: bool,
    /// A row was double-clicked; its entry is used after the frame.
    use_selected: bool,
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
            all: Vec::new(),
            shown: Vec::new(),
            others: None,
            suggestions: Vec::new(),
            suggestion: 0,
            suggestions_closed: false,
            fixed_errors: Vec::new(),
            load_errors: Vec::new(),
            action_error: None,
            search: String::new(),
            query: Query::new(""),
            searcher: Searcher::default(),
            context: Vec::new(),
            foreground: None,
            selected: 0,
            focus_search: true,
            scroll_to_selected: false,
            use_selected: false,
            clipboard: None,
        };
        popup.fixed_errors = config_error.iter().map(config_message).collect();
        popup.load();
        popup
    }

    /// Adds to the error area that `hotkey` could not be registered.
    pub fn add_hotkey_error(&mut self, hotkey: &str, cause: &str) {
        self.fixed_errors.push(hotkey_message(hotkey, cause));
    }

    /// Adds to the error area that requests from other processes cannot be received.
    pub fn add_request_error(&mut self, cause: &str) {
        self.fixed_errors
            .push(failure_message(REQUESTS_FAILED, cause));
    }

    /// Adds to the error area that the edit window could not be opened.
    pub fn add_edit_window_error(&mut self, cause: &str) {
        self.fixed_errors
            .push(failure_message(EDIT_WINDOW_FAILED, cause));
    }

    /// Prepares the popup after it was shown: reloads the data files, clears the
    /// search and sets the context to the environments that `context` selects.
    pub fn activate(&mut self, context: Option<&Foreground>) {
        self.load();
        self.reset();
        self.context = context
            .map(|foreground| context_of(&self.environments, self.os, foreground))
            .unwrap_or_default();
        self.foreground = context.cloned();
        self.refresh();
    }

    /// Clears the search, the context and the selection, so the popup opens
    /// without stale content.
    pub fn reset(&mut self) {
        self.search.clear();
        self.query = Query::new("");
        self.suggestions_closed = false;
        self.context.clear();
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
                    .map(|error| data_file_message(error, &self.data_dir))
                    .collect();
            }
            Err(error) => {
                self.environments.clear();
                self.load_errors = vec![data_dir_message(&error)];
            }
        }
        self.all = group_entries(&self.environments, self.os, &[]).entries;
        self.context.clear();
        self.refresh();
    }

    /// Rebuilds the shown entries and suggestions from data, context and search;
    /// keeps the selections within their lists.
    fn refresh(&mut self) {
        self.list = group_entries(&self.environments, self.os, &self.context);
        (self.shown, self.others) = if self.query.is_empty() {
            (self.list.entries.clone(), None)
        } else {
            let result = search_entries(
                &self.environments,
                &self.all,
                &self.context,
                &self.query,
                &mut self.searcher,
                self.os,
            );
            (result.entries, result.others)
        };
        self.selected = move_selection(self.selected, 0, self.shown.len());
        self.suggestions = match self.environment_word() {
            Some(text) => environment_suggestions(&self.environments, &self.context, text),
            None => Vec::new(),
        };
        self.suggestion = move_selection(self.suggestion, 0, self.suggestions.len());
    }

    /// The text after `@` while an environment is being chosen and the
    /// suggestions are open.
    fn environment_word(&self) -> Option<&str> {
        environment_word(&self.search).filter(|_| !self.suggestions_closed)
    }

    /// Takes the search text after it changed: updates the query and reopens the
    /// suggestions.
    fn search_changed(&mut self) {
        self.suggestions_closed = false;
        self.update_query();
        self.selected = 0;
        self.suggestion = 0;
        self.refresh();
        self.scroll_to_selected = true;
    }

    fn update_query(&mut self) {
        self.query = Query::new(&self.searched_text());
    }

    /// The text searched for: the search text without the word that chooses an
    /// environment while its suggestions are open.
    fn searched_text(&self) -> String {
        if self.environment_word().is_some() {
            without_environment_word(&self.search)
        } else {
            self.search.clone()
        }
    }

    /// Adds the selected suggestion to the context and removes the word that
    /// chose it.
    fn accept_suggestion(&mut self) {
        let Some(&environment) = self.suggestions.get(self.suggestion) else {
            return;
        };
        self.context.push(environment);
        self.context.sort_unstable();
        self.search = without_environment_word(&self.search);
        self.search_changed();
        self.focus_search = true;
    }

    /// The only environment of the context, if it has exactly one.
    fn single_context(&self) -> Option<usize> {
        match self.context[..] {
            [environment] => Some(environment),
            _ => None,
        }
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
        Some(EditRequest::Entry(self.entry_request(
            Some(entry),
            Some(entry.0),
            entry.1,
        )))
    }

    fn entry_request(
        &self,
        entry: Option<(usize, EntryKind, usize)>,
        environment: Option<usize>,
        kind: EntryKind,
    ) -> EntryRequest {
        EntryRequest {
            data_dir: self.data_dir.clone(),
            environments: self.environments.clone(),
            entry,
            environment,
            kind,
            context: self.context.clone(),
            foreground: self.foreground.clone(),
        }
    }

    /// Request to edit the settings of the only environment of the context, or
    /// to create a new environment if the context has none or several. The
    /// selected entry never determines the environment.
    fn environment_request(&self) -> EditRequest {
        EditRequest::Environment(Box::new(EnvironmentRequest::new(
            &self.data_dir,
            &self.environments,
            self.single_context(),
            self.foreground.clone(),
        )))
    }

    /// Request for a new entry: in the only environment of the context, else
    /// without environment; of the kind of the selected entry, else a shortcut.
    fn new_entry_request(&self) -> EditRequest {
        let kind = self
            .selected_entry()
            .map_or(EntryKind::Shortcut, |(_, kind, _)| kind);
        EditRequest::Entry(self.entry_request(None, self.single_context(), kind))
    }

    /// Copies the selected entry to the clipboard.
    fn copy_selected(&mut self) -> Result<(), String> {
        let Some(&entry) = self.shown.get(self.selected) else {
            return Err(NOTHING_SELECTED.to_string());
        };
        let text = copy_text(&self.environments, entry, self.os);
        let failed = |error: arboard::Error| failure_message(COPY_FAILED, &error.to_string());
        let clipboard = match &mut self.clipboard {
            Some(clipboard) => clipboard,
            None => self
                .clipboard
                .insert(arboard::Clipboard::new().map_err(failed)?),
        };
        clipboard.set_text(text).map_err(failed)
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
            .with_window_icon(super::icon::app_icon())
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
        let remove_chip = !self.context.is_empty() && self.search.is_empty();
        let suggesting = self.environment_word().is_some();
        let (escape, enter, tab, backspace, delta) = ui.input_mut(|input| {
            let mut count = |key| input.count_and_consume_key(Modifiers::NONE, key) as isize;
            let escape = count(Key::Escape) > 0;
            let enter = count(Key::Enter) > 0;
            let tab = suggesting && count(Key::Tab) > 0;
            let backspace = remove_chip && count(Key::Backspace) > 0;
            let delta = count(Key::ArrowDown) - count(Key::ArrowUp)
                + PAGE_ROWS * (count(Key::PageDown) - count(Key::PageUp));
            (escape, enter, tab, backspace, delta)
        });
        if suggesting {
            if escape {
                self.suggestions_closed = true;
                self.update_query();
                self.refresh();
            } else if enter || tab {
                self.accept_suggestion();
            } else if delta != 0 {
                self.suggestion = move_selection(self.suggestion, delta, self.suggestions.len());
                self.scroll_to_selected = true;
            }
        } else if escape {
            return PopupAction::Hide;
        }
        // `Ctrl+Shift+E` first: `Ctrl+E` would match it as well, since egui ignores
        // `Shift` unless asked for.
        let (settings, edit, new) = ui.input_mut(|input| {
            (
                input.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::E),
                input.consume_key(Modifiers::COMMAND, Key::E),
                input.consume_key(Modifiers::COMMAND, Key::N),
            )
        });
        if settings {
            return PopupAction::Edit(Box::new(self.environment_request()));
        }
        if new {
            return PopupAction::Edit(Box::new(self.new_entry_request()));
        }
        if edit {
            match self.edit_request() {
                Some(request) => return PopupAction::Edit(Box::new(request)),
                None => self.action_error = Some(NOTHING_SELECTED.to_string()),
            }
        }
        if enter && !suggesting {
            match self.copy_selected() {
                Ok(()) => return PopupAction::Hide,
                Err(error) => self.action_error = Some(error),
            }
        }
        if backspace {
            self.context.pop();
            self.refresh();
        }
        if delta != 0 && !suggesting {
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
                    self.chips(ui);
                    // Right to left, so that the search field fills the space before the version.
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(cheatbox::VERSION).small().weak());
                        // While suggestions are open, `Tab` takes one instead of
                        // moving the focus.
                        let suggesting = self.environment_word().is_some();
                        let response = ui.add(
                            TextEdit::singleline(&mut self.search)
                                .hint_text(SEARCH_HINT)
                                .lock_focus(suggesting)
                                .desired_width(f32::INFINITY),
                        );
                        if response.changed() {
                            self.search_changed();
                        }
                        if std::mem::take(&mut self.focus_search) {
                            response.request_focus();
                        }
                    });
                });
            });

        // The status line goes first, so that it is the lowest panel.
        let hints = key_hints(KeyState {
            suggesting: self.environment_word().is_some(),
            has_entries: !self.shown.is_empty(),
            removes_chip: !self.context.is_empty() && self.search.is_empty(),
        });
        egui::Panel::bottom("status")
            .frame(panel_frame)
            .show(ui, |ui| {
                let job = status_job(
                    &hints,
                    &TextStyle::Small.resolve(ui.style()),
                    ui.visuals().text_color(),
                    ui.visuals().weak_text_color(),
                );
                ui.add(Label::new(job).truncate());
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
                            for message in errors {
                                widgets::error_message(ui, message);
                            }
                        });
                });
        }

        egui::CentralPanel::default_margins()
            .frame(panel_frame)
            .show(ui, |ui| {
                if let Some(text) = self.environment_word() {
                    if self.suggestions.is_empty() {
                        widgets::empty_state(ui, &no_environment_matches(text));
                        return;
                    }
                    ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| self.suggestion_list(ui));
                    return;
                }
                if self.shown.is_empty() {
                    let text = if self.query.is_empty() {
                        NO_ENTRIES.to_string()
                    } else {
                        no_matches(&self.searched_text())
                    };
                    widgets::empty_state(ui, &text);
                    return;
                }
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
        if std::mem::take(&mut self.use_selected) {
            match self.copy_selected() {
                Ok(()) => return PopupAction::Hide,
                Err(error) => self.action_error = Some(error),
            }
        }
        PopupAction::None
    }

    /// The entries without search term, under muted group headings.
    fn grouped_list(&mut self, ui: &mut Ui) {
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
            widgets::group_heading(ui, &header);
            for index in entries {
                self.row(ui, index, false);
            }
        }
    }

    /// The ranked search results, each with its environment and category; those
    /// outside the context under their own heading.
    fn result_list(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = theme::XS;
        for index in 0..self.shown.len() {
            if self.others == Some(index) {
                if index > 0 {
                    ui.add_space(theme::L);
                }
                widgets::group_heading(ui, OTHER_ENVIRONMENTS);
            }
            self.row(ui, index, true);
        }
    }

    /// The environments of the context as chips, as many as fit before the
    /// search field; the others are combined into one chip whose tooltip names
    /// them.
    fn chips(&self, ui: &mut Ui) {
        if self.context.is_empty() {
            return;
        }
        let names: Vec<&str> = self
            .context
            .iter()
            .map(|&index| self.environments[index].name.as_str())
            .collect();
        let spacing = ui.spacing().item_spacing.x;
        let width = |text: &str| widgets::chip_width(ui, text) + spacing;
        let widths: Vec<f32> = names.iter().map(|name| width(name)).collect();
        let budget = ui.available_width() - MIN_SEARCH_WIDTH;
        let fitting = fitting_chips(&widths, |hidden| width(&more_chips(hidden)), budget);
        for name in &names[..fitting] {
            widgets::chip(ui, name);
        }
        if fitting < names.len() {
            widgets::chip(ui, &more_chips(names.len() - fitting))
                .on_hover_text(names[fitting..].join(", "));
        }
    }

    /// The environments offered for the word starting with `@`.
    fn suggestion_list(&mut self, ui: &mut Ui) {
        ui.spacing_mut().item_spacing.y = theme::XS;
        for index in 0..self.suggestions.len() {
            let selected = index == self.suggestion;
            let environment = &self.environments[self.suggestions[index]];
            let response = widgets::list_row(ui, selected, |ui| {
                ui.horizontal(|ui| {
                    let height = ui.spacing().interact_size.y;
                    column(ui, NAME_WIDTH, height, |ui| {
                        ui.add(Label::new(environment.name.as_str()).truncate());
                    });
                    let details = match &environment.description {
                        Some(description) => {
                            format!("{} · {description}", entry_count(environment))
                        }
                        None => entry_count(environment),
                    };
                    ui.add(Label::new(RichText::new(details).small().weak()).truncate());
                });
            });
            if response.clicked() {
                self.suggestion = index;
                self.accept_suggestion();
                return;
            }
            if selected && self.scroll_to_selected {
                response.scroll_to_me(None);
            }
        }
    }

    /// The row of `shown[index]`; clicking selects it, double-clicking uses it
    /// like `Enter`.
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
        if response.double_clicked() {
            self.selected = index;
            self.use_selected = true;
        }
        if selected && self.scroll_to_selected {
            response.scroll_to_me(None);
        }
    }
}

/// One row: name, then key caps or the command, then the muted `location`, if
/// given.
fn entry_row(
    ui: &mut Ui,
    environments: &[Environment],
    entry: EntryRef,
    selected: bool,
    location: Option<&str>,
    os: Os,
) -> egui::Response {
    widgets::list_row(ui, selected, |ui| {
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

/// Parsed keys as key caps with plain-text separators.
pub(super) fn key_spec_caps(ui: &mut Ui, spec: &KeySpec, os: Os) {
    ui.spacing_mut().item_spacing.x = 0.0;
    for token in key_tokens(spec, os) {
        match token {
            KeyToken::Cap(label) => widgets::key_cap(ui, &label),
            KeyToken::Separator(separator) => widgets::key_separator(ui, separator),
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

    fn popup_with_terminal_data() -> (tempfile::TempDir, Popup) {
        let dir = tempfile::tempdir().unwrap();
        let files = [
            (
                "git.toml",
                "name = \"Git\"\n[detect]\nwindows = [\"term\"]\nkde = [\"term\"]\n\
                 [[commands]]\nname = \"Status\"\ncommand = \"git status\"\n",
            ),
            (
                "kitty.toml",
                "name = \"Kitty\"\n[detect]\nwindows = [\"term\"]\nkde = [\"term\"]\n\
                 [[shortcuts]]\nname = \"New tab\"\nkeys = \"Ctrl + T\"\n",
            ),
            (
                "yazi.toml",
                "name = \"yazi\"\n[detect]\ntitle = [\"Yazi: *\"]\n\
                 [[shortcuts]]\nname = \"Quit\"\nkeys = \"Q\"\n",
            ),
        ];
        for (name, content) in files {
            std::fs::write(dir.path().join(name), content).unwrap();
        }
        let config = Config {
            data_dir: dir.path().to_path_buf(),
            hotkey: String::new(),
            hide_on_focus_loss: true,
        };
        let mut popup = Popup::new(&config, None);
        popup.activate(Some(&Foreground {
            application: "term".to_string(),
            title: "~/src".to_string(),
        }));
        (dir, popup)
    }

    fn requested_environment(request: EditRequest) -> Option<String> {
        match request {
            EditRequest::Entry(request) => request
                .environment
                .map(|index| request.environments[index].name.clone()),
            EditRequest::Environment(request) => request.environment.map(|e| e.name),
        }
    }

    #[test]
    fn several_chips_never_choose_an_environment() {
        let (_dir, mut popup) = popup_with_terminal_data();
        assert_eq!(popup.context, [0, 1]);
        assert_eq!(popup.shown.len(), 2);
        // The selected entry belongs to Git, but does not decide.
        assert_eq!(requested_environment(popup.new_entry_request()), None);
        assert_eq!(requested_environment(popup.environment_request()), None);

        popup.context.pop();
        assert_eq!(
            requested_environment(popup.new_entry_request()).as_deref(),
            Some("Git")
        );
        assert_eq!(
            requested_environment(popup.environment_request()).as_deref(),
            Some("Git")
        );
    }

    #[test]
    fn search_finds_entries_outside_the_context() {
        let (_dir, mut popup) = popup_with_terminal_data();
        popup.search = "quit".to_string();
        popup.search_changed();
        assert_eq!(popup.others, Some(0));
        assert_eq!(popup.shown.len(), 1);
    }

    #[test]
    fn at_word_adds_a_chip_in_data_order() {
        let (_dir, mut popup) = popup_with_terminal_data();
        popup.context = vec![1];
        popup.search = "new @g".to_string();
        popup.search_changed();
        assert_eq!(popup.suggestions, [0]);
        assert_eq!(popup.searched_text(), "new ");
        popup.accept_suggestion();
        assert_eq!(popup.context, [0, 1]);
        assert_eq!(popup.search, "new ");
        assert!(popup.suggestions.is_empty());
    }

    #[test]
    fn closed_suggestions_search_the_word() {
        let (_dir, mut popup) = popup_with_terminal_data();
        popup.search = "@ya".to_string();
        popup.search_changed();
        assert_eq!(popup.suggestions, [2]);
        assert!(popup.query.is_empty());
        popup.suggestions_closed = true;
        popup.update_query();
        popup.refresh();
        assert!(popup.suggestions.is_empty());
        assert_eq!(popup.searched_text(), "@ya");
        assert!(!popup.query.is_empty());
    }

    #[test]
    fn status_line_shows_the_keys_of_the_situation() {
        let state = KeyState {
            suggesting: false,
            has_entries: true,
            removes_chip: false,
        };
        assert_eq!(
            key_hints(state),
            [
                ("Enter", "Copy"),
                ("Ctrl+E", "Edit"),
                ("Ctrl+N", "New"),
                ("Ctrl+Shift+E", "Environment"),
                ("@", "Add environment"),
                ("Esc", "Close")
            ]
        );
        let empty = key_hints(KeyState {
            has_entries: false,
            removes_chip: true,
            ..state
        });
        assert!(!empty.contains(&("Enter", "Copy")));
        assert!(empty.contains(&("Backspace", "Remove chip")));
        let suggesting = key_hints(KeyState {
            suggesting: true,
            ..state
        });
        assert_eq!(
            suggesting,
            [
                ("↑/↓", "Choose"),
                ("Enter/Tab", "Add environment"),
                ("Esc", "Close list")
            ]
        );
    }

    #[test]
    fn status_line_sets_hints_apart() {
        let job = status_job(
            &[("Enter", "Copy"), ("Esc", "Close")],
            &FontId::default(),
            Color32::WHITE,
            Color32::GRAY,
        );
        assert_eq!(job.text, "Enter CopyEsc Close");
        let gaps: Vec<f32> = job.sections.iter().map(|s| s.leading_space).collect();
        assert_eq!(gaps, [0.0, 0.0, theme::XL, 0.0]);
        assert_eq!(job.sections[2].format.color, Color32::WHITE);
    }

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
    fn data_file_message_is_a_sentence_with_the_short_path() {
        let data_dir = PathBuf::from("/data");
        let error = LoadError {
            path: data_dir.join("firefox.toml"),
            line: Some(3),
            message: "invalid key".to_string(),
        };
        assert_eq!(
            data_file_message(&error, &data_dir),
            "The file firefox.toml could not be loaded: line 3: invalid key."
        );
    }

    #[test]
    fn config_message_says_that_defaults_are_used() {
        let error = LoadError {
            path: PathBuf::from("config.toml"),
            line: None,
            message: "data_dir must not be empty".to_string(),
        };
        assert_eq!(
            config_message(&error),
            "The configuration file config.toml could not be loaded: \
             data_dir must not be empty. The default settings are used."
        );
    }

    #[test]
    fn failure_message_ends_with_one_full_stop() {
        assert_eq!(
            failure_message(COPY_FAILED, "Access is denied."),
            "The entry could not be copied: Access is denied."
        );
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
