/// Rounding that matches Python's `round(x, n)`: the exact binary value is
/// rounded half-to-even, so results match the Python backend byte for byte.
pub fn round(x: f64, digits: usize) -> f64 {
    if !x.is_finite() {
        return x;
    }
    format!("{:.*}", digits, x).parse().unwrap_or(x)
}

pub fn r2(x: f64) -> f64 {
    round(x, 2)
}

pub fn r4(x: f64) -> f64 {
    round(x, 4)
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
}
