# Cheatbox-Rust Technical Specification
This document outlines the proposed technical specification for implementing Cheatbox in Rust, focusing on folder structure, core modules, and key design decisions to ensure maintainability, testability, and performance.

## Overview
Cheatbox is a terminal-based application for managing and quickly accessing command-line snippets with associated keyboard shortcuts. The Rust implementation aims to replicate and enhance the functionality of the original Go version while adhering to Rust's best practices.

## UI Flow

The UI will be built using a terminal UI (TUI) framework such as `ratatui` and `crossterm`. The main screens and states are:

- **Main View**: Displays the list of commands, command detail bar, filter bar, environment tabs, and status/help bar.
- **Create Command**: A modal form for adding commands with fields for command text, description, environment, and keyboard shortcut.
- **Edit Command**: A modal form for adding or editing commands with fields for command text, description, environment, and keyboard shortcut.

The following diagram illustrates the UI state flow:

```
┌─────────────────────────────────────────────────────────────────┐
│                          Main View                              │
│  ┌───────────────────────────────────────────────────────────┐  │
│  │  Filter Bar: [/]                                          │  │
│  ├───────────────────────────────────────────────────────────┤  │
│  │  Command List:                                            │  │
│  │    • Shell Command 1                                      │  │
│  │    • Keyboard Shortcut 1                                  │  │
│  │    • Shell Command 2                                      │  │
│  ├───────────────────────────────────────────────────────────┤  │
│  │  Details: [selected command details]                      │  │
│  ├───────────────────────────────────────────────────────────┤  │
│  │  Status Bar: [n] New | [e] Edit | [d] Delete | [q] Quit   │  │
│  └───────────────────────────────────────────────────────────┘  │
└─────────────────────────────────────────────────────────────────┘
                     │             │             │
                     │             │             │
      [n] New        │             │ [e] Edit    │ [d] Delete
                     │             │             │
                     ▼             ▼             ▼
           ┌─────────────┐  ┌─────────────┐  ┌─────────────┐
           │   Create    │  │    Edit     │  │   Confirm   │
           │   Command   │  │   Command   │  │   Delete    │
           │   Modal     │  │   Modal     │  │   Dialog    │
           └─────────────┘  └─────────────┘  └─────────────┘
                     │             │             │
                     │             │             │
      [F10] Save or  │             │ [F10] Save  │ [y] Yes
      [Esc] Cancel   │             │ or Cancel   │ [n] No
                     │             │             │
                     ▼             ▼             ▼
           ┌─────────────────────────────────────────────┐
           │          Return to Main View                │
           └─────────────────────────────────────────────┘

State Transitions:
─────────────────
• Main View [n] → Create Command → [F10/Esc] → Main View
• Main View [e] → Edit Command → [F10/Esc] → Main View
• Main View [d] → Confirm Dialog → [y/n] → Main View
• Main View [q] → Exit Application

Form States:
────────────
• Create Command Form:
  - Command Type: [Shell Command | Keyboard Shortcut]
  - Title: [text input]
  - Description: [text input]
  - Command/Shortcut: [text input | F2 to capture]
  - Shortcuts (Shell Commands only): [text input]
  - Environment: [text input]
  - Tags: [comma-separated]
  
• Edit Command Form:
  - Same fields as Create Command
  - Pre-populated with existing command data
```


## Folder Structure Proposal

```
cheatbox-rust/
├── Cargo.toml                      # Project dependencies and metadata
├── Cargo.lock                      # Dependency lock file
├── README.md                       # Project documentation
├── LICENSE                         # License file
├── .gitignore                      # Git ignore patterns
├── config/
│   ├── default.toml               # Default configuration
│   └── keybindings.toml           # Key binding definitions
├── data/
│   ├── commands.json              # Sample command data
│   └── schema.json                # Data schema definition
├── src/
│   ├── main.rs                    # Application entry point
│   ├── lib.rs                     # Library root (if needed)
│   ├── app/
│   │   ├── mod.rs                 # App module declaration
│   │   ├── state.rs               # Application state management
│   │   ├── config.rs              # Configuration handling
│   │   └── events.rs              # Event handling system
│   ├── ui/
│   │   ├── mod.rs                 # UI module declaration
│   │   ├── app.rs                 # Main application UI
│   │   ├── components/
│   │   │   ├── mod.rs
│   │   │   ├── command_list.rs    # Command list component
│   │   │   ├── command_form.rs    # Create/edit form component
│   │   │   ├── filter_bar.rs      # Search and filter component
│   │   │   ├── shortcut_editor.rs # Keyboard shortcut capture editor
│   │   │   ├── shortcut_display.rs# Keyboard shortcut visualization
│   │   │   ├── environment_tabs.rs# Environment filter tabs
│   │   │   ├── modal.rs           # Modal dialog component
│   │   │   └── status_bar.rs      # Status/help bar component
│   │   ├── widgets/
│   │   │   ├── mod.rs
│   │   │   ├── key_visual.rs      # Individual key visualization widget
│   │   │   ├── tree_view.rs       # Hierarchical tree widget
│   │   │   ├── input_field.rs     # Enhanced input field widget
│   │   │   └── button.rs          # Button widget
│   │   └── theme/
│   │       ├── mod.rs
│   │       ├── colors.rs          # Color definitions
│   │       ├── styles.rs          # Style definitions
│   │       └── icons.rs           # Unicode icons and symbols
│   ├── models/
│   │   ├── mod.rs                 # Models module declaration
│   │   ├── command.rs             # Command data structure
│   │   ├── shortcut.rs            # Shortcut data structure
│   │   ├── environment.rs         # Environment data structure
│   │   └── filter.rs              # Filter criteria structure
│   ├── services/
│   │   ├── mod.rs                 # Services module declaration
│   │   ├── storage.rs             # Data persistence service
│   │   ├── import_export.rs       # Import/export functionality
│   │   ├── clipboard.rs           # Clipboard operations
│   │   └── search.rs              # Search and filtering logic
│   ├── input/
│   │   ├── mod.rs                 # Input module declaration
│   │   ├── key_capture.rs         # Raw key capture for shortcuts
│   │   ├── key_parser.rs          # Key combination parsing
│   │   ├── key_formatter.rs       # Key combination formatting
│   │   └── validation.rs          # Input validation
│   ├── utils/
│   │   ├── mod.rs                 # Utils module declaration
│   │   ├── slugify.rs             # String slugification (from Go version)
│   │   ├── file_utils.rs          # File operations
│   │   └── platform.rs            # Platform-specific utilities
│   └── error/
│       ├── mod.rs                 # Error module declaration
│       └── types.rs               # Custom error types
├── tests/
│   ├── integration/
│   │   ├── mod.rs
│   │   ├── command_crud.rs        # Command CRUD tests
│   │   ├── filtering.rs           # Filter functionality tests
│   │   └── key_capture.rs         # Key capture tests
│   └── fixtures/
│       ├── sample_commands.json   # Test data
│       └── test_config.toml       # Test configuration
├── examples/
│   ├── basic_usage.rs             # Basic usage example
│   ├── custom_theme.rs            # Custom theming example
│   └── key_capture_demo.rs        # Key capture demonstration
├── docs/
│   ├── API.md                     # API documentation
│   ├── ARCHITECTURE.md            # Architecture overview
│   ├── KEY_BINDINGS.md           # Default key bindings
│   └── THEMING.md                # Theming guide
├── scripts/
│   ├── build.sh                   # Build script
│   ├── test.sh                    # Test script
│   └── install.sh                 # Installation script
└── assets/
    ├── demo.gif                   # Demo animation
    └── screenshots/               # Application screenshots
        ├── main_view.png
        ├── edit_form.png
        └── shortcut_editor.png
```

## Key Design Decisions

### **Modular UI Architecture**
- **`ui/components/`**: Reusable UI components that map to Cheatbox features
- **`ui/widgets/`**: Low-level, reusable TUI widgets
- **`ui/theme/`**: Centralized styling and theming

### **Domain-Driven Models**
- **`models/`**: Core data structures matching the original Go models
- **`services/`**: Business logic separated from UI concerns
- **`input/`**: Specialized handling for complex keyboard input

### **Platform Considerations**
- **`utils/platform.rs`**: Handle Windows/Linux/macOS differences
- **`services/clipboard.rs`**: Cross-platform clipboard integration
- **`config/`**: External configuration files for customization

### **Testability**
- **`tests/integration/`**: End-to-end functionality tests
- **`tests/fixtures/`**: Test data and configurations
- **`examples/`**: Runnable examples for key features

### **Developer Experience**
- **`docs/`**: Comprehensive documentation
- **`scripts/`**: Build and deployment automation
- **`assets/`**: Visual documentation and demos

## Configuration

The application supports configuration via TOML files. Configuration files are loaded from the following locations (in order of precedence):

1. `./cheatbox.toml` (current directory)
2. `$HOME/.config/cheatbox/config.toml` (Linux/macOS)
3. `%APPDATA%\cheatbox\config.toml` (Windows)

### Configuration Parameters

```toml
# config/default.toml

[storage]
# Base directory for storing command and shortcut YAML files
# Default: $HOME/Cheatbox-Data (Linux/macOS)
#          %USERPROFILE%/Cheatbox-Data (Windows)
data_dir = "~/Cheatbox-Data"

# Auto-save changes immediately
auto_save = true

# Create backup before overwriting files
create_backups = false

[ui]
# Theme selection: "dark", "light", "solarized"
theme = "dark"

# Show line numbers in command list
show_line_numbers = true

# Enable syntax highlighting for commands
syntax_highlighting = true

# Wrap long lines in detail view
wrap_lines = true

[behavior]
# Confirm before deleting commands
confirm_delete = true

# Confirm before exiting the application
confirm_exit = false

# Case-sensitive search
case_sensitive_search = false

# Fuzzy matching for search
fuzzy_search = true

[keybindings]
# Custom keybindings (see config/keybindings.toml for full list)
# Format: action = "key_combination"
quit = "q"
new_command = "n"
edit_command = "e"
delete_command = "d"
copy_to_clipboard = "c"
search = "/"
```

### Data Folder Structure

The application expects the following folder structure in the data directory:

```
$HOME/Cheatbox-Data/
├── Commands/           # Shell commands (.yaml files)
│   ├── git-commit.yaml
│   ├── docker-ps.yaml
│   └── ...
└── Shortcuts/          # Keyboard shortcuts (.yaml files)
    ├── vscode-format.yaml
    ├── chrome-devtools.yaml
    └── ...
```

### YAML File Format

Each command/shortcut is stored as a separate YAML file:

```yaml
# Example: Commands/git-commit.yaml
id: "cmd_1234567890"
type: "Command"
name: "Git commit with message"
description: "Commit staged changes with a message"
command: "git commit -m \"message\""
category: "Git"
environment: "terminal"
tags:
  - git
  - version-control
modified: "2024-01-15T10:30:00Z"
```

```yaml
# Example: Shortcuts/vscode-format.yaml
id: "shortcut_0987654321"
type: "Shortcut"
name: "Format document"
description: "Format the current document in VS Code"
command: "Shift+Alt+F"
category: "VSCode"
environment: "vscode"
tags:
  - editor
  - formatting
modified: "2024-01-15T10:30:00Z"
```

## Core Dependencies (Cargo.toml)

```toml
[dependencies]
# TUI Framework
ratatui = "0.24"
crossterm = "0.27"

# Data Handling
serde = { version = "1.0", features = ["derive"] }
serde_json = "1.0"
serde_yaml = "0.9"

# Date/Time
chrono = { version = "0.4", features = ["serde"] }

# Error Handling
anyhow = "1.0"
thiserror = "1.0"

# Utilities
clap = { version = "4.0", features = ["derive"] }
fuzzy-matcher = "0.3"
uuid = { version = "1.0", features = ["v4", "serde"] }

# Clipboard
arboard = "3.2"

# Configuration & File System
config = "0.13"
dirs = "5.0"
toml = "0.8"

[dev-dependencies]
tempfile = "3.8"
assert_cmd = "2.0"
predicates = "3.0"
```

This structure provides:
- **Clear separation of concerns**
- **Easy testing and maintenance**
- **Platform compatibility**
- **Extensibility for future features**
- **Professional Rust project organization**