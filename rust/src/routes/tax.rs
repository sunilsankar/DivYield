use axum::extract::{RawQuery, State};
use axum::http::header;
use axum::response::Response;
use axum::Json;
use rusqlite::params;
use serde_json::{json, Value};

use crate::csv;
use crate::error::ApiError;
use crate::round::{commas, r2};
use crate::routes::params::Params;
use crate::AppState;

struct Rule {
    year: i64,
    savings_rate: f64,
    investments_rate: f64,
    threshold_single: f64,
    threshold_partner: f64,
    tax_rate: f64,
    status: &'static str,
}

/// Netherlands Box 3 rules, versioned by tax year.
const RULES: [Rule; 3] = [
    Rule {
        year: 2024,
        savings_rate: 1.03,
        investments_rate: 6.04,
        threshold_single: 57000.0,
        threshold_partner: 114000.0,
        tax_rate: 36.0,
        status: "Final",
    },
    Rule {
        year: 2025,
        savings_rate: 1.44,
        investments_rate: 5.88,
        threshold_single: 57684.0,
        threshold_partner: 115368.0,
        tax_rate: 36.0,
        status: "Provisional",
    },
    Rule {
        year: 2026,
        savings_rate: 1.50,
        investments_rate: 5.95,
        threshold_single: 57684.0,
        threshold_partner: 115368.0,
        tax_rate: 36.0,
        status: "Estimate",
    },
];

fn rules_for_year(year: i64) -> &'static Rule {
    RULES.iter().find(|rule| rule.year == year).unwrap_or(&RULES[2])
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

/// The Box 3 calculation, with the same field order as the Python response model.
fn calculate_box3(investments: f64, cash: f64, tax_year: i64, has_fiscal_partner: bool) -> Value {
    let rule = rules_for_year(tax_year);
    let total_assets = investments + cash;
    let allowance = if has_fiscal_partner {
        rule.threshold_partner
    } else {
        rule.threshold_single
    };

    let assumptions = vec![
        format!(
            "Box 3 system applies based on tax year {tax_year} rates ({}).",
            rule.status
        ),
        format!(
            "Tax-free wealth allowance: \u{20ac}{} ({}).",
            commas(allowance, 2),
            if has_fiscal_partner {
                "fiscal partner"
            } else {
                "single filer"
            }
        ),
        format!(
            "Deemed return on investments (stocks/ETFs): {}%.",
            csv::py_float(rule.investments_rate)
        ),
        format!(
            "Deemed return on bank deposits/cash: {}%.",
            csv::py_float(rule.savings_rate)
        ),
        format!("Box 3 tax rate: {}%.", csv::py_float(rule.tax_rate)),
        "Reference date value is measured on 1 January of the tax year.".to_string(),
        "Estimates are calculated locally from synchronized source data. Never present as an official tax liability.".to_string(),
    ];

    if total_assets <= allowance {
        return json!({
            "jurisdiction": "Netherlands",
            "tax_year": tax_year,
            "status": "Estimate",
            "source_data_date": today(),
            "assumptions": assumptions,
            "total_assets": r2(total_assets),
            "total_investments": r2(investments),
            "total_cash": r2(cash),
            "tax_free_allowance": r2(allowance),
            "taxable_assets": 0.0,
            "deemed_return_investments": 0.0,
            "deemed_return_cash": 0.0,
            "total_deemed_return": 0.0,
            "effective_return_rate": 0.0,
            "taxable_benefit": 0.0,
            "tax_rate": rule.tax_rate,
            "estimated_tax_liability": 0.0,
            "withholding_tax_credit": 0.0,
            "estimated_net_liability": 0.0,
            "is_below_threshold": true,
            "total_dividends_received": 0.0,
        });
    }

    let deemed_inv = investments * (rule.investments_rate / 100.0);
    let deemed_cash = cash * (rule.savings_rate / 100.0);
    let total_deemed = deemed_inv + deemed_cash;
    let effective_rate = if total_assets > 0.0 {
        total_deemed / total_assets
    } else {
        0.0
    };
    let taxable_wealth = total_assets - allowance;
    let taxable_benefit = taxable_wealth * effective_rate;
    let estimated_tax = taxable_benefit * (rule.tax_rate / 100.0);

    json!({
        "jurisdiction": "Netherlands",
        "tax_year": tax_year,
        "status": "Estimate",
        "source_data_date": today(),
        "assumptions": assumptions,
        "total_assets": r2(total_assets),
        "total_investments": r2(investments),
        "total_cash": r2(cash),
        "tax_free_allowance": r2(allowance),
        "taxable_assets": r2(taxable_wealth),
        "deemed_return_investments": r2(deemed_inv),
        "deemed_return_cash": r2(deemed_cash),
        "total_deemed_return": r2(total_deemed),
        "effective_return_rate": r2(effective_rate * 100.0),
        "taxable_benefit": r2(taxable_benefit),
        "tax_rate": rule.tax_rate,
        "estimated_tax_liability": r2(estimated_tax),
        "withholding_tax_credit": 0.0,
        "estimated_net_liability": r2(estimated_tax),
        "is_below_threshold": false,
        "total_dividends_received": 0.0,
    })
}

/// The Box 3 calculation based on the synchronized portfolio.
fn calculate_from_portfolio(
    conn: &rusqlite::Connection,
    tax_year: i64,
    has_fiscal_partner: bool,
) -> Value {
    let investments: f64 = conn
        .query_row("SELECT SUM(market_value) FROM holdings;", [], |row| {
            row.get::<_, Option<f64>>(0)
        })
        .ok()
        .flatten()
        .unwrap_or(0.0);

    let mut received = 0.0;
    if let Ok(mut stmt) = conn.prepare(
        "SELECT SUM(amount) FROM dividend_events
         WHERE status = 'RECEIVED' AND strftime('%Y', payment_date) = ?
         GROUP BY currency;",
    ) {
        if let Ok(mut rows) = stmt.query(params![tax_year.to_string()]) {
            while let Ok(Some(row)) = rows.next() {
                received += row.get::<_, Option<f64>>(0).unwrap_or(Some(0.0)).unwrap_or(0.0);
            }
        }
    }

    let cash = crate::db::setting_f64(conn, "account_free_cash", 0.0);

    let mut result = calculate_box3(investments, cash, tax_year, has_fiscal_partner);
    let credit = r2(received * 0.15);
    let liability = result["estimated_tax_liability"].as_f64().unwrap_or(0.0);
    result["withholding_tax_credit"] = json!(credit);
    result["estimated_net_liability"] = json!(r2((liability - credit).max(0.0)));
    result["total_dividends_received"] = json!(r2(received));
    result
}

fn tax_year_param(params: &Params) -> Result<i64, ApiError> {
    Ok(params.int_range("year", 2024, 2030)?.unwrap_or(2025))
}

/// `GET /tax/rules`
pub async fn rules() -> Result<Json<Value>, ApiError> {
    let rules: Vec<Value> = RULES
        .iter()
        .map(|rule| {
            json!({
                "year": rule.year,
                "savings_rate": rule.savings_rate,
                "investments_rate": rule.investments_rate,
                "tax_free_threshold_single": rule.threshold_single,
                "tax_free_threshold_partner": rule.threshold_partner,
                "tax_rate": rule.tax_rate,
                "status": rule.status,
            })
        })
        .collect();

    Ok(Json(json!({
        "jurisdiction": "Netherlands",
        "supported_years": RULES.iter().map(|rule| rule.year).collect::<Vec<i64>>(),
        "rules": rules,
    })))
}

/// `GET /tax/netherlands`
pub async fn netherlands(
    State(state): State<AppState>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, ApiError> {
    let params = Params::new(raw.as_deref());
    let year = tax_year_param(&params)?;
    let has_fiscal_partner = params.bool("has_fiscal_partner", false)?;
    let investments_override = params.float_min("investments_override", 0.0)?;
    let cash_override = params.float_min("cash_override", 0.0)?;

    let result = if investments_override.is_some() || cash_override.is_some() {
        calculate_box3(
            investments_override.unwrap_or(0.0),
            cash_override.unwrap_or(0.0),
            year,
            has_fiscal_partner,
        )
    } else {
        let conn = state.db.get()?;
        calculate_from_portfolio(&conn, year, has_fiscal_partner)
    };

    Ok(Json(result))
}

/// `GET /tax/summary`
pub async fn summary(
    State(state): State<AppState>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, ApiError> {
    let params = Params::new(raw.as_deref());
    let year = tax_year_param(&params)?;
    let has_fiscal_partner = params.bool("has_fiscal_partner", false)?;

    let conn = state.db.get()?;
    let result = calculate_from_portfolio(&conn, year, has_fiscal_partner);

    Ok(Json(json!({
        "jurisdiction": result["jurisdiction"],
        "tax_year": result["tax_year"],
        "status": result["status"],
        "taxable_assets": result["taxable_assets"],
        "tax_free_allowance": result["tax_free_allowance"],
        "estimated_tax_liability": result["estimated_tax_liability"],
        "withholding_tax_credit": result["withholding_tax_credit"],
        "estimated_net_liability": result["estimated_net_liability"],
        "is_below_threshold": result["is_below_threshold"],
        "currency": "EUR",
    })))
}

/// `GET /tax/report`
pub async fn report(
    State(state): State<AppState>,
    RawQuery(raw): RawQuery,
) -> Result<Json<Value>, ApiError> {
    let params = Params::new(raw.as_deref());
    let year = tax_year_param(&params)?;
    let has_fiscal_partner = params.bool("has_fiscal_partner", false)?;

    let conn = state.db.get()?;
    Ok(Json(calculate_from_portfolio(&conn, year, has_fiscal_partner)))
}

/// `GET /tax/netherlands/export`
pub async fn export(
    State(state): State<AppState>,
    RawQuery(raw): RawQuery,
) -> Result<Response, ApiError> {
    let params = Params::new(raw.as_deref());
    let year = tax_year_param(&params)?;
    let has_fiscal_partner = params.bool("has_fiscal_partner", false)?;

    let conn = state.db.get()?;
    let data = calculate_from_portfolio(&conn, year, has_fiscal_partner);

    let mut body = String::new();
    let mut row = |fields: &[&str]| {
        csv::write_row(&mut body, &fields.iter().map(|f| f.to_string()).collect::<Vec<String>>());
    };
    row(&["# DivYield Netherlands Tax Report (Box 3)"]);
    row(&["# DISCLAIMER: Never present an application estimate as an official tax liability."]);
    row(&["# Calculated locally from synchronized source data."]);
    row(&[]);
    row(&["Field", "Value"]);
    row(&["Jurisdiction", data["jurisdiction"].as_str().unwrap_or("")]);
    row(&["Tax Year", data["tax_year"].to_string().as_str()]);
    row(&["Calculation Status", data["status"].as_str().unwrap_or("")]);
    row(&["Source Data Date", data["source_data_date"].as_str().unwrap_or("")]);
    row(&[
        "Fiscal Partner Included",
        if has_fiscal_partner { "Yes" } else { "No" },
    ]);
    let number = |key: &str| format!("{:.2}", data[key].as_f64().unwrap_or(0.0));
    row(&["Total Investments Value (EUR)", number("total_investments").as_str()]);
    row(&["Total Cash & Deposits (EUR)", number("total_cash").as_str()]);
    row(&["Total Assets (EUR)", number("total_assets").as_str()]);
    row(&["Tax-Free Allowance (EUR)", number("tax_free_allowance").as_str()]);
    row(&["Taxable Assets Base (EUR)", number("taxable_assets").as_str()]);
    row(&[
        "Effective Return Rate (%)",
        format!("{:.2}%", data["effective_return_rate"].as_f64().unwrap_or(0.0)).as_str(),
    ]);
    row(&["Taxable Benefit (EUR)", number("taxable_benefit").as_str()]);
    row(&[
        "Box 3 Tax Rate (%)",
        format!("{:.1}%", data["tax_rate"].as_f64().unwrap_or(0.0)).as_str(),
    ]);
    row(&[
        "Estimated Gross Box 3 Tax (EUR)",
        number("estimated_tax_liability").as_str(),
    ]);
    row(&[
        "Dividend Withholding Tax Credit (EUR)",
        number("withholding_tax_credit").as_str(),
    ]);
    row(&[
        "Estimated Net Box 3 Payable (EUR)",
        number("estimated_net_liability").as_str(),
    ]);
    row(&[]);
    row(&["Assumptions:"]);
    if let Some(assumptions) = data["assumptions"].as_array() {
        for assumption in assumptions {
            row(&[&format!("- {}", assumption.as_str().unwrap_or(""))]);
        }
    }

    let filename = format!(
        "divyield_tax_nl_{year}_{}.csv",
        if has_fiscal_partner {
            "partner"
        } else {
            "single"
        }
    );

    Ok(Response::builder()
        .header(header::CONTENT_TYPE, "text/csv")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .body(axum::body::Body::from(body))
        .expect("valid response"))
}
