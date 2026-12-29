//! Dates of cookies: Ktor's `GMTDate` (`io.ktor.util.date`: a moment in UTC with its calendar fields) and RFC 6265's
//! lenient cookie-date grammar (§5.1.1), what a `Set-Cookie`'s `Expires` is read with: the tokens of a date found
//! wherever they are among delimiters (`Wed, 09 Jun 2021 10:18:14 GMT`, `Wed, 09-Jun-21 10:18:14 GMT`, `Jun 9
//! 10:18:14 2021` alike), two-digit years in 1970–2069.

use std::cmp::Ordering;
use std::fmt;

/// A day of the week (Ktor's `WeekDay`): its value is its three-letter name.
///
/// Kotlin: `WeekDay`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WeekDay {
    MONDAY,
    TUESDAY,
    WEDNESDAY,
    THURSDAY,
    FRIDAY,
    SATURDAY,
    SUNDAY,
}

impl WeekDay {
    const ALL: [WeekDay; 7] = [
        WeekDay::MONDAY,
        WeekDay::TUESDAY,
        WeekDay::WEDNESDAY,
        WeekDay::THURSDAY,
        WeekDay::FRIDAY,
        WeekDay::SATURDAY,
        WeekDay::SUNDAY,
    ];

    /// Its three-letter name, as an HTTP date writes it (Ktor's `value`: `Mon`).
    pub fn value(self) -> &'static str {
        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][self as usize]
    }

    /// The day of `ordinal` (0 for Monday; Ktor's `WeekDay.from(ordinal)`).
    pub fn from_ordinal(ordinal: usize) -> WeekDay {
        WeekDay::ALL[ordinal % 7]
    }
}

/// A month (Ktor's `Month`): its value is its three-letter name.
///
/// Kotlin: `Month`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Month {
    JANUARY,
    FEBRUARY,
    MARCH,
    APRIL,
    MAY,
    JUNE,
    JULY,
    AUGUST,
    SEPTEMBER,
    OCTOBER,
    NOVEMBER,
    DECEMBER,
}

impl Month {
    const ALL: [Month; 12] = [
        Month::JANUARY,
        Month::FEBRUARY,
        Month::MARCH,
        Month::APRIL,
        Month::MAY,
        Month::JUNE,
        Month::JULY,
        Month::AUGUST,
        Month::SEPTEMBER,
        Month::OCTOBER,
        Month::NOVEMBER,
        Month::DECEMBER,
    ];

    /// Its three-letter name, as an HTTP date writes it (Ktor's `value`: `Jan`).
    pub fn value(self) -> &'static str {
        ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][self as usize]
    }

    /// The month of `ordinal` (0 for January; Ktor's `Month.from(ordinal)`).
    pub fn from_ordinal(ordinal: usize) -> Month {
        Month::ALL[ordinal % 12]
    }

    /// The month whose three-letter name `value` is, any case (Ktor's `Month.from(value)`).
    pub fn from_value(value: &str) -> Option<Month> {
        Month::ALL.into_iter().find(|m| m.value().eq_ignore_ascii_case(value))
    }
}

/// A moment in UTC with its calendar's fields (Ktor's `GMTDate`), milliseconds since the Unix epoch its
/// `timestamp`. Ordered by it.
///
/// Kotlin: `GMTDate(timestamp: Long? = null)`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GMTDate {
    pub seconds: u8,
    pub minutes: u8,
    pub hours: u8,
    pub day_of_week: WeekDay,
    pub day_of_month: u8,
    /// The day of the year, from 1.
    pub day_of_year: u16,
    pub month: Month,
    pub year: i32,
    /// Milliseconds since 1970-01-01T00:00Z.
    pub timestamp: i64,
}

/// Days since 1970-01-01 of a date of the proleptic Gregorian calendar (Howard Hinnant's `days_from_civil`).
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let m = i64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date of a day since 1970-01-01: its year, month (1–12) and day (Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

fn is_leap(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl GMTDate {
    /// The moment `timestamp` milliseconds after the Unix epoch, now where none is given (Ktor's
    /// `GMTDate(timestamp)`).
    pub fn new(timestamp: Option<i64>) -> GMTDate {
        GMTDate::of_timestamp(timestamp.unwrap_or_else(kompoz_runtime::clock::current_time_millis))
    }

    /// The moment `timestamp` milliseconds after the Unix epoch.
    pub fn of_timestamp(timestamp: i64) -> GMTDate {
        let days = timestamp.div_euclid(86_400_000);
        let in_day = timestamp.rem_euclid(86_400_000) / 1000;
        let (year, month, day) = civil_from_days(days);
        let day_of_year = (days - days_from_civil(year, 1, 1) + 1) as u16;
        GMTDate {
            seconds: (in_day % 60) as u8,
            minutes: (in_day / 60 % 60) as u8,
            hours: (in_day / 3600) as u8,
            // (1970-01-01 was a Thursday)
            day_of_week: WeekDay::from_ordinal((days + 3).rem_euclid(7) as usize),
            day_of_month: day as u8,
            day_of_year,
            month: Month::from_ordinal(month as usize - 1),
            year: year as i32,
            timestamp,
        }
    }

    /// The moment of a date and time in UTC (Ktor's `GMTDate(seconds, minutes, hours, dayOfMonth, month, year)`);
    /// none where it isn't one (a 30 February, an hour 24).
    pub fn of(seconds: u8, minutes: u8, hours: u8, day_of_month: u8, month: Month, year: i32) -> Option<GMTDate> {
        let m = month as u32 + 1;
        if seconds > 59
            || minutes > 59
            || hours > 23
            || day_of_month == 0
            || u32::from(day_of_month) > days_in_month(i64::from(year), m)
        {
            return None;
        }
        let days = days_from_civil(i64::from(year), m, u32::from(day_of_month));
        let seconds = days * 86_400 + i64::from(hours) * 3600 + i64::from(minutes) * 60 + i64::from(seconds);
        Some(GMTDate::of_timestamp(seconds.checked_mul(1000)?))
    }

    /// As an HTTP date (RFC 9110's IMF-fixdate; Ktor's `toHttpDate()`): `Sun, 06 Nov 1994 08:49:37 GMT`.
    pub fn to_http_date(&self) -> String {
        format!(
            "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
            self.day_of_week.value(),
            self.day_of_month,
            self.month.value(),
            self.year,
            self.hours,
            self.minutes,
            self.seconds
        )
    }
}

impl PartialOrd for GMTDate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for GMTDate {
    fn cmp(&self, other: &Self) -> Ordering {
        self.timestamp.cmp(&other.timestamp)
    }
}

impl fmt::Display for GMTDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_http_date())
    }
}

/// RFC 6265's delimiter of a cookie-date's tokens.
fn is_delimiter(c: u8) -> bool {
    c == 0x09
        || (0x20..=0x2F).contains(&c)
        || (0x3B..=0x40).contains(&c)
        || (0x5B..=0x60).contains(&c)
        || (0x7B..=0x7E).contains(&c)
}

/// `1*max DIGIT` at the start of `token` followed by nothing or a non-digit (and anything): the number and where it
/// ended.
fn leading_digits(token: &[u8], min: usize, max: usize) -> Option<(u32, usize)> {
    let n = token.iter().take_while(|c| c.is_ascii_digit()).count();
    if n < min || n > max {
        return None;
    }
    let v = token[..n].iter().fold(0u32, |a, c| a * 10 + u32::from(c - b'0'));
    Some((v, n))
}

/// `hms-time` (`1*2DIGIT ":" 1*2DIGIT ":" 1*2DIGIT`, then nothing or a non-digit and anything).
fn time_of(token: &[u8]) -> Option<(u32, u32, u32)> {
    let (h, a) = leading_digits(token, 1, 2)?;
    let rest = token[a..].strip_prefix(b":")?;
    let (m, b) = leading_digits(rest, 1, 2)?;
    let rest = rest[b..].strip_prefix(b":")?;
    let (s, _) = leading_digits(rest, 1, 2)?;
    Some((h, m, s))
}

/// A `Set-Cookie`'s date read by RFC 6265 §5.1.1's algorithm: none where it isn't one.
pub fn parse_cookie_date(text: &str) -> Option<GMTDate> {
    let bytes = text.as_bytes();
    let (mut time, mut day, mut month, mut year) = (None, None, None, None);
    for token in bytes.split(|c| is_delimiter(*c)).filter(|t| !t.is_empty()) {
        if time.is_none()
            && let Some(t) = time_of(token)
        {
            time = Some(t);
        } else if day.is_none()
            && let Some((d, _)) = leading_digits(token, 1, 2)
        {
            day = Some(d);
        } else if month.is_none()
            && token.len() >= 3
            && let Some(m) = std::str::from_utf8(&token[..3]).ok().and_then(Month::from_value)
        {
            month = Some(m);
        } else if year.is_none()
            && let Some((y, _)) = leading_digits(token, 2, 4)
        {
            year = Some(y);
        }
    }
    let (h, mi, s) = time?;
    let mut year = year? as i32;
    if (70..=99).contains(&year) {
        year += 1900;
    } else if (0..=69).contains(&year) {
        year += 2000;
    }
    let day = day?;
    if !(1..=31).contains(&day) || year < 1601 || h > 23 || mi > 59 || s > 59 {
        return None;
    }
    GMTDate::of(s as u8, mi as u8, h as u8, day as u8, month?, year)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_and_their_fields() {
        let d = GMTDate::of_timestamp(784_111_777_000);
        assert_eq!(d.to_http_date(), "Sun, 06 Nov 1994 08:49:37 GMT");
        assert_eq!((d.day_of_week, d.day_of_year, d.month, d.year), (WeekDay::SUNDAY, 310, Month::NOVEMBER, 1994));
        assert_eq!(GMTDate::of(37, 49, 8, 6, Month::NOVEMBER, 1994), Some(d));
        assert_eq!(GMTDate::of_timestamp(0).to_http_date(), "Thu, 01 Jan 1970 00:00:00 GMT");
        assert_eq!(GMTDate::of_timestamp(-1000).to_http_date(), "Wed, 31 Dec 1969 23:59:59 GMT");
        assert_eq!(GMTDate::of(0, 0, 0, 29, Month::FEBRUARY, 2024).unwrap().day_of_year, 60);
        assert_eq!(GMTDate::of(0, 0, 0, 29, Month::FEBRUARY, 2023), None);
        assert_eq!(GMTDate::of(0, 0, 24, 1, Month::JANUARY, 2023), None);
    }

    #[test]
    fn rfc_6265_lenient_dates() {
        let at = |t: &str| parse_cookie_date(t).map(|d| d.to_http_date());
        let want = Some("Wed, 09 Jun 2021 10:18:14 GMT".to_string());
        // (IMF-fixdate, RFC 850's, asctime's, and what servers write besides)
        assert_eq!(at("Wed, 09 Jun 2021 10:18:14 GMT"), want);
        assert_eq!(at("Wednesday, 09-Jun-21 10:18:14 GMT"), want);
        assert_eq!(at("Wed Jun  9 10:18:14 2021"), want);
        assert_eq!(at("Wed, 09-Jun-2021 10:18:14 GMT"), want);
        assert_eq!(at("09 june 2021 10:18:14"), want);
        assert_eq!(at("Wed, 9 Jun 2021 10:18:14 UTC+0000"), want);
        assert_eq!(at("Thu, 01 Jan 70 00:00:01 GMT").as_deref(), Some("Thu, 01 Jan 1970 00:00:01 GMT"));
        assert_eq!(at("Fri, 01 Jan 69 00:00:00 GMT").as_deref(), Some("Tue, 01 Jan 2069 00:00:00 GMT"));
        // (a part missing or out of its range: no date)
        assert_eq!(at("Wed, 09 Jun 2021"), None);
        assert_eq!(at("Wed, 32 Jun 2021 10:18:14 GMT"), None);
        assert_eq!(at("Wed, 09 Jun 1600 10:18:14 GMT"), None);
        assert_eq!(at("Wed, 09 Jun 2021 24:18:14 GMT"), None);
        assert_eq!(at("Wed, 31 Jun 2021 10:18:14 GMT"), None);
        assert_eq!(at("Wed, 09 Foo 2021 10:18:14 GMT"), None);
        assert_eq!(at(""), None);
    }
}
