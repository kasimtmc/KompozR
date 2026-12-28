//! A floating-point number's JSON text in the typed path: the shortest digits that read back as the same number,
//! laid out as serde_json writes them (`1.0`, `0.1`, `123456.0`, `1e+20`, `1.5e-7`), so that a `@Serializable`
//! value's text is byte for byte what serde_json writes for the same Rust value. serde_json formats with `zmij`
//! (1.0.15x); before it, with `ryu`, whose text differs only in a positive exponent's sign (`1e20`): the same
//! numbers, plain or not at the same places, each read back by either. An element's number made from a `Double`
//! (`JsonPrimitive(1e20)`) is written as Kotlin writes it instead (`1.0E20`): see the crate's docs.

/// `v`'s text (`v` finite): a `Double` plain while its first digit's exponent is within −5…15.
pub(crate) fn f64_text(v: f64) -> String {
    debug_assert!(v.is_finite());
    let (negative, digits, exponent) = shortest(v);
    layout(negative, &digits, exponent, 16, -5)
}

/// `v`'s text (`v` finite): a `Float`'s own shortest digits, plain while its first digit's exponent is within
/// −6…12.
pub(crate) fn f32_text(v: f32) -> String {
    debug_assert!(v.is_finite());
    let (negative, digits, exponent) = shortest(v);
    layout(negative, &digits, exponent, 13, -6)
}

/// A scientific text's sign, digits (no point) and exponent: `-1.2345e3` → `(true, "12345", 3)`.
fn split(sci: &str) -> (bool, String, i32) {
    let (negative, sci) = match sci.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, sci),
    };
    let (mantissa, exponent) = sci.split_once('e').unwrap_or((sci, "0"));
    let digits = mantissa.chars().filter(char::is_ascii_digit).collect();
    (negative, digits, exponent.parse().unwrap_or(0))
}

/// `v`'s shortest digits that read back as `v` (Rust's `{:e}`), and where two of that length are as near to `v`
/// (`v` exactly halfway: 2127524128142182.25 between …182.2 and …182.3), the even one, as serde_json's formatter
/// breaks the tie (Rust's gives the other).
fn shortest<F>(v: F) -> (bool, String, i32)
where
    F: Copy + PartialEq + std::fmt::LowerExp + std::str::FromStr,
{
    let (negative, digits, exponent) = split(&format!("{v:e}"));
    let n = digits.len();
    // (a tie: `v`'s exact digits are the n first, a 5 and zeros; its digits rounded to n + 1 end in 5 first)
    if !format!("{v:.n$e}").split('e').next().is_some_and(|m| m.ends_with('5')) {
        return (negative, digits, exponent);
    }
    // (an `f64`'s exact decimal has at most 767 significant digits)
    let (_, exact, exact_exponent) = split(&format!("{v:.800e}"));
    let (head, tail) = exact.split_at(n);
    if !(tail.starts_with('5') && tail[1..].bytes().all(|d| d == b'0')) {
        return (negative, digits, exponent);
    }
    let last = head.as_bytes()[n - 1] - b'0';
    let (even, even_exponent) = if last.is_multiple_of(2) {
        (head.to_string(), exact_exponent)
    } else {
        // (the one above: the last digit up, a carry through the nines)
        let mut up: Vec<u8> = head.bytes().collect();
        let mut i = n;
        loop {
            if i == 0 {
                up.insert(0, b'1');
                up.pop();
                break;
            }
            i -= 1;
            if up[i] == b'9' {
                up[i] = b'0';
            } else {
                up[i] += 1;
                break;
            }
        }
        let carried = up[0] == b'1' && head.as_bytes()[0] == b'9';
        (String::from_utf8(up).unwrap_or_default(), exact_exponent + i32::from(carried))
    };
    let even = even.trim_end_matches('0').to_string();
    let even = if even.is_empty() { "0".to_string() } else { even };
    let text = format!("{}{}.{}e{even_exponent}", if negative { "-" } else { "" }, &even[..1], &even[1..]);
    match text.parse::<F>() {
        Ok(back) if back == v => (negative, even, even_exponent),
        _ => (negative, digits, exponent),
    }
}

/// Shortest digits laid out as serde_json's formatter does:
/// `digits × 10^k`, `kk = length + k` the place of the point; plain where `0 ≤ k` and `kk ≤ max` (`1234e7` →
/// `12340000000.0`), or `0 < kk ≤ max` (`12.34`), or `min < kk ≤ 0` (`0.001234`); else scientific, the exponent
/// signed (`1e+30`, `1.234e+33`, `1e-7`).
fn layout(negative: bool, digits: &str, exponent: i32, max: i32, min: i32) -> String {
    let mut out = String::with_capacity(digits.len() + 8);
    if negative {
        out.push('-');
    }
    if digits.bytes().all(|d| d == b'0') {
        out.push_str("0.0");
        return out;
    }
    let length = digits.len() as i32;
    let kk = exponent + 1;
    let k = kk - length;
    if 0 <= k && kk <= max {
        out.push_str(digits);
        out.extend(std::iter::repeat_n('0', k as usize));
        out.push_str(".0");
    } else if 0 < kk && kk <= max {
        out.push_str(&digits[..kk as usize]);
        out.push('.');
        out.push_str(&digits[kk as usize..]);
    } else if min < kk && kk <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', (-kk) as usize));
        out.push_str(digits);
    } else {
        out.push_str(&digits[..1]);
        if length > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        if kk > 0 {
            out.push('+');
        }
        out.push_str(&(kk - 1).to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles_are_laid_out_as_serde_json_lays_them_out() {
        for (v, text) in [
            (0.0, "0.0"),
            (-0.0, "-0.0"),
            (1.0, "1.0"),
            (-1.5, "-1.5"),
            (0.1, "0.1"),
            (100.0, "100.0"),
            (123456.789, "123456.789"),
            (1e15, "1000000000000000.0"),
            (1e16, "1e+16"),
            (1.5e16, "1.5e+16"),
            (1234567890123456.7, "1234567890123456.8"),
            (2_127_524_128_142_182.0 + 0.25, "2127524128142182.2"),
            (0.0001, "0.0001"),
            (0.00001, "0.00001"),
            (0.000001, "1e-6"),
            (1.5e-7, "1.5e-7"),
            (1e20, "1e+20"),
            (5e-324, "5e-324"),
            (f64::MAX, "1.7976931348623157e+308"),
        ] {
            assert_eq!(f64_text(v), text, "{v:e}");
        }
    }

    #[test]
    fn floats_are_laid_out_as_serde_json_lays_them_out() {
        for (v, text) in [
            (0.1_f32, "0.1"),
            (1.0, "1.0"),
            (1e12, "1000000000000.0"),
            (1e13, "1e+13"),
            (0.00001, "0.00001"),
            (0.000001, "0.000001"),
            (1e-7, "1e-7"),
            (f32::MAX, "3.4028235e+38"),
        ] {
            assert_eq!(f32_text(v), text, "{v:e}");
        }
    }
}
