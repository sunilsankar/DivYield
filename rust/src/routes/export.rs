use axum::extract::State;
use axum::http::header;
use axum::response::Response;

use crate::error::ApiError;

fn csv_response(body: String, filename: &str) -> Response {
    Response::builder()
        .header(header::CONTENT_TYPE, "text/csv")
        .header(
            header::CONTENT_DISPOSITION,
            format!("attachment; filename=\"{filename}\""),
        )
        .body(axum::body::Body::from(body))
        .expect("valid response")
}

pub async fn export_transactions(
    State(state): State<crate::AppState>,
) -> Result<Response, ApiError> {
    let conn = state.db.get()?;
    let body = crate::csv_data::transactions_csv(&conn)?;
    Ok(csv_response(
        body,
        &format!("divyield_transactions_{}.csv", today()),
    ))
}

pub async fn export_dividends(State(state): State<crate::AppState>) -> Result<Response, ApiError> {
    let conn = state.db.get()?;
    let body = crate::csv_data::dividends_csv(&conn)?;
    Ok(csv_response(body, &format!("divyield_dividends_{}.csv", today())))
}

pub async fn export_yahoo(State(state): State<crate::AppState>) -> Result<Response, ApiError> {
    let conn = state.db.get()?;
    let body = crate::csv_data::yahoo_portfolio_csv(&conn, &today())?;
    Ok(csv_response(
        body,
        &format!("divyield_yahoo_portfolio_{}.csv", today()),
    ))
}

fn today() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}
