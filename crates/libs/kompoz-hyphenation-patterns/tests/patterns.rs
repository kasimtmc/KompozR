//! The languages the crate carries, found by the hyphenator map through the linked section as `Hyphens.Auto` finds
//! them; a feature's language there only when it is enabled. (`cargo test -p kompoz-hyphenation-patterns` checks
//! every language; `--no-default-features --features en-us,tr` the gating.)

use kompoz_text::intl::Locale;
use kompoz_text::line_break::linked_patterns;
use kompoz_text::line_break::{HyphenationLocale, HyphenationType, Hyphenator, HyphenatorMap, PatternHyphenator};
use std::collections::BTreeSet;

/// `word` with a `-` at each of its points as `h` hyphenates it in `locale`.
fn shown_by(h: &dyn Hyphenator, word: &str, locale: &str) -> String {
    let points = h.hyphenate(word, &Locale::new(locale));
    let mut out = String::new();
    for (i, c) in word.char_indices() {
        if points.iter().any(|&(at, t)| at == i && t != HyphenationType::DontBreak) {
            out.push('-');
        }
        out.push(c);
    }
    out
}

/// `word` as the map hyphenates it in `locale`, the platform's patterns left out: the crate's patterns only.
fn shown(word: &str, locale: &str) -> String {
    shown_by(&HyphenatorMap::without_platform_patterns(), word, locale)
}

/// The tags of the program's patterns.
fn linked_tags() -> BTreeSet<&'static str> {
    linked_patterns().iter().map(|p| p.tag).collect()
}

/// American English: Android's patterns and exceptions (`hy-phen-a-tion` is one), three letters kept at the end.
#[cfg(feature = "en-us")]
#[test]
fn american_english_is_hyphenated() {
    assert_eq!(shown("hyphenation", "en-US"), "hy-phen-a-tion");
    assert_eq!(shown("computer", "en-US"), "com-puter");
    assert_eq!(shown("Hyphenation", "en-PR"), "Hy-phen-a-tion");
}

/// Turkish (hyph-utf8's, LPPL): its syllables, its dotted and dotless i in either case.
#[cfg(feature = "tr")]
#[test]
fn turkish_is_hyphenated() {
    assert_eq!(shown("kitaplık", "tr"), "ki-tap-lık");
    assert_eq!(shown("bilgisayarlarımızdan", "tr-TR"), "bil-gi-sa-yar-la-rı-mız-dan");
    assert_eq!(shown("İstanbul", "tr-TR"), "İs-tan-bul");
    assert_eq!(shown("ISPARTA", "tr"), "IS-PAR-TA");
}

/// German: its 1996 orthography for `de` (Android's alias), Android's files.
#[cfg(feature = "de-1996")]
#[test]
fn german_is_hyphenated() {
    assert_eq!(shown("Silbentrennung", "de-DE"), "Sil-ben-tren-nung");
    assert_eq!(shown("Donaudampfschifffahrt", "de-AT"), "Do-nau-dampf-schiff-fahrt");
}

/// French, Russian (hyph-utf8's: Android's is LGPL), Dutch, and Serbian through the aliases of the Serbo-Croatian
/// patterns.
#[test]
fn other_languages_are_hyphenated() {
    #[cfg(feature = "fr")]
    assert_eq!(shown("hyphénation", "fr-FR"), "hy-phé-na-tion");
    #[cfg(feature = "ru")]
    assert_eq!(shown("университет", "ru-RU"), "уни-вер-си-тет");
    #[cfg(feature = "nl")]
    assert_eq!(shown("woordafbreking", "nl"), "woord-af-bre-king");
    #[cfg(feature = "sh-latn")]
    assert_eq!(shown("rastavljanje", "sr-Latn-RS"), "ra-sta-vlja-nje");
    #[cfg(feature = "sh-cyrl")]
    assert_eq!(shown("растављање", "sr"), "ра-ста-вља-ње");
}

/// The patterns the program has are this build's languages, each once, whatever was also added explicitly; a
/// language whose feature isn't enabled isn't there, and its words aren't hyphenated.
#[test]
fn only_the_enabled_languages_are_there() {
    let build: BTreeSet<&str> = kompoz_hyphenation_patterns::languages().collect();
    assert_eq!(linked_tags(), build);
    kompoz_hyphenation_patterns::register();
    assert_eq!(linked_patterns().len(), build.len());
    for (tag, enabled) in [
        ("en-us", cfg!(feature = "en-us")),
        ("tr", cfg!(feature = "tr")),
        ("de-1996", cfg!(feature = "de-1996")),
        ("ru", cfg!(feature = "ru")),
    ] {
        assert_eq!(build.contains(tag), enabled, "{tag}");
        assert_eq!(kompoz_hyphenation_patterns::hyphenator(tag).is_some(), enabled, "{tag}");
    }
    #[cfg(not(feature = "de-1996"))]
    assert_eq!(shown("Silbentrennung", "de-DE"), "Silbentrennung");
    #[cfg(not(feature = "tr"))]
    assert_eq!(shown("kitaplık", "tr"), "kitaplık");
    #[cfg(not(any(feature = "en-us", feature = "en-gb")))]
    assert_eq!(shown("hyphenation", "en-US"), "hyphenation");
}

/// A private use tag is no locale's: an app aliases a language to it.
#[cfg(feature = "la-x-classic")]
#[test]
fn private_use_tags_are_reached_by_aliases() {
    let map = HyphenatorMap::without_platform_patterns();
    map.add_alias("la", "la-x-classic");
    assert_ne!(shown_by(&map, "philosophia", "la"), "philosophia");
}

/// Every language's `.hyb` file hyphenates as its TeX patterns do, read by kompoz-text's own trie of text patterns
/// (where the repository's sources are: the package has only the `.hyb` files): each exception's word, and each
/// pattern's letters as a word and run together with the next one's.
#[test]
fn every_language_hyphenates_as_its_tex_patterns() {
    let sources = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("sources");
    if !sources.is_dir() {
        eprintln!("no sources (a package): skipped");
        return;
    }
    for patterns in kompoz_hyphenation_patterns::KOMPOZ_HYPHENATION {
        let tag = patterns.tag;
        let read = |ext: &str| std::fs::read_to_string(sources.join(tag).join(format!("hyph-{tag}.{ext}.txt")));
        let (pat, chr) = (read("pat").unwrap(), read("chr").unwrap());
        let hyp = read("hyp").unwrap_or_default();
        let hyb = kompoz_hyphenation_patterns::hyphenator(tag).expect(tag);
        assert!(hyb.has_patterns(), "{tag}");
        let (prefix, suffix) = (patterns.min_prefix, patterns.min_suffix);
        // (the alphabet as mk_hyb_file.py reads it: a line's letters past its upper case left out where that is more
        // than one letter)
        let chr: String = chr
            .lines()
            .map(|l| {
                let letters: Vec<char> = l.trim().chars().collect();
                let kept: String = if letters.len() > 2 && l.trim() != "ßSS" {
                    letters[..1].iter().collect()
                } else {
                    l.trim().into()
                };
                format!("{kept}{}\n", if kept.chars().count() == 1 { kept.as_str() } else { "" })
            })
            .collect();
        let text =
            PatternHyphenator::from_tex(&pat, &hyp, Some(&chr), prefix, suffix, HyphenationLocale::Other).expect(tag);
        let mut words: Vec<String> = hyp.lines().map(|w| w.trim().replace('-', "")).collect();
        let letters: Vec<String> = pat
            .lines()
            .map(|p| p.trim().chars().filter(|c| !c.is_ascii_digit() && *c != '.').collect::<String>())
            .filter(|w| !w.is_empty())
            .collect();
        for pair in letters.windows(2) {
            words.push(pair[0].clone());
            words.push(format!("{}{}", pair[0], pair[1]));
        }
        let mut differ = 0;
        for word in &words {
            if word.is_empty() {
                continue;
            }
            let (a, b) = (shown_by(&hyb, word, tag), shown_by(&text, word, tag));
            if a != b {
                differ += 1;
                if differ <= 5 {
                    eprintln!("{tag}: {word}: .hyb {a}, text {b}");
                }
            }
        }
        assert_eq!(differ, 0, "{tag}: {differ} of {} words hyphenated otherwise", words.len());
    }
}
