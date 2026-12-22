//! (stage 16 C1) Kotlin's `kotlin.time.Duration`: a span of time, made by a number's `seconds`, `milliseconds`, …
//! ([`KtNumber`](super::KtNumber)'s, Kotlin's `Int`, `Long` and `Double` extension properties: `6.seconds`,
//! `500.milliseconds`, `1.5.minutes`), read whole in a unit (`inWholeMilliseconds`), compared, added, scaled, and
//! written as Kotlin writes it (`1.5s`, `300ms`, `1m 30s`). Kept in nanoseconds as an `i64` (Kotlin's keeps
//! milliseconds past ±146 years: a span that long is [`INFINITE`](Duration::INFINITE)'s neighbour here, clamped).
//! What takes a `std::time::Duration` takes one through `From` (a negative span is zero there).

use std::fmt;
use std::ops::{Add, Div, Mul, Neg, Sub};

/// Kotlin's `kotlin.time.DurationUnit`.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum DurationUnit {
    NANOSECONDS,
    MICROSECONDS,
    MILLISECONDS,
    SECONDS,
    MINUTES,
    HOURS,
    DAYS,
}

impl DurationUnit {
    /// Its length in nanoseconds.
    const fn nanos(self) -> i64 {
        match self {
            DurationUnit::NANOSECONDS => 1,
            DurationUnit::MICROSECONDS => 1_000,
            DurationUnit::MILLISECONDS => 1_000_000,
            DurationUnit::SECONDS => 1_000_000_000,
            DurationUnit::MINUTES => 60_000_000_000,
            DurationUnit::HOURS => 3_600_000_000_000,
            DurationUnit::DAYS => 86_400_000_000_000,
        }
    }

    /// Its short name, as Kotlin's `Duration.toString` writes it.
    fn short_name(self) -> &'static str {
        match self {
            DurationUnit::NANOSECONDS => "ns",
            DurationUnit::MICROSECONDS => "us",
            DurationUnit::MILLISECONDS => "ms",
            DurationUnit::SECONDS => "s",
            DurationUnit::MINUTES => "m",
            DurationUnit::HOURS => "h",
            DurationUnit::DAYS => "d",
        }
    }
}

/// A span of time (Kotlin's `kotlin.time.Duration`): positive, zero or negative; [`INFINITE`](Duration::INFINITE)
/// and its negation are the ends.
///
/// Kotlin: `kotlin.time.Duration`
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Duration {
    nanos: i64,
}

#[allow(non_upper_case_globals)]
impl Duration {
    /// Kotlin's `Duration.ZERO`.
    pub const ZERO: Duration = Duration { nanos: 0 };
    /// Kotlin's `Duration.INFINITE`.
    pub const INFINITE: Duration = Duration { nanos: i64::MAX };

    /// `millis` milliseconds, in a constant (Rust's: Kotlin writes `2.seconds`).
    pub const fn of_millis(millis: i64) -> Duration {
        Duration { nanos: millis * 1_000_000 }
    }

    /// `value` of `unit` (Kotlin's `value.toDuration(unit)`), clamped to the infinite ends.
    pub fn of(value: f64, unit: DurationUnit) -> Duration {
        let nanos = value * unit.nanos() as f64;
        if nanos.is_nan() {
            panic!("IllegalArgumentException: Duration value cannot be NaN.");
        }
        if nanos >= i64::MAX as f64 {
            Duration::INFINITE
        } else if nanos <= -(i64::MAX as f64) {
            -Duration::INFINITE
        } else {
            Duration { nanos: nanos.round() as i64 }
        }
    }

    /// Whole `value`s of `unit`, exactly where it fits (Kotlin's `Int.toDuration(unit)`).
    pub fn of_whole(value: i64, unit: DurationUnit) -> Duration {
        match value.checked_mul(unit.nanos()) {
            Some(nanos) if nanos != i64::MIN => Duration { nanos },
            _ if value < 0 => -Duration::INFINITE,
            _ => Duration::INFINITE,
        }
    }

    /// Kotlin's `inWholeNanoseconds`.
    pub fn in_whole_nanoseconds(&self) -> i64 {
        self.nanos
    }
    /// Kotlin's `inWholeMicroseconds`.
    pub fn in_whole_microseconds(&self) -> i64 {
        self.in_whole(DurationUnit::MICROSECONDS)
    }
    /// Kotlin's `inWholeMilliseconds`.
    pub fn in_whole_milliseconds(&self) -> i64 {
        self.in_whole(DurationUnit::MILLISECONDS)
    }
    /// Kotlin's `inWholeSeconds`.
    pub fn in_whole_seconds(&self) -> i64 {
        self.in_whole(DurationUnit::SECONDS)
    }
    /// Kotlin's `inWholeMinutes`.
    pub fn in_whole_minutes(&self) -> i64 {
        self.in_whole(DurationUnit::MINUTES)
    }
    /// Kotlin's `inWholeHours`.
    pub fn in_whole_hours(&self) -> i64 {
        self.in_whole(DurationUnit::HOURS)
    }
    /// Kotlin's `inWholeDays`.
    pub fn in_whole_days(&self) -> i64 {
        self.in_whole(DurationUnit::DAYS)
    }

    fn in_whole(&self, unit: DurationUnit) -> i64 {
        if self.is_infinite() {
            return if self.nanos > 0 { i64::MAX } else { i64::MIN };
        }
        self.nanos / unit.nanos()
    }

    /// In `unit`, with its fraction (Kotlin's `toDouble(unit)`).
    pub fn to_double(&self, unit: DurationUnit) -> f64 {
        if self.is_infinite() {
            return if self.nanos > 0 { f64::INFINITY } else { f64::NEG_INFINITY };
        }
        self.nanos as f64 / unit.nanos() as f64
    }

    /// Whole `unit`s (Kotlin's `toLong(unit)`).
    pub fn to_long(&self, unit: DurationUnit) -> i64 {
        self.in_whole(unit)
    }

    /// Kotlin's `isNegative()`.
    pub fn is_negative(&self) -> bool {
        self.nanos < 0
    }
    /// Kotlin's `isPositive()`.
    pub fn is_positive(&self) -> bool {
        self.nanos > 0
    }
    /// Kotlin's `isInfinite()`.
    pub fn is_infinite(&self) -> bool {
        self.nanos == i64::MAX || self.nanos == -i64::MAX
    }
    /// Kotlin's `isFinite()`.
    pub fn is_finite(&self) -> bool {
        !self.is_infinite()
    }
    /// Kotlin's `absoluteValue`.
    pub fn absolute_value(&self) -> Duration {
        if self.nanos < 0 { -*self } else { *self }
    }

    /// Kotlin's `toString(unit, decimals)`: in `unit` with `decimals` places at most (trailing zeros dropped).
    pub fn to_string_in(&self, unit: DurationUnit, decimals: i32) -> String {
        if self.is_infinite() {
            return if self.nanos > 0 { "Infinity".into() } else { "-Infinity".into() };
        }
        format!("{}{}", trimmed(self.to_double(unit), decimals.clamp(0, 12) as usize), unit.short_name())
    }
}

/// `v` with `places` places at most, its trailing zeros (and a lone point) dropped.
fn trimmed(v: f64, places: usize) -> String {
    let text = format!("{v:.places$}");
    if text.contains('.') { text.trim_end_matches('0').trim_end_matches('.').to_string() } else { text }
}

/// Kotlin's `Duration.toString()`: `0s`; `Infinity`; days, hours, minutes and seconds as `1d 2h 3m 4.5s` (the parts
/// between the first and the last non-zero ones, the seconds with their fraction); under a second, in the largest of
/// ms, us and ns it fills (`300ms`, `1.5ms`); negative ones in parentheses after a minus (`-(1m 30s)`) where they
/// have several parts.
impl fmt::Display for Duration {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if self.nanos == 0 {
            return f.write_str("0s");
        }
        if self.is_infinite() {
            return f.write_str(if self.nanos > 0 { "Infinity" } else { "-Infinity" });
        }
        let negative = self.nanos < 0;
        let abs = self.nanos.unsigned_abs();
        let second = DurationUnit::SECONDS.nanos() as u64;
        let text = if abs < second {
            let unit = if abs >= DurationUnit::MILLISECONDS.nanos() as u64 {
                DurationUnit::MILLISECONDS
            } else if abs >= DurationUnit::MICROSECONDS.nanos() as u64 {
                DurationUnit::MICROSECONDS
            } else {
                DurationUnit::NANOSECONDS
            };
            format!("{}{}", trimmed(abs as f64 / unit.nanos() as f64, 6), unit.short_name())
        } else {
            let days = abs / DurationUnit::DAYS.nanos() as u64;
            let hours = abs / DurationUnit::HOURS.nanos() as u64 % 24;
            let minutes = abs / DurationUnit::MINUTES.nanos() as u64 % 60;
            let nanos_of_minute = abs % DurationUnit::MINUTES.nanos() as u64;
            let parts = [(days, "d"), (hours, "h"), (minutes, "m")];
            let seconds = nanos_of_minute as f64 / second as f64;
            let first = parts.iter().position(|(n, _)| *n != 0).unwrap_or(3);
            let last = if nanos_of_minute != 0 { 3 } else { parts.iter().rposition(|(n, _)| *n != 0).unwrap_or(3) };
            let mut out: Vec<String> = (first..=last.min(2)).map(|i| format!("{}{}", parts[i].0, parts[i].1)).collect();
            if last == 3 {
                out.push(format!("{}s", trimmed(seconds, 9)));
            }
            let several = out.len() > 1;
            let joined = out.join(" ");
            return if negative && several {
                write!(f, "-({joined})")
            } else if negative {
                write!(f, "-{joined}")
            } else {
                f.write_str(&joined)
            };
        };
        if negative { write!(f, "-{text}") } else { f.write_str(&text) }
    }
}

impl fmt::Debug for Duration {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl Neg for Duration {
    type Output = Duration;
    fn neg(self) -> Duration {
        Duration { nanos: -self.nanos.max(-i64::MAX) }
    }
}

impl Add for Duration {
    type Output = Duration;
    fn add(self, other: Duration) -> Duration {
        if self.is_infinite() && other.is_infinite() && self != other {
            panic!(
                "IllegalArgumentException: Summing infinite durations of different signs yields an undefined result."
            );
        }
        if self.is_infinite() {
            return self;
        }
        if other.is_infinite() {
            return other;
        }
        Duration { nanos: self.nanos.saturating_add(other.nanos).clamp(-i64::MAX, i64::MAX) }
    }
}

impl Sub for Duration {
    type Output = Duration;
    fn sub(self, other: Duration) -> Duration {
        self + -other
    }
}

impl Mul<i32> for Duration {
    type Output = Duration;
    fn mul(self, scale: i32) -> Duration {
        if self.is_infinite() {
            if scale == 0 {
                panic!("IllegalArgumentException: Multiplying infinite duration by zero yields an undefined result.");
            }
            return if scale > 0 { self } else { -self };
        }
        // (exact while it fits, clamped to the infinite ends past it)
        match self.nanos.checked_mul(scale as i64) {
            Some(n) if n != i64::MIN && n != i64::MAX => Duration { nanos: n },
            _ if (self.nanos < 0) != (scale < 0) => -Duration::INFINITE,
            _ => Duration::INFINITE,
        }
    }
}

impl Mul<f64> for Duration {
    type Output = Duration;
    fn mul(self, scale: f64) -> Duration {
        Duration::of(self.nanos as f64 * scale, DurationUnit::NANOSECONDS)
    }
}

impl Mul<Duration> for i32 {
    type Output = Duration;
    fn mul(self, d: Duration) -> Duration {
        d * self
    }
}

impl Div<i32> for Duration {
    type Output = Duration;
    fn div(self, scale: i32) -> Duration {
        Duration::of(self.nanos as f64 / scale as f64, DurationUnit::NANOSECONDS)
    }
}

impl Div<f64> for Duration {
    type Output = Duration;
    fn div(self, scale: f64) -> Duration {
        Duration::of(self.nanos as f64 / scale, DurationUnit::NANOSECONDS)
    }
}

/// How many of `other` it is (Kotlin's `Duration / Duration`).
impl Div<Duration> for Duration {
    type Output = f64;
    fn div(self, other: Duration) -> f64 {
        self.nanos as f64 / other.nanos as f64
    }
}

/// A negative span is none; the infinite one the longest there is.
impl From<Duration> for std::time::Duration {
    fn from(d: Duration) -> std::time::Duration {
        if d.nanos <= 0 {
            std::time::Duration::ZERO
        } else if d.nanos == i64::MAX {
            std::time::Duration::MAX
        } else {
            std::time::Duration::from_nanos(d.nanos as u64)
        }
    }
}

impl From<std::time::Duration> for Duration {
    fn from(d: std::time::Duration) -> Duration {
        Duration { nanos: d.as_nanos().min(i64::MAX as u128) as i64 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: i64) -> Duration {
        Duration::of_whole(n, DurationUnit::MILLISECONDS)
    }

    #[test]
    fn durations_are_written_and_reckoned_as_kotlins() {
        assert_eq!(Duration::ZERO.to_string(), "0s");
        assert_eq!(ms(300).to_string(), "300ms");
        assert_eq!(ms(1500).to_string(), "1.5s");
        assert_eq!(ms(90_000).to_string(), "1m 30s");
        assert_eq!(Duration::of_whole(1, DurationUnit::HOURS).to_string(), "1h");
        assert_eq!(Duration::of(1.5, DurationUnit::MILLISECONDS).to_string(), "1.5ms");
        assert_eq!((-ms(90_000)).to_string(), "-(1m 30s)");
        assert_eq!((-ms(5)).to_string(), "-5ms");
        assert_eq!(Duration::INFINITE.to_string(), "Infinity");
        assert_eq!(Duration::of_whole(2, DurationUnit::DAYS).to_string(), "2d");
        assert_eq!((Duration::of_whole(1, DurationUnit::DAYS) + ms(1000)).to_string(), "1d 0h 0m 1s");
        assert_eq!(ms(6000).in_whole_seconds(), 6);
        assert_eq!((ms(6000) * 2).in_whole_milliseconds(), 12_000);
        assert_eq!(ms(1500) / ms(500), 3.0);
        assert!(ms(1) < ms(2) && (-ms(1)).is_negative() && ms(3).is_positive());
        assert_eq!(std::time::Duration::from(ms(250)), std::time::Duration::from_millis(250));
        assert_eq!(std::time::Duration::from(-ms(250)), std::time::Duration::ZERO);
        assert_eq!(ms(1500).to_string_in(DurationUnit::SECONDS, 2), "1.5s");
    }
}
