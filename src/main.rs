mod app;
mod models;

use ratatui::{
    backend::CrosstermBackend,
    layout::{Alignment, Constraint, Direction, Layout},
    style::{Color, Modifier, Style},
    widgets::{Block, Borders, Paragraph},
    symbols::border,
    Frame, Terminal,
};
use crossterm::{
    event::{self, Event, KeyCode},
    execute,
    terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen},
};
use std::io;

use app::{App, AppState};

const VERSION: &str = env!("CARGO_PKG_VERSION");

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn main() -> Result<()> {
    let mut terminal = setup_terminal()?;
    let mut app = App::new();
    let result = run(&mut terminal, &mut app);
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

fn run(terminal: &mut Terminal<CrosstermBackend<io::Stdout>>, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|frame| {
            draw_ui(frame, app);
        })?;

        if let Event::Key(key) = event::read()? {
            app::events::handle_key_event(app, key.code);
            
            if app.should_exit {
                break;
            }
        }
    }
    Ok(())
}

fn draw_ui(frame: &mut Frame, app: &App) {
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
    let content = match &app.state {
        AppState::MainMenu => {
            Paragraph::new("Welcome to Cheatbox-Rust!\n\nYour terminal cheat sheet manager.\n\n[l] List Commands\n[n] New Command\n[/] Search\n[h] Help\n[q] Quit")
                .alignment(Alignment::Center)
        }
        AppState::CommandList { selected_index, filter_query } => {
            let text = if app.commands.is_empty() {
                "No commands yet.\n\nPress [n] to create your first command!".to_string()
            } else {
                format!("Commands: {}\nSelected: {}\nFilter: {}", 
                    app.commands.len(), 
                    selected_index + 1,
                    if filter_query.is_empty() { "None" } else { filter_query })
            };
            Paragraph::new(text).alignment(Alignment::Center)
        }
        AppState::CommandView { command_id } => {
            Paragraph::new(format!("Viewing command #{}", command_id))
                .alignment(Alignment::Center)
        }
        AppState::CommandEdit { command_id, form_state } => {
            let mode = if command_id.is_some() { "Editing" } else { "Creating new" };
            Paragraph::new(format!("{} command\n\nTitle: {}\nCommand: {}\n\n[Tab] to navigate fields\n[F10] to save",
                mode, form_state.title, form_state.command))
                .alignment(Alignment::Center)
        }
        AppState::Search { query, results } => {
            Paragraph::new(format!("Search: {}\n\nResults: {}", query, results.len()))
                .alignment(Alignment::Center)
        }
        AppState::EnvironmentFilter { selected_environment } => {
            let env = selected_environment.as_deref().unwrap_or("All");
            Paragraph::new(format!("Filter by Environment\n\nSelected: {}", env))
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
        AppState::Help => {
            Paragraph::new("Help\n\nNavigation keybindings:\n- Arrow keys to navigate\n- Enter to select\n- Esc to go back\n- q to quit")
                .alignment(Alignment::Center)
        }
    };
    
    let content_block = content.block(Block::default()
        .borders(Borders::ALL)
        .border_set(border::ROUNDED)
        .border_style(Style::default().fg(Color::White)));
    
    frame.render_widget(content_block, chunks[1]);

    // Status bar with available commands for current state
    let keybindings = app.current_keybindings();
    let status_text = keybindings
        .iter()
        .map(|(key, desc)| format!("[{}] {}", key, desc))
        .collect::<Vec<_>>()
        .join(" | ");
    
    let status_bar = Paragraph::new(format!(" {} ", status_text))
        .style(Style::default().fg(Color::Black))
        .alignment(Alignment::Center)
        .block(Block::default()
            .borders(Borders::ALL)
            .border_set(border::ROUNDED)
            .border_style(Style::default().fg(Color::White)));
    
    frame.render_widget(status_bar, chunks[2]);
}
