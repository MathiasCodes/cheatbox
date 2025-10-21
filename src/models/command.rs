use serde::{Deserialize, Serialize};

/// Represents a single command/cheat sheet entry
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Command {
    /// Unique identifier
    pub id: usize,
    /// Display title of the command
    pub title: String,
    /// Detailed description
    pub description: String,
    /// The actual command to execute
    pub command: String,
    /// Keyboard shortcuts associated with this command
    pub shortcuts: Vec<String>,
    /// Environment/context (e.g., "bash", "git", "docker")
    pub environment: String,
    /// Tags for categorization
    pub tags: Vec<String>,
    /// Creation timestamp
    pub created_at: Option<String>,
    /// Last modified timestamp
    pub updated_at: Option<String>,
}

impl Command {
    /// Create a new command
    pub fn new(
        id: usize,
        title: String,
        description: String,
        command: String,
        environment: String,
    ) -> Self {
        Self {
            id,
            title,
            description,
            command,
            shortcuts: Vec::new(),
            environment,
            tags: Vec::new(),
            created_at: None,
            updated_at: None,
        }
    }

    /// Check if the command matches a search query
    pub fn matches_search(&self, query: &str) -> bool {
        let query_lower = query.to_lowercase();
        self.title.to_lowercase().contains(&query_lower)
            || self.description.to_lowercase().contains(&query_lower)
            || self.command.to_lowercase().contains(&query_lower)
            || self.tags.iter().any(|tag| tag.to_lowercase().contains(&query_lower))
    }

    /// Check if the command belongs to a specific environment
    pub fn matches_environment(&self, environment: &str) -> bool {
        self.environment.eq_ignore_ascii_case(environment)
    }
}

impl Default for Command {
    fn default() -> Self {
        Self {
            id: 0,
            title: String::new(),
            description: String::new(),
            command: String::new(),
            shortcuts: Vec::new(),
            environment: "general".to_string(),
            tags: Vec::new(),
            created_at: None,
            updated_at: None,
        }
    }
}
