//! The settings of an environment in the edit window: name, description,
//! operating system and the lists of the `detect` section.

use std::path::{Path, PathBuf};

use cheatbox::core::{
    Detect, Environment, EnvironmentLocation, EnvironmentValues, Foreground, Os, WriteError,
    create_environment_from_settings, delete_environment, file_name_for_environment,
    update_environment,
};
use egui::{Align, Button, Id, Layout, RichText, TextEdit, Ui, vec2};

use super::display::{entries_of, entry_count, short_path};
use super::edit_window::{ALL, DESCRIPTION, LINUX, NAME, OPERATING_SYSTEM, REQUIRED, WINDOWS};
use super::{theme, widgets};
use crate::platform;

const NAME_TAKEN: &str = "Another environment has this name";
const NOT_SAVED: &str = "the environment has not been saved yet";
const OS_HINT: &str =
    "Default for entries without their own; entries of the other system are not shown";
const WINDOWS_APPLICATIONS: &str = "Windows applications";
const WINDOWS_APPLICATIONS_HINT: &str = "Process image names, for example firefox.exe";
const KDE_CLASSES: &str = "KDE window classes";
const KDE_CLASSES_HINT: &str = "Window resource classes, for example firefox";
const TITLES: &str = "Window titles";
const TITLES_HINT: &str = "* stands for any text, for example Yazi: *";
const ADD: &str = "Add";
const ADD_HINT: &str = "Add an empty row";
const ADD_CURRENT: &str = "Add current";
const NO_FOREGROUND: &str = "No window was in the foreground when the popup opened";
const ALREADY_ADDED: &str = "The value of the window in the foreground is already in the list";
const REMOVE_SYMBOL: &str = "×";
const REMOVE: &str = "Remove";
#[cfg(windows)]
const TRASH: &str = "recycle bin";
#[cfg(not(windows))]
const TRASH: &str = "trash";

fn add_current_hint(value: &str) -> String {
    format!("Add “{value}” from the window that was in the foreground")
}

/// The file and the number of entries of an environment, for example
/// "firefox.toml · 42 entries".
pub(super) fn file_and_entries(environment: &Environment, data_dir: &Path) -> String {
    format!(
        "{} · {}",
        short_path(&environment.source, data_dir),
        entry_count(environment)
    )
}

pub(super) fn new_file_hint(file_name: &str) -> String {
    format!("New environment, saved as {file_name}")
}

/// The hint while the name of `environment`, stored in `file`, differs from the
/// saved one.
fn rename_hint(environment: &Environment, file: &str) -> String {
    let entries = match entries_of(environment) {
        0 => "the environment".to_string(),
        1 => "the environment of its entry".to_string(),
        count => format!("the environment of all {count} entries"),
    };
    format!("Renames {entries}; the file stays {file}.")
}

/// The question that confirms deleting environment `name` with `entries`
/// entries, stored in `file`.
fn delete_question(name: &str, entries: usize, file: &str) -> String {
    let entries = match entries {
        0 => String::new(),
        1 => " and its entry".to_string(),
        count => format!(" and its {count} entries"),
    };
    format!("Delete the environment ‘{name}’{entries}? The file {file} is moved to the {TRASH}.")
}

/// What to open in the edit window's environment settings.
pub struct EnvironmentRequest {
    pub data_dir: PathBuf,
    /// The environment as loaded by the popup; `None` for a new environment.
    pub environment: Option<Environment>,
    /// Names of all other environments, for the uniqueness check.
    pub other_names: Vec<String>,
    /// The window that was in the foreground when the popup opened.
    pub foreground: Option<Foreground>,
}

impl EnvironmentRequest {
    /// Request for the settings of `environments[index]`, or of a new environment
    /// if `index` is `None`.
    pub fn new(
        data_dir: &Path,
        environments: &[Environment],
        index: Option<usize>,
        foreground: Option<Foreground>,
    ) -> Self {
        EnvironmentRequest {
            data_dir: data_dir.to_path_buf(),
            environment: index.and_then(|index| environments.get(index)).cloned(),
            other_names: environments
                .iter()
                .enumerate()
                .filter(|&(other, _)| Some(other) != index)
                .map(|(_, other)| other.name.clone())
                .collect(),
            foreground,
        }
    }
}

/// Why the settings were not saved.
#[derive(Debug)]
pub enum SettingsError {
    /// Fields are missing or invalid; the errors are shown at the fields.
    Fields,
    /// The data file could not be written.
    Write(WriteError),
}

/// A list of the `detect` section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum List {
    Windows,
    Kde,
    Title,
}

impl List {
    const ALL: [List; 3] = [List::Windows, List::Kde, List::Title];

    fn label(self) -> &'static str {
        match self {
            List::Windows => WINDOWS_APPLICATIONS,
            List::Kde => KDE_CLASSES,
            List::Title => TITLES,
        }
    }

    fn hint(self) -> &'static str {
        match self {
            List::Windows => WINDOWS_APPLICATIONS_HINT,
            List::Kde => KDE_CLASSES_HINT,
            List::Title => TITLES_HINT,
        }
    }

    fn values(self, detect: &Detect) -> &[String] {
        match self {
            List::Windows => &detect.windows,
            List::Kde => &detect.kde,
            List::Title => &detect.title,
        }
    }

    fn values_mut(self, detect: &mut Detect) -> &mut Vec<String> {
        match self {
            List::Windows => &mut detect.windows,
            List::Kde => &mut detect.kde,
            List::Title => &mut detect.title,
        }
    }

    /// Id of the text field of row `index`.
    fn row_id(self, index: usize) -> Id {
        Id::unique(("environment_list", self as usize, index))
    }
}

/// The editable settings.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Form {
    name: String,
    description: String,
    os: Option<Os>,
    detect: Detect,
}

/// State of the environment settings.
pub struct EnvironmentEditor {
    os: Os,
    data_dir: PathBuf,
    /// The environment as loaded, for the checks before saving or deleting;
    /// `None` for a new environment.
    environment: Option<Environment>,
    other_names: Vec<String>,
    foreground: Option<Foreground>,
    form: Form,
    initial: Form,
    name_error: Option<&'static str>,
    /// The text field that gets the focus in the next frame.
    focus: Option<Id>,
}

impl EnvironmentEditor {
    pub fn new(request: EnvironmentRequest) -> Self {
        let environment = request.environment;
        let form = match &environment {
            Some(environment) => Form {
                name: environment.name.clone(),
                description: environment.description.clone().unwrap_or_default(),
                os: environment.os,
                detect: environment.detect.clone(),
            },
            None => Form {
                name: String::new(),
                description: String::new(),
                os: None,
                detect: Detect::default(),
            },
        };
        EnvironmentEditor {
            os: Os::current(),
            data_dir: request.data_dir,
            environment,
            other_names: request.other_names,
            foreground: request.foreground,
            initial: form.clone(),
            form,
            name_error: None,
            focus: Some(Id::unique("environment_name")),
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.form != self.initial
    }

    /// Whether the settings are those of a new environment.
    pub fn is_new(&self) -> bool {
        self.environment.is_none()
    }

    /// The muted line below the title: the file and the number of entries, or
    /// the file a new environment is saved as.
    fn file_line(&self) -> Option<String> {
        match &self.environment {
            Some(environment) => Some(file_and_entries(environment, &self.data_dir)),
            None => {
                let name = self.form.name.trim();
                (!name.is_empty()).then(|| new_file_hint(&file_name_for_environment(name)))
            }
        }
    }

    /// The hint below the name while it differs from the saved one.
    fn name_hint(&self) -> Option<String> {
        let environment = self.environment.as_ref()?;
        (self.form.name.trim() != environment.name).then(|| {
            rename_hint(
                environment,
                &short_path(&environment.source, &self.data_dir),
            )
        })
    }

    pub fn ui(&mut self, ui: &mut Ui) {
        if let Some(line) = self.file_line() {
            ui.label(RichText::new(line).small().weak());
        }
        let name_id = Id::unique("environment_name");
        let name_hint = self.name_hint();
        let response = widgets::form_field(
            ui,
            NAME,
            name_hint.as_deref(),
            self.name_error,
            |ui, label| {
                ui.add(
                    TextEdit::singleline(&mut self.form.name)
                        .id(name_id)
                        .desired_width(f32::INFINITY),
                )
                .labelled_by(label)
            },
        );
        if response.changed() {
            self.name_error = None;
        }

        widgets::form_field(ui, DESCRIPTION, None, None, |ui, label| {
            ui.add(TextEdit::singleline(&mut self.form.description).desired_width(f32::INFINITY))
                .labelled_by(label);
        });

        widgets::form_field(ui, OPERATING_SYSTEM, Some(OS_HINT), None, |ui, _| {
            ui.horizontal(|ui| {
                ui.radio_value(&mut self.form.os, None, ALL);
                ui.radio_value(&mut self.form.os, Some(Os::Windows), WINDOWS);
                ui.radio_value(&mut self.form.os, Some(Os::Linux), LINUX);
            });
        });

        for list in List::ALL {
            self.list_ui(ui, list);
        }

        if let Some(id) = self.focus.take() {
            ui.memory_mut(|memory| memory.request_focus(id));
        }
    }

    /// One list of the `detect` section: a row per value with a button that
    /// removes it, then the buttons that add rows.
    fn list_ui(&mut self, ui: &mut Ui, list: List) {
        let current = self.current(list);
        let already_added = current
            .as_deref()
            .is_some_and(|value| self.contains(list, value));
        let offers_current = list == List::Title || list == self.platform_list();
        let values = list.values_mut(&mut self.form.detect);
        let mut remove = None;
        let mut add = None;
        widgets::form_field(ui, list.label(), Some(list.hint()), None, |ui, label| {
            for (index, value) in values.iter_mut().enumerate() {
                ui.horizontal(|ui| {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let button = Button::new(REMOVE_SYMBOL)
                            .min_size(vec2(theme::CONTROL_HEIGHT, theme::CONTROL_HEIGHT));
                        if ui.add(button).on_hover_text(REMOVE).clicked() {
                            remove = Some(index);
                        }
                        ui.add(
                            TextEdit::singleline(value)
                                .id(list.row_id(index))
                                .desired_width(f32::INFINITY),
                        )
                        .labelled_by(label);
                    });
                });
            }
            ui.horizontal(|ui| {
                if ui.button(ADD).on_hover_text(ADD_HINT).clicked() {
                    add = Some(String::new());
                }
                if offers_current {
                    let enabled = current.is_some() && !already_added;
                    let response = ui.add_enabled(enabled, Button::new(ADD_CURRENT));
                    let response = match (&current, already_added) {
                        (None, _) => response.on_disabled_hover_text(NO_FOREGROUND),
                        (Some(_), true) => response.on_disabled_hover_text(ALREADY_ADDED),
                        (Some(value), false) => response.on_hover_text(add_current_hint(value)),
                    };
                    if response.clicked() {
                        add = current.clone();
                    }
                }
            });
        });
        if let Some(index) = remove {
            values.remove(index);
        }
        if let Some(value) = add {
            values.push(value);
            self.focus = Some(list.row_id(values.len() - 1));
        }
    }

    /// The list of the applications of the current platform.
    fn platform_list(&self) -> List {
        match self.os {
            Os::Windows => List::Windows,
            Os::Linux => List::Kde,
        }
    }

    /// The value "Add current" adds to `list`, if any: the application or the title
    /// of the window that was in the foreground.
    fn current(&self, list: List) -> Option<String> {
        let foreground = self.foreground.as_ref()?;
        let value = match list {
            List::Title => &foreground.title,
            list if list == self.platform_list() => &foreground.application,
            _ => return None,
        };
        (!value.is_empty()).then(|| value.clone())
    }

    /// Whether `list` contains `value`, ignoring case and surrounding white space.
    fn contains(&self, list: List, value: &str) -> bool {
        let value = value.trim().to_lowercase();
        list.values(&self.form.detect)
            .iter()
            .any(|existing| existing.trim().to_lowercase() == value)
    }

    /// Validates and saves the settings.
    pub fn save(&mut self) -> Result<(), SettingsError> {
        let name = self.form.name.trim();
        self.name_error = if name.is_empty() {
            Some(REQUIRED)
        } else if self
            .other_names
            .iter()
            .any(|other| other.trim().to_lowercase() == name.to_lowercase())
        {
            Some(NAME_TAKEN)
        } else {
            None
        };
        if self.name_error.is_some() {
            return Err(SettingsError::Fields);
        }
        let description = self.form.description.trim();
        let values = EnvironmentValues {
            name: name.to_string(),
            description: (!description.is_empty()).then(|| description.to_string()),
            os: self.form.os,
            detect: self.form.detect.clone(),
        };
        match &self.environment {
            Some(environment) => update_environment(&EnvironmentLocation::of(environment), &values),
            None => create_environment_from_settings(&self.data_dir, &values).map(|_| ()),
        }
        .map_err(SettingsError::Write)
    }

    /// The question that confirms deleting the environment, naming its entries
    /// and its file; `None` for a new environment.
    pub fn delete_question(&self) -> Option<String> {
        let environment = self.environment.as_ref()?;
        Some(delete_question(
            &environment.name,
            entries_of(environment),
            &short_path(&environment.source, &self.data_dir),
        ))
    }

    /// Moves the data file of the environment to the trash, unless the
    /// environment has changed on disk since it was loaded; fails for a new
    /// environment, which has no file yet.
    pub fn delete(&self) -> Result<(), WriteError> {
        match &self.environment {
            Some(environment) => delete_environment(environment, platform::move_to_trash),
            None => Err(WriteError::Invalid(NOT_SAVED.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(foreground: Option<Foreground>) -> EnvironmentRequest {
        EnvironmentRequest {
            data_dir: PathBuf::from("."),
            environment: Some(Environment {
                name: "yazi".to_string(),
                source: PathBuf::from("yazi.toml"),
                detect: Detect {
                    title: vec!["Yazi: *".to_string()],
                    ..Detect::default()
                },
                ..Environment::default()
            }),
            other_names: vec!["Kitty".to_string()],
            foreground,
        }
    }

    fn foreground(application: &str, title: &str) -> Option<Foreground> {
        Some(Foreground {
            application: application.to_string(),
            title: title.to_string(),
        })
    }

    #[test]
    fn opens_unchanged() {
        let editor = EnvironmentEditor::new(request(None));
        assert_eq!(editor.form.name, "yazi");
        assert_eq!(editor.form.detect.title, ["Yazi: *"]);
        assert!(!editor.is_dirty());
    }

    #[test]
    fn name_is_required_and_unique() {
        let mut editor = EnvironmentEditor::new(request(None));
        editor.form.name = " ".to_string();
        assert!(matches!(editor.save(), Err(SettingsError::Fields)));
        assert_eq!(editor.name_error, Some(REQUIRED));
        editor.form.name = " kitty".to_string();
        assert!(matches!(editor.save(), Err(SettingsError::Fields)));
        assert_eq!(editor.name_error, Some(NAME_TAKEN));
    }

    #[test]
    fn current_values_come_from_the_foreground_window() {
        let mut editor = EnvironmentEditor::new(request(foreground("kitty.exe", "Yazi: ~")));
        editor.os = Os::Windows;
        assert_eq!(editor.current(List::Windows).as_deref(), Some("kitty.exe"));
        assert_eq!(editor.current(List::Kde), None);
        assert_eq!(editor.current(List::Title).as_deref(), Some("Yazi: ~"));
        assert!(!editor.contains(List::Title, "Yazi: ~"));
        assert!(editor.contains(List::Title, " yazi: * "));

        editor.os = Os::Linux;
        assert_eq!(editor.current(List::Kde).as_deref(), Some("kitty.exe"));
        assert_eq!(editor.current(List::Windows), None);
    }

    #[test]
    fn delete_question_names_entries_and_file() {
        assert_eq!(
            delete_question("Yazi", 0, "yazi.toml"),
            format!("Delete the environment ‘Yazi’? The file yazi.toml is moved to the {TRASH}.")
        );
        assert!(delete_question("Yazi", 1, "yazi.toml").contains("‘Yazi’ and its entry?"));
        assert!(delete_question("Yazi", 42, "yazi.toml").contains("‘Yazi’ and its 42 entries?"));
        let mut request = request(None);
        request.data_dir = PathBuf::from("/data");
        if let Some(environment) = &mut request.environment {
            environment.source = PathBuf::from("/data/yazi.toml");
        }
        let editor = EnvironmentEditor::new(request);
        assert_eq!(
            editor.delete_question(),
            Some(delete_question("yazi", 0, "yazi.toml"))
        );
    }

    #[test]
    fn new_environment_starts_empty_and_names_its_file() {
        let environments = [Environment {
            name: "Kitty".to_string(),
            ..Environment::default()
        }];
        let request = EnvironmentRequest::new(Path::new("."), &environments, None, None);
        assert_eq!(request.other_names, ["Kitty"]);
        let mut editor = EnvironmentEditor::new(request);
        assert!(editor.is_new());
        assert!(!editor.is_dirty());
        assert_eq!(editor.file_line(), None);
        assert_eq!(editor.delete_question(), None);
        editor.form.name = "Lazy Git".to_string();
        assert_eq!(
            editor.file_line().as_deref(),
            Some("New environment, saved as lazy-git.toml")
        );
        assert_eq!(editor.name_hint(), None);
    }

    #[test]
    fn renaming_shows_a_hint() {
        let mut editor = EnvironmentEditor::new(request(None));
        assert_eq!(editor.file_line().as_deref(), Some("yazi.toml · 0 entries"));
        assert_eq!(editor.name_hint(), None);
        editor.form.name = "Yazi 2".to_string();
        assert_eq!(
            editor.name_hint().as_deref(),
            Some("Renames the environment; the file stays yazi.toml.")
        );
        let environment = Environment {
            commands: vec![Default::default(); 2],
            ..Environment::default()
        };
        assert_eq!(
            rename_hint(&environment, "x.toml"),
            "Renames the environment of all 2 entries; the file stays x.toml."
        );
    }

    #[test]
    fn nothing_is_current_without_a_foreground_window() {
        let editor = EnvironmentEditor::new(request(foreground("", "")));
        assert_eq!(editor.current(List::Title), None);
        let editor = EnvironmentEditor::new(request(None));
        assert_eq!(editor.current(List::Title), None);
    }
}
