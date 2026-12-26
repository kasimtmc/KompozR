//! `Hyphens.Auto`'s hyphenation (minikin's Hyphenator and HyphenatorMap): Knuth–Liang patterns from TeX's files,
//! libhyphen's dictionaries and minikin's binary `.hyb` files (a tiny set of each made here: KompozR ships no
//! patterns), the minimum prefix and suffix, words the patterns can't take broken after hyphens and soft hyphens,
//! each language's special cases, the hyphen each script gets, the locale lookup through Android's table and
//! aliases, and a paragraph hyphenated by them. A system's libhyphen dictionary is tried too where there is one.

use kompoz_graphics::*;
use kompoz_text::line_break::{
    HyphenationLocale, HyphenationType, Hyphenator, HyphenatorMap, PatternError, PatternHyphenator, set_hyphenator,
};
use kompoz_text::*;
use std::rc::Rc;
use std::sync::Arc;

use HyphenationType::{BreakAndDontInsertHyphen as Plain, BreakAndInsertHyphen as Hyphen};

/// The patterns of "hyphenation" in The TeXbook's appendix H (Liang's).
const TEX_PATTERNS: &str = "% Liang's example\nhy3ph he2n hena4 hen5at\n1na n2at 1tio 2io o2n\n";

fn english() -> PatternHyphenator {
    PatternHyphenator::from_tex(TEX_PATTERNS, "ta-ble", None, 2, 3, HyphenationLocale::Other).unwrap()
}

/// The word with a `-` at each point.
fn shown(h: &dyn Hyphenator, word: &str, locale: &str) -> String {
    let points = h.hyphenate(word, &Locale::new(locale));
    let mut out = String::new();
    for (i, c) in word.char_indices() {
        if points.iter().any(|p| p.0 == i) {
            out.push('-');
        }
        out.push(c);
    }
    out
}

#[test]
fn tex_patterns_hyphenate_as_liang_s_algorithm() {
    let h = english();
    assert_eq!(shown(&h, "hyphenation", "en"), "hy-phen-ation");
    // Letters in other cases map to the patterns' (lower case) ones.
    assert_eq!(shown(&h, "Hyphenation", "en"), "Hy-phen-ation");
    // An exception: its points and none other.
    assert_eq!(shown(&h, "table", "en"), "ta-ble");
    // Too short for the minimums, or a letter the patterns don't know: none.
    assert_eq!(shown(&h, "hyph", "en"), "hyph");
    assert_eq!(shown(&h, "hyphenatioñ", "en"), "hyphenatioñ");
    assert_eq!(h.hyphenate_word("hyphenation")[2], Hyphen);
    // The minimum suffix keeps "ation"'s points out with 6.
    let long_suffix = PatternHyphenator::from_tex(TEX_PATTERNS, "", None, 2, 6, HyphenationLocale::Other).unwrap();
    assert_eq!(shown(&long_suffix, "hyphenation", "en"), "hy-phenation");
    // An alphabet given: its letters only, a pattern outside it refused.
    let chr = "aA\nhH\nyY\npP\neE\nnN\ntT\niI\noO\nlL\nbB\n";
    let with_alphabet = PatternHyphenator::from_tex(TEX_PATTERNS, "", Some(chr), 2, 3, HyphenationLocale::Other);
    assert_eq!(shown(&with_alphabet.unwrap(), "HYPHENATION", "en"), "HY-PHEN-ATION");
    assert!(matches!(
        PatternHyphenator::from_tex("x1y", "", Some(chr), 2, 3, HyphenationLocale::Other),
        Err(PatternError::BadPattern(_))
    ));
}

#[test]
fn libhyphen_dictionaries_are_read() {
    let dic = "UTF-8\nLEFTHYPHENMIN 2\nRIGHTHYPHENMIN 3\n% a comment\nhy3ph\nhe2n\nhena4\nhen5at\n1na\nn2at\n1tio\n2io\no2n\nc1k/k=k,1,1\n";
    let h = PatternHyphenator::from_libhyphen(dic.as_bytes(), 2, 3, HyphenationLocale::Other).unwrap();
    assert_eq!(shown(&h, "hyphenation", "en"), "hy-phen-ation");
    // ISO 8859-1: its bytes are its characters.
    let latin1: Vec<u8> = b"ISO8859-1\n\xe41b\n".to_vec();
    let h = PatternHyphenator::from_libhyphen(&latin1, 1, 1, HyphenationLocale::Other).unwrap();
    assert_eq!(shown(&h, "äb", "de"), "ä-b");
    assert_eq!(
        PatternHyphenator::from_libhyphen(b"KOI8-R\nab\n", 1, 1, HyphenationLocale::Other).unwrap_err(),
        PatternError::UnsupportedEncoding("KOI8-R".into())
    );
}

/// A minikin `.hyb` file of the alphabet a, b, c (version 0) and the one pattern `a1b`.
fn tiny_hyb() -> Vec<u8> {
    let mut out: Vec<u32> = Vec::new();
    let (alphabet, trie, pattern, size) = (24u32, 40u32, 128u32, 154u32);
    out.extend([0x62ad_7968, 0, alphabet, trie, pattern, size]);
    // Alphabet: version 0, code points [97, 100), codes 1, 2, 3 (and a byte of padding).
    out.extend([0, 97, 100, u32::from_le_bytes([1, 2, 3, 0])]);
    // Trie: char mask 0xF, links in bits 4..16, patterns from bit 16; the root's `a` to node 4, its `b` to node 8,
    // which holds pattern 1.
    out.extend([0, 0xF, 4, 0xFFF0, 16, 16]);
    let mut data = [0u32; 16];
    data[1] = (4 << 4) | 1;
    data[6] = (8 << 4) | 2;
    data[8] = 1 << 16;
    out.extend(data);
    // Patterns: version 0, two entries (the first unused), the pool 24 bytes in and 2 long; pattern 1 two values
    // (0, 1) and one trailing zero.
    out.extend([0, 2, 24, 2, 0, (2 << 26) | (1 << 20)]);
    let mut bytes: Vec<u8> = out.iter().flat_map(|v| v.to_le_bytes()).collect();
    bytes.extend([0, 1]);
    assert_eq!(bytes.len(), size as usize);
    bytes
}

#[test]
fn hyb_files_are_read_as_minikin_reads_them() {
    let h = PatternHyphenator::from_hyb(tiny_hyb(), 1, 1, HyphenationLocale::Other).unwrap();
    assert!(h.has_patterns());
    assert_eq!(shown(&h, "abab", "en"), "a-ba-b");
    assert_eq!(shown(&h, "ABAB", "en"), "ABAB"); // (its alphabet has no upper case)
    assert_eq!(shown(&h, "abcab", "en"), "a-bca-b");
    let mut broken = tiny_hyb();
    broken[0] = 0;
    assert!(matches!(
        PatternHyphenator::from_hyb(broken, 1, 1, HyphenationLocale::Other),
        Err(PatternError::BadHyb(_))
    ));
    let mut short = tiny_hyb();
    short.truncate(100);
    assert!(PatternHyphenator::from_hyb(short, 1, 1, HyphenationLocale::Other).is_err());
}

/// Without patterns (or with a word they can't take): after hyphens that don't start the word, after soft hyphens,
/// Catalan's `l·l`, Polish, Slovenian and Portuguese repeating a hyphen between Latin letters on the next line.
#[test]
fn words_the_patterns_cant_take_break_after_hyphens() {
    let other = PatternHyphenator::without_patterns(2, 2, HyphenationLocale::Other);
    assert!(!other.has_patterns());
    assert_eq!(other.points("well-known"), vec![(5, Plain)]);
    assert_eq!(other.points("-known"), vec![]);
    assert_eq!(other.points("co\u{00AD}operate"), vec![(4, Hyphen)]);
    // (the patterns don't know a hyphen: the word goes this way)
    assert_eq!(english().points("hyphen-ation"), vec![(7, Plain)]);
    let polish = PatternHyphenator::without_patterns(2, 2, HyphenationLocale::Polish);
    assert_eq!(polish.points("biało-czerwony"), vec![(7, HyphenationType::BreakAndInsertHyphenAtNextLine)]);
    assert_eq!(polish.points("abc-123"), vec![(4, Plain)]);
    let catalan = PatternHyphenator::without_patterns(2, 2, HyphenationLocale::Catalan);
    assert_eq!(catalan.points("col·legi"), vec![(5, HyphenationType::BreakAndReplaceWithHyphen)]);
    assert_eq!(other.points("col·legi"), vec![]);
    // A soft hyphen's break is of the script after it: none in Tamil, Armenian's hyphen, the maqaf in Hebrew,
    // joiners where Arabic letters join across it.
    assert_eq!(other.points("தமி\u{00AD}ழ்"), vec![(11, Plain)]);
    assert_eq!(other.points("աբ\u{00AD}գդ"), vec![(6, HyphenationType::BreakAndInsertArmenianHyphen)]);
    assert_eq!(other.points("אב\u{00AD}גד"), vec![(6, HyphenationType::BreakAndInsertMaqaf)]);
    assert_eq!(other.points("بب\u{00AD}بب"), vec![(6, HyphenationType::BreakAndInsertHyphenAndZwj)]);
    assert_eq!(other.points("دد\u{00AD}دد"), vec![(6, Hyphen)]);
}

/// Android's table: a locale's tag from the most specific down; English to American or British English, German
/// to its 1996 orthography; Catalan by rules; a locale of no table language without patterns.
#[test]
fn locales_find_their_hyphenation_as_android_s() {
    let map = HyphenatorMap::without_platform_patterns();
    let us = PatternHyphenator::from_tex(TEX_PATTERNS, "", None, 2, 3, HyphenationLocale::Other).unwrap();
    let gb = PatternHyphenator::from_tex("hy3phen a t i o", "", None, 2, 3, HyphenationLocale::Other).unwrap();
    map.add("en-US", Arc::new(us));
    map.add("en-GB", Arc::new(gb));
    assert_eq!(shown(&map, "hyphenation", "en-US"), "hy-phen-ation");
    assert_eq!(shown(&map, "hyphenation", "en-PR"), "hy-phen-ation");
    assert_eq!(shown(&map, "hyphenation", "en-AU"), "hy-phenation");
    assert_eq!(shown(&map, "hyphenation", "en"), "hy-phenation");
    assert_eq!(shown(&map, "hyphenation", "tr"), "hyphenation");
    // (Polish has patterns since Android 16: a word with a hyphen is broken after it, the hyphen repeated)
    map.add("pl", Arc::new(PatternHyphenator::from_tex("a1b", "", None, 2, 2, HyphenationLocale::Polish).unwrap()));
    assert_eq!(shown(&map, "biało-czerwony", "pl-PL"), "biało--czerwony");
    assert_eq!(
        map.hyphenate("biało-czerwony", &Locale::new("pl-PL"))[0].1,
        HyphenationType::BreakAndInsertHyphenAtNextLine
    );
    assert_eq!(map.hyphenate("col·legi", &Locale::new("ca"))[0].1, HyphenationType::BreakAndReplaceWithHyphen);
    // German goes to de-1996; an alias of the app's.
    map.add("de-1996", Arc::new(PatternHyphenator::from_tex("a1b", "", None, 1, 1, HyphenationLocale::Other).unwrap()));
    assert_eq!(shown(&map, "abab", "de-AT"), "a-ba-b");
    map.add_alias("tr", "de");
    assert_eq!(shown(&map, "abab", "tr-TR"), "a-ba-b");
}

/// A system's libhyphen dictionary, where there is one (`KOMPOZ_TEST_HYPHEN_DIC` names one, else the
/// distribution's American English): real patterns.
#[test]
fn a_system_dictionary_hyphenates_english() {
    let path = std::env::var("KOMPOZ_TEST_HYPHEN_DIC").unwrap_or_else(|_| "/usr/share/hyphen/hyph_en_US.dic".into());
    let Ok(dic) = std::fs::read(&path) else {
        eprintln!("no libhyphen dictionary at {path}: skipped");
        return;
    };
    let h = PatternHyphenator::from_libhyphen(&dic, 2, 3, HyphenationLocale::Other).unwrap();
    assert_eq!(shown(&h, "hyphenation", "en-US"), "hy-phen-ation");
    // (the minimum suffix of 3 keeps "put-er" whole)
    assert_eq!(shown(&h, "Computer", "en-US"), "Com-puter");
}

/// Every libhyphen dictionary of a system's (`KOMPOZ_TEST_HYPHEN_DIR`, else the distribution's) is read, or told
/// to be in an encoding it can't be.
#[test]
fn system_dictionaries_are_read() {
    let dir = std::env::var("KOMPOZ_TEST_HYPHEN_DIR").unwrap_or_else(|_| "/usr/share/hyphen".into());
    let Ok(entries) = std::fs::read_dir(&dir) else {
        eprintln!("no libhyphen dictionaries in {dir}: skipped");
        return;
    };
    let mut read = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().is_none_or(|e| e != "dic") {
            continue;
        }
        // (a link to a dictionary not installed: left out)
        let Ok(dic) = std::fs::read(&path) else { continue };
        match PatternHyphenator::from_libhyphen(&dic, 2, 2, HyphenationLocale::Other) {
            Ok(h) => assert!(h.has_patterns(), "{path:?}"),
            Err(PatternError::UnsupportedEncoding(e)) => eprintln!("{path:?}: {e}"),
            Err(e) => panic!("{path:?}: {e}"),
        }
        read += 1;
    }
    eprintln!("{read} dictionaries read");
}

/// A paragraph of `Hyphens.Auto` text hyphenated by patterns; soft hyphens by the system's map with or without
/// patterns.
#[test]
fn paragraphs_hyphenate_with_patterns() {
    let m = TextMeasurer::new(Rc::new(FakeFontFamilyResolver::new()), Density::new(1.0, 1.0), LayoutDirection::Ltr, 8);
    let lay = |text: &str| {
        let style = TextStyle {
            font_size: 10.0.sp(),
            hyphens: Hyphens::Auto,
            locale_list: Some(LocaleList::from_tags("en")),
            ..TextStyle::Default
        };
        m.measure_with(
            text,
            style,
            TextOverflow::Clip,
            true,
            DefaultMaxLines,
            Vec::new(),
            Constraints::new(0, 50, 0, Constraints::Infinity),
            LayoutDirection::Ltr,
            m.default_density(),
            m.default_font_family_resolver().clone(),
            false,
        )
    };
    let lines = |r: &TextLayoutResult| {
        (0..r.line_count())
            .map(|i| r.layout_input.text.text()[r.get_line_start(i)..r.get_line_end(i, true)].to_string())
            .collect::<Vec<_>>()
    };
    let map = HyphenatorMap::without_platform_patterns();
    map.add("en", Arc::new(english()));
    set_hyphenator(Some(Rc::new(map)));
    let r = lay("a hyphenation");
    set_hyphenator(None);
    // 50 px, 5 px a character: "a hyphen‐" is 45 px.
    assert_eq!(lines(&r), ["a hyphen", "ation"]);
    // The system's map breaks at soft hyphens whatever patterns the platform has.
    let r = lay("aaaa\u{00AD}bbbbbbbb");
    assert_eq!(lines(&r), ["aaaa\u{00AD}", "bbbbbbbb"]);
}
