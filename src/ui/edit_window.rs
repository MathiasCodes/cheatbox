//! The edit window: creates, edits, duplicates and deletes one entry, or edits
//! the settings of an environment or deletes it.

use std::path::{Path, PathBuf};

use cheatbox::core::{
    EntryKind, EntryLocation, EntryValues, Environment, Foreground, Os, Target, WriteError,
    delete_entry, file_name_for_environment, save_entry,
};
use egui::{Align, Button, Frame, Id, Key, Layout, Modifiers, ScrollArea, TextEdit, Ui};
use winit::dpi::LogicalSize;
use winit::event::{KeyEvent, Modifiers as WinitModifiers};
use winit::window::{Window, WindowAttributes};

use super::display::{sentence, short_path};
use super::environment_editor::{
    EnvironmentEditor, EnvironmentRequest, SettingsError, file_and_entries, new_file_hint,
};
use super::shortcut_editor::ShortcutEditor;
use super::{theme, widgets};

/// Wayland app id; differs from the popup's, so window rules for the popup do
/// not apply to the edit window.
#[cfg(target_os = "linux")]
const APP_ID: &str = "io.github.cheatbox.Cheatbox.Edit";
const TITLE_EDIT: &str = "Cheatbox – Edit";
const TITLE_NEW: &str = "Cheatbox – New entry";
const TITLE_ENVIRONMENT: &str = "Cheatbox – Environment";
const TITLE_NEW_ENVIRONMENT: &str = "Cheatbox – New environment";
/// Logical size of the window.
const SIZE: LogicalSize<f64> = LogicalSize::new(600.0, 700.0);
const MIN_SIZE: LogicalSize<f64> = LogicalSize::new(420.0, 360.0);
const ENVIRONMENT: &str = "Environment";
const ENVIRONMENT_HINT: &str = "Existing or new environment";
const ENVIRONMENT_SETTINGS: &str = "Environment settings";
const ENVIRONMENT_SETTINGS_HINT: &str = "Open the settings of this environment";
const ENVIRONMENT_SETTINGS_DISABLED: &str = "Only an existing environment has settings";
const TYPE: &str = "Type";
const TYPE_FIXED: &str = "The type of an existing entry cannot be changed";
const SHORTCUT: &str = "Shortcut";
const COMMAND: &str = "Command";
pub(super) const NAME: &str = "Name";
const NAME_HINT: &str = "What the entry does";
const KEYS: &str = "Keys";
const COMMAND_HINT: &str = "Placeholders are written as <name>";
pub(super) const DESCRIPTION: &str = "Description";
const CATEGORY: &str = "Category";
const CATEGORY_HINT: &str = "Existing or new category";
pub(super) const OPERATING_SYSTEM: &str = "Operating system";
pub(super) const ALL: &str = "All";
pub(super) const WINDOWS: &str = "Windows";
pub(super) const LINUX: &str = "Linux";
const KEYWORDS: &str = "Keywords";
const KEYWORDS_HINT: &str = "Comma-separated";
pub(super) const REQUIRED: &str = "Required";
const DUPLICATE: &str = "Duplicate";
const DUPLICATE_HINT: &str = "Continue with a new entry with the same values";
const DUPLICATE_DISABLED: &str = "Only an existing entry can be duplicated";
const DELETE: &str = "Delete";
const DELETE_DISABLED: &str = "Only an existing entry can be deleted";
const DELETE_ENVIRONMENT_DISABLED: &str = "Only an existing environment can be deleted";
const CLOSE: &str = "Close";
const CLOSE_HINT: &str = "Close the window (Esc)";
const SAVE: &str = "Save";
const SAVE_HINT: &str = "Save the entry (Ctrl+S)";
const SAVE_SETTINGS_HINT: &str = "Save the settings (Ctrl+S)";
const DELETE_QUESTION: &str = "Delete this entry?";
const DISCARD: &str = "Discard";
const DISCARD_QUESTION: &str = "Discard the unsaved changes?";
const DISCARD_AND_OPEN_QUESTION: &str = "Discard the unsaved changes and open the other entry?";
const DISCARD_AND_OPEN_ENVIRONMENT_QUESTION: &str =
    "Discard the unsaved changes and open the environment?";
const DISCARD_AND_QUIT_QUESTION: &str = "Discard the unsaved changes and quit Cheatbox?";
const COPY_SUFFIX: &str = "(copy)";
const SAVE_FAILED: &str = "The entry could not be saved";
const DELETE_FAILED: &str = "The entry could not be deleted";
const SETTINGS_SAVE_FAILED: &str = "The settings could not be saved";
const ENVIRONMENT_DELETE_FAILED: &str = "The environment could not be deleted";
const REOPEN: &str = "Close the window and open the entry again.";
const REOPEN_ENVIRONMENT: &str = "Close the window and open the environment again.";

fn new_environment_hint(file_name: &str) -> String {
    format!(
        "{}; its detection can be set up in the environment settings after saving",
        new_file_hint(file_name)
    )
}

/// That `what` failed because of `error`, as sentences, with paths in the data
/// directory shortened to the file name; `reopen` says what to do if the file
/// changed on disk.
fn write_error_message(what: &str, error: &WriteError, data_dir: &Path, reopen: &str) -> String {
    let file = |path: &Path| short_path(path, data_dir);
    match error {
        WriteError::Invalid(message) => sentence(&format!("{what}: {message}")),
        WriteError::Io { path, source } => sentence(&format!("{what}: {}: {source}", file(path))),
        WriteError::Parse { path, message } => {
            sentence(&format!("{what}: {}: {message}", file(path)))
        }
        WriteError::ChangedOnDisk { path } => {
            format!("{what}: {} changed on disk. {reopen}", file(path))
        }
        WriteError::Exists { path } => format!("{what}: {} already exists.", file(path)),
    }
}

/// What to open in the edit window.
pub enum EditRequest {
    Entry(EntryRequest),
    Environment(Box<EnvironmentRequest>),
}

/// An entry to open in the edit window.
pub struct EntryRequest {
    pub data_dir: PathBuf,
    /// The environments as loaded by the popup.
    pub environments: Vec<Environment>,
    /// An existing entry: index of its environment, kind and index in its list.
    pub entry: Option<(usize, EntryKind, usize)>,
    /// Environment of a new entry, if known.
    pub environment: Option<usize>,
    /// Kind of a new entry.
    pub kind: EntryKind,
    /// Indices into `environments` of the popup's context, suggested first.
    pub context: Vec<usize>,
    /// The window that was in the foreground when the popup opened, for the
    /// environment settings.
    pub foreground: Option<Foreground>,
}

/// What the application should do after a frame of the edit window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditAction {
    None,
    Close,
    /// Exit the application.
    Quit,
}

/// An environment as offered in the window.
struct EnvironmentInfo {
    name: String,
    path: PathBuf,
    /// Categories of all entries, in order of first appearance.
    categories: Vec<String>,
    /// The file and the number of entries, as shown below the field.
    file_and_entries: String,
}

/// The editable fields except the keys.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Form {
    environment: String,
    kind: EntryKind,
    name: String,
    description: String,
    category: String,
    os: Option<Os>,
    keywords: String,
    command: String,
}

/// A field a validation error refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Field {
    Environment,
    Name,
    Keys,
    Command,
}

/// Why an entry was not saved.
#[derive(Debug, PartialEq, Eq)]
enum SaveError {
    /// Fields are missing or invalid.
    Fields(Vec<(Field, String)>),
    /// The data file could not be written.
    Write(String),
}

/// A pending confirmation.
enum Confirm {
    Delete,
    /// Deleting the environment whose settings are shown, with its question.
    DeleteEnvironment(String),
    DiscardAndClose,
    DiscardAndOpen(Box<EditRequest>),
    DiscardAndQuit,
}

/// State of the edit window.
pub struct EditWindow {
    os: Os,
    data_dir: PathBuf,
    environments: Vec<EnvironmentInfo>,
    /// The environments as loaded by the popup, for opening their settings.
    loaded: Vec<Environment>,
    /// Names of the environments in the order they are suggested: the popup's
    /// context first.
    suggested: Vec<String>,
    foreground: Option<Foreground>,
    /// The entry being edited; `None` for a new entry.
    original: Option<EntryLocation>,
    form: Form,
    keys: ShortcutEditor,
    /// Form and keys as opened, for detecting unsaved changes.
    initial: (Form, String),
    /// Validation errors, shown at their fields until the field changes.
    field_errors: Vec<(Field, String)>,
    /// The keys when the validation errors were found.
    keys_at_validation: String,
    /// An error of the last save or delete that belongs to no field.
    error: Option<String>,
    confirm: Option<Confirm>,
    /// A list of suggestions was open in the last frame; `Esc` closes it.
    suggestions_open: bool,
    focus_name: bool,
    /// The settings of an environment, shown instead of the entry; `None` while
    /// the window edits an entry.
    settings: Option<EnvironmentEditor>,
}

impl EditWindow {
    pub fn new(request: EditRequest) -> Self {
        let form = Form {
            environment: String::new(),
            kind: EntryKind::Shortcut,
            name: String::new(),
            description: String::new(),
            category: String::new(),
            os: None,
            keywords: String::new(),
            command: String::new(),
        };
        let mut window = EditWindow {
            os: Os::current(),
            data_dir: PathBuf::new(),
            environments: Vec::new(),
            loaded: Vec::new(),
            suggested: Vec::new(),
            foreground: None,
            original: None,
            initial: (form.clone(), String::new()),
            form,
            keys: ShortcutEditor::new(""),
            field_errors: Vec::new(),
            keys_at_validation: String::new(),
            error: None,
            confirm: None,
            suggestions_open: false,
            focus_name: true,
            settings: None,
        };
        window.load(request);
        window
    }

    /// Window attributes: a regular, decorated and resizable window, initially
    /// hidden (shown after the first frame).
    pub fn window_attributes(&self) -> WindowAttributes {
        #[allow(unused_mut)]
        let mut attributes = Window::default_attributes()
            .with_title(self.title())
            .with_inner_size(SIZE)
            .with_min_inner_size(MIN_SIZE)
            .with_resizable(true)
            .with_window_icon(super::icon::app_icon())
            .with_visible(false);
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland as _;
            attributes = attributes.with_name(APP_ID, APP_ID);
        }
        attributes
    }

    pub fn title(&self) -> &'static str {
        if let Some(settings) = &self.settings {
            if settings.is_new() {
                TITLE_NEW_ENVIRONMENT
            } else {
                TITLE_ENVIRONMENT
            }
        } else if self.original.is_some() {
            TITLE_EDIT
        } else {
            TITLE_NEW
        }
    }

    /// Opens another entry or environment; asks first if there are unsaved changes. Returns
    /// `false` while the confirmation is pending.
    pub fn open(&mut self, request: EditRequest) -> bool {
        if self.is_dirty() {
            self.confirm = Some(Confirm::DiscardAndOpen(Box::new(request)));
            false
        } else {
            self.load(request);
            true
        }
    }

    /// Whether the window can close now; asks first if there are unsaved changes.
    pub fn request_close(&mut self) -> bool {
        if self.is_dirty() {
            self.confirm = Some(Confirm::DiscardAndClose);
            false
        } else {
            true
        }
    }

    /// Whether the application can exit now; asks first if there are unsaved
    /// changes. The question replaces any pending confirmation.
    pub fn request_quit(&mut self) -> bool {
        if self.is_dirty() {
            self.confirm = Some(Confirm::DiscardAndQuit);
            false
        } else {
            true
        }
    }

    /// Whether raw key events go to the shortcut editor instead of egui.
    pub fn is_recording(&self) -> bool {
        self.confirm.is_none()
            && self.settings.is_none()
            && self.form.kind == EntryKind::Shortcut
            && self.keys.is_recording()
    }

    /// Records a raw key event; returns `true` if the keys changed.
    pub fn handle_key(&mut self, event: &KeyEvent, synthetic: bool) -> bool {
        self.keys.handle_key(event, synthetic)
    }

    pub fn set_modifiers(&mut self, modifiers: &WinitModifiers) {
        self.keys.set_modifiers(modifiers);
    }

    /// See [`ShortcutEditor::take_stopped`].
    pub fn take_stopped_recording(&mut self) -> Option<WinitModifiers> {
        self.keys.take_stopped()
    }

    fn load(&mut self, request: EditRequest) {
        self.field_errors.clear();
        self.error = None;
        self.confirm = None;
        match request {
            EditRequest::Entry(request) => {
                self.settings = None;
                self.load_entry(request);
            }
            EditRequest::Environment(request) => {
                self.data_dir = request.data_dir.clone();
                self.settings = Some(EnvironmentEditor::new(*request));
            }
        }
    }

    fn load_entry(&mut self, request: EntryRequest) {
        self.data_dir = request.data_dir;
        self.environments = request
            .environments
            .iter()
            .map(|environment| EnvironmentInfo {
                name: environment.name.clone(),
                path: environment.source.clone(),
                categories: categories(environment),
                file_and_entries: file_and_entries(environment, &self.data_dir),
            })
            .collect();
        let context = request
            .context
            .iter()
            .filter_map(|&index| request.environments.get(index));
        let others = request
            .environments
            .iter()
            .enumerate()
            .filter(|(index, _)| !request.context.contains(index))
            .map(|(_, environment)| environment);
        self.suggested = context
            .chain(others)
            .map(|environment| environment.name.clone())
            .collect();
        self.foreground = request.foreground.clone();
        self.original = request.entry.and_then(|(environment, kind, index)| {
            EntryLocation::of(request.environments.get(environment)?, kind, index)
        });
        let environment_name = |index: Option<usize>| {
            index
                .and_then(|index| request.environments.get(index))
                .map(|environment| environment.name.clone())
                .unwrap_or_default()
        };
        self.form = match (&self.original, request.entry) {
            (Some(location), Some((environment, _, _))) => {
                let values = &location.original;
                Form {
                    environment: environment_name(Some(environment)),
                    kind: location.kind,
                    name: values.name.clone(),
                    description: values.description.clone().unwrap_or_default(),
                    category: values.category.clone().unwrap_or_default(),
                    os: values.os,
                    keywords: values.keywords.join(", "),
                    command: match location.kind {
                        EntryKind::Command => values.value.clone(),
                        EntryKind::Shortcut => String::new(),
                    },
                }
            }
            _ => Form {
                environment: environment_name(request.environment),
                kind: request.kind,
                name: String::new(),
                description: String::new(),
                category: String::new(),
                os: None,
                keywords: String::new(),
                command: String::new(),
            },
        };
        let keys = match &self.original {
            Some(location) if location.kind == EntryKind::Shortcut => {
                location.original.value.as_str()
            }
            _ => "",
        };
        self.keys = ShortcutEditor::new(keys);
        self.initial = (self.form.clone(), self.keys.snapshot());
        self.focus_name = true;
        self.loaded = request.environments;
    }

    /// Request for the settings of the environment in the environment field, if
    /// it exists.
    fn environment_settings_request(&self) -> Option<EditRequest> {
        let name = self.form.environment.trim().to_lowercase();
        let index = self
            .loaded
            .iter()
            .position(|environment| environment.name.to_lowercase() == name)?;
        Some(EditRequest::Environment(Box::new(EnvironmentRequest::new(
            &self.data_dir,
            &self.loaded,
            Some(index),
            self.foreground.clone(),
        ))))
    }

    fn is_dirty(&self) -> bool {
        match &self.settings {
            Some(settings) => settings.is_dirty(),
            None => self.initial.0 != self.form || self.initial.1 != self.keys.snapshot(),
        }
    }

    /// The existing environment named like the environment field (case-insensitive).
    fn environment(&self) -> Option<&EnvironmentInfo> {
        find_environment(&self.environments, &self.form.environment)
    }

    /// Builds one frame.
    pub fn ui(&mut self, ui: &mut Ui) -> EditAction {
        let mut action = EditAction::None;
        let save_key = self.confirm.is_none()
            && ui.input_mut(|input| input.consume_key(Modifiers::COMMAND, Key::S));
        if save_key {
            action = self.save();
        }
        // `Esc` acts like Close, unless it closes a confirmation, a drop-down or
        // a list of suggestions.
        let close_key = self.confirm.is_none()
            && !self.suggestions_open
            && !egui::Popup::is_any_open(ui.ctx())
            && ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if close_key && self.request_close() {
            action = EditAction::Close;
        }

        let panel_frame = Frame::new()
            .fill(ui.visuals().panel_fill)
            .inner_margin(theme::margin(theme::XL, theme::M));
        egui::Panel::bottom("edit_buttons")
            .frame(panel_frame)
            .show(ui, |ui| self.buttons(ui, &mut action));

        egui::CentralPanel::default_margins()
            .frame(panel_frame)
            .show(ui, |ui| {
                ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.fields(ui));
            });

        if let Some(confirmed) = self.confirm_ui(ui) {
            action = confirmed;
        }
        action
    }

    /// The error of the last save or delete, if any, and the buttons: those
    /// acting on the entry on the left, those closing the window on the right.
    fn buttons(&mut self, ui: &mut Ui, action: &mut EditAction) {
        if let Some(error) = &self.error {
            widgets::error_message(ui, error);
        }
        ui.horizontal(|ui| {
            match &self.settings {
                Some(settings) => {
                    let question = settings.delete_question();
                    if ui
                        .add_enabled(question.is_some(), widgets::danger_button(ui, DELETE))
                        .on_disabled_hover_text(DELETE_ENVIRONMENT_DISABLED)
                        .clicked()
                        && let Some(question) = question
                    {
                        self.confirm = Some(Confirm::DeleteEnvironment(question));
                    }
                }
                None => self.entry_buttons(ui),
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let close = ui.button(CLOSE).on_hover_text(CLOSE_HINT);
                if close.clicked() && self.request_close() {
                    *action = EditAction::Close;
                }
                let save_hint = match self.settings {
                    Some(_) => SAVE_SETTINGS_HINT,
                    None => SAVE_HINT,
                };
                let save = widgets::primary_button(ui, SAVE);
                if ui.add(save).on_hover_text(save_hint).clicked() {
                    *action = self.save();
                }
            });
        });
    }

    /// The buttons acting on an entry: Duplicate and Delete.
    fn entry_buttons(&mut self, ui: &mut Ui) {
        let existing = self.original.is_some();
        if ui
            .add_enabled(existing, Button::new(DUPLICATE))
            .on_hover_text(DUPLICATE_HINT)
            .on_disabled_hover_text(DUPLICATE_DISABLED)
            .clicked()
        {
            self.duplicate();
        }
        if ui
            .add_enabled(existing, widgets::danger_button(ui, DELETE))
            .on_disabled_hover_text(DELETE_DISABLED)
            .clicked()
        {
            self.confirm = Some(Confirm::Delete);
        }
    }

    fn fields(&mut self, ui: &mut Ui) {
        if let Some(settings) = &mut self.settings {
            settings.ui(ui);
            self.suggestions_open = false;
            return;
        }
        let existing = self.original.is_some();
        let keys = self.keys.snapshot();
        if keys != self.keys_at_validation {
            self.clear_error(Field::Keys);
        }

        let name = self.form.environment.trim();
        let existing_environment = self.environment();
        let environment_hint = match existing_environment {
            Some(environment) => Some(environment.file_and_entries.clone()),
            None => {
                (!name.is_empty()).then(|| new_environment_hint(&file_name_for_environment(name)))
            }
        };
        let has_settings = existing_environment.is_some();
        let names: Vec<&str> = self.suggested.iter().map(String::as_str).collect();
        let error = error_of(&self.field_errors, Field::Environment);
        let (changed, environments_open, open_settings) = widgets::form_field(
            ui,
            ENVIRONMENT,
            environment_hint.as_deref(),
            error,
            |ui, label| {
                // One row: a layout directly in the vertical form would take all
                // the remaining height. Right to left, so that the field fills the
                // space before the button.
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let open_settings = ui
                            .add_enabled(has_settings, Button::new(ENVIRONMENT_SETTINGS))
                            .on_hover_text(ENVIRONMENT_SETTINGS_HINT)
                            .on_disabled_hover_text(ENVIRONMENT_SETTINGS_DISABLED)
                            .clicked();
                        let field = widgets::suggestion_field(
                            ui,
                            Id::unique("environment"),
                            &mut self.form.environment,
                            &names,
                            ENVIRONMENT_HINT,
                        );
                        let changed = field.response.labelled_by(label).changed();
                        (changed, field.is_open, open_settings)
                    })
                    .inner
                })
                .inner
            },
        );
        if changed {
            self.clear_error(Field::Environment);
        }
        if open_settings
            && let Some(request) = self.environment_settings_request()
            && self.open(request)
        {
            // The settings replace the entry from the next frame on.
            return;
        }
        // The environment determines the file; the fields below describe the entry.
        ui.add_space(theme::L);
        ui.separator();

        widgets::form_field(ui, TYPE, None, None, |ui, _| {
            ui.add_enabled_ui(!existing, |ui| {
                ui.horizontal(|ui| {
                    for (kind, label) in [
                        (EntryKind::Shortcut, SHORTCUT),
                        (EntryKind::Command, COMMAND),
                    ] {
                        ui.radio_value(&mut self.form.kind, kind, label)
                            .on_disabled_hover_text(TYPE_FIXED);
                    }
                });
            });
        });

        let error = error_of(&self.field_errors, Field::Name);
        let response = widgets::form_field(ui, NAME, None, error, |ui, label| {
            ui.add(
                TextEdit::singleline(&mut self.form.name)
                    .hint_text(NAME_HINT)
                    .desired_width(f32::INFINITY),
            )
            .labelled_by(label)
        });
        if std::mem::take(&mut self.focus_name) {
            response.request_focus();
        }
        if response.changed() {
            self.clear_error(Field::Name);
        }

        match self.form.kind {
            EntryKind::Shortcut => {
                // The editor shows errors of the text it edits itself.
                let error =
                    error_of(&self.field_errors, Field::Keys).filter(|_| !self.keys.shows_error());
                widgets::form_field(ui, KEYS, None, error, |ui, _| {
                    self.keys.ui(ui, self.os);
                });
            }
            EntryKind::Command => {
                let error = error_of(&self.field_errors, Field::Command);
                let changed = widgets::form_field(ui, COMMAND, None, error, |ui, label| {
                    ui.add(
                        TextEdit::multiline(&mut self.form.command)
                            .code_editor()
                            .hint_text(COMMAND_HINT)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY),
                    )
                    .labelled_by(label)
                    .changed()
                });
                if changed {
                    self.clear_error(Field::Command);
                }
            }
        }

        widgets::form_field(ui, DESCRIPTION, None, None, |ui, label| {
            ui.add(
                TextEdit::multiline(&mut self.form.description)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            )
            .labelled_by(label);
        });

        let categories: Vec<&str> = find_environment(&self.environments, &self.form.environment)
            .map(|environment| environment.categories.iter().map(String::as_str).collect())
            .unwrap_or_default();
        let categories_open = widgets::form_field(ui, CATEGORY, None, None, |ui, label| {
            let field = widgets::suggestion_field(
                ui,
                Id::unique("category"),
                &mut self.form.category,
                &categories,
                CATEGORY_HINT,
            );
            field.response.labelled_by(label);
            field.is_open
        });
        self.suggestions_open = environments_open || categories_open;

        widgets::form_field(ui, OPERATING_SYSTEM, None, None, |ui, _| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.form.os, None, ALL);
                ui.radio_value(&mut self.form.os, Some(Os::Windows), WINDOWS);
                ui.radio_value(&mut self.form.os, Some(Os::Linux), LINUX);
            });
        });

        widgets::form_field(ui, KEYWORDS, None, None, |ui, label| {
            ui.add(
                TextEdit::singleline(&mut self.form.keywords)
                    .hint_text(KEYWORDS_HINT)
                    .desired_width(f32::INFINITY),
            )
            .labelled_by(label);
        });
    }

    fn clear_error(&mut self, field: Field) {
        self.field_errors
            .retain(|(error_field, _)| *error_field != field);
    }

    /// Shows the pending confirmation, if any, and carries out the answer.
    fn confirm_ui(&mut self, ui: &mut Ui) -> Option<EditAction> {
        let (question, button) = match self.confirm.as_ref()? {
            Confirm::Delete => (DELETE_QUESTION, DELETE),
            Confirm::DeleteEnvironment(question) => (question.as_str(), DELETE),
            Confirm::DiscardAndClose => (DISCARD_QUESTION, DISCARD),
            Confirm::DiscardAndOpen(request) => match **request {
                EditRequest::Entry(_) => (DISCARD_AND_OPEN_QUESTION, DISCARD),
                EditRequest::Environment(_) => (DISCARD_AND_OPEN_ENVIRONMENT_QUESTION, DISCARD),
            },
            Confirm::DiscardAndQuit => (DISCARD_AND_QUIT_QUESTION, DISCARD),
        };
        let answer = widgets::confirmation(ui.ctx(), Id::unique("edit_confirm"), question, button);
        match answer? {
            false => {
                self.confirm = None;
                None
            }
            true => match self.confirm.take()? {
                Confirm::Delete => Some(self.delete()),
                Confirm::DeleteEnvironment(_) => Some(self.delete_environment()),
                Confirm::DiscardAndClose => Some(EditAction::Close),
                Confirm::DiscardAndOpen(request) => {
                    self.load(*request);
                    None
                }
                Confirm::DiscardAndQuit => Some(EditAction::Quit),
            },
        }
    }

    /// Validates and saves the entry or the settings; closes the window on success.
    fn save(&mut self) -> EditAction {
        if let Some(settings) = &mut self.settings {
            return match settings.save() {
                Ok(()) => EditAction::Close,
                Err(SettingsError::Fields) => {
                    self.error = None;
                    EditAction::None
                }
                Err(SettingsError::Write(error)) => {
                    self.error = Some(write_error_message(
                        SETTINGS_SAVE_FAILED,
                        &error,
                        &self.data_dir,
                        REOPEN_ENVIRONMENT,
                    ));
                    EditAction::None
                }
            };
        }
        match self.try_save() {
            Ok(()) => EditAction::Close,
            Err(SaveError::Fields(errors)) => {
                self.field_errors = errors;
                self.keys_at_validation = self.keys.snapshot();
                self.error = None;
                EditAction::None
            }
            Err(SaveError::Write(error)) => {
                self.field_errors.clear();
                self.error = Some(error);
                EditAction::None
            }
        }
    }

    fn try_save(&self) -> Result<(), SaveError> {
        let form = &self.form;
        let mut errors = Vec::new();
        let environment = form.environment.trim();
        if environment.is_empty() {
            errors.push((Field::Environment, REQUIRED.to_string()));
        }
        if form.name.trim().is_empty() {
            errors.push((Field::Name, REQUIRED.to_string()));
        }
        let value = match form.kind {
            EntryKind::Shortcut => match self.keys.keys() {
                Ok(keys) => keys,
                Err(error) => {
                    errors.push((Field::Keys, error));
                    String::new()
                }
            },
            EntryKind::Command => {
                let command = form.command.trim();
                if command.is_empty() {
                    errors.push((Field::Command, REQUIRED.to_string()));
                }
                command.to_string()
            }
        };
        if !errors.is_empty() {
            return Err(SaveError::Fields(errors));
        }
        let optional = |text: &str| {
            let text = text.trim();
            (!text.is_empty()).then(|| text.to_string())
        };
        let values = EntryValues {
            name: form.name.trim().to_string(),
            value,
            description: optional(&form.description),
            category: optional(&form.category),
            os: form.os,
            keywords: split_keywords(&form.keywords),
        };
        let target = match self.environment() {
            Some(existing) => Target::File(&existing.path),
            None => Target::NewEnvironment {
                dir: &self.data_dir,
                name: environment,
            },
        };
        save_entry(self.original.as_ref(), target, form.kind, &values).map_err(|error| {
            SaveError::Write(write_error_message(
                SAVE_FAILED,
                &error,
                &self.data_dir,
                REOPEN,
            ))
        })
    }

    fn delete(&mut self) -> EditAction {
        let Some(original) = &self.original else {
            return EditAction::None;
        };
        match delete_entry(original) {
            Ok(()) => EditAction::Close,
            Err(error) => {
                self.error = Some(write_error_message(
                    DELETE_FAILED,
                    &error,
                    &self.data_dir,
                    REOPEN,
                ));
                EditAction::None
            }
        }
    }

    /// Deletes the environment whose settings are shown; closes the window on
    /// success.
    fn delete_environment(&mut self) -> EditAction {
        let Some(settings) = &self.settings else {
            return EditAction::None;
        };
        match settings.delete() {
            Ok(()) => EditAction::Close,
            Err(error) => {
                self.error = Some(write_error_message(
                    ENVIRONMENT_DELETE_FAILED,
                    &error,
                    &self.data_dir,
                    REOPEN_ENVIRONMENT,
                ));
                EditAction::None
            }
        }
    }

    /// Continues with a new, unsaved entry with the current values.
    fn duplicate(&mut self) {
        self.original = None;
        self.form.name = format!("{} {COPY_SUFFIX}", self.form.name.trim());
        self.field_errors.clear();
        self.error = None;
        self.focus_name = true;
    }
}

/// Categories of an environment's entries, in order of first appearance.
fn categories(environment: &Environment) -> Vec<String> {
    let mut categories: Vec<String> = Vec::new();
    let all = environment
        .shortcuts
        .iter()
        .map(|shortcut| &shortcut.category)
        .chain(environment.commands.iter().map(|command| &command.category));
    for category in all.flatten() {
        let category = category.trim();
        if !category.is_empty() && !categories.iter().any(|c| c == category) {
            categories.push(category.to_string());
        }
    }
    categories
}

fn find_environment<'a>(
    environments: &'a [EnvironmentInfo],
    name: &str,
) -> Option<&'a EnvironmentInfo> {
    let name = name.trim().to_lowercase();
    environments
        .iter()
        .find(|environment| environment.name.to_lowercase() == name)
}

/// Keywords from a comma-separated text, trimmed, without empty ones.
fn split_keywords(text: &str) -> Vec<String> {
    text.split(',')
        .map(str::trim)
        .filter(|keyword| !keyword.is_empty())
        .map(str::to_string)
        .collect()
}

/// The validation error of `field`, if any.
fn error_of(errors: &[(Field, String)], field: Field) -> Option<&str> {
    errors
        .iter()
        .find(|(error_field, _)| *error_field == field)
        .map(|(_, error)| error.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;
    use cheatbox::core::{Command, Shortcut};

    fn request(entry: Option<(usize, EntryKind, usize)>) -> EditRequest {
        let environment = Environment {
            name: "Firefox".to_string(),
            source: PathBuf::from("firefox.toml"),
            shortcuts: vec![Shortcut {
                name: "Close tab".to_string(),
                keys: "ctrl+w".to_string(),
                category: Some("Tabs".to_string()),
                keywords: vec!["close".to_string(), "tab".to_string()],
                ..Shortcut::default()
            }],
            commands: vec![Command {
                name: "Profiles".to_string(),
                command: "ls".to_string(),
                category: Some("Files".to_string()),
                ..Command::default()
            }],
            ..Environment::default()
        };
        EditRequest::Entry(EntryRequest {
            data_dir: PathBuf::from("."),
            environments: vec![environment],
            entry,
            environment: Some(0),
            kind: EntryKind::Command,
            context: Vec::new(),
            foreground: None,
        })
    }

    fn environment_request() -> EditRequest {
        EditRequest::Environment(Box::new(EnvironmentRequest {
            data_dir: PathBuf::from("."),
            environment: Some(Environment {
                name: "Firefox".to_string(),
                source: PathBuf::from("firefox.toml"),
                ..Environment::default()
            }),
            other_names: Vec::new(),
            foreground: None,
        }))
    }

    #[test]
    fn suggests_the_context_first_and_opens_environment_settings() {
        let EditRequest::Entry(mut request) = request(None) else {
            panic!("expected an entry request");
        };
        request.environments.insert(
            0,
            Environment {
                name: "Git".to_string(),
                source: PathBuf::from("git.toml"),
                ..Environment::default()
            },
        );
        request.environment = None;
        request.context = vec![1];
        let mut window = EditWindow::new(EditRequest::Entry(request));
        assert_eq!(window.suggested, ["Firefox", "Git"]);
        assert_eq!(window.form.environment, "");
        assert!(window.environment_settings_request().is_none());
        window.form.environment = " git".to_string();
        assert_eq!(
            window.environments[0].file_and_entries,
            "git.toml · 0 entries"
        );
        // The changed environment field is an unsaved change.
        let request = window.environment_settings_request().unwrap();
        assert!(!window.open(request));
        assert!(matches!(window.confirm, Some(Confirm::DiscardAndOpen(_))));
        window.initial.0.environment = window.form.environment.clone();
        let request = window.environment_settings_request().unwrap();
        assert!(window.open(request));
        assert_eq!(window.title(), TITLE_ENVIRONMENT);
    }

    #[test]
    fn new_environment_has_its_own_title() {
        let request = EnvironmentRequest::new(Path::new("."), &[], None, None);
        let window = EditWindow::new(EditRequest::Environment(Box::new(request)));
        assert_eq!(window.title(), TITLE_NEW_ENVIRONMENT);
    }

    #[test]
    fn switches_between_entry_and_environment() {
        let mut window = EditWindow::new(request(Some((0, EntryKind::Shortcut, 0))));
        assert!(window.open(environment_request()));
        assert_eq!(window.title(), TITLE_ENVIRONMENT);
        assert!(!window.is_dirty());
        assert!(!window.is_recording());
        assert!(window.open(request(None)));
        assert_eq!(window.title(), TITLE_NEW);
        assert!(window.settings.is_none());
    }

    #[test]
    fn opens_existing_entry() {
        let window = EditWindow::new(request(Some((0, EntryKind::Shortcut, 0))));
        assert_eq!(window.title(), TITLE_EDIT);
        assert_eq!(window.form.environment, "Firefox");
        assert_eq!(window.form.name, "Close tab");
        assert_eq!(window.form.keywords, "close, tab");
        assert_eq!(window.keys.keys(), Ok("Ctrl + W".to_string()));
        assert!(!window.is_dirty());
    }

    #[test]
    fn opens_new_entry_in_environment() {
        let window = EditWindow::new(request(None));
        assert_eq!(window.title(), TITLE_NEW);
        assert_eq!(window.form.environment, "Firefox");
        assert_eq!(window.form.kind, EntryKind::Command);
        assert!(window.original.is_none());
    }

    #[test]
    fn unsaved_changes_need_confirmation() {
        let mut window = EditWindow::new(request(Some((0, EntryKind::Shortcut, 0))));
        assert!(window.request_close());
        window.form.name.push('!');
        assert!(!window.request_close());
        assert!(matches!(window.confirm, Some(Confirm::DiscardAndClose)));
        assert!(!window.open(request(None)));
        assert!(matches!(window.confirm, Some(Confirm::DiscardAndOpen(_))));
    }

    #[test]
    fn quit_with_unsaved_changes_needs_confirmation() {
        let mut window = EditWindow::new(request(Some((0, EntryKind::Shortcut, 0))));
        assert!(window.request_quit());
        assert!(window.confirm.is_none());
        window.form.name.push('!');
        window.confirm = Some(Confirm::Delete);
        assert!(!window.request_quit());
        assert!(matches!(window.confirm, Some(Confirm::DiscardAndQuit)));
    }

    #[test]
    fn duplicate_becomes_new_entry() {
        let mut window = EditWindow::new(request(Some((0, EntryKind::Shortcut, 0))));
        window.duplicate();
        assert!(window.original.is_none());
        assert_eq!(window.form.name, "Close tab (copy)");
        assert!(window.is_dirty());
    }

    #[test]
    fn write_error_message_shortens_the_path_and_says_what_to_do() {
        let data_dir = PathBuf::from("/data");
        let error = WriteError::ChangedOnDisk {
            path: data_dir.join("firefox.toml"),
        };
        assert_eq!(
            write_error_message(SAVE_FAILED, &error, &data_dir, REOPEN),
            "The entry could not be saved: firefox.toml changed on disk. \
             Close the window and open the entry again."
        );
        let error = WriteError::Invalid("invalid keys: empty".to_string());
        assert_eq!(
            write_error_message(DELETE_FAILED, &error, &data_dir, REOPEN),
            "The entry could not be deleted: invalid keys: empty."
        );
    }

    fn fields(errors: &[(Field, String)]) -> Vec<Field> {
        errors.iter().map(|(field, _)| *field).collect()
    }

    #[test]
    fn validation_errors_name_their_fields() {
        let mut window = EditWindow::new(request(None));
        let Err(SaveError::Fields(errors)) = window.try_save() else {
            panic!("expected field errors");
        };
        assert_eq!(fields(&errors), [Field::Name, Field::Command]);

        window.form.name = "X".to_string();
        window.form.kind = EntryKind::Shortcut;
        window.form.environment = " ".to_string();
        let Err(SaveError::Fields(errors)) = window.try_save() else {
            panic!("expected field errors");
        };
        assert_eq!(fields(&errors), [Field::Environment, Field::Keys]);
        assert_eq!(error_of(&errors, Field::Keys), Some(REQUIRED));
    }

    #[test]
    fn changed_field_loses_its_error() {
        let mut window = EditWindow::new(request(None));
        assert_eq!(window.save(), EditAction::None);
        window.clear_error(Field::Name);
        assert_eq!(fields(&window.field_errors), [Field::Command]);
    }

    #[test]
    fn categories_and_keywords() {
        let EditRequest::Entry(request) = request(None) else {
            panic!("expected an entry request");
        };
        assert_eq!(categories(&request.environments[0]), ["Tabs", "Files"]);
        assert_eq!(split_keywords(" a, ,b ,"), ["a", "b"]);
    }
}
