//! CoreFoundation's hyphenation (macOS and iOS): the platform's own points of a word in a language it hyphenates
//! (CFStringIsHyphenationAvailableForLocale, CFStringGetHyphenationLocationBeforeIndex), kept within Android's
//! minimum prefix and suffix; a word with a hyphen or a soft hyphen in it broken as minikin breaks it without
//! patterns.

use super::patterns::{
    HyphenationLocale, PatternHyphenator, hyphenation_type_based_on_script, is_line_breaking_hyphen,
};
use super::{HyphenationType, Hyphenator};
use crate::intl::Locale;
use objc2_core_foundation::{CFIndex, CFLocale, CFRange, CFString};

/// A language CoreFoundation hyphenates.
pub(crate) struct AppleHyphenator {
    identifier: String,
    rules: PatternHyphenator,
}

impl AppleHyphenator {
    /// The hyphenator of a table tag (`en-us`, `de-1996`), if CoreFoundation hyphenates its language.
    pub(crate) fn new(tag: &str, prefix: usize, suffix: usize, locale: HyphenationLocale) -> Option<AppleHyphenator> {
        // (CoreFoundation's identifiers: `en_US`; the orthography variants and `und` aren't its)
        let mut parts = tag.split('-').filter(|p| !p.chars().all(|c| c.is_ascii_digit()));
        let language = parts.next().filter(|l| *l != "und")?;
        let identifier = match parts.find(|p| p.len() == 2) {
            Some(region) => format!("{language}_{}", region.to_ascii_uppercase()),
            None => language.to_string(),
        };
        let cf_locale = cf_locale(&identifier)?;
        if !CFString::is_hyphenation_available_for_locale(Some(&cf_locale)) {
            return None;
        }
        Some(AppleHyphenator { identifier, rules: PatternHyphenator::without_patterns(prefix, suffix, locale) })
    }
}

fn cf_locale(identifier: &str) -> Option<objc2_core_foundation::CFRetained<CFLocale>> {
    let id = CFString::from_str(identifier);
    CFLocale::new(None, Some(&id))
}

impl Hyphenator for AppleHyphenator {
    fn hyphenate(&self, word: &str, _locale: &Locale) -> Vec<(usize, HyphenationType)> {
        if word.chars().any(|c| c == '\u{00AD}' || is_line_breaking_hyphen(c)) {
            return self.rules.points(word);
        }
        let Some(cf_locale) = cf_locale(&self.identifier) else { return Vec::new() };
        let string = CFString::from_str(word);
        // UTF-16 offsets to byte offsets and character counts.
        let mut utf16_to_char: Vec<(usize, usize)> = Vec::new();
        for (k, (offset, c)) in word.char_indices().enumerate() {
            for _ in 0..c.len_utf16() {
                utf16_to_char.push((offset, k));
            }
        }
        let length = utf16_to_char.len();
        let chars = word.chars().count();
        let (prefix, suffix) = (self.rules.min_prefix(), self.rules.min_suffix());
        let mut points = Vec::new();
        let mut before = length as CFIndex;
        while before > 0 {
            let mut character = 0u32;
            // SAFETY: `character` is a valid pointer for the call; the range is within the string.
            let at = unsafe {
                string.hyphenation_location_before_index(
                    before,
                    CFRange::new(0, length as CFIndex),
                    0,
                    Some(&cf_locale),
                    &mut character,
                )
            };
            if at <= 0 || at >= before {
                break;
            }
            let (offset, k) = utf16_to_char[at as usize];
            if k >= prefix && k + suffix <= chars {
                let c = word[offset..].chars().next().expect("a character");
                points.push((offset, hyphenation_type_based_on_script(c)));
            }
            before = at;
        }
        points.reverse();
        points
    }
}
