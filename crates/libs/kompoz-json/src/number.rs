//! A primitive's content read as a number, as kotlinx and Kotlin read it: `long` exactly (kotlinx's lexer's numeric
//! literal: an integer, an exponent allowed where the value stays one), `double` and `float` as Kotlin's
//! `String.toDouble()` (Java's `Double.parseDouble`: `NaN`, `Infinity`, a sign, a type suffix).

/// `text` as a `Long`: `-`, digits, an exponent (`1e3`, `25E-1` isn't one: not an integer); none where it isn't an
/// integer, or is outside `Long`'s range.
pub(crate) fn parse_long(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    let mut at = 0;
    let negative = b.first() == Some(&b'-');
    if negative {
        at += 1;
    }
    let start = at;
    let mut mantissa: i128 = 0;
    while let Some(d) = b.get(at).filter(|c| c.is_ascii_digit()) {
        mantissa = mantissa.checked_mul(10)?.checked_add(i128::from(d - b'0'))?;
        // (past i64 by far: whatever the exponent, out of range, or a fraction left over)
        if mantissa > i128::from(u64::MAX) * 1_000_000_000_000_000 {
            return None;
        }
        at += 1;
    }
    if at == start {
        return None;
    }
    let mut exponent: i64 = 0;
    if matches!(b.get(at), Some(b'e' | b'E')) {
        at += 1;
        let negative_exponent = match b.get(at) {
            Some(b'-') => {
                at += 1;
                true
            }
            Some(b'+') => {
                at += 1;
                false
            }
            _ => false,
        };
        let digits = at;
        while let Some(d) = b.get(at).filter(|c| c.is_ascii_digit()) {
            exponent = exponent.saturating_mul(10).saturating_add(i64::from(d - b'0'));
            at += 1;
        }
        if at == digits {
            return None;
        }
        if negative_exponent {
            exponent = -exponent;
        }
    }
    if at != b.len() {
        return None;
    }
    let mut value = mantissa;
    if exponent > 0 {
        for _ in 0..exponent {
            if value == 0 {
                break;
            }
            value = value.checked_mul(10)?;
            if value > i128::from(i64::MAX) + 1 {
                return None;
            }
        }
    } else {
        for _ in 0..exponent.unsigned_abs() {
            if value == 0 {
                break;
            }
            if value % 10 != 0 {
                return None;
            }
            value /= 10;
        }
    }
    let value = if negative { -value } else { value };
    i64::try_from(value).ok()
}

/// Whether `text` (trimmed) is a number Java's `Double.parseDouble` reads, and its form Rust's parser reads: a sign,
/// `NaN`, `Infinity`, or decimal digits with a point and an exponent, a type suffix (`f`, `d`) left off.
fn java_decimal(text: &str) -> Option<String> {
    // (Java trims what is at most a space: control characters too)
    let t = text.trim_matches(|c: char| c <= ' ');
    let (sign, rest) = match t.as_bytes().first() {
        Some(b'-') => ("-", &t[1..]),
        Some(b'+') => ("", &t[1..]),
        _ => ("", t),
    };
    if rest == "NaN" {
        return Some("NaN".into());
    }
    if rest == "Infinity" {
        return Some(format!("{sign}inf"));
    }
    let rest = rest.strip_suffix(['f', 'F', 'd', 'D']).unwrap_or(rest);
    let b = rest.as_bytes();
    let mut at = 0;
    let int_digits = b.iter().take_while(|c| c.is_ascii_digit()).count();
    at += int_digits;
    let mut frac_digits = 0;
    if b.get(at) == Some(&b'.') {
        at += 1;
        frac_digits = b[at..].iter().take_while(|c| c.is_ascii_digit()).count();
        at += frac_digits;
    }
    if int_digits + frac_digits == 0 {
        return None;
    }
    if matches!(b.get(at), Some(b'e' | b'E')) {
        at += 1;
        if matches!(b.get(at), Some(b'+' | b'-')) {
            at += 1;
        }
        let exp_digits = b[at..].iter().take_while(|c| c.is_ascii_digit()).count();
        if exp_digits == 0 {
            return None;
        }
        at += exp_digits;
    }
    (at == b.len()).then(|| format!("{sign}{rest}"))
}

/// `text` as a `Double` (Kotlin's `toDouble()`), or none.
pub(crate) fn parse_double(text: &str) -> Option<f64> {
    java_decimal(text)?.parse().ok()
}

/// `text` as a `Float` (Kotlin's `toFloat()`), or none.
pub(crate) fn parse_float(text: &str) -> Option<f32> {
    java_decimal(text)?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn longs_are_read_exactly_as_kotlinx_reads_them() {
        assert_eq!(parse_long("0"), Some(0));
        assert_eq!(parse_long("-12"), Some(-12));
        assert_eq!(parse_long("9223372036854775807"), Some(i64::MAX));
        assert_eq!(parse_long("-9223372036854775808"), Some(i64::MIN));
        assert_eq!(parse_long("9223372036854775808"), None);
        assert_eq!(parse_long("1e3"), Some(1000));
        assert_eq!(parse_long("25E-1"), None);
        assert_eq!(parse_long("2500e-2"), Some(25));
        assert_eq!(parse_long("0e999999999999"), Some(0));
        assert_eq!(parse_long("1e19"), None);
        assert_eq!(parse_long("99999999999999999999999999999999999999999999"), None);
        for bad in ["", "-", "1.0", "1e", "1e+", "+1", " 1", "0x10", "true", "1-"] {
            assert_eq!(parse_long(bad), None, "{bad}");
        }
    }

    #[test]
    fn doubles_are_read_as_kotlin_reads_them() {
        assert_eq!(parse_double("1.5"), Some(1.5));
        assert_eq!(parse_double("-2e3"), Some(-2000.0));
        assert_eq!(parse_double(" 7 "), Some(7.0));
        assert_eq!(parse_double("1."), Some(1.0));
        assert_eq!(parse_double(".5"), Some(0.5));
        assert_eq!(parse_double("3f"), Some(3.0));
        assert_eq!(parse_double("+4"), Some(4.0));
        assert_eq!(parse_double("-Infinity"), Some(f64::NEG_INFINITY));
        assert!(parse_double("NaN").is_some_and(f64::is_nan));
        for bad in ["", ".", "e3", "inf", "nan", "infinity", "1e", "0x1p3", "true", "1,5"] {
            assert_eq!(parse_double(bad), None, "{bad}");
        }
        assert_eq!(parse_float("0.1"), Some(0.1_f32));
    }
}
