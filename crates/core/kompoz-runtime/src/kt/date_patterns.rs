//! A locale's date and time patterns from CLDR through ICU4X, in Java's pattern letters: the ones of
//! `java.text.DateFormat`'s styles (`SHORT` … `FULL`: CLDR's date and time lengths, joined by its date-time glue) and
//! the best pattern for a skeleton (ICU's `DateTimePatternGenerator.getBestPattern`: `"yMMMd"` → `"MMM d, y"`), what
//! Android's `DateFormat.getBestDateTimePattern` and `DateUtils` go by.

use icu_calendar::Date as IcuDate;
use icu_calendar::cal::Gregorian;
use icu_datetime::fieldsets::builder::{DateFields, FieldSetBuilder, ZoneStyle};
use icu_datetime::fieldsets::enums::CompositeFieldSet;
use icu_datetime::input::{DateTime, Time, TimeZone as IcuZone, UtcOffset, ZonedDateTime};
use icu_datetime::options::{Length, TimePrecision, YearStyle};
use icu_datetime::{DateTimeFormatterPreferences, FixedCalendarDateTimeFormatter};
use icu_locale_core::Locale as IcuLocale;
use icu_locale_core::preferences::extensions::unicode::keywords::HourCycle;
use writeable::Writeable;

/// `java.text.DateFormat`'s styles (`MEDIUM`, 2, is any other).
pub(crate) const FULL: i32 = 0;
pub(crate) const LONG: i32 = 1;
pub(crate) const SHORT: i32 = 3;

/// The pattern of `java.text.DateFormat`'s styles in `locale` (Java's `getDateTimeInstance(dateStyle, timeStyle)`'s,
/// none for a part not shown): CLDR's date of the date style (`SHORT` `d.MM.y`, `MEDIUM` `d MMM y`, `LONG` `d MMMM
/// y`, `FULL` with the weekday), its time of the time style (`SHORT` to the minute, `MEDIUM` to the second, `LONG`
/// with the zone's short name, `FULL` its long one), joined as the locale joins a date and a time of the date's
/// length. `hour_24`, the user's 12/24-hour choice where the system has one, sets the `SHORT` and `MEDIUM` times'
/// clock (Android's `DateFormat.is24Hour`: `LONG` and `FULL` keep the locale's). A style that isn't one is `MEDIUM`'s.
pub(crate) fn style_pattern(
    date_style: Option<i32>,
    time_style: Option<i32>,
    locale: &IcuLocale,
    hour_24: Option<bool>,
) -> String {
    let mut builder = FieldSetBuilder::new();
    let mut hour_cycle = None;
    if let Some(style) = date_style {
        let (fields, length) = match style {
            FULL => (DateFields::YMDE, Length::Long),
            LONG => (DateFields::YMD, Length::Long),
            SHORT => (DateFields::YMD, Length::Short),
            _ => (DateFields::YMD, Length::Medium),
        };
        builder.date_fields = Some(fields);
        builder.length = Some(length);
    }
    if let Some(style) = time_style {
        let (precision, zone) = match style {
            FULL => (TimePrecision::Second, Some(ZoneStyle::SpecificLong)),
            LONG => (TimePrecision::Second, Some(ZoneStyle::SpecificShort)),
            SHORT => (TimePrecision::Minute, None),
            _ => (TimePrecision::Second, None),
        };
        builder.time_precision = Some(precision);
        builder.zone_style = zone;
        if zone.is_none() {
            hour_cycle = hour_24.map(|h24| if h24 { HourCycle::H23 } else { HourCycle::H12 });
        }
        if date_style.is_none() {
            // (a time's length changes nothing of it but how it is joined)
            builder.length = Some(Length::Medium);
        }
    }
    pattern_of(builder, locale, hour_cycle).unwrap_or_else(|| fallback_pattern(date_style, time_style))
}

/// The best pattern for a skeleton in `locale` (ICU's `DateTimePatternGenerator.getBestPattern`, Android's
/// `DateFormat.getBestDateTimePattern`): its fields in the locale's order, with its separators and words, at the
/// widths the skeleton asks — `y` the year, `M`/`L` the month (1–2 a number, 3 abbreviated, 4 its full name, 5
/// narrow), `d` the day, `E`/`c` the weekday (3 abbreviated, 4 full), `j` the hour by the locale's clock, `h`/`K` by a
/// 12-hour one, `H`/`k` by a 24-hour one, `m` minutes, `s` seconds, `z`/`v` the zone's name (4: its long name). A
/// skeleton of other fields (`G`, `w`, `Q` …) is its fields as a pattern.
pub(crate) fn best_pattern(skeleton: &str, locale: &IcuLocale) -> String {
    let fields = Skeleton::parse(skeleton);
    let Some((builder, hour_cycle)) = fields.builder() else { return skeleton_as_pattern(skeleton) };
    pattern_of(builder, locale, hour_cycle).unwrap_or_else(|| skeleton_as_pattern(skeleton))
}

/// What a skeleton asks for: each field's widest count.
#[derive(Default, Debug)]
struct Skeleton {
    year: usize,
    month: usize,
    day: usize,
    weekday: usize,
    /// `j`, `h`/`K`, `H`/`k`.
    hour: Option<char>,
    minute: bool,
    second: bool,
    zone: usize,
    /// A field ICU4X's field sets have no place for.
    other: bool,
}

impl Skeleton {
    fn parse(skeleton: &str) -> Skeleton {
        let mut s = Skeleton::default();
        let mut chars = skeleton.chars().peekable();
        while let Some(c) = chars.next() {
            let mut count = 1;
            while chars.peek() == Some(&c) {
                chars.next();
                count += 1;
            }
            match c {
                'y' | 'Y' | 'u' | 'r' | 'U' => s.year = s.year.max(count),
                'M' | 'L' => s.month = s.month.max(count),
                'd' => s.day = s.day.max(count),
                'E' | 'c' | 'e' => s.weekday = s.weekday.max(count),
                'j' | 'J' | 'C' => s.hour = s.hour.or(Some('j')),
                'h' | 'K' => s.hour = Some('h'),
                'H' | 'k' => s.hour = Some('H'),
                'a' | 'b' | 'B' => {}
                'm' => s.minute = true,
                's' => s.second = true,
                'z' | 'v' | 'V' | 'O' => s.zone = s.zone.max(count),
                c if c.is_ascii_alphabetic() => s.other = true,
                _ => {}
            }
        }
        s
    }

    /// ICU4X's field set for it, and the clock its hours ask for; none for fields ICU4X can't set together.
    fn builder(&self) -> Option<(FieldSetBuilder, Option<HourCycle>)> {
        if self.other {
            return None;
        }
        let mut builder = FieldSetBuilder::new();
        let (y, m, d, e) = (self.year > 0, self.month > 0, self.day > 0, self.weekday > 0);
        builder.date_fields = match (y, m, d, e) {
            (false, false, false, false) => None,
            (true, _, true, true) => Some(DateFields::YMDE),
            (true, _, true, false) => Some(DateFields::YMD),
            (false, _, true, true) => Some(if m { DateFields::MDE } else { DateFields::DE }),
            (false, true, true, false) => Some(DateFields::MD),
            (false, false, true, false) => Some(DateFields::D),
            (true, true, false, _) => Some(DateFields::YM),
            (true, false, false, _) => Some(DateFields::Y),
            (false, true, false, _) => Some(DateFields::M),
            (false, false, false, true) => Some(DateFields::E),
        };
        // The month's (else the weekday's) width is the length: numeric short, abbreviated medium, full long.
        let width = if m { self.month } else { self.weekday };
        builder.length = Some(match width {
            0..=2 if m => Length::Short,
            4 => Length::Long,
            _ => Length::Medium,
        });
        if !m && e && self.weekday == 4 {
            builder.length = Some(Length::Long);
        }
        // `yy` is a two-digit year, any other count the full one (ICU4X's short dates would cut it: `M/d/yy`).
        if y && self.year != 2 {
            builder.year_style = Some(YearStyle::Full);
        }
        builder.time_precision = match (self.hour.is_some(), self.minute, self.second) {
            (_, _, true) => Some(TimePrecision::Second),
            (_, true, false) => Some(TimePrecision::Minute),
            (true, false, false) => Some(TimePrecision::Hour),
            (false, false, false) => None,
        };
        if self.zone > 0 {
            builder.zone_style = Some(if self.zone >= 4 { ZoneStyle::SpecificLong } else { ZoneStyle::SpecificShort });
        }
        let hour_cycle = match self.hour {
            Some('h') => Some(HourCycle::H12),
            Some('H') => Some(HourCycle::H23),
            _ => None,
        };
        if builder.date_fields.is_none() && builder.time_precision.is_none() && builder.zone_style.is_none() {
            return None;
        }
        Some((builder, hour_cycle))
    }
}

/// ICU4X's pattern of a field set in a locale, in Java's letters.
fn pattern_of(builder: FieldSetBuilder, locale: &IcuLocale, hour_cycle: Option<HourCycle>) -> Option<String> {
    let field_set: CompositeFieldSet = builder.build_composite().ok()?;
    let mut prefs: DateTimeFormatterPreferences = locale.into();
    if hour_cycle.is_some() {
        prefs.hour_cycle = hour_cycle;
    }
    let formatter = FixedCalendarDateTimeFormatter::<Gregorian, CompositeFieldSet>::try_new(prefs, field_set).ok()?;
    // (any instant: its pattern is what is asked; a zone the data names, at noon in a month without daylight time)
    let date = IcuDate::try_new_gregorian(2026, 1, 15).ok()?;
    let time = Time::try_new(13, 0, 0, 0).ok()?;
    let zone = IcuZone::from_iana_id("America/New_York")
        .with_offset(UtcOffset::try_from_seconds(-5 * 3600).ok())
        .at_date_time(DateTime { date, time });
    let input = ZonedDateTime { date, time, zone };
    let pattern = formatter.format(&input).pattern().write_to_string().into_owned();
    Some(java_pattern(&pattern))
}

/// A CLDR pattern in Java's letters (as the JDK converts CLDR's for `java.text`): flexible day periods (`B`, `b`) are
/// AM/PM (`a`), the local and standalone weekdays (`e`, `c`) `E` (or `u` as a number), generic and other zone names
/// (`v`, `V`, `O`) `z`, `x` `X`, related and cyclic years (`r`, `U`) `y`.
pub(crate) fn java_pattern(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len());
    let mut chars = pattern.chars().peekable();
    let mut quoted = false;
    while let Some(c) = chars.next() {
        if c == '\'' {
            quoted = !quoted;
            out.push(c);
            continue;
        }
        if quoted || !c.is_ascii_alphabetic() {
            out.push(c);
            continue;
        }
        let mut count = 1;
        while chars.peek() == Some(&c) {
            chars.next();
            count += 1;
        }
        let (letter, count) = match c {
            'B' | 'b' => ('a', 1),
            'e' | 'c' if count >= 3 => ('E', count),
            'e' | 'c' => ('u', count),
            'v' | 'V' | 'O' => ('z', if count >= 4 { 4 } else { 1 }),
            'x' => ('X', count),
            'r' | 'U' => ('y', count),
            c => (c, count),
        };
        out.extend(std::iter::repeat_n(letter, count));
    }
    out
}

/// A skeleton taken as a pattern (its fields in its own order, nothing between them but spaces).
fn skeleton_as_pattern(skeleton: &str) -> String {
    let mut out = String::new();
    let mut last = None;
    for c in skeleton.chars().filter(|c| c.is_ascii_alphabetic()) {
        let c = match c {
            'j' | 'J' | 'C' => 'H',
            c => c,
        };
        if last.is_some_and(|l| l != c) {
            out.push(' ');
        }
        out.push(c);
        last = Some(c);
    }
    java_pattern(&out)
}

/// ISO 8601's patterns, where ICU4X has none.
fn fallback_pattern(date_style: Option<i32>, time_style: Option<i32>) -> String {
    match (date_style, time_style) {
        (Some(_), Some(_)) => "y-MM-dd HH:mm:ss".into(),
        (Some(_), None) => "y-MM-dd".into(),
        _ => "HH:mm:ss".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEDIUM: i32 = 2;

    fn locale(tag: &str) -> IcuLocale {
        IcuLocale::try_from_str(tag).unwrap()
    }

    fn styles(tag: &str, date: Option<i32>, time: Option<i32>) -> String {
        style_pattern(date, time, &locale(tag), None)
    }

    /// The patterns are CLDR 48's, ICU4X 2.4's data (ICU 78's `DateFormat.getDateTimeInstance` gives the same).
    #[test]
    fn styles_are_cldrs_patterns() {
        // en-US: a narrow no-break space before AM/PM (CLDR 42 on)
        assert_eq!(styles("en-US", Some(MEDIUM), Some(SHORT)), "MMM d, y, h:mm\u{202f}a");
        assert_eq!(styles("en-US", Some(SHORT), Some(SHORT)), "M/d/yy, h:mm\u{202f}a");
        assert_eq!(styles("en-US", Some(LONG), None), "MMMM d, y");
        assert_eq!(styles("en-US", Some(FULL), None), "EEEE, MMMM d, y");
        assert_eq!(styles("en-US", None, Some(MEDIUM)), "h:mm:ss\u{202f}a");
        assert_eq!(styles("en-US", None, Some(LONG)), "h:mm:ss\u{202f}a z");
        assert_eq!(styles("en-US", None, Some(FULL)), "h:mm:ss\u{202f}a zzzz");
        assert_eq!(styles("en-US", Some(FULL), Some(SHORT)), "EEEE, MMMM d, y 'at' h:mm\u{202f}a");
        assert_eq!(styles("tr", Some(SHORT), Some(SHORT)), "d.MM.y HH:mm");
        assert_eq!(styles("tr", Some(MEDIUM), Some(MEDIUM)), "d MMM y HH:mm:ss");
        assert_eq!(styles("tr", Some(FULL), None), "d MMMM y EEEE");
        assert_eq!(styles("de", Some(MEDIUM), Some(SHORT)), "dd.MM.y, HH:mm");
        assert_eq!(styles("de", Some(LONG), Some(SHORT)), "d. MMMM y 'um' HH:mm");
        assert_eq!(styles("en-GB", Some(SHORT), Some(SHORT)), "dd/MM/y, HH:mm");
        assert_eq!(styles("ja", Some(MEDIUM), Some(MEDIUM)), "y/MM/dd H:mm:ss");
        // (a zone before the time where the locale puts it there)
        assert_eq!(styles("zh", None, Some(LONG)), "z HH:mm:ss");
        assert_eq!(styles("ko", Some(SHORT), Some(SHORT)), "yy/M/d a h:mm");
        assert_eq!(styles("ar-EG", Some(SHORT), None), "d\u{200f}/M\u{200f}/y");
    }

    #[test]
    fn the_users_clock_sets_short_and_medium_times() {
        let h12 = |date, time| style_pattern(date, time, &locale("tr"), Some(false));
        assert_eq!(h12(None, Some(SHORT)), "h:mm\u{202f}a");
        assert_eq!(h12(Some(SHORT), Some(MEDIUM)), "d.MM.y h:mm:ss\u{202f}a");
        let h24 = |date, time| style_pattern(date, time, &locale("en-US"), Some(true));
        assert_eq!(h24(Some(MEDIUM), Some(SHORT)), "MMM d, y, HH:mm");
        // (LONG and FULL keep the locale's, as Android's)
        assert_eq!(h24(None, Some(LONG)), "h:mm:ss\u{202f}a z");
    }

    #[test]
    fn skeletons_have_their_best_patterns() {
        let best = |tag: &str, skeleton: &str| best_pattern(skeleton, &locale(tag));
        assert_eq!(best("en-US", "MMMd"), "MMM d");
        assert_eq!(best("en-US", "MMMMd"), "MMMM d");
        assert_eq!(best("en-GB", "MMMMd"), "d MMMM");
        assert_eq!(best("tr", "MMMd"), "d MMM");
        assert_eq!(best("en-US", "yMMMd"), "MMM d, y");
        assert_eq!(best("en-US", "EEEMMMd"), "E, MMM d");
        assert_eq!(best("en-US", "MMMMEEEEd"), "EEEE, MMMM d");
        assert_eq!(best("en-US", "yMd"), "M/d/y");
        assert_eq!(best("en-US", "yyMd"), "M/d/yy");
        assert_eq!(best("en-US", "hm"), "h:mm\u{202f}a");
        assert_eq!(best("en-US", "Hm"), "HH:mm");
        assert_eq!(best("en-US", "jm"), "h:mm\u{202f}a");
        assert_eq!(best("tr", "jm"), "HH:mm");
        assert_eq!(best("tr", "hm"), "h:mm\u{202f}a");
        assert_eq!(best("en-US", "jms"), "h:mm:ss\u{202f}a");
        assert_eq!(best("de", "j"), "HH 'Uhr'");
        assert_eq!(best("ja", "EEEMMMd"), "M月d日(E)");
        // (CLDR's `ccc` is Java's `EEE`)
        assert_eq!(best("ru", "EEEMMMd"), "EEE, d MMM");
        // (fields ICU4X's field sets have no place for: as a pattern)
        assert_eq!(best("en-US", "yw"), "y w");
        assert_eq!(best("en-US", "GGGGy"), "GGGG y");
    }

    #[test]
    fn cldr_letters_become_javas() {
        assert_eq!(java_pattern("Bh:mm"), "ah:mm");
        assert_eq!(java_pattern("cccc, d MMM"), "EEEE, d MMM");
        assert_eq!(java_pattern("e d"), "u d");
        assert_eq!(java_pattern("HH:mm vvvv"), "HH:mm zzzz");
        assert_eq!(java_pattern("HH:mm O"), "HH:mm z");
        assert_eq!(java_pattern("r 'year' U"), "y 'year' y");
        assert_eq!(java_pattern("HH:mm xxx"), "HH:mm XXX");
        // (quoted text is text)
        assert_eq!(java_pattern("'Bc' B"), "'Bc' a");
    }
}
