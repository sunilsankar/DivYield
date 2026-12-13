use axum::Json;
use serde_json::{json, Value};

use crate::error::ApiError;
use crate::routes::body::{opt_str, req_str_min};
use crate::secrets;

/// `GET /security/status`
pub async fn status() -> Result<Json<Value>, ApiError> {
    Ok(Json(json!({ "is_password_set": secrets::has_app_password() })))
}

/// `POST /security/verify`
pub async fn verify(Json(payload): Json<Value>) -> Result<Json<Value>, ApiError> {
    let password = req_str_min(&payload, "password", 1)?;
    Ok(Json(json!({ "valid": secrets::verify_app_password(&password) })))
}

/// `POST /security/set`
pub async fn set(Json(payload): Json<Value>) -> Result<Json<Value>, ApiError> {
    let password = req_str_min(&payload, "password", 1)?;
    let current = opt_str(&payload, "current_password").unwrap_or_default();

    if secrets::has_app_password() && !secrets::verify_app_password(&current) {
        return Err(ApiError::http(400, "Current password is incorrect."));
    }

    secrets::set_app_password(&password);
    Ok(Json(json!({
        "success": true,
        "message": "Application password set successfully.",
        "details": Value::Null,
    })))
}

/// `POST /security/remove`
pub async fn remove(Json(payload): Json<Value>) -> Result<Json<Value>, ApiError> {
    let current = req_str_min(&payload, "current_password", 1)?;

    if !secrets::verify_app_password(&current) {
        return Err(ApiError::http(400, "Current password is incorrect."));
    }

    secrets::delete_app_password();
    Ok(Json(json!({
        "success": true,
        "message": "Application password removed successfully.",
        "details": Value::Null,
    })))
}
