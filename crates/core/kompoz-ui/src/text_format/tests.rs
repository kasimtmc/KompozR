//! Android's `DateFormat` and `DateUtils` against what Android writes (CLDR 48's patterns and relative times).

use super::*;
use crate::configuration::{Configuration, DisplayMetrics};

/// 2026-12-26 05:21 UTC, a Saturday.
const NOW: i64 = 1_798_262_460_000;
const MINUTE: i64 = DateUtils::MINUTE_IN_MILLIS;
const HOUR: i64 = DateUtils::HOUR_IN_MILLIS;
const DAY: i64 = DateUtils::DAY_IN_MILLIS;

fn utc() -> TimeZone {
    TimeZone::get_time_zone("UTC")
}

fn written(language: &str, millis: i64, flags: i32) -> String {
    DateUtils::format_date_time_for(&JavaLocale::for_language_tag(language), &utc(), millis, flags)
}

fn span(language: &str, time: i64, min_resolution: i64, flags: i32) -> String {
    let locale = JavaLocale::for_language_tag(language);
    DateUtils::relative_time_span_string_for(&locale, &utc(), time, NOW, min_resolution, flags)
}

#[test]
fn flags_make_androids_skeletons() {
    let at = |flags| skeleton(&utc(), NOW, flags);
    let year = DateUtils::FORMAT_SHOW_YEAR;
    assert_eq!(at(year), "yMMMMd");
    assert_eq!(at(DateUtils::FORMAT_SHOW_DATE | DateUtils::FORMAT_NO_YEAR), "MMMMd");
    assert_eq!(at(year | DateUtils::FORMAT_ABBREV_MONTH), "yMMMd");
    assert_eq!(at(year | DateUtils::FORMAT_NUMERIC_DATE), "yMd");
    assert_eq!(at(DateUtils::FORMAT_SHOW_TIME | DateUtils::FORMAT_24HOUR), "Hm");
    assert_eq!(at(DateUtils::FORMAT_SHOW_TIME), "jm");
    assert_eq!(at(DateUtils::FORMAT_SHOW_WEEKDAY | DateUtils::FORMAT_ABBREV_ALL), "EEE");
    assert_eq!(at(DateUtils::FORMAT_SHOW_WEEKDAY | DateUtils::FORMAT_NO_YEAR), "EEEE");
    assert_eq!(
        at(year | DateUtils::FORMAT_SHOW_DATE | DateUtils::FORMAT_SHOW_WEEKDAY | DateUtils::FORMAT_SHOW_TIME | 64),
        "yMMMMdEEEEhm"
    );
    assert_eq!(at(year | DateUtils::FORMAT_NO_MONTH_DAY | DateUtils::FORMAT_SHOW_TIME), "yMMMM");
    // (a 12-hour time on the hour, abbreviated: the hour alone; a 24-hour one keeps its minutes)
    let on_the_hour = |flags| skeleton(&utc(), 1_798_300_800_000, flags);
    let abbrev = DateUtils::FORMAT_SHOW_TIME | DateUtils::FORMAT_ABBREV_TIME;
    assert_eq!(on_the_hour(abbrev | DateUtils::FORMAT_12HOUR), "h");
    assert_eq!(on_the_hour(abbrev | DateUtils::FORMAT_24HOUR), "Hm");
    assert_eq!(skeleton(&utc(), NOW, abbrev | DateUtils::FORMAT_12HOUR), "hm");
}

#[test]
fn dates_by_flags_are_the_locales_best_patterns() {
    let year = DateUtils::FORMAT_SHOW_YEAR;
    assert_eq!(written("en-US", NOW, year), "December 26, 2026");
    assert_eq!(written("tr", NOW, year), "26 Aralık 2026");
    assert_eq!(written("de", NOW, year), "26. Dezember 2026");
    assert_eq!(written("en-US", NOW, year | DateUtils::FORMAT_ABBREV_MONTH), "Dec 26, 2026");
    assert_eq!(written("en-US", NOW, year | DateUtils::FORMAT_NUMERIC_DATE), "12/26/2026");
    assert_eq!(written("tr", NOW, year | DateUtils::FORMAT_NUMERIC_DATE), "26.12.2026");
    let time = DateUtils::FORMAT_SHOW_TIME;
    assert_eq!(written("en-US", NOW, time | DateUtils::FORMAT_12HOUR), "5:21\u{202f}AM");
    assert_eq!(written("en-US", NOW, time | DateUtils::FORMAT_24HOUR), "05:21");
    assert_eq!(written("tr", NOW, time | DateUtils::FORMAT_24HOUR), "05:21");
    let four = 1_798_300_800_000;
    assert_eq!(written("en-US", four, time | DateUtils::FORMAT_ABBREV_TIME | DateUtils::FORMAT_12HOUR), "4\u{202f}PM");
    assert_eq!(written("en-US", NOW, DateUtils::FORMAT_SHOW_WEEKDAY | DateUtils::FORMAT_ABBREV_WEEKDAY), "Sat");
    assert_eq!(written("tr", NOW, DateUtils::FORMAT_SHOW_WEEKDAY), "Cumartesi");
    // (FORMAT_UTC: in UTC whatever the zone given)
    let tokyo = TimeZone::get_time_zone("GMT+09:00");
    let flags = time | DateUtils::FORMAT_24HOUR;
    let tr = JavaLocale::new("tr");
    assert_eq!(DateUtils::format_date_time_for(&tr, &tokyo, NOW, flags), "14:21");
    assert_eq!(DateUtils::format_date_time_for(&tr, &tokyo, NOW, flags | DateUtils::FORMAT_UTC), "05:21");
}

#[test]
fn relative_spans_are_cldrs() {
    let none = 0;
    assert_eq!(span("en-US", NOW - 30_000, 0, none), "30 seconds ago");
    assert_eq!(span("en-US", NOW - 30_000, MINUTE, none), "0 minutes ago");
    assert_eq!(span("en-US", NOW - MINUTE, MINUTE, none), "1 minute ago");
    assert_eq!(span("en-US", NOW - 5 * MINUTE, MINUTE, none), "5 minutes ago");
    assert_eq!(span("en-US", NOW + 5 * MINUTE, MINUTE, none), "In 5 minutes");
    assert_eq!(span("en-US", NOW - 3 * HOUR, MINUTE, none), "3 hours ago");
    assert_eq!(span("en-US", NOW - 5 * MINUTE, MINUTE, DateUtils::FORMAT_ABBREV_RELATIVE), "5 min. ago");
    assert_eq!(span("tr", NOW - 5 * MINUTE, MINUTE, none), "5 dakika önce");
    assert_eq!(span("tr", NOW + 3 * HOUR, MINUTE, none), "3 saat sonra");
    // Days by the calendar: yesterday, tomorrow, two days the locale's word where it has one, else counted.
    assert_eq!(span("en-US", NOW - DAY, MINUTE, none), "Yesterday");
    assert_eq!(span("en-US", NOW + DAY, MINUTE, none), "Tomorrow");
    assert_eq!(span("en-US", NOW - 2 * DAY, MINUTE, none), "2 days ago");
    assert_eq!(span("tr", NOW - DAY, MINUTE, none), "Dün");
    assert_eq!(span("tr", NOW - 2 * DAY, MINUTE, none), "Evvelsi gün");
    assert_eq!(span("tr", NOW + 2 * DAY, MINUTE, none), "Öbür gün");
    assert_eq!(span("de", NOW - 2 * DAY, MINUTE, none), "Vorgestern");
    assert_eq!(span("de", NOW - 3 * DAY, MINUTE, none), "Vor 3 Tagen");
    assert_eq!(span("en-US", NOW - 2 * HOUR, DAY, none), "Today");
    // (05:21 today and 23:00 two days ago are two calendar days apart though under 55 hours)
    assert_eq!(span("en-US", NOW - 30 * HOUR - 21 * MINUTE, MINUTE, none), "2 days ago");
    // Plural forms and the language's own capitals.
    assert_eq!(span("ru", NOW - MINUTE, MINUTE, none), "1 минуту назад");
    assert_eq!(span("ru", NOW - 2 * MINUTE, MINUTE, none), "2 минуты назад");
    assert_eq!(span("ru", NOW - 5 * MINUTE, MINUTE, none), "5 минут назад");
    assert_eq!(span("en-GB", NOW - 5 * MINUTE, MINUTE, DateUtils::FORMAT_ABBREV_RELATIVE), "5 min ago");
    // A week or more away: its date, the year when it isn't this year's; weeks with a week's resolution.
    let earlier = 1_796_880_060_000; // 2026-12-10
    assert_eq!(span("en-US", earlier, MINUTE, DateUtils::FORMAT_ABBREV_MONTH), "Dec 10");
    assert_eq!(span("tr", earlier, MINUTE, none), "10 Aralık");
    assert_eq!(span("en-US", earlier - 365 * DAY, MINUTE, DateUtils::FORMAT_ABBREV_MONTH), "Dec 10, 2025");
    assert_eq!(span("en-US", earlier, DateUtils::WEEK_IN_MILLIS, none), "2 weeks ago");
}

#[test]
fn locales_have_their_clocks_and_best_patterns() {
    assert!(is_24_hour_locale(&JavaLocale::new("tr")));
    assert!(is_24_hour_locale(&JavaLocale::new("de")));
    assert!(!is_24_hour_locale(&JavaLocale::for_language_tag("en-US")));
    let us = JavaLocale::for_language_tag("en-US");
    assert_eq!(AndroidDateFormat::best_date_time_pattern(&us, "MMMd"), "MMM d");
    assert_eq!(AndroidDateFormat::best_date_time_pattern(&JavaLocale::new("tr"), "MMMd"), "d MMM");
    // A context's formats are its locale's, its time the user's clock where there is one.
    let configuration = Configuration::new();
    configuration.set_locale(Some(JavaLocale::new("tr")));
    let context = Context::new(configuration, DisplayMetrics::default());
    assert_eq!(AndroidDateFormat::date_format(&context).to_pattern(), "d.MM.y");
    assert_eq!(AndroidDateFormat::medium_date_format(&context).to_pattern(), "d MMM y");
    assert_eq!(AndroidDateFormat::long_date_format(&context).to_pattern(), "d MMMM y");
    // (the only test here that sets the system's clock)
    environment::set_system_24_hour_format(Some(false));
    assert!(!AndroidDateFormat::is_24_hour_format(&context));
    assert_eq!(AndroidDateFormat::time_format(&context).to_pattern(), "h:mm\u{202f}a");
    environment::set_system_24_hour_format(Some(true));
    assert!(AndroidDateFormat::is_24_hour_format(&context));
    assert_eq!(AndroidDateFormat::time_format(&context).to_pattern(), "HH:mm");
    environment::set_system_24_hour_format(None);
}
