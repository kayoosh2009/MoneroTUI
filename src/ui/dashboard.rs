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

    let total_text = app
        .balance_total
        .as_deref()
        .map(|v| format!("{} XMR", v))
        .unwrap_or_else(|| "—".into());
    let unlocked_text = app
        .balance_unlocked
        .as_deref()
        .map(|v| format!("{} XMR", v))
        .unwrap_or_else(|| "—".into());
    let pending_text = app
        .balance_pending
        .as_deref()
        .map(|v| format!("{} XMR", v))
        .unwrap_or_else(|| "—".into());

    let balance = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("Total     ", Style::default().fg(DIM)),
            Span::styled(
                total_text,
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
            ),
        ]),
        Line::from(vec![
            Span::styled("Unlocked  ", Style::default().fg(DIM)),
            Span::styled(unlocked_text, Style::default().fg(Color::Green)),
        ]),
        Line::from(vec![
            Span::styled("Pending   ", Style::default().fg(DIM)),
            Span::styled(pending_text, Style::default().fg(Color::Yellow)),
        ]),
        Line::from(""),
        Line::from(Span::styled(
            "Account #0 (default)",
            Style::default().fg(DIM),
        )),
    ])
    .block(panel("Balance"));

    let height_text = match (app.height, app.target_height) {
        (Some(h), Some(t)) => format!("{} / {}", h, t),
        (Some(h), None) => format!("{} / ?", h),
        _ => "—".into(),
    };
    let rpc_text = if app.rpc_url.is_empty() {
        "not set"
    } else {
        app.rpc_url.as_str()
    };
    let status_color = if app.connected {
        Color::Green
    } else {
        Color::Red
    };

    let node = Paragraph::new(vec![
        Line::from(vec![
            Span::styled("Network   ", Style::default().fg(DIM)),
            Span::styled(app.network.as_str(), Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled("Height    ", Style::default().fg(DIM)),
            Span::styled(height_text, Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled("RPC       ", Style::default().fg(DIM)),
            Span::styled(rpc_text, Style::default().fg(Color::Gray)),
        ]),
        Line::from(""),
        Line::from(vec![
            Span::styled("Status    ", Style::default().fg(DIM)),
            Span::styled(app.status.as_str(), Style::default().fg(status_color)),
        ]),
    ])
    .block(panel("Node & Sync"));

    let (ratio, gauge_label) = match (app.height, app.target_height) {
        (Some(h), Some(t)) if t > 0 => {
            let r = (h as f64 / t as f64).clamp(0.0, 1.0);
            (r, format!("{:.1}%", r * 100.0))
        }
        _ => (0.0, "not connected".into()),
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
        .label(gauge_label);

    frame.render_widget(balance, cards[0]);
    frame.render_widget(node, cards[1]);
    frame.render_widget(gauge, rows[1]);
    app.draw_tx_table(frame, rows[2], "Recent Transactions");
}