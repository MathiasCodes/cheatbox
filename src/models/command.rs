use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

/// Type of command entry - matches Go model where Type field is "Command" or "Shortcut"
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CommandType {
    #[serde(rename = "Command")]
    ShellCommand,
    #[serde(rename = "Shortcut")]
    KeyboardShortcut,
}

/// Represents a single command/cheat sheet entry - compatible with Go YAML structure
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Command {
    /// The category of the command (matches Go field)
    #[serde(default)]
    pub category: String,
    
    /// The actual command string (matches Go field)
    pub command: String,
    
    /// Description of the command (matches Go field)
    pub description: String,
    
    /// The environment/context for the command (matches Go field, optional)
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub environment: String,
    
    /// Unique identifier for the command (matches Go field)
    pub id: String,
    
    /// Last modification time (matches Go field, optional, ISO8601)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified: Option<DateTime<Utc>>,
    
    /// Name of the command (matches Go field - this is the title/display name)
    pub name: String,
    
    /// Tags associated with the command (matches Go field, optional)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    
    /// Type of the entry (matches Go field - "Command" or "Shortcut")
    #[serde(rename = "type")]
    pub command_type: CommandType,
}

impl Command {
    /// Create a new command - compatible with Go model structure
    pub fn new(
        id: String,
        command_type: CommandType,
        name: String,
        description: String,
        command: String,
        environment: String,
    ) -> Self {
        Self {
            category: String::new(),
            command,
            description,
            environment,
            id,
            modified: None,
            name,
            tags: Vec::new(),
            command_type,
        }
    }
    
    /// Check if this is a shell command
    pub fn is_shell_command(&self) -> bool {
        matches!(self.command_type, CommandType::ShellCommand)
    }
    
    /// Check if this is a keyboard shortcut
    pub fn is_keyboard_shortcut(&self) -> bool {
        matches!(self.command_type, CommandType::KeyboardShortcut)
    }

    /// Check if the command matches a search query
    pub fn matches_search(&self, query: &str) -> bool {
        let query_lower = query.to_lowercase();
        self.name.to_lowercase().contains(&query_lower)
            || self.description.to_lowercase().contains(&query_lower)
            || self.command.to_lowercase().contains(&query_lower)
            || self.tags.iter().any(|tag| tag.to_lowercase().contains(&query_lower))
            || self.category.to_lowercase().contains(&query_lower)
    }

    /// Check if the command belongs to a specific environment
    pub fn matches_environment(&self, environment: &str) -> bool {
        self.environment.eq_ignore_ascii_case(environment)
    }

    /// Get the display title (alias for name field to match Go model)
    pub fn title(&self) -> &str {
        &self.name
    }

    /// Set the display title (alias for name field to match Go model)
    pub fn set_title(&mut self, title: String) {
        self.name = title;
    }
}

impl Default for Command {
    fn default() -> Self {
        Self {
            category: String::new(),
            command: String::new(),
            description: String::new(),
            environment: String::new(),
            id: String::new(),
            modified: None,
            name: String::new(),
            tags: Vec::new(),
            command_type: CommandType::ShellCommand,
        }
    }
}
