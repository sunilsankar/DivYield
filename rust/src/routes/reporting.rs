use axum::extract::{Path, State};
use axum::Json;
use chrono::{Datelike, Utc};
use serde::Serialize;

use crate::error::ApiError;
use crate::services::reporting;
use crate::AppState;

#[derive(Serialize)]
pub struct PeriodsResponse {
    pub months: Vec<String>,
    pub years: Vec<String>,
}

pub async fn periods(State(state): State<AppState>) -> Result<Json<PeriodsResponse>, ApiError> {
    let conn = state.db.get()?;
    let (months, years) = reporting::list_periods(&conn)?;
    Ok(Json(PeriodsResponse { months, years }))
}

fn validate_year(year: i64) -> Result<(), ApiError> {
    if !(2000..=2100).contains(&year) {
        return Err(ApiError::http(400, "Year must be between 2000 and 2100."));
    }
    Ok(())
}

/// Periods that have not started yet are not reportable.
fn reject_future(year: i64, month: Option<u32>) -> Result<(), ApiError> {
    let now = Utc::now();
    let (now_year, now_month) = (now.year() as i64, now.month());
    let is_future = match month {
        Some(month) => year > now_year || (year == now_year && month > now_month),
        None => year > now_year,
    };
    if is_future {
        return Err(ApiError::http(404, "Report period not found."));
    }
    Ok(())
}

pub async fn report_year(
    State(state): State<AppState>,
    Path(year): Path<i64>,
) -> Result<Json<reporting::ReportResponse>, ApiError> {
    validate_year(year)?;
    reject_future(year, None)?;
    let conn = state.db.get()?;
    Ok(Json(reporting::build_report(&conn, year, None)?))
}

pub async fn report_month(
    State(state): State<AppState>,
    Path((year, month)): Path<(i64, u32)>,
) -> Result<Json<reporting::ReportResponse>, ApiError> {
    validate_year(year)?;
    if !(1..=12).contains(&month) {
        return Err(ApiError::http(400, "Month must be between 1 and 12."));
    }
    reject_future(year, Some(month))?;
    let conn = state.db.get()?;
    Ok(Json(reporting::build_report(&conn, year, Some(month))?))
}
