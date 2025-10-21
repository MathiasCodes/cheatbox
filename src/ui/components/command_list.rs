use ratatui::{
    buffer::Buffer,
    layout::Rect,
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, StatefulWidget, Widget},
};
use std::collections::BTreeMap;

use crate::models::{Command, CommandType};

/// State for the command list widget
#[derive(Debug, Clone)]
pub struct CommandListState {
    /// Currently selected index in the flattened list
    pub selected: usize,
    /// Offset for scrolling
    pub offset: usize,
    /// Total number of items (including group headers)
    pub total_items: usize,
}

impl CommandListState {
    pub fn new() -> Self {
        Self {
            selected: 0,
            offset: 0,
            total_items: 0,
        }
    }

    pub fn next(&mut self) {
        if self.selected < self.total_items.saturating_sub(1) {
            self.selected += 1;
        }
    }

    pub fn previous(&mut self) {
        if self.selected > 0 {
            self.selected -= 1;
        }
    }
}

impl Default for CommandListState {
    fn default() -> Self {
        Self::new()
    }
}

/// Widget for displaying a scrollable, grouped list of commands
pub struct CommandList<'a> {
    commands: &'a [Command],
    filter_query: &'a str,
    block: Option<Block<'a>>,
}

impl<'a> CommandList<'a> {
    pub fn new(commands: &'a [Command]) -> Self {
        Self {
            commands,
            filter_query: "",
            block: None,
        }
    }

    pub fn filter_query(mut self, query: &'a str) -> Self {
        self.filter_query = query;
        self
    }

    pub fn block(mut self, block: Block<'a>) -> Self {
        self.block = Some(block);
        self
    }

    /// Group commands by environment and category
    fn group_commands(&self) -> BTreeMap<&str, BTreeMap<&str, Vec<usize>>> {
        let mut groups: BTreeMap<&str, BTreeMap<&str, Vec<usize>>> = BTreeMap::new();

        for (idx, command) in self.commands.iter().enumerate() {
            // Apply filter if present
            if !self.filter_query.is_empty() && !command.matches_search(self.filter_query) {
                continue;
            }

            // Use string slices instead of owned strings to avoid cloning
            let env = if command.environment.is_empty() {
                "General"
            } else {
                command.environment.as_str()
            };

            let category = if command.category.is_empty() {
                "Uncategorized"
            } else {
                command.category.as_str()
            };

            groups
                .entry(env)
                .or_default()
                .entry(category)
                .or_default()
                .push(idx);
        }

        groups
    }

    /// Convert grouped structure to flat list with metadata
    fn flatten_groups<'b>(&self, groups: &BTreeMap<&'b str, BTreeMap<&'b str, Vec<usize>>>) -> Vec<ListItem<'b>> {
        let mut items = Vec::new();

        for (env, categories) in groups {
            // Add environment header (no clone needed - use reference)
            items.push(ListItem::EnvironmentHeader(env));

            for (category, indices) in categories {
                // Add category header (no clone needed - use reference)
                items.push(ListItem::CategoryHeader(category));

                // Add commands
                for &idx in indices {
                    items.push(ListItem::Command(idx));
                }
            }
        }

        items
    }
}

#[derive(Debug, Clone)]
enum ListItem<'a> {
    EnvironmentHeader(&'a str),
    CategoryHeader(&'a str),
    Command(usize),
}

impl<'a> StatefulWidget for CommandList<'a> {
    type State = CommandListState;

    fn render(self, area: Rect, buf: &mut Buffer, state: &mut Self::State) {
        let inner = match self.block {
            Some(ref block) => {
                let inner = block.inner(area);
                block.clone().render(area, buf);
                inner
            }
            None => area,
        };

        if inner.height == 0 {
            return;
        }

        let groups = self.group_commands();
        let items = self.flatten_groups(&groups);
        state.total_items = items.len();

        if items.is_empty() {
            let empty_msg = if self.filter_query.is_empty() {
                "No commands yet. Press [n] to create your first command!"
            } else {
                "No commands match your search"
            };
            
            let line = Line::from(Span::styled(
                empty_msg,
                Style::default().fg(Color::DarkGray),
            ));
            
            let y = inner.top() + inner.height / 2;
            if y < inner.bottom() {
                buf.set_line(inner.left(), y, &line, inner.width);
            }
            return;
        }

        // Adjust offset to keep selected item visible
        let visible_height = inner.height as usize;
        if state.selected < state.offset {
            state.offset = state.selected;
        } else if state.selected >= state.offset + visible_height {
            state.offset = state.selected.saturating_sub(visible_height - 1);
        }

        // Render visible items
        let mut y = inner.top();
        for (idx, item) in items.iter().enumerate().skip(state.offset) {
            if y >= inner.bottom() {
                break;
            }

            let is_selected = idx == state.selected;
            let line = self.render_item(item, is_selected);

            buf.set_line(inner.left(), y, &line, inner.width);
            y += 1;
        }
    }
}

impl<'a> CommandList<'a> {
    fn render_item<'b>(&self, item: &ListItem<'b>, is_selected: bool) -> Line<'static> {
        match item {
            ListItem::EnvironmentHeader(env) => {
                // Must allocate for uppercase transformation
                Line::from(vec![
                    Span::styled("▼ ", Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)),
                    Span::styled(
                        env.to_uppercase(),
                        Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD),
                    ),
                ])
            }
            ListItem::CategoryHeader(category) => {
                // Must allocate to return 'static lifetime
                Line::from(vec![
                    Span::raw("  "),
                    Span::styled("├─ ", Style::default().fg(Color::Yellow)),
                    Span::styled(
                        category.to_string(),
                        Style::default().fg(Color::Yellow).add_modifier(Modifier::BOLD),
                    ),
                ])
            }
            ListItem::Command(idx) => {
                if let Some(command) = self.commands.get(*idx) {
                    let type_icon = match command.command_type {
                        CommandType::ShellCommand => "⚡",
                        CommandType::KeyboardShortcut => "⌨",
                    };

                    let style = if is_selected {
                        Style::default()
                            .fg(Color::Black)
                            .bg(Color::White)
                            .add_modifier(Modifier::BOLD)
                    } else {
                        Style::default().fg(Color::White)
                    };

                    // Must allocate to return 'static lifetime
                    Line::from(vec![
                        Span::raw("    "),
                        Span::styled(type_icon, style),
                        Span::raw(" "),
                        Span::styled(command.name.clone(), style),
                    ])
                } else {
                    Line::from(Span::raw("    [Error: Invalid command index]"))
                }
            }
        }
    }
}
