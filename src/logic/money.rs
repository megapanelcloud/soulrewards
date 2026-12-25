//! Amounts of money as whole cents; never floating point.

/// The most one reward line may pay, in cents.
pub const MOST: u64 = 100_000_000_000;

/// `12`, `12.5` or `12.50` as cents; `None` for anything else, zero or too much.
#[must_use]
pub fn parse(text: &str) -> Option<u64> {
    let (whole, part) = text.split_once('.').unwrap_or((text, ""));
    let digits = |s: &str| s.bytes().all(|b| b.is_ascii_digit());
    if whole.is_empty() || !digits(whole) || !digits(part) || part.len() > 2 {
        return None;
    }
    let part: u64 = format!("{part:0<2}").parse().ok()?;
    let cents = whole.parse::<u64>().ok()?.checked_mul(100)?.checked_add(part)?;
    (1..=MOST).contains(&cents).then_some(cents)
}

/// Cents as `12.50`.
#[must_use]
pub fn show(cents: u64) -> String {
    format!("{}.{:02}", cents / 100, cents % 100)
}

/// What the economy service takes. Exact for every amount up to [`MOST`] per line.
#[must_use]
#[allow(clippy::cast_precision_loss, reason = "amounts stay far below 2^52 cents")]
pub fn to_service(cents: u64) -> f64 {
    cents as f64 / 100.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amounts_are_whole_cents() {
        assert_eq!(parse("12"), Some(1200));
        assert_eq!(parse("12.5"), Some(1250));
        assert_eq!(parse("0.05"), Some(5));
        for bad in ["", "0", "-1", "1.005", "1e3", "NaN", ".5", "99999999999999999999"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
        assert_eq!(show(1205), "12.05");
        assert!((to_service(1205) - 12.05).abs() < f64::EPSILON);
    }
}
