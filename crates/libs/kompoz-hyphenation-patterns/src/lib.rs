//! (stage 20) KompozR's hyphenation patterns: what `Hyphens.Auto` hyphenates with where the platform has no patterns
//! of the text's language (Windows and the web have none, Linux only the languages whose `hyphen-*` dictionaries are
//! installed), and the same patterns as Android's everywhere. Linked into a program (the umbrella's
//! `hyphenation-patterns`, or this crate added and anchored with
//! [`link_hyphenation_patterns!`](kompoz_text::link_hyphenation_patterns)), its languages are found by
//! [`HyphenatorMap`](kompoz_text::line_break::HyphenatorMap) — after the patterns the app [adds](kompoz_text::line_break::HyphenatorMap::add),
//! before the platform's.
//!
//! Each language is a minikin `.hyb` file (`data/`, made by `cargo xtask hyphen-patterns` from the TeX patterns as
//! AOSP's `mk_hyb_file.py` makes Android's) behind a feature named after its tag (`en-us`, `de-1996`, `tr`, …):
//! `all` (the default) is every language; `default-features = false` and the languages wanted link only those.
//! Android's languages are Android's own files, with Android's fewest letters before and after a point and its
//! aliases (`de` → `de-1996`, `en` → `en-gb`); Russian and Swedish, whose Android files are LGPL and MPL, and the other
//! languages of hyph-utf8 whose licences are permissive (Turkish, Esperanto, Icelandic, Serbo-Croatian — Serbian and
//! Bosnian — and more) are hyph-utf8's. A tag of a private use (`la-x-classic`, `fi-x-school`) is no locale's: an
//! app gives it one with [`add_alias`](kompoz_text::line_break::HyphenatorMap::add_alias) (`la` → `la-x-classic`).
//!
//! The patterns' licences (MIT, BSD, LPPL, the Unicode data licence and other permissive ones; none under the GPL,
//! the LGPL or the MPL) and their notices are in the crate's `THIRD-PARTY-NOTICES.txt`, which an app distributing
//! them carries with its other notices.
//!
//! Where a program has no linked section (a static library handed to another linker, a target with none of the
//! object formats), [`register`] adds this build's languages explicitly.

mod languages;

pub use kompoz_text::line_break::HyphenationPatterns;
pub use languages::*;

use kompoz_text::line_break::{HyphenationLocale, PatternHyphenator};

/// Adds this build's languages to the program's patterns explicitly ([`add_patterns`](kompoz_text::line_break::add_patterns)):
/// where the program has no linked section. A language there already is kept once.
pub fn register() {
    for patterns in KOMPOZ_HYPHENATION {
        kompoz_text::line_break::add_patterns(patterns);
    }
}

/// The tags of this build's languages (its features'), in the table's order.
pub fn languages() -> impl Iterator<Item = &'static str> {
    KOMPOZ_HYPHENATION.iter().map(|p| p.tag)
}

/// The hyphenator of one of this build's languages (its tag, any case), with its fewest letters before and after a
/// point: to hyphenate with directly, or to [add](kompoz_text::line_break::HyphenatorMap::add) under another tag.
pub fn hyphenator(tag: &str) -> Option<PatternHyphenator> {
    let tag = tag.to_ascii_lowercase();
    let patterns = KOMPOZ_HYPHENATION.iter().find(|p| p.tag == tag)?;
    let language = tag.split('-').next().unwrap_or("");
    PatternHyphenator::from_static_hyb(
        patterns.hyb,
        patterns.min_prefix,
        patterns.min_suffix,
        HyphenationLocale::of_language(language),
    )
    .ok()
}
