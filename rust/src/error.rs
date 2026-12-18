use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};

/// Errors rendered with the same JSON shape the FastAPI backend returns.
#[derive(Debug)]
pub enum ApiError {
    Internal(String),
    Validation(Vec<Value>),
    /// An HTTP error with a plain detail message, like FastAPI's HTTPException.
    Http(u16, String),
}

impl ApiError {
    pub fn validation(items: Vec<Value>) -> Self {
        ApiError::Validation(items)
    }

    pub fn http(status: u16, message: impl Into<String>) -> Self {
        ApiError::Http(status, message.into())
    }
}

impl From<rusqlite::Error> for ApiError {
    fn from(err: rusqlite::Error) -> Self {
        ApiError::Internal(err.to_string())
    }
}

impl From<r2d2::Error> for ApiError {
    fn from(err: r2d2::Error) -> Self {
        ApiError::Internal(err.to_string())
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        match self {
            ApiError::Internal(message) => {
                eprintln!("internal error: {message}");
                (
                    StatusCode::INTERNAL_SERVER_ERROR,
                    Json(json!({ "detail": "Internal Server Error" })),
                )
                    .into_response()
            }
            ApiError::Validation(items) => (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(json!({ "detail": items })),
            )
                .into_response(),
            ApiError::Http(status, message) => (
                StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR),
                Json(json!({ "detail": message })),
            )
                .into_response(),
        }
    }
}
