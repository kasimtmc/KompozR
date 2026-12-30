//! Paragraphs laid out with the crate's linked patterns as an app's text is: `Hyphens.Auto` breaks a word that
//! doesn't fit at its American English or Turkish points and draws a hyphen there, `Hyphens.None` and a language with
//! no patterns break only between words; and each language's fewest letters before and after a point are kept.
//! (The platform's patterns are left out, so that the crate's alone hyphenate here.)

use kompoz_graphics::*;
use kompoz_text::line_break::set_hyphenator;
use kompoz_text::line_break::{HyphenationLocale, HyphenationType, Hyphenator, HyphenatorMap, PatternHyphenator};
use kompoz_text::*;
use std::rc::Rc;

/// What a paragraph of `text` in `locale`, `hyphens`, `line_break` and 10 sp (5 px a character on the fake), `width`
/// px wide at most, draws: each line's run (its trailing space left out), a hyphen drawn at a hyphenation point
/// included.
fn drawn(text: &str, hyphens: Hyphens, line_break: LineBreak, locale: &str, width: i32) -> Vec<String> {
    let m = TextMeasurer::new(Rc::new(FakeFontFamilyResolver::new()), Density::new(1.0, 1.0), LayoutDirection::Ltr, 8);
    let style = TextStyle {
        font_size: 10.0.sp(),
        hyphens,
        line_break,
        locale_list: Some(LocaleList::from_tags(locale)),
        ..TextStyle::Default
    };
    set_hyphenator(Some(Rc::new(HyphenatorMap::without_platform_patterns())));
    let r = m.measure_with(
        text,
        style,
        TextOverflow::Clip,
        true,
        DefaultMaxLines,
        Vec::new(),
        Constraints::new(0, width, 0, Constraints::Infinity),
        LayoutDirection::Ltr,
        m.default_density(),
        m.default_font_family_resolver().clone(),
        false,
    );
    set_hyphenator(None);
    r.multi_paragraph
        .paint_ops(&TextPaintStyle::default())
        .into_iter()
        .filter_map(|op| match op {
            TextPaintOp::Text { text, .. } => Some(text.text.trim_end().to_string()),
            _ => None,
        })
        .collect()
}

/// American English, "hy-phen-a-tion": the simple strategy breaks it at its last point that fits (after "hyphena",
/// 50 px with its hyphen, in 55), the paragraph strategy too in 45 (after "hyphen"); the hyphen is drawn. With
/// `Hyphens.None` the word, which fits a line, goes whole to the next.
#[cfg(feature = "en-us")]
#[test]
fn english_paragraphs_break_with_a_hyphen() {
    assert_eq!(drawn("a hyphenation", Hyphens::Auto, LineBreak::Simple, "en-US", 55), ["a hyphena\u{2010}", "tion"]);
    assert_eq!(drawn("a hyphenation", Hyphens::Auto, LineBreak::Paragraph, "en-US", 45), ["a hyphen\u{2010}", "ation"]);
    for line_break in [LineBreak::Simple, LineBreak::Paragraph] {
        assert_eq!(drawn("a hyphenation", Hyphens::None, line_break, "en-US", 55), ["a", "hyphenation"]);
    }
}

/// Turkish, "ki-tap-lık": broken after "kitap" (50 px with its hyphen); not with `Hyphens.None`.
#[cfg(feature = "tr")]
#[test]
fn turkish_paragraphs_break_with_a_hyphen() {
    assert_eq!(drawn("bir kitaplık", Hyphens::Auto, LineBreak::Simple, "tr-TR", 50), ["bir kitap\u{2010}", "lık"]);
    assert_eq!(drawn("bir kitaplık", Hyphens::None, LineBreak::Simple, "tr-TR", 50), ["bir", "kitaplık"]);
}

/// A language the program has no patterns of (Hungarian is left out of the crate, `xx` is no language) is broken
/// between its words only, `Hyphens.Auto` or not.
#[test]
fn languages_without_patterns_are_not_hyphenated() {
    for locale in ["hu-HU", "xx"] {
        for line_break in [LineBreak::Simple, LineBreak::Paragraph] {
            assert_eq!(drawn("a hyphenation", Hyphens::Auto, line_break, locale, 55), ["a", "hyphenation"], "{locale}");
        }
    }
}

/// The points of `word` as `h` hyphenates it, in characters from its start.
fn points(h: &dyn Hyphenator, word: &str, locale: &str) -> Vec<usize> {
    let found = h.hyphenate(word, &Locale::new(locale));
    word.char_indices()
        .enumerate()
        .filter(|(_, (at, _))| found.iter().any(|&(p, t)| p == *at && t != HyphenationType::DontBreak))
        .map(|(n, _)| n)
        .collect()
}

/// Each language's hyphenator keeps its fewest letters before and after a point (American English two and three,
/// Turkish two and two), where the same patterns with one and one would break nearer the word's ends.
fn minimums_are_kept(tag: &str, locale: &str, words: &[&str]) {
    let table = kompoz_hyphenation_patterns::KOMPOZ_HYPHENATION.iter().find(|p| p.tag == tag).unwrap();
    let (prefix, suffix) = (table.min_prefix, table.min_suffix);
    let kept = kompoz_hyphenation_patterns::hyphenator(tag).unwrap();
    let loose = PatternHyphenator::from_static_hyb(table.hyb, 1, 1, HyphenationLocale::Other).unwrap();
    let mut nearer = 0;
    for word in words {
        let len = word.chars().count();
        let at = points(&kept, word, locale);
        assert!(at.iter().all(|&p| p >= prefix && len - p >= suffix), "{tag}: {word}: {at:?}");
        // (within the minimums both break at the same points)
        let inner: Vec<usize> =
            points(&loose, word, locale).into_iter().filter(|&p| p >= prefix && len - p >= suffix).collect();
        assert_eq!(at, inner, "{tag}: {word}");
        if points(&loose, word, locale).len() > at.len() {
            nearer += 1;
        }
    }
    assert!(nearer > 0, "{tag}: no word breaks nearer its ends with one and one");
}

#[cfg(feature = "en-us")]
#[test]
fn english_minimums_are_kept() {
    minimums_are_kept(
        "en-us",
        "en-US",
        &["hyphenation", "computer", "academy", "ideas", "lovely", "evening", "abolition", "react", "eager"],
    );
}

#[cfg(feature = "tr")]
#[test]
fn turkish_minimums_are_kept() {
    minimums_are_kept("tr", "tr-TR", &["kitaplık", "okul", "araba", "elma", "ayakkabı", "bilgisayarlarımızdan"]);
}
