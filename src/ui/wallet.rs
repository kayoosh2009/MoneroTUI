use ratatui::layout::Rect;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;
use zeroize::Zeroize;

use super::{panel, ACCENT, DIM};
use crate::App;

#[derive(Copy, Clone, Eq, PartialEq)]
pub enum WalletMode {
    Menu,
    Create,
    Open,
    Restore,
    Password,
    Seed,
}

pub struct WalletState {
    pub mode: WalletMode,
    pub wallet_name: Option<String>,
    pub active_field: usize,
    pub rpc_input: String,
    pub name_input: String,
    pub seed_input: String,
    pub restore_height_input: String,
    pub language_input: String,
    pub old_pass_input: String,
    pub pass_input: String,
    pub confirm_input: String,
    pub seed: Option<String>,
    pub notice: Option<String>,
}

impl WalletState {
    pub fn new(default_rpc: String) -> Self {
        Self {
            mode: WalletMode::Menu,
            wallet_name: None,
            active_field: 0,
            rpc_input: default_rpc,
            name_input: String::new(),
            seed_input: String::new(),
            restore_height_input: "0".into(),
            language_input: "Russian".into(),
            old_pass_input: String::new(),
            pass_input: String::new(),
            confirm_input: String::new(),
            seed: None,
            notice: None,
        }
    }

    pub fn is_editing(&self) -> bool {
        matches!(
            self.mode,
            WalletMode::Create | WalletMode::Open | WalletMode::Restore | WalletMode::Password
        )
    }

    pub fn field_count(&self) -> usize {
        match self.mode {
            WalletMode::Create => 4,
            WalletMode::Open => 3,
            WalletMode::Restore => 7,
            WalletMode::Password => 3,
            _ => 0,
        }
    }

    pub fn active_field_mut(&mut self) -> Option<&mut String> {
        match (self.mode, self.active_field) {
            (WalletMode::Create, 0) => Some(&mut self.rpc_input),
            (WalletMode::Create, 1) => Some(&mut self.name_input),
            (WalletMode::Create, 2) => Some(&mut self.pass_input),
            (WalletMode::Create, 3) => Some(&mut self.confirm_input),
            (WalletMode::Open, 0) => Some(&mut self.rpc_input),
            (WalletMode::Open, 1) => Some(&mut self.name_input),
            (WalletMode::Open, 2) => Some(&mut self.pass_input),
            (WalletMode::Restore, 0) => Some(&mut self.rpc_input),
            (WalletMode::Restore, 1) => Some(&mut self.name_input),
            (WalletMode::Restore, 2) => Some(&mut self.seed_input),
            (WalletMode::Restore, 3) => Some(&mut self.restore_height_input),
            (WalletMode::Restore, 4) => Some(&mut self.language_input),
            (WalletMode::Restore, 5) => Some(&mut self.pass_input),
            (WalletMode::Restore, 6) => Some(&mut self.confirm_input),
            (WalletMode::Password, 0) => Some(&mut self.old_pass_input),
            (WalletMode::Password, 1) => Some(&mut self.pass_input),
            (WalletMode::Password, 2) => Some(&mut self.confirm_input),
            _ => None,
        }
    }

    pub fn clear_form_passwords(&mut self) {
        self.old_pass_input.zeroize();
        self.pass_input.zeroize();
        self.confirm_input.zeroize();
    }

    pub fn clear_seed_input(&mut self) {
        self.seed_input.zeroize();
    }

    pub fn clear_seed(&mut self) {
        if let Some(mut seed) = self.seed.take() {
            seed.zeroize();
        }
        if self.mode == WalletMode::Seed {
            self.mode = WalletMode::Menu;
        }
    }

    pub fn clear_secrets(&mut self) {
        self.clear_form_passwords();
        self.clear_seed_input();
        self.clear_seed();
    }
}

pub fn draw(app: &App, frame: &mut Frame, area: Rect) {
    match app.wallet.mode {
        WalletMode::Menu => draw_menu(app, frame, area),
        WalletMode::Create => draw_create_form(app, frame, area),
        WalletMode::Open => draw_open_form(app, frame, area),
        WalletMode::Restore => draw_restore_form(app, frame, area),
        WalletMode::Password => draw_password_form(app, frame, area),
        WalletMode::Seed => draw_seed(app, frame, area),
    }
}

fn draw_menu(app: &App, frame: &mut Frame, area: Rect) {
    let active_wallet = app
        .wallet
        .wallet_name
        .as_deref()
        .unwrap_or("none opened in this session");

    let mut lines = vec![
        Line::from(vec![
            Span::styled("RPC URL   ", Style::default().fg(DIM)),
            Span::styled(app.rpc_url.as_str(), Style::default().fg(Color::White)),
        ]),
        Line::from(vec![
            Span::styled("Wallet    ", Style::default().fg(DIM)),
            Span::styled(active_wallet, Style::default().fg(Color::White)),
        ]),
        Line::from(""),
        action_line("i", "Import / restore wallet from 25-word seed (Russian/English)"),
        action_line("o", "Open existing wallet file"),
        action_line("c", "Create new wallet (filename + password + auto seed backup)"),
        action_line("p", "Add or change wallet password"),
        action_line("s", "Reveal 25-word mnemonic seed phrase"),
        action_line("r", "Refresh balance / address / history from RPC"),
    ];

    if app.busy {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Working with monero-wallet-rpc...",
            Style::default().fg(Color::Yellow),
        )));
    }

    if let Some(msg) = &app.wallet.notice {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            msg.as_str(),
            Style::default().fg(Color::Yellow),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Tip: passwords and seed buffers are zeroized on hide/exit.",
        Style::default().fg(DIM),
    )));

    let widget = Paragraph::new(lines)
        .block(panel("Wallet Management"))
        .wrap(Wrap { trim: true });
    frame.render_widget(widget, area);
}

fn draw_create_form(app: &App, frame: &mut Frame, area: Rect) {
    let w = &app.wallet;
    let pass_mask = mask(&w.pass_input);
    let confirm_mask = mask(&w.confirm_input);

    let mut lines = vec![
        Line::from(Span::styled(
            "Calls create_wallet on monero-wallet-rpc (English 25-word seed).",
            Style::default().fg(DIM),
        )),
        Line::from(""),
        field_line(0, w.active_field, "RPC URL     ", &w.rpc_input),
        field_line(1, w.active_field, "Wallet name ", &w.name_input),
        field_line(2, w.active_field, "Password    ", &pass_mask),
        field_line(3, w.active_field, "Confirm     ", &confirm_mask),
        Line::from(""),
        Line::from(Span::styled(
            "Up/Down or Tab: field   Enter: create   Esc: cancel",
            Style::default().fg(DIM),
        )),
    ];

    if let Some(msg) = &w.notice {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            msg.as_str(),
            Style::default().fg(Color::Red),
        )));
    }

    let widget = Paragraph::new(lines)
        .block(panel("Create Wallet"))
        .wrap(Wrap { trim: false });
    frame.render_widget(widget, area);
}

fn draw_open_form(app: &App, frame: &mut Frame, area: Rect) {
    let w = &app.wallet;
    let pass_mask = mask(&w.pass_input);

    let mut lines = vec![
        Line::from(Span::styled(
            "Opens an existing wallet file from monero-wallet-rpc's --wallet-dir.",
            Style::default().fg(DIM),
        )),
        Line::from(""),
        field_line(0, w.active_field, "RPC URL     ", &w.rpc_input),
        field_line(1, w.active_field, "Wallet name ", &w.name_input),
        field_line(2, w.active_field, "Password    ", &pass_mask),
        Line::from(""),
        Line::from(Span::styled(
            "Up/Down or Tab: field   Enter: open   Esc: cancel",
            Style::default().fg(DIM),
        )),
    ];

    if let Some(msg) = &w.notice {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            msg.as_str(),
            Style::default().fg(Color::Red),
        )));
    }

    let widget = Paragraph::new(lines)
        .block(panel("Open Wallet"))
        .wrap(Wrap { trim: false });
    frame.render_widget(widget, area);
}

fn draw_restore_form(app: &App, frame: &mut Frame, area: Rect) {
    let w = &app.wallet;
    let pass_mask = mask(&w.pass_input);
    let confirm_mask = mask(&w.confirm_input);
    let word_count = w.seed_input.split_whitespace().count();
    let count_color = if word_count == 25 {
        Color::Green
    } else {
        Color::Yellow
    };

    let seed_label = format!("Seed ({word_count}/25) ");
    let seed_active = w.active_field == 2;
    let seed_line = Line::from(vec![
        Span::styled(
            if seed_active { "> " } else { "  " },
            if seed_active {
                Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(DIM)
            },
        ),
        Span::styled(seed_label, Style::default().fg(count_color)),
        Span::styled(
            format!(
                "{}{}",
                w.seed_input,
                if seed_active { "_" } else { "" }
            ),
            if seed_active {
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD)
            } else {
                Style::default().fg(Color::Gray)
            },
        ),
    ]);

    let mut lines = vec![
        Line::from(Span::styled(
            "Calls restore_deterministic_wallet. Paste 25 words (Cyrillic supported).",
            Style::default().fg(DIM),
        )),
        Line::from(""),
        field_line(0, w.active_field, "RPC URL     ", &w.rpc_input),
        field_line(1, w.active_field, "Wallet name ", &w.name_input),
        seed_line,
        field_line(3, w.active_field, "Height      ", &w.restore_height_input),
        field_line(4, w.active_field, "Language    ", &w.language_input),
        field_line(5, w.active_field, "Password    ", &pass_mask),
        field_line(6, w.active_field, "Confirm     ", &confirm_mask),
        Line::from(""),
        Line::from(Span::styled(
            "Up/Down/Tab: field   Enter: next/restore   Ctrl+S: restore   Esc: cancel",
            Style::default().fg(DIM),
        )),
    ];

    if app.busy {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            "Restoring wallet on monero-wallet-rpc...",
            Style::default().fg(Color::Yellow),
        )));
    }

    if let Some(msg) = &w.notice {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            msg.as_str(),
            Style::default().fg(Color::Red),
        )));
    }

    let widget = Paragraph::new(lines)
        .block(panel("Import Wallet from Seed"))
        .wrap(Wrap { trim: false });
    frame.render_widget(widget, area);
}

fn draw_password_form(app: &App, frame: &mut Frame, area: Rect) {
    let w = &app.wallet;
    let old_mask = mask(&w.old_pass_input);
    let new_mask = mask(&w.pass_input);
    let confirm_mask = mask(&w.confirm_input);

    let mut lines = vec![
        Line::from(Span::styled(
            "Leave Old password empty if the wallet has no password yet.",
            Style::default().fg(DIM),
        )),
        Line::from(""),
        field_line(0, w.active_field, "Old password ", &old_mask),
        field_line(1, w.active_field, "New password ", &new_mask),
        field_line(2, w.active_field, "Confirm new  ", &confirm_mask),
        Line::from(""),
        Line::from(Span::styled(
            "Up/Down or Tab: field   Enter: save   Esc: cancel",
            Style::default().fg(DIM),
        )),
    ];

    if let Some(msg) = &w.notice {
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            msg.as_str(),
            Style::default().fg(Color::Red),
        )));
    }

    let widget = Paragraph::new(lines)
        .block(panel("Set / Change Password"))
        .wrap(Wrap { trim: false });
    frame.render_widget(widget, area);
}

fn draw_seed(app: &App, frame: &mut Frame, area: Rect) {
    let Some(seed) = app.wallet.seed.as_deref() else {
        draw_menu(app, frame, area);
        return;
    };

    let words: Vec<&str> = seed.split_whitespace().collect();
    let mut lines = vec![
        Line::from(Span::styled(
            "BACKUP THESE 25 WORDS — Anyone with this phrase can spend your XMR.",
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )),
        Line::from(""),
    ];

    for (row_idx, slice) in words.chunks(5).enumerate() {
        let mut spans = Vec::new();
        for (col_idx, word) in slice.iter().enumerate() {
            let num = row_idx * 5 + col_idx + 1;
            spans.push(Span::styled(format!("{num:>2}. "), Style::default().fg(ACCENT)));
            spans.push(Span::styled(
                format!("{word:<13} "),
                Style::default()
                    .fg(Color::White)
                    .add_modifier(Modifier::BOLD),
            ));
        }
        lines.push(Line::from(spans));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Press Esc or x to hide and wipe the seed from memory.",
        Style::default().fg(DIM),
    )));

    let widget = Paragraph::new(lines)
        .block(panel("Mnemonic Seed Phrase"))
        .wrap(Wrap { trim: false });
    frame.render_widget(widget, area);
}

fn action_line<'a>(hotkey: &'a str, label: &'a str) -> Line<'a> {
    Line::from(vec![
        Span::styled(
            format!(" {hotkey} "),
            Style::default()
                .fg(Color::Black)
                .bg(ACCENT)
                .add_modifier(Modifier::BOLD),
        ),
        Span::raw("  "),
        Span::styled(label, Style::default().fg(Color::White)),
    ])
}

fn field_line(idx: usize, active: usize, label: &str, value: &str) -> Line<'static> {
    let is_active = idx == active;
    let marker = if is_active { "> " } else { "  " };
    let marker_style = if is_active {
        Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(DIM)
    };
    let value_style = if is_active {
        Style::default()
            .fg(Color::White)
            .add_modifier(Modifier::BOLD)
    } else {
        Style::default().fg(Color::Gray)
    };
    let cursor = if is_active { "_" } else { "" };

    Line::from(vec![
        Span::styled(marker.to_string(), marker_style),
        Span::styled(label.to_string(), Style::default().fg(DIM)),
        Span::styled(format!("{value}{cursor}"), value_style),
    ])
}

fn mask(secret: &str) -> String {
    "*".repeat(secret.chars().count())
}