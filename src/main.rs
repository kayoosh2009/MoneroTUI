mod rpc;
mod ui;

use std::io;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;
use std::time::Duration;

use crossterm::event::{
    self, DisableBracketedPaste, EnableBracketedPaste, Event, KeyCode, KeyEventKind, KeyModifiers,
};
use crossterm::execute;
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState, Tabs, Wrap};
use ratatui::{DefaultTerminal, Frame};
use zeroize::Zeroize;

use rpc::{format_xmr, RpcClient, WalletSnapshot};
use ui::wallet::{WalletMode, WalletState};
use ui::{panel, ACCENT, BG_ROW_SELECTED, DIM};

#[derive(Copy, Clone, Eq, PartialEq)]
enum Tab {
    Overview,
    Send,
    Receive,
    History,
    Wallet,
}

impl Tab {
    const ALL: [Tab; 5] = [
        Tab::Overview,
        Tab::Send,
        Tab::Receive,
        Tab::History,
        Tab::Wallet,
    ];

    fn title(self) -> &'static str {
        match self {
            Tab::Overview => "1 Overview",
            Tab::Send => "2 Send",
            Tab::Receive => "3 Receive",
            Tab::History => "4 History",
            Tab::Wallet => "5 Wallet",
        }
    }

    fn index(self) -> usize {
        match self {
            Tab::Overview => 0,
            Tab::Send => 1,
            Tab::Receive => 2,
            Tab::History => 3,
            Tab::Wallet => 4,
        }
    }

    fn next(self) -> Tab {
        Tab::ALL[(self.index() + 1) % Tab::ALL.len()]
    }

    fn prev(self) -> Tab {
        Tab::ALL[(self.index() + Tab::ALL.len() - 1) % Tab::ALL.len()]
    }
}

struct Tx {
    direction: String,
    amount: String,
    status: String,
    age: String,
    txid: String,
    fee: String,
    confirmations: u64,
}

struct Subaddress {
    label: String,
    address: String,
    balance: String,
}

enum RpcEvent {
    WalletCreated {
        name: String,
        seed: Result<String, String>,
        snapshot: Result<WalletSnapshot, String>,
    },
    WalletOpened {
        name: String,
        snapshot: Result<WalletSnapshot, String>,
    },
    WalletRestored {
        name: String,
        snapshot: Result<WalletSnapshot, String>,
    },
    PasswordChanged(Result<(), String>),
    SeedLoaded(Result<String, String>),
    Refreshed(Result<WalletSnapshot, String>),
    ActionError(String),
}

struct App {
    tab: Tab,
    should_quit: bool,
    connected: bool,
    busy: bool,
    tx_state: TableState,
    addr_state: TableState,
    txs: Vec<Tx>,
    addresses: Vec<Subaddress>,
    balance_total: Option<String>,
    balance_unlocked: Option<String>,
    balance_pending: Option<String>,
    network: String,
    rpc_url: String,
    height: Option<u64>,
    target_height: Option<u64>,
    status: String,
    wallet: WalletState,
    rpc_tx: Sender<RpcEvent>,
    rpc_rx: Receiver<RpcEvent>,
}

impl App {
    fn new() -> Self {
        let (rpc_tx, rpc_rx) = mpsc::channel();
        let rpc_url = std::env::var("MONERO_RPC_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:38083".into());

        Self {
            tab: Tab::Wallet,
            should_quit: false,
            connected: false,
            busy: false,
            tx_state: TableState::default(),
            addr_state: TableState::default(),
            txs: Vec::new(),
            addresses: Vec::new(),
            balance_total: None,
            balance_unlocked: None,
            balance_pending: None,
            network: "—".into(),
            wallet: WalletState::new(rpc_url.clone()),
            rpc_url,
            height: None,
            target_height: None,
            status: "Disconnected — open tab 5 Wallet to create/load".into(),
            rpc_tx,
            rpc_rx,
        }
    }

    fn poll_rpc(&mut self) {
        while let Ok(ev) = self.rpc_rx.try_recv() {
            self.busy = false;
            match ev {
                RpcEvent::WalletCreated {
                    name,
                    seed,
                    snapshot,
                } => {
                    self.wallet.clear_form_passwords();
                    self.wallet.wallet_name = Some(name.clone());
                    self.connected = true;
                    match snapshot {
                        Ok(snap) => self.apply_snapshot(snap),
                        Err(e) => self.status = format!("Wallet created, refresh error: {e}"),
                    }
                    match seed {
                        Ok(mnemonic) => {
                            self.wallet.seed = Some(mnemonic);
                            self.wallet.mode = WalletMode::Seed;
                            self.wallet.notice = None;
                            self.status = format!("Wallet '{name}' created — back up your seed!");
                        }
                        Err(e) => {
                            self.wallet.mode = WalletMode::Menu;
                            self.wallet.notice = Some(format!("Failed to load seed: {e}"));
                        }
                    }
                }
                RpcEvent::WalletOpened { name, snapshot } => {
                    self.wallet.clear_form_passwords();
                    self.wallet.wallet_name = Some(name.clone());
                    self.wallet.mode = WalletMode::Menu;
                    self.wallet.notice = None;
                    match snapshot {
                        Ok(snap) => {
                            self.apply_snapshot(snap);
                            self.status = format!("Opened wallet '{name}'");
                        }
                        Err(e) => {
                            self.connected = true;
                            self.status = format!("Opened '{name}', refresh error: {e}");
                        }
                    }
                }
                RpcEvent::WalletRestored { name, snapshot } => {
                    self.wallet.clear_form_passwords();
                    self.wallet.clear_seed_input();
                    self.wallet.wallet_name = Some(name.clone());
                    self.wallet.mode = WalletMode::Menu;
                    self.wallet.notice = Some(format!(
                        "Wallet '{name}' restored — daemon scan runs in background."
                    ));
                    match snapshot {
                        Ok(snap) => {
                            self.apply_snapshot(snap);
                            self.status = format!("Restored wallet '{name}'");
                        }
                        Err(e) => {
                            self.connected = true;
                            self.status = format!("Restored '{name}', refresh error: {e}");
                        }
                    }
                }
                RpcEvent::PasswordChanged(res) => {
                    self.wallet.clear_form_passwords();
                    match res {
                        Ok(()) => {
                            self.wallet.mode = WalletMode::Menu;
                            self.wallet.notice = Some("Wallet password updated.".into());
                            self.status = "Password updated".into();
                        }
                        Err(e) => {
                            self.wallet.notice = Some(format!("Password change failed: {e}"));
                            self.status = "Password change failed".into();
                        }
                    }
                }
                RpcEvent::SeedLoaded(res) => match res {
                    Ok(mnemonic) => {
                        self.wallet.seed = Some(mnemonic);
                        self.wallet.mode = WalletMode::Seed;
                        self.wallet.notice = None;
                        self.status = "Seed phrase revealed (Esc/x to wipe)".into();
                    }
                    Err(e) => {
                        self.wallet.notice = Some(format!("query_key failed: {e}"));
                        self.status = "Could not load seed".into();
                    }
                },
                RpcEvent::Refreshed(res) => match res {
                    Ok(snap) => self.apply_snapshot(snap),
                    Err(e) => {
                        self.connected = false;
                        self.status = format!("RPC error: {e}");
                        if self.tab == Tab::Wallet {
                            self.wallet.notice = Some(e);
                        }
                    }
                },
                RpcEvent::ActionError(msg) => {
                    self.wallet.notice = Some(msg.clone());
                    self.status = msg;
                }
            }
        }
    }

    fn apply_snapshot(&mut self, snap: WalletSnapshot) {
        self.connected = true;
        self.balance_total = Some(format_xmr(snap.balance_total));
        self.balance_unlocked = Some(format_xmr(snap.balance_unlocked));
        self.balance_pending = Some(format_xmr(
            snap.balance_total.saturating_sub(snap.balance_unlocked),
        ));
        self.height = Some(snap.height);
        self.network = snap.network;

        self.addresses = snap
            .addresses
            .into_iter()
            .map(|a| Subaddress {
                label: a.label,
                address: a.address,
                balance: a.balance,
            })
            .collect();
        if self.addresses.is_empty() {
            self.addr_state.select(None);
        } else if self.addr_state.selected().is_none() {
            self.addr_state.select(Some(0));
        }

        self.txs = snap
            .txs
            .into_iter()
            .map(|t| Tx {
                direction: t.direction,
                amount: t.amount,
                status: t.status,
                age: t.age,
                txid: t.txid,
                fee: t.fee,
                confirmations: t.confirmations,
            })
            .collect();
        if self.txs.is_empty() {
            self.tx_state.select(None);
        } else if self.tx_state.selected().is_none() {
            self.tx_state.select(Some(0));
        }

        self.status = "Connected to monero-wallet-rpc".into();
    }

    fn handle_wallet_form_key(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        if modifiers.contains(KeyModifiers::CONTROL) && matches!(code, KeyCode::Char('s')) {
            self.submit_active_wallet_form();
            return;
        }

        match code {
            KeyCode::Esc => {
                self.wallet.clear_form_passwords();
                self.wallet.clear_seed_input();
                self.wallet.notice = None;
                self.wallet.mode = WalletMode::Menu;
            }
            KeyCode::Up | KeyCode::BackTab => {
                let count = self.wallet.field_count();
                if count > 0 {
                    self.wallet.active_field = (self.wallet.active_field + count - 1) % count;
                }
            }
            KeyCode::Down | KeyCode::Tab => {
                let count = self.wallet.field_count();
                if count > 0 {
                    self.wallet.active_field = (self.wallet.active_field + 1) % count;
                }
            }
            KeyCode::Backspace => {
                if let Some(field) = self.wallet.active_field_mut() {
                    field.pop();
                }
            }
            KeyCode::Enter => {
                let count = self.wallet.field_count();
                if self.wallet.mode == WalletMode::Restore && self.wallet.active_field + 1 < count {
                    self.wallet.active_field += 1;
                } else {
                    self.submit_active_wallet_form();
                }
            }
            KeyCode::Char(c) if !modifiers.contains(KeyModifiers::CONTROL) => {
                if let Some(field) = self.wallet.active_field_mut() {
                    field.push(c);
                }
            }
            _ => {}
        }
    }

    fn handle_paste(&mut self, mut text: String) {
        if self.tab != Tab::Wallet || !self.wallet.is_editing() {
            text.zeroize();
            return;
        }

        let is_seed_field = self.wallet.mode == WalletMode::Restore && self.wallet.active_field == 2;
        if let Some(field) = self.wallet.active_field_mut() {
            if is_seed_field {
                let mut normalized = text.split_whitespace().collect::<Vec<_>>().join(" ");
                if !normalized.is_empty() {
                    if !field.is_empty() && !field.ends_with(' ') {
                        field.push(' ');
                    }
                    field.push_str(&normalized);
                }
                normalized.zeroize();
            } else {
                let cleaned: String = text.chars().filter(|&c| c != '\r' && c != '\n').collect();
                field.push_str(&cleaned);
            }
        }
        text.zeroize();
    }

    fn submit_active_wallet_form(&mut self) {
        match self.wallet.mode {
            WalletMode::Create => self.submit_create_wallet(),
            WalletMode::Open => self.submit_open_wallet(),
            WalletMode::Restore => self.submit_restore_wallet(),
            WalletMode::Password => self.submit_change_password(),
            _ => {}
        }
    }

    fn submit_open_wallet(&mut self) {
        if self.busy {
            return;
        }
        let rpc_url = self.wallet.rpc_input.trim().to_string();
        let name = self.wallet.name_input.trim().to_string();
        if rpc_url.is_empty() {
            self.wallet.notice = Some("RPC URL is required.".into());
            return;
        }
        if name.is_empty() {
            self.wallet.notice = Some("Wallet name is required.".into());
            return;
        }

        let mut password = self.wallet.pass_input.clone();
        self.rpc_url = rpc_url.clone();
        self.wallet.notice = None;
        self.busy = true;
        self.status = format!("Opening wallet '{name}'...");

        let tx = self.rpc_tx.clone();
        thread::spawn(move || {
            let result = match RpcClient::new(&rpc_url) {
                Ok(client) => match client.open_wallet(&name, &password) {
                    Ok(()) => RpcEvent::WalletOpened {
                        name,
                        snapshot: client.fetch_snapshot(),
                    },
                    Err(e) => RpcEvent::ActionError(format!("open_wallet failed: {e}")),
                },
                Err(e) => RpcEvent::ActionError(e),
            };
            password.zeroize();
            let _ = tx.send(result);
        });
    }

    fn submit_restore_wallet(&mut self) {
        if self.busy {
            return;
        }
        let rpc_url = self.wallet.rpc_input.trim().to_string();
        let name = self.wallet.name_input.trim().to_string();
        let mut seed = self
            .wallet
            .seed_input
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let word_count = seed.split_whitespace().count();
        let height_raw = self.wallet.restore_height_input.trim();
        let restore_height = if height_raw.is_empty() {
            0
        } else {
            match height_raw.parse::<u64>() {
                Ok(h) => h,
                Err(_) => {
                    seed.zeroize();
                    self.wallet.notice = Some("Restore height must be a number.".into());
                    return;
                }
            }
        };
        let language = {
            let l = self.wallet.language_input.trim();
            if l.is_empty() {
                "Russian".to_string()
            } else {
                l.to_string()
            }
        };

        if rpc_url.is_empty() {
            seed.zeroize();
            self.wallet.notice = Some("RPC URL is required.".into());
            return;
        }
        if name.is_empty() {
            seed.zeroize();
            self.wallet.notice = Some("Wallet name is required.".into());
            return;
        }
        if word_count != 25 {
            seed.zeroize();
            self.wallet.notice = Some(format!("Seed must be 25 words (got {word_count})."));
            return;
        }
        if self.wallet.pass_input != self.wallet.confirm_input {
            seed.zeroize();
            self.wallet.notice = Some("Passwords do not match.".into());
            return;
        }

        let mut password = self.wallet.pass_input.clone();
        self.rpc_url = rpc_url.clone();
        self.wallet.notice = None;
        self.busy = true;
        self.status = format!("Restoring wallet '{name}' ({language})...");

        let tx = self.rpc_tx.clone();
        thread::spawn(move || {
            let result = match RpcClient::new(&rpc_url) {
                Ok(client) => {
                    match client.restore_wallet(&name, &seed, &password, restore_height, &language)
                    {
                        Ok(()) => RpcEvent::WalletRestored {
                            name,
                            snapshot: client.fetch_snapshot(),
                        },
                        Err(e) => {
                            RpcEvent::ActionError(format!("restore_deterministic_wallet failed: {e}"))
                        }
                    }
                }
                Err(e) => RpcEvent::ActionError(e),
            };
            seed.zeroize();
            password.zeroize();
            let _ = tx.send(result);
        });
    }

    fn submit_create_wallet(&mut self) {
        if self.busy {
            return;
        }
        let rpc_url = self.wallet.rpc_input.trim().to_string();
        let name = self.wallet.name_input.trim().to_string();
        if rpc_url.is_empty() {
            self.wallet.notice = Some("RPC URL is required.".into());
            return;
        }
        if name.is_empty() {
            self.wallet.notice = Some("Wallet name is required.".into());
            return;
        }
        if self.wallet.pass_input != self.wallet.confirm_input {
            self.wallet.notice = Some("Passwords do not match.".into());
            return;
        }

        let mut password = self.wallet.pass_input.clone();
        self.rpc_url = rpc_url.clone();
        self.wallet.notice = None;
        self.busy = true;
        self.status = format!("Creating wallet '{name}'...");

        let tx = self.rpc_tx.clone();
        thread::spawn(move || {
            let result = match RpcClient::new(&rpc_url) {
                Ok(client) => match client.create_wallet(&name, &password, "English") {
                    Ok(()) => {
                        let seed = client.query_mnemonic();
                        let snapshot = client.fetch_snapshot();
                        RpcEvent::WalletCreated {
                            name,
                            seed,
                            snapshot,
                        }
                    }
                    Err(e) => RpcEvent::ActionError(format!("create_wallet failed: {e}")),
                },
                Err(e) => RpcEvent::ActionError(e),
            };
            password.zeroize();
            let _ = tx.send(result);
        });
    }

    fn submit_change_password(&mut self) {
        if self.busy {
            return;
        }
        if self.wallet.pass_input != self.wallet.confirm_input {
            self.wallet.notice = Some("New passwords do not match.".into());
            return;
        }

        let rpc_url = self.rpc_url.clone();
        let mut old_password = self.wallet.old_pass_input.clone();
        let mut new_password = self.wallet.pass_input.clone();
        self.wallet.notice = None;
        self.busy = true;
        self.status = "Updating wallet password...".into();

        let tx = self.rpc_tx.clone();
        thread::spawn(move || {
            let res = RpcClient::new(&rpc_url)
                .and_then(|client| client.change_password(&old_password, &new_password));
            old_password.zeroize();
            new_password.zeroize();
            let _ = tx.send(RpcEvent::PasswordChanged(res));
        });
    }

    fn request_seed(&mut self) {
        if self.busy {
            return;
        }
        let rpc_url = self.rpc_url.clone();
        self.wallet.notice = None;
        self.busy = true;
        self.status = "Loading mnemonic seed...".into();

        let tx = self.rpc_tx.clone();
        thread::spawn(move || {
            let res = RpcClient::new(&rpc_url).and_then(|client| client.query_mnemonic());
            let _ = tx.send(RpcEvent::SeedLoaded(res));
        });
    }

    fn request_refresh(&mut self) {
        if self.busy {
            return;
        }
        let rpc_url = self.rpc_url.clone();
        self.busy = true;
        self.status = "Refreshing from RPC...".into();

        let tx = self.rpc_tx.clone();
        thread::spawn(move || {
            let res = RpcClient::new(&rpc_url).and_then(|client| client.fetch_snapshot());
            let _ = tx.send(RpcEvent::Refreshed(res));
        });
    }

    fn handle_key(&mut self, code: KeyCode, modifiers: KeyModifiers) {
        if self.tab == Tab::Wallet {
            if self.wallet.is_editing() {
                self.handle_wallet_form_key(code, modifiers);
                return;
            }
            if self.wallet.mode == WalletMode::Seed {
                match code {
                    KeyCode::Esc | KeyCode::Char('x') => self.wallet.clear_seed(),
                    KeyCode::Char('q') => {
                        self.wallet.clear_secrets();
                        self.should_quit = true;
                    }
                    KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => {
                        self.wallet.clear_seed();
                        self.tab = self.tab.next();
                    }
                    KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => {
                        self.wallet.clear_seed();
                        self.tab = self.tab.prev();
                    }
                    _ => {}
                }
                return;
            }
            match code {
                KeyCode::Char('i') => {
                    self.wallet.clear_form_passwords();
                    self.wallet.clear_seed_input();
                    self.wallet.rpc_input = self.rpc_url.clone();
                    self.wallet.language_input = "Russian".into();
                    self.wallet.active_field = 1;
                    self.wallet.notice = None;
                    self.wallet.mode = WalletMode::Restore;
                    return;
                }
                KeyCode::Char('o') => {
                    self.wallet.clear_form_passwords();
                    self.wallet.rpc_input = self.rpc_url.clone();
                    self.wallet.active_field = 1;
                    self.wallet.notice = None;
                    self.wallet.mode = WalletMode::Open;
                    return;
                }
                KeyCode::Char('c') => {
                    self.wallet.clear_form_passwords();
                    self.wallet.rpc_input = self.rpc_url.clone();
                    self.wallet.active_field = 1;
                    self.wallet.notice = None;
                    self.wallet.mode = WalletMode::Create;
                    return;
                }
                KeyCode::Char('p') => {
                    self.wallet.clear_form_passwords();
                    self.wallet.active_field = 0;
                    self.wallet.notice = None;
                    self.wallet.mode = WalletMode::Password;
                    return;
                }
                KeyCode::Char('s') => {
                    self.request_seed();
                    return;
                }
                _ => {}
            }
        }

        match code {
            KeyCode::Char('q') => {
                self.wallet.clear_secrets();
                self.should_quit = true;
            }
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => self.tab = self.tab.next(),
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => self.tab = self.tab.prev(),
            KeyCode::Char('1') => self.tab = Tab::Overview,
            KeyCode::Char('2') => self.tab = Tab::Send,
            KeyCode::Char('3') => self.tab = Tab::Receive,
            KeyCode::Char('4') => self.tab = Tab::History,
            KeyCode::Char('5') => self.tab = Tab::Wallet,
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Char('r') => self.request_refresh(),
            _ => {}
        }
    }

    fn move_selection(&mut self, delta: isize) {
        match self.tab {
            Tab::Overview | Tab::History => shift_table(&mut self.tx_state, self.txs.len(), delta),
            Tab::Receive => shift_table(&mut self.addr_state, self.addresses.len(), delta),
            Tab::Send | Tab::Wallet => {}
        }
    }

    fn draw(&mut self, frame: &mut Frame) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([
                Constraint::Length(3),
                Constraint::Min(0),
                Constraint::Length(3),
            ])
            .split(frame.area());

        self.draw_header(frame, chunks[0]);

        match self.tab {
            Tab::Overview => ui::dashboard::draw(self, frame, chunks[1]),
            Tab::Send => self.draw_send(frame, chunks[1]),
            Tab::Receive => self.draw_receive(frame, chunks[1]),
            Tab::History => self.draw_history(frame, chunks[1]),
            Tab::Wallet => ui::wallet::draw(self, frame, chunks[1]),
        }

        self.draw_footer(frame, chunks[2]);
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let titles: Vec<Line> = Tab::ALL.iter().map(|t| Line::from(t.title())).collect();
        let (badge, badge_color) = match (self.connected, self.height, self.target_height) {
            (false, _, _) => ("OFFLINE", Color::Red),
            (true, Some(h), Some(t)) if t > 0 && h >= t => ("SYNCED", Color::Green),
            (true, Some(_), None) => ("ONLINE", Color::Green),
            (true, _, _) => ("SYNCING", Color::Yellow),
        };

        let tabs = Tabs::new(titles)
            .block(
                Block::default()
                    .borders(Borders::ALL)
                    .title(Line::from(vec![
                        Span::styled(
                            " MONERO TUI ",
                            Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                        ),
                        Span::styled(
                            format!("[{}] ", badge),
                            Style::default().fg(badge_color),
                        ),
                    ]))
                    .border_style(Style::default().fg(DIM)),
            )
            .select(self.tab.index())
            .style(Style::default().fg(Color::Gray))
            .highlight_style(
                Style::default()
                    .fg(ACCENT)
                    .add_modifier(Modifier::BOLD),
            )
            .divider(" | ");

        frame.render_widget(tabs, area);
    }

    fn draw_send(&self, frame: &mut Frame, area: Rect) {
        let content = Paragraph::new(vec![
            Line::from(Span::styled(
                "Transfer form comes in the next patch.",
                Style::default().fg(Color::White),
            )),
            Line::from(""),
            Line::from(Span::styled("Address:   <paste XMR address>", Style::default().fg(DIM))),
            Line::from(Span::styled("Amount:    0.000000000000 XMR", Style::default().fg(DIM))),
            Line::from(Span::styled("Priority:  normal", Style::default().fg(DIM))),
            Line::from(Span::styled("Subtract:  fee from amount [ ]", Style::default().fg(DIM))),
        ])
        .block(panel("Send XMR"))
        .wrap(Wrap { trim: true });

        frame.render_widget(content, area);
    }

    fn draw_receive(&mut self, frame: &mut Frame, area: Rect) {
        if self.addresses.is_empty() {
            let empty = Paragraph::new(Line::from(Span::styled(
                "No subaddresses loaded — connect monero-wallet-rpc.",
                Style::default().fg(DIM),
            )))
            .block(panel("Receive (Subaddresses)"));
            frame.render_widget(empty, area);
            return;
        }

        let rows: Vec<Row> = self
            .addresses
            .iter()
            .map(|a| {
                Row::new(vec![
                    Cell::from(a.label.clone()),
                    Cell::from(a.balance.clone()),
                    Cell::from(a.address.clone()),
                ])
            })
            .collect();

        let table = Table::new(
            rows,
            [
                Constraint::Length(14),
                Constraint::Length(12),
                Constraint::Min(24),
            ],
        )
        .header(
            Row::new(["Label", "Balance", "Subaddress"])
                .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        )
        .block(panel("Receive (Subaddresses)"))
        .row_highlight_style(Style::default().bg(BG_ROW_SELECTED).add_modifier(Modifier::BOLD))
        .highlight_symbol("> ");

        frame.render_stateful_widget(table, area, &mut self.addr_state);
    }

    fn draw_history(&mut self, frame: &mut Frame, area: Rect) {
        let chunks = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Min(6), Constraint::Length(5)])
            .split(area);

        self.draw_tx_table(frame, chunks[0], "Transaction History");

        let detail = if let Some(tx) = self.tx_state.selected().and_then(|i| self.txs.get(i)) {
            vec![
                Line::from(vec![
                    Span::styled("TXID: ", Style::default().fg(DIM)),
                    Span::styled(tx.txid.as_str(), Style::default().fg(Color::White)),
                    Span::styled("   Fee: ", Style::default().fg(DIM)),
                    Span::styled(format!("{} XMR", tx.fee), Style::default().fg(Color::Gray)),
                ]),
                Line::from(vec![
                    Span::styled("Confirmations: ", Style::default().fg(DIM)),
                    Span::styled(tx.confirmations.to_string(), Style::default().fg(ACCENT)),
                    Span::styled("   Status: ", Style::default().fg(DIM)),
                    Span::styled(tx.status.as_str(), Style::default().fg(Color::White)),
                ]),
            ]
        } else {
            vec![Line::from("No transaction selected")]
        };

        frame.render_widget(Paragraph::new(detail).block(panel("Selected Tx")), chunks[1]);
    }

    fn draw_tx_table(&mut self, frame: &mut Frame, area: Rect, title: &str) {
        if self.txs.is_empty() {
            let empty = Paragraph::new(Line::from(Span::styled(
                "No transactions loaded.",
                Style::default().fg(DIM),
            )))
            .block(panel(title));
            frame.render_widget(empty, area);
            return;
        }

        let rows: Vec<Row> = self
            .txs
            .iter()
            .map(|tx| {
                let dir_color = if tx.direction == "IN" {
                    Color::Green
                } else {
                    Color::Red
                };
                let status_color = if tx.status == "confirmed" {
                    Color::Gray
                } else {
                    Color::Yellow
                };
                Row::new(vec![
                    Cell::from(tx.direction.clone()).style(Style::default().fg(dir_color)),
                    Cell::from(tx.amount.clone()),
                    Cell::from(tx.status.clone()).style(Style::default().fg(status_color)),
                    Cell::from(tx.age.clone()),
                    Cell::from(tx.txid.clone()),
                ])
            })
            .collect();

        let table = Table::new(
            rows,
            [
                Constraint::Length(5),
                Constraint::Length(18),
                Constraint::Length(11),
                Constraint::Length(10),
                Constraint::Min(14),
            ],
        )
        .header(
            Row::new(["Dir", "Amount (XMR)", "Status", "Age", "TXID"])
                .style(Style::default().fg(ACCENT).add_modifier(Modifier::BOLD)),
        )
        .block(panel(title))
        .row_highlight_style(Style::default().bg(BG_ROW_SELECTED).add_modifier(Modifier::BOLD))
        .highlight_symbol("> ");

        frame.render_stateful_widget(table, area, &mut self.tx_state);
    }

    fn draw_footer(&self, frame: &mut Frame, area: Rect) {
        let keys = Paragraph::new(Line::from(vec![
            key("Tab/1-5"),
            Span::raw(" views   "),
            key("j/k"),
            Span::raw(" move   "),
            key("r"),
            Span::raw(" refresh   "),
            key("q"),
            Span::raw(" quit"),
        ]))
        .block(Block::default().borders(Borders::ALL).border_style(Style::default().fg(DIM)));

        frame.render_widget(keys, area);
    }
}

fn key(label: &str) -> Span<'_> {
    Span::styled(
        format!(" {} ", label),
        Style::default().fg(Color::Black).bg(ACCENT).add_modifier(Modifier::BOLD),
    )
}

fn shift_table(state: &mut TableState, len: usize, delta: isize) {
    if len == 0 {
        state.select(None);
        return;
    }
    let current = state.selected().unwrap_or(0) as isize;
    let next = (current + delta).rem_euclid(len as isize) as usize;
    state.select(Some(next));
}

fn run(terminal: &mut DefaultTerminal) -> io::Result<()> {
    let mut app = App::new();

    while !app.should_quit {
        app.poll_rpc();
        terminal.draw(|frame| app.draw(frame))?;

        if event::poll(Duration::from_millis(80))? {
            match event::read()? {
                Event::Key(key_event) if key_event.kind == KeyEventKind::Press => {
                    app.handle_key(key_event.code, key_event.modifiers);
                }
                Event::Paste(text) => {
                    app.handle_paste(text);
                }
                _ => {}
            }
        }
    }

    app.wallet.clear_secrets();

    Ok(())
}

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let _ = execute!(io::stdout(), EnableBracketedPaste);
    let result = run(&mut terminal);
    let _ = execute!(io::stdout(), DisableBracketedPaste);
    ratatui::restore();
    result
}