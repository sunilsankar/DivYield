//! CSV writing and reading that matches Python's `csv` module (excel dialect).

/// Appends one row using Python's minimal quoting and `\r\n` line endings.
pub fn write_row(out: &mut String, fields: &[String]) {
    for (index, field) in fields.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        if field.contains([',', '"', '\r', '\n']) {
            out.push('"');
            out.push_str(&field.replace('"', "\"\""));
            out.push('"');
        } else {
            out.push_str(field);
        }
    }
    out.push_str("\r\n");
}

/// Formats a float exactly like Python's `str()`, including exponent style.
pub fn py_float(value: f64) -> String {
    if value.is_nan() {
        return "nan".to_string();
    }
    if value.is_infinite() {
        return if value > 0.0 { "inf" } else { "-inf" }.to_string();
    }

    let formatted = format!("{value:e}");
    let (mantissa, exponent) = formatted.split_once('e').expect("scientific notation");
    let exponent: i32 = exponent.parse().expect("exponent");
    let negative = mantissa.starts_with('-');
    let digits: String = mantissa.chars().filter(|c| c.is_ascii_digit()).collect();
    let decpt = exponent + 1;

    let body = if decpt <= -4 || decpt > 16 {
        let head = if digits.len() > 1 {
            format!("{}.{}", &digits[..1], &digits[1..])
        } else {
            digits.clone()
        };
        let exp = decpt - 1;
        format!(
            "{head}e{}{:02}",
            if exp < 0 { '-' } else { '+' },
            exp.abs()
        )
    } else if decpt <= 0 {
        format!("0.{}{digits}", "0".repeat((-decpt) as usize))
    } else if decpt as usize >= digits.len() {
        format!("{digits}{}.0", "0".repeat(decpt as usize - digits.len()))
    } else {
        format!("{}.{}", &digits[..decpt as usize], &digits[decpt as usize..])
    };

    if negative {
        format!("-{body}")
    } else {
        body
    }
}

/// Formats a stored number the way the Python CSV exporter coerces it.
pub fn coerce_number(value: f64) -> String {
    if value.is_finite() && value.fract() == 0.0 {
        format!("{value:.0}")
    } else {
        py_float(value)
    }
}

/// Parses CSV text into rows of fields, like Python's `csv.reader`.
pub fn parse(body: &str) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = Vec::new();
    let mut row: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = body.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if field.is_empty() => in_quotes = true,
            ',' => row.push(std::mem::take(&mut field)),
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            _ => field.push(ch),
        }
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows
}

/// A CSV table with a header row, mirroring `csv.DictReader` lookups.
pub struct Table {
    headers: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    pub fn parse(body: &str) -> Self {
        let rows = parse(body);
        let headers = rows.first().cloned().unwrap_or_default();
        let rows = rows.into_iter().skip(1).collect();
        Table { headers, rows }
    }

    pub fn has_headers(&self, required: &[&str]) -> bool {
        required.iter().all(|name| self.headers.iter().any(|h| h == name))
    }

    pub fn missing_headers(&self, required: &[&str]) -> Vec<String> {
        required
            .iter()
            .filter(|name| !self.headers.iter().any(|h| h == *name))
            .map(|name| name.to_string())
            .collect()
    }

    pub fn rows(&self) -> impl Iterator<Item = &Vec<String>> {
        self.rows.iter()
    }

    /// The value of a column for a row, or None when the row is too short.
    pub fn get<'a>(&self, row: &'a [String], name: &str) -> Option<&'a str> {
        let index = self.headers.iter().position(|h| h == name)?;
        row.get(index).map(|value| value.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::py_float;

    #[test]
    fn formats_floats_like_python() {
        let cases = [
            (4.098105125342459e-05, "4.098105125342459e-05"),
            (0.0001, "0.0001"),
            (0.1, "0.1"),
            (100.0, "100.0"),
            (1e16, "1e+16"),
            (1e15, "1000000000000000.0"),
            (2.675, "2.675"),
            (0.0, "0.0"),
            (-4.5, "-4.5"),
            (1e100, "1e+100"),
            (1e-10, "1e-10"),
            (123456.789, "123456.789"),
            (1e5, "100000.0"),
            (1234567890123456.0, "1234567890123456.0"),
            (1e-5, "1e-05"),
            (999999999999999.0, "999999999999999.0"),
            (0.30000000000000004, "0.30000000000000004"),
        ];
        for (value, expected) in cases {
            assert_eq!(py_float(value), expected, "for {value}");
        }
    }
}
