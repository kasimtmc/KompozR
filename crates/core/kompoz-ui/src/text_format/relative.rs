//! Relative times (Android's `RelativeDateTimeFormatter.getRelativeTimeSpanString`, libcore's, on ICU's
//! `RelativeDateTimeFormatter`): CLDR's patterns from `relative_l10n.txt` (generated: `cargo xtask
//! cldr-relative-time`, from ICU's data), the count's plural form and digits the locale's (ICU4X's).

use super::{DateUtils, calendar};
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_plurals::{PluralCategory, PluralRules};
use kompoz_runtime::kt::{Calendar, JavaLocale, TimeZone};
use std::collections::HashMap;
use std::sync::OnceLock;

/// CLDR's relative times by ICU locale ID, each locale's values only where its ID cut short has others.
static TABLE: &str = include_str!("relative_l10n.txt");

fn table() -> &'static HashMap<&'static str, HashMap<&'static str, &'static str>> {
    static PARSED: OnceLock<HashMap<&'static str, HashMap<&'static str, &'static str>>> = OnceLock::new();
    PARSED.get_or_init(|| {
        TABLE
            .lines()
            .filter(|l| !l.starts_with('#') && !l.is_empty())
            .filter_map(|line| {
                let mut parts = line.split('\t');
                let locale = parts.next()?;
                let values = parts.filter_map(|p| p.split_once('=')).collect();
                Some((locale, values))
            })
            .collect()
    })
}

/// A locale's relative times: where its values are looked up (its ICU ID, cut short, then root), its plural
/// rules and digits.
struct Fields {
    chain: Vec<String>,
    plurals: Option<PluralRules>,
    digits: Option<DecimalFormatter>,
    /// Its language (how its first letter is a capital: Turkish `i` is `İ`).
    language: String,
}

/// A time unit's: second … week.
#[derive(Clone, Copy)]
enum Unit {
    Second,
    Minute,
    Hour,
    Day,
    Week,
}

impl Unit {
    fn code(self) -> &'static str {
        match self {
            Unit::Second => "s",
            Unit::Minute => "m",
            Unit::Hour => "h",
            Unit::Day => "d",
            Unit::Week => "w",
        }
    }
}

impl Fields {
    fn new(locale: &JavaLocale) -> Fields {
        let icu = locale.icu_locale();
        let mut id = locale.language();
        for part in [locale.script(), locale.country()] {
            if !part.is_empty() {
                id.push('_');
                id.push_str(&part);
            }
        }
        let mut chain = Vec::new();
        if !id.is_empty() {
            let mut at = id.as_str();
            loop {
                chain.push(at.to_string());
                match at.rfind('_') {
                    Some(i) => at = &at[..i],
                    None => break,
                }
            }
        }
        chain.push("root".to_string());
        Fields {
            chain,
            plurals: PluralRules::try_new_cardinal((&icu).into()).ok(),
            digits: DecimalFormatter::try_new((&icu).into(), Default::default()).ok(),
            language: locale.language(),
        }
    }

    fn value(&self, key: &str) -> Option<&'static str> {
        let table = table();
        self.chain.iter().find_map(|id| table.get(id.as_str()).and_then(|values| values.get(key)).copied())
    }

    /// `count` units before (`past`) or after: "5 minutes ago", "in 5 minutes" (ICU's `format(quantity, direction,
    /// unit)`).
    fn quantity(&self, count: i64, past: bool, unit: Unit, short: bool) -> String {
        let category = self.plurals.as_ref().map_or(PluralCategory::Other, |p| p.category_for(count.unsigned_abs()));
        let name = match category {
            PluralCategory::Zero => "zero",
            PluralCategory::One => "one",
            PluralCategory::Two => "two",
            PluralCategory::Few => "few",
            PluralCategory::Many => "many",
            PluralCategory::Other => "other",
        };
        let base = format!("{}{}.{}", unit.code(), if short { "-" } else { "" }, if past { "p" } else { "f" });
        let pattern =
            self.value(&format!("{base}.{name}")).or_else(|| self.value(&format!("{base}.other"))).unwrap_or("{0}");
        let number = match &self.digits {
            Some(digits) => digits.format(&Decimal::from(count)).to_string(),
            None => count.to_string(),
        };
        pattern.replace("{0}", &number)
    }

    /// A day by its offset from today, -2 to 2 ("yesterday", "today", "tomorrow"; ICU's `format(direction,
    /// AbsoluteUnit.DAY)`); none where the locale has no word for it.
    fn day(&self, offset: i32, short: bool) -> Option<String> {
        let key = format!("d{}.r.{offset}", if short { "-" } else { "" });
        self.value(&key).map(str::to_string)
    }

    /// Its first letter a capital, as at a sentence's start (ICU's `CAPITALIZATION_FOR_BEGINNING_OF_SENTENCE`).
    fn capitalized(&self, text: String) -> String {
        let mut chars = text.chars();
        let Some(first) = chars.next() else { return text };
        if !first.is_lowercase() {
            return text;
        }
        let upper: String = if first == 'i' && matches!(self.language.as_str(), "tr" | "az") {
            "İ".to_string()
        } else {
            first.to_uppercase().collect()
        };
        upper + chars.as_str()
    }
}

/// libcore's `RelativeDateTimeFormatter.getRelativeTimeSpanString(locale, tz, time, now, minResolution, flags)`.
pub(super) fn relative_time_span(
    locale: &JavaLocale,
    zone: &TimeZone,
    time: i64,
    now: i64,
    min_resolution: i64,
    flags: i32,
) -> String {
    let fields = Fields::new(locale);
    let duration = (now - time).abs();
    let past = now >= time;
    let short = flags & (DateUtils::FORMAT_ABBREV_RELATIVE | DateUtils::FORMAT_ABBREV_ALL) != 0;
    let text = if duration < DateUtils::MINUTE_IN_MILLIS && min_resolution < DateUtils::MINUTE_IN_MILLIS {
        fields.quantity(duration / DateUtils::SECOND_IN_MILLIS, past, Unit::Second, short)
    } else if duration < DateUtils::HOUR_IN_MILLIS && min_resolution < DateUtils::HOUR_IN_MILLIS {
        fields.quantity(duration / DateUtils::MINUTE_IN_MILLIS, past, Unit::Minute, short)
    } else if duration < DateUtils::DAY_IN_MILLIS && min_resolution < DateUtils::DAY_IN_MILLIS {
        // (a time of yesterday less than a day ago is hours ago, as Android's)
        fields.quantity(duration / DateUtils::HOUR_IN_MILLIS, past, Unit::Hour, short)
    } else if duration < DateUtils::WEEK_IN_MILLIS && min_resolution < DateUtils::WEEK_IN_MILLIS {
        let count = day_distance(zone, time, now).abs();
        let named = match count {
            // (the locale's word for two days away where it has one: "vorgestern"; a count otherwise)
            2 => fields.day(if past { -2 } else { 2 }, short),
            1 => fields.day(if past { -1 } else { 1 }, short),
            0 => fields.day(0, short),
            _ => None,
        };
        named.unwrap_or_else(|| fields.quantity(count, past, Unit::Day, short))
    } else if min_resolution == DateUtils::WEEK_IN_MILLIS {
        fields.quantity(duration / DateUtils::WEEK_IN_MILLIS, past, Unit::Week, short)
    } else {
        // A week or more away: its date (its year shown when it isn't now's year, unless the flags say).
        let mut flags = flags;
        if flags & (DateUtils::FORMAT_NO_YEAR | DateUtils::FORMAT_SHOW_YEAR) == 0 {
            let year = |t| calendar(zone, t).get(Calendar::YEAR);
            flags |= if year(time) != year(now) { DateUtils::FORMAT_SHOW_YEAR } else { DateUtils::FORMAT_NO_YEAR };
        }
        DateUtils::format_date_time_for(locale, zone, time, flags)
    };
    fields.capitalized(text)
}

/// Days from `start`'s to `end`'s in `zone` (libcore's `dayDistance`: their local days' Julian numbers apart).
fn day_distance(zone: &TimeZone, start: i64, end: i64) -> i64 {
    let day = |t: i64| (t + zone.get_offset(t) as i64).div_euclid(DateUtils::DAY_IN_MILLIS);
    day(end) - day(start)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sentences_first_letter_is_its_languages_capital() {
        let capital = |tag: &str, text: &str| Fields::new(&JavaLocale::for_language_tag(tag)).capitalized(text.into());
        assert_eq!(capital("tr", "iki gün önce"), "İki gün önce");
        assert_eq!(capital("az", "indi"), "İndi");
        assert_eq!(capital("en", "in 2 days"), "In 2 days");
        assert_eq!(capital("de", "übermorgen"), "Übermorgen");
        assert_eq!(capital("ja", "2 日前"), "2 日前");
        assert_eq!(capital("en", ""), "");
    }

    #[test]
    fn locales_fall_back_through_their_ids_to_root() {
        let chain = |tag: &str| Fields::new(&JavaLocale::for_language_tag(tag)).chain;
        assert_eq!(chain("zh-Hant-TW"), ["zh_Hant_TW", "zh_Hant", "zh", "root"]);
        assert_eq!(chain("en-GB"), ["en_GB", "en", "root"]);
        // (a language ICU has no relative times for: root's)
        let fields = Fields::new(&JavaLocale::new("xx"));
        assert_eq!(fields.quantity(5, true, Unit::Minute, false), "-5 min");
        // (the locale's own digits where its numbering is them: Marathi's)
        let mr = Fields::new(&JavaLocale::new("mr"));
        assert!(mr.quantity(5, true, Unit::Minute, false).contains('५'));
    }
}
