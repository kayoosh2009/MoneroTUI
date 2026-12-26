use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Gauge, Paragraph};
use ratatui::Frame;

use super::{panel, ACCENT, DIM};
use crate::App;

pub fn draw(app: &mut App, frame: &mut Frame, area: Rect) {
    let rows = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(7),
            Constraint::Length(3),
            Constraint::Min(6),
        ])
        .split(area);

    let cards = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(rows[0]);

    let balance = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("Total     ", Style::default().fg(DIM)),
            Span::styled(
                format!("{} XMR", app.balance_total),
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Unlocked  ", Style::default().fg(DIM)),
            Span::styled(
                format!("{} XMR", app.balance_unlocked),
                Style::default().fg(Color::Green),
            ),
        ]),
        Line::from(vec![
            Span::styled("Pending   ", Style::default().fg(DIM)),
            Span::styled(
                format!("{} XMR", app.balance_pending),
                Style::default().fg(Color::Yellow),
            ),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Account #0 (default)",
            Style::default().fg(DIM),
        )),
    ])
    .block(panel("Balance"));

    let node = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("Network   ", Style::default().fg(DIM)),
            Span::styled(app.network, Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled("Height    ", Style::default().fg(DIM)),
            Span::styled(
                format!("{} / {}", app.height, app.target_height),
                Style::default().fg(Color::White),
            ),
        ]),
        Line::from(vec![
            Span::styled("RPC       ", Style::default().fg(DIM)),
            Span::styled(app.rpc_url, Style::default().fg(Color::Gray)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("Status    ", Style::default().fg(DIM)),
            Span::styled(&app.status, Style::default().fg(Color::Green)),
        ]),
    ])
    .block(panel("Node & Sync"));

    let ratio = if app.target_height == 0 {
        0.0
    } else {
        (app.height as f64 / app.target_height as f64).clamp(0.0, 1.0)
    };

    let gauge = Gauge::default()
        .block(panel("Sync Progress"))
        .gauge_style(
            Style::default()
                .fg(ACCENT)
                .bg(Color::Rgb(35, 35, 42))
                .add_modifier(Modifier::BOLD),
        )
        .ratio(ratio)
        .label(format!("{:.1}%", ratio * 100.0));

    frame.render_widget(balance, cards[0]);
    frame.render_widget(node, cards[1]);
    frame.render_widget(gauge, rows[1]);
    app.draw_tx_table(frame, rows[2], "Recent Transactions");
}