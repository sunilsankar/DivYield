//! CSV import/export for holdings, transactions and dividends (mirrors csv_io.py).

use rusqlite::{params, Connection};
use rusqlite::types::Value as SqlValue;

use crate::csv::{self, Table};

pub const HOLDINGS_HEADERS: [&str; 11] = [
    "ticker",
    "name",
    "quantity",
    "average_price",
    "current_price",
    "market_value",
    "currency",
    "sector",
    "annual_dividend",
    "dividend_yield",
    "payout_frequency",
];

pub const TRANSACTIONS_HEADERS: [&str; 8] = [
    "date", "type", "ticker", "price", "quantity", "amount", "currency", "notes",
];

pub const DIVIDENDS_HEADERS: [&str; 9] = [
    "ticker",
    "declaration_date",
    "ex_dividend_date",
    "record_date",
    "payment_date",
    "amount",
    "currency",
    "status",
    "source",
];

pub const YAHOO_PORTFOLIO_HEADERS: [&str; 16] = [
    "Symbol",
    "Current Price",
    "Date",
    "Time",
    "Change",
    "Open",
    "High",
    "Low",
    "Volume",
    "Trade Date",
    "Purchase Price",
    "Quantity",
    "Commission",
    "High Limit",
    "Low Limit",
    "Comment",
];

/// Renders a stored value the way the Python exporter writes it.
fn text(value: &SqlValue) -> String {
    match value {
        SqlValue::Null => String::new(),
        SqlValue::Integer(number) => number.to_string(),
        SqlValue::Real(number) => csv::coerce_number(*number),
        SqlValue::Text(text) => text.clone(),
        SqlValue::Blob(bytes) => String::from_utf8_lossy(bytes).to_string(),
    }
}

fn rows_of(conn: &Connection, sql: &str) -> Result<Vec<Vec<SqlValue>>, rusqlite::Error> {
    let mut stmt = conn.prepare(sql)?;
    let columns = stmt.column_count();
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut values = Vec::with_capacity(columns);
        for index in 0..columns {
            values.push(row.get::<_, SqlValue>(index)?);
        }
        out.push(values);
    }
    Ok(out)
}

fn table(headers: &[&str], rows: Vec<Vec<SqlValue>>) -> String {
    let mut out = String::new();
    csv::write_row(
        &mut out,
        &headers.iter().map(|header| header.to_string()).collect::<Vec<_>>(),
    );
    for row in rows {
        let fields: Vec<String> = row.iter().map(text).collect();
        csv::write_row(&mut out, &fields);
    }
    out
}

pub fn holdings_csv(conn: &Connection) -> Result<String, rusqlite::Error> {
    let rows = rows_of(
        conn,
        "SELECT ticker, name, quantity, average_price, current_price, market_value, currency, \
         sector, annual_dividend, dividend_yield, payout_frequency FROM holdings ORDER BY ticker ASC",
    )?;
    Ok(table(&HOLDINGS_HEADERS, rows))
}

pub fn transactions_csv(conn: &Connection) -> Result<String, rusqlite::Error> {
    let rows = rows_of(
        conn,
        "SELECT date, type, ticker, price, quantity, amount, currency, notes FROM transactions \
         ORDER BY date DESC",
    )?;
    Ok(table(&TRANSACTIONS_HEADERS, rows))
}

pub fn dividends_csv(conn: &Connection) -> Result<String, rusqlite::Error> {
    let rows = rows_of(
        conn,
        "SELECT ticker, declaration_date, ex_dividend_date, record_date, payment_date, amount, \
         currency, status, source FROM dividend_events ORDER BY payment_date DESC",
    )?;
    Ok(table(&DIVIDENDS_HEADERS, rows))
}

pub fn yahoo_portfolio_csv(conn: &Connection, today: &str) -> Result<String, rusqlite::Error> {
    let rows = rows_of(
        conn,
        "SELECT ticker, current_price, average_price, quantity FROM holdings ORDER BY ticker ASC",
    )?;
    let mut out = String::new();
    csv::write_row(
        &mut out,
        &YAHOO_PORTFOLIO_HEADERS
            .iter()
            .map(|header| header.to_string())
            .collect::<Vec<_>>(),
    );
    for row in rows {
        let current_price = match row[1] {
            SqlValue::Real(number) => crate::round::round(number, 2),
            SqlValue::Integer(number) => crate::round::round(number as f64, 2),
            _ => 0.0,
        };
        let average_price = match row[2] {
            SqlValue::Real(number) => crate::round::round(number, 2),
            SqlValue::Integer(number) => crate::round::round(number as f64, 2),
            _ => 0.0,
        };
        let quantity = match row[3] {
            SqlValue::Real(number) => number,
            SqlValue::Integer(number) => number as f64,
            _ => 0.0,
        };
        let today_num = today.replace('-', "");
        csv::write_row(
            &mut out,
            &[
                text(&row[0]),
                csv::py_float(current_price),
                today.to_string(),
                "16:00".to_string(),
                csv::py_float(0.0),
                csv::py_float(current_price),
                csv::py_float(current_price),
                csv::py_float(current_price),
                "0".to_string(),
                today_num,
                csv::py_float(average_price),
                csv::py_float(quantity),
                csv::py_float(0.0),
                String::new(),
                String::new(),
                "DivYield Export".to_string(),
            ],
        );
    }
    Ok(out)
}

fn parse_number(value: Option<&str>) -> Option<f64> {
    let raw = value.map(str::trim).filter(|raw| !raw.is_empty())?;
    raw.parse::<f64>().ok()
}

pub fn import_holdings(conn: &Connection, body: &str) -> Result<usize, String> {
    let table = Table::parse(body);
    let missing = table.missing_headers(&HOLDINGS_HEADERS);
    if !missing.is_empty() {
        return Err(format!("Missing required headers: {}", python_list(&missing)));
    }

    let mut count = 0;
    for (index, row) in table.rows().enumerate() {
        let ticker = table
            .get(row, "ticker")
            .map(|value| value.trim().to_uppercase())
            .unwrap_or_default();
        if ticker.is_empty() {
            continue;
        }
        let Some(quantity) = parse_number(table.get(row, "quantity")) else {
            continue;
        };
        let Some(average_price) = parse_number(table.get(row, "average_price")) else {
            continue;
        };
        let current_price = parse_number(table.get(row, "current_price")).unwrap_or(average_price);
        let market_value =
            parse_number(table.get(row, "market_value")).unwrap_or(quantity * average_price);
        let annual_dividend = parse_number(table.get(row, "annual_dividend")).unwrap_or(0.0);
        let dividend_yield = parse_number(table.get(row, "dividend_yield")).unwrap_or(0.0);
        let name = table.get(row, "name").filter(|v| !v.is_empty()).unwrap_or(&ticker);
        let currency = table
            .get(row, "currency")
            .filter(|v| !v.is_empty())
            .unwrap_or("EUR")
            .to_uppercase();

        conn.execute(
            "INSERT OR REPLACE INTO holdings (provider, external_id, ticker, name, quantity, \
             average_price, current_price, market_value, currency, sector, annual_dividend, \
             dividend_yield, payout_frequency) VALUES ('CSV_IMPORT', ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                format!("CSV_H_{index}_{ticker}"),
                ticker,
                name,
                quantity,
                average_price,
                current_price,
                market_value,
                currency,
                table.get(row, "sector"),
                annual_dividend,
                dividend_yield,
                table.get(row, "payout_frequency"),
            ],
        )
        .map_err(|err| err.to_string())?;
        count += 1;
    }
    Ok(count)
}

pub fn import_transactions(conn: &Connection, body: &str) -> Result<usize, String> {
    let table = Table::parse(body);
    let missing = table.missing_headers(&TRANSACTIONS_HEADERS);
    if !missing.is_empty() {
        return Err(format!("Missing required headers: {}", python_list(&missing)));
    }

    let mut count = 0;
    for (index, row) in table.rows().enumerate() {
        let tx_type = table
            .get(row, "type")
            .map(|value| value.to_uppercase())
            .unwrap_or_default();
        if !matches!(tx_type.as_str(), "BUY" | "SELL" | "DIVIDEND" | "CASH" | "INTEREST") {
            continue;
        }
        let Some(amount) = parse_number(table.get(row, "amount")) else {
            continue;
        };
        let price = parse_number(table.get(row, "price")).ok_or("could not convert string to float")?;
        let quantity =
            parse_number(table.get(row, "quantity")).ok_or("could not convert string to float")?;
        let date = table.get(row, "date").unwrap_or("");
        let ticker = table
            .get(row, "ticker")
            .map(|value| value.to_uppercase())
            .filter(|value| !value.is_empty());
        let currency = table
            .get(row, "currency")
            .filter(|v| !v.is_empty())
            .unwrap_or("EUR")
            .to_uppercase();

        conn.execute(
            "INSERT OR IGNORE INTO transactions (date, type, ticker, price, quantity, amount, \
             currency, source, external_id, notes) VALUES (?, ?, ?, ?, ?, ?, ?, 'CSV_IMPORT', ?, ?)",
            params![
                date,
                tx_type,
                ticker,
                price,
                quantity,
                amount,
                currency,
                format!("CSV_TX_{index}_{date}_{tx_type}"),
                table.get(row, "notes"),
            ],
        )
        .map_err(|err| err.to_string())?;
        count += 1;
    }
    Ok(count)
}

pub fn import_dividends(conn: &Connection, body: &str) -> Result<usize, String> {
    let table = Table::parse(body);
    let missing = table.missing_headers(&DIVIDENDS_HEADERS);
    if !missing.is_empty() {
        return Err(format!("Missing required headers: {}", python_list(&missing)));
    }

    let mut count = 0;
    for (index, row) in table.rows().enumerate() {
        let ticker = table
            .get(row, "ticker")
            .map(|value| value.trim().to_uppercase())
            .unwrap_or_default();
        if ticker.is_empty() {
            continue;
        }
        let Some(amount) = parse_number(table.get(row, "amount")) else {
            continue;
        };
        let payment_date = table.get(row, "payment_date");
        let currency = table
            .get(row, "currency")
            .filter(|v| !v.is_empty())
            .unwrap_or("EUR")
            .to_uppercase();
        let status = table
            .get(row, "status")
            .filter(|v| !v.is_empty())
            .unwrap_or("EXPECTED")
            .to_uppercase();
        let source = table
            .get(row, "source")
            .filter(|v| !v.is_empty())
            .unwrap_or("CSV_IMPORT")
            .to_uppercase();

        conn.execute(
            "INSERT OR IGNORE INTO dividend_events (ticker, declaration_date, ex_dividend_date, \
             record_date, payment_date, amount, currency, status, source, external_id) \
             VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            params![
                ticker,
                table.get(row, "declaration_date"),
                table.get(row, "ex_dividend_date"),
                table.get(row, "record_date"),
                payment_date,
                amount,
                currency,
                status,
                source,
                format!("CSV_DIV_{index}_{ticker}_{}", payment_date.unwrap_or("")),
            ],
        )
        .map_err(|err| err.to_string())?;
        count += 1;
    }
    Ok(count)
}

/// Formats a list the way Python renders it, e.g. `['a', 'b']`.
fn python_list(items: &[String]) -> String {
    let inner: Vec<String> = items.iter().map(|item| format!("'{item}'")).collect();
    format!("[{}]", inner.join(", "))
}
