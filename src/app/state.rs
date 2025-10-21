use crate::models::{Command, CommandType};
use crate::ui::components::CommandListState;
use chrono::Utc;

/// Actions that can be confirmed
#[derive(Debug, Clone, PartialEq)]
pub enum ConfirmAction {
    /// Delete a command by its ID
    DeleteCommand(String),
}

/// Application states
#[derive(Debug, Clone, PartialEq)]
pub enum AppState {
    /// Main view showing command list
    MainView {
        selected_index: usize,
        filter_query: String,
    },
    /// Create new command form
    CreateCommand {
        form_state: CommandFormState,
    },
    /// Edit existing command form
    EditCommand {
        command_id: String,
        form_state: CommandFormState,
    },
    /// Confirmation dialog
    Confirm {
        message: String,
        action: ConfirmAction,
    },
}

/// Possible form fields for command creation/editing
#[derive(Debug, Clone, PartialEq)]
pub enum FormField {
    CommandType,
    Name,        // Changed from Title to Name to match Go model
    Description,
    Command,
    Environment,
    Category,    // Added to match Go model
    Tags,
}

/// Form state for creating/editing commands
#[derive(Debug, Clone, PartialEq)]
pub struct CommandFormState {
    /// Type of command being created/edited
    pub command_type: CommandType,
    /// Current focus field
    pub focused_field: FormField,
    /// Form fields
    pub name: String,          // Changed from title to name to match Go model
    pub description: String,
    pub command: String,
    pub environment: String,
    pub category: String,      // Added to match Go model
    pub tags: String,          // Comma-separated tags as string for easier editing
}

impl CommandFormState {
    /// Create a new empty form state
    pub fn new() -> Self {
        Self {
            command_type: CommandType::ShellCommand,
            focused_field: FormField::CommandType,
            name: String::new(),
            description: String::new(),
            command: String::new(),
            environment: String::new(),
            category: String::new(),
            tags: String::new(),
        }
    }

    /// Create form state from an existing command
    pub fn from_command(command: &Command) -> Self {
        Self {
            command_type: command.command_type.clone(),
            focused_field: FormField::CommandType,
            name: command.name.clone(),
            description: command.description.clone(),
            command: command.command.clone(),
            environment: command.environment.clone(),
            category: command.category.clone(),
            tags: command.tags.join(", "),
        }
    }

    /// Move focus to the next field
    pub fn focus_next(&mut self) {
        self.focused_field = match (&self.focused_field, &self.command_type) {
            (FormField::CommandType, _) => FormField::Name,
            (FormField::Name, _) => FormField::Description,
            (FormField::Description, _) => FormField::Command,
            (FormField::Command, _) => FormField::Environment,
            (FormField::Environment, _) => FormField::Category,
            (FormField::Category, _) => FormField::Tags,
            (FormField::Tags, _) => FormField::CommandType,
        };
    }

    /// Move focus to the previous field
    pub fn focus_previous(&mut self) {
        self.focused_field = match (&self.focused_field, &self.command_type) {
            (FormField::CommandType, _) => FormField::Tags,
            (FormField::Name, _) => FormField::CommandType,
            (FormField::Description, _) => FormField::Name,
            (FormField::Command, _) => FormField::Description,
            (FormField::Environment, _) => FormField::Command,
            (FormField::Category, _) => FormField::Environment,
            (FormField::Tags, _) => FormField::Category,
        };
    }

    /// Convert form state to command
    pub fn to_command(&self, id: String) -> Command {
        let tags: Vec<String> = if self.tags.is_empty() {
            Vec::new()
        } else {
            self.tags.split(',').map(|s| s.trim().to_string()).collect()
        };

        Command {
            category: self.category.clone(),
            command: self.command.clone(),
            description: self.description.clone(),
            environment: self.environment.clone(),
            id,
            modified: Some(Utc::now()),
            name: self.name.clone(),
            tags,
            command_type: self.command_type.clone(),
        }
    }
}

/// Main application state
pub struct App {
    /// Current application state
    pub state: AppState,
    /// Flag to signal application should exit
    pub should_exit: bool,
    /// All commands in the application
    pub commands: Vec<Command>,
    /// Number of commands loaded (for display in status bar)
    pub loaded_count: Option<usize>,
    /// Command list widget state
    pub command_list_state: CommandListState,
}

impl App {
    /// Create a new application instance
    pub fn new() -> Self {
        Self {
            state: AppState::MainView {
                selected_index: 0,
                filter_query: String::new(),
            },
            should_exit: false,
            commands: Vec::new(),
            loaded_count: None,
            command_list_state: CommandListState::new(),
        }
    }

    /// Get the currently selected command index from the command list widget
    pub fn get_selected_command_index(&self) -> Option<usize> {
        if self.commands.is_empty() {
            return None;
        }
        
        // For now, return the selected index from MainView state
        // The command list widget will be updated to sync with this
        match &self.state {
            AppState::MainView { selected_index, .. } => {
                if *selected_index < self.commands.len() {
                    Some(*selected_index)
                } else {
                    None
                }
            }
            _ => None,
        }
    }

    /// Returns the title for the current state
    pub fn current_state_title(&self) -> &'static str {
        match &self.state {
            AppState::MainView { .. } => "Cheatbox-Rust",
            AppState::CreateCommand { .. } => "Create Command",
            AppState::EditCommand { .. } => "Edit Command", 
            AppState::Confirm { .. } => "Confirm",
        }
    }

    /// Returns keybindings available in the current state
    pub fn current_keybindings(&self) -> Vec<(&'static str, &'static str)> {
        match &self.state {
            AppState::MainView { .. } => vec![
                ("↑↓", "Navigate"),
                ("n", "New"),
                ("e", "Edit"),
                ("d", "Delete"),
                ("q", "Quit"),
            ],
            AppState::CreateCommand { form_state } | AppState::EditCommand { form_state, .. } => {
                let mut bindings = vec![
                    ("Tab", "Next Field"),
                    ("F10", "Save"),
                    ("Esc", "Cancel"),
                ];
                if form_state.command_type == CommandType::KeyboardShortcut {
                    bindings.push(("F2", "Capture Shortcut"));
                }
                bindings
            }
            AppState::Confirm { .. } => vec![
                ("y", "Yes"),
                ("n", "No"),
                ("Esc", "Cancel"),
            ],
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for CommandFormState {
    fn default() -> Self {
        Self::new()
    }
}
