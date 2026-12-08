//! How values become text (Vico's value formatting): rounded half up, trailing zeros dropped, U+2212 for minus.

/// What any decimal keeps through a double.
const SIGNIFICANT_DIGITS: i32 = 15;

/// A decimal format's parts.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct DecimalFormat {
    pub decimal_count: i32,
    pub decimal_separator: String,
    pub thousands_separator: String,
    pub prefix: String,
    pub suffix: String,
}

fn times_power_of_ten(v: f64, exponent: i32) -> f64 {
    // (in two steps: a small value's scale may be beyond one power)
    if exponent >= 0 {
        v * 10f64.powi(exponent / 2) * 10f64.powi(exponent - exponent / 2)
    } else {
        v / 10f64.powi(-exponent)
    }
}

/// The integer and fraction digits of a finite value not under 0: rounded to 15 significant digits (1.005 stays
/// 1.005), then half up to `decimal_count` decimals, the fraction without trailing zeros.
fn decimal_digits(v: f64, decimal_count: i32) -> (String, String) {
    let zero = || ("0".to_string(), String::new());
    if v == 0.0 {
        return zero();
    }
    let exponent = v.log10().floor() as i32;
    if exponent < -decimal_count - 1 {
        return zero();
    }
    let mut scale = SIGNIFICANT_DIGITS - 1 - exponent;
    let mut significand = times_power_of_ten(v, scale).round() as i64;
    if significand >= 10i64.pow(SIGNIFICANT_DIGITS as u32) {
        scale -= 1;
        significand = times_power_of_ten(v, scale).round() as i64;
    }
    if scale > decimal_count {
        // (no more than 10^16: the exponent is at least -decimal_count - 1)
        let divisor = 10i64.pow((scale - decimal_count) as u32);
        significand = (significand + divisor / 2) / divisor;
        scale = decimal_count;
    }
    let digits = significand.to_string();
    if scale <= 0 {
        return (digits + &"0".repeat(-scale as usize), String::new());
    }
    let scale = scale as usize;
    if digits.len() > scale {
        let (integer, fraction) = digits.split_at(digits.len() - scale);
        return (integer.to_string(), fraction.trim_end_matches('0').to_string());
    }
    ("0".to_string(), format!("{digits:0>scale$}").trim_end_matches('0').to_string())
}

pub(crate) fn format_value(value: f64, format: &DecimalFormat) -> String {
    let DecimalFormat { decimal_count, decimal_separator, thousands_separator, prefix, suffix } = format;
    if !value.is_finite() {
        let sign = if value < 0.0 { "\u{2212}" } else { "" };
        let text = if value.is_nan() { "NaN" } else { "Infinity" };
        return format!("{prefix}{sign}{text}{suffix}");
    }
    let (mut integer, fraction) = decimal_digits(value.abs(), (*decimal_count).max(0));
    let sign = if value < 0.0 && (integer != "0" || !fraction.is_empty()) { "\u{2212}" } else { "" };
    if !thousands_separator.is_empty() {
        let n = integer.len();
        let mut grouped = String::new();
        for (i, c) in integer.chars().enumerate() {
            if i > 0 && (n - i) % 3 == 0 {
                grouped += thousands_separator;
            }
            grouped.push(c);
        }
        integer = grouped;
    }
    let separator = if fraction.is_empty() { "" } else { decimal_separator };
    format!("{prefix}{sign}{integer}{separator}{fraction}{suffix}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decimal(value: f64, decimal_count: i32) -> String {
        let none = String::new;
        let format = DecimalFormat {
            decimal_count,
            decimal_separator: ".".into(),
            thousands_separator: none(),
            prefix: none(),
            suffix: none(),
        };
        format_value(value, &format)
    }

    #[test]
    fn decimals() {
        assert_eq!(decimal(0.0, 2), "0");
        assert_eq!(decimal(12.0, 2), "12");
        assert_eq!(decimal(1.5, 2), "1.5");
        assert_eq!(decimal(1.005, 2), "1.01");
        assert_eq!(decimal(0.1 + 0.2, 2), "0.3");
        assert_eq!(decimal(0.004, 2), "0");
        assert_eq!(decimal(0.005, 2), "0.01");
        assert_eq!(decimal(0.05, 2), "0.05");
        assert_eq!(decimal(-0.001, 2), "0");
        assert_eq!(decimal(-2.25, 1), "\u{2212}2.3");
        assert_eq!(decimal(999.999, 2), "1000");
        assert_eq!(decimal(1e20, 2), "100000000000000000000");
        assert_eq!(decimal(1e-300, 2), "0");
        assert_eq!(decimal(f64::NEG_INFINITY, 2), "\u{2212}Infinity");
    }

    #[test]
    fn separators_and_affixes() {
        let f = DecimalFormat {
            decimal_count: 2,
            decimal_separator: ",".into(),
            thousands_separator: ".".into(),
            prefix: "₺".into(),
            suffix: " t".into(),
        };
        assert_eq!(format_value(1234567.891, &f), "₺1.234.567,89 t");
        assert_eq!(format_value(-999.0, &f), "₺\u{2212}999 t");
    }
}
