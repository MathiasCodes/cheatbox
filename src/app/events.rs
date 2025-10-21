use crossterm::event::KeyCode;
use crate::app::{App, AppState};
use crate::app::state::{ConfirmAction, CommandFormState};

/// Handle keyboard events based on current application state
pub fn handle_key_event(app: &mut App, key: KeyCode) {
    // Clone the state to avoid borrow checker issues
    let current_state = app.state.clone();
    
    match (current_state, key) {
        // ==================== MAIN MENU ====================
        (AppState::MainMenu, KeyCode::Char('q')) => {
            app.request_exit();
        }
        (AppState::MainMenu, KeyCode::Char('l')) => {
            app.transition_to(AppState::CommandList {
                selected_index: 0,
                filter_query: String::new(),
            });
        }
        (AppState::MainMenu, KeyCode::Char('n')) => {
            app.transition_to(AppState::CommandEdit {
                command_id: None,
                form_state: CommandFormState::new(),
            });
        }
        (AppState::MainMenu, KeyCode::Char('/')) => {
            app.transition_to(AppState::Search {
                query: String::new(),
                results: Vec::new(),
            });
        }
        (AppState::MainMenu, KeyCode::Char('h')) => {
            app.transition_to(AppState::Help);
        }

        // ==================== COMMAND LIST ====================
        (AppState::CommandList { .. }, KeyCode::Esc) => {
            app.go_back();
        }
        (AppState::CommandList { selected_index, filter_query }, KeyCode::Up) => {
            if selected_index > 0 {
                app.transition_to(AppState::CommandList {
                    selected_index: selected_index - 1,
                    filter_query,
                });
            }
        }
        (AppState::CommandList { selected_index, filter_query }, KeyCode::Down) => {
            if selected_index < app.commands.len().saturating_sub(1) {
                app.transition_to(AppState::CommandList {
                    selected_index: selected_index + 1,
                    filter_query,
                });
            }
        }
        (AppState::CommandList { selected_index, .. }, KeyCode::Enter) => {
            app.transition_to(AppState::CommandView {
                command_id: selected_index,
            });
        }
        (AppState::CommandList { selected_index, .. }, KeyCode::Char('e')) => {
            if let Some(command) = app.commands.get(selected_index) {
                app.transition_to(AppState::CommandEdit {
                    command_id: Some(selected_index),
                    form_state: CommandFormState::from_command(command),
                });
            }
        }
        (AppState::CommandList { selected_index, .. }, KeyCode::Char('d')) => {
            app.transition_to(AppState::Confirm {
                message: "Are you sure you want to delete this command?".to_string(),
                action: ConfirmAction::DeleteCommand(selected_index),
            });
        }
        (AppState::CommandList { .. }, KeyCode::Char('n')) => {
            app.transition_to(AppState::CommandEdit {
                command_id: None,
                form_state: CommandFormState::new(),
            });
        }
        (AppState::CommandList { .. }, KeyCode::Char('f')) => {
            app.transition_to(AppState::EnvironmentFilter {
                selected_environment: None,
            });
        }
        (AppState::CommandList { .. }, KeyCode::Char('/')) => {
            app.transition_to(AppState::Search {
                query: String::new(),
                results: Vec::new(),
            });
        }

        // ==================== COMMAND VIEW ====================
        (AppState::CommandView { .. }, KeyCode::Esc) => {
            app.go_back();
        }
        (AppState::CommandView { command_id }, KeyCode::Char('e')) => {
            if let Some(command) = app.commands.get(command_id) {
                app.transition_to(AppState::CommandEdit {
                    command_id: Some(command_id),
                    form_state: CommandFormState::from_command(command),
                });
            }
        }
        (AppState::CommandView { command_id }, KeyCode::Char('d')) => {
            app.transition_to(AppState::Confirm {
                message: "Are you sure you want to delete this command?".to_string(),
                action: ConfirmAction::DeleteCommand(command_id),
            });
        }
        (AppState::CommandView { .. }, KeyCode::Char('c')) => {
            // TODO: Copy command to clipboard
        }

        // ==================== COMMAND EDIT ====================
        (AppState::CommandEdit { .. }, KeyCode::Esc) => {
            app.go_back();
        }
        (AppState::CommandEdit { command_id, mut form_state }, KeyCode::Tab) => {
            form_state.focus_next();
            app.transition_to(AppState::CommandEdit {
                command_id,
                form_state,
            });
        }
        (AppState::CommandEdit { command_id, mut form_state }, KeyCode::BackTab) => {
            form_state.focus_previous();
            app.transition_to(AppState::CommandEdit {
                command_id,
                form_state,
            });
        }
        (AppState::CommandEdit { form_state, .. }, KeyCode::F(10)) => {
            if form_state.is_valid() {
                // TODO: Save the command
                app.go_back();
            }
        }
        // TODO: Add character input handling for form fields

        // ==================== SEARCH ====================
        (AppState::Search { .. }, KeyCode::Esc) => {
            app.go_back();
        }
        (AppState::Search { query, .. }, KeyCode::Enter) => {
            // TODO: Perform search and transition to results
            app.transition_to(AppState::CommandList {
                selected_index: 0,
                filter_query: query,
            });
        }
        (AppState::Search { mut query, results }, KeyCode::Backspace) => {
            query.pop();
            app.transition_to(AppState::Search {
                query,
                results,
            });
        }
        (AppState::Search { mut query, results }, KeyCode::Char(c)) => {
            query.push(c);
            // TODO: Perform incremental search
            app.transition_to(AppState::Search {
                query,
                results,
            });
        }

        // ==================== ENVIRONMENT FILTER ====================
        (AppState::EnvironmentFilter { .. }, KeyCode::Esc) => {
            app.go_back();
        }
        (AppState::EnvironmentFilter { .. }, KeyCode::Enter) => {
            // TODO: Apply filter and go to filtered list
            app.transition_to(AppState::CommandList {
                selected_index: 0,
                filter_query: String::new(),
            });
        }

        // ==================== CONFIRM ====================
        (AppState::Confirm { action, .. }, KeyCode::Char('y')) => {
            match action {
                ConfirmAction::DeleteCommand(_id) => {
                    // TODO: Actually delete the command
                    app.go_back();
                }
                ConfirmAction::Exit => {
                    app.request_exit();
                }
                ConfirmAction::ClearAllData => {
                    // TODO: Clear all data
                    app.go_back();
                }
            }
        }
        (AppState::Confirm { .. }, KeyCode::Char('n') | KeyCode::Esc) => {
            app.go_back();
        }

        // ==================== HELP ====================
        (AppState::Help, KeyCode::Esc) => {
            app.go_back();
        }

        _ => {}
    }
}
