//! `cargo xtask cldr-relative-time [--check]`: CLDR's relative times (`fields`: "5 minutes ago", "in 3 days",
//! "yesterday", "tomorrow" — ICU's `RelativeDateTimeFormatter`'s, what Android's `DateUtils.getRelativeTimeSpanString`
//! writes) of every locale ICU has, from the system's ICU data, into `crates/core/kompoz-ui/src/text_format/
//! relative_l10n.txt` (ICU4X 2.4, which KompozR's other CLDR data comes from, has no relative times outside its
//! experimental crate).
//!
//! It reads `libicudata.so` (`ICU_DATA_LIB` instead: the library, or an `icudt*.dat`), its data taken out with
//! `objcopy` and its locales' resources with ICU's own `icupkg` and `derb` (the system's ICU tools: `icu` on Arch,
//! `icu-devtools` on Debian), into `target/cldr-relative-time/`. Each locale's values are resolved as ICU resolves
//! them (its parent, `%%Parent` or its tag cut short, then root; aliases followed from the locale asked), and a
//! value is written only where it isn't what the locale's tag cut short would give (what the reader in kompoz-ui
//! looks up: the tag, then cut short, then `root`). `--check` compares with what is committed, skipped where the
//! system's ICU is another version than the committed one's (or has no tools).
//!
//! The file: `#` lines, then a line a locale (ICU's form, `zh_Hant_TW`), its values after tabs as `key=value`; a key
//! is the unit (`s`, `m`, `h`, `d`, `w`: second … week; a `-` after it the short style's) then `f` (future), `p`
//! (past) with a plural category (`d.p.one`), or `r` with a day's offset (`d.r.-1`: yesterday).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Where the table goes.
const OUT: &str = "crates/core/kompoz-ui/src/text_format/relative_l10n.txt";

/// ICU's fields read, and their keys here.
const UNITS: [(&str, &str); 10] = [
    ("second", "s"),
    ("second-short", "s-"),
    ("minute", "m"),
    ("minute-short", "m-"),
    ("hour", "h"),
    ("hour-short", "h-"),
    ("day", "d"),
    ("day-short", "d-"),
    ("week", "w"),
    ("week-short", "w-"),
];

const PLURALS: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

pub fn run(workspace: &Path, check: bool) -> Result<(), String> {
    let library =
        std::env::var_os("ICU_DATA_LIB").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/usr/lib/libicudata.so"));
    let tools = ["objcopy", "icupkg", "derb"].iter().all(|t| Command::new(t).arg("--help").output().is_ok());
    if !library.exists() || !tools {
        let why = format!("no ICU data at {} or no objcopy/icupkg/derb", library.display());
        if check {
            println!("cldr-relative-time: {why} (skipped)");
            return Ok(());
        }
        return Err(format!("cldr-relative-time: {why}"));
    }
    let version = icu_version(&library);
    let out = workspace.join(OUT);
    if check {
        let committed = std::fs::read_to_string(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        let committed_version = committed.lines().find_map(|l| l.strip_prefix("# icu ")).unwrap_or("").to_string();
        if committed_version != version {
            println!(
                "cldr-relative-time: the system's ICU is {version}, the committed table's {committed_version} (skipped)"
            );
            return Ok(());
        }
    }
    let work = workspace.join("target/cldr-relative-time");
    let table = build(&library, &version, &work)?;
    if check {
        let committed = std::fs::read_to_string(&out).map_err(|e| format!("{}: {e}", out.display()))?;
        if committed != table {
            return Err(format!("cldr-relative-time: {OUT} isn't what `cargo xtask cldr-relative-time` makes"));
        }
        println!("cldr-relative-time: {OUT} up to date (ICU {version})");
        return Ok(());
    }
    if let Some(parent) = out.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }
    std::fs::write(&out, &table).map_err(|e| format!("{}: {e}", out.display()))?;
    println!("cldr-relative-time: wrote {OUT} (ICU {version}, {} bytes)", table.len());
    Ok(())
}

/// The ICU version of the data: the library's file name's (`libicudata.so.78.3`), else the `.dat`'s (`icudt78l`).
fn icu_version(library: &Path) -> String {
    let real = std::fs::canonicalize(library).unwrap_or_else(|_| library.to_path_buf());
    let name = real.file_name().and_then(|n| n.to_str()).unwrap_or("");
    name.strip_prefix("libicudata.so.").map(str::to_string).unwrap_or_else(|| name.to_string())
}

fn build(library: &Path, version: &str, work: &Path) -> Result<String, String> {
    let _ = std::fs::remove_dir_all(work);
    let res = work.join("res");
    std::fs::create_dir_all(&res).map_err(|e| format!("{}: {e}", res.display()))?;
    let dat = if library.extension().is_some_and(|e| e == "dat") {
        library.to_path_buf()
    } else {
        // (icupkg wants the file named as its items' prefix: `icudt78l`, its major version and its byte order)
        let major = version.split('.').next().unwrap_or(version);
        let order = if cfg!(target_endian = "little") { 'l' } else { 'b' };
        let dat = work.join(format!("icudt{major}{order}.dat"));
        run_tool(Command::new("objcopy").args(["-O", "binary", "--only-section=.rodata"]).arg(library).arg(&dat))?;
        dat
    };
    let listing = run_tool(Command::new("icupkg").arg("-l").arg(&dat))?;
    let names: Vec<String> = listing
        .lines()
        .map(str::trim)
        .filter(|n| n.ends_with(".res") && !n.contains('/'))
        .map(|n| n.trim_end_matches(".res").to_string())
        .filter(|n| is_locale(n))
        .collect();
    if names.is_empty() {
        return Err("cldr-relative-time: no locales in the ICU data".into());
    }
    let list = work.join("list.txt");
    let mut items: Vec<String> = names.iter().map(|n| format!("{n}.res")).collect();
    items.push("pool.res".into());
    std::fs::write(&list, items.join("\n") + "\n").map_err(|e| format!("{}: {e}", list.display()))?;
    run_tool(Command::new("icupkg").arg("-x").arg(&list).arg("-d").arg(&res).arg(&dat))?;
    let mut bundles: HashMap<String, Bundle> = HashMap::new();
    for name in &names {
        let file = res.join(format!("{name}.res"));
        let mut derb = Command::new("derb");
        derb.arg("-s").arg(format!("{}/", res.display())).arg("-c").arg(format!("{name}.res"));
        let bundle = match output_within(&mut derb, std::time::Duration::from_secs(20)) {
            Some(text) => {
                let root = parse(&text).ok_or_else(|| format!("cldr-relative-time: {name}.res isn't read"))?;
                Bundle::Data(root)
            }
            // (a locale that is another's — `zh_TW` is `zh_Hant_TW` — is one string, its target: derb won't dump it)
            _ => {
                let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                match alias_target(&bytes) {
                    Some(target) => Bundle::Alias(target),
                    // (its target in the shared pool of strings, not in the file: an alias of its tag cut short,
                    // which those are — `no_NO`'s `no`)
                    None if bytes.len() < 256 => {
                        println!("cldr-relative-time: {name}'s alias is its tag cut short, {}", cut_short(name));
                        Bundle::Alias(cut_short(name))
                    }
                    None => return Err(format!("cldr-relative-time: {name}.res is neither dumped nor an alias")),
                }
            }
        };
        bundles.insert(name.clone(), bundle);
    }
    let resolver = Resolver { bundles: &bundles };
    let keys = keys();
    // Every locale's values; then those its tag cut short doesn't give.
    let mut resolved: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    for name in &names {
        let mut values = BTreeMap::new();
        for (key, path) in &keys {
            if let Some(v) = resolver.resolve(name, path) {
                values.insert(key.clone(), v);
            }
        }
        resolved.insert(name.clone(), values);
    }
    let mut written: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut order: Vec<&String> = resolved.keys().collect();
    // (parents first: a tag cut short is shorter)
    order.sort_by_key(|n| (n.matches('_').count(), n.to_string()));
    let root_name = "root".to_string();
    for name in order {
        let values = &resolved[name];
        let mut own = BTreeMap::new();
        for (key, value) in values {
            let inherited = if *name == root_name { None } else { lookup(&written, &cut_short(name), key) };
            if inherited.as_deref() != Some(value.as_str()) {
                own.insert(key.clone(), value.clone());
            }
        }
        if !own.is_empty() {
            written.insert(name.clone(), own);
        }
    }
    let mut out = String::new();
    let _ = writeln!(
        out,
        "# CLDR's relative times, by locale (generated by `cargo xtask cldr-relative-time`: do not edit)"
    );
    let _ = writeln!(out, "# icu {version}");
    let locales: BTreeSet<&String> = written.keys().collect();
    for name in locales {
        out.push_str(name);
        for (key, value) in &written[name] {
            let _ = write!(out, "\t{key}={value}");
        }
        out.push('\n');
    }
    Ok(out)
}

/// The keys written and their paths under `fields`.
fn keys() -> Vec<(String, Vec<String>)> {
    let mut keys = Vec::new();
    for (unit, code) in UNITS {
        for (direction, d) in [("future", "f"), ("past", "p")] {
            for plural in PLURALS {
                keys.push((
                    format!("{code}.{d}.{plural}"),
                    ["fields", unit, "relativeTime", direction, plural].map(String::from).to_vec(),
                ));
            }
        }
        if unit.starts_with("day") {
            for offset in ["-2", "-1", "0", "1", "2"] {
                keys.push((
                    format!("{code}.r.{offset}"),
                    ["fields", unit, "relative", offset].map(String::from).to_vec(),
                ));
            }
        }
    }
    keys
}

/// Whether a bundle's name is a locale's (`root`, `tr`, `zh_Hant_TW`, `ast`), not data's (`supplementalData`,
/// `keyTypeData`, `pool`).
fn is_locale(name: &str) -> bool {
    let language = name.split('_').next().unwrap_or("");
    name == "root" || ((2..=3).contains(&language.len()) && language.bytes().all(|b| b.is_ascii_lowercase()))
}

/// The tag cut short (`en_GB` → `en`, `en` → `root`).
fn cut_short(name: &str) -> String {
    match name.rfind('_') {
        Some(i) => name[..i].to_string(),
        None => "root".to_string(),
    }
}

/// What the reader finds for `key` from `name`: the tag, cut short until root.
fn lookup(written: &BTreeMap<String, BTreeMap<String, String>>, name: &str, key: &str) -> Option<String> {
    let mut at = name.to_string();
    loop {
        if let Some(v) = written.get(&at).and_then(|values| values.get(key)) {
            return Some(v.clone());
        }
        if at == "root" {
            return None;
        }
        at = cut_short(&at);
    }
}

fn run_tool(command: &mut Command) -> Result<String, String> {
    let output = command.output().map_err(|e| format!("cldr-relative-time: {command:?}: {e}"))?;
    if !output.status.success() {
        return Err(format!("cldr-relative-time: {command:?}: {}", String::from_utf8_lossy(&output.stderr)));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// What a command writes, if it ends well within `limit` (derb follows some alias bundles forever: `no_NO`'s); the
/// command killed otherwise.
fn output_within(command: &mut Command, limit: std::time::Duration) -> Option<String> {
    use std::io::Read as _;
    let mut child = command.stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::null()).spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stdout.read_to_end(&mut text);
        text
    });
    let until = std::time::Instant::now() + limit;
    let status = loop {
        if let Ok(Some(status)) = child.try_wait() {
            break Some(status);
        }
        if std::time::Instant::now() > until {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    let text = reader.join().ok()?;
    status.filter(|s| s.success()).map(|_| String::from_utf8_lossy(&text).into_owned())
}

/// An alias bundle's target: its one string (UTF-16, little-endian), a locale's ID.
fn alias_target(bytes: &[u8]) -> Option<String> {
    // (the string is the file's last data: the last run of a locale ID's characters that is one)
    let units: Vec<u16> = bytes.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let mut found = None;
    let mut run = String::new();
    for u in units.into_iter().chain([0]) {
        match char::from_u32(u as u32) {
            Some(c) if c.is_ascii_alphanumeric() || c == '_' => run.push(c),
            _ => {
                if is_locale(&run) && run != "root" {
                    found = Some(std::mem::take(&mut run));
                }
                run.clear();
            }
        }
    }
    found
}

enum Bundle {
    Data(Node),
    Alias(String),
}

/// A resource as derb writes it.
#[derive(Debug)]
enum Node {
    Table(Vec<(String, Node)>),
    String(String),
    /// `:alias`: a path (`/LOCALE/fields/day`).
    Alias(String),
    /// Anything else (arrays, numbers): not read.
    Other,
}

impl Node {
    fn get(&self, key: &str) -> Option<&Node> {
        match self {
            Node::Table(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, n)| n),
            _ => None,
        }
    }
}

struct Resolver<'a> {
    bundles: &'a HashMap<String, Bundle>,
}

impl Resolver<'_> {
    /// A path's value from `locale`, as ICU's `ures_getByKeyWithFallback` finds it.
    fn resolve(&self, locale: &str, path: &[String]) -> Option<String> {
        self.resolve_depth(locale, path, 0)
    }

    fn resolve_depth(&self, locale: &str, path: &[String], depth: usize) -> Option<String> {
        if depth > 16 {
            return None;
        }
        let mut at = locale.to_string();
        let mut seen = 0;
        loop {
            seen += 1;
            if seen > 16 {
                return None;
            }
            let (data, parent) = match self.bundles.get(&at) {
                Some(Bundle::Alias(target)) => {
                    at = target.clone();
                    continue;
                }
                Some(Bundle::Data(root)) => {
                    let top = root.get_bundle_root();
                    let parent = match top.and_then(|t| t.get("%%Parent")) {
                        Some(Node::String(p)) => Some(p.clone()),
                        _ if at == "root" => None,
                        _ => Some(cut_short(&at)),
                    };
                    (top, parent)
                }
                None if at == "root" => return None,
                None => (None, Some(cut_short(&at))),
            };
            if let Some(top) = data {
                let mut node = top;
                let mut found = true;
                for (i, key) in path.iter().enumerate() {
                    match node.get(key) {
                        Some(Node::Alias(target)) => {
                            let rest: Vec<String> = target
                                .strip_prefix("/LOCALE/")
                                .unwrap_or(target)
                                .split('/')
                                .filter(|p| !p.is_empty())
                                .map(String::from)
                                .chain(path[i + 1..].iter().cloned())
                                .collect();
                            return self.resolve_depth(locale, &rest, depth + 1);
                        }
                        Some(next) => node = next,
                        None => {
                            found = false;
                            break;
                        }
                    }
                }
                if found && let Node::String(s) = node {
                    return Some(s.clone());
                }
            }
            at = parent?;
        }
    }
}

impl Node {
    /// The bundle's table (derb writes the file as one table named as the locale).
    fn get_bundle_root(&self) -> Option<&Node> {
        match self {
            Node::Table(entries) => entries.first().map(|(_, n)| n),
            _ => None,
        }
    }
}

/// derb's text: its resources as a table of one (the locale's).
fn parse(text: &str) -> Option<Node> {
    let tokens = tokenize(text)?;
    let mut at = 0;
    let mut entries = Vec::new();
    while at < tokens.len() {
        let (key, node) = resource(&tokens, &mut at)?;
        entries.push((key, node));
    }
    Some(Node::Table(entries))
}

#[derive(Debug, Clone, PartialEq)]
enum Token {
    Word(String),
    Quoted(String),
    Open,
    Close,
    Colon,
    Comma,
}

fn tokenize(text: &str) -> Option<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut chars = text.chars().peekable();
    while let Some(&c) = chars.peek() {
        match c {
            '/' => {
                // a comment to the line's end
                chars.next();
                if chars.peek() == Some(&'/') {
                    for c in chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                } else {
                    return None;
                }
            }
            c if c.is_whitespace() => {
                chars.next();
            }
            '{' => {
                chars.next();
                tokens.push(Token::Open);
            }
            '}' => {
                chars.next();
                tokens.push(Token::Close);
            }
            ':' => {
                chars.next();
                tokens.push(Token::Colon);
            }
            ',' => {
                chars.next();
                tokens.push(Token::Comma);
            }
            '"' => {
                chars.next();
                let mut s = String::new();
                loop {
                    let c = chars.next()?;
                    match c {
                        '"' => break,
                        '\\' => {
                            let e = chars.next()?;
                            match e {
                                'u' | 'U' => {
                                    let n = if e == 'u' { 4 } else { 8 };
                                    let hex: String = (0..n).filter_map(|_| chars.next()).collect();
                                    s.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                                }
                                'n' => s.push('\n'),
                                't' => s.push('\t'),
                                other => s.push(other),
                            }
                        }
                        c => s.push(c),
                    }
                }
                tokens.push(Token::Quoted(s));
            }
            _ => {
                let mut s = String::new();
                while let Some(&c) = chars.peek() {
                    if c.is_whitespace() || matches!(c, '{' | '}' | ':' | ',' | '"') {
                        break;
                    }
                    s.push(c);
                    chars.next();
                }
                tokens.push(Token::Word(s));
            }
        }
    }
    Some(tokens)
}

/// `key[:type]{ body }`.
fn resource(tokens: &[Token], at: &mut usize) -> Option<(String, Node)> {
    let key = match tokens.get(*at)? {
        Token::Word(w) | Token::Quoted(w) => w.clone(),
        _ => return None,
    };
    *at += 1;
    let mut kind = None;
    if tokens.get(*at) == Some(&Token::Colon) {
        *at += 1;
        if let Some(Token::Word(w)) = tokens.get(*at) {
            kind = Some(w.clone());
        }
        *at += 1;
    }
    if tokens.get(*at) != Some(&Token::Open) {
        return None;
    }
    *at += 1;
    let node = body(tokens, at, kind.as_deref())?;
    Some((key, node))
}

/// What is between a resource's braces (its closing one read).
fn body(tokens: &[Token], at: &mut usize, kind: Option<&str>) -> Option<Node> {
    let first = tokens.get(*at)?.clone();
    let next = tokens.get(*at + 1).cloned();
    match (first, next) {
        (Token::Close, _) => {
            *at += 1;
            Some(Node::Table(Vec::new()))
        }
        // A value: one string (an alias's path), or an array of values, or a number.
        (Token::Quoted(s), Some(Token::Close)) => {
            *at += 2;
            Some(if kind == Some("alias") { Node::Alias(s) } else { Node::String(s) })
        }
        (Token::Word(_), Some(Token::Close)) => {
            *at += 2;
            Some(Node::Other)
        }
        (Token::Quoted(_), _) | (Token::Word(_), Some(Token::Comma)) | (Token::Open, _) => {
            // An array: values (strings, numbers, nested arrays) up to its brace.
            let mut level = 1;
            while level > 0 {
                match tokens.get(*at)? {
                    Token::Open => level += 1,
                    Token::Close => level -= 1,
                    _ => {}
                }
                *at += 1;
            }
            Some(Node::Other)
        }
        _ => {
            let mut entries = Vec::new();
            while tokens.get(*at)? != &Token::Close {
                entries.push(resource(tokens, at)?);
            }
            *at += 1;
            Some(Node::Table(entries))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn derbs_text_is_read() {
        let text = "// comment\ntr{\n    %%Parent { \"root\" }\n    fields{\n        day{\n            relative{\n                -1 { \"dün\" }\n            }\n            relativeTime{\n                past{\n                    other { \"{0} gün önce\" }\n                }\n            }\n        }\n        day-short:alias { \"/LOCALE/fields/day\" }\n        x:intvector { 1, 2 }\n        y:int { 5 }\n        z { \"a\", \"b\" }\n        q { \"\\u202F\" }\n    }\n}\n";
        let root = parse(text).unwrap();
        let tr = root.get_bundle_root().unwrap();
        let fields = tr.get("fields").unwrap();
        assert!(
            matches!(fields.get("day").unwrap().get("relative").unwrap().get("-1"), Some(Node::String(s)) if s == "dün")
        );
        assert!(matches!(fields.get("day-short"), Some(Node::Alias(p)) if p == "/LOCALE/fields/day"));
        assert!(matches!(fields.get("q"), Some(Node::String(s)) if s == "\u{202f}"));
        let mut bundles = HashMap::new();
        bundles.insert("tr".to_string(), Bundle::Data(root));
        bundles.insert("tr_CY".to_string(), Bundle::Alias("tr".into()));
        let resolver = Resolver { bundles: &bundles };
        let path = |p: &str| p.split('/').map(String::from).collect::<Vec<_>>();
        assert_eq!(resolver.resolve("tr_CY", &path("fields/day-short/relative/-1")).as_deref(), Some("dün"));
        assert_eq!(
            resolver.resolve("tr", &path("fields/day/relativeTime/past/other")).as_deref(),
            Some("{0} gün önce")
        );
        assert_eq!(resolver.resolve("tr", &path("fields/week/relative/-1")), None);
        assert_eq!(
            alias_target(&"\0zh_Hant_TW\0".encode_utf16().flat_map(u16::to_le_bytes).collect::<Vec<_>>()).as_deref(),
            Some("zh_Hant_TW")
        );
        assert_eq!(cut_short("zh_Hant_TW"), "zh_Hant");
        assert_eq!(cut_short("zh"), "root");
    }
}
