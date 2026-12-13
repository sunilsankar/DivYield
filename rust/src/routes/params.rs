use serde_json::json;

use crate::error::ApiError;

/// Query string parameters, parsed the way FastAPI parses them.
pub struct Params {
    pairs: Vec<(String, String)>,
}

impl Params {
    pub fn new(query: Option<&str>) -> Self {
        let pairs = query
            .map(|raw| {
                form_urlencoded::parse(raw.as_bytes())
                    .map(|(key, value)| (key.into_owned(), value.into_owned()))
                    .collect()
            })
            .unwrap_or_default();
        Params { pairs }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.pairs
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, value)| value.as_str())
    }

    /// An optional string parameter; blank values are treated as missing.
    pub fn text(&self, key: &str) -> Option<&str> {
        self.get(key).filter(|value| !value.trim().is_empty())
    }

    /// A string parameter limited to a set of values, FastAPI-style.
    pub fn one_of(&self, key: &str, allowed: &[&str], pattern: &str) -> Result<&str, ApiError> {
        let raw = self.get(key).unwrap_or_default();
        if raw.is_empty() || allowed.contains(&raw) {
            return Ok(raw);
        }
        Err(ApiError::validation(vec![json!({
            "type": "string_pattern_mismatch",
            "loc": ["query", key],
            "msg": format!("String should match pattern '{pattern}'"),
            "input": raw,
            "ctx": { "pattern": pattern },
        })]))
    }

    /// An optional float parameter, reporting FastAPI's 422 error shape.
    pub fn float(&self, key: &str) -> Result<Option<f64>, ApiError> {
        let Some(raw) = self.get(key) else {
            return Ok(None);
        };
        raw.trim()
            .parse::<f64>()
            .map(Some)
            .map_err(|_| {
                ApiError::validation(vec![json!({
                    "type": "float_parsing",
                    "loc": ["query", key],
                    "msg": "Input should be a valid number, unable to parse string as a number",
                    "input": raw,
                })])
            })
    }

    /// An optional float parameter with a lower bound.
    pub fn float_min(&self, key: &str, min: f64) -> Result<Option<f64>, ApiError> {
        let raw = self.get(key).unwrap_or_default();
        let Some(value) = self.float(key)? else {
            return Ok(None);
        };
        if value < min {
            return Err(ApiError::validation(vec![json!({
                "type": "greater_than_equal",
                "loc": ["query", key],
                "msg": format!("Input should be greater than or equal to {min}"),
                "input": raw,
                "ctx": { "ge": min },
            })]));
        }
        Ok(Some(value))
    }

    /// An optional float parameter with both bounds.
    pub fn float_range(&self, key: &str, min: f64, max: f64) -> Result<Option<f64>, ApiError> {
        let raw = self.get(key).unwrap_or_default();
        let Some(value) = self.float(key)? else {
            return Ok(None);
        };
        if value < min {
            return Err(ApiError::validation(vec![json!({
                "type": "greater_than_equal",
                "loc": ["query", key],
                "msg": format!("Input should be greater than or equal to {min}"),
                "input": raw,
                "ctx": { "ge": min },
            })]));
        }
        if value > max {
            return Err(ApiError::validation(vec![json!({
                "type": "less_than_equal",
                "loc": ["query", key],
                "msg": format!("Input should be less than or equal to {max}"),
                "input": raw,
                "ctx": { "le": max },
            })]));
        }
        Ok(Some(value))
    }

    /// An optional boolean parameter, reporting FastAPI's 422 error shape.
    pub fn bool(&self, key: &str, default: bool) -> Result<bool, ApiError> {
        let Some(raw) = self.get(key) else {
            return Ok(default);
        };
        match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "on" | "t" | "true" | "y" | "yes" => Ok(true),
            "0" | "off" | "f" | "false" | "n" | "no" => Ok(false),
            _ => Err(ApiError::validation(vec![json!({
                "type": "bool_parsing",
                "loc": ["query", key],
                "msg": "Input should be a valid boolean, unable to interpret input",
                "input": raw,
            })])),
        }
    }

    /// An optional integer parameter, reporting FastAPI's 422 error shape.
    pub fn int(&self, key: &str) -> Result<Option<i64>, ApiError> {
        let Some(raw) = self.get(key) else {
            return Ok(None);
        };
        raw.trim()
            .parse::<i64>()
            .map(Some)
            .map_err(|_| {
                ApiError::validation(vec![json!({
                    "type": "int_parsing",
                    "loc": ["query", key],
                    "msg": "Input should be a valid integer, unable to parse string as an integer",
                    "input": raw,
                })])
            })
    }

    /// An optional integer parameter with the given inclusive bounds.
    pub fn int_range(&self, key: &str, min: i64, max: i64) -> Result<Option<i64>, ApiError> {
        let raw = self.get(key).unwrap_or_default();
        let Some(value) = self.int(key)? else {
            return Ok(None);
        };
        if value < min {
            return Err(ApiError::validation(vec![json!({
                "type": "greater_than_equal",
                "loc": ["query", key],
                "msg": format!("Input should be greater than or equal to {min}"),
                "input": raw,
                "ctx": { "ge": min },
            })]));
        }
        if value > max {
            return Err(ApiError::validation(vec![json!({
                "type": "less_than_equal",
                "loc": ["query", key],
                "msg": format!("Input should be less than or equal to {max}"),
                "input": raw,
                "ctx": { "le": max },
            })]));
        }
        Ok(Some(value))
    }
}
