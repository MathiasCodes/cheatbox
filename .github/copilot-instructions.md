# Cheatbox-Rust AI Agent Instructions

## Project Overview
Cheatbox-Rust is a terminal UI (TUI) application for managing command-line snippets and keyboard shortcuts. Built with Ratatui and Crossterm, it reads/writes YAML files organized in `~/Cheatbox-Data/{Commands,Shortcuts}/`.

## Architecture: State-Driven TUI with Async Loading

### Core Flow
1. **Async Bootstrap**: `main.rs` spawns Tokio task to load YAML files in background (`load_commands_async()`)
2. **Event Loop**: Main thread polls for keyboard events every 100ms and checks channel for loaded commands
3. **State Machine**: `AppState` enum drives UI rendering - `MainView`, `CreateCommand`, `EditCommand`, `Confirm`
4. **Draw Cycle**: Each state renders different layouts in `draw_ui()` function

### Critical State Pattern
The `App` struct in `src/app/state.rs` owns both the `AppState` enum AND the `CommandListState` widget state. This creates a **dual-state system**:
- `AppState::MainView { selected_index, .. }` holds logical selection
- `app.command_list_state.selected` must stay synchronized
- When handling navigation keys, update BOTH: widget state via `.next()/.previous()` and then recreate `AppState::MainView` with new index

### Data Model: Go Compatibility Layer
Commands use Serde rename attributes to match Go YAML structure:
```rust
#[serde(rename = "type")]
pub command_type: CommandType,  // Serializes as "Command" or "Shortcut"

pub name: String,  // Display title (Go calls this "name", not "title")
```

Files are stored in folders by type:
- `~/Cheatbox-Data/Commands/*.yaml` → `CommandType::ShellCommand`
- `~/Cheatbox-Data/Shortcuts/*.yaml` → `CommandType::KeyboardShortcut`

## Development Workflows

### Build & Run
```bash
cargo run  # Builds and launches TUI (exits alternate screen on Ctrl+C)
```

### Testing Data Setup
Create test commands by writing YAML to the data directory:
```bash
mkdir -p ~/Cheatbox-Data/Commands
cat > ~/Cheatbox-Data/Commands/example.yaml << 'EOF'
id: "cmd_example"
type: "Command"
name: "Example Command"
description: "Test command"
command: "echo hello"
category: "Testing"
environment: "terminal"
tags: ["test"]
EOF
```

### Key Dependencies
- `serde-saphyr` (not `serde-yaml`) for YAML parsing - uses non-standard fork
- `ratatui` 0.29 with `crossterm` 0.28 backend (not `termion`)
- `tokio` with `fs` feature for async file loading

## Project-Specific Conventions

### Event Handling Pattern
All keyboard events funnel through `src/app/events.rs::handle_key_event()`. Uses pattern matching on `(AppState, KeyCode)` tuples:
```rust
match (&app.state, key) {
    (AppState::MainView { .. }, KeyCode::Char('q')) => app.should_exit = true,
    (AppState::MainView { filter_query, .. }, KeyCode::Up) => {
        app.command_list_state.previous();  // Update widget state
        app.state = AppState::MainView {    // Rebuild AppState
            selected_index: app.command_list_state.selected,
            filter_query: filter_query.clone(),
        };
    }
    // ...
}
```

### Widget State Management
`CommandList` is a `StatefulWidget` that renders grouped commands:
1. Groups commands by environment → category using `BTreeMap<String, BTreeMap<String, Vec<usize>>>`
2. Flattens to `Vec<ListItem>` enum (EnvironmentHeader | CategoryHeader | Command)
3. Tracks scroll offset internally in `CommandListState`
4. Must call `state.total_items = items.len()` during render to sync selection bounds

### Form Navigation
Form states use `FormField` enum for focus management. `Tab` cycles through fields via `focus_next()`. Field order:
`CommandType → Name → Description → Command → Environment → Category → Tags → CommandType`

## Common Pitfalls

1. **State Sync**: After updating `app.command_list_state`, always reconstruct `AppState::MainView` with the new `selected_index`
2. **YAML Library**: Use `serde_saphyr`, not `serde_yaml` (check `Cargo.toml`)
3. **ID Generation**: New command IDs use `Utc::now().timestamp_nanos_opt().unwrap_or_default()` format: `cmd_1234567890`
4. **Modified Timestamps**: Use `chrono::Utc::now()` and store as `Option<DateTime<Utc>>` with ISO8601 serialization
5. **Terminal Cleanup**: Always call `restore_terminal()` to exit alternate screen - handled in `main()` after event loop

## Key Files Reference

- `src/main.rs`: Async bootstrap, terminal setup, main event loop, `draw_ui()` layout
- `src/app/state.rs`: `AppState` enum, `CommandFormState`, dual-state management
- `src/app/events.rs`: Keyboard event router with state transition logic
- `src/models/command.rs`: Data model with Go-compatible Serde attributes
- `src/services/storage.rs`: YAML file I/O, folder-based type inference
- `src/ui/components/command_list.rs`: Grouped list widget with scroll management

## Extension Points

When adding features:
1. **New AppState variant**: Add to enum in `state.rs`, handle in `events.rs` match arms, implement rendering in `main.rs::draw_ui()`
2. **New FormField**: Extend `FormField` enum and update `focus_next()`/`focus_previous()` match arms
3. **Storage changes**: Modify `StorageService` methods but maintain YAML compatibility with Go version
4. **UI components**: Create new widget in `src/ui/components/`, implement `StatefulWidget` or `Widget` trait
