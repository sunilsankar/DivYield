//! Trading 212 synchronization service.
//!
//! Strict read-only synchronization of holdings, transactions and dividends into
//! SQLite. Idempotent through `external_id` upserts.

use std::collections::HashMap;

use chrono::{SecondsFormat, Utc};
use rusqlite::params;
use serde_json::Value;

use crate::csv::py_float;
use crate::db::{set_setting, DbPool};
use crate::providers::trading212::Trading212Client;
use crate::secrets::get_trading212_credentials;

pub struct SyncOutcome {
    pub success: bool,
    pub status: String,
    pub message: String,
    pub error: Option<String>,
    pub holdings_count: usize,
    pub orders_count: usize,
    pub transactions_count: usize,
    pub dividends_count: usize,
    pub account_currency: String,
    pub free_cash: f64,
    pub total_cash: f64,
    pub last_synced: String,
}

impl SyncOutcome {
    fn failure(status: &str, error: &str) -> Self {
        Self {
            success: false,
            status: status.to_string(),
            message: error.to_string(),
            error: Some(error.to_string()),
            holdings_count: 0,
            orders_count: 0,
            transactions_count: 0,
            dividends_count: 0,
            account_currency: "EUR".to_string(),
            free_cash: 0.0,
            total_cash: 0.0,
            last_synced: String::new(),
        }
    }
}

fn num(value: &Value, key: &str) -> f64 {
    value.get(key).and_then(|v| v.as_f64()).unwrap_or(0.0)
}

fn text(value: &Value, key: &str) -> String {
    value
        .get(key)
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string()
}

/// Derive live FX rates to account_currency from positions' local vs EUR PnL.
pub fn derive_fx_rates(
    portfolio_items: &[Value],
    metadata_map: &HashMap<String, Value>,
    account_currency: &str,
) -> HashMap<String, f64> {
    let mut local_totals: HashMap<String, f64> = HashMap::new();
    let mut eur_totals: HashMap<String, f64> = HashMap::new();

    for pos in portfolio_items {
        let ext_id = text(pos, "ticker");
        let curr = metadata_map
            .get(&ext_id)
            .and_then(|m| m.get("currencyCode"))
            .and_then(|v| v.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or(account_currency)
            .to_string();
        if curr == account_currency {
            continue;
        }
        let qty = num(pos, "quantity");
        let avg = num(pos, "averagePrice");
        let cur = num(pos, "currentPrice");
        let ppl = num(pos, "ppl");
        let fx_ppl = num(pos, "fxPpl");

        let local_pnl = (cur - avg) * qty;
        let eur_pnl = ppl - fx_ppl;

        *local_totals.entry(curr.clone()).or_insert(0.0) += local_pnl;
        *eur_totals.entry(curr).or_insert(0.0) += eur_pnl;
    }

    let mut rates: HashMap<String, f64> = HashMap::new();
    rates.insert(account_currency.to_string(), 1.0);
    for (curr, local) in &local_totals {
        if local.abs() > 0.01 {
            let eur = eur_totals.get(curr).copied().unwrap_or(0.0);
            rates.insert(curr.clone(), eur / local);
        }
    }

    if rates.contains_key("GBP") && !rates.contains_key("GBX") {
        let gbp = rates["GBP"];
        rates.insert("GBX".to_string(), gbp / 100.0);
    } else if rates.contains_key("GBX") && !rates.contains_key("GBP") {
        let gbx = rates["GBX"];
        rates.insert("GBP".to_string(), gbx * 100.0);
    }

    for (currency, default_rate) in [("USD", 0.90), ("GBP", 1.17), ("GBX", 0.0117), ("EUR", 1.0)] {
        rates.entry(currency.to_string()).or_insert(default_rate);
    }
    rates
}

/// Return (currency, source) for the Trading 212 account.
async fn resolve_account_currency(
    pool: &DbPool,
    client: &mut Trading212Client,
    cash_data: &Value,
) -> (String, String) {
    let mut reported: Option<String> = None;
    if let Ok(summary) = client.get_account_summary().await {
        if let Some(currency) = summary.get("currency").and_then(|v| v.as_str()) {
            reported = Some(currency.to_string());
        }
    }
    if reported.is_none() {
        if let Some(currency) = cash_data.get("currency").and_then(|v| v.as_str()) {
            reported = Some(currency.to_string());
        }
    }
    if let Some(reported) = reported {
        if !reported.trim().is_empty() {
            return (reported.trim().to_uppercase(), "trading212".to_string());
        }
    }
    let preference = match pool.get() {
        Ok(conn) => crate::db::setting(&conn, "base_currency", ""),
        Err(_) => String::new(),
    };
    if !preference.trim().is_empty() {
        return (preference.trim().to_uppercase(), "preference".to_string());
    }
    ("EUR".to_string(), "default".to_string())
}

/// Execute full read-only synchronization of Trading 212 data.
pub async fn sync_trading212(
    pool: &DbPool,
    progress: &mut (dyn FnMut(usize, usize, &str) + Send),
) -> SyncOutcome {
    let creds = match get_trading212_credentials() {
        Some(c) => c,
        None => {
            return SyncOutcome::failure(
                "not_configured",
                "Trading 212 API credentials are not configured. Configure them in Settings -> Connections.",
            )
        }
    };

    let mut client = Trading212Client::new(
        &creds.api_key,
        Some(creds.api_secret.as_str()),
        &creds.environment,
    );
    let now_iso = Utc::now().to_rfc3339_opts(SecondsFormat::Micros, false);

    // 1. Cash balances and account currency
    progress(1, 8, "Checking Trading 212 account info & cash...");
    let cash_data = match client.get_account_cash().await {
        Ok(v) => v,
        Err(e) => {
            return SyncOutcome::failure("error", &format!("Trading 212 synchronization failed: {e}"));
        }
    };
    let (account_currency, currency_source) =
        resolve_account_currency(pool, &mut client, &cash_data).await;
    let free_cash = num(&cash_data, "free");
    let total_cash = num(&cash_data, "total");
    let ppl = num(&cash_data, "ppl");

    {
        let conn = match pool.get() {
            Ok(c) => c,
            Err(e) => return SyncOutcome::failure("error", &format!("Trading 212 synchronization failed: {e}")),
        };
        let _ = set_setting(&conn, "account_currency", &account_currency);
        let _ = set_setting(&conn, "account_currency_source", &currency_source);
        let _ = set_setting(&conn, "account_free_cash", &py_float(free_cash));
        let _ = set_setting(&conn, "account_total_cash", &py_float(total_cash));
        let _ = set_setting(&conn, "account_ppl", &py_float(ppl));
    }

    // 2. Instrument metadata
    progress(2, 8, "Fetching Trading 212 instruments metadata...");
    let metadata_list = match client.get_instruments_metadata().await {
        Ok(v) => v,
        Err(e) => return SyncOutcome::failure("error", &format!("Trading 212 synchronization failed: {e}")),
    };
    let mut metadata_map: HashMap<String, Value> = HashMap::new();
    for item in metadata_list {
        let key = item.get("ticker").and_then(|v| v.as_str()).unwrap_or("");
        if !key.is_empty() {
            metadata_map.insert(key.to_string(), item);
        }
    }

    // 3. Portfolio holdings
    progress(3, 8, "Synchronizing open portfolio holdings...");
    let portfolio_items = match client.get_portfolio().await {
        Ok(v) => v,
        Err(e) => return SyncOutcome::failure("error", &format!("Trading 212 synchronization failed: {e}")),
    };
    let fx_rates = derive_fx_rates(&portfolio_items, &metadata_map, &account_currency);
    let mut synced_holdings = 0usize;
    let mut active_external_ids: Vec<String> = Vec::new();

    if let Ok(conn) = pool.get() {
        let mut stmt = conn.prepare_cached(
                "INSERT INTO holdings (
                    provider, external_id, ticker, name, isin, currency,
                    quantity, average_price, current_price, market_value, fx_rate, updated_at
                ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                ON CONFLICT(provider, external_id) DO UPDATE SET
                    ticker = excluded.ticker, name = excluded.name, isin = excluded.isin,
                    currency = excluded.currency, quantity = excluded.quantity,
                    average_price = excluded.average_price, current_price = excluded.current_price,
                    market_value = excluded.market_value, fx_rate = excluded.fx_rate,
                    updated_at = excluded.updated_at;",
            ).ok();
        for pos in &portfolio_items {
            let ext_id = text(pos, "ticker");
            if ext_id.is_empty() {
                continue;
            }
            active_external_ids.push(ext_id.clone());
            let meta = metadata_map.get(&ext_id);
            let raw_ticker = ext_id.split('_').next().unwrap_or(&ext_id).to_string();
            let name = meta
                .and_then(|m| m.get("name").or_else(|| m.get("shortName")))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&raw_ticker)
                .to_string();
            let isin = meta
                .and_then(|m| m.get("isin"))
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string();
            let local_currency = meta
                .and_then(|m| m.get("currencyCode"))
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .unwrap_or(&account_currency)
                .to_string();
            let fx_rate = fx_rates.get(&local_currency).copied().unwrap_or(1.0);

            let quantity = num(pos, "quantity");
            let avg_price_local = num(pos, "averagePrice");
            let current_price_local = num(pos, "currentPrice");
            let ppl_eur = num(pos, "ppl");

            let market_value = if current_price_local > 0.0 {
                quantity * current_price_local * fx_rate
            } else {
                quantity * avg_price_local * fx_rate + ppl_eur
            };
            let invested_eur = market_value - ppl_eur;
            let average_price = if quantity > 0.0 {
                invested_eur / quantity
            } else {
                avg_price_local * fx_rate
            };
            let current_price = current_price_local * fx_rate;

            if let Some(stmt) = stmt.as_mut() {
                let _ = stmt.execute(params![
                    "trading212",
                    ext_id,
                    raw_ticker,
                    name,
                    isin,
                    account_currency,
                    quantity,
                    average_price,
                    current_price,
                    market_value,
                    fx_rate,
                    now_iso
                ]);
            }
            synced_holdings += 1;
        }
        // Remove positions that are no longer in the portfolio.
        if !active_external_ids.is_empty() {
            let placeholders = vec!["?"; active_external_ids.len()].join(",");
            let sql = format!(
                "DELETE FROM holdings WHERE provider = 'trading212' AND external_id NOT IN ({placeholders});"
            );
            let mut del = conn.prepare(&sql).ok();
            if let Some(d) = del.as_mut() {
                let refs: Vec<&dyn rusqlite::ToSql> = active_external_ids
                    .iter()
                    .map(|s| s as &dyn rusqlite::ToSql)
                    .collect();
                let _ = d.execute(rusqlite::params_from_iter(refs));
            }
        } else {
            let _ = conn.execute(
                "DELETE FROM holdings WHERE provider = 'trading212';",
                [],
            );
        }
    }

    // 4. Order history
    let mut synced_orders = 0usize;
    progress(4, 8, "Synchronizing order history...");
    if let Ok(orders) = client.get_all_orders().await {
        if let Ok(conn) = pool.get() {
                let mut stmt = conn.prepare_cached(
                    "INSERT INTO transactions (
                        date, ticker, type, quantity, price, amount, fees,
                        currency, external_id, source, notes, synced_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(external_id) DO UPDATE SET
                        date = excluded.date, ticker = excluded.ticker, type = excluded.type,
                        quantity = excluded.quantity, price = excluded.price,
                        amount = excluded.amount, currency = excluded.currency,
                        notes = excluded.notes, synced_at = excluded.synced_at;",
                ).ok();
            let mut orders_keyed_by_fill: Vec<String> = Vec::new();
            for ord in &orders {
                let nested_fill = ord.get("fill").filter(|v| v.is_object());
                let inner_order = ord.get("order").filter(|v| v.is_object()).unwrap_or(ord);
                let inner_fill = nested_fill.unwrap_or(ord);

                let order_id = inner_order
                    .get("id")
                    .and_then(|v| v.as_i64())
                    .or_else(|| ord.get("id").and_then(|v| v.as_i64()));
                let order_id = match order_id {
                    Some(id) => id,
                    None => continue,
                };
                let fill_id = nested_fill.and_then(|f| f.get("id")).and_then(|v| v.as_i64());
                let ext_order_id = match fill_id {
                    Some(fid) => {
                        orders_keyed_by_fill.push(order_id.to_string());
                        format!("t212-fill-{fid}")
                    }
                    None => format!("t212-ord-{order_id}"),
                };
                let ticker_raw = inner_order
                    .get("ticker")
                    .and_then(|v| v.as_str())
                    .or_else(|| ord.get("ticker").and_then(|v| v.as_str()))
                    .unwrap_or("");
                let base_ticker = ticker_raw.split('_').next().unwrap_or(ticker_raw).to_string();

                let date_val = inner_fill
                    .get("filledAt")
                    .and_then(|v| v.as_str())
                    .or_else(|| inner_order.get("createdAt").and_then(|v| v.as_str()))
                    .or_else(|| ord.get("dateExecuted").and_then(|v| v.as_str()))
                    .or_else(|| ord.get("dateCreated").and_then(|v| v.as_str()))
                    .unwrap_or(&now_iso)
                    .to_string();

                let fill_qty = inner_fill
                    .get("quantity")
                    .and_then(|v| v.as_f64())
                    .or_else(|| ord.get("fillQty").and_then(|v| v.as_f64()))
                    .unwrap_or(0.0);
                let fill_price = inner_fill
                    .get("price")
                    .and_then(|v| v.as_f64())
                    .or_else(|| ord.get("fillPrice").and_then(|v| v.as_f64()))
                    .unwrap_or(0.0);

                let net_val = inner_fill
                    .get("walletImpact")
                    .filter(|v| v.is_object())
                    .and_then(|w| w.get("netValue"))
                    .and_then(|v| v.as_f64());
                let fill_cost = match net_val {
                    Some(v) => v,
                    None => ord
                        .get("fillCost")
                        .and_then(|v| v.as_f64())
                        .unwrap_or(fill_qty.abs() * fill_price),
                };

                let side = inner_order
                    .get("side")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_uppercase();
                let order_type = if side == "SELL" || fill_qty < 0.0 {
                    "SELL"
                } else {
                    "BUY"
                };
                let status = inner_order
                    .get("status")
                    .and_then(|v| v.as_str())
                    .or_else(|| ord.get("status").and_then(|v| v.as_str()))
                    .unwrap_or("FILLED")
                    .to_string();

                if let Some(stmt) = stmt.as_mut() {
                    let _ = stmt.execute(params![
                        date_val,
                        base_ticker,
                        order_type,
                        fill_qty.abs(),
                        fill_price,
                        fill_cost,
                        num(ord, "taxes"),
                        account_currency,
                        ext_order_id,
                        "TRADING212",
                        format!("Order status: {status}"),
                        now_iso
                    ]);
                }
                synced_orders += 1;
            }
            // Legacy rows keyed by order id would double count the same fills.
            for oid in &orders_keyed_by_fill {
                let _ = conn.execute(
                    "DELETE FROM transactions WHERE external_id = ?;",
                    params![format!("t212-ord-{oid}")],
                );
            }
        }
    }

    // 5. Cash transactions
    let mut synced_transactions = 0usize;
    progress(5, 8, "Synchronizing cash transactions...");
    if let Ok(transactions) = client.get_all_transactions().await {
        if let Ok(conn) = pool.get() {
                let mut stmt = conn.prepare_cached(
                    "INSERT INTO transactions (
                        date, ticker, type, quantity, price, amount, fees,
                        currency, external_id, source, notes, synced_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(external_id) DO UPDATE SET
                        date = excluded.date, type = excluded.type, amount = excluded.amount,
                        currency = excluded.currency, synced_at = excluded.synced_at;",
                ).ok();
            for tx_item in &transactions {
                let reference = tx_item
                    .get("reference")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .or_else(|| {
                        tx_item.get("id").map(|v| match v {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                    })
                    .unwrap_or_default();
                if reference.is_empty() {
                    continue;
                }
                let ext_tx_id = format!("t212-tx-{reference}");
                let tx_type = tx_item
                    .get("type")
                    .and_then(|v| v.as_str())
                    .unwrap_or("CASH")
                    .to_uppercase();
                let date_val = tx_item
                    .get("dateTime")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&now_iso)
                    .to_string();
                let amount = num(tx_item, "amount");
                let currency = tx_item
                    .get("currency")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&account_currency)
                    .to_string();
                let row_type = if tx_type.contains("INTEREST") {
                    "INTEREST"
                } else {
                    "CASH"
                };
                if let Some(stmt) = stmt.as_mut() {
                    let _ = stmt.execute(params![
                        date_val,
                        "CASH",
                        row_type,
                        0.0,
                        0.0,
                        amount,
                        0.0,
                        currency,
                        ext_tx_id,
                        "TRADING212",
                        format!("Trading 212 {tx_type}"),
                        now_iso
                    ]);
                }
                synced_transactions += 1;
            }
        }
    }

    // 6. Received dividends
    let mut synced_dividends = 0usize;
    progress(6, 8, "Synchronizing received dividends...");
    if let Ok(dividends) = client.get_all_dividends().await {
        if let Ok(conn) = pool.get() {
                let mut stmt = conn.prepare_cached(
                    "INSERT INTO dividend_events (
                        ticker, payment_date, amount, currency, source, status,
                        external_id, updated_at
                    ) VALUES (?, ?, ?, ?, ?, ?, ?, ?)
                    ON CONFLICT(source, external_id) DO UPDATE SET
                        ticker = excluded.ticker, payment_date = excluded.payment_date,
                        amount = excluded.amount, currency = excluded.currency,
                        status = 'RECEIVED', updated_at = excluded.updated_at;",
                ).ok();
            for div in &dividends {
                let reference = div
                    .get("reference")
                    .and_then(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .map(|s| s.to_string())
                    .or_else(|| {
                        div.get("id").map(|v| match v {
                            Value::String(s) => s.clone(),
                            other => other.to_string(),
                        })
                    })
                    .unwrap_or_default();
                if reference.is_empty() {
                    continue;
                }
                let ext_div_id = format!("t212-div-{reference}");
                let ticker_raw = div.get("ticker").and_then(|v| v.as_str()).unwrap_or("");
                let base_ticker = ticker_raw.split('_').next().unwrap_or(ticker_raw).to_string();
                let raw_pay = div
                    .get("paidOn")
                    .and_then(|v| v.as_str())
                    .unwrap_or(&now_iso)
                    .to_string();
                let pay_date: String = raw_pay.chars().take(10).collect();
                let (amount, currency) = if div.get("amount").map(|v| !v.is_null()).unwrap_or(false) {
                    (
                        num(div, "amount"),
                        div.get("currency")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&account_currency)
                            .to_string(),
                    )
                } else if div
                    .get("amountInEuro")
                    .map(|v| !v.is_null())
                    .unwrap_or(false)
                {
                    (num(div, "amountInEuro"), "EUR".to_string())
                } else {
                    (
                        num(div, "grossAmount"),
                        div.get("currency")
                            .and_then(|v| v.as_str())
                            .filter(|s| !s.is_empty())
                            .unwrap_or(&account_currency)
                            .to_string(),
                    )
                };
                if let Some(stmt) = stmt.as_mut() {
                    let _ = stmt.execute(params![
                        base_ticker,
                        pay_date,
                        amount,
                        currency,
                        "TRADING212",
                        "RECEIVED",
                        ext_div_id,
                        now_iso
                    ]);
                }
                synced_dividends += 1;
            }
        }
    }

    // 7. Sync metadata
    {
        let conn = match pool.get() {
            Ok(c) => c,
            Err(e) => return SyncOutcome::failure("error", &format!("Trading 212 synchronization failed: {e}")),
        };
        let _ = set_setting(&conn, "trading212_last_synced", &now_iso);
        let _ = set_setting(&conn, "trading212_sync_status", "connected");
        let _ = set_setting(&conn, "trading212_sync_error", "");
        let _ = conn.execute(
            "INSERT INTO sync_log (provider, entity_type, external_id, synced_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT(provider, entity_type, external_id) DO UPDATE SET synced_at = excluded.synced_at;",
            params!["trading212", "full_sync", format!("sync-{now_iso}"), now_iso],
        );
    }

    SyncOutcome {
        success: true,
        status: "completed".to_string(),
        message: "Trading 212 read-only sync completed successfully.".to_string(),
        error: None,
        holdings_count: synced_holdings,
        orders_count: synced_orders,
        transactions_count: synced_transactions,
        dividends_count: synced_dividends,
        account_currency,
        free_cash,
        total_cash,
        last_synced: now_iso,
    }
}
