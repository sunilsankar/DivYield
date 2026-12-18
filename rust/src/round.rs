/// Rounding that matches Python's `round(x, n)`: the exact binary value is
/// rounded half-to-even, so results match the Python backend byte for byte.
pub fn round(x: f64, digits: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{:.*}", digits, x).parse().unwrap_or(x)
}

pub fn r1(x: f64) -> f64 {
    round(x, 1)
}

pub fn r2(x: f64) -> f64 {
    round(x, 2)
}

pub fn r4(x: f64) -> f64 {
    round(x, 4)
}

/// Python's `round(x)` returns an int, rounding the exact value half-to-even.
pub fn round_int(x: f64) -> i64 {
    if !x.is_finite() {
        return x as i64;
    }
    let floor = x.floor();
    let diff = x - floor;
    let rounded = if diff > 0.5 {
        floor + 1.0
    } else if diff < 0.5 {
        floor
    } else if (floor as i64) % 2 == 0 {
        floor
    } else {
        floor + 1.0
    };
    rounded as i64
}

/// Formats a float like Python's `format(x, ',.2f')`, with thousands separators.
pub fn commas(x: f64, digits: usize) -> String {
    let text = format!("{:.*}", digits, round(x, digits));
    let (sign, body) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text.as_str()),
    };
    let (int_part, frac) = match body.split_once('.') {
        Some((int_part, frac)) => (int_part, Some(frac)),
        None => (body, None),
    };
    let mut grouped = String::new();
    for (index, ch) in int_part.chars().enumerate() {
        if index > 0 && (int_part.len() - index) % 3 == 0 {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    match frac {
        Some(frac) => format!("{sign}{grouped}.{frac}"),
        None => format!("{sign}{grouped}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_python_round() {
        assert_eq!(r2(2.675), 2.67);
        assert_eq!(r2(0.125), 0.12);
        assert_eq!(r2(0.375), 0.38);
        assert_eq!(r2(-0.001), -0.0);
        assert_eq!(r4(1.23456), 1.2346);
        assert_eq!(r2(1234.5), 1234.5);
    }

    #[test]
    fn formats_thousands_like_python() {
        assert_eq!(commas(57000.0, 2), "57,000.00");
        assert_eq!(commas(115368.0, 2), "115,368.00");
        assert_eq!(commas(1234.5, 2), "1,234.50");
        assert_eq!(commas(-1234.5, 2), "-1,234.50");
        assert_eq!(commas(0.0, 2), "0.00");
        assert_eq!(commas(999.999, 2), "1,000.00");
    }
}
