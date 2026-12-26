//! Knuth–Liang hyphenation (minikin's Hyphenator, what Android's `Hyphens.Auto` hyphenates with): one language's
//! patterns, read from minikin's binary `.hyb` files (Android's `/system/usr/hyphen-data`), from TeX's pattern
//! files (hyph-utf8's `.pat.txt`, `.hyp.txt` and `.chr.txt`) or from libhyphen's `.dic` dictionaries (LibreOffice's
//! and the Linux distributions' `hyph_*.dic`); a word looked up as minikin does (its letters mapped through the
//! patterns' alphabet, the patterns' odd values between the minimum prefix and suffix its hyphenation points, of
//! the type its script hyphenates with), and a word the patterns can't take (a letter outside their alphabet, a
//! hyphen or a soft hyphen in it) broken after its hyphens and soft hyphens only, as minikin breaks it.

use super::HyphenationType;
use icu_properties::CodePointMapData;
use icu_properties::props::{JoiningType, Script};
use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

const CHAR_HYPHEN_MINUS: char = '\u{002D}';
const CHAR_SOFT_HYPHEN: char = '\u{00AD}';
const CHAR_MIDDLE_DOT: char = '\u{00B7}';
const CHAR_HYPHEN: char = '\u{2010}';

/// The longest word minikin looks up in patterns, its two word-edge marks included.
const MAX_HYPHENATED_SIZE: usize = 64;

/// Languages whose hyphenation minikin treats apart (minikin's HyphenationLocale): Catalan's `l·l` broken as
/// `l-` `l`, a hard hyphen repeated on the next line in Polish, Slovenian and Portuguese.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum HyphenationLocale {
    #[default]
    Other,
    Catalan,
    Polish,
    Slovenian,
    Portuguese,
}

impl HyphenationLocale {
    /// The one a language (a BCP 47 tag's language subtag) is.
    pub fn of_language(language: &str) -> HyphenationLocale {
        match language {
            "ca" => HyphenationLocale::Catalan,
            "pl" => HyphenationLocale::Polish,
            "sl" => HyphenationLocale::Slovenian,
            "pt" => HyphenationLocale::Portuguese,
            _ => HyphenationLocale::Other,
        }
    }
}

/// Why pattern data couldn't be read.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PatternError {
    /// A `.hyb` file that isn't one (its magic number, a table's version, an offset out of the file).
    BadHyb(String),
    /// A dictionary in an encoding other than UTF-8 and ISO 8859-1.
    UnsupportedEncoding(String),
    /// A pattern that isn't one (a value of two digits, a letter out of the alphabet given).
    BadPattern(String),
}

impl fmt::Display for PatternError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            PatternError::BadHyb(why) => write!(f, "not a hyphenation (.hyb) file: {why}"),
            PatternError::UnsupportedEncoding(e) => write!(f, "hyphenation dictionary in an unsupported encoding: {e}"),
            PatternError::BadPattern(p) => write!(f, "not a hyphenation pattern: {p}"),
        }
    }
}

impl std::error::Error for PatternError {}

/// One language's hyphenation (minikin's Hyphenator): its patterns (none for a language hyphenated by rules only,
/// as Android's Catalan and Polish), the fewest letters a hyphenated word keeps before its first and after its
/// last point (Android's per-language minimums), and its language's special cases.
#[derive(Clone)]
pub struct PatternHyphenator {
    patterns: Option<Patterns>,
    min_prefix: usize,
    min_suffix: usize,
    locale: HyphenationLocale,
}

impl fmt::Debug for PatternHyphenator {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let kind = match &self.patterns {
            None => "none",
            Some(Patterns::Hyb(_)) => "hyb",
            Some(Patterns::Table(_)) => "table",
        };
        write!(
            f,
            "PatternHyphenator(patterns={kind}, min_prefix={}, min_suffix={}, locale={:?})",
            self.min_prefix, self.min_suffix, self.locale
        )
    }
}

/// Patterns as they were read: a `.hyb` file's tables as they are, or a trie built from text patterns.
#[derive(Clone)]
enum Patterns {
    Hyb(Arc<Hyb>),
    Table(Arc<Table>),
}

impl PatternHyphenator {
    /// No patterns: words broken after their hyphens and soft hyphens only (and Catalan's `l·l`), as minikin's
    /// hyphenators of Catalan and Polish and its hyphenator of languages it has no patterns for.
    pub fn without_patterns(min_prefix: usize, min_suffix: usize, locale: HyphenationLocale) -> PatternHyphenator {
        PatternHyphenator { patterns: None, min_prefix, min_suffix, locale }
    }

    /// From a minikin `.hyb` file (what Android's `/system/usr/hyphen-data/hyph-*.hyb` are; AOSP's
    /// `mk_hyb_file.py` makes them from TeX patterns).
    pub fn from_hyb(
        data: impl Into<Arc<[u8]>>,
        min_prefix: usize,
        min_suffix: usize,
        locale: HyphenationLocale,
    ) -> Result<PatternHyphenator, PatternError> {
        let hyb = Hyb::new(HybBytes::Shared(data.into()))?;
        Ok(PatternHyphenator { patterns: Some(Patterns::Hyb(Arc::new(hyb))), min_prefix, min_suffix, locale })
    }

    /// (stage 20) From a minikin `.hyb` file the program carries (`include_bytes!`: what kompoz-hyphenation-patterns
    /// embeds), read where it is, not copied.
    pub fn from_static_hyb(
        data: &'static [u8],
        min_prefix: usize,
        min_suffix: usize,
        locale: HyphenationLocale,
    ) -> Result<PatternHyphenator, PatternError> {
        let hyb = Hyb::new(HybBytes::Static(data))?;
        Ok(PatternHyphenator { patterns: Some(Patterns::Hyb(Arc::new(hyb))), min_prefix, min_suffix, locale })
    }

    /// From TeX patterns as hyph-utf8 gives them (`hyph-*.pat.txt`: patterns such as `.ach4` or `a1b`, white space
    /// between them, `%` comments), the words it hyphenates otherwise (`hyph-*.hyp.txt`: `as-so-ciate`; made
    /// patterns as `mk_hyb_file.py` makes them), and their alphabet (`hyph-*.chr.txt`: a line per letter, its
    /// lower case form first, then the forms that map to it; None: the patterns' letters, their other cases
    /// mapped to them).
    pub fn from_tex(
        patterns: &str,
        exceptions: &str,
        alphabet: Option<&str>,
        min_prefix: usize,
        min_suffix: usize,
        locale: HyphenationLocale,
    ) -> Result<PatternHyphenator, PatternError> {
        let mut table = Table::default();
        if let Some(chr) = alphabet {
            for line in chr.lines() {
                let mut letters = line.trim().chars();
                if let Some(first) = letters.next() {
                    let code = table.code_for(first);
                    for other in letters {
                        table.alphabet.insert(other, code);
                    }
                }
            }
        }
        let fixed_alphabet = alphabet.is_some();
        for pattern in words(patterns) {
            table.add_pattern(pattern, fixed_alphabet)?;
        }
        for exception in words(exceptions) {
            table.add_pattern(&exception_pattern(exception), fixed_alphabet)?;
        }
        if !fixed_alphabet {
            table.fold_cases();
        }
        Ok(PatternHyphenator { patterns: Some(Patterns::Table(Arc::new(table))), min_prefix, min_suffix, locale })
    }

    /// From a libhyphen dictionary (`hyph_*.dic`, LibreOffice's and Hunspell's: its encoding on the first line,
    /// UTF-8 or ISO 8859-1; `LEFTHYPHENMIN` and the other directives, which minikin doesn't read, left out; both
    /// levels of a `NEXTLEVEL` dictionary taken; libhyphen's non-standard patterns, `c1k/k=k,1,1`, which minikin
    /// can't do, left out).
    pub fn from_libhyphen(
        dic: &[u8],
        min_prefix: usize,
        min_suffix: usize,
        locale: HyphenationLocale,
    ) -> Result<PatternHyphenator, PatternError> {
        let first_line_end = dic.iter().position(|&b| b == b'\n').unwrap_or(dic.len());
        let encoding = String::from_utf8_lossy(&dic[..first_line_end]).trim().to_ascii_uppercase();
        let text: String = match encoding.as_str() {
            "UTF-8" | "UTF8" => String::from_utf8_lossy(&dic[first_line_end..]).into_owned(),
            "ISO8859-1" | "ISO-8859-1" => dic[first_line_end..].iter().map(|&b| b as char).collect(),
            _ => return Err(PatternError::UnsupportedEncoding(encoding)),
        };
        let mut table = Table::default();
        for line in text.lines() {
            let line = line.trim();
            let directive = line.split_whitespace().next().unwrap_or("");
            let is_directive = matches!(
                directive,
                "LEFTHYPHENMIN"
                    | "RIGHTHYPHENMIN"
                    | "COMPOUNDLEFTHYPHENMIN"
                    | "COMPOUNDRIGHTHYPHENMIN"
                    | "NEXTLEVEL"
                    | "NOHYPHEN"
            );
            if line.is_empty() || line.starts_with('%') || line.starts_with('#') || is_directive || line.contains('/') {
                continue;
            }
            table.add_pattern(line, false)?;
        }
        table.fold_cases();
        Ok(PatternHyphenator { patterns: Some(Patterns::Table(Arc::new(table))), min_prefix, min_suffix, locale })
    }

    /// The fewest characters a hyphenated word keeps before its first point.
    pub fn min_prefix(&self) -> usize {
        self.min_prefix
    }
    /// The fewest characters a hyphenated word keeps after its last point.
    pub fn min_suffix(&self) -> usize {
        self.min_suffix
    }
    /// Whether it has patterns (else it breaks after hyphens and soft hyphens only).
    pub fn has_patterns(&self) -> bool {
        self.patterns.is_some()
    }

    /// What breaking `word` before each of its characters does (minikin's Hyphenator::hyphenate): the patterns'
    /// points if every letter is in their alphabet (and the word is long enough for the minimums and short enough
    /// for minikin), else breaks after its hyphens and soft hyphens; the first character is never a point.
    pub fn hyphenate_word(&self, word: &str) -> Vec<HyphenationType> {
        let chars: Vec<char> = word.chars().collect();
        let len = chars.len();
        let padded = len + 2;
        if let Some(patterns) = &self.patterns
            && len >= self.min_prefix + self.min_suffix
            && padded <= MAX_HYPHENATED_SIZE
        {
            let mut codes = Vec::with_capacity(padded);
            let value = alphabet_lookup(patterns, &chars, &mut codes);
            if value != HyphenationType::DontBreak {
                return self.hyphenate_from_codes(patterns, &codes, value);
            }
        }
        self.hyphenate_with_no_patterns(&chars)
    }

    /// The points of `word` (byte offsets) and their types: [`hyphenate_word`](Self::hyphenate_word)'s, `DontBreak`s left out.
    pub fn points(&self, word: &str) -> Vec<(usize, HyphenationType)> {
        let types = self.hyphenate_word(word);
        word.char_indices()
            .zip(types)
            .filter(|(_, t)| *t != HyphenationType::DontBreak)
            .map(|((offset, _), t)| (offset, t))
            .collect()
    }

    /// minikin's hyphenateFromCodes: each substring's pattern values maxed into the gaps between the word's
    /// letters (none before the minimum prefix or within the minimum suffix of its end); an odd value a point.
    fn hyphenate_from_codes(&self, patterns: &Patterns, codes: &[u16], value: HyphenationType) -> Vec<HyphenationType> {
        let padded = codes.len();
        let len = padded - 2;
        let mut buffer = vec![0u8; padded];
        let max_offset = padded as isize - self.min_suffix as isize - 1;
        for i in 0..padded - 1 {
            patterns.for_each_match(codes, i, |j, values| {
                let offset = j as isize + 1 - values.len() as isize;
                let start = (self.min_prefix as isize - offset).max(0);
                let end = (values.len() as isize).min(max_offset - offset);
                for k in start..end {
                    let at = (offset + k) as usize;
                    buffer[at] = buffer[at].max(values[k as usize]);
                }
            });
        }
        let mut out = vec![HyphenationType::DontBreak; len];
        for i in self.min_prefix..(max_offset.max(0) as usize).min(len) {
            if buffer[i] & 1 == 1 {
                out[i] = value;
            }
        }
        out
    }

    /// minikin's hyphenateWithNoPatterns: after a hyphen (one that doesn't start the word; repeated on the next
    /// line between Latin letters in Polish, Slovenian and Portuguese), after a soft hyphen (of the type the
    /// script after it hyphenates with; Arabic letters joining across it kept joined), and in Catalan's `l·l`.
    fn hyphenate_with_no_patterns(&self, word: &[char]) -> Vec<HyphenationType> {
        let len = word.len();
        let mut out = vec![HyphenationType::DontBreak; len];
        for i in 1..len {
            let prev = word[i - 1];
            out[i] = if i > 1 && is_line_breaking_hyphen(prev) {
                if (prev == CHAR_HYPHEN_MINUS || prev == CHAR_HYPHEN)
                    && matches!(
                        self.locale,
                        HyphenationLocale::Polish | HyphenationLocale::Slovenian | HyphenationLocale::Portuguese
                    )
                    && script(word[i]) == Script::Latin
                {
                    HyphenationType::BreakAndInsertHyphenAtNextLine
                } else {
                    HyphenationType::BreakAndDontInsertHyphen
                }
            } else if i > 1 && prev == CHAR_SOFT_HYPHEN {
                if script(word[i]) == Script::Arabic {
                    hyphenation_type_for_arabic(word, i)
                } else {
                    hyphenation_type_based_on_script(word[i])
                }
            } else if prev == CHAR_MIDDLE_DOT
                && self.min_prefix < i
                && i + self.min_suffix <= len
                && ((word[i - 2] == 'l' && word[i] == 'l') || (word[i - 2] == 'L' && word[i] == 'L'))
                && self.locale == HyphenationLocale::Catalan
            {
                HyphenationType::BreakAndReplaceWithHyphen
            } else {
                HyphenationType::DontBreak
            };
        }
        out
    }
}

/// Whether `c` is a hyphen a line may break after (minikin's isLineBreakingHyphen).
pub(crate) fn is_line_breaking_hyphen(c: char) -> bool {
    matches!(
        c,
        '\u{002D}'
            | '\u{058A}'
            | '\u{05BE}'
            | '\u{1400}'
            | '\u{2010}'
            | '\u{2013}'
            | '\u{2027}'
            | '\u{2E17}'
            | '\u{2E40}'
    )
}

fn script(c: char) -> Script {
    CodePointMapData::<Script>::new().get(c)
}

/// The hyphen a script hyphenates with (minikin's hyphenationTypeBasedOnScript): none in Kannada, Malayalam, Tamil
/// and Telugu, Armenian's, the maqaf in Hebrew, the Canadian syllabics hyphen, else a hyphen.
pub(crate) fn hyphenation_type_based_on_script(c: char) -> HyphenationType {
    match script(c) {
        Script::Kannada | Script::Malayalam | Script::Tamil | Script::Telugu => {
            HyphenationType::BreakAndDontInsertHyphen
        }
        Script::Armenian => HyphenationType::BreakAndInsertArmenianHyphen,
        Script::Hebrew => HyphenationType::BreakAndInsertMaqaf,
        Script::CanadianAboriginal => HyphenationType::BreakAndInsertUcasHyphen,
        _ => HyphenationType::BreakAndInsertHyphen,
    }
}

/// A break after the soft hyphen before `word[location]` in Arabic (minikin's getHyphTypeForArabic): a joiner kept
/// on both sides where the letters around it join (transparent marks skipped), else a plain hyphen.
fn hyphenation_type_for_arabic(word: &[char], location: usize) -> HyphenationType {
    let joining = CodePointMapData::<JoiningType>::new();
    let next = word[location..].iter().map(|&c| joining.get(c)).find(|&t| t != JoiningType::Transparent);
    if matches!(next, Some(JoiningType::DualJoining | JoiningType::RightJoining | JoiningType::JoinCausing)) {
        let before =
            word[..location - 1].iter().rev().map(|&c| joining.get(c)).find(|&t| t != JoiningType::Transparent);
        if matches!(before, Some(JoiningType::DualJoining | JoiningType::LeftJoining | JoiningType::JoinCausing)) {
            return HyphenationType::BreakAndInsertHyphenAndZwj;
        }
    }
    HyphenationType::BreakAndInsertHyphen
}

/// minikin's alphabetLookup: `codes` the word's letters' codes between two word-edge marks (0); the hyphen the
/// word's script hyphenates with, or `DontBreak` if a letter isn't in the alphabet.
fn alphabet_lookup(patterns: &Patterns, word: &[char], codes: &mut Vec<u16>) -> HyphenationType {
    let mut result = HyphenationType::BreakAndInsertHyphen;
    codes.push(0);
    for &c in word {
        let Some(code) = patterns.code(c) else { return HyphenationType::DontBreak };
        if result == HyphenationType::BreakAndInsertHyphen {
            result = hyphenation_type_based_on_script(c);
        }
        codes.push(code);
    }
    codes.push(0);
    result
}

impl Patterns {
    /// The alphabet's code of `c` (not 0).
    fn code(&self, c: char) -> Option<u16> {
        match self {
            Patterns::Hyb(h) => h.code(c),
            Patterns::Table(t) => t.alphabet.get(&c).copied(),
        }
    }

    /// Each pattern matching `codes[i..=j]` for a `j` from `i` on, given `j` and its values (a value per gap from
    /// the one before `codes[i]`, its trailing zeros left out but counted in its length).
    fn for_each_match(&self, codes: &[u16], i: usize, mut f: impl FnMut(usize, &[u8])) {
        match self {
            Patterns::Hyb(h) => h.for_each_match(codes, i, &mut f),
            Patterns::Table(t) => t.for_each_match(codes, i, &mut f),
        }
    }
}

// ---- Text patterns ----------------------------------------------------------------------------------------------

/// Patterns in a trie of alphabet codes: each node's children and the values of the pattern ending there.
#[derive(Default)]
struct Table {
    alphabet: HashMap<char, u16>,
    next_code: u16,
    nodes: Vec<Node>,
}

#[derive(Default)]
struct Node {
    children: Vec<(u16, u32)>,
    values: Option<Box<[u8]>>,
}

impl Table {
    fn code_for(&mut self, c: char) -> u16 {
        if let Some(&code) = self.alphabet.get(&c) {
            return code;
        }
        self.next_code += 1;
        self.alphabet.insert(c, self.next_code);
        self.next_code
    }

    /// Adds a TeX pattern (`.ach4`, `a1b`): its letters (`.` the word's edge) into the trie, its digits the
    /// values of the gaps between them.
    fn add_pattern(&mut self, pattern: &str, fixed_alphabet: bool) -> Result<(), PatternError> {
        let mut letters: Vec<u16> = Vec::new();
        let mut values: Vec<u8> = vec![0];
        for c in pattern.chars() {
            if let Some(d) = c.to_digit(10) {
                let last = values.last_mut().expect("a gap");
                if *last != 0 {
                    return Err(PatternError::BadPattern(pattern.to_string()));
                }
                *last = d as u8;
            } else {
                let code = if c == '.' {
                    0
                } else if fixed_alphabet {
                    match self.alphabet.get(&c).or_else(|| self.alphabet.get(&lower(c))) {
                        Some(&code) => code,
                        None => return Err(PatternError::BadPattern(pattern.to_string())),
                    }
                } else {
                    self.code_for(lower(c))
                };
                letters.push(code);
                values.push(0);
            }
        }
        if letters.is_empty() {
            return Ok(());
        }
        if self.nodes.is_empty() {
            self.nodes.push(Node::default());
        }
        let mut node = 0usize;
        for code in letters {
            node = match self.nodes[node].children.binary_search_by_key(&code, |c| c.0) {
                Ok(k) => self.nodes[node].children[k].1 as usize,
                Err(k) => {
                    let child = self.nodes.len();
                    self.nodes.push(Node::default());
                    self.nodes[node].children.insert(k, (code, child as u32));
                    child
                }
            };
        }
        let merged = match self.nodes[node].values.take() {
            // (the same letters twice, an exception's and a pattern's: the higher values)
            Some(old) => old.iter().zip(&values).map(|(a, b)| *a.max(b)).collect(),
            None => values.into_boxed_slice(),
        };
        self.nodes[node].values = Some(merged);
        Ok(())
    }

    /// The patterns' letters' other cases mapped to the same codes.
    fn fold_cases(&mut self) {
        let letters: Vec<(char, u16)> = self.alphabet.iter().map(|(&c, &code)| (c, code)).collect();
        for (c, code) in letters {
            for other in c.to_uppercase().chain(std::iter::once(title(c))) {
                self.alphabet.entry(other).or_insert(code);
            }
        }
    }

    fn for_each_match(&self, codes: &[u16], i: usize, f: &mut dyn FnMut(usize, &[u8])) {
        if self.nodes.is_empty() {
            return;
        }
        let mut node = 0usize;
        for (j, &code) in codes.iter().enumerate().skip(i) {
            match self.nodes[node].children.binary_search_by_key(&code, |c| c.0) {
                Ok(k) => node = self.nodes[node].children[k].1 as usize,
                Err(_) => break,
            }
            if let Some(values) = &self.nodes[node].values {
                f(j, values);
            }
        }
    }
}

/// `c` in lower case, if it is one character so.
fn lower(c: char) -> char {
    let mut l = c.to_lowercase();
    match (l.next(), l.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

/// `c` in title case where that is one character (`ǅ` for `ǆ`), else itself.
fn title(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(one), None) => one,
        _ => c,
    }
}

/// The white-space separated words of a pattern file, `%` comments left out.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.lines().flat_map(|l| l.split('%').next().unwrap_or("").split_whitespace())
}

/// An exception (`as-so-ciate`) as the pattern `mk_hyb_file.py` makes of it: the whole word between word edges,
/// 9 where it is hyphenated and 8 between its other letters, so no other pattern changes it.
fn exception_pattern(word: &str) -> String {
    let letters: Vec<char> = word.chars().filter(|&c| c != '-').collect();
    let mut hyphen_before = vec![false; letters.len() + 1];
    let mut at = 0;
    for c in word.chars() {
        if c == '-' {
            hyphen_before[at] = true;
        } else {
            at += 1;
        }
    }
    let mut pattern = String::from(".");
    for (k, c) in letters.iter().enumerate() {
        if k > 0 {
            pattern.push(if hyphen_before[k] { '9' } else { '8' });
        }
        pattern.push(*c);
    }
    pattern.push('.');
    pattern
}

// ---- minikin's .hyb files ---------------------------------------------------------------------------------------

/// A `.hyb` file (minikin's Header, AlphabetTable0/1, Trie and Pattern tables, little-endian u32s).
struct Hyb {
    data: HybBytes,
    alphabet: usize,
    trie: usize,
    pattern: usize,
}

/// A `.hyb` file's bytes: read from a file (shared), or carried by the program.
enum HybBytes {
    Shared(Arc<[u8]>),
    Static(&'static [u8]),
}

impl std::ops::Deref for HybBytes {
    type Target = [u8];
    fn deref(&self) -> &[u8] {
        match self {
            HybBytes::Shared(data) => data,
            HybBytes::Static(data) => data,
        }
    }
}

const HYB_MAGIC: u32 = 0x62ad_7968;

impl Hyb {
    fn new(data: HybBytes) -> Result<Hyb, PatternError> {
        let bad = |why: &str| PatternError::BadHyb(why.to_string());
        let u32_at = |at: usize| -> Result<u32, PatternError> {
            data.get(at..at + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).ok_or_else(|| bad("too short"))
        };
        if u32_at(0)? != HYB_MAGIC {
            return Err(bad("its magic number"));
        }
        let (alphabet, trie, pattern) = (u32_at(8)? as usize, u32_at(12)? as usize, u32_at(16)? as usize);
        let size = u32_at(20)? as usize;
        if size > data.len() || alphabet >= size || trie >= size || pattern >= size {
            return Err(bad("an offset past its end"));
        }
        if u32_at(alphabet)? > 1 || u32_at(trie)? != 0 || u32_at(pattern)? != 0 {
            return Err(bad("a table's version"));
        }
        let hyb = Hyb { data, alphabet, trie, pattern };
        // The tables' sizes within the file.
        let trie_entries = hyb.u32(trie + 20) as usize;
        let pattern_entries = hyb.u32(pattern + 4) as usize;
        let alphabet_end = match hyb.u32(alphabet) {
            0 => alphabet + 12 + (hyb.u32(alphabet + 8).saturating_sub(hyb.u32(alphabet + 4))) as usize,
            _ => alphabet + 8 + 4 * hyb.u32(alphabet + 4) as usize,
        };
        let pool_end = pattern + hyb.u32(pattern + 8) as usize + hyb.u32(pattern + 12) as usize;
        if alphabet_end > size
            || trie + 24 + 4 * trie_entries > size
            || pattern + 16 + 4 * pattern_entries > size
            || pool_end > size
        {
            return Err(bad("a table past its end"));
        }
        Ok(hyb)
    }

    fn u32(&self, at: usize) -> u32 {
        self.data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn code(&self, c: char) -> Option<u16> {
        // (minikin's tables are of UTF-16 code units: a supplementary character is in none)
        let c = u32::from(c);
        if c > 0xFFFF {
            return None;
        }
        let a = self.alphabet;
        let code = if self.u32(a) == 0 {
            let (min, max) = (self.u32(a + 4), self.u32(a + 8));
            if c < min || c >= max {
                return None;
            }
            u32::from(*self.data.get(a + 12 + (c - min) as usize)?)
        } else {
            let n = self.u32(a + 4) as usize;
            let entry = |k: usize| self.u32(a + 8 + 4 * k);
            // (the first entry whose code point is c or more: lower_bound of c << 11)
            let (mut lo, mut hi) = (0, n);
            while lo < hi {
                let mid = (lo + hi) / 2;
                if entry(mid) < c << 11 { lo = mid + 1 } else { hi = mid }
            }
            if lo == n || entry(lo) >> 11 != c {
                return None;
            }
            entry(lo) & 0x7ff
        };
        (code != 0).then_some(code as u16)
    }

    fn for_each_match(&self, codes: &[u16], i: usize, f: &mut dyn FnMut(usize, &[u8])) {
        let t = self.trie;
        let (char_mask, link_shift, link_mask, pattern_shift) =
            (self.u32(t + 4), self.u32(t + 8), self.u32(t + 12), self.u32(t + 16));
        let n_entries = self.u32(t + 20) as usize;
        let entry_at = |k: usize| if k < n_entries { self.u32(t + 24 + 4 * k) } else { 0 };
        let p = self.pattern;
        let (pattern_entries, pool) = (self.u32(p + 4) as usize, p + self.u32(p + 8) as usize);
        let mut values = Vec::new();
        let mut node = 0usize;
        for (j, &code) in codes.iter().enumerate().skip(i) {
            let entry = entry_at(node + code as usize);
            if entry & char_mask != u32::from(code) {
                break;
            }
            node = ((entry & link_mask) >> link_shift) as usize;
            let pat_ix = (entry_at(node) >> pattern_shift) as usize;
            if pat_ix != 0 && pat_ix < pattern_entries {
                let pat = self.u32(p + 16 + 4 * pat_ix);
                let (len, shift, offset) =
                    ((pat >> 26) as usize, ((pat >> 20) & 0x3f) as usize, (pat & 0xfffff) as usize);
                let Some(buf) = self.data.get(pool + offset..pool + offset + len) else { continue };
                // (its values, then its trailing zeros: the length the alignment counts)
                values.clear();
                values.extend_from_slice(buf);
                values.resize(len + shift, 0);
                f(j, &values);
            }
        }
    }
}
