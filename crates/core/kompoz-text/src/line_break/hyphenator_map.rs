//! Which hyphenation a locale gets (minikin's HyphenatorMap with Android's table of languages, android_text_Hyphenator):
//! the languages Android hyphenates and the fewest letters each keeps before and after a point, Android's aliases
//! (English locales to British or American English, German to its 1996 orthography, scripts to the patterns of their
//! main language), looked up from the most specific tag down to the language and then the script, as minikin does;
//! each language's patterns, when first asked for, given by the app ([`HyphenatorMap::add`]), else carried by the
//! program (stage 20: a pattern library's, kompoz-hyphenation-patterns, [`HyphenationPatterns`](super::HyphenationPatterns)
//! — its languages and aliases beside Android's), else read from the platform — Android's own
//! (`/system/usr/hyphen-data`), the system's libhyphen dictionaries on Linux and the BSDs, CoreFoundation's
//! hyphenation on macOS and iOS; a locale without any broken after hyphens and soft hyphens only.
//!
//! (stage 20) The table is Android 16's (AOSP main of 2026: Greek, Dutch, Polish, Russian and Ukrainian with patterns,
//! the Indic languages keeping two letters on each side).

use super::linked_patterns::{HyphenationPatterns, linked_patterns};
use super::patterns::{HyphenationLocale, PatternHyphenator};
use super::{HyphenationType, Hyphenator};
use crate::intl::Locale;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

/// A hyphenator the map may share between threads.
pub type SharedHyphenator = Arc<dyn Hyphenator + Send + Sync>;

/// The languages Android hyphenates with pattern files, and the fewest characters a hyphenated word keeps before
/// its first point and after its last (android_text_Hyphenator.cpp's addHyphenator).
const LANGUAGES: &[(&str, usize, usize)] = &[
    ("af", 1, 1),
    ("as", 2, 2),
    ("be", 2, 2),
    ("bg", 2, 2),
    ("bn", 2, 2),
    ("cs", 2, 2),
    ("cu", 1, 2),
    ("cy", 2, 3),
    ("da", 2, 2),
    ("de-1901", 2, 2),
    ("de-1996", 2, 2),
    ("de-ch-1901", 2, 2),
    ("el", 1, 1),
    ("en-gb", 2, 3),
    ("en-us", 2, 3),
    ("es", 2, 2),
    ("et", 2, 3),
    ("eu", 2, 2),
    ("fr", 2, 3),
    ("ga", 2, 3),
    ("gl", 2, 2),
    ("gu", 2, 2),
    ("hi", 2, 2),
    ("hr", 2, 2),
    ("hu", 2, 2),
    ("hy", 2, 2),
    ("it", 2, 2),
    ("ka", 1, 2),
    ("kn", 2, 2),
    ("la", 2, 2),
    ("lt", 2, 2),
    ("lv", 2, 2),
    ("ml", 2, 2),
    ("mn-cyrl", 2, 2),
    ("mr", 2, 2),
    ("nb", 2, 2),
    ("nl", 2, 2),
    ("nn", 2, 2),
    ("or", 2, 2),
    ("pa", 2, 2),
    ("pl", 2, 2),
    ("pt", 2, 3),
    ("ru", 2, 2),
    ("sk", 2, 2),
    ("sl", 2, 2),
    ("sq", 2, 2),
    ("sv", 1, 2),
    ("ta", 2, 2),
    ("te", 2, 2),
    ("tk", 2, 2),
    ("uk", 2, 2),
    ("und-ethi", 1, 1),
];

/// The languages Android hyphenates by rules alone, no pattern file (addHyphenatorWithoutPatternFile): Catalan's
/// `l·l`.
const RULES_ONLY: &[(&str, usize, usize)] = &[("ca", 2, 2)];

/// Android's aliases (addHyphenatorAlias): the English locales CLDR doesn't parent to en-001 to American English,
/// the others to British; German to its 1996 orthography, Liechtenstein's 1901 one to Switzerland's; Norwegian to
/// Bokmål; Mongolian to Cyrillic; the languages likely written in Ethiopic to its script's patterns; the Indic
/// scripts to their main language's patterns (script-based, not linguistic).
const ALIASES: &[(&str, &str)] = &[
    ("en-as", "en-us"),
    ("en-gu", "en-us"),
    ("en-mh", "en-us"),
    ("en-mp", "en-us"),
    ("en-pr", "en-us"),
    ("en-um", "en-us"),
    ("en-vi", "en-us"),
    ("en", "en-gb"),
    ("de", "de-1996"),
    ("de-li-1901", "de-ch-1901"),
    ("no", "nb"),
    ("mn", "mn-cyrl"),
    ("am", "und-ethi"),
    ("byn", "und-ethi"),
    ("gez", "und-ethi"),
    ("ti", "und-ethi"),
    ("wal", "und-ethi"),
    ("und-beng", "bn"),
    ("und-deva", "hi"),
    ("und-gujr", "gu"),
    ("und-guru", "pa"),
    ("und-knda", "kn"),
    ("und-mlym", "ml"),
    ("und-orya", "or"),
    ("und-taml", "ta"),
    ("und-telu", "te"),
];

/// The script a language is likely written in where its tag doesn't say (CLDR's likely subtags), for the languages
/// whose script decides their hyphenation (the scripts above) and that have none of their own.
fn likely_script(language: &str) -> &'static str {
    match language {
        "ne" | "sa" | "mai" | "bho" | "kok" | "new" | "doi" | "brx" | "mag" | "hne" | "raj" => "deva",
        "mni" | "syl" => "beng",
        "tig" => "ethi",
        _ => "",
    }
}

/// The hyphenation of each locale (minikin's HyphenatorMap): what the app added, then Android's table of
/// languages and aliases with the patterns the program carries (stage 20) or else the platform's; a locale is looked
/// up by its tag from the most specific down to its language, then its script (`und-Deva`), and gets a hyphenator
/// without patterns where none is found.
pub struct HyphenatorMap {
    added: Mutex<HashMap<String, SharedHyphenator>>,
    aliases: Mutex<HashMap<String, String>>,
    loaded: Mutex<HashMap<String, Option<SharedHyphenator>>>,
    resolved: Mutex<HashMap<String, SharedHyphenator>>,
    carried: Mutex<Option<Carried>>,
    platform: bool,
}

/// The patterns the program carries ([`linked_patterns`]) by tag, and their aliases; the hyphenators made of them.
#[derive(Default)]
struct Carried {
    patterns: HashMap<&'static str, &'static HyphenationPatterns>,
    aliases: HashMap<&'static str, &'static str>,
    made: HashMap<&'static str, Option<SharedHyphenator>>,
}

impl Carried {
    fn new() -> Carried {
        let mut carried = Carried::default();
        for p in linked_patterns() {
            carried.patterns.insert(p.tag, p);
            for &alias in p.aliases {
                carried.aliases.entry(alias).or_insert(p.tag);
            }
        }
        carried
    }
}

impl HyphenatorMap {
    /// Android's table, its patterns read from the platform when first asked for.
    pub fn new() -> HyphenatorMap {
        HyphenatorMap::with_platform(true)
    }

    /// Android's table without the platform's patterns: only what is [added](Self::add) (and what the program
    /// carries) has patterns.
    pub fn without_platform_patterns() -> HyphenatorMap {
        HyphenatorMap::with_platform(false)
    }

    fn with_platform(platform: bool) -> HyphenatorMap {
        HyphenatorMap {
            added: Mutex::new(HashMap::new()),
            aliases: Mutex::new(HashMap::new()),
            loaded: Mutex::new(HashMap::new()),
            resolved: Mutex::new(HashMap::new()),
            carried: Mutex::new(None),
            platform,
        }
    }

    /// The map `Hyphens.Auto` hyphenates with unless a thread installs another hyphenator
    /// ([`set_hyphenator`](super::set_hyphenator)).
    pub fn system() -> &'static HyphenatorMap {
        static SYSTEM: OnceLock<HyphenatorMap> = OnceLock::new();
        SYSTEM.get_or_init(HyphenatorMap::new)
    }

    /// Gives the locales of `language_tag` (and those falling back to it) `hyphenator`, over the program's and the
    /// platform's (patterns an app ships for a platform that has none, as Windows and the web).
    pub fn add(&self, language_tag: &str, hyphenator: SharedHyphenator) {
        self.added.lock().expect("hyphenators").insert(language_tag.to_ascii_lowercase(), hyphenator);
        self.resolved.lock().expect("hyphenators").clear();
    }

    /// (stage 20) The patterns the program carries changed ([`add_patterns`](super::add_patterns)): looked up afresh.
    pub(crate) fn patterns_changed(&self) {
        *self.carried.lock().expect("hyphenators") = None;
        self.resolved.lock().expect("hyphenators").clear();
    }

    /// The hyphenator of the program's patterns of exactly `tag` (`Ok`), or the tag their aliases make it (`Err`).
    fn carried(&self, tag: &str) -> Result<Option<SharedHyphenator>, &'static str> {
        let mut guard = self.carried.lock().expect("hyphenators");
        let carried = guard.get_or_insert_with(Carried::new);
        if let Some(&patterns) = carried.patterns.get(tag) {
            let made = carried.made.entry(patterns.tag).or_insert_with(|| {
                let language = tag.split('-').next().unwrap_or("");
                let locale = HyphenationLocale::of_language(language);
                PatternHyphenator::from_static_hyb(patterns.hyb, patterns.min_prefix, patterns.min_suffix, locale)
                    .ok()
                    .map(|h| Arc::new(h) as SharedHyphenator)
            });
            return Ok(made.clone());
        }
        match carried.aliases.get(tag) {
            Some(&to) => Err(to),
            None => Ok(None),
        }
    }

    /// Makes `from` (a language tag) hyphenate as `to` does.
    pub fn add_alias(&self, from: &str, to: &str) {
        self.aliases.lock().expect("hyphenators").insert(from.to_ascii_lowercase(), to.to_ascii_lowercase());
        self.resolved.lock().expect("hyphenators").clear();
    }

    /// The hyphenator of `locale` (minikin's HyphenatorMap::lookup).
    pub fn lookup(&self, locale: &Locale) -> SharedHyphenator {
        let key = locale.to_language_tag().to_ascii_lowercase();
        if let Some(h) = self.resolved.lock().expect("hyphenators").get(&key) {
            return h.clone();
        }
        let found = lookup_tags(locale).iter().find_map(|tag| self.find(tag, 0)).unwrap_or_else(|| {
            Arc::new(PatternHyphenator::without_patterns(2, 2, HyphenationLocale::Other)) as SharedHyphenator
        });
        self.resolved.lock().expect("hyphenators").insert(key, found.clone());
        found
    }

    /// The hyphenator of exactly `tag` (lower case), through aliases.
    fn find(&self, tag: &str, depth: usize) -> Option<SharedHyphenator> {
        if let Some(h) = self.added.lock().expect("hyphenators").get(tag) {
            return Some(h.clone());
        }
        let alias = self.aliases.lock().expect("hyphenators").get(tag).cloned();
        if let Some(to) = alias.or_else(|| ALIASES.iter().find(|a| a.0 == tag).map(|a| a.1.to_string()))
            && depth < 4
        {
            return self.find(&to, depth + 1);
        }
        match self.carried(tag) {
            Ok(Some(h)) => return Some(h),
            Err(to) if depth < 4 => return self.find(to, depth + 1),
            _ => {}
        }
        let language = tag.split('-').next().unwrap_or("");
        if let Some(&(_, prefix, suffix)) = RULES_ONLY.iter().find(|l| l.0 == tag) {
            let rules = PatternHyphenator::without_patterns(prefix, suffix, HyphenationLocale::of_language(language));
            return Some(Arc::new(rules));
        }
        let &(_, prefix, suffix) = LANGUAGES.iter().find(|l| l.0 == tag)?;
        if !self.platform {
            return None;
        }
        let mut loaded = self.loaded.lock().expect("hyphenators");
        loaded
            .entry(tag.to_string())
            .or_insert_with(|| platform::load(tag, prefix, suffix, HyphenationLocale::of_language(language)))
            .clone()
    }
}

impl Default for HyphenatorMap {
    fn default() -> HyphenatorMap {
        HyphenatorMap::new()
    }
}

/// Hyphenates a word as its locale's hyphenator does.
impl Hyphenator for HyphenatorMap {
    fn hyphenate(&self, word: &str, locale: &Locale) -> Vec<(usize, HyphenationType)> {
        self.lookup(locale).hyphenate(word, locale)
    }
}

/// A language's own hyphenator: its points whatever the locale asked.
impl Hyphenator for PatternHyphenator {
    fn hyphenate(&self, word: &str, _locale: &Locale) -> Vec<(usize, HyphenationType)> {
        self.points(word)
    }
}

/// The tags a locale is looked up by, most specific first (minikin's HyphenatorMap::lookupInternal): language,
/// script, region and variant, then without the variant, the region, both, and the script; then the script alone
/// (`und-<script>`; the script a language is likely written in where its tag gives none).
fn lookup_tags(locale: &Locale) -> Vec<String> {
    let language = locale.language().to_ascii_lowercase();
    let given_script = locale.script().to_ascii_lowercase();
    let script = if given_script.is_empty() { likely_script(&language).to_string() } else { given_script };
    let region = locale.region().to_ascii_lowercase();
    let variant: String = locale
        .language_identifier()
        .variants
        .iter()
        .map(|v| v.as_str().to_ascii_lowercase())
        .collect::<Vec<_>>()
        .join("-");
    let join = |parts: &[&str]| parts.iter().filter(|p| !p.is_empty()).copied().collect::<Vec<_>>().join("-");
    let mut tags: Vec<String> = Vec::new();
    for (s, r, v) in [
        (true, true, true),
        (true, true, false),
        (true, false, true),
        (true, false, false),
        (false, true, true),
        (false, true, false),
        (false, false, true),
        (false, false, false),
    ] {
        let wanted = [(s, &script), (r, &region), (v, &variant)];
        if wanted.iter().any(|(on, part)| *on && part.is_empty()) {
            continue;
        }
        let parts: Vec<&str> = std::iter::once(language.as_str())
            .chain(wanted.iter().filter(|(on, _)| *on).map(|(_, p)| p.as_str()))
            .collect();
        let tag = join(&parts);
        if !tags.contains(&tag) {
            tags.push(tag);
        }
    }
    if !script.is_empty() {
        tags.push(format!("und-{script}"));
    }
    tags
}

/// Where each platform's patterns come from.
mod platform {
    #[allow(unused_imports)]
    use super::{HyphenationLocale, PatternHyphenator, SharedHyphenator};
    #[allow(unused_imports)]
    use std::sync::Arc;

    /// Android's own patterns (what minikin reads): `/system/usr/hyphen-data/hyph-<tag>.hyb`.
    #[cfg(target_os = "android")]
    pub(super) fn load(tag: &str, prefix: usize, suffix: usize, locale: HyphenationLocale) -> Option<SharedHyphenator> {
        let data = std::fs::read(format!("/system/usr/hyphen-data/hyph-{tag}.hyb")).ok()?;
        let h = PatternHyphenator::from_hyb(data, prefix, suffix, locale).ok()?;
        Some(Arc::new(h))
    }

    /// The system's libhyphen dictionaries (LibreOffice's and Hunspell's `hyph_*.dic`, from the distribution's
    /// hyphen packages), in the places distributions and Flatpak put them.
    #[cfg(all(unix, not(target_os = "android"), not(target_vendor = "apple")))]
    pub(super) fn load(tag: &str, prefix: usize, suffix: usize, locale: HyphenationLocale) -> Option<SharedHyphenator> {
        const DIRS: &[&str] = &[
            "/usr/share/hyphen",
            "/usr/local/share/hyphen",
            "/usr/share/myspell/dicts",
            "/usr/share/myspell",
            "/app/share/hyphen",
        ];
        let names = super::libhyphen_names(tag);
        for dir in DIRS {
            let Ok(entries) = std::fs::read_dir(dir) else { continue };
            // (a link to a dictionary not installed, Flatpak's locale extensions: left out)
            let mut files: Vec<String> = entries
                .filter_map(|e| e.ok())
                .filter(|e| e.path().exists())
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|f| f.ends_with(".dic"))
                .collect();
            files.sort();
            if let Some(file) = super::pick_libhyphen(&names, &files)
                && let Ok(dic) = std::fs::read(format!("{dir}/{file}"))
                && let Ok(h) = PatternHyphenator::from_libhyphen(&dic, prefix, suffix, locale)
            {
                return Some(Arc::new(h));
            }
        }
        None
    }

    /// CoreFoundation's hyphenation (CFStringGetHyphenationLocationBeforeIndex) where it has the language.
    #[cfg(target_vendor = "apple")]
    pub(super) fn load(tag: &str, prefix: usize, suffix: usize, locale: HyphenationLocale) -> Option<SharedHyphenator> {
        super::super::apple::AppleHyphenator::new(tag, prefix, suffix, locale).map(|h| Arc::new(h) as SharedHyphenator)
    }

    /// Windows and the web give no hyphenation patterns: only what an app adds hyphenates.
    #[cfg(not(any(unix, target_vendor = "apple")))]
    pub(super) fn load(
        _tag: &str,
        _prefix: usize,
        _suffix: usize,
        _locale: HyphenationLocale,
    ) -> Option<SharedHyphenator> {
        None
    }
}

/// The libhyphen dictionary names (`hyph_<name>.dic`) a table tag is in, best first; a prefix (`ll_`) ends the
/// list where any region of the language will do. German's 1996 orthography is libhyphen's German, its Swiss
/// 1901 one libhyphen's Swiss German; its 1901 orthography isn't in libhyphen.
#[allow(dead_code)]
fn libhyphen_names(tag: &str) -> Vec<String> {
    let mut parts = tag.split('-');
    let language = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();
    match tag {
        "de-1996" => return vec!["de_DE".into(), "de_AT".into(), "de".into()],
        "de-ch-1901" => return vec!["de_CH".into()],
        "de-1901" => return Vec::new(),
        "mn-cyrl" => return vec!["mn_MN".into(), "mn-Cyrl_MN".into(), "mn".into(), "mn_".into()],
        _ => {}
    }
    let mut names = Vec::new();
    if let Some(region) = rest.iter().find(|p| p.len() == 2) {
        names.push(format!("{language}_{}", region.to_ascii_uppercase()));
    } else if rest.is_empty() {
        names.push(format!("{language}_{}", language.to_ascii_uppercase()));
        names.push(language.to_string());
        names.push(format!("{language}_"));
    }
    names
}

/// The dictionary of `files` (sorted) the best of `names` is.
#[allow(dead_code)]
fn pick_libhyphen<'a>(names: &[String], files: &'a [String]) -> Option<&'a String> {
    names.iter().find_map(|name| {
        if name.ends_with('_') {
            files.iter().find(|f| f.starts_with(&format!("hyph_{name}")))
        } else {
            files.iter().find(|f| **f == format!("hyph_{name}.dic"))
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tags_go_from_the_most_specific_to_the_script() {
        let tags = |t: &str| lookup_tags(&Locale::new(t));
        assert_eq!(tags("en-US"), vec!["en-us", "en"]);
        assert_eq!(tags("de-CH-1901"), vec!["de-ch-1901", "de-ch", "de-1901", "de"]);
        assert_eq!(tags("sr-Latn-RS"), vec!["sr-latn-rs", "sr-latn", "sr-rs", "sr", "und-latn"]);
        assert_eq!(tags("ne"), vec!["ne-deva", "ne", "und-deva"]);
    }

    #[test]
    fn libhyphen_names_of_table_tags() {
        assert_eq!(libhyphen_names("en-us"), vec!["en_US"]);
        assert_eq!(libhyphen_names("fr"), vec!["fr_FR", "fr", "fr_"]);
        assert!(libhyphen_names("de-1901").is_empty());
        let files: Vec<String> = ["hyph_de_AT.dic", "hyph_de_CH.dic", "hyph_de_DE.dic", "hyph_pt_BR.dic"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(pick_libhyphen(&libhyphen_names("de-1996"), &files).unwrap(), "hyph_de_DE.dic");
        assert_eq!(pick_libhyphen(&libhyphen_names("de-ch-1901"), &files).unwrap(), "hyph_de_CH.dic");
        assert_eq!(pick_libhyphen(&libhyphen_names("pt"), &files).unwrap(), "hyph_pt_BR.dic");
    }
}
