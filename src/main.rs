mod app;
mod models;
mod services;
mod ui;

use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Paragraph},
    symbols::border,
    Frame, Terminal,
};
use crossterm::{
    event::{self, Event, KeyEventKind},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io;

use app::state::{App, AppState};
use ui::components::CommandList;

const VERSION: &str = env!("CARGO_PKG_VERSION");

type Result<T> = anyhow::Result<T>;

async fn load_commands_async() -> Result<Vec<models::Command>> {
    // Load commands from the configured directory
    // This will be called asynchronously in the background
    tokio::task::spawn_blocking(|| -> Result<Vec<models::Command>> {
        let storage = services::storage::StorageService::new()?;
        storage.load_all_commands()
    }).await?
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut terminal = setup_terminal()?;
    let mut app = App::new();
    
    // Start async loading of commands in the background
    let (tx, rx) = std::sync::mpsc::channel();
    tokio::spawn(async move {
        if let Ok(commands) = load_commands_async().await {
            let _ = tx.send(commands);
        }
    });
    
    let result = run(&mut terminal, &mut app, rx);
    restore_terminal()?;
    result
}

fn setup_terminal() -> Result<Terminal<CrosstermBackend<io::Stdout>>> {
    enable_raw_mode()?;
    let mut stdout = io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    Ok(Terminal::new(backend)?)
}

fn restore_terminal() -> Result<()> {
    disable_raw_mode()?;
    execute!(io::stdout(), LeaveAlternateScreen)?;
    Ok(())
}

fn run(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App, rx: std::sync::mpsc::Receiver<Vec<models::Command>>) -> Result<()> {
    loop {
        // Check if commands have been loaded
        if let Ok(commands) = rx.try_recv() {
            app.loaded_count = Some(commands.len());
            app.commands = commands;
        }
        
        terminal.draw(|frame| {
            draw_ui(frame, app);
        })?;

        // Use longer timeout for better CPU efficiency
        // Block until event or 250ms timeout (reduces CPU usage significantly)
        if event::poll(std::time::Duration::from_millis(250))? {
            if let Event::Key(key) = event::read()? {
                // Only handle key press events, ignore key release
                if key.kind == KeyEventKind::Press {
                    app::events::handle_key_event(app, key.code);
                    
                    if app.should_exit {
                        break;
                    }
                }
            }
        }
    }
    Ok(())
}

fn draw_ui(frame: &mut Frame, app: &mut App) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(1),
            Constraint::Length(3),
        ])
        .split(frame.area());

    // Header with application name and version
    let title = format!("{} v{}", app.current_state_title(), VERSION);
    let header = Paragraph::new(title)
        .style(Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD))
        .alignment(Alignment::Center)
        .block(Block::default()
            .borders(Borders::ALL)
            .border_set(border::ROUNDED)
            .border_style(Style::default().fg(Color::White)));
    
    frame.render_widget(header, chunks[0]);

    // Main content area - render based on current state
    match &app.state {
        AppState::MainView { filter_query, .. } => {
            // Render the grouped command list (passing by reference, no clone needed)
            let command_list = CommandList::new(&app.commands)
                .filter_query(filter_query.as_str())
                .block(Block::default()
                    .borders(Borders::ALL)
                    .border_set(border::ROUNDED)
                    .border_style(Style::default().fg(Color::White))
                    .title(" Commands "));
            
            frame.render_stateful_widget(command_list, chunks[1], &mut app.command_list_state);
        }
        _ => {
            // For non-main-view states, render the appropriate modal/form
            let content = match &app.state {
                AppState::MainView { .. } => unreachable!(),
                AppState::CreateCommand { form_state } => {
                    let type_str = match form_state.command_type {
                        models::CommandType::ShellCommand => "Shell Command",
                        models::CommandType::KeyboardShortcut => "Keyboard Shortcut",
                    };
                    let shortcut_info = if form_state.command_type == models::CommandType::KeyboardShortcut {
                        "\n\n[F2] Capture keyboard shortcut"
                    } else {
                        ""
                    };
                    Paragraph::new(format!("Creating new {}\n\nType: {}\nName: {}\nDescription: {}\nCommand: {}\nEnvironment: {}\nCategory: {}\nTags: {}{}\n\n[Tab] to navigate fields\n[F10] to save",
                        type_str, type_str, form_state.name, form_state.description, form_state.command, 
                        form_state.environment, form_state.category, form_state.tags, shortcut_info))
                        .alignment(Alignment::Center)
                }
                AppState::EditCommand { form_state, .. } => {
                    let type_str = match form_state.command_type {
                        models::CommandType::ShellCommand => "Shell Command",
                        models::CommandType::KeyboardShortcut => "Keyboard Shortcut",
                    };
                    let shortcut_info = if form_state.command_type == models::CommandType::KeyboardShortcut {
                        "\n\n[F2] Capture keyboard shortcut"
                    } else {
                        ""
                    };
                    Paragraph::new(format!("Editing {}\n\nType: {}\nName: {}\nDescription: {}\nCommand: {}\nEnvironment: {}\nCategory: {}\nTags: {}{}\n\n[Tab] to navigate fields\n[F10] to save",
                        type_str, type_str, form_state.name, form_state.description, form_state.command, 
                        form_state.environment, form_state.category, form_state.tags, shortcut_info))
                        .alignment(Alignment::Center)
                }
                AppState::Confirm { message, .. } => {
                    Paragraph::new(format!("{}\n\n[y] Yes    [n] No", message))
                        .alignment(Alignment::Center)
                        .block(Block::default()
                            .borders(Borders::ALL)
                            .border_set(border::ROUNDED)
                            .border_style(Style::default().fg(Color::Yellow)))
                }
            };
    
            let content_block = content.block(Block::default()
                .borders(Borders::ALL)
                .border_set(border::ROUNDED)
                .border_style(Style::default().fg(Color::White)));
    
            frame.render_widget(content_block, chunks[1]);
        }
    }

    // Status bar with available commands for current state
    let keybindings = app.current_keybindings();
    let mut status_text = keybindings
        .iter()
        .map(|(key, desc)| format!("[{}] {}", key, desc))
        .collect::<Vec<_>>()
        .join(" | ");
    
    // Append loaded count if available
    if let Some(count) = app.loaded_count {
        status_text = format!("{} | Loaded: {} commands", status_text, count);
    }
    
    let status_bar = Paragraph::new(format!(" {} ", status_text))
        .style(Style::default().fg(Color::LightBlue))
        .alignment(Alignment::Center)
        .block(Block::default()
            .borders(Borders::ALL)
            .border_set(border::ROUNDED)
            .border_style(Style::default().fg(Color::White)));
    
    frame.render_widget(status_bar, chunks[2]);
}
