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

/// Reads a required string field with a minimum length, FastAPI-style.
pub fn req_str_min(body: &Value, field: &str, min_length: usize) -> Result<String, ApiError> {
    let value = req_str(body, field)?;
    if value.chars().count() < min_length {
        return Err(ApiError::validation(vec![json!({
            "type": "string_too_short",
            "loc": ["body", field],
            "msg": format!("String should have at least {min_length} character"),
            "input": value,
            "ctx": { "min_length": min_length },
        })]));
    }
    Ok(value)
}

/// Reads an optional string field limited to a set of values, FastAPI-style.
pub fn opt_pattern(
    body: &Value,
    field: &str,
    allowed: &[&str],
    pattern: &str,
) -> Result<Option<String>, ApiError> {
    let Some(value) = opt_str(body, field) else {
        return Ok(None);
    };
    if allowed.contains(&value.as_str()) {
        return Ok(Some(value));
    }
    Err(ApiError::validation(vec![json!({
        "type": "string_pattern_mismatch",
        "loc": ["body", field],
        "msg": format!("String should match pattern '{pattern}'"),
        "input": value,
        "ctx": { "pattern": pattern },
    })]))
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
