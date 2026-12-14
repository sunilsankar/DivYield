//! Dividend candidate discovery for the React Native Android app.
//!
//! The app asks the core for the Trading 212 instrument catalog and validates
//! candidates one by one. The payout schedule is derived from the Yahoo
//! Finance dividend history.

use chrono::{Datelike, NaiveDate};
use serde::Serialize;

use crate::round::r2;
use crate::yahoo::{ChartInfo, YahooClient};

/// Dividend history older than this is considered stale (zombie payers).
const MAX_DIVIDEND_AGE_DAYS: i64 = 460;

/// A Trading 212 instrument that still has to be validated.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub ticker: String,
    pub name: String,
    pub instrument_type: String,
    pub currency: String,
}

/// A candidate with a confirmed dividend schedule.
#[derive(Debug, Clone, Serialize)]
pub struct ValidatedCandidate {
    pub ticker: String,
    pub name: String,
    pub instrument_type: String,
    /// Payout days of the month, ascending.
    pub typical_days: Vec<u32>,
    /// `monthly`, `quarterly`, `semi-annual` or `annual`.
    pub frequency: String,
    /// Months (1-12) the instrument pays in, ascending.
    pub payout_months: Option<Vec<u32>>,
    pub dividend_yield: f64,
    pub annual_dividend: f64,
    pub current_price: f64,
    pub currency: String,
    pub payout_amount_per_share: f64,
    pub last_validated: String,
    pub last_dividend_date: String,
}

/// Derive the payout schedule of a candidate from its Yahoo chart.
///
/// Returns `None` when the instrument does not pay a dividend, pays an
/// unreliable (stale) dividend or has no price to compute a yield from.
pub fn derive_candidate(
    candidate: &Candidate,
    chart: &ChartInfo,
    today: NaiveDate,
) -> Option<ValidatedCandidate> {
    let dividends: Vec<(NaiveDate, f64)> = chart
        .dividends
        .iter()
        .copied()
        .filter(|(_, amount)| *amount > 0.0)
        .collect();
    let (last_date, last_amount) = *dividends.last()?;

    if (today - last_date).num_days() > MAX_DIVIDEND_AGE_DAYS {
        return None;
    }

    // Payout frequency from the average gap between the payments.
    let mut intervals: Vec<i64> = Vec::new();
    for pair in dividends.windows(2) {
        let gap = (pair[1].0 - pair[0].0).num_days();
        if gap > 10 {
            intervals.push(gap);
        }
    }
    let frequency = if intervals.is_empty() {
        "quarterly".to_string()
    } else {
        let average = intervals.iter().sum::<i64>() as f64 / intervals.len() as f64;
        if average <= 45.0 {
            "monthly".to_string()
        } else if average <= 120.0 {
            "quarterly".to_string()
        } else if average <= 240.0 {
            "semi-annual".to_string()
        } else {
            "annual".to_string()
        }
    };
    let payments_per_year = match frequency.as_str() {
        "monthly" => 12.0,
        "semi-annual" => 2.0,
        "annual" => 1.0,
        _ => 4.0,
    };

    let annual_dividend = last_amount * payments_per_year;
    if annual_dividend <= 0.0 || chart.price <= 0.0 {
        return None;
    }
    let dividend_yield = r2(annual_dividend / chart.price * 100.0);
    if dividend_yield <= 0.0 {
        return None;
    }

    // Typical payout days and months from the last payments.
    let recent = &dividends[dividends.len().saturating_sub(8)..];
    let mut days: Vec<u32> = recent.iter().map(|(date, _)| date.day()).collect();
    days.sort_unstable();
    days.dedup();
    let mut months: Vec<u32> = recent.iter().map(|(date, _)| date.month()).collect();
    months.sort_unstable();
    months.dedup();

    let currency = if !chart.currency.is_empty() {
        chart.currency.clone()
    } else if !candidate.currency.is_empty() {
        candidate.currency.clone()
    } else {
        "USD".to_string()
    };
    let instrument_type = if candidate.instrument_type.eq_ignore_ascii_case("ETF") {
        "ETF".to_string()
    } else {
        "STOCK".to_string()
    };

    Some(ValidatedCandidate {
        ticker: candidate.ticker.clone(),
        name: if candidate.name.is_empty() {
            candidate.ticker.clone()
        } else {
            candidate.name.clone()
        },
        instrument_type,
        typical_days: if days.is_empty() { vec![15] } else { days },
        frequency,
        payout_months: if months.is_empty() { None } else { Some(months) },
        dividend_yield,
        annual_dividend: r2(annual_dividend),
        current_price: chart.price,
        currency,
        payout_amount_per_share: r2(last_amount),
        last_validated: today.format("%Y-%m-%d").to_string(),
        last_dividend_date: last_date.format("%Y-%m-%d").to_string(),
    })
}

/// Fetch the Yahoo chart of a candidate and derive its payout schedule.
pub async fn validate_candidate(
    client: &YahooClient,
    candidate: &Candidate,
    symbol: &str,
    today: NaiveDate,
) -> Option<ValidatedCandidate> {
    let chart = client.chart(symbol).await.ok()?;
    derive_candidate(candidate, &chart, today)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn candidate() -> Candidate {
        Candidate {
            ticker: "KO_US_EQ".to_string(),
            name: "The Coca-Cola Company".to_string(),
            instrument_type: "STOCK".to_string(),
            currency: "USD".to_string(),
        }
    }

    fn chart(dividends: Vec<(NaiveDate, f64)>, price: f64) -> ChartInfo {
        ChartInfo {
            price,
            currency: "USD".to_string(),
            dividends,
        }
    }

    #[test]
    fn quarterly_candidate_is_validated() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        let chart = chart(
            vec![
                (NaiveDate::from_ymd_opt(2026, 4, 15).unwrap(), 0.51),
                (NaiveDate::from_ymd_opt(2026, 7, 15).unwrap(), 0.51),
                (NaiveDate::from_ymd_opt(2026, 10, 1).unwrap(), 0.51),
            ],
            64.6,
        );
        let result = derive_candidate(&candidate(), &chart, today).expect("candidate");
        assert_eq!(result.frequency, "quarterly");
        assert_eq!(result.typical_days, vec![1, 15]);
        assert_eq!(result.payout_months, Some(vec![4, 7, 10]));
        assert_eq!(result.payout_amount_per_share, 0.51);
        assert_eq!(result.currency, "USD");
        assert!(result.dividend_yield > 0.0);
        assert!(result.annual_dividend > 0.0);
    }

    #[test]
    fn stale_dividend_payer_is_rejected() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        let chart = chart(
            vec![(NaiveDate::from_ymd_opt(2024, 1, 10).unwrap(), 0.20)],
            25.0,
        );
        assert!(derive_candidate(&candidate(), &chart, today).is_none());
    }

    #[test]
    fn instrument_without_dividends_is_rejected() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        assert!(derive_candidate(&candidate(), &chart(Vec::new(), 25.0), today).is_none());
    }

    #[test]
    fn monthly_candidate_is_detected() {
        let today = NaiveDate::from_ymd_opt(2026, 10, 21).unwrap();
        let chart = chart(
            vec![
                (NaiveDate::from_ymd_opt(2026, 7, 1).unwrap(), 0.24),
                (NaiveDate::from_ymd_opt(2026, 8, 1).unwrap(), 0.24),
                (NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(), 0.24),
            ],
            47.4,
        );
        let result = derive_candidate(&candidate(), &chart, today).expect("candidate");
        assert_eq!(result.frequency, "monthly");
        assert_eq!(result.payout_amount_per_share, 0.24);
    }
}
