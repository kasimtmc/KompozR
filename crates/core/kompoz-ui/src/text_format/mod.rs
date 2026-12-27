//! Dates and times written for people, as Android's `android.text.format` writes them: [`AndroidDateFormat`]
//! (Android's `DateFormat`: the user's 12/24-hour clock, the best pattern for a skeleton, the app's date and time
//! formats) and [`DateUtils`] (`formatDateTime` by flags, `getRelativeTimeSpanString`: "5 minutes ago", "Yesterday",
//! `formatSameDayTime`: today's time, another day's date); and, in a composition, [`remember_date_format`] and
//! [`relative_time_span_string`], which write them again as the app's language, the system's time zone or its clock
//! change.
//!
//! The formats are `java.text.DateFormat`'s ([`kompoz_runtime::kt::DateFormat`]): CLDR's patterns in a locale,
//! through ICU4X. The locale is the app's — the one its texts are in ([`LocalStrings`]' `locale` in a composition,
//! Java's default locale outside one: `KOMPOZ_LANGUAGE`, the environment's, else the system's languages) —, the zone
//! the system's ([`TimeZone::get_default`]: `TZ`, the platform's, `/etc/localtime`, Windows'), both followed as they
//! change. The relative times are CLDR's too (ICU's `RelativeDateTimeFormatter`'s, as Android's are), in every
//! locale ICU has (`relative_l10n.txt`, `cargo xtask cldr-relative-time`).
//!
//! ```
//! use kompoz_runtime::kt::{DateFormat, JavaLocale, TimeZone};
//! use kompoz_ui::text_format::DateUtils;
//! let tr = JavaLocale::new("tr");
//! let utc = TimeZone::get_time_zone("UTC");
//! let now = 1_798_262_460_000; // 2026-12-26 05:21 UTC
//! let span = |time| DateUtils::relative_time_span_string_for(&tr, &utc, time, now, DateUtils::MINUTE_IN_MILLIS, 0);
//! assert_eq!(span(now - 5 * DateUtils::MINUTE_IN_MILLIS), "5 dakika önce");
//! assert_eq!(span(now - DateUtils::DAY_IN_MILLIS), "Dün");
//! // (a user who chose a 24-hour clock: Turkish's own, which a 12-hour one would change)
//! kompoz_runtime::environment::set_system_24_hour_format(Some(true));
//! let format = DateFormat::date_time_instance_for(DateFormat::SHORT, DateFormat::SHORT, tr);
//! format.set_time_zone(utc);
//! assert_eq!(format.format(now), "26.12.2026 05:21");
//! ```

mod relative;

use crate::configuration::Context;
use crate::strings::LocalStrings;
use kompoz_runtime::kt::{Calendar, DateFormat, DateTimePatternGenerator, JavaLocale, SimpleDateFormat, TimeZone};
use kompoz_runtime::{environment, kompozable, remember_keyed};

/// Android's `android.text.format.DateFormat`: the user's clock, a locale's best patterns, and the date and time
/// formats an app shows (in the context's locale, the system's zone).
///
/// Kotlin: `android.text.format.DateFormat`
pub struct AndroidDateFormat;

impl AndroidDateFormat {
    /// Whether times are shown by a 24-hour clock (Android's `DateFormat.is24HourFormat`): the user's choice for the
    /// system where it has one ([`system_24_hour_format`](environment::system_24_hour_format): Android's setting,
    /// macOS's, GNOME's `clock-format`, Windows' time format), else the context's locale's clock (its long time
    /// pattern's hours). Read in a composition, it is heard to change.
    ///
    /// Kotlin: `DateFormat.is24HourFormat(context: Context)`
    pub fn is_24_hour_format(context: &Context) -> bool {
        environment::system_24_hour_format().unwrap_or_else(|| is_24_hour_locale(&locale_of(context)))
    }

    /// The best pattern for `skeleton` in `locale` (Android's `DateFormat.getBestDateTimePattern`: ICU's
    /// `DateTimePatternGenerator`'s, [`DateTimePatternGenerator`]): `"MMMd"` is `MMM d` in `en-US`, `d MMM` in `tr`.
    ///
    /// Kotlin: `DateFormat.getBestDateTimePattern(locale: Locale, skeleton: String)`
    pub fn best_date_time_pattern(locale: &JavaLocale, skeleton: &str) -> String {
        DateTimePatternGenerator::instance_for(locale.clone()).get_best_pattern(skeleton)
    }

    /// The context's locale's short date format (Android's `DateFormat.getDateFormat`: `12/26/26`, `26.12.2026`).
    ///
    /// Kotlin: `DateFormat.getDateFormat(context: Context)`
    pub fn date_format(context: &Context) -> DateFormat {
        DateFormat::date_instance_for(DateFormat::SHORT, locale_of(context))
    }

    /// The context's locale's medium date format (Android's `DateFormat.getMediumDateFormat`: `Dec 26, 2026`).
    ///
    /// Kotlin: `DateFormat.getMediumDateFormat(context: Context)`
    pub fn medium_date_format(context: &Context) -> DateFormat {
        DateFormat::date_instance_for(DateFormat::MEDIUM, locale_of(context))
    }

    /// The context's locale's long date format (Android's `DateFormat.getLongDateFormat`: `December 26, 2026`).
    ///
    /// Kotlin: `DateFormat.getLongDateFormat(context: Context)`
    pub fn long_date_format(context: &Context) -> DateFormat {
        DateFormat::date_instance_for(DateFormat::LONG, locale_of(context))
    }

    /// The context's time format, by the user's clock (Android's `DateFormat.getTimeFormat`: the locale's best
    /// pattern for `Hm` or `hm` as [`is_24_hour_format`](AndroidDateFormat::is_24_hour_format) says).
    ///
    /// Kotlin: `DateFormat.getTimeFormat(context: Context)`
    pub fn time_format(context: &Context) -> DateFormat {
        let locale = locale_of(context);
        let skeleton = if AndroidDateFormat::is_24_hour_format(context) { "Hm" } else { "hm" };
        SimpleDateFormat::with_locale(&AndroidDateFormat::best_date_time_pattern(&locale, skeleton), locale)
    }

    /// `in_time_in_millis` written by a pattern of ICU's letters (Android's `DateFormat.format(inFormat,
    /// inTimeInMillis)`), in the default locale and zone.
    ///
    /// Kotlin: `DateFormat.format(inFormat: CharSequence, inTimeInMillis: Long)`
    #[track_caller]
    pub fn format(in_format: &str, in_time_in_millis: i64) -> String {
        let pattern = kompoz_runtime::kt::java_text::cldr_to_java_pattern(in_format);
        SimpleDateFormat::new(&pattern).format(in_time_in_millis)
    }
}

/// Whether a locale's clock is a 24-hour one (Android's `DateFormat.is24HourLocale`: its long time pattern's hours).
fn is_24_hour_locale(locale: &JavaLocale) -> bool {
    environment::is_24_hour_pattern(&DateFormat::time_instance_for(DateFormat::LONG, locale.clone()).to_pattern())
}

/// The context's locale (its configuration's first), else the default one.
fn locale_of(context: &Context) -> JavaLocale {
    context.resources().configuration().locale().unwrap_or_else(JavaLocale::get_default)
}

/// Android's `android.text.format.DateUtils`: instants written by flags, relative to now, or as today's time.
///
/// Kotlin: `android.text.format.DateUtils`
pub struct DateUtils;

impl DateUtils {
    pub const SECOND_IN_MILLIS: i64 = 1000;
    pub const MINUTE_IN_MILLIS: i64 = DateUtils::SECOND_IN_MILLIS * 60;
    pub const HOUR_IN_MILLIS: i64 = DateUtils::MINUTE_IN_MILLIS * 60;
    pub const DAY_IN_MILLIS: i64 = DateUtils::HOUR_IN_MILLIS * 24;
    pub const WEEK_IN_MILLIS: i64 = DateUtils::DAY_IN_MILLIS * 7;
    /// 52 weeks (Android's: "not a calendar year").
    pub const YEAR_IN_MILLIS: i64 = DateUtils::WEEK_IN_MILLIS * 52;

    pub const FORMAT_SHOW_TIME: i32 = 0x00001;
    pub const FORMAT_SHOW_WEEKDAY: i32 = 0x00002;
    pub const FORMAT_SHOW_YEAR: i32 = 0x00004;
    pub const FORMAT_NO_YEAR: i32 = 0x00008;
    pub const FORMAT_SHOW_DATE: i32 = 0x00010;
    pub const FORMAT_NO_MONTH_DAY: i32 = 0x00020;
    pub const FORMAT_12HOUR: i32 = 0x00040;
    pub const FORMAT_24HOUR: i32 = 0x00080;
    /// (ignored, as Android ignores it since ICU writes its dates)
    pub const FORMAT_CAP_AMPM: i32 = 0x00100;
    /// (ignored, as Android ignores it)
    pub const FORMAT_NO_NOON: i32 = 0x00200;
    /// (ignored, as Android ignores it)
    pub const FORMAT_CAP_NOON: i32 = 0x00400;
    /// (ignored, as Android ignores it)
    pub const FORMAT_NO_MIDNIGHT: i32 = 0x00800;
    /// (ignored, as Android ignores it)
    pub const FORMAT_CAP_MIDNIGHT: i32 = 0x01000;
    pub const FORMAT_UTC: i32 = 0x02000;
    pub const FORMAT_ABBREV_TIME: i32 = 0x04000;
    pub const FORMAT_ABBREV_WEEKDAY: i32 = 0x08000;
    pub const FORMAT_ABBREV_MONTH: i32 = 0x10000;
    pub const FORMAT_NUMERIC_DATE: i32 = 0x20000;
    pub const FORMAT_ABBREV_RELATIVE: i32 = 0x40000;
    pub const FORMAT_ABBREV_ALL: i32 = 0x80000;

    /// `millis` written as `flags` say (Android's `DateUtils.formatDateTime`): the date unless only the time or
    /// the weekday is asked (`FORMAT_SHOW_DATE`, `FORMAT_SHOW_TIME`, `FORMAT_SHOW_WEEKDAY`), its year where it isn't
    /// this year (`FORMAT_SHOW_YEAR`, `FORMAT_NO_YEAR` decide instead), the month's name, abbreviated
    /// (`FORMAT_ABBREV_MONTH`) or as a number (`FORMAT_NUMERIC_DATE`), the time by the user's clock
    /// (`FORMAT_12HOUR`, `FORMAT_24HOUR` decide instead; `FORMAT_ABBREV_TIME`: `4 PM` for a 12-hour time on the
    /// hour) — the skeleton Android makes of the flags, written by the locale's best pattern for it. In the
    /// context's locale and the system's zone (UTC with `FORMAT_UTC`).
    ///
    /// Kotlin: `DateUtils.formatDateTime(context: Context?, millis: Long, flags: Int)`
    pub fn format_date_time(context: Option<&Context>, millis: i64, flags: i32) -> String {
        let locale = context.map(locale_of).unwrap_or_else(JavaLocale::get_default);
        let mut flags = flags;
        if flags & (DateUtils::FORMAT_12HOUR | DateUtils::FORMAT_24HOUR) == 0 {
            let h24 = match context {
                Some(context) => AndroidDateFormat::is_24_hour_format(context),
                None => environment::system_24_hour_format().unwrap_or_else(|| is_24_hour_locale(&locale)),
            };
            flags |= if h24 { DateUtils::FORMAT_24HOUR } else { DateUtils::FORMAT_12HOUR };
        }
        DateUtils::format_date_time_for(&locale, &TimeZone::get_default(), millis, flags)
    }

    /// [`format_date_time`](DateUtils::format_date_time) in a locale and zone, the clock the flags' or the
    /// locale's (Android's `DateIntervalFormat.formatDateRange(locale, timeZone, millis, millis, flags)`).
    pub fn format_date_time_for(locale: &JavaLocale, zone: &TimeZone, millis: i64, flags: i32) -> String {
        let zone = if flags & DateUtils::FORMAT_UTC != 0 { TimeZone::get_time_zone("UTC") } else { zone.clone() };
        let skeleton = skeleton(&zone, millis, flags);
        let pattern = AndroidDateFormat::best_date_time_pattern(locale, &skeleton);
        let format = SimpleDateFormat::with_locale(&pattern, locale.clone());
        format.set_time_zone(zone);
        format.format(millis)
    }

    /// `time` relative to now, to the minute (Android's `DateUtils.getRelativeTimeSpanString(startTime)`): its
    /// date, the month abbreviated, if it is a week or more away.
    ///
    /// Kotlin: `DateUtils.getRelativeTimeSpanString(startTime: Long)`
    pub fn relative_time_span_string(start_time: i64) -> String {
        DateUtils::relative_time_span_string_with_flags(
            start_time,
            kompoz_runtime::clock::current_time_millis(),
            DateUtils::MINUTE_IN_MILLIS,
            DateUtils::FORMAT_SHOW_DATE | DateUtils::FORMAT_ABBREV_MONTH,
        )
    }

    /// `time` relative to `now`, in units of `min_resolution` at least (Android's
    /// `DateUtils.getRelativeTimeSpanString(time, now, minResolution)`): its date with the year, the month
    /// abbreviated, if it is a week or more away.
    ///
    /// Kotlin: `DateUtils.getRelativeTimeSpanString(time: Long, now: Long, minResolution: Long)`
    pub fn relative_time_span_string_from(time: i64, now: i64, min_resolution: i64) -> String {
        let flags = DateUtils::FORMAT_SHOW_DATE | DateUtils::FORMAT_SHOW_YEAR | DateUtils::FORMAT_ABBREV_MONTH;
        DateUtils::relative_time_span_string_with_flags(time, now, min_resolution, flags)
    }

    /// `time` relative to `now` (Android's `DateUtils.getRelativeTimeSpanString(time, now, minResolution, flags)`),
    /// in the default locale and zone: in seconds, minutes, hours or days ("5 minutes ago", "In 3 hours"; abbreviated
    /// with `FORMAT_ABBREV_RELATIVE`), the unit the largest under the span's (never under `min_resolution`: 0,
    /// `MINUTE_IN_MILLIS`, `HOUR_IN_MILLIS`, `DAY_IN_MILLIS`, `WEEK_IN_MILLIS`); a day before or after is
    /// "Yesterday" and "Tomorrow", the same day "Today" (with `min_resolution` a day), two days the locale's word where
    /// it has one ("vorgestern"); a week or more away its date by `flags` (as `format_date_time`'s), or weeks with
    /// `min_resolution` a week. Its first letter is a capital, as at a sentence's start (Android's).
    ///
    /// Kotlin: `DateUtils.getRelativeTimeSpanString(time: Long, now: Long, minResolution: Long, flags: Int)`
    pub fn relative_time_span_string_with_flags(time: i64, now: i64, min_resolution: i64, flags: i32) -> String {
        let locale = JavaLocale::get_default();
        DateUtils::relative_time_span_string_for(&locale, &TimeZone::get_default(), time, now, min_resolution, flags)
    }

    /// The same in a locale and zone (Android's `RelativeDateTimeFormatter.getRelativeTimeSpanString(locale,
    /// timeZone, time, now, minResolution, flags)`).
    pub fn relative_time_span_string_for(
        locale: &JavaLocale,
        zone: &TimeZone,
        time: i64,
        now: i64,
        min_resolution: i64,
        flags: i32,
    ) -> String {
        relative::relative_time_span(locale, zone, time, now, min_resolution, flags)
    }

    /// `then` as a time if it is on `now`'s day, as a date otherwise (Android's `DateUtils.formatSameDayTime`:
    /// `java.text.DateFormat`'s time of `time_style` or date of `date_style`), in the default locale and zone.
    ///
    /// Kotlin: `DateUtils.formatSameDayTime(then: Long, now: Long, dateStyle: Int, timeStyle: Int)`
    #[track_caller]
    pub fn format_same_day_time(then: i64, now: i64, date_style: i32, time_style: i32) -> String {
        let zone = TimeZone::get_default();
        let format = if same_day(&zone, then, now) {
            DateFormat::time_instance(time_style)
        } else {
            DateFormat::date_instance(date_style)
        };
        format.format(then)
    }

    /// Whether `when` is today in the system's zone (Android's `DateUtils.isToday`).
    ///
    /// Kotlin: `DateUtils.isToday(when: Long)`
    pub fn is_today(when: i64) -> bool {
        same_day(&TimeZone::get_default(), when, kompoz_runtime::clock::current_time_millis())
    }
}

/// The calendar of `millis` in `zone`.
fn calendar(zone: &TimeZone, millis: i64) -> Calendar {
    let c = Calendar::get_instance_in(zone.clone());
    c.set_time_in_millis(millis);
    c
}

/// Whether two instants are on the same day in `zone`.
fn same_day(zone: &TimeZone, a: i64, b: i64) -> bool {
    let (a, b) = (calendar(zone, a), calendar(zone, b));
    a.get(Calendar::YEAR) == b.get(Calendar::YEAR) && a.get(Calendar::DAY_OF_YEAR) == b.get(Calendar::DAY_OF_YEAR)
}

/// The skeleton Android makes of `flags` for one instant (libcore's `DateUtilsBridge.toSkeleton`).
fn skeleton(zone: &TimeZone, millis: i64, flags: i32) -> String {
    let mut flags = flags;
    if flags & DateUtils::FORMAT_ABBREV_ALL != 0 {
        flags |= DateUtils::FORMAT_ABBREV_MONTH | DateUtils::FORMAT_ABBREV_TIME | DateUtils::FORMAT_ABBREV_WEEKDAY;
    }
    let month = if flags & DateUtils::FORMAT_NUMERIC_DATE != 0 {
        "M"
    } else if flags & DateUtils::FORMAT_ABBREV_MONTH != 0 {
        "MMM"
    } else {
        "MMMM"
    };
    let weekday = if flags & DateUtils::FORMAT_ABBREV_WEEKDAY != 0 { "EEE" } else { "EEEE" };
    let mut time = String::from(if flags & DateUtils::FORMAT_24HOUR != 0 {
        "H"
    } else if flags & DateUtils::FORMAT_12HOUR != 0 {
        "h"
    } else {
        "j"
    });
    let at = calendar(zone, millis);
    // Minutes unless a 12-hour time is abbreviated and on the hour ("4 PM", never "16" for 16:00).
    let on_the_hour = at.get(Calendar::MINUTE) == 0 && at.get(Calendar::SECOND) == 0;
    if flags & DateUtils::FORMAT_ABBREV_TIME == 0 || flags & DateUtils::FORMAT_24HOUR != 0 || !on_the_hour {
        time.push('m');
    }
    // (one instant: the same day, month and year as itself)
    if flags & DateUtils::FORMAT_NO_MONTH_DAY != 0 {
        flags &= !(DateUtils::FORMAT_SHOW_WEEKDAY | DateUtils::FORMAT_SHOW_TIME);
    }
    if flags & (DateUtils::FORMAT_SHOW_DATE | DateUtils::FORMAT_SHOW_TIME | DateUtils::FORMAT_SHOW_WEEKDAY) == 0 {
        flags |= DateUtils::FORMAT_SHOW_DATE;
    }
    if flags & DateUtils::FORMAT_SHOW_DATE != 0
        && flags & (DateUtils::FORMAT_SHOW_YEAR | DateUtils::FORMAT_NO_YEAR) == 0
        && at.get(Calendar::YEAR) != calendar(zone, kompoz_runtime::clock::current_time_millis()).get(Calendar::YEAR)
    {
        flags |= DateUtils::FORMAT_SHOW_YEAR;
    }
    let mut out = String::new();
    if flags & (DateUtils::FORMAT_SHOW_DATE | DateUtils::FORMAT_NO_MONTH_DAY) != 0 {
        if flags & DateUtils::FORMAT_SHOW_YEAR != 0 {
            out.push('y');
        }
        out.push_str(month);
        if flags & DateUtils::FORMAT_NO_MONTH_DAY == 0 {
            out.push('d');
        }
    }
    if flags & DateUtils::FORMAT_SHOW_WEEKDAY != 0 {
        out.push_str(weekday);
    }
    if flags & DateUtils::FORMAT_SHOW_TIME != 0 {
        out.push_str(&time);
    }
    out
}

/// The app's locale in a composition: the one its texts are in ([`LocalStrings`]' `locale`, the platform's
/// language or `KOMPOZ_LANGUAGE`), else Java's default.
fn app_locale() -> JavaLocale {
    let tag = LocalStrings.current().locale;
    if tag.is_empty() { JavaLocale::get_default() } else { JavaLocale::for_language_tag(&tag) }
}

/// A `java.text.DateFormat` of the app's locale remembered where it is called, made again as the app's language,
/// the system's time zone or its 12/24-hour clock change (a composition's `DateFormat.getDateTimeInstance`): the
/// date of `date_style` and the time of `time_style` (`DateFormat::SHORT` … `DateFormat::FULL`; none: that part
/// not shown; neither: the medium date). What it writes in a list's rows is written again when one of them changes.
///
/// ```text
/// let format = remember_date_format(Some(DateFormat::MEDIUM), Some(DateFormat::SHORT));
/// Text(format.format(file.last_modified()));
/// ```
///
/// Kotlin: `rememberDateFormat(dateStyle: Int? = DateFormat.MEDIUM, timeStyle: Int? = DateFormat.SHORT)`
#[kompozable]
pub fn remember_date_format(date_style: Option<i32>, time_style: Option<i32>) -> DateFormat {
    let locale = app_locale();
    // (each read here is heard: the zone and the clock change without the app's language)
    let zone = TimeZone::get_default();
    let hour_24 = environment::system_24_hour_format();
    let key = (date_style, time_style, locale.clone(), zone.id(), hour_24);
    remember_keyed(key, move || match (date_style, time_style) {
        (Some(date), Some(time)) => DateFormat::date_time_instance_for(date, time, locale),
        (None, Some(time)) => DateFormat::time_instance_for(time, locale),
        (Some(date), None) => DateFormat::date_instance_for(date, locale),
        (None, None) => DateFormat::date_instance_for(DateFormat::MEDIUM, locale),
    })
}

/// `time` relative to `now` in the app's locale and the system's zone (DateUtils' `getRelativeTimeSpanString(time,
/// now, minResolution, flags)`, [`DateUtils::relative_time_span_string_for`]), written again as the app's language
/// or the system's zone change; `now` is the caller's (a ticking state: "5 minutes ago" becomes "6 minutes ago" as it
/// changes).
///
/// Kotlin: `relativeTimeSpanString(time: Long, now: Long, minResolution: Long = DateUtils.MINUTE_IN_MILLIS, flags: Int = DateUtils.FORMAT_ABBREV_MONTH)`
#[kompozable]
pub fn relative_time_span_string(time: i64, now: i64, min_resolution: i64, flags: i32) -> String {
    let locale = app_locale();
    DateUtils::relative_time_span_string_for(&locale, &TimeZone::get_default(), time, now, min_resolution, flags)
}

#[cfg(test)]
mod tests;
