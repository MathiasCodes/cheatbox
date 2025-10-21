use crossterm::event::KeyCode;
use crate::app::state::{App, AppState, CommandFormState, ConfirmAction};
use chrono::Utc;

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
        (AppState::MainView { selected_index, .. }, KeyCode::Char('e')) => {
            if let Some(command) = app.commands.get(*selected_index) {
                app.state = AppState::EditCommand {
                    command_id: command.id.clone(),
                    form_state: CommandFormState::from_command(command),
                };
            }
        }
        (AppState::MainView { selected_index, .. }, KeyCode::Char('d')) => {
            if let Some(command) = app.commands.get(*selected_index) {
                app.state = AppState::Confirm {
                    message: format!("Delete command '{}'?", command.name),
                    action: ConfirmAction::DeleteCommand(command.id.clone()),
                };
            }
        }
        (AppState::MainView { selected_index, filter_query }, KeyCode::Up) => {
            if *selected_index > 0 {
                app.state = AppState::MainView {
                    selected_index: selected_index - 1,
                    filter_query: filter_query.clone(),
                };
            }
        }
        (AppState::MainView { selected_index, filter_query }, KeyCode::Down) => {
            if *selected_index < app.commands.len().saturating_sub(1) {
                app.state = AppState::MainView {
                    selected_index: selected_index + 1,
                    filter_query: filter_query.clone(),
                };
            }
        }

        // Create Command state
        (AppState::CreateCommand { form_state }, KeyCode::F(10)) => {
            let id = format!("cmd_{}", Utc::now().timestamp_nanos_opt().unwrap_or_default());
            let command = form_state.to_command(id);
            app.commands.push(command);
            app.state = AppState::MainView {
                selected_index: 0,
                filter_query: String::new(),
            };
        }
        (AppState::CreateCommand { .. }, KeyCode::Esc) => {
            app.state = AppState::MainView {
                selected_index: 0,
                filter_query: String::new(),
            };
        }
        (AppState::CreateCommand { form_state }, KeyCode::Tab) => {
            let mut new_form_state = form_state.clone();
            new_form_state.focus_next();
            app.state = AppState::CreateCommand {
                form_state: new_form_state,
            };
        }

        // Edit Command state  
        (AppState::EditCommand { command_id, form_state }, KeyCode::F(10)) => {
            let command = form_state.to_command(command_id.clone());
            if let Some(index) = app.commands.iter().position(|c| c.id == *command_id) {
                app.commands[index] = command;
            }
            app.state = AppState::MainView {
                selected_index: 0,
                filter_query: String::new(),
            };
        }
        (AppState::EditCommand { .. }, KeyCode::Esc) => {
            app.state = AppState::MainView {
                selected_index: 0,
                filter_query: String::new(),
            };
        }
        (AppState::EditCommand { command_id, form_state }, KeyCode::Tab) => {
            let mut new_form_state = form_state.clone();
            new_form_state.focus_next();
            app.state = AppState::EditCommand {
                command_id: command_id.clone(),
                form_state: new_form_state,
            };
        }

        // Confirm state
        (AppState::Confirm { action, .. }, KeyCode::Char('y')) => {
            match action {
                ConfirmAction::DeleteCommand(id) => {
                    app.commands.retain(|c| c.id != *id);
                }
            }
            app.state = AppState::MainView {
                selected_index: 0,
                filter_query: String::new(),
            };
        }
        (AppState::Confirm { .. }, KeyCode::Char('n') | KeyCode::Esc) => {
            app.state = AppState::MainView {
                selected_index: 0,
                filter_query: String::new(),
            };
        }

        _ => {}
    }
}
