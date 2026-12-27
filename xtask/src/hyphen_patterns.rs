//! (stage 20) `cargo xtask hyphen-patterns [--check | --import <aosp> <hyph-utf8>]`: the hyphenation patterns of
//! kompoz-hyphenation-patterns (`crates/libs/kompoz-hyphenation-patterns`), each language's TeX patterns made into
//! the minikin `.hyb` file `Hyphens.Auto` reads, as Android makes its own: a port of AOSP's
//! `frameworks/minikin/tools/mk_hyb_file.py` (Apache License 2.0) — its trie of the patterns and the exceptions (an
//! exception a pattern of the whole word: 11 where it breaks, 10 between its other letters), the trie's suffixes
//! shared, packed into one array of entries by the same first-fit search, the alphabet table (format 0, a byte a
//! code point, where the alphabet spans under 1024 code points and has under 256 letters; else format 1, a sorted
//! list), the patterns' values pooled —, the same bytes for the same files (an exception's capitals, which
//! `mk_hyb_file.py` would refuse and AOSP's files don't have, taken in lower case); then each file read back as
//! `mk_hyb_file.py`'s verification does (its alphabet, its patterns and exceptions) and compared with what it was made
//! from. Being a port of Apache-2.0 code, this file is under the Apache License 2.0 only (NOTICE), not under the MIT
//! License KompozR's own code may also be used under.
//!
//! What is made (from `sources/languages.txt`, the languages and their licences, and `sources/<tag>/hyph-<tag>.*`):
//! - `data/hyph-<tag>.hyb`, a language a file;
//! - `src/languages.rs`, a `hyphenation_patterns!` a language behind its feature, and the crate's
//!   `KOMPOZ_HYPHENATION` list;
//! - the `[features]` table of the crate's `Cargo.toml` (a feature a language, `all`);
//! - `THIRD-PARTY-NOTICES.txt`, each language's origin, licence and copyright notice, and what was changed.
//!
//! With `--check`: made in memory and compared with what is committed (CI): the conversion is deterministic.
//!
//! `--import <aosp> <hyph-utf8>` copies each language's files into `sources/` from AOSP's
//! `external/hyphenation-patterns` (the patterns Android ships: `.pat.txt`, `.hyp.txt`, `.chr.txt`, `.lic.txt` as
//! they are) and from hyph-utf8 (CTAN's `language/hyph-utf8`, or the tex-hyphen repository: `.pat.txt` and
//! `.hyp.txt` as they are, the `.tex` file's header up to its `% ====` line as `.lic.txt`, and the `.chr.txt` made as
//! AOSP makes its own — every letter of the patterns and exceptions with its upper case, ß with ẞ, Turkish's i with İ
//! and ı with I).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};

/// The crate.
const CRATE: &str = "crates/libs/kompoz-hyphenation-patterns";

pub fn run(workspace: &Path, args: &[&str]) -> Result<(), String> {
    match args {
        [] => generate(workspace, false),
        ["--check"] => generate(workspace, true),
        ["--import", aosp, hyph_utf8] => import(workspace, Path::new(aosp), Path::new(hyph_utf8)),
        _ => {
            Err("usage: cargo xtask hyphen-patterns [--check | --import <aosp hyphenation-patterns> <hyph-utf8>]"
                .into())
        }
    }
}

// ---- The table of languages -------------------------------------------------------------------------------------

/// Where a language's files come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Origin {
    /// AOSP's external/hyphenation-patterns: what Android ships.
    Aosp,
    /// hyph-utf8 (TeX's patterns).
    HyphUtf8,
}

impl Origin {
    fn parse(id: &str) -> Result<Origin, String> {
        match id {
            "aosp" => Ok(Origin::Aosp),
            "hyph-utf8" => Ok(Origin::HyphUtf8),
            _ => Err(format!("unknown source {id:?}")),
        }
    }

    fn id(self) -> &'static str {
        match self {
            Origin::Aosp => "aosp",
            Origin::HyphUtf8 => "hyph-utf8",
        }
    }
}

/// A language of the table (`lang`).
#[derive(Clone, Debug)]
struct Language {
    tag: String,
    min_prefix: usize,
    min_suffix: usize,
    origin: Origin,
    /// Its files in the source, without `.pat.txt`.
    path: String,
    /// Its licence (SPDX).
    licence: String,
    aliases: Vec<String>,
    name: String,
}

/// A language left out (`exclude`).
#[derive(Clone, Debug)]
struct Excluded {
    tag: String,
    what: String,
    reason: String,
}

/// `sources/languages.txt`.
#[derive(Debug, Default)]
struct Table {
    /// Each source's id and what it is (its version).
    sources: Vec<(String, String)>,
    languages: Vec<Language>,
    excluded: Vec<Excluded>,
}

fn parse_table(text: &str) -> Result<Table, String> {
    let mut table = Table::default();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let at = |why: String| format!("sources/languages.txt:{}: {why}", n + 1);
        let fields: Vec<&str> = line.split_whitespace().collect();
        match fields.as_slice() {
            ["source", id, rest @ ..] if !rest.is_empty() => {
                Origin::parse(id).map_err(at)?;
                table.sources.push((id.to_string(), rest.join(" ")));
            }
            ["lang", tag, prefix, suffix, from, licence, aliases, name @ ..] if !name.is_empty() => {
                let (id, path) = from.split_once(':').ok_or_else(|| at(format!("{from:?} isn't <source>:<path>")))?;
                let number = |s: &str| s.parse::<usize>().map_err(|_| at(format!("{s:?} isn't a number")));
                if tag.chars().any(|c| !(c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')) {
                    return Err(at(format!("{tag:?} isn't a lower-case tag")));
                }
                table.languages.push(Language {
                    tag: tag.to_string(),
                    min_prefix: number(prefix)?,
                    min_suffix: number(suffix)?,
                    origin: Origin::parse(id).map_err(at)?,
                    path: path.to_string(),
                    licence: licence.to_string(),
                    aliases: if *aliases == "-" { Vec::new() } else { aliases.split(',').map(String::from).collect() },
                    name: name.join(" "),
                });
            }
            ["exclude", tag, what, reason @ ..] if !reason.is_empty() => {
                table.excluded.push(Excluded { tag: tag.to_string(), what: what.to_string(), reason: reason.join(" ") })
            }
            _ => return Err(at(format!("not a record: {line}"))),
        }
    }
    let mut tags = BTreeSet::new();
    for l in &table.languages {
        if !tags.insert(l.tag.as_str()) {
            return Err(format!("sources/languages.txt: {} twice", l.tag));
        }
        if !table.sources.iter().any(|s| s.0 == l.origin.id()) {
            return Err(format!("sources/languages.txt: {}'s source {} has no `source` record", l.tag, l.origin.id()));
        }
    }
    Ok(table)
}

// ---- Making the crate's files -----------------------------------------------------------------------------------

/// A language's source files, as `sources/<tag>/` has them.
struct Sources {
    pat: String,
    hyp: String,
    chr: String,
    lic: String,
}

fn read_sources(dir: &Path, tag: &str) -> Result<Sources, String> {
    let read = |ext: &str, required: bool| -> Result<String, String> {
        let path = dir.join(tag).join(format!("hyph-{tag}.{ext}.txt"));
        match std::fs::read(&path) {
            Ok(bytes) => String::from_utf8(bytes).map_err(|_| format!("{}: not UTF-8", path.display())),
            Err(_) if !required => Ok(String::new()),
            Err(e) => Err(format!("{}: {e}", path.display())),
        }
    };
    Ok(Sources { pat: read("pat", true)?, hyp: read("hyp", false)?, chr: read("chr", true)?, lic: read("lic", true)? })
}

/// Every file the task writes: its path in the crate and its bytes.
fn make(root: &Path) -> Result<Vec<(String, Vec<u8>)>, String> {
    let sources = root.join("sources");
    let table_path = sources.join("languages.txt");
    let table =
        parse_table(&std::fs::read_to_string(&table_path).map_err(|e| format!("{}: {e}", table_path.display()))?)?;
    let mut files = Vec::new();
    let mut notices = Vec::new();
    for language in &table.languages {
        let src = read_sources(&sources, &language.tag)?;
        let hyb = make_hyb(&src.pat, &src.chr, &src.hyp).map_err(|e| format!("{}: {e}", language.tag))?;
        files.push((format!("data/hyph-{}.hyb", language.tag), hyb));
        notices.push((language, src.lic));
    }
    files.push(("src/languages.rs".into(), languages_rs(&table).into_bytes()));
    files.push(("THIRD-PARTY-NOTICES.txt".into(), notices_txt(&table, &notices).into_bytes()));
    let manifest_path = root.join("Cargo.toml");
    let manifest = std::fs::read_to_string(&manifest_path).map_err(|e| format!("{}: {e}", manifest_path.display()))?;
    files.push(("Cargo.toml".into(), with_features(&manifest, &table)?.into_bytes()));
    Ok(files)
}

fn generate(workspace: &Path, check: bool) -> Result<(), String> {
    let root = workspace.join(CRATE);
    let files = make(&root)?;
    let mut stale = Vec::new();
    let mut total = 0usize;
    for (path, bytes) in &files {
        if path.ends_with(".hyb") {
            total += bytes.len();
        }
        let full = root.join(path);
        let same = std::fs::read(&full).is_ok_and(|committed| committed == *bytes);
        if same {
            continue;
        }
        if check {
            stale.push(path.clone());
        } else {
            if let Some(parent) = full.parent() {
                std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
            }
            std::fs::write(&full, bytes).map_err(|e| format!("{}: {e}", full.display()))?;
            println!("hyphen-patterns: wrote {CRATE}/{path}");
        }
    }
    // (a language's data that the table no longer has)
    let data = root.join("data");
    if let Ok(entries) = std::fs::read_dir(&data) {
        for entry in entries.flatten() {
            let name = format!("data/{}", entry.file_name().to_string_lossy());
            if !files.iter().any(|(p, _)| *p == name) {
                if check {
                    stale.push(format!("{name} (not in the table)"));
                } else {
                    std::fs::remove_file(entry.path()).map_err(|e| format!("{name}: {e}"))?;
                    println!("hyphen-patterns: removed {CRATE}/{name}");
                }
            }
        }
    }
    if !stale.is_empty() {
        return Err(format!(
            "hyphen-patterns: {} isn't what `cargo xtask hyphen-patterns` makes of its sources: {}",
            CRATE,
            stale.join(", ")
        ));
    }
    let languages = files.iter().filter(|(p, _)| p.ends_with(".hyb")).count();
    println!(
        "hyphen-patterns: {CRATE} {} ({languages} languages, {total} bytes of patterns)",
        if check { "up to date" } else { "made" }
    );
    Ok(())
}

/// The name of a language's static (`EN_US`).
fn static_name(tag: &str) -> String {
    tag.to_ascii_uppercase().replace('-', "_")
}

fn languages_rs(table: &Table) -> String {
    let mut out = String::new();
    out.push_str(
        "// The languages' patterns, a language behind its feature: written by `cargo xtask hyphen-patterns` from\n\
         // sources/languages.txt (don't edit it by hand).\n\nuse kompoz_text::line_break::HyphenationPatterns;\n",
    );
    for l in &table.languages {
        let aliases: Vec<String> = l.aliases.iter().map(|a| format!("{a:?}")).collect();
        let _ = write!(
            out,
            // (as rustfmt lays it out)
            "\n#[cfg(feature = {tag:?})]\nkompoz_text::hyphenation_patterns!(\n    {name} = HyphenationPatterns {{\n        \
             tag: {tag:?},\n        min_prefix: {prefix},\n        min_suffix: {suffix},\n        \
             hyb: include_bytes!(\"../data/hyph-{tag}.hyb\"),\n        aliases: &[{aliases}],\n    }}\n);\n",
            tag = l.tag,
            name = static_name(&l.tag),
            prefix = l.min_prefix,
            suffix = l.min_suffix,
            aliases = aliases.join(", "),
        );
    }
    out.push_str(
        "\n/// The languages of this build (its features'), in the table's order: what `link_hyphenation_patterns!` \
         anchors.\npub static KOMPOZ_HYPHENATION: &[&HyphenationPatterns] = &[\n",
    );
    for l in &table.languages {
        let _ = writeln!(out, "    #[cfg(feature = {:?})]\n    &{},", l.tag, static_name(&l.tag));
    }
    out.push_str("];\n");
    out
}

/// The crate's manifest with its `[features]` table made from the table (the rest as it is).
fn with_features(manifest: &str, table: &Table) -> Result<String, String> {
    let start = manifest.find("\n[features]\n").ok_or("the crate's Cargo.toml has no [features] table")? + 1;
    let end = manifest[start + 1..].find("\n[").map_or(manifest.len(), |e| start + 1 + e + 1);
    let mut features = String::from(
        "[features]\n# (written by `cargo xtask hyphen-patterns` from sources/languages.txt: a feature a language, `all` \
         every one)\ndefault = [\"all\"]\nall = [\n",
    );
    let mut line = String::from("   ");
    for l in &table.languages {
        let item = format!(" \"{}\",", l.tag);
        if line.len() + item.len() > 118 {
            features.push_str(&line);
            features.push('\n');
            line = String::from("   ");
        }
        line.push_str(&item);
    }
    features.push_str(&line);
    features.push_str("\n]\n");
    for l in &table.languages {
        let _ = writeln!(features, "# {}\n{} = []", l.name, l.tag);
    }
    features.push('\n');
    Ok(format!("{}{}{}", &manifest[..start], features, &manifest[end..]))
}

/// What the licences ask for: each language's origin, licence and notice as its source gives them, what was done to
/// it, where the unchanged files are; the languages left out and why.
fn notices_txt(table: &Table, notices: &[(&Language, String)]) -> String {
    let mut out = String::new();
    out.push_str(
        "kompoz-hyphenation-patterns: third-party notices\n\
         ================================================\n\n\
         This crate's code is KompozR's (the MIT License or the Apache License, Version 2.0, at your option). Its data,\n\
         data/hyph-<tag>.hyb, are hyphenation patterns of the languages below, each under its own licence, as the\n\
         notices below give it.\n\n\
         WHAT WAS CHANGED. Each language's patterns (hyph-<tag>.pat.txt), exceptions (hyph-<tag>.hyp.txt) and alphabet\n\
         (hyph-<tag>.chr.txt) were converted, unchanged in what they say, into the binary format of Android's minikin\n\
         (a .hyb file) by `cargo xtask hyphen-patterns`, a port of AOSP's mk_hyb_file.py. For the languages from\n\
         hyph-utf8 the alphabet (.chr.txt) was made from the letters of the patterns and their upper case, as AOSP\n\
         makes its own, and an exception written with capitals (a proper noun) is taken in lower case. Nothing else\n\
         was changed. These files are not the original works and are not maintained by\n\
         their authors: please send reports about them to KompozR (https://github.com/kasimtmc/KompozR), not to the\n\
         authors of the patterns.\n\n\
         WHERE THE ORIGINALS ARE. The unchanged files are in KompozR's repository\n\
         (crates/libs/kompoz-hyphenation-patterns/sources/<tag>/), and at their sources:\n",
    );
    for (id, what) in &table.sources {
        let _ = writeln!(out, "  - {id}: {what}");
    }
    out.push_str("\nTHE LANGUAGES\n\n");
    for l in &table.languages {
        let _ = writeln!(out, "  {:<16} {:<34} {:<9} {}", l.tag, l.name, l.origin.id(), l.licence);
    }
    out.push_str(
        "\nLEFT OUT (their licences aren't compatible with KompozR's, or Android hyphenates them otherwise)\n\n",
    );
    for e in &table.excluded {
        let _ = writeln!(out, "  {:<16} {:<34} {}", e.tag, e.what, e.reason);
    }
    for (l, lic) in notices {
        let _ = write!(
            out,
            "\n\n==== {} ({}): from {} {}.pat.txt, {} ====\n\n{}",
            l.tag,
            l.name,
            l.origin.id(),
            l.path,
            l.licence,
            lic.trim_end()
        );
        out.push('\n');
    }
    out.push_str(LICENCE_TEXTS);
    out
}

/// The licence texts the notices name without giving them in full.
const LICENCE_TEXTS: &str = "

==== The MIT License (for the languages under MIT, with each one's copyright notice above) ====

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
documentation files (the \"Software\"), to deal in the Software without restriction, including without limitation the
rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
Software.

THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

==== The LaTeX Project Public License (for the languages under LPPL) ====

The LPPL's text is at https://www.latex-project.org/lppl/ (versions 1.0, 1.2 and 1.3c, as each language's notice
names). Under its clause on derived works: the .hyb files are derived from the files named above, converted as
\"WHAT WAS CHANGED\" says; the unchanged works are where \"WHERE THE ORIGINALS ARE\" says.

==== The Unlicense (Galician) ====

This is free and unencumbered software released into the public domain; see https://unlicense.org/.
";

// ---- Importing the sources --------------------------------------------------------------------------------------

fn import(workspace: &Path, aosp: &Path, hyph_utf8: &Path) -> Result<(), String> {
    let root = workspace.join(CRATE);
    let sources = root.join("sources");
    let table_path = sources.join("languages.txt");
    let table =
        parse_table(&std::fs::read_to_string(&table_path).map_err(|e| format!("{}: {e}", table_path.display()))?)?;
    // (CTAN's layout, or the tex-hyphen repository's)
    let utf8_patterns = [hyph_utf8.join("tex/patterns"), hyph_utf8.join("hyph-utf8/tex/generic/hyph-utf8/patterns")]
        .into_iter()
        .find(|p| p.join("txt").is_dir())
        .ok_or_else(|| format!("{}: no hyph-utf8 patterns (tex/patterns/txt)", hyph_utf8.display()))?;
    let read = |path: &Path| -> Result<String, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        String::from_utf8(bytes).map_err(|_| format!("{}: not UTF-8", path.display()))
    };
    for l in &table.languages {
        let (pat, hyp, chr, lic) = match l.origin {
            Origin::Aosp => {
                let base = aosp.join(&l.path);
                let file = |ext: &str| PathBuf::from(format!("{}.{ext}.txt", base.display()));
                let hyp = if file("hyp").exists() { read(&file("hyp"))? } else { String::new() };
                (read(&file("pat"))?, hyp, read(&file("chr"))?, read(&file("lic"))?)
            }
            Origin::HyphUtf8 => {
                let txt = utf8_patterns.join("txt");
                let pat = read(&txt.join(format!("{}.pat.txt", l.path)))?;
                let hyp_path = txt.join(format!("{}.hyp.txt", l.path));
                let hyp = if hyp_path.exists() { read(&hyp_path)? } else { String::new() };
                let tex = read(&utf8_patterns.join("tex").join(format!("{}.tex", l.path)))?;
                let lic: String = tex
                    .lines()
                    .take_while(|line| !line.starts_with("% ===="))
                    .map(|line| format!("{line}\n"))
                    .collect();
                let chr = make_chr(&pat, &hyp, &l.tag);
                (pat, hyp, chr, lic)
            }
        };
        let dir = sources.join(&l.tag);
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        for (ext, text) in [("pat", &pat), ("hyp", &hyp), ("chr", &chr), ("lic", &lic)] {
            let path = dir.join(format!("hyph-{}.{ext}.txt", l.tag));
            if ext == "hyp" && text.is_empty() {
                let _ = std::fs::remove_file(&path);
                continue;
            }
            std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        }
        println!("hyphen-patterns: imported {} from {} {}", l.tag, l.origin.id(), l.path);
    }
    Ok(())
}

/// An alphabet (`.chr.txt`) as AOSP makes its own (TeX/de/create_chr.py): every letter of the patterns and the
/// exceptions in code point order, a line each, with its upper case (ß with ẞ, not SS; Turkish's and Azerbaijani's
/// i with İ and ı with I; a letter without one twice, as `mk_hyb_file.py` takes it).
fn make_chr(pat: &str, hyp: &str, tag: &str) -> String {
    /// `c` in lower case where that is one letter (Turkish's I is ı, İ is i).
    fn lower_case(c: char, turkic: bool) -> char {
        match c {
            'I' if turkic => '\u{0131}',
            '\u{0130}' if turkic => 'i',
            _ => {
                let mut l = c.to_lowercase();
                match (l.next(), l.next()) {
                    (Some(one), None) => one,
                    _ => c,
                }
            }
        }
    }
    let turkic = matches!(tag, "tr" | "az" | "crh");
    let mut letters = BTreeSet::new();
    for line in pat.lines() {
        letters.extend(line.trim().chars().filter(|c| *c != '.' && !c.is_ascii_digit()));
    }
    // (an exception may be a proper noun, `War-sza-wa`: its letters in lower case)
    for line in hyp.lines() {
        letters.extend(line.trim().chars().filter(|c| *c != '-').map(|c| lower_case(c, turkic)));
    }
    let mut out = String::new();
    for c in letters {
        let upper: String = match c {
            '\u{00DF}' => "\u{1E9E}".into(),
            'i' if turkic => "\u{0130}".into(),
            '\u{0131}' if turkic => "I".into(),
            _ => c.to_uppercase().collect(),
        };
        out.push(c);
        out.push_str(&upper);
        out.push('\n');
    }
    out
}

// ---- mk_hyb_file.py ---------------------------------------------------------------------------------------------

/// A node of the patterns' trie: its edges by letter, its values (a pattern's or an exception's, aligned to its end).
#[derive(Default)]
struct Node {
    succ: BTreeMap<char, usize>,
    res: Option<Vec<u8>>,
    bfs_ix: usize,
    ix: usize,
}

/// The trie (`Hyph`): its nodes in the order they were made (the root first).
struct Hyph {
    nodes: Vec<Node>,
    bfs_order: Vec<usize>,
}

impl Hyph {
    fn new() -> Hyph {
        Hyph { nodes: vec![Node::default()], bfs_order: Vec::new() }
    }

    /// A pattern (`.ad4der`): its letters a word, its digits values aligned to the word's end.
    fn add_pat(&mut self, pat: &str) -> Result<(), String> {
        let (mut last_was_letter, mut have_seen_number) = (false, false);
        let mut result = Vec::new();
        let mut word = String::new();
        for c in pat.chars() {
            if c.is_ascii_digit() {
                result.push(c as u8 - b'0');
                last_was_letter = false;
                have_seen_number = true;
            } else {
                if c.is_numeric() {
                    // (Python's isdigit would take it as a value: no pattern of the sources has one)
                    return Err(format!("pattern {pat:?}: a digit {c:?} that isn't ASCII"));
                }
                word.push(c);
                if last_was_letter && have_seen_number {
                    result.push(0);
                }
                last_was_letter = true;
            }
        }
        if last_was_letter {
            result.push(0);
        }
        self.add_word_res(&word, result);
        Ok(())
    }

    /// An exception (`ta-ble`): the whole word between word edges, 11 where it breaks and 10 between its other
    /// letters.
    fn add_exception(&mut self, hyph_word: &str) {
        let mut res = Vec::new();
        let mut word = String::from(".");
        let mut need_10 = false;
        for c in hyph_word.chars() {
            if c == '-' {
                res.push(11);
                need_10 = false;
            } else {
                if need_10 {
                    res.push(10);
                }
                word.push(c);
                need_10 = true;
            }
        }
        word.push('.');
        res.extend([0, 0]);
        self.add_word_res(&word, res);
    }

    fn add_word_res(&mut self, word: &str, result: Vec<u8>) {
        let mut t = 0;
        for c in word.chars() {
            t = match self.nodes[t].succ.get(&c) {
                Some(&next) => next,
                None => {
                    let next = self.nodes.len();
                    self.nodes.push(Node::default());
                    self.nodes[t].succ.insert(c, next);
                    next
                }
            };
        }
        self.nodes[t].res = Some(result);
    }

    /// The nodes breadth first, each node's children in the order of their letters' codes.
    fn bfs(&mut self, ch_map: &BTreeMap<char, u32>) -> Result<(), String> {
        let mut result = vec![0usize];
        let mut ix = 0;
        while ix < result.len() {
            let node = result[ix];
            self.nodes[node].bfs_ix = ix;
            let mut mapped = BTreeMap::new();
            for (c, &next) in &self.nodes[node].succ {
                let code = *ch_map.get(c).ok_or_else(|| format!("{c:?} isn't in the alphabet"))?;
                if mapped.insert(code, next).is_some() {
                    return Err(format!("two edges of code {code} (a letter twice in the alphabet: {c:?})"));
                }
            }
            result.extend(mapped.into_values());
            ix += 1;
        }
        self.bfs_order = result;
        Ok(())
    }

    /// The trie made an acyclic graph, nodes whose subtries are the same merged: each node's representative (its
    /// breadth-first index's) and the unique nodes in breadth-first order.
    fn dedup(&self) -> (Vec<usize>, Vec<usize>) {
        let n = self.bfs_order.len();
        let mut uniques = Vec::new();
        let mut dupmap: HashMap<String, usize> = HashMap::new();
        let mut dedup_ix = vec![0usize; n];
        for ix in (0..n).rev() {
            let node = &self.nodes[self.bfs_order[ix]];
            let mut s: String = node.res.as_ref().map_or(String::new(), |r| r.iter().map(|v| v.to_string()).collect());
            for (c, &succ) in &node.succ {
                let _ = write!(s, " {c}{}", dedup_ix[self.nodes[succ].bfs_ix]);
            }
            if let Some(&same) = dupmap.get(&s) {
                dedup_ix[ix] = same;
            } else {
                uniques.push(self.bfs_order[ix]);
                dedup_ix[ix] = ix;
            }
            dupmap.insert(s, dedup_ix[ix]);
        }
        uniques.reverse();
        (dedup_ix, uniques)
    }

    /// Each unique node's place in the packed array (the first free one whose edges' places are free too); the
    /// array's size.
    fn pack(&mut self, node_list: &[usize], ch_map: &BTreeMap<char, u32>) -> usize {
        let mut size = 0;
        let mut nodes = Freelist::default();
        let mut edges = Freelist::default();
        for &node in node_list {
            let mut succ: Vec<usize> = self.nodes[node].succ.keys().map(|c| ch_map[c] as usize).collect();
            succ.sort_unstable();
            let ix = if let Some(&first) = succ.first() {
                let mut cursor = Cursor::Start;
                loop {
                    let (edge_ix, next) = edges.next(cursor);
                    cursor = next;
                    if edge_ix >= first {
                        let ix = edge_ix - first;
                        if nodes.is_free(ix) && succ.iter().all(|s| edges.is_free(ix + s)) {
                            break ix;
                        }
                    }
                }
            } else {
                nodes.next(Cursor::Start).0
            };
            self.nodes[node].ix = ix;
            nodes.take(ix);
            size = size.max(ix);
            for s in succ {
                edges.take(ix + s);
            }
        }
        size + *ch_map.values().max().unwrap_or(&0) as usize + 1
    }
}

/// Where a free list's search goes on from: its start, a slot, or past its end.
#[derive(Clone, Copy)]
enum Cursor {
    Start,
    At(usize),
    End,
}

/// A slot's link back: none (the first), a slot, or taken.
#[derive(Clone, Copy, PartialEq)]
enum Pred {
    None,
    At(usize),
    Taken,
}

/// The free slots in order, a doubly linked list growing at its end as slots are asked for (`Freelist`).
#[derive(Default)]
struct Freelist {
    first: Option<usize>,
    last: Option<usize>,
    pred: Vec<Pred>,
    succ: Vec<Option<usize>>,
}

impl Freelist {
    fn grow(&mut self) {
        let this = self.pred.len();
        self.pred.push(self.last.map_or(Pred::None, Pred::At));
        self.succ.push(None);
        match self.last {
            None => self.first = Some(this),
            Some(last) => self.succ[last] = Some(this),
        }
        self.last = Some(this);
    }

    /// The free slot at `cursor` (a new one past the end), and where the search goes on.
    fn next(&mut self, cursor: Cursor) -> (usize, Cursor) {
        let at = match cursor {
            Cursor::Start => self.first,
            Cursor::At(at) => Some(at),
            Cursor::End => None,
        };
        let result = match at {
            Some(at) => at,
            None => {
                self.grow();
                self.last.expect("grown")
            }
        };
        (result, self.succ[result].map_or(Cursor::End, Cursor::At))
    }

    fn is_free(&mut self, ix: usize) -> bool {
        while ix >= self.pred.len() {
            self.grow();
        }
        self.pred[ix] != Pred::Taken
    }

    fn take(&mut self, ix: usize) {
        while ix >= self.pred.len() {
            self.grow();
        }
        let (pred, succ) = (self.pred[ix], self.succ[ix]);
        match pred {
            Pred::None => self.first = succ,
            Pred::At(p) => self.succ[p] = succ,
            Pred::Taken => unreachable!("a slot taken twice"),
        }
        match succ {
            None => {
                self.last = match pred {
                    Pred::At(p) => Some(p),
                    _ => None,
                }
            }
            Some(s) => self.pred[s] = pred,
        }
        self.pred[ix] = Pred::Taken;
    }
}

/// The alphabet (`load_chr`): `.` 0, each line's letters its line's number from 1 (a line of a lower case letter
/// whose upper case is more than one letter: the lower case alone; `ßSS`: ß and ẞ).
fn load_chr(chr: &str) -> Result<BTreeMap<char, u32>, String> {
    let mut ch_map = BTreeMap::from([('.', 0u32)]);
    for (i, line) in chr.lines().enumerate() {
        let line = line.trim();
        let letters: Vec<char> = line.chars().collect();
        let letters = if letters.len() > 2 {
            if line == "\u{00DF}SS" { vec!['\u{00DF}', '\u{1E9E}'] } else { letters[..1].to_vec() }
        } else if letters.len() == 2 {
            letters
        } else {
            return Err(format!("alphabet line {}: {line:?} isn't two letters", i + 1));
        };
        for c in letters {
            ch_map.insert(c, i as u32 + 1);
        }
    }
    Ok(ch_map)
}

/// How many bits numbers up to `n` take.
fn num_bits(n: usize) -> u32 {
    usize::BITS - n.leading_zeros()
}

fn generate_alphabet(ch_map: &BTreeMap<char, u32>) -> Result<Vec<u8>, String> {
    let letters: BTreeMap<char, u32> = ch_map.iter().filter(|(c, _)| **c != '.').map(|(c, v)| (*c, *v)).collect();
    let (Some((&min_ch, _)), Some((&max_ch, _))) = (letters.first_key_value(), letters.last_key_value()) else {
        return Err("an empty alphabet".into());
    };
    let (min, max) = (min_ch as u32, max_ch as u32);
    let max_value = *letters.values().max().unwrap_or(&0);
    let mut out = Vec::new();
    if max - min < 1024 && max_value < 256 {
        let mut data = vec![0u8; (max - min + 1) as usize];
        for (c, v) in &letters {
            data[(*c as u32 - min) as usize] = *v as u8;
        }
        for x in [0, min, max + 1] {
            out.extend(x.to_le_bytes());
        }
        out.extend(data);
    } else {
        if max_value >= 2048 {
            return Err("over 2047 letters".into());
        }
        out.extend(1u32.to_le_bytes());
        out.extend((letters.len() as u32).to_le_bytes());
        for (c, v) in &letters {
            out.extend(((*c as u32) << 11 | v).to_le_bytes());
        }
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    Ok(out)
}

/// The patterns' table: each distinct values' entry (their length without trailing zeros, how many trailing zeros,
/// where they are in the pool) and the pool; the index of each values' entry.
fn generate_pattern(pats: &[Option<Vec<u8>>]) -> Result<(HashMap<Vec<u8>, u32>, Vec<u8>), String> {
    let mut pat_array: Vec<u32> = vec![0];
    let mut patmap: HashMap<Vec<u8>, u32> = HashMap::from([(Vec::new(), 0)]);
    let mut raw_pat_array: Vec<Vec<u8>> = Vec::new();
    let mut raw_pat_size = 0u32;
    let mut raw_patmap: HashMap<Vec<u8>, u32> = HashMap::new();
    for pat in pats.iter().flatten() {
        if patmap.contains_key(pat) {
            continue;
        }
        let shift = pat.iter().rev().take_while(|v| **v == 0).count();
        let rawpat = pat[..pat.len() - shift].to_vec();
        if !raw_patmap.contains_key(&rawpat) {
            raw_patmap.insert(rawpat.clone(), raw_pat_size);
            raw_pat_size += rawpat.len() as u32;
            raw_pat_array.push(rawpat.clone());
        }
        if rawpat.len() >= 64 || shift >= 64 || raw_patmap[&rawpat] >= 1 << 20 {
            return Err("a pattern too long for the table".into());
        }
        let data = (rawpat.len() as u32) << 26 | (shift as u32) << 20 | raw_patmap[&rawpat];
        patmap.insert(pat.clone(), pat_array.len() as u32);
        pat_array.push(data);
    }
    let mut out = Vec::new();
    for x in [0, pat_array.len() as u32, 16 + 4 * pat_array.len() as u32, raw_pat_size] {
        out.extend(x.to_le_bytes());
    }
    for x in &pat_array {
        out.extend(x.to_le_bytes());
    }
    for raw in raw_pat_array {
        out.extend(raw);
    }
    Ok((patmap, out))
}

fn generate_trie(
    hyph: &Hyph,
    ch_map: &BTreeMap<char, u32>,
    n_trie: usize,
    dedup_ix: &[usize],
    dedup_nodes: &[usize],
    patmap: &HashMap<Vec<u8>, u32>,
) -> Result<Vec<u8>, String> {
    let mut ch_array = vec![0u32; n_trie];
    let mut link_array = vec![0u32; n_trie];
    let mut pat_array = vec![0u32; n_trie];
    let link_shift = num_bits(*ch_map.values().max().unwrap_or(&0) as usize);
    let char_mask = (1u32 << link_shift) - 1;
    let pattern_shift = link_shift + num_bits(n_trie - 1);
    let link_mask = (1u32 << pattern_shift) - (1 << link_shift);
    let mut out = Vec::new();
    for x in [0, char_mask, link_shift, link_mask, pattern_shift, n_trie as u32] {
        out.extend(x.to_le_bytes());
    }
    for &node in dedup_nodes {
        let n = &hyph.nodes[node];
        if let Some(res) = &n.res {
            pat_array[n.ix] = patmap[res];
        }
        for (c, &next) in &n.succ {
            let c_num = ch_map[c];
            let link_ix = n.ix + c_num as usize;
            ch_array[link_ix] = c_num;
            let dedup_next = hyph.bfs_order[dedup_ix[hyph.nodes[next].bfs_ix]];
            link_array[link_ix] = hyph.nodes[dedup_next].ix as u32;
        }
    }
    let pattern_bits = 32 - pattern_shift;
    for i in 0..n_trie {
        if pattern_bits < 32 && pat_array[i] >> pattern_bits != 0 {
            return Err("too many patterns for the trie's entries".into());
        }
        let packed = pat_array[i] << pattern_shift | link_array[i] << link_shift | ch_array[i];
        out.extend(packed.to_le_bytes());
    }
    Ok(out)
}

/// A language's `.hyb` file from its patterns, alphabet and exceptions (`mk_hyb_file.py`'s `main`), verified.
fn make_hyb(pat: &str, chr: &str, hyp: &str) -> Result<Vec<u8>, String> {
    let mut hyph = Hyph::new();
    for line in pat.lines() {
        hyph.add_pat(line.trim())?;
    }
    let ch_map = load_chr(chr)?;
    // (an exception's letters as the alphabet's lower case: hyph-utf8 writes proper nouns capitalized, `War-sza-wa`,
    // which would be a second edge of one code; AOSP's exceptions are in lower case, made as mk_hyb_file.py makes them)
    let mut first_of_code: BTreeMap<u32, char> = BTreeMap::new();
    for line in chr.lines() {
        if let Some(first) = line.trim().chars().next() {
            first_of_code.entry(ch_map.get(&first).copied().unwrap_or(0)).or_insert(first);
        }
    }
    for line in hyp.lines() {
        let word: String = line
            .trim()
            .chars()
            .map(|c| ch_map.get(&c).and_then(|code| first_of_code.get(code)).copied().unwrap_or(c))
            .collect();
        hyph.add_exception(&word);
    }
    hyph.bfs(&ch_map)?;
    let (dedup_ix, dedup_nodes) = hyph.dedup();
    let n_trie = hyph.pack(&dedup_nodes, &ch_map);
    if hyph.nodes[0].ix != 0 {
        return Err("the trie's root isn't its first entry (no pattern starts a word)".into());
    }
    let alphabet = generate_alphabet(&ch_map)?;
    let pats: Vec<Option<Vec<u8>>> = hyph.nodes.iter().map(|n| n.res.clone()).collect();
    let (patmap, pattern) = generate_pattern(&pats)?;
    let trie = generate_trie(&hyph, &ch_map, n_trie, &dedup_ix, &dedup_nodes, &patmap)?;
    let alphabet_off = 6 * 4u32;
    let trie_off = alphabet_off + alphabet.len() as u32;
    let pattern_off = trie_off + trie.len() as u32;
    let file_size = pattern_off + pattern.len() as u32;
    let mut out = Vec::with_capacity(file_size as usize);
    for x in [0x62ad_7968u32, 0, alphabet_off, trie_off, pattern_off, file_size] {
        out.extend(x.to_le_bytes());
    }
    out.extend(alphabet);
    out.extend(trie);
    out.extend(pattern);
    verify_hyb(&out, &hyph, &ch_map)?;
    Ok(out)
}

/// The file read back as minikin reads it (`verify_hyb_file`): its alphabet the one it was made from, and its trie
/// every word of the patterns and the exceptions with its values, and nothing else.
fn verify_hyb(data: &[u8], hyph: &Hyph, ch_map: &BTreeMap<char, u32>) -> Result<(), String> {
    let u32_at =
        |at: usize| -> u32 { data.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) };
    let (alphabet, trie, pattern) = (u32_at(8) as usize, u32_at(12) as usize, u32_at(16) as usize);
    // The alphabet.
    let mut decoded: BTreeMap<char, u32> = BTreeMap::from([('.', 0)]);
    if u32_at(alphabet) == 0 {
        let (min, max) = (u32_at(alphabet + 4), u32_at(alphabet + 8));
        for c in min..max {
            let v = data[alphabet + 12 + (c - min) as usize];
            if v != 0 {
                decoded.insert(char::from_u32(c).ok_or("a code point that isn't a character")?, u32::from(v));
            }
        }
    } else {
        for i in 0..u32_at(alphabet + 4) as usize {
            let e = u32_at(alphabet + 8 + 4 * i);
            decoded.insert(char::from_u32(e >> 11).ok_or("a code point that isn't a character")?, e & 0x7ff);
        }
    }
    if decoded != *ch_map {
        return Err("the alphabet read back isn't the one it was made from".into());
    }
    // The words and their values.
    let mut letters: BTreeMap<u32, char> = BTreeMap::new();
    for (c, v) in ch_map {
        letters.entry(*v).or_insert(*c);
    }
    let lower: HashMap<char, char> = ch_map.iter().map(|(c, v)| (*c, letters[v])).collect();
    let (char_mask, link_shift, link_mask, pattern_shift) =
        (u32_at(trie + 4), u32_at(trie + 8), u32_at(trie + 12), u32_at(trie + 16));
    let entry = |k: usize| u32_at(trie + 24 + 4 * k);
    let pool = pattern + u32_at(pattern + 8) as usize;
    let values_of = |p: usize| -> Vec<u8> {
        let e = u32_at(pattern + 16 + 4 * p);
        let (len, shift, offset) = ((e >> 26) as usize, ((e >> 20) & 0x3f) as usize, (e & 0xfffff) as usize);
        let mut v = data[pool + offset..pool + offset + len].to_vec();
        v.resize(len + shift, 0);
        v
    };
    let mut read_back: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut stack = vec![(0usize, String::new())];
    while let Some((ix, word)) = stack.pop() {
        let p = (entry(ix) >> pattern_shift) as usize;
        if p != 0 {
            read_back.insert(word.clone(), values_of(p));
        }
        if read_back.len() > hyph.nodes.len() {
            return Err("the trie has more words than were put in".into());
        }
        for (&code, &c) in &letters {
            let e = entry(ix + code as usize);
            let link = ((e & link_mask) >> link_shift) as usize;
            if link != 0 && code == e & char_mask {
                stack.push((link, format!("{word}{c}")));
            }
        }
    }
    // (what was put in: every node's word and values, its letters as the alphabet's first of each code)
    let mut put_in: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut walk = vec![(0usize, String::new())];
    while let Some((node, word)) = walk.pop() {
        let n = &hyph.nodes[node];
        // (empty values say nothing: `mk_hyb_file.py` gives them no entry)
        if let Some(res) = n.res.as_ref().filter(|r| !r.is_empty()) {
            put_in.insert(word.clone(), res.clone());
        }
        for (c, &next) in &n.succ {
            walk.push((next, format!("{word}{}", lower[c])));
        }
    }
    if read_back != put_in {
        let missing = put_in.iter().find(|(w, v)| read_back.get(*w) != Some(v)).map(|(w, _)| w.clone());
        let extra = read_back.iter().find(|(w, v)| put_in.get(*w) != Some(v)).map(|(w, _)| w.clone());
        return Err(format!("the trie read back isn't what it was made from (put in {missing:?}, read {extra:?})"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAT: &str = "a1b\n.ab4c\n1ba\nb1c\n";
    const CHR: &str = "aA\nbB\ncC\n";

    /// The same files make the same bytes, a file minikin's reader takes: its header, its tables in their places.
    #[test]
    fn conversion_is_deterministic() {
        let one = make_hyb(PAT, CHR, "ab-c\n").unwrap();
        let two = make_hyb(PAT, CHR, "ab-c\n").unwrap();
        assert_eq!(one, two);
        let u32_at = |at: usize| u32::from_le_bytes(one[at..at + 4].try_into().unwrap());
        assert_eq!(u32_at(0), 0x62ad_7968);
        assert_eq!(u32_at(20) as usize, one.len());
        // (format 0: 'A'..='c', a byte each: the upper and lower cases the same codes)
        assert_eq!((u32_at(24), u32_at(28), u32_at(32)), (0, 'A' as u32, 'c' as u32 + 1));
        assert_eq!(&one[36..39], &[1, 2, 3]);
        assert_eq!(&one[36 + 32..36 + 35], &[1, 2, 3]);
    }

    /// An alphabet over 1024 code points (or 256 letters) is format 1, its entries sorted.
    #[test]
    fn wide_alphabets_are_lists() {
        let hyb = make_hyb("a1\u{0915}\n.a1\n", "aA\n\u{0915}\u{0915}\n", "").unwrap();
        let u32_at = |at: usize| u32::from_le_bytes(hyb[at..at + 4].try_into().unwrap());
        assert_eq!((u32_at(24), u32_at(28)), (1, 3));
        assert_eq!(u32_at(32), ('A' as u32) << 11 | 1);
        assert_eq!(u32_at(40), 0x0915 << 11 | 2);
    }

    /// Patterns as `mk_hyb_file.py` reads them: values aligned to the word's end; exceptions 11 and 10.
    #[test]
    fn patterns_and_exceptions_are_read_as_mk_hyb_file_reads_them() {
        let mut h = Hyph::new();
        h.add_pat("ab1c").unwrap();
        h.add_pat("1ab").unwrap();
        h.add_exception("ta-ble");
        let res = |word: &str| {
            let mut t = 0;
            for c in word.chars() {
                t = h.nodes[t].succ[&c];
            }
            h.nodes[t].res.clone().unwrap()
        };
        assert_eq!(res("abc"), vec![1, 0]);
        assert_eq!(res("ab"), vec![1, 0, 0]);
        assert_eq!(res(".table."), vec![10, 11, 10, 10, 0, 0]);
        assert!(h.add_pat("a\u{0967}b").is_err());
    }

    /// AOSP's alphabets: a letter and its upper case; Turkish's dotted and dotless i; ß with ẞ.
    #[test]
    fn alphabets_are_made_as_aosp_makes_them() {
        assert_eq!(make_chr(".ı1i\n", "", "tr"), "iİ\nıI\n");
        assert_eq!(make_chr("ß1a\n", "", "de-1996"), "aA\nßẞ\n");
        assert_eq!(make_chr("'1\u{0915}\n", "a-b\n", "hi"), "''\naA\nbB\n\u{0915}\u{0915}\n");
        let map = load_chr("aA\nßSS\nŉʼN\n").unwrap();
        assert_eq!((map[&'A'], map[&'ẞ'], map[&'ŉ']), (1, 2, 3));
        assert!(!map.contains_key(&'N'));
        assert!(load_chr("a\n").is_err());
    }

    /// The table's records.
    #[test]
    fn the_table_is_read() {
        let t = parse_table(
            "# c\nsource aosp AOSP main\nlang tr 2 2 aosp:TeX/tr/hyph-tr LPPL-1.0+ - Turkish\n\
             lang sh-latn 2 2 aosp:x/hyph-sh-latn LPPL-1.3c sr-latn,bs Serbo-Croatian (Latin)\nexclude hu x MPL\n",
        )
        .unwrap();
        assert_eq!(t.languages.len(), 2);
        assert_eq!(t.languages[1].aliases, ["sr-latn", "bs"]);
        assert_eq!(t.languages[1].name, "Serbo-Croatian (Latin)");
        assert_eq!(t.excluded[0].reason, "MPL");
        assert!(parse_table("lang tr 2 2 hyph-utf8:hyph-tr MIT - Turkish\n").is_err());
        assert!(parse_table("source aosp a\nlang TR 2 2 aosp:x MIT - T\n").is_err());
    }
}
