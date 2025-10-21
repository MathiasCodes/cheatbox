use std::path::{Path, PathBuf};
use std::fs;
use anyhow::{Context, Result};
use crate::models::{Command, CommandType};

/// Storage service for reading and writing command data
pub struct StorageService {
    /// Base data directory (e.g., %HOME%/Cheatbox-Data/)
    data_dir: PathBuf,
}

impl StorageService {
    /// Create a new storage service with the default data directory
    pub fn new() -> Result<Self> {
        let home = dirs::home_dir()
            .context("Failed to get home directory")?;
        let data_dir = home.join("Cheatbox-Data");
        
        Ok(Self { data_dir })
    }

    /// Create a new storage service with a custom data directory
    pub fn with_data_dir<P: AsRef<Path>>(data_dir: P) -> Self {
        Self {
            data_dir: data_dir.as_ref().to_path_buf(),
        }
    }

    /// Get the path to the Commands folder
    pub fn commands_dir(&self) -> PathBuf {
        self.data_dir.join("Commands")
    }

    /// Get the path to the Shortcuts folder
    pub fn shortcuts_dir(&self) -> PathBuf {
        self.data_dir.join("Shortcuts")
    }

    /// Find all YAML files in the Commands folder
    pub fn find_command_files(&self) -> Result<Vec<PathBuf>> {
        self.find_yaml_files(&self.commands_dir())
    }

    /// Find all YAML files in the Shortcuts folder
    pub fn find_shortcut_files(&self) -> Result<Vec<PathBuf>> {
        self.find_yaml_files(&self.shortcuts_dir())
    }

    /// Find all YAML files in both Commands and Shortcuts folders
    pub fn find_all_files(&self) -> Result<Vec<PathBuf>> {
        let mut files = Vec::new();
        
        // Add command files
        if let Ok(command_files) = self.find_command_files() {
            files.extend(command_files);
        }
        
        // Add shortcut files
        if let Ok(shortcut_files) = self.find_shortcut_files() {
            files.extend(shortcut_files);
        }
        
        Ok(files)
    }

    /// Find all YAML files in a given directory
    fn find_yaml_files<P: AsRef<Path>>(&self, dir: P) -> Result<Vec<PathBuf>> {
        let dir = dir.as_ref();
        
        // Return empty vec if directory doesn't exist
        if !dir.exists() {
            return Ok(Vec::new());
        }

        let mut yaml_files = Vec::new();

        for entry in fs::read_dir(dir)
            .context(format!("Failed to read directory: {}", dir.display()))? 
        {
            let entry = entry.context("Failed to read directory entry")?;
            let path = entry.path();

            // Check if it's a file with .yaml or .yml extension
            if path.is_file() {
                if let Some(ext) = path.extension() {
                    if ext == "yaml" || ext == "yml" {
                        yaml_files.push(path);
                    }
                }
            }
        }

        Ok(yaml_files)
    }

    /// Load a single command from a YAML file
    pub fn load_command_from_file<P: AsRef<Path>>(&self, path: P) -> Result<Command> {
        let path = path.as_ref();
        let contents = fs::read_to_string(path)
            .context(format!("Failed to read file: {}", path.display()))?;
        
        let command: Command = serde_saphyr::from_str(&contents)
            .context(format!("Failed to parse YAML file: {}", path.display()))?;
        
        Ok(command)
    }

    /// Load all commands from YAML files
    pub fn load_all_commands(&self) -> Result<Vec<Command>> {
        let mut commands = Vec::new();
        
        // Load commands from Commands folder
        for file_path in self.find_command_files()? {
            match self.load_command_from_file(&file_path) {
                Ok(mut command) => {
                    // Ensure the type is ShellCommand for files in Commands folder
                    if command.command_type != CommandType::ShellCommand {
                        command.command_type = CommandType::ShellCommand;
                    }
                    commands.push(command);
                }
                Err(e) => {
                    eprintln!("Warning: Failed to load command from {}: {}", 
                             file_path.display(), e);
                }
            }
        }
        
        // Load shortcuts from Shortcuts folder
        for file_path in self.find_shortcut_files()? {
            match self.load_command_from_file(&file_path) {
                Ok(mut command) => {
                    // Ensure the type is KeyboardShortcut for files in Shortcuts folder
                    if command.command_type != CommandType::KeyboardShortcut {
                        command.command_type = CommandType::KeyboardShortcut;
                    }
                    commands.push(command);
                }
                Err(e) => {
                    eprintln!("Warning: Failed to load shortcut from {}: {}", 
                             file_path.display(), e);
                }
            }
        }
        
        Ok(commands)
    }

    /// Save a command to a YAML file
    pub fn save_command(&self, command: &Command) -> Result<()> {
        // Determine the target directory based on command type
        let dir = match command.command_type {
            CommandType::ShellCommand => self.commands_dir(),
            CommandType::KeyboardShortcut => self.shortcuts_dir(),
        };

        // Create directory if it doesn't exist
        fs::create_dir_all(&dir)
            .context(format!("Failed to create directory: {}", dir.display()))?;

        // Create filename from command ID
        let filename = format!("{}.yaml", command.id);
        let file_path = dir.join(filename);

        // Serialize to YAML
        let yaml = serde_saphyr::to_string(command)
            .context("Failed to serialize command to YAML")?;

        // Write to file
        fs::write(&file_path, yaml)
            .context(format!("Failed to write file: {}", file_path.display()))?;

        Ok(())
    }

    /// Delete a command file by ID
    pub fn delete_command(&self, command_id: &str, command_type: CommandType) -> Result<()> {
        let dir = match command_type {
            CommandType::ShellCommand => self.commands_dir(),
            CommandType::KeyboardShortcut => self.shortcuts_dir(),
        };

        let filename = format!("{}.yaml", command_id);
        let file_path = dir.join(filename);

        if file_path.exists() {
            fs::remove_file(&file_path)
                .context(format!("Failed to delete file: {}", file_path.display()))?;
        }

        Ok(())
    }

    /// Initialize the data directory structure
    pub fn initialize(&self) -> Result<()> {
        fs::create_dir_all(self.commands_dir())
            .context("Failed to create Commands directory")?;
        fs::create_dir_all(self.shortcuts_dir())
            .context("Failed to create Shortcuts directory")?;
        Ok(())
    }

    /// Get the base data directory path
    pub fn data_dir(&self) -> &Path {
        &self.data_dir
    }
}

impl Default for StorageService {
    fn default() -> Self {
        Self::new().expect("Failed to create default StorageService")
    }
}