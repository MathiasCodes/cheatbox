use crate::models::Command;

/// Represents the different screens/states of the application
#[derive(Debug, Clone, PartialEq)]
pub enum AppState {
    /// Main menu / landing screen
    MainMenu,
    /// List of all commands with filtering options
    CommandList {
        selected_index: usize,
        filter_query: String,
    },
    /// Viewing a specific command in detail
    CommandView {
        command_id: usize,
    },
    /// Creating or editing a command
    CommandEdit {
        command_id: Option<usize>, // None for new command
        form_state: CommandFormState,
    },
    /// Search mode with live filtering
    Search {
        query: String,
        results: Vec<usize>, // Command IDs matching the search
    },
    /// Environment filter tabs
    EnvironmentFilter {
        selected_environment: Option<String>,
    },
    /// Confirmation dialog for destructive actions
    Confirm {
        message: String,
        action: ConfirmAction,
    },
    /// Help screen showing keybindings
    Help,
}

/// Form state for creating/editing commands
#[derive(Debug, Clone, PartialEq)]
pub struct CommandFormState {
    pub title: String,
    pub description: String,
    pub command: String,
    pub shortcuts: Vec<String>,
    pub environment: String,
    pub tags: Vec<String>,
    pub focused_field: FormField,
}

#[derive(Debug, Clone, PartialEq)]
pub enum FormField {
    Title,
    Description,
    Command,
    Shortcuts,
    Environment,
    Tags,
}

/// Actions that require user confirmation
#[derive(Debug, Clone, PartialEq)]
pub enum ConfirmAction {
    DeleteCommand(usize),
    Exit,
    ClearAllData,
}

/// Main application struct managing state and data
pub struct App {
    /// Current application state
    pub state: AppState,
    /// Flag to signal application should exit
    pub should_exit: bool,
    /// All commands in the application
    pub commands: Vec<Command>,
    /// Available environments (e.g., "bash", "powershell", "git")
    pub environments: Vec<String>,
}

impl App {
    /// Create a new application instance
    pub fn new() -> Self {
        Self {
            state: AppState::MainMenu,
            should_exit: false,
            commands: Vec::new(),
            environments: vec![
                "bash".to_string(),
                "powershell".to_string(),
                "git".to_string(),
                "docker".to_string(),
                "kubernetes".to_string(),
                "general".to_string(),
            ],
        }
    }

    /// Transition to a new state
    pub fn transition_to(&mut self, new_state: AppState) {
        self.state = new_state;
    }

    /// Go back to the previous logical state
    pub fn go_back(&mut self) {
        self.state = match &self.state {
            AppState::CommandList { .. } => AppState::MainMenu,
            AppState::CommandView { .. } => AppState::CommandList {
                selected_index: 0,
                filter_query: String::new(),
            },
            AppState::CommandEdit { .. } => AppState::CommandList {
                selected_index: 0,
                filter_query: String::new(),
            },
            AppState::Search { .. } => AppState::MainMenu,
            AppState::EnvironmentFilter { .. } => AppState::CommandList {
                selected_index: 0,
                filter_query: String::new(),
            },
            AppState::Help => AppState::MainMenu,
            _ => AppState::MainMenu,
        };
    }

    /// Request application exit
    pub fn request_exit(&mut self) {
        self.should_exit = true;
    }

    /// Check if we're in a state where we can exit directly
    pub fn can_exit_directly(&self) -> bool {
        matches!(self.state, AppState::MainMenu)
    }

    /// Get the title for the current state
    pub fn current_state_title(&self) -> String {
        match &self.state {
            AppState::MainMenu => "Cheatbox-Rust".to_string(),
            AppState::CommandList { .. } => "Command List".to_string(),
            AppState::CommandView { .. } => "Command Details".to_string(),
            AppState::CommandEdit { command_id, .. } => {
                if command_id.is_some() {
                    "Edit Command".to_string()
                } else {
                    "New Command".to_string()
                }
            }
            AppState::Search { .. } => "Search Commands".to_string(),
            AppState::EnvironmentFilter { .. } => "Filter by Environment".to_string(),
            AppState::Confirm { .. } => "Confirm Action".to_string(),
            AppState::Help => "Help".to_string(),
        }
    }

    /// Get available keybindings for the current state
    pub fn current_keybindings(&self) -> Vec<(&str, &str)> {
        match &self.state {
            AppState::MainMenu => vec![
                ("l", "List Commands"),
                ("n", "New Command"),
                ("/", "Search"),
                ("h", "Help"),
                ("q", "Quit"),
            ],
            AppState::CommandList { .. } => vec![
                ("↑↓", "Navigate"),
                ("Enter", "View"),
                ("e", "Edit"),
                ("d", "Delete"),
                ("n", "New"),
                ("f", "Filter"),
                ("/", "Search"),
                ("Esc", "Back"),
            ],
            AppState::CommandView { .. } => vec![
                ("e", "Edit"),
                ("d", "Delete"),
                ("c", "Copy"),
                ("Esc", "Back"),
            ],
            AppState::CommandEdit { .. } => vec![
                ("Tab", "Next Field"),
                ("Shift+Tab", "Prev Field"),
                ("F10", "Save"),
                ("Esc", "Cancel"),
            ],
            AppState::Search { .. } => vec![
                ("Type", "Search"),
                ("Enter", "Go to Results"),
                ("Esc", "Cancel"),
            ],
            AppState::EnvironmentFilter { .. } => vec![
                ("↑↓", "Navigate"),
                ("Enter", "Select"),
                ("Esc", "Back"),
            ],
            AppState::Confirm { .. } => vec![
                ("y", "Yes"),
                ("n", "No"),
                ("Esc", "Cancel"),
            ],
            AppState::Help => vec![
                ("Esc", "Back"),
            ],
        }
    }
}

impl Default for App {
    fn default() -> Self {
        Self::new()
    }
}

impl CommandFormState {
    /// Create a new empty form state
    pub fn new() -> Self {
        Self {
            title: String::new(),
            description: String::new(),
            command: String::new(),
            shortcuts: Vec::new(),
            environment: String::new(),
            tags: Vec::new(),
            focused_field: FormField::Title,
        }
    }

    /// Create form state from an existing command
    pub fn from_command(command: &Command) -> Self {
        Self {
            title: command.title.clone(),
            description: command.description.clone(),
            command: command.command.clone(),
            shortcuts: command.shortcuts.clone(),
            environment: command.environment.clone(),
            tags: command.tags.clone(),
            focused_field: FormField::Title,
        }
    }

    /// Move focus to the next field
    pub fn focus_next(&mut self) {
        self.focused_field = match self.focused_field {
            FormField::Title => FormField::Description,
            FormField::Description => FormField::Command,
            FormField::Command => FormField::Shortcuts,
            FormField::Shortcuts => FormField::Environment,
            FormField::Environment => FormField::Tags,
            FormField::Tags => FormField::Title,
        };
    }

    /// Move focus to the previous field
    pub fn focus_previous(&mut self) {
        self.focused_field = match self.focused_field {
            FormField::Title => FormField::Tags,
            FormField::Description => FormField::Title,
            FormField::Command => FormField::Description,
            FormField::Shortcuts => FormField::Command,
            FormField::Environment => FormField::Shortcuts,
            FormField::Tags => FormField::Environment,
        };
    }

    /// Check if the form is valid and can be saved
    pub fn is_valid(&self) -> bool {
        !self.title.trim().is_empty() && !self.command.trim().is_empty()
    }
}

impl Default for CommandFormState {
    fn default() -> Self {
        Self::new()
    }
}
