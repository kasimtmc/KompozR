//! Languages as containers keep them.

/// A container's language (ISO 639-2, as MP4 and Matroska keep it: `fre`, `fra`, `tur`) as BCP 47 says it, its
/// shortest form (`fr`, `tr`: what ExoPlayer's tracks give); none for undetermined.
#[doc(hidden)]
pub fn bcp47(language: &str) -> Option<String> {
    let l = language.trim().to_ascii_lowercase();
    if l.is_empty() || l == "und" || l == "mis" || l == "zxx" {
        return None;
    }
    const PAIRS: [(&str, &str); 56] = [
        ("eng", "en"),
        ("fre", "fr"),
        ("fra", "fr"),
        ("tur", "tr"),
        ("ger", "de"),
        ("deu", "de"),
        ("spa", "es"),
        ("ita", "it"),
        ("por", "pt"),
        ("rus", "ru"),
        ("jpn", "ja"),
        ("kor", "ko"),
        ("chi", "zh"),
        ("zho", "zh"),
        ("ara", "ar"),
        ("hin", "hi"),
        ("dut", "nl"),
        ("nld", "nl"),
        ("swe", "sv"),
        ("nor", "no"),
        ("dan", "da"),
        ("fin", "fi"),
        ("pol", "pl"),
        ("cze", "cs"),
        ("ces", "cs"),
        ("gre", "el"),
        ("ell", "el"),
        ("heb", "he"),
        ("hun", "hu"),
        ("ind", "id"),
        ("tha", "th"),
        ("vie", "vi"),
        ("ukr", "uk"),
        ("rum", "ro"),
        ("ron", "ro"),
        ("bul", "bg"),
        ("hrv", "hr"),
        ("srp", "sr"),
        ("slo", "sk"),
        ("slk", "sk"),
        ("slv", "sl"),
        ("per", "fa"),
        ("fas", "fa"),
        ("may", "ms"),
        ("msa", "ms"),
        ("cat", "ca"),
        ("baq", "eu"),
        ("eus", "eu"),
        ("glg", "gl"),
        ("ice", "is"),
        ("isl", "is"),
        ("aze", "az"),
        ("kur", "ku"),
        ("ben", "bn"),
        ("urd", "ur"),
        ("tam", "ta"),
    ];
    let (head, rest) = l.split_once(['-', '_']).map_or((l.as_str(), None), |(h, r)| (h, Some(r)));
    let head = PAIRS.iter().find(|(three, _)| *three == head).map_or(head, |(_, two)| two);
    Some(match rest {
        Some(r) => format!("{head}-{}", r.to_ascii_uppercase()),
        None => head.to_string(),
    })
}

/// The languages of old QuickTime files' codes (Macintosh language codes), as ISO 639-2.
const MACINTOSH: [&str; 24] = [
    "eng", "fra", "deu", "ita", "nld", "swe", "spa", "dan", "por", "nor", "heb", "jpn", "ara", "fin", "ell", "isl",
    "mlt", "tur", "hrv", "zho", "urd", "hin", "tha", "kor",
];

/// An MP4 track's language code (`mdhd`'s): three letters packed, or QuickTime's Macintosh code.
pub fn mp4_language(code: u16) -> Option<String> {
    if code < 0x400 {
        return MACINTOSH.get(usize::from(code)).and_then(|l| bcp47(l));
    }
    let letters: String = [10, 5, 0].map(|shift| char::from(((code >> shift) & 0x1f) as u8 + 0x60)).iter().collect();
    letters.bytes().all(|b| b.is_ascii_lowercase()).then(|| bcp47(&letters)).flatten()
}
