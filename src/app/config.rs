use serde::{Deserialize, Serialize};

/// Application configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    /// Path to the data file
    pub data_path: String,
    /// Theme configuration
    pub theme: ThemeConfig,
    /// Keybinding configuration
    pub keybindings: KeybindingConfig,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ThemeConfig {
    pub primary_color: String,
    pub secondary_color: String,
    pub accent_color: String,
    pub border_style: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KeybindingConfig {
    pub quit: String,
    pub back: String,
    pub search: String,
    pub new_command: String,
    pub edit: String,
    pub delete: String,
}

impl Config {
    /// Create a new configuration with default values
    pub fn new() -> Self {
        Self {
            data_path: "~/.cheatbox/commands.json".to_string(),
            theme: ThemeConfig::default(),
            keybindings: KeybindingConfig::default(),
        }
    }

    /// Load configuration from file
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        // TODO: Implement actual file loading
        Ok(Self::new())
    }

    /// Save configuration to file
    pub fn save(&self) -> Result<(), Box<dyn std::error::Error>> {
        // TODO: Implement actual file saving
        Ok(())
    }
}

impl Default for Config {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for ThemeConfig {
    fn default() -> Self {
        Self {
            primary_color: "cyan".to_string(),
            secondary_color: "white".to_string(),
            accent_color: "yellow".to_string(),
            border_style: "rounded".to_string(),
        }
    }
}

impl Default for KeybindingConfig {
    fn default() -> Self {
        Self {
            quit: "q".to_string(),
            back: "Esc".to_string(),
            search: "/".to_string(),
            new_command: "n".to_string(),
            edit: "e".to_string(),
            delete: "d".to_string(),
        }
    }
}
