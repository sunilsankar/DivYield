use axum::extract::State;
use axum::Json;
use chrono::{Datelike, Local, NaiveDate, Utc};
use rusqlite::Connection;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

use crate::db;
use crate::error::ApiError;
use crate::round::{r1, r2, r4, round_int};
use crate::services::yahoo_sync::DividendGrowthPeriod;
use crate::AppState;

#[derive(Serialize, Clone)]
pub struct ConcentrationItem {
    pub name: String,
    pub ticker: String,
    pub value: f64,
    pub percentage: f64,
    pub warning: bool,
}

#[derive(Serialize, Clone)]
pub struct ExposureHolding {
    pub ticker: String,
    pub name: String,
    pub value: f64,
    pub percentage: f64,
}

#[derive(Serialize, Clone)]
pub struct SectorConcentrationItem {
    pub sector: String,
    pub value: f64,
    pub percentage: f64,
    pub count: i64,
    pub warning: bool,
    pub holdings: Vec<ExposureHolding>,
}

#[derive(Serialize, Clone)]
pub struct FrequencyItem {
    pub frequency: String,
    pub count: i64,
    pub annual_amount: f64,
    pub percentage: f64,
}

#[derive(Serialize, Clone)]
pub struct IncomeByHoldingItem {
    pub ticker: String,
    pub name: String,
    pub annual_dividend: f64,
    pub yield_percent: f64,
    pub percentage_of_total_income: f64,
}

#[derive(Serialize, Clone)]
pub struct AnalyticsOverviewResponse {
    pub total_portfolio_value: f64,
    pub total_invested: f64,
    pub total_unrealized_pnl: f64,
    pub total_unrealized_pnl_percent: f64,
    pub total_annual_dividend: f64,
    pub portfolio_yield: f64,
    pub yield_on_cost: f64,
    pub top1_concentration: f64,
    pub top3_concentration: f64,
    pub top5_concentration: f64,
    pub single_stock_warnings: Vec<String>,
    pub sector_warnings: Vec<String>,
    pub holdings_concentration: Vec<ConcentrationItem>,
    pub sector_breakdown: Vec<SectorConcentrationItem>,
    pub frequency_breakdown: Vec<FrequencyItem>,
    pub income_by_holding: Vec<IncomeByHoldingItem>,
}

#[derive(Serialize)]
pub struct ProjectionYearItem {
    pub year: i64,
    pub portfolio_value: f64,
    pub annual_dividend: f64,
    pub monthly_dividend: f64,
    pub cumulative_dividends: f64,
    pub yield_on_cost: f64,
}

#[derive(Serialize)]
pub struct ProjectionsResponse {
    pub initial_value: f64,
    pub initial_annual_dividend: f64,
    pub dividend_growth_rate: f64,
    pub dividend_reinvestment: bool,
    pub annual_contribution: f64,
    pub years: i64,
    pub projections: Vec<ProjectionYearItem>,
}

#[derive(Serialize)]
pub struct HistoricalAnnualGrowthItem {
    pub year: i64,
    pub received_amount: f64,
    pub growth_rate_percent: Option<f64>,
}

#[derive(Serialize)]
pub struct GrowthBucketAsset {
    pub ticker: String,
    pub name: String,
    pub growth_percent: f64,
    pub annual_dividend: f64,
    pub market_value: f64,
}

#[derive(Serialize)]
pub struct GrowthBucketItem {
    pub bucket: String,
    pub count: usize,
    pub percentage: f64,
    pub color: String,
    pub assets: Vec<GrowthBucketAsset>,
}

#[derive(Serialize)]
pub struct PortfolioYearlyGrowthItem {
    pub years_ago: usize,
    pub year_label: String,
    pub period_start: String,
    pub period_end: String,
    pub growth_percent: Option<f64>,
    pub asset_count: usize,
}

#[derive(Serialize)]
pub struct DividendGrowthResponse {
    pub years: Vec<HistoricalAnnualGrowthItem>,
    pub cagr_percent: Option<f64>,
    pub dividend_growth_1y_percent: Option<f64>,
    pub dividend_growth_5y_percent: Option<f64>,
    pub growth_1y_assets_count: usize,
    pub growth_5y_assets_count: usize,
    pub yearly_per_share_growth: Vec<PortfolioYearlyGrowthItem>,
    pub assets_breakdown_5y: Vec<GrowthBucketItem>,
    pub assets_breakdown_1y: Vec<GrowthBucketItem>,
}

#[derive(Serialize)]
pub struct AnalyticsAllocationResponse {
    pub total_value: f64,
    pub currency: String,
    pub sectors: Vec<SectorConcentrationItem>,
    pub top_holdings: Vec<ConcentrationItem>,
    pub single_stock_warnings: Vec<String>,
    pub sector_warnings: Vec<String>,
}

#[derive(Serialize)]
pub struct AnalyticsDividendsResponse {
    pub annual_dividend_income: f64,
    pub current_portfolio_yield: f64,
    pub yield_on_cost: f64,
    pub currency: String,
    pub frequency_breakdown: Vec<FrequencyItem>,
    pub income_by_holding: Vec<IncomeByHoldingItem>,
}

#[derive(Serialize)]
pub struct AnalyticsValueResponse {
    pub total_portfolio_value: f64,
    pub holdings_value: f64,
    pub uninvested_cash: f64,
    pub total_invested: f64,
    pub unrealized_pnl: f64,
    pub pnl_percent: f64,
    pub holdings_count: i64,
    pub currency: String,
}

#[derive(Serialize)]
pub struct DiversificationMetric {
    pub name: String,
    pub score: i64,
    pub status: String,
    pub description: String,
}

#[derive(Serialize)]
pub struct GeographicExposureItem {
    pub region: String,
    pub value: f64,
    pub percentage: f64,
    pub holdings_count: i64,
    pub holdings: Vec<ExposureHolding>,
}

#[derive(Serialize)]
pub struct IncomeRiskItem {
    pub ticker: String,
    pub name: String,
    pub capital_percentage: f64,
    pub income_percentage: f64,
    pub risk_level: String,
}

#[derive(Serialize)]
pub struct DiversificationRecommendation {
    #[serde(rename = "type")]
    pub kind: String,
    pub title: String,
    pub message: String,
}

#[derive(Serialize)]
pub struct DiversificationResponse {
    pub overall_score: i64,
    pub rating: String,
    pub hhi_index: f64,
    pub effective_holdings: f64,
    pub total_holdings_count: i64,
    pub total_sectors_count: i64,
    pub top1_concentration: f64,
    pub top5_concentration: f64,
    pub top10_concentration: f64,
    pub metrics: Vec<DiversificationMetric>,
    pub sectors: Vec<SectorConcentrationItem>,
    pub geographic_exposure: Vec<GeographicExposureItem>,
    pub income_risks: Vec<IncomeRiskItem>,
    pub recommendations: Vec<DiversificationRecommendation>,
}

#[derive(Serialize)]
pub struct PlannerHoldingRecommendation {
    pub ticker: String,
    pub name: String,
    pub current_shares: f64,
    pub current_price: f64,
    pub annual_dividend: f64,
    pub dividend_yield: f64,
    pub payout_frequency: String,
    pub payout_amount_per_share: f64,
    pub shares_to_fill_gap: i64,
    pub capital_needed: f64,
}

#[derive(Serialize)]
pub struct PlannerMonth {
    pub month: String,
    pub month_name: String,
    pub total_amount: f64,
    pub received_amount: f64,
    pub expected_amount: f64,
    pub is_gap: bool,
    pub gap_amount: f64,
    pub recommendations: Vec<PlannerHoldingRecommendation>,
    pub missing_days_count: i64,
    pub missing_day_suggestions: Vec<crate::services::future_investments::MissingDaySuggestion>,
}

#[derive(Serialize)]
pub struct IncomePlannerResponse {
    pub monthly_average: f64,
    pub total_annual_income: f64,
    pub currency: String,
    pub gap_months_count: i64,
    pub months: Vec<PlannerMonth>,
}

/// Python's `str.capitalize()`: first character upper case, the rest lower case.
fn capitalize(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => {
            first.to_uppercase().collect::<String>() + &chars.as_str().to_lowercase()
        }
        None => String::new(),
    }
}

/// Python treats an empty string as falsy, so `value or fallback` falls back on "".
fn or_default(value: Option<String>, fallback: &str) -> String {
    match value {
        Some(text) if !text.is_empty() => text,
        _ => fallback.to_string(),
    }
}

struct HoldingCalc {
    ticker: String,
    name: String,
    market_value: f64,
    annual_dividend: f64,
    dividend_yield: f64,
    sector: String,
    frequency: String,
}

/// Mirrors the Python `get_analytics_overview()` helper, including rounding.
fn overview(conn: &Connection) -> Result<AnalyticsOverviewResponse, ApiError> {
    let mut stmt = conn.prepare(
        "SELECT ticker, name, quantity, average_price, current_price, market_value,
                sector, dividend_yield, annual_dividend, payout_frequency
         FROM holdings",
    )?;
    let mut rows = stmt.query([])?;

    let mut holdings: Vec<HoldingCalc> = Vec::new();
    let mut total_value = 0.0f64;
    let mut total_invested = 0.0f64;
    let mut total_annual_dividend = 0.0f64;

    while let Some(row) = rows.next()? {
        let ticker: String = row.get::<_, Option<String>>(0)?.unwrap_or_default();
        let name = or_default(row.get::<_, Option<String>>(1)?, &ticker);
        let qty = row.get::<_, Option<f64>>(2)?.unwrap_or(0.0);
        let avg_price = row.get::<_, Option<f64>>(3)?.unwrap_or(0.0);
        let mkt_val = row.get::<_, Option<f64>>(5)?.unwrap_or(0.0);
        let div_yield = row.get::<_, Option<f64>>(7)?.unwrap_or(0.0);
        let mut ann_div = row.get::<_, Option<f64>>(8)?.unwrap_or(0.0);
        if ann_div <= 0.0 && div_yield > 0.0 {
            ann_div = mkt_val * (div_yield / 100.0);
        }

        total_value += mkt_val;
        total_invested += qty * avg_price;
        total_annual_dividend += ann_div;

        holdings.push(HoldingCalc {
            ticker,
            name,
            market_value: mkt_val,
            annual_dividend: ann_div,
            dividend_yield: div_yield,
            sector: or_default(row.get::<_, Option<String>>(6)?, "Unclassified"),
            frequency: or_default(row.get::<_, Option<String>>(9)?, "Quarterly"),
        });
    }

    if holdings.is_empty() {
        return Ok(AnalyticsOverviewResponse {
            total_portfolio_value: 0.0,
            total_invested: 0.0,
            total_unrealized_pnl: 0.0,
            total_unrealized_pnl_percent: 0.0,
            total_annual_dividend: 0.0,
            portfolio_yield: 0.0,
            yield_on_cost: 0.0,
            top1_concentration: 0.0,
            top3_concentration: 0.0,
            top5_concentration: 0.0,
            single_stock_warnings: vec![],
            sector_warnings: vec![],
            holdings_concentration: vec![],
            sector_breakdown: vec![],
            frequency_breakdown: vec![],
            income_by_holding: vec![],
        });
    }

    let total_unrealized_pnl = total_value - total_invested;
    let total_unrealized_pnl_percent = if total_invested > 0.0 {
        total_unrealized_pnl / total_invested * 100.0
    } else {
        0.0
    };
    let portfolio_yield = if total_value > 0.0 {
        total_annual_dividend / total_value * 100.0
    } else {
        0.0
    };
    let yield_on_cost = if total_invested > 0.0 {
        total_annual_dividend / total_invested * 100.0
    } else {
        0.0
    };

    holdings.sort_by(|a, b| b.market_value.partial_cmp(&a.market_value).unwrap());

    let mut holdings_concentration = Vec::new();
    let mut single_stock_warnings = Vec::new();
    let mut percentages = Vec::new();

    for holding in &holdings {
        let pct = if total_value > 0.0 {
            holding.market_value / total_value * 100.0
        } else {
            0.0
        };
        percentages.push(pct);
        let has_warning = pct > 15.0;
        if has_warning {
            single_stock_warnings.push(format!(
                "{} represents {:.1}% of total portfolio (exceeds 15% concentration safety guideline)",
                holding.ticker, pct
            ));
        }
        holdings_concentration.push(ConcentrationItem {
            name: holding.name.clone(),
            ticker: holding.ticker.clone(),
            value: r2(holding.market_value),
            percentage: r2(pct),
            warning: has_warning,
        });
    }

    let top1 = percentages.first().copied().unwrap_or(0.0);
    let top3 = percentages.iter().take(3).sum::<f64>();
    let top5 = percentages.iter().take(5).sum::<f64>();

    // Sector breakdown, keeping first-appearance order for stable ties.
    let mut sector_names: Vec<String> = Vec::new();
    let mut sector_values: Vec<f64> = Vec::new();
    let mut sector_counts: Vec<i64> = Vec::new();
    for holding in &holdings {
        match sector_names.iter().position(|name| name == &holding.sector) {
            Some(index) => {
                sector_values[index] += holding.market_value;
                sector_counts[index] += 1;
            }
            None => {
                sector_names.push(holding.sector.clone());
                sector_values.push(holding.market_value);
                sector_counts.push(1);
            }
        }
    }
    let mut sector_order: Vec<usize> = (0..sector_names.len()).collect();
    sector_order.sort_by(|a, b| sector_values[*b].partial_cmp(&sector_values[*a]).unwrap());

    let mut sector_breakdown = Vec::new();
    let mut sector_warnings = Vec::new();
    for index in sector_order {
        let sec_pct = if total_value > 0.0 {
            sector_values[index] / total_value * 100.0
        } else {
            0.0
        };
        let has_warning = sec_pct > 25.0;
        if has_warning {
            sector_warnings.push(format!(
                "{} represents {:.1}% of total portfolio (exceeds 25% sector concentration guideline)",
                sector_names[index], sec_pct
            ));
        }
        sector_breakdown.push(SectorConcentrationItem {
            sector: sector_names[index].clone(),
            value: r2(sector_values[index]),
            percentage: r2(sec_pct),
            count: sector_counts[index],
            warning: has_warning,
            holdings: vec![],
        });
    }

    // Frequency breakdown.
    let mut freq_order: Vec<String> = Vec::new();
    let mut freq_counts: Vec<i64> = Vec::new();
    let mut freq_amounts: Vec<f64> = Vec::new();
    for holding in &holdings {
        let frequency = capitalize(&holding.frequency);
        match freq_order.iter().position(|name| name == &frequency) {
            Some(index) => {
                freq_counts[index] += 1;
                freq_amounts[index] += holding.annual_dividend;
            }
            None => {
                freq_order.push(frequency);
                freq_counts.push(1);
                freq_amounts.push(holding.annual_dividend);
            }
        }
    }
    let mut freq_index: Vec<usize> = (0..freq_order.len()).collect();
    freq_index.sort_by(|a, b| freq_amounts[*b].partial_cmp(&freq_amounts[*a]).unwrap());

    let mut frequency_breakdown = Vec::new();
    for index in freq_index {
        let fq_pct = if total_annual_dividend > 0.0 {
            freq_amounts[index] / total_annual_dividend * 100.0
        } else {
            0.0
        };
        frequency_breakdown.push(FrequencyItem {
            frequency: freq_order[index].clone(),
            count: freq_counts[index],
            annual_amount: r2(freq_amounts[index]),
            percentage: r2(fq_pct),
        });
    }

    // Income by holding.
    let mut income_order: Vec<usize> = (0..holdings.len()).collect();
    income_order.sort_by(|a, b| {
        holdings[*b]
            .annual_dividend
            .partial_cmp(&holdings[*a].annual_dividend)
            .unwrap()
    });
    let mut income_by_holding = Vec::new();
    for index in income_order {
        let holding = &holdings[index];
        let inc_pct = if total_annual_dividend > 0.0 {
            holding.annual_dividend / total_annual_dividend * 100.0
        } else {
            0.0
        };
        income_by_holding.push(IncomeByHoldingItem {
            ticker: holding.ticker.clone(),
            name: holding.name.clone(),
            annual_dividend: r2(holding.annual_dividend),
            yield_percent: r2(holding.dividend_yield),
            percentage_of_total_income: r2(inc_pct),
        });
    }

    Ok(AnalyticsOverviewResponse {
        total_portfolio_value: r2(total_value),
        total_invested: r2(total_invested),
        total_unrealized_pnl: r2(total_unrealized_pnl),
        total_unrealized_pnl_percent: r2(total_unrealized_pnl_percent),
        total_annual_dividend: r2(total_annual_dividend),
        portfolio_yield: r2(portfolio_yield),
        yield_on_cost: r2(yield_on_cost),
        top1_concentration: r2(top1),
        top3_concentration: r2(top3),
        top5_concentration: r2(top5),
        single_stock_warnings,
        sector_warnings,
        holdings_concentration,
        sector_breakdown,
        frequency_breakdown,
        income_by_holding,
    })
}

pub async fn get_analytics_overview(
    State(state): State<AppState>,
) -> Result<Json<AnalyticsOverviewResponse>, ApiError> {
    let conn = state.db.get()?;
    Ok(Json(overview(&conn)?))
}

pub async fn get_analytics_allocation(
    State(state): State<AppState>,
) -> Result<Json<AnalyticsAllocationResponse>, ApiError> {
    let conn = state.db.get()?;
    let overview = overview(&conn)?;
    let currency = db::setting(&conn, "account_currency", "EUR");
    Ok(Json(AnalyticsAllocationResponse {
        total_value: overview.total_portfolio_value,
        currency,
        sectors: overview.sector_breakdown,
        top_holdings: overview.holdings_concentration,
        single_stock_warnings: overview.single_stock_warnings,
        sector_warnings: overview.sector_warnings,
    }))
}

pub async fn get_analytics_dividends(
    State(state): State<AppState>,
) -> Result<Json<AnalyticsDividendsResponse>, ApiError> {
    let conn = state.db.get()?;
    let overview = overview(&conn)?;
    let currency = db::setting(&conn, "account_currency", "EUR");
    Ok(Json(AnalyticsDividendsResponse {
        annual_dividend_income: overview.total_annual_dividend,
        current_portfolio_yield: overview.portfolio_yield,
        yield_on_cost: overview.yield_on_cost,
        currency,
        frequency_breakdown: overview.frequency_breakdown,
        income_by_holding: overview.income_by_holding,
    }))
}

pub async fn get_analytics_value(
    State(state): State<AppState>,
) -> Result<Json<AnalyticsValueResponse>, ApiError> {
    let conn = state.db.get()?;
    let overview = overview(&conn)?;
    let currency = db::setting(&conn, "account_currency", "EUR");
    let free_cash = db::setting_f64(&conn, "account_free_cash", 0.0);
    let holdings_count: i64 = conn.query_row("SELECT COUNT(*) FROM holdings", [], |row| {
        row.get(0)
    })?;

    Ok(Json(AnalyticsValueResponse {
        total_portfolio_value: r2(overview.total_portfolio_value + free_cash),
        holdings_value: overview.total_portfolio_value,
        uninvested_cash: r2(free_cash),
        total_invested: overview.total_invested,
        unrealized_pnl: overview.total_unrealized_pnl,
        pnl_percent: overview.total_unrealized_pnl_percent,
        holdings_count,
        currency,
    }))
}

pub async fn get_dividend_projections(
    State(state): State<AppState>,
    axum::extract::RawQuery(raw): axum::extract::RawQuery,
) -> Result<Json<ProjectionsResponse>, ApiError> {
    let params = crate::routes::params::Params::new(raw.as_deref());
    let years = params.int_range("years", 1, 30)?.unwrap_or(10);
    let dividend_growth_rate = params.float_range("dividend_growth_rate", 0.0, 50.0)?.unwrap_or(5.0);
    let dividend_reinvestment = params.bool("dividend_reinvestment", true)?;
    let annual_contribution = params.float_min("annual_contribution", 0.0)?.unwrap_or(0.0);
    let expected_price_growth = params.float_range("expected_price_growth", -20.0, 30.0)?.unwrap_or(3.0);

    let conn = state.db.get()?;
    let mut stmt = conn.prepare("SELECT market_value, annual_dividend FROM holdings")?;
    let mut rows = stmt.query([])?;
    let mut curr_value = 0.0f64;
    let mut curr_dividend = 0.0f64;
    while let Some(row) = rows.next()? {
        curr_value += row.get::<_, Option<f64>>(0)?.unwrap_or(0.0);
        curr_dividend += row.get::<_, Option<f64>>(1)?.unwrap_or(0.0);
    }

    if curr_value <= 0.0 {
        curr_value = 10000.0;
        curr_dividend = 350.0;
    }

    let mut initial_invested = curr_value;
    let mut cumulative_dividends = 0.0f64;
    let mut port_val = curr_value;
    let mut ann_div = curr_dividend;
    let d_growth = dividend_growth_rate / 100.0;
    let p_growth = expected_price_growth / 100.0;
    let mut projections = Vec::new();

    for yr in 1..=years {
        ann_div *= 1.0 + d_growth;
        cumulative_dividends += ann_div;
        port_val *= 1.0 + p_growth;

        if dividend_reinvestment {
            port_val += ann_div;
            let reinvest_yield = if port_val > 0.0 { ann_div / port_val } else { 0.035 };
            ann_div += ann_div * reinvest_yield;
        }

        if annual_contribution > 0.0 {
            port_val += annual_contribution;
            let contrib_yield = if port_val > 0.0 { ann_div / port_val } else { 0.035 };
            ann_div += annual_contribution * contrib_yield;
            initial_invested += annual_contribution;
        }

        let yoc = if initial_invested > 0.0 {
            ann_div / initial_invested * 100.0
        } else {
            0.0
        };

        projections.push(ProjectionYearItem {
            year: yr,
            portfolio_value: r2(port_val),
            annual_dividend: r2(ann_div),
            monthly_dividend: r2(ann_div / 12.0),
            cumulative_dividends: r2(cumulative_dividends),
            yield_on_cost: r2(yoc),
        });
    }

    Ok(Json(ProjectionsResponse {
        initial_value: r2(curr_value),
        initial_annual_dividend: r2(curr_dividend),
        dividend_growth_rate,
        dividend_reinvestment,
        annual_contribution,
        years,
        projections,
    }))
}

struct GrowthHoldingRow {
    ticker: String,
    name: String,
    annual_dividend: f64,
    market_value: f64,
    div_growth_1y: Option<f64>,
    div_growth_5y: Option<f64>,
    history: Vec<DividendGrowthPeriod>,
}

const GROWTH_BUCKETS: [(&str, &str, f64, f64); 5] = [
    // (label, color, min_inclusive, max_exclusive)
    (">11%/year", "#1f8a8c", 11.0, f64::INFINITY),
    ("8-11%/year", "#63b3c0", 8.0, 11.0000001),
    ("5-8%/year", "#f5cf47", 5.0, 8.0),
    ("3-5%/year", "#60a5fa", 3.0, 5.0),
    ("<3%/year", "#f97316", f64::NEG_INFINITY, 3.0),
];

fn weighted_growth_average<'a, I>(items: I) -> (Option<f64>, usize)
where
    I: IntoIterator<Item = (&'a GrowthHoldingRow, f64)>,
{
    let mut weighted_sum = 0.0_f64;
    let mut total_weight = 0.0_f64;
    let mut simple_sum = 0.0_f64;
    let mut count = 0_usize;

    for (h, rate) in items {
        if !rate.is_finite() {
            continue;
        }
        count += 1;
        simple_sum += rate;
        let weight = if h.annual_dividend > 0.0 {
            h.annual_dividend
        } else {
            h.market_value
        };
        if weight > 0.0 {
            weighted_sum += rate * weight;
            total_weight += weight;
        }
    }

    if count == 0 {
        return (None, 0);
    }
    let avg = if total_weight > 0.0 {
        weighted_sum / total_weight
    } else {
        simple_sum / count as f64
    };
    (Some(r2(avg)), count)
}

fn build_growth_breakdown(items: &[(&GrowthHoldingRow, f64)]) -> Vec<GrowthBucketItem> {
    let total = items.len();
    if total == 0 {
        return Vec::new();
    }

    let mut out = Vec::new();
    for &(label, color, min_val, max_val) in &GROWTH_BUCKETS {
        let mut matched: Vec<GrowthBucketAsset> = items
            .iter()
            .filter(|(_, rate)| {
                if label == ">11%/year" {
                    *rate > 11.0
                } else {
                    *rate >= min_val && *rate < max_val
                }
            })
            .map(|(h, rate)| GrowthBucketAsset {
                ticker: h.ticker.clone(),
                name: h.name.clone(),
                growth_percent: r2(*rate),
                annual_dividend: r2(h.annual_dividend),
                market_value: r2(h.market_value),
            })
            .collect();

        if matched.is_empty() {
            continue;
        }
        matched.sort_by(|a, b| {
            b.growth_percent
                .partial_cmp(&a.growth_percent)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let count = matched.len();
        out.push(GrowthBucketItem {
            bucket: label.to_string(),
            count,
            percentage: r1(count as f64 / total as f64 * 100.0),
            color: color.to_string(),
            assets: matched,
        });
    }
    out
}

pub async fn get_dividend_growth(
    State(state): State<AppState>,
) -> Result<Json<DividendGrowthResponse>, ApiError> {
    let conn = state.db.get()?;
    let mut stmt = conn.prepare(
        "SELECT strftime('%Y', payment_date) as yr, SUM(amount) as total
         FROM dividend_events
         WHERE status = 'RECEIVED' AND payment_date IS NOT NULL
         GROUP BY yr
         ORDER BY yr ASC",
    )?;
    let mut rows = stmt.query([])?;

    let mut items: Vec<HistoricalAnnualGrowthItem> = Vec::new();
    let mut prev_amt: Option<f64> = None;
    while let Some(row) = rows.next()? {
        let yr: i64 = row
            .get::<_, Option<String>>(0)?
            .and_then(|value| value.parse::<i64>().ok())
            .unwrap_or(0);
        let amt = row.get::<_, Option<f64>>(1)?.unwrap_or(0.0);
        let growth_pct = match prev_amt {
            Some(prev) if prev > 0.0 => Some(r2((amt - prev) / prev * 100.0)),
            _ => None,
        };
        prev_amt = Some(amt);
        items.push(HistoricalAnnualGrowthItem {
            year: yr,
            received_amount: r2(amt),
            growth_rate_percent: growth_pct,
        });
    }

    let cagr = if items.len() >= 2 && items[0].received_amount > 0.0 {
        let first_amt = items[0].received_amount;
        let last_amt = items[items.len() - 1].received_amount;
        let n_years = (items.len() - 1) as f64;
        if last_amt > 0.0 && n_years > 0.0 {
            Some(r2(
                ((last_amt / first_amt).powf(1.0 / n_years) - 1.0) * 100.0,
            ))
        } else {
            None
        }
    } else {
        None
    };

    // Load active holdings for per-share 1Y, 5Y, yearly, and asset breakdown metrics.
    let mut h_stmt = conn.prepare(
        "SELECT ticker, name, annual_dividend, market_value, div_growth_1y, div_growth_5y, div_growth_history
         FROM holdings
         WHERE quantity > 0
         ORDER BY market_value DESC",
    )?;
    let holding_rows = h_stmt
        .query_map([], |row| {
            let ticker: String = row.get::<_, Option<String>>(0)?.unwrap_or_default();
            let name = row
                .get::<_, Option<String>>(1)?
                .unwrap_or_else(|| ticker.clone());
            let annual_dividend = row.get::<_, Option<f64>>(2)?.unwrap_or(0.0);
            let market_value = row.get::<_, Option<f64>>(3)?.unwrap_or(0.0);
            let div_growth_1y = row.get::<_, Option<f64>>(4)?;
            let div_growth_5y = row.get::<_, Option<f64>>(5)?;
            let history_raw = row.get::<_, Option<String>>(6)?;
            let history = history_raw
                .and_then(|s| serde_json::from_str::<Vec<DividendGrowthPeriod>>(&s).ok())
                .unwrap_or_default();
            Ok(GrowthHoldingRow {
                ticker,
                name,
                annual_dividend,
                market_value,
                div_growth_1y,
                div_growth_5y,
                history,
            })
        })?
        .filter_map(|r| r.ok())
        .collect::<Vec<_>>();

    let rates_1y: Vec<(&GrowthHoldingRow, f64)> = holding_rows
        .iter()
        .filter_map(|h| h.div_growth_1y.map(|g| (h, g)))
        .collect();
    let rates_5y: Vec<(&GrowthHoldingRow, f64)> = holding_rows
        .iter()
        .filter_map(|h| h.div_growth_5y.map(|g| (h, g)))
        .collect();

    let (dividend_growth_1y_percent, growth_1y_assets_count) =
        weighted_growth_average(rates_1y.iter().copied());
    let (dividend_growth_5y_percent, growth_5y_assets_count) =
        weighted_growth_average(rates_5y.iter().copied());

    let assets_breakdown_1y = build_growth_breakdown(&rates_1y);
    let assets_breakdown_5y = build_growth_breakdown(&rates_5y);

    let year_labels = ["Last 12M", "1–2Y Ago", "2–3Y Ago", "3–4Y Ago", "4–5Y Ago"];
    let mut yearly_per_share_growth = Vec::new();
    for (years_ago, label) in year_labels.iter().enumerate() {
        let mut period_start = String::new();
        let mut period_end = String::new();
        let matched: Vec<(&GrowthHoldingRow, f64)> = holding_rows
            .iter()
            .filter_map(|h| {
                let period = h.history.iter().find(|p| p.years_ago == years_ago)?;
                if period_start.is_empty() {
                    period_start = period.period_start.clone();
                    period_end = period.period_end.clone();
                }
                period.growth_percent.map(|g| (h, g))
            })
            .collect();
        if !matched.is_empty() {
            let (growth_percent, asset_count) = weighted_growth_average(matched);
            yearly_per_share_growth.push(PortfolioYearlyGrowthItem {
                years_ago,
                year_label: (*label).to_string(),
                period_start,
                period_end,
                growth_percent,
                asset_count,
            });
        }
    }

    Ok(Json(DividendGrowthResponse {
        years: items,
        cagr_percent: cagr,
        dividend_growth_1y_percent,
        dividend_growth_5y_percent,
        growth_1y_assets_count,
        growth_5y_assets_count,
        yearly_per_share_growth,
        assets_breakdown_5y,
        assets_breakdown_1y,
    }))
}

pub async fn get_analytics_diversification(
    State(state): State<AppState>,
) -> Result<Json<DiversificationResponse>, ApiError> {
    let conn = state.db.get()?;
    let overview = overview(&conn)?;
    let total_val = overview.total_portfolio_value;
    let total_div = overview.total_annual_dividend;
    let holdings = &overview.holdings_concentration;
    let mut sectors = overview.sector_breakdown.clone();
    let income_by_holding = &overview.income_by_holding;

    if holdings.is_empty() || total_val <= 0.0 {
        return Ok(Json(DiversificationResponse {
            overall_score: 0,
            rating: "Uninvested / No Holdings".to_string(),
            hhi_index: 0.0,
            effective_holdings: 0.0,
            total_holdings_count: 0,
            total_sectors_count: 0,
            top1_concentration: 0.0,
            top5_concentration: 0.0,
            top10_concentration: 0.0,
            metrics: vec![
                DiversificationMetric {
                    name: "Asset Concentration".to_string(),
                    score: 0,
                    status: "poor".to_string(),
                    description: "No holdings active".to_string(),
                },
                DiversificationMetric {
                    name: "Sector Spread".to_string(),
                    score: 0,
                    status: "poor".to_string(),
                    description: "No sectors present".to_string(),
                },
                DiversificationMetric {
                    name: "Income Balance".to_string(),
                    score: 0,
                    status: "poor".to_string(),
                    description: "No dividend income".to_string(),
                },
                DiversificationMetric {
                    name: "Asset Count".to_string(),
                    score: 0,
                    status: "poor".to_string(),
                    description: "0 holdings".to_string(),
                },
            ],
            sectors: vec![],
            geographic_exposure: vec![],
            income_risks: vec![],
            recommendations: vec![DiversificationRecommendation {
                kind: "caution".to_string(),
                title: "No Holdings Found".to_string(),
                message:
                    "Sync your Trading 212 account or add manual holdings to view diversification analysis."
                        .to_string(),
            }],
        }));
    }

    let holdings_count = holdings.len() as i64;
    let hhi_index: f64 = holdings.iter().map(|h| h.percentage * h.percentage).sum();
    let effective_holdings = if hhi_index > 0.0 {
        r1(10000.0 / hhi_index)
    } else {
        0.0
    };

    // 1. Asset Concentration Score (HHI based)
    let (s_hhi, status_hhi) = if hhi_index <= 800.0 {
        (100i64, "excellent")
    } else if hhi_index <= 1500.0 {
        (
            (100.0 - (hhi_index - 800.0) * (20.0 / 700.0)) as i64,
            "good",
        )
    } else if hhi_index <= 2500.0 {
        (
            (80.0 - (hhi_index - 1500.0) * (30.0 / 1000.0)) as i64,
            "moderate",
        )
    } else {
        (
            10i64.max(
                (50.0 - (hhi_index - 2500.0) * (40.0 / 7500.0)) as i64,
            ),
            "poor",
        )
    };

    // 2. Sector Spread Score
    let sector_count = sectors.len() as i64;
    let max_sec_pct = sectors.first().map(|s| s.percentage).unwrap_or(100.0);
    let sec_count_comp = (sector_count as f64 * 12.5).min(100.0);
    let sec_penalty = if max_sec_pct > 25.0 {
        (max_sec_pct - 25.0) * 1.5
    } else {
        0.0
    };
    let s_sec = 10i64.max(100i64.min((sec_count_comp - sec_penalty) as i64));
    let status_sec = if s_sec >= 85 {
        "excellent"
    } else if s_sec >= 70 {
        "good"
    } else if s_sec >= 50 {
        "moderate"
    } else {
        "poor"
    };

    // 3. Income Balance Score
    let (s_inc, status_inc, desc_inc) = if total_div <= 0.0 {
        (75i64, "good", "No dividend payers; capital growth focused".to_string())
    } else {
        let top3_inc: f64 = income_by_holding
            .iter()
            .take(3)
            .map(|item| item.percentage_of_total_income)
            .sum();
        let (score, status) = if top3_inc <= 30.0 {
            (100i64, "excellent")
        } else if top3_inc <= 50.0 {
            ((100.0 - (top3_inc - 30.0) * 1.0) as i64, "good")
        } else if top3_inc <= 70.0 {
            ((80.0 - (top3_inc - 50.0) * 1.25) as i64, "moderate")
        } else {
            (
                10i64.max((55.0 - (top3_inc - 70.0) * 1.5) as i64),
                "poor",
            )
        };
        (
            score,
            status,
            format!("Top 3 dividend payers account for {top3_inc:.1}% of total payout"),
        )
    };

    // 4. Asset Count Score
    let (s_cnt, status_cnt) = if holdings_count >= 25 {
        (100i64, "excellent")
    } else if holdings_count >= 15 {
        (
            99i64.min((80.0 + (holdings_count - 15) as f64 * 2.0) as i64),
            "good",
        )
    } else if holdings_count >= 8 {
        (
            79i64.min((55.0 + (holdings_count - 8) as f64 * 3.5) as i64),
            "moderate",
        )
    } else {
        (15i64.max(holdings_count * 6), "poor")
    };

    let overall = round_int(0.35 * s_hhi as f64 + 0.30 * s_sec as f64 + 0.20 * s_inc as f64 + 0.15 * s_cnt as f64);
    let rating = if overall >= 85 {
        "Highly Diversified"
    } else if overall >= 70 {
        "Well Diversified"
    } else if overall >= 50 {
        "Moderately Concentrated"
    } else {
        "High Risk / Concentrated"
    };

    let metrics = vec![
        DiversificationMetric {
            name: "Holding Balance (HHI)".to_string(),
            score: s_hhi,
            status: status_hhi.to_string(),
            description: format!(
                "HHI index: {} ({} effective holdings)",
                hhi_index as i64,
                py_float_short(effective_holdings)
            ),
        },
        DiversificationMetric {
            name: "Sector Spread".to_string(),
            score: s_sec,
            status: status_sec.to_string(),
            description: format!(
                "{} sectors active (largest: {} at {:.1}%)",
                sector_count,
                sectors
                    .first()
                    .map(|s| s.sector.clone())
                    .unwrap_or_else(|| "None".to_string()),
                max_sec_pct
            ),
        },
        DiversificationMetric {
            name: "Dividend Income Balance".to_string(),
            score: s_inc,
            status: status_inc.to_string(),
            description: desc_inc,
        },
        DiversificationMetric {
            name: "Asset Count Adequacy".to_string(),
            score: s_cnt,
            status: status_cnt.to_string(),
            description: format!("{holdings_count} active holdings in portfolio"),
        },
    ];

    // Geographic / Regional Exposure
    let mut stmt = conn.prepare("SELECT ticker, name, market_value, sector FROM holdings")?;
    let mut rows = stmt.query([])?;

    let geo_regions = [
        "United States",
        "Netherlands & Euronext",
        "United Kingdom",
        "Germany & DAX",
        "International / Other",
    ];
    let mut geo_map: Vec<(String, f64, i64, Vec<ExposureHolding>)> = geo_regions
        .iter()
        .map(|name| (name.to_string(), 0.0, 0, Vec::new()))
        .collect();
    let mut sector_holdings: Vec<(String, Vec<ExposureHolding>)> = Vec::new();

    while let Some(row) = rows.next()? {
        let ticker_raw = row.get::<_, Option<String>>(0)?.unwrap_or_default();
        let t = ticker_raw.to_uppercase();
        let name_raw = row.get::<_, Option<String>>(1)?;
        let mv = row.get::<_, Option<f64>>(2)?.unwrap_or(0.0);
        let detail = ExposureHolding {
            ticker: ticker_raw.clone(),
            name: or_default(name_raw.clone(), &or_default(Some(ticker_raw.clone()), "Unknown holding")),
            value: r2(mv),
            percentage: r2(if total_val > 0.0 { mv / total_val * 100.0 } else { 0.0 }),
        };
        let sector = or_default(row.get::<_, Option<String>>(3)?, "Unclassified")
            .trim()
            .to_string();
        let sector = if sector.is_empty() {
            "Unclassified".to_string()
        } else {
            sector
        };
        match sector_holdings.iter().position(|(name, _)| name == &sector) {
            Some(index) => sector_holdings[index].1.push(detail.clone()),
            None => sector_holdings.push((sector, vec![detail.clone()])),
        }

        // ponytail: heuristic ticker suffix mapping; upgrade to country/exchange column from provider sync when added
        let region = crate::services::reporting::region_for_ticker(&t);
        if let Some(entry) = geo_map.iter_mut().find(|entry| entry.0 == region) {
            entry.1 += mv;
            entry.2 += 1;
            entry.3.push(detail);
        }
    }

    for sector in sectors.iter_mut() {
        let mut items = sector_holdings
            .iter()
            .find(|(name, _)| name == &sector.sector)
            .map(|(_, items)| items.clone())
            .unwrap_or_default();
        items.sort_by(|a, b| b.value.partial_cmp(&a.value).unwrap());
        sector.holdings = items;
    }

    let mut geo_order: Vec<usize> = (0..geo_map.len()).collect();
    geo_order.sort_by(|a, b| geo_map[*b].1.partial_cmp(&geo_map[*a].1).unwrap());
    let mut geo_exposure = Vec::new();
    for index in geo_order {
        let (region, value, count, mut items) = geo_map[index].clone();
        if value > 0.0 {
            let pct = if total_val > 0.0 { value / total_val * 100.0 } else { 0.0 };
            items.sort_by(|a, b| b.value.partial_cmp(&a.value).unwrap());
            geo_exposure.push(GeographicExposureItem {
                region,
                value: r2(value),
                percentage: r2(pct),
                holdings_count: count,
                holdings: items,
            });
        }
    }

    // Top holdings concentration
    let percentages: Vec<f64> = holdings.iter().map(|h| h.percentage).collect();
    let top1 = percentages.first().copied().unwrap_or(0.0);
    let top5 = percentages.iter().take(5).sum::<f64>();
    let top10 = percentages.iter().take(10).sum::<f64>();

    // Income Risks (capital % vs dividend % mismatch)
    let mut income_risks = Vec::new();
    for item in income_by_holding.iter().take(10) {
        let cap_pct = holdings
            .iter()
            .find(|h| h.ticker == item.ticker)
            .map(|h| h.percentage)
            .unwrap_or(0.0);
        let inc_pct = item.percentage_of_total_income;
        let risk_lvl = if inc_pct > 20.0 || (inc_pct - cap_pct) > 12.0 {
            "high"
        } else if inc_pct > 10.0 || (inc_pct - cap_pct) > 6.0 {
            "moderate"
        } else {
            "balanced"
        };
        income_risks.push(IncomeRiskItem {
            ticker: item.ticker.clone(),
            name: item.name.clone(),
            capital_percentage: r2(cap_pct),
            income_percentage: r2(inc_pct),
            risk_level: risk_lvl.to_string(),
        });
    }

    // Intelligent Recommendations
    let mut recommendations: Vec<DiversificationRecommendation> = Vec::new();
    if top1 > 15.0 {
        recommendations.push(DiversificationRecommendation {
            kind: "warning".to_string(),
            title: "Single-Stock Concentration".to_string(),
            message: format!(
                "{} represents {:.1}% of total portfolio value. Consider rebalancing if it exceeds your target risk limit (recommended max: 10-15%).",
                holdings[0].ticker, top1
            ),
        });
    }
    if let Some(sector) = sectors.first() {
        if sector.percentage > 25.0 {
            recommendations.push(DiversificationRecommendation {
                kind: "warning".to_string(),
                title: "Sector Overweight".to_string(),
                message: format!(
                    "The {} sector accounts for {:.1}% of assets. Downturns in this sector could heavily impact overall performance (recommended max: 20-25%).",
                    sector.sector, sector.percentage
                ),
            });
        }
    }
    if let Some(first) = income_risks.first() {
        if first.risk_level == "high" {
            recommendations.push(DiversificationRecommendation {
                kind: "caution".to_string(),
                title: "Dividend Reliance Warning".to_string(),
                message: format!(
                    "{} accounts for {:.1}% of all dividend cashflow. A dividend cut by this company would noticeably reduce your passive income.",
                    first.ticker, first.income_percentage
                ),
            });
        }
    }
    if effective_holdings < 15.0 && holdings_count >= 25 {
        recommendations.push(DiversificationRecommendation {
            kind: "caution".to_string(),
            title: "Effective Holding Dispersion".to_string(),
            message: format!(
                "While you have {holdings_count} positions, your top-heavy weighting results in an effective holding count of only {}. Smaller positions provide minimal diversification benefit.",
                py_float_short(effective_holdings)
            ),
        });
    }
    if sector_count < 6 {
        recommendations.push(DiversificationRecommendation {
            kind: "caution".to_string(),
            title: "Sector Expansion Opportunities".to_string(),
            message: format!(
                "Your portfolio is distributed across only {sector_count} sectors. Consider researching quality companies in complementary sectors like Consumer Staples, Healthcare, or Utilities."
            ),
        });
    }
    if overall >= 80 {
        recommendations.push(DiversificationRecommendation {
            kind: "positive".to_string(),
            title: "Solid Portfolio Structure".to_string(),
            message: format!(
                "Your portfolio achieves a strong {overall}/100 diversification score with healthy distribution across {sector_count} sectors and {holdings_count} positions."
            ),
        });
    }

    Ok(Json(DiversificationResponse {
        overall_score: overall,
        rating: rating.to_string(),
        hhi_index: r1(hhi_index),
        effective_holdings,
        total_holdings_count: holdings_count,
        total_sectors_count: sector_count,
        top1_concentration: r2(top1),
        top5_concentration: r2(top5),
        top10_concentration: r2(top10),
        metrics,
        sectors,
        geographic_exposure: geo_exposure,
        income_risks,
        recommendations,
    }))
}

pub async fn get_income_planner(
    State(state): State<AppState>,
) -> Result<Json<IncomePlannerResponse>, ApiError> {
    let conn = state.db.get()?;
    let currency = db::setting_opt(&conn, "base_currency")
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "EUR".to_string());

    let now = Local::now();
    let cur_year = now.year();
    let cur_month = now.month() as i32;

    let mut month_keys: Vec<(String, i32, i32)> = Vec::new();
    for i in 0..12 {
        let m = (cur_month - 1 + i) % 12 + 1;
        let y = cur_year + (cur_month - 1 + i) / 12;
        month_keys.push((format!("{y:04}-{m:02}"), y, m));
    }

    let start_date = format!("{}-01", month_keys[0].0);
    let end_y = cur_year + (cur_month - 1 + 12) / 12;
    let end_m = (cur_month - 1 + 12) % 12 + 1;
    let end_date = format!("{end_y:04}-{end_m:02}-01");

    let mut stmt = conn.prepare(
        "SELECT strftime('%Y-%m', payment_date) as yr_mo, ticker, status, amount,
                strftime('%d', payment_date) as day_num
         FROM dividend_events
         WHERE payment_date IS NOT NULL
           AND payment_date >= ?1 AND payment_date < ?2",
    )?;
    let mut rows = stmt.query(rusqlite::params![start_date, end_date])?;
    let mut events: Vec<(String, String, String, f64, String)> = Vec::new();
    while let Some(row) = rows.next()? {
        events.push((
            row.get::<_, Option<String>>(0)?.unwrap_or_default(),
            row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            row.get::<_, Option<String>>(2)?.unwrap_or_default(),
            row.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
            row.get::<_, Option<String>>(4)?.unwrap_or_default(),
        ));
    }

    let mut stmt = conn.prepare(
        "SELECT ticker, name, quantity, current_price, dividend_yield, annual_dividend, payout_frequency
         FROM holdings
         WHERE quantity > 0",
    )?;
    let mut rows = stmt.query([])?;
    let mut holdings_list: Vec<PlannerHolding> = Vec::new();
    while let Some(row) = rows.next()? {
        let ticker: String = row.get::<_, Option<String>>(0)?.unwrap_or_default();
        holdings_list.push(PlannerHolding {
            ticker: ticker.clone(),
            name: or_default(row.get::<_, Option<String>>(1)?, &ticker),
            quantity: row.get::<_, Option<f64>>(2)?.unwrap_or(0.0),
            current_price: row.get::<_, Option<f64>>(3)?.unwrap_or(0.0),
            dividend_yield: row.get::<_, Option<f64>>(4)?.unwrap_or(0.0),
            annual_dividend: row.get::<_, Option<f64>>(5)?.unwrap_or(0.0),
            payout_frequency: row
                .get::<_, Option<String>>(6)?
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "QUARTERLY".to_string())
                .to_uppercase(),
        });
    }

    let mut stmt = conn.prepare(
        "SELECT DISTINCT ticker, CAST(strftime('%m', payment_date) AS INTEGER) as pay_month
         FROM dividend_events
         WHERE payment_date IS NOT NULL",
    )?;
    let mut rows = stmt.query([])?;
    let mut ticker_pay_months: Vec<(String, Vec<i64>)> = Vec::new();
    while let Some(row) = rows.next()? {
        let ticker: String = row.get::<_, Option<String>>(0)?.unwrap_or_default();
        let month: Option<i64> = row.get(1)?;
        if let Some(month) = month {
            match ticker_pay_months.iter_mut().find(|(name, _)| name == &ticker) {
                Some(entry) => entry.1.push(month),
                None => ticker_pay_months.push((ticker, vec![month])),
            }
        }
    }

    struct MonthData {
        received: f64,
        expected: f64,
        tickers: Vec<String>,
    }
    let mut monthly_data: Vec<(String, MonthData)> = month_keys
        .iter()
        .map(|(key, _, _)| {
            (
                key.clone(),
                MonthData {
                    received: 0.0,
                    expected: 0.0,
                    tickers: vec![],
                },
            )
        })
        .collect();

    // Days of the month that already carry a dividend, the tickers we own and
    // the instruments the discovery sync validated.
    let mut paid_days: HashMap<String, HashSet<u32>> = HashMap::new();
    let owned_tickers: HashSet<String> = holdings_list
        .iter()
        .map(|holding| holding.ticker.to_uppercase())
        .collect();
    let candidates = crate::services::future_investments::load_candidates(&state);
    let today = Utc::now().date_naive();

    for (ym, ticker, status, amount, day_num) in events {
        if let Some(entry) = monthly_data.iter_mut().find(|(key, _)| key == &ym) {
            if status == "RECEIVED" {
                entry.1.received += amount;
            } else {
                entry.1.expected += amount;
            }
            if !ticker.is_empty() && !entry.1.tickers.contains(&ticker) {
                entry.1.tickers.push(ticker);
            }
        }
        // Days of the month that already carry a dividend.
        if let Ok(day) = day_num.parse::<u32>() {
            if (1..=31).contains(&day) {
                paid_days.entry(ym).or_default().insert(day);
            }
        }
    }

    let freq_divisor = |frequency: &str| -> f64 {
        match frequency {
            "MONTHLY" => 12.0,
            "QUARTERLY" => 4.0,
            "SEMI_ANNUAL" => 2.0,
            "ANNUAL" => 1.0,
            _ => 4.0,
        }
    };

    let total_annual_income: f64 = monthly_data
        .iter()
        .map(|(_, data)| data.received + data.expected)
        .sum();
    let monthly_avg = r2(total_annual_income / 12.0);

    let mut planner_months = Vec::new();
    let mut gap_count = 0i64;

    for (key, year, month) in &month_keys {
        let data = &monthly_data
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, data)| data)
            .expect("month key present");
        let month_name = NaiveDate::from_ymd_opt(*year, *month as u32, 1)
            .map(|date| date.format("%b %Y").to_string())
            .unwrap_or_default();
        let rec = r2(data.received);
        let exp = r2(data.expected);
        let tot = r2(rec + exp);

        let is_gap = total_annual_income > 0.0 && tot < monthly_avg;
        let gap_amt = if is_gap { r2((monthly_avg - tot).max(0.0)) } else { 0.0 };
        if is_gap {
            gap_count += 1;
        }

        let mut recs: Vec<PlannerHoldingRecommendation> = Vec::new();
        if is_gap && gap_amt > 0.0 {
            for holding in &holdings_list {
                if holding.annual_dividend <= 0.0 || holding.quantity <= 0.0 {
                    continue;
                }
                let is_monthly = holding.payout_frequency == "MONTHLY";
                let pays_this_month = data.tickers.contains(&holding.ticker)
                    || ticker_pay_months
                        .iter()
                        .find(|(name, _)| name == &holding.ticker)
                        .map(|(_, months)| months.contains(&(*month as i64)))
                        .unwrap_or(false)
                    || is_monthly;
                if !pays_this_month {
                    continue;
                }
                let div = freq_divisor(&holding.payout_frequency);
                let payout_per_share = r4((holding.annual_dividend / holding.quantity) / div);
                if payout_per_share > 0.0 {
                    let shares_needed = (gap_amt / payout_per_share).ceil() as i64;
                    let capital_needed = r2(shares_needed as f64 * holding.current_price);
                    recs.push(PlannerHoldingRecommendation {
                        ticker: holding.ticker.clone(),
                        name: holding.name.clone(),
                        current_shares: r4(holding.quantity),
                        current_price: r2(holding.current_price),
                        annual_dividend: r2(holding.annual_dividend),
                        dividend_yield: r2(holding.dividend_yield),
                        payout_frequency: holding.payout_frequency.clone(),
                        payout_amount_per_share: payout_per_share,
                        shares_to_fill_gap: shares_needed,
                        capital_needed,
                    });
                }
            }
            recs.sort_by(|a, b| {
                let key_a = (-a.dividend_yield, a.capital_needed);
                let key_b = (-b.dividend_yield, b.capital_needed);
                key_a.partial_cmp(&key_b).unwrap()
            });
            recs.truncate(5);
        }

        // Days without any dividend and the instruments that could fill them.
        let empty_days = paid_days.get(key).cloned().unwrap_or_default();
        let days_in_month = crate::services::future_investments::days_in_month(
            *year,
            *month as u32,
        )
        .unwrap_or(30);
        let missing_days_count = days_in_month.saturating_sub(empty_days.len() as u32) as i64;
        let missing_day_suggestions =
            crate::services::future_investments::suggestions_for_month(
                key,
                &empty_days,
                &owned_tickers,
                &candidates,
                30,
                today,
            );

        planner_months.push(PlannerMonth {
            month: key.clone(),
            month_name,
            total_amount: tot,
            received_amount: rec,
            expected_amount: exp,
            is_gap,
            gap_amount: gap_amt,
            recommendations: recs,
            missing_days_count,
            missing_day_suggestions,
        });
    }

    Ok(Json(IncomePlannerResponse {
        monthly_average: monthly_avg,
        total_annual_income: r2(total_annual_income),
        currency,
        gap_months_count: gap_count,
        months: planner_months,
    }))
}

struct PlannerHolding {
    ticker: String,
    name: String,
    quantity: f64,
    current_price: f64,
    dividend_yield: f64,
    annual_dividend: f64,
    payout_frequency: String,
}

/// Formats a float the way Python's `str(float)` does for these rounded values.
fn py_float_short(value: f64) -> String {
    crate::csv::py_float(value)
}
