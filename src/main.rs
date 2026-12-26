use std::io;
use std::time::Duration;

use crossterm::event::{self, Event, KeyCode, KeyEventKind};
use ratatui::layout::{Constraint, Direction, Layout, Rect};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Borders, Cell, Paragraph, Row, Table, TableState, Tabs, Wrap};
use ratatui::{DefaultTerminal, Frame};

const ACCENT: Color = Color::Rgb(255, 102, 0);
const DIM: Color = Color::DarkGray;
const BG_ROW_SELECTED: Color = Color::Rgb(45, 32, 22);

#[derive(Copy, Clone, Eq, PartialEq)]
enum Tab {
    Overview,
    Send,
    Receive,
    History,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Overview, Tab::Send, Tab::Receive, Tab::History];

    fn title(self) -> &'static str {
        match self {
            Tab::Overview => "1 Overview",
            Tab::Send => "2 Send",
            Tab::Receive => "3 Receive",
            Tab::History => "4 History",
        }
    }

    fn index(self) -> usize {
        match self {
            Tab::Overview => 0,
            Tab::Send => 1,
            Tab::Receive => 2,
            Tab::History => 3,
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
    direction: &'static str,
    amount: &'static str,
    status: &'static str,
    age: &'static str,
    txid: &'static str,
    fee: &'static str,
    confirmations: u64,
}

struct Subaddress {
    label: &'static str,
    address: &'static str,
    balance: &'static str,
}

struct App {
    tab: Tab,
    should_quit: bool,
    tx_state: TableState,
    addr_state: TableState,
    txs: Vec<Tx>,
    addresses: Vec<Subaddress>,
    balance_total: &'static str,
    balance_unlocked: &'static str,
    balance_pending: &'static str,
    network: &'static str,
    rpc_url: &'static str,
    height: u64,
    target_height: u64,
    status: String,
    ticks: u64,
}

impl App {
    fn new() -> Self {
        let mut tx_state = TableState::default();
        tx_state.select(Some(0));

        let mut addr_state = TableState::default();
        addr_state.select(Some(0));

        // Mock data until monero-wallet-rpc client lands
        let txs = vec![
            Tx {
                direction: "IN",
                amount: "+2.450000000000",
                status: "confirmed",
                age: "14m ago",
                txid: "9f3c...a81d4e",
                fee: "0.000000",
                confirmations: 7,
            },
            Tx {
                direction: "OUT",
                amount: "-0.750000000000",
                status: "confirmed",
                age: "2h ago",
                txid: "4a19...72bc09",
                fee: "0.000031",
                confirmations: 61,
            },
            Tx {
                direction: "IN",
                amount: "+0.185000000000",
                status: "pending",
                age: "1m ago",
                txid: "c7d2...11f03b",
                fee: "0.000000",
                confirmations: 0,
            },
            Tx {
                direction: "OUT",
                amount: "-1.200000000000",
                status: "confirmed",
                age: "1d ago",
                txid: "e805...9d44fa",
                fee: "0.000028",
                confirmations: 724,
            },
        ];

        let addresses = vec![
            Subaddress {
                label: "Primary",
                address: "55LTR8KniP4LQGJSPtbYDacR7dz8RBFpsfAKMaMuwUNg...",
                balance: "1.885000",
            },
            Subaddress {
                label: "Donations",
                address: "78xW2mQ9sT4pBvC6nK1rLdF3hJ8gY5uZ2aN0eM4qR9...",
                balance: "0.565000",
            },
            Subaddress {
                label: "VPS billing",
                address: "7B4kP1zN8qW3mX6vC9rT2yF5hJ7dL0sA4gE8uQ3pK2...",
                balance: "0.000000",
            },
        ];

        Self {
            tab: Tab::Overview,
            should_quit: false,
            tx_state,
            addr_state,
            txs,
            addresses,
            balance_total: "2.450000000000",
            balance_unlocked: "2.265000000000",
            balance_pending: "0.185000000000",
            network: "stagenet",
            rpc_url: "http://127.0.0.1:38083",
            height: 1_742_310,
            target_height: 1_742_310,
            status: "Connected (mock)".into(),
            ticks: 0,
        }
    }

    fn handle_key(&mut self, code: KeyCode) {
        match code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Tab | KeyCode::Right | KeyCode::Char('l') => self.tab = self.tab.next(),
            KeyCode::BackTab | KeyCode::Left | KeyCode::Char('h') => self.tab = self.tab.prev(),
            KeyCode::Char('1') => self.tab = Tab::Overview,
            KeyCode::Char('2') => self.tab = Tab::Send,
            KeyCode::Char('3') => self.tab = Tab::Receive,
            KeyCode::Char('4') => self.tab = Tab::History,
            KeyCode::Down | KeyCode::Char('j') => self.move_selection(1),
            KeyCode::Up | KeyCode::Char('k') => self.move_selection(-1),
            KeyCode::Char('r') => {
                self.ticks += 1;
                self.status = format!("Mock refresh #{} ok", self.ticks);
            }
            _ => {}
        }
    }

    fn move_selection(&mut self, delta: isize) {
        match self.tab {
            Tab::Overview | Tab::History => shift_table(&mut self.tx_state, self.txs.len(), delta),
            Tab::Receive => shift_table(&mut self.addr_state, self.addresses.len(), delta),
            Tab::Send => {}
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
            Tab::Overview => self.draw_overview(frame, chunks[1]),
            Tab::Send => self.draw_send(frame, chunks[1]),
            Tab::Receive => self.draw_receive(frame, chunks[1]),
            Tab::History => self.draw_history(frame, chunks[1]),
        }

        self.draw_footer(frame, chunks[2]);
    }

    fn draw_header(&self, frame: &mut Frame, area: Rect) {
        let titles: Vec<Line> = Tab::ALL.iter().map(|t| Line::from(t.title())).collect();
        let synced = self.height >= self.target_height;
        let badge = if synced { "SYNCED" } else { "SYNCING" };
        let badge_color = if synced { Color::Green } else { Color::Yellow };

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

    fn draw_overview(&mut self, frame: &mut Frame, area: Rect) {
        let rows = Layout::default()
            .direction(Direction::Vertical)
            .constraints([Constraint::Length(7), Constraint::Min(6)])
            .split(area);

        let cards = Layout::default()
            .direction(Direction::Horizontal)
            .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
            .split(rows[0]);

        let balance = Paragraph::new(vec![
            Line::from(vec![
                Span::styled("Total     ", Style::default().fg(DIM)),
                Span::styled(
                    format!("{} XMR", self.balance_total),
                    Style::default().fg(ACCENT).add_modifier(Modifier::BOLD),
                ),
            ]),
            Line::from(vec![
                Span::styled("Unlocked  ", Style::default().fg(DIM)),
                Span::styled(
                    format!("{} XMR", self.balance_unlocked),
                    Style::default().fg(Color::Green),
                ),
            ]),
            Line::from(vec![
                Span::styled("Pending   ", Style::default().fg(DIM)),
                Span::styled(
                    format!("{} XMR", self.balance_pending),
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
                Span::styled(self.network, Style::default().fg(Color::White)),
            ]),
            Line::from(vec![
                Span::styled("Height    ", Style::default().fg(DIM)),
                Span::styled(
                    format!("{} / {}", self.height, self.target_height),
                    Style::default().fg(Color::White),
                ),
            ]),
            Line::from(vec![
                Span::styled("RPC       ", Style::default().fg(DIM)),
                Span::styled(self.rpc_url, Style::default().fg(Color::Gray)),
            ]),
            Line::from(""),
            Line::from(vec![
                Span::styled("Status    ", Style::default().fg(DIM)),
                Span::styled(&self.status, Style::default().fg(Color::Green)),
            ]),
        ])
        .block(panel("Node & Sync"));

        frame.render_widget(balance, cards[0]);
        frame.render_widget(node, cards[1]);
        self.draw_tx_table(frame, rows[1], "Recent Transactions");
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
        let rows: Vec<Row> = self
            .addresses
            .iter()
            .map(|a| {
                Row::new(vec![
                    Cell::from(a.label),
                    Cell::from(a.balance),
                    Cell::from(a.address),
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
                    Span::styled(tx.txid, Style::default().fg(Color::White)),
                    Span::styled("   Fee: ", Style::default().fg(DIM)),
                    Span::styled(format!("{} XMR", tx.fee), Style::default().fg(Color::Gray)),
                ]),
                Line::from(vec![
                    Span::styled("Confirmations: ", Style::default().fg(DIM)),
                    Span::styled(tx.confirmations.to_string(), Style::default().fg(ACCENT)),
                    Span::styled("   Status: ", Style::default().fg(DIM)),
                    Span::styled(tx.status, Style::default().fg(Color::White)),
                ]),
            ]
        } else {
            vec![Line::from("No transaction selected")]
        };

        frame.render_widget(Paragraph::new(detail).block(panel("Selected Tx")), chunks[1]);
    }

    fn draw_tx_table(&mut self, frame: &mut Frame, area: Rect, title: &str) {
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
                    Cell::from(tx.direction).style(Style::default().fg(dir_color)),
                    Cell::from(tx.amount),
                    Cell::from(tx.status).style(Style::default().fg(status_color)),
                    Cell::from(tx.age),
                    Cell::from(tx.txid),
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
            key("Tab/1-4"),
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

fn panel(title: &str) -> Block<'_> {
    Block::default()
        .borders(Borders::ALL)
        .title(Span::styled(
            format!(" {} ", title),
            Style::default().fg(Color::White).add_modifier(Modifier::BOLD),
        ))
        .border_style(Style::default().fg(DIM))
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
        terminal.draw(|frame| app.draw(frame))?;

        if event::poll(Duration::from_millis(120))? {
            if let Event::Key(key_event) = event::read()? {
                if key_event.kind == KeyEventKind::Press {
                    app.handle_key(key_event.code);
                }
            }
        }
    }

    Ok(())
}

fn main() -> io::Result<()> {
    let mut terminal = ratatui::init();
    let result = run(&mut terminal);
    ratatui::restore();
    result
}