use serde_json::{json, Value};

use crate::error::ApiError;

/// Reads a required string field from a JSON body, FastAPI-style.
pub fn req_str(body: &Value, field: &str) -> Result<String, ApiError> {
    match body.get(field) {
        Some(Value::String(value)) => Ok(value.clone()),
        Some(other) => Err(ApiError::validation(vec![json!({
            "type": "string_type",
            "loc": ["body", field],
            "msg": "Input should be a valid string",
            "input": other,
            "ctx": { "expected": "string" },
        })])),
        None => Err(ApiError::validation(vec![json!({
            "type": "missing",
            "loc": ["body", field],
            "msg": "Field required",
            "input": body,
        })])),
    }
}

/// Reads an optional string field; missing or null becomes None.
pub fn opt_str(body: &Value, field: &str) -> Option<String> {
    match body.get(field) {
        Some(Value::String(value)) => Some(value.clone()),
        _ => None,
    }
}

/// Reads a required number field, FastAPI-style.
pub fn req_f64(body: &Value, field: &str) -> Result<f64, ApiError> {
    match body.get(field) {
        Some(Value::Number(number)) => number
            .as_f64()
            .ok_or_else(|| ApiError::validation(vec![json!({
                "type": "finite_number",
                "loc": ["body", field],
                "msg": "Input should be a finite number",
                "input": body.get(field),
            })])),
        Some(other) => Err(ApiError::validation(vec![json!({
            "type": "float_parsing",
            "loc": ["body", field],
            "msg": "Input should be a valid number, unable to parse string as a number",
            "input": other,
        })])),
        None => Err(ApiError::validation(vec![json!({
            "type": "missing",
            "loc": ["body", field],
            "msg": "Field required",
            "input": body,
        })])),
    }
}

/// Reads an optional number field; missing or null becomes None.
pub fn opt_f64(body: &Value, field: &str) -> Option<f64> {
    body.get(field).and_then(|value| value.as_f64())
}

/// Reads an optional boolean field; missing or null becomes the default.
pub fn opt_bool(body: &Value, field: &str, default: bool) -> bool {
    body.get(field).and_then(|value| value.as_bool()).unwrap_or(default)
}
