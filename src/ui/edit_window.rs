//! The edit window: creates, edits, duplicates and deletes one entry.

use std::path::PathBuf;

use cheatbox::core::{
    EntryKind, EntryLocation, EntryValues, Environment, Os, Target, delete_entry,
    file_name_for_environment, save_entry,
};
use egui::{Align, Button, Frame, Id, Key, Layout, Modifiers, RichText, ScrollArea, TextEdit, Ui};
use winit::dpi::LogicalSize;
use winit::event::{KeyEvent, Modifiers as WinitModifiers};
use winit::window::{Window, WindowAttributes};

use super::shortcut_editor::ShortcutEditor;
use super::theme;

/// Wayland app id; differs from the popup's, so window rules for the popup do
/// not apply to the edit window.
#[cfg(target_os = "linux")]
const APP_ID: &str = "cheatbox-edit";
const TITLE_EDIT: &str = "Cheatbox – Edit";
const TITLE_NEW: &str = "Cheatbox – New entry";
/// Logical size of the window.
const SIZE: LogicalSize<f64> = LogicalSize::new(600.0, 700.0);
const MIN_SIZE: LogicalSize<f64> = LogicalSize::new(420.0, 360.0);
/// Width of text fields with a choice button next to them.
const COMBO_FIELD_WIDTH: f32 = 300.0;
/// Maximum height of the menu of a choice button.
const CHOICE_MENU_HEIGHT: f32 = 240.0;

/// What to open in the edit window.
pub struct EditRequest {
    pub data_dir: PathBuf,
    /// The environments as loaded by the popup.
    pub environments: Vec<Environment>,
    /// An existing entry: index of its environment, kind and index in its list.
    pub entry: Option<(usize, EntryKind, usize)>,
    /// Environment of a new entry, if known.
    pub environment: Option<usize>,
    /// Kind of a new entry.
    pub kind: EntryKind,
}

/// What the application should do after a frame of the edit window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EditAction {
    None,
    Close,
}

/// An environment as offered in the window.
struct EnvironmentInfo {
    name: String,
    path: PathBuf,
    /// Categories of all entries, in order of first appearance.
    categories: Vec<String>,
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

/// A pending confirmation.
enum Confirm {
    Delete,
    DiscardAndClose,
    DiscardAndOpen(Box<EditRequest>),
}

/// State of the edit window.
pub struct EditWindow {
    os: Os,
    data_dir: PathBuf,
    environments: Vec<EnvironmentInfo>,
    /// The entry being edited; `None` for a new entry.
    original: Option<EntryLocation>,
    form: Form,
    keys: ShortcutEditor,
    /// Form and keys as opened, for detecting unsaved changes.
    initial: (Form, String),
    error: Option<String>,
    confirm: Option<Confirm>,
    focus_name: bool,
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
            original: None,
            initial: (form.clone(), String::new()),
            form,
            keys: ShortcutEditor::new(""),
            error: None,
            confirm: None,
            focus_name: true,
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
            .with_visible(false);
        #[cfg(target_os = "linux")]
        {
            use winit::platform::wayland::WindowAttributesExtWayland as _;
            attributes = attributes.with_name(APP_ID, APP_ID);
        }
        attributes
    }

    pub fn title(&self) -> &'static str {
        if self.original.is_some() {
            TITLE_EDIT
        } else {
            TITLE_NEW
        }
    }

    /// Opens another entry; asks first if there are unsaved changes. Returns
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

    /// Whether raw key events go to the shortcut editor instead of egui.
    pub fn is_recording(&self) -> bool {
        self.confirm.is_none() && self.form.kind == EntryKind::Shortcut && self.keys.is_recording()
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
        self.data_dir = request.data_dir;
        self.environments = request
            .environments
            .iter()
            .map(|environment| EnvironmentInfo {
                name: environment.name.clone(),
                path: environment.source.clone(),
                categories: categories(environment),
            })
            .collect();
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
        self.error = None;
        self.confirm = None;
        self.focus_name = true;
    }

    fn is_dirty(&self) -> bool {
        self.initial.0 != self.form || self.initial.1 != self.keys.snapshot()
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
        // `Esc` acts like Close, unless it closes a confirmation or a drop-down.
        let close_key = self.confirm.is_none()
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

    /// The error, if any, and the buttons; Save is the primary action.
    fn buttons(&mut self, ui: &mut Ui, action: &mut EditAction) {
        let palette = theme::palette(ui);
        if let Some(error) = &self.error {
            ui.label(RichText::new(error).color(palette.danger));
        }
        ui.horizontal(|ui| {
            let existing = self.original.is_some();
            let save =
                Button::new(RichText::new("Save").color(palette.on_accent)).fill(palette.accent);
            if ui.add(save).on_hover_text("Ctrl+S").clicked() {
                *action = self.save();
            }
            if ui
                .add_enabled(existing, Button::new("Duplicate"))
                .on_hover_text("Continue with a new entry with the same values")
                .clicked()
            {
                self.duplicate();
            }
            if ui
                .add_enabled(existing, danger_button(ui, "Delete"))
                .clicked()
            {
                self.confirm = Some(Confirm::Delete);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button("Close").clicked() && self.request_close() {
                    *action = EditAction::Close;
                }
            });
        });
    }

    fn fields(&mut self, ui: &mut Ui) {
        let existing = self.original.is_some();

        field_label(ui, "Environment");
        ui.horizontal(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.form.environment)
                    .hint_text("Existing or new environment")
                    .desired_width(COMBO_FIELD_WIDTH),
            );
            let names: Vec<&str> = self.environments.iter().map(|e| e.name.as_str()).collect();
            choice_menu(ui, "environment_choice", &names, &mut self.form.environment);
        });
        let name = self.form.environment.trim();
        if !name.is_empty() && self.environment().is_none() {
            ui.label(
                RichText::new(format!(
                    "New environment, saved as {}",
                    file_name_for_environment(name)
                ))
                .small()
                .weak(),
            );
        }

        field_label(ui, "Type");
        ui.add_enabled_ui(!existing, |ui| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.form.kind, EntryKind::Shortcut, "Shortcut");
                ui.radio_value(&mut self.form.kind, EntryKind::Command, "Command");
            });
        });

        field_label(ui, "Name");
        let response = ui.add(
            TextEdit::singleline(&mut self.form.name)
                .hint_text("What the entry does")
                .desired_width(f32::INFINITY),
        );
        if std::mem::take(&mut self.focus_name) {
            response.request_focus();
        }

        match self.form.kind {
            EntryKind::Shortcut => {
                field_label(ui, "Keys");
                self.keys.ui(ui, self.os);
            }
            EntryKind::Command => {
                field_label(ui, "Command");
                ui.add(
                    TextEdit::multiline(&mut self.form.command)
                        .code_editor()
                        .hint_text("Placeholders are written as <name>")
                        .desired_rows(4)
                        .desired_width(f32::INFINITY),
                );
            }
        }

        field_label(ui, "Description");
        ui.add(
            TextEdit::multiline(&mut self.form.description)
                .desired_rows(3)
                .desired_width(f32::INFINITY),
        );

        field_label(ui, "Category");
        ui.horizontal(|ui| {
            ui.add(TextEdit::singleline(&mut self.form.category).desired_width(COMBO_FIELD_WIDTH));
            let categories: Vec<&str> =
                find_environment(&self.environments, &self.form.environment)
                    .map(|environment| environment.categories.iter().map(String::as_str).collect())
                    .unwrap_or_default();
            if !categories.is_empty() {
                choice_menu(ui, "category_choice", &categories, &mut self.form.category);
            }
        });

        field_label(ui, "Operating system");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.form.os, None, "All");
            ui.radio_value(&mut self.form.os, Some(Os::Windows), "Windows");
            ui.radio_value(&mut self.form.os, Some(Os::Linux), "Linux");
        });

        field_label(ui, "Keywords");
        ui.add(
            TextEdit::singleline(&mut self.form.keywords)
                .hint_text("Comma-separated")
                .desired_width(f32::INFINITY),
        );
    }

    /// Shows the pending confirmation, if any, and carries out the answer.
    fn confirm_ui(&mut self, ui: &mut Ui) -> Option<EditAction> {
        let (question, button) = match self.confirm.as_ref()? {
            Confirm::Delete => ("Delete this entry?", "Delete"),
            Confirm::DiscardAndClose => ("Discard the unsaved changes?", "Discard"),
            Confirm::DiscardAndOpen(_) => (
                "Discard the unsaved changes and open the other entry?",
                "Discard",
            ),
        };
        let mut answer = None;
        let modal = egui::Modal::new(Id::unique("edit_confirm")).show(ui.ctx(), |ui| {
            ui.label(question);
            ui.add_space(theme::M);
            ui.horizontal(|ui| {
                if ui.add(danger_button(ui, button)).clicked() {
                    answer = Some(true);
                }
                if ui.button("Cancel").clicked() {
                    answer = Some(false);
                }
            });
        });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        match answer? {
            false => {
                self.confirm = None;
                None
            }
            true => match self.confirm.take()? {
                Confirm::Delete => Some(self.delete()),
                Confirm::DiscardAndClose => Some(EditAction::Close),
                Confirm::DiscardAndOpen(request) => {
                    self.load(*request);
                    None
                }
            },
        }
    }

    /// Validates and saves the entry; closes the window on success.
    fn save(&mut self) -> EditAction {
        match self.try_save() {
            Ok(()) => EditAction::Close,
            Err(error) => {
                self.error = Some(error);
                EditAction::None
            }
        }
    }

    fn try_save(&self) -> Result<(), String> {
        let form = &self.form;
        let environment = form.environment.trim();
        if environment.is_empty() {
            return Err("Environment: required".to_string());
        }
        if form.name.trim().is_empty() {
            return Err("Name: required".to_string());
        }
        let value = match form.kind {
            EntryKind::Shortcut => self.keys.keys()?,
            EntryKind::Command => {
                let command = form.command.trim();
                if command.is_empty() {
                    return Err("Command: required".to_string());
                }
                command.to_string()
            }
        };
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
        save_entry(self.original.as_ref(), target, form.kind, &values)
            .map_err(|error| error.to_string())
    }

    fn delete(&mut self) -> EditAction {
        let Some(original) = &self.original else {
            return EditAction::None;
        };
        match delete_entry(original) {
            Ok(()) => EditAction::Close,
            Err(error) => {
                self.error = Some(error.to_string());
                EditAction::None
            }
        }
    }

    /// Continues with a new, unsaved entry with the current values.
    fn duplicate(&mut self) {
        self.original = None;
        self.form.name = format!("{} (copy)", self.form.name.trim());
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

fn field_label(ui: &mut Ui, label: &str) {
    ui.add_space(theme::L);
    ui.label(label);
}

/// A button for a destructive action.
fn danger_button(ui: &Ui, text: &str) -> Button<'static> {
    Button::new(RichText::new(text).color(theme::palette(ui).danger))
}

/// A button with a menu of `choices`; choosing one sets `value`.
fn choice_menu(ui: &mut Ui, id: &str, choices: &[&str], value: &mut String) {
    ui.push_id(id, |ui| {
        ui.menu_button("Choose…", |ui| {
            ScrollArea::vertical()
                .max_height(CHOICE_MENU_HEIGHT)
                .show(ui, |ui| {
                    for choice in choices {
                        if ui
                            .selectable_label(value.as_str() == *choice, *choice)
                            .clicked()
                        {
                            *value = (*choice).to_string();
                            ui.close();
                        }
                    }
                });
        });
    });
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
        EditRequest {
            data_dir: PathBuf::from("."),
            environments: vec![environment],
            entry,
            environment: Some(0),
            kind: EntryKind::Command,
        }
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
    fn duplicate_becomes_new_entry() {
        let mut window = EditWindow::new(request(Some((0, EntryKind::Shortcut, 0))));
        window.duplicate();
        assert!(window.original.is_none());
        assert_eq!(window.form.name, "Close tab (copy)");
        assert!(window.is_dirty());
    }

    #[test]
    fn validation_errors() {
        let mut window = EditWindow::new(request(None));
        assert_eq!(window.try_save(), Err("Name: required".to_string()));
        window.form.name = "X".to_string();
        assert_eq!(window.try_save(), Err("Command: required".to_string()));
        window.form.kind = EntryKind::Shortcut;
        assert!(window.try_save().unwrap_err().starts_with("Keys:"));
        window.form.environment = " ".to_string();
        assert_eq!(window.try_save(), Err("Environment: required".to_string()));
    }

    #[test]
    fn categories_and_keywords() {
        let request = request(None);
        assert_eq!(categories(&request.environments[0]), ["Tabs", "Files"]);
        assert_eq!(split_keywords(" a, ,b ,"), ["a", "b"]);
    }
}
