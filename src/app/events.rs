use crossterm::event::KeyCode;
use crate::app::state::{App, AppState, CommandFormState, ConfirmAction};
use chrono::Utc;

/// Helper function to return to main view with current filter
fn return_to_main_view(app: &mut App) {
    let filter_query = match &app.state {
        AppState::MainView { filter_query } => filter_query.clone(),
        _ => String::new(),
    };
    app.state = AppState::MainView { filter_query };
}

/// Helper function to handle navigation in the command list
fn navigate_list(app: &mut App, nav_fn: impl FnOnce(&mut crate::ui::components::CommandListState)) {
    nav_fn(&mut app.command_list_state);
    // No need to update AppState - widget state is the single source of truth
}

pub fn handle_key_event(app: &mut App, key: KeyCode) {
    match (&app.state, key) {
        // Main View state
        (AppState::MainView { .. }, KeyCode::Char('q')) => {
            app.should_exit = true;
        }
        (AppState::MainView { .. }, KeyCode::Char('n')) => {
            app.state = AppState::CreateCommand {
                form_state: CommandFormState::new(),
            };
        }
        (AppState::MainView { .. }, KeyCode::Char('e')) => {
            // Use the new helper method to get selected command
            if let Some(command) = app.selected_command() {
                let command_id = command.id.clone();
                let form_state = CommandFormState::from_command(command);
                app.state = AppState::EditCommand {
                    command_id,
                    form_state,
                };
            }
        }
        (AppState::MainView { .. }, KeyCode::Char('d')) => {
            // Use the new helper method to get selected command
            if let Some(command) = app.selected_command() {
                let command_id = command.id.clone();
                let command_name = command.name.clone();
                app.state = AppState::Confirm {
                    message: format!("Delete command '{}'?", command_name),
                    action: ConfirmAction::DeleteCommand(command_id),
                };
            }
        }
        (AppState::MainView { .. }, KeyCode::Up) => {
            navigate_list(app, |state| state.previous());
        }
        (AppState::MainView { .. }, KeyCode::Down) => {
            navigate_list(app, |state| state.next());
        }

        // Create Command state
        (AppState::CreateCommand { form_state }, KeyCode::F(10)) => {
            let id = format!("cmd_{}", Utc::now().timestamp_nanos_opt().unwrap_or_default());
            let command = form_state.to_command(id);
            app.commands.push(command);
            return_to_main_view(app);
        }
        (AppState::CreateCommand { .. }, KeyCode::Esc) => {
            return_to_main_view(app);
        }
        (AppState::CreateCommand { .. }, KeyCode::Tab) => {
            // Move out of state, modify, move back to avoid unnecessary clone
            if let AppState::CreateCommand { mut form_state } = std::mem::replace(
                &mut app.state,
                AppState::MainView { filter_query: String::new() }
            ) {
                form_state.focus_next();
                app.state = AppState::CreateCommand { form_state };
            }
        }

        // Edit Command state  
        (AppState::EditCommand { command_id, form_state }, KeyCode::F(10)) => {
            let command = form_state.to_command(command_id.clone());
            if let Some(index) = app.commands.iter().position(|c| c.id == *command_id) {
                app.commands[index] = command;
            }
            return_to_main_view(app);
        }
        (AppState::EditCommand { .. }, KeyCode::Esc) => {
            return_to_main_view(app);
        }
        (AppState::EditCommand { .. }, KeyCode::Tab) => {
            // Move out of state, modify, move back to avoid unnecessary clones
            if let AppState::EditCommand { command_id, mut form_state } = std::mem::replace(
                &mut app.state,
                AppState::MainView { filter_query: String::new() }
            ) {
                form_state.focus_next();
                app.state = AppState::EditCommand { command_id, form_state };
            }
        }

        // Confirm state
        (AppState::Confirm { action, .. }, KeyCode::Char('y')) => {
            match action {
                ConfirmAction::DeleteCommand(id) => {
                    app.commands.retain(|c| c.id != *id);
                }
            }
            return_to_main_view(app);
        }
        (AppState::Confirm { .. }, KeyCode::Char('n') | KeyCode::Esc) => {
            return_to_main_view(app);
        }

        _ => {}
    }
}
