use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::blocking::Client;
use serde::de::DeserializeOwned;
use serde::Deserialize;
use serde_json::{json, Value};

pub struct RpcClient {
    endpoint: String,
    client: Client,
}

pub struct SubaddrDto {
    pub label: String,
    pub address: String,
    pub balance: String,
}

pub struct TxDto {
    pub direction: String,
    pub amount: String,
    pub status: String,
    pub age: String,
    pub txid: String,
    pub fee: String,
    pub confirmations: u64,
}

pub struct WalletSnapshot {
    pub balance_total: u64,
    pub balance_unlocked: u64,
    pub height: u64,
    pub network: String,
    pub addresses: Vec<SubaddrDto>,
    pub txs: Vec<TxDto>,
}

#[derive(Deserialize)]
struct JsonRpcResponse<T> {
    result: Option<T>,
    error: Option<JsonRpcError>,
}

#[derive(Deserialize)]
struct JsonRpcError {
    message: String,
}

#[derive(Deserialize)]
struct GetBalanceResult {
    balance: u64,
    #[serde(default)]
    unlocked_balance: u64,
}

#[derive(Deserialize)]
struct GetHeightResult {
    height: u64,
}

#[derive(Deserialize)]
struct GetAddressResult {
    address: String,
    #[serde(default)]
    addresses: Vec<AddressEntry>,
}

#[derive(Deserialize)]
struct AddressEntry {
    address: String,
    #[serde(default)]
    label: String,
}

#[derive(Deserialize)]
struct QueryKeyResult {
    key: String,
}

#[derive(Deserialize, Default)]
struct GetTransfersResult {
    #[serde(rename = "in", default)]
    incoming: Vec<TransferEntry>,
    #[serde(default)]
    out: Vec<TransferEntry>,
    #[serde(default)]
    pending: Vec<TransferEntry>,
    #[serde(default)]
    pool: Vec<TransferEntry>,
}

#[derive(Deserialize)]
struct TransferEntry {
    txid: String,
    amount: u64,
    #[serde(default)]
    fee: u64,
    #[serde(default)]
    confirmations: u64,
    #[serde(default)]
    timestamp: u64,
}

impl RpcClient {
    pub fn new(base_url: &str) -> Result<Self, String> {
        let trimmed = base_url.trim().trim_end_matches('/');
        if trimmed.is_empty() {
            return Err("RPC URL is empty".into());
        }

        let endpoint = if trimmed.ends_with("/json_rpc") {
            trimmed.to_string()
        } else {
            format!("{trimmed}/json_rpc")
        };

        let client = Client::builder()
            .timeout(Duration::from_secs(120))
            .build()
            .map_err(|e| format!("HTTP client error: {e}"))?;

        Ok(Self { endpoint, client })
    }

    fn call<T: DeserializeOwned>(&self, method: &str, params: Value) -> Result<T, String> {
        let body = json!({
            "jsonrpc": "2.0",
            "id": "0",
            "method": method,
            "params": params,
        });

        let resp = self.client.post(&self.endpoint).json(&body).send().map_err(|e| {
            if e.is_connect() {
                format!(
                    "Cannot connect to {} — is monero-wallet-rpc running?",
                    self.endpoint
                )
            } else if e.is_timeout() {
                format!("RPC timeout waiting for {}", self.endpoint)
            } else {
                format!("RPC request failed: {e}")
            }
        })?;

        let status = resp.status();
        if status.as_u16() == 401 {
            return Err(
                "RPC requires auth (401). Start monero-wallet-rpc with --disable-rpc-login for now."
                    .into(),
            );
        }
        if !status.is_success() {
            return Err(format!("RPC HTTP error: {status}"));
        }

        let parsed: JsonRpcResponse<T> = resp
            .json()
            .map_err(|e| format!("Invalid RPC JSON: {e}"))?;

        if let Some(err) = parsed.error {
            return Err(err.message);
        }

        parsed
            .result
            .ok_or_else(|| format!("RPC method '{method}' returned empty result"))
    }

    pub fn create_wallet(
        &self,
        filename: &str,
        password: &str,
        language: &str,
    ) -> Result<(), String> {
        let _: Value = self.call(
            "create_wallet",
            json!({
                "filename": filename,
                "password": password,
                "language": language,
            }),
        )?;
        Ok(())
    }

    pub fn open_wallet(&self, filename: &str, password: &str) -> Result<(), String> {
        let _: Value = self.call(
            "open_wallet",
            json!({
                "filename": filename,
                "password": password,
            }),
        )?;
        Ok(())
    }

    pub fn restore_wallet(
        &self,
        filename: &str,
        seed: &str,
        password: &str,
        restore_height: u64,
        language: &str,
    ) -> Result<(), String> {
        let _: Value = self.call(
            "restore_deterministic_wallet",
            json!({
                "restore_height": restore_height,
                "filename": filename,
                "seed": seed,
                "seed_offset": "",
                "password": password,
                "language": language,
                "autosave_current": true,
            }),
        )?;
        Ok(())
    }

    pub fn change_password(&self, old_password: &str, new_password: &str) -> Result<(), String> {
        let _: Value = self.call(
            "change_wallet_password",
            json!({
                "old_password": old_password,
                "new_password": new_password,
            }),
        )?;
        Ok(())
    }

    pub fn query_mnemonic(&self) -> Result<String, String> {
        let res: QueryKeyResult = self.call("query_key", json!({ "key_type": "mnemonic" }))?;
        Ok(res.key)
    }

    pub fn fetch_snapshot(&self) -> Result<WalletSnapshot, String> {
        let balance: GetBalanceResult =
            self.call("get_balance", json!({ "account_index": 0 }))?;
        let height: GetHeightResult = self.call("get_height", json!({}))?;
        let addr_res: GetAddressResult =
            self.call("get_address", json!({ "account_index": 0 }))?;
        let transfers: GetTransfersResult = self.call(
            "get_transfers",
            json!({
                "in": true,
                "out": true,
                "pending": true,
                "pool": true,
            }),
        )?;

        let network = detect_network(&addr_res.address).to_string();

        let addresses = addr_res
            .addresses
            .into_iter()
            .enumerate()
            .map(|(idx, entry)| SubaddrDto {
                label: if entry.label.is_empty() {
                    if idx == 0 {
                        "Primary".into()
                    } else {
                        format!("Sub #{idx}")
                    }
                } else {
                    entry.label
                },
                address: entry.address,
                balance: "—".into(),
            })
            .collect();

        let mut tagged: Vec<(u64, TxDto)> = Vec::new();
        for t in transfers.incoming {
            tagged.push((
                t.timestamp,
                TxDto {
                    direction: "IN".into(),
                    amount: format!("+{}", format_xmr(t.amount)),
                    status: "confirmed".into(),
                    age: format_age(t.timestamp),
                    txid: shorten_txid(&t.txid),
                    fee: format_xmr(t.fee),
                    confirmations: t.confirmations,
                },
            ));
        }
        for t in transfers.out {
            tagged.push((
                t.timestamp,
                TxDto {
                    direction: "OUT".into(),
                    amount: format!("-{}", format_xmr(t.amount)),
                    status: "confirmed".into(),
                    age: format_age(t.timestamp),
                    txid: shorten_txid(&t.txid),
                    fee: format_xmr(t.fee),
                    confirmations: t.confirmations,
                },
            ));
        }
        for t in transfers.pending {
            tagged.push((
                t.timestamp,
                TxDto {
                    direction: "OUT".into(),
                    amount: format!("-{}", format_xmr(t.amount)),
                    status: "pending".into(),
                    age: format_age(t.timestamp),
                    txid: shorten_txid(&t.txid),
                    fee: format_xmr(t.fee),
                    confirmations: t.confirmations,
                },
            ));
        }
        for t in transfers.pool {
            tagged.push((
                t.timestamp,
                TxDto {
                    direction: "IN".into(),
                    amount: format!("+{}", format_xmr(t.amount)),
                    status: "pending".into(),
                    age: format_age(t.timestamp),
                    txid: shorten_txid(&t.txid),
                    fee: format_xmr(t.fee),
                    confirmations: t.confirmations,
                },
            ));
        }

        tagged.sort_by(|a, b| b.0.cmp(&a.0));
        let txs = tagged.into_iter().map(|(_, tx)| tx).collect();

        Ok(WalletSnapshot {
            balance_total: balance.balance,
            balance_unlocked: balance.unlocked_balance,
            height: height.height,
            network,
            addresses,
            txs,
        })
    }
}

pub fn format_xmr(piconero: u64) -> String {
    let whole = piconero / 1_000_000_000_000;
    let frac = piconero % 1_000_000_000_000;
    format!("{whole}.{frac:012}")
}

fn detect_network(address: &str) -> &'static str {
    match address.chars().next() {
        Some('4') | Some('8') => "mainnet",
        Some('5') | Some('7') => "stagenet",
        Some('9') | Some('B') => "testnet",
        _ => "unknown",
    }
}

fn shorten_txid(txid: &str) -> String {
    if txid.len() <= 14 {
        txid.to_string()
    } else {
        format!("{}...{}", &txid[..4], &txid[txid.len() - 6..])
    }
}

fn format_age(timestamp: u64) -> String {
    if timestamp == 0 {
        return "—".into();
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if now <= timestamp {
        return "just now".into();
    }
    let diff = now - timestamp;
    if diff < 60 {
        format!("{diff}s ago")
    } else if diff < 3600 {
        format!("{}m ago", diff / 60)
    } else if diff < 86_400 {
        format!("{}h ago", diff / 3600)
    } else {
        format!("{}d ago", diff / 86_400)
    }
}