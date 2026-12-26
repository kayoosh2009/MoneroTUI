pub mod dashboard;
pub mod wallet;

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Span;
use ratatui::widgets::{Block, Borders};

pub const ACCENT: Color = Color::Rgb(255, 102, 0);
pub const DIM: Color = Color::DarkGray;
pub const BG_ROW_SELECTED: Color = Color::Rgb(45, 32, 22);

pub fn panel(title: &str) -> Block<'_> {
    Block::default()
        .borders(Borders::ALL)
        .title(Span::styled(
            format!(" {} ", title),
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        ))
        .border_style(Style::default().fg(DIM))
}