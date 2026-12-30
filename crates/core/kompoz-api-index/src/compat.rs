//! (stage 20) Versions and compatibility: what each KompozR package declares of the core it works with, the tested
//! version set (a BOM) and the compatibility matrix, as the tools read them — xtask (which writes and checks them),
//! the macros (the build's check), the `kompoz` tool (`kompoz add` choosing versions, `kompoz doctor`'s report) and
//! the language server (the warnings on a Cargo.toml's dependency lines). Whether an app's packages go together, and
//! what to do where they don't, is [`graph`]'s: the one rule the tool and the editors both say.
//!
//! # What a package declares
//!
//! A package's manifest says what it is and which core it works with, in `[package.metadata.kompoz]`:
//!
//! ```toml
//! [package.metadata.kompoz]
//! part = "library"   # "core" (a crate of the core, released with it), "library" (an add-on), "tool", "umbrella"
//! core = "0.3.0"     # a library's and a tool's: the core releases it works with (Cargo's requirement syntax)
//! ```
//!
//! The umbrella, `kompoz` (`part = "umbrella"`), is the set's: its version is the tested set's number (the release's
//! tag, `v<its version>`), its dependencies the set's versions of the core's crates and of the libraries; it declares
//! no `core` (its dependencies on the core's crates are the core's version). As Compose's BOM, it moves with every
//! release, by the largest step of what the release changed; the core's crates keep one version of their own, and
//! each library its own (until KompozR 0.6.0 the umbrella was a crate of the core, its version the core's).
//!
//! Its dependencies on the core's crates have that same requirement (`kompoz-ui = { path = …, version = "0.3.0" }`),
//! its dependencies on sibling libraries their versions: Cargo resolves and checks those. What Cargo doesn't see is
//! declared beside them — the Android module (`[package.metadata.kompoz.android]`: its namespace, SDK levels and the
//! Maven artifacts it brings), the web's JavaScript (`[package.metadata.kompoz.web]`), the system's libraries loaded
//! at run time (`[[package.metadata.kompoz.system]]`: libmpv, GStreamer, WPE WebKit …, with the versions they must
//! be) — and the core's own crates all have one version, the core's: `kompoz-runtime`'s `links = "kompozr-core"`
//! keeps an app to one core (Cargo refuses a second one as it resolves, before anything is built).
//!
//! # The set and the matrix
//!
//! The tested set ([`Set`], the umbrella's `kompoz-set.txt`, published with `kompoz`): every package of a KompozR
//! release with the version tested together, and what each declares; an app taking the set's versions (the
//! umbrella's features do) meets no incompatibility. The matrix ([`Matrix`], the umbrella's `compat-matrix.txt`,
//! published with it too): each (package version, core version) pair CI has built together — every pair a
//! package's declaration admits is built, and a failure fails CI, so the matrix is what was tested, not what was
//! declared.
//!
//! Both are text, one record a line, fields separated by tabs (escaped as the index's, [`crate::escape`]), `#`
//! comments; a list field is its length, then its elements.
//!
//! ```text
//! kompoz-set 2
//! set <the set's version: the umbrella's>
//! core <the core's version>
//! crate <name> <version> <part> <library, `-` for none> <core requirement, `-` for the core's own crates>
//! android <crate> <module directory> <namespace> <min SDK> <compile SDK> <maven artifacts…>
//! web <crate> <module> <files…>
//! system <crate> <name> <version requirement, `-` for any> <required 0|1> <platforms…> <files…> <note>
//!
//! kompoz-compat-matrix 1
//! tested <crate> <version> <core version>
//! ```
//!
//! Format 2 of the set (KompozR 0.7.0) has the part `umbrella` (the umbrella's record; format 1's umbrella is a
//! `core` crate, its version the core's): [`Set::parse`] reads both, [`Set::write`] writes 2. The matrix has a row of
//! the umbrella for each set (its version and the set's core: [`Matrix::umbrella_cores`]), the one record of which
//! version of `kompoz` goes with which core; a matrix without one is of a KompozR whose umbrella had the core's
//! version.

use crate::{escape, fields, is_record, unescape};
use std::cmp::Ordering;
use std::fmt::{self, Write as _};

pub mod graph;

/// The first line of the set (the format [`Set::write`] writes).
pub const SET_HEADER: &str = "kompoz-set 2";
/// The first lines of the sets [`Set::parse`] reads: format 1 (KompozR 0.3.0 to 0.6.0, its umbrella a crate of the
/// core) and [`SET_HEADER`].
pub const SET_HEADERS: &[&str] = &["kompoz-set 1", SET_HEADER];
/// The first line of the matrix.
pub const MATRIX_HEADER: &str = "kompoz-compat-matrix 1";
/// The set's file name, in the umbrella crate's directory.
pub const SET_FILE: &str = "kompoz-set.txt";
/// The umbrella crate's name.
pub const UMBRELLA: &str = "kompoz";
/// `links` of the core's runtime: one core in an app's graph.
pub const CORE_LINKS: &str = "kompozr-core";

/// A version (SemVer 2: `major.minor.patch`, a pre-release after `-`; build metadata after `+` is dropped).
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    /// The pre-release's identifiers (`dev.1` → `["dev", "1"]`), empty for a release.
    pub pre: Vec<String>,
}

impl Version {
    pub fn new(major: u64, minor: u64, patch: u64) -> Version {
        Version { major, minor, patch, pre: Vec::new() }
    }

    pub fn parse(text: &str) -> Result<Version, String> {
        let t = text.trim();
        let t = t.split_once('+').map_or(t, |(v, _)| v);
        let (core, pre) = match t.split_once('-') {
            Some((c, p)) => (c, p.split('.').map(String::from).collect::<Vec<_>>()),
            None => (t, Vec::new()),
        };
        let nums: Vec<&str> = core.split('.').collect();
        let num = |s: &str| s.parse::<u64>().map_err(|_| format!("`{text}` isn't a version (major.minor.patch)"));
        match nums[..] {
            [a, b, c] if pre.iter().all(|p| !p.is_empty()) => {
                Ok(Version { major: num(a)?, minor: num(b)?, patch: num(c)?, pre })
            }
            _ => Err(format!("`{text}` isn't a version (major.minor.patch)")),
        }
    }

    fn triple(&self) -> (u64, u64, u64) {
        (self.major, self.minor, self.patch)
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.triple().cmp(&other.triple()).then_with(|| match (self.pre.is_empty(), other.pre.is_empty()) {
            (true, true) => Ordering::Equal,
            (true, false) => Ordering::Greater,
            (false, true) => Ordering::Less,
            (false, false) => {
                for (a, b) in self.pre.iter().zip(&other.pre) {
                    let o = match (a.parse::<u64>(), b.parse::<u64>()) {
                        (Ok(x), Ok(y)) => x.cmp(&y),
                        (Ok(_), Err(_)) => Ordering::Less,
                        (Err(_), Ok(_)) => Ordering::Greater,
                        (Err(_), Err(_)) => a.cmp(b),
                    };
                    if o != Ordering::Equal {
                        return o;
                    }
                }
                self.pre.len().cmp(&other.pre.len())
            }
        })
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)?;
        if !self.pre.is_empty() {
            write!(f, "-{}", self.pre.join("."))?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Caret,
    Tilde,
    Exact,
    Greater,
    GreaterEq,
    Less,
    LessEq,
    Wildcard,
}

/// One comparator of a requirement: an operator and a version of one to three numbers.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Comparator {
    op: Op,
    major: u64,
    minor: Option<u64>,
    patch: Option<u64>,
    pre: Vec<String>,
}

impl Comparator {
    fn parse(text: &str) -> Result<Comparator, String> {
        let t = text.trim();
        let (op, rest) = [
            (">=", Op::GreaterEq),
            ("<=", Op::LessEq),
            (">", Op::Greater),
            ("<", Op::Less),
            ("=", Op::Exact),
            ("^", Op::Caret),
            ("~", Op::Tilde),
        ]
        .iter()
        .find_map(|(p, op)| t.strip_prefix(p).map(|r| (*op, r.trim_start())))
        .unwrap_or((Op::Caret, t));
        let bad = || format!("`{text}` isn't a version requirement");
        let (core, pre) = match rest.split_once('-') {
            Some((c, p)) => (c, p.split('.').map(String::from).collect::<Vec<_>>()),
            None => (rest, Vec::new()),
        };
        let parts: Vec<&str> = core.split('.').collect();
        if parts.is_empty() || parts.len() > 3 {
            return Err(bad());
        }
        let wild = |s: &str| matches!(s, "*" | "x" | "X");
        let mut nums = Vec::new();
        let mut wildcard = false;
        for p in &parts {
            if wild(p) {
                wildcard = true;
            } else if wildcard {
                return Err(bad());
            } else {
                nums.push(p.parse::<u64>().map_err(|_| bad())?);
            }
        }
        if wildcard && (!pre.is_empty() || !matches!(op, Op::Caret | Op::Exact)) {
            return Err(bad());
        }
        if nums.is_empty() {
            // (`*`: any release)
            return Ok(Comparator { op: Op::Wildcard, major: 0, minor: None, patch: None, pre });
        }
        if !pre.is_empty() && nums.len() < 3 {
            return Err(bad());
        }
        Ok(Comparator {
            op: if wildcard { Op::Wildcard } else { op },
            major: nums[0],
            minor: nums.get(1).copied(),
            patch: nums.get(2).copied(),
            pre,
        })
    }

    fn matches(&self, v: &Version) -> bool {
        let lower = Version {
            major: self.major,
            minor: self.minor.unwrap_or(0),
            patch: self.patch.unwrap_or(0),
            pre: self.pre.clone(),
        };
        let (maj, min, pat) = (self.major, self.minor, self.patch);
        // (the first version past what the comparator's numbers cover)
        let upper_of = |major: u64, minor: Option<u64>, patch: Option<u64>| match (minor, patch) {
            (None, _) => Version::new(major + 1, 0, 0),
            (Some(m), None) => Version::new(major, m + 1, 0),
            (Some(m), Some(p)) => Version::new(major, m, p + 1),
        };
        // (below `upper`, a pre-release of `upper` itself excluded: `<0.4.0` doesn't take `0.4.0-dev`)
        let below = |upper: &Version| v < upper && !(v.triple() == upper.triple() && !v.pre.is_empty());
        match self.op {
            Op::Exact => match (min, pat) {
                (Some(_), Some(_)) => *v == lower,
                _ => *v >= lower && below(&upper_of(maj, min, pat)),
            },
            Op::Wildcard if self.minor.is_none() && self.major == 0 && self.patch.is_none() && self.pre.is_empty() => {
                true
            }
            Op::Wildcard => *v >= lower && below(&upper_of(maj, min, None)),
            Op::Greater => match (min, pat) {
                (Some(_), Some(_)) => *v > lower,
                _ => !below(&upper_of(maj, min, pat)),
            },
            Op::GreaterEq => *v >= lower,
            Op::Less => *v < lower && !(v.triple() == lower.triple() && !v.pre.is_empty() && lower.pre.is_empty()),
            Op::LessEq => match (min, pat) {
                (Some(_), Some(_)) => *v <= lower,
                _ => below(&upper_of(maj, min, pat)),
            },
            Op::Tilde => {
                let upper = match min {
                    Some(m) => Version::new(maj, m + 1, 0),
                    None => Version::new(maj + 1, 0, 0),
                };
                *v >= lower && below(&upper)
            }
            Op::Caret => {
                let upper = match (maj, min, pat) {
                    (0, None, _) => Version::new(1, 0, 0),
                    (0, Some(0), None) => Version::new(0, 1, 0),
                    (0, Some(0), Some(p)) => Version::new(0, 0, p + 1),
                    (0, Some(m), _) => Version::new(0, m + 1, 0),
                    (m, _, _) => Version::new(m + 1, 0, 0),
                };
                *v >= lower && below(&upper)
            }
        }
    }
}

/// A version requirement as Cargo writes them (`0.3.0` = `^0.3.0`, `~1.2`, `>=1.22, <2`, `=0.3.1`, `*`, `1.*`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VersionReq {
    text: String,
    comparators: Vec<Comparator>,
}

impl VersionReq {
    pub fn parse(text: &str) -> Result<VersionReq, String> {
        let t = text.trim();
        if t.is_empty() {
            return Err("an empty version requirement".to_string());
        }
        let comparators = t.split(',').map(Comparator::parse).collect::<Result<Vec<_>, _>>()?;
        Ok(VersionReq { text: t.to_string(), comparators })
    }

    /// Whether `v` meets every comparator. A pre-release only where a comparator names a pre-release of the same
    /// `major.minor.patch` (Cargo's rule: `0.4.0-dev.2` meets `0.4.0-dev`, never `0.3`).
    pub fn matches(&self, v: &Version) -> bool {
        if !v.pre.is_empty()
            && !self
                .comparators
                .iter()
                .any(|c| !c.pre.is_empty() && (c.major, c.minor, c.patch) == (v.major, Some(v.minor), Some(v.patch)))
        {
            return false;
        }
        self.comparators.iter().all(|c| c.matches(v))
    }

    /// The requirement as written.
    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// Whether `other` asks the same, however each is written (`0.3` and `^0.3`: `cargo metadata` writes a
    /// manifest's `"0.3"` as `^0.3`).
    pub fn same(&self, other: &VersionReq) -> bool {
        self.comparators == other.comparators
    }
}

impl fmt::Display for VersionReq {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text)
    }
}

/// What a package is to KompozR (`part` of its `[package.metadata.kompoz]`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Part {
    /// A crate of the core: released with it, its version the core's.
    Core,
    /// An add-on library.
    Library,
    /// A tool (the language server).
    Tool,
    /// The umbrella crate, `kompoz`: the tested set's, its version the set's number (format 2 of the set on).
    Umbrella,
}

impl Part {
    pub fn parse(s: &str) -> Result<Part, String> {
        match s {
            "core" => Ok(Part::Core),
            "library" => Ok(Part::Library),
            "tool" => Ok(Part::Tool),
            "umbrella" => Ok(Part::Umbrella),
            _ => Err(format!("part `{s}` is none of `core`, `library`, `tool`, `umbrella`")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Part::Core => "core",
            Part::Library => "library",
            Part::Tool => "tool",
            Part::Umbrella => "umbrella",
        }
    }
}

/// A package of the set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetCrate {
    pub name: String,
    pub version: Version,
    pub part: Part,
    /// The library it is part of (the umbrella's table: `media`), if it is one's.
    pub library: Option<String>,
    /// The core it works with (a library's, a tool's).
    pub core: Option<VersionReq>,
}

/// A package's Android module (`[package.metadata.kompoz.android]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Android {
    pub krate: String,
    /// Its directory beside the manifest (`android`).
    pub module: String,
    pub namespace: String,
    pub min_sdk: u32,
    pub compile_sdk: u32,
    /// The Maven artifacts it brings (`androidx.media3:media3-exoplayer-hls:1.11.1`).
    pub maven: Vec<String>,
}

/// A package's JavaScript on the web (`[package.metadata.kompoz.web]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Web {
    pub krate: String,
    pub module: String,
    pub files: Vec<String>,
}

/// A system library a package loads (`[[package.metadata.kompoz.system]]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct System {
    pub krate: String,
    /// What it is (`libmpv`, `GStreamer`, `WPE WebKit`).
    pub name: String,
    /// Its own versions that work (`>=0.35`), none: any.
    pub version: Option<VersionReq>,
    /// Whether the package fails without it (else it says it is unavailable, or falls back).
    pub required: bool,
    /// Where (`linux`, `windows`, `macos`, `android`, `web`).
    pub platforms: Vec<String>,
    /// The files loaded (`libmpv.so.2`, `libmpv-2.dll`).
    pub files: Vec<String>,
    pub note: String,
}

/// The tested version set: a release's packages tested together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Set {
    /// The set's version: the umbrella's (`kompoz`'s).
    pub version: Option<Version>,
    pub core: Option<Version>,
    pub crates: Vec<SetCrate>,
    pub android: Vec<Android>,
    pub web: Vec<Web>,
    pub system: Vec<System>,
}

/// Writes a list field: its length, then its elements.
fn list(out: &mut String, items: &[String]) {
    let _ = write!(out, "\t{}", items.len());
    for i in items {
        let _ = write!(out, "\t{}", escape(i));
    }
}

/// A record's fields, unescaped, read one by one.
struct Fields<'a> {
    it: std::str::Split<'a, char>,
    line: &'a str,
}

impl<'a> Fields<'a> {
    fn new(line: &'a str) -> Fields<'a> {
        Fields { it: fields(line), line }
    }

    fn next(&mut self) -> Result<String, String> {
        self.it.next().map(|f| unescape(f).into_owned()).ok_or_else(|| format!("too few fields: {}", self.line))
    }

    fn list(&mut self) -> Result<Vec<String>, String> {
        let n: usize = self.next()?.parse().map_err(|_| format!("a list's length isn't a number: {}", self.line))?;
        (0..n).map(|_| self.next()).collect()
    }

    fn opt(&mut self) -> Result<Option<String>, String> {
        Ok(Some(self.next()?).filter(|f| f != "-"))
    }

    fn end(mut self) -> Result<(), String> {
        match self.it.next() {
            None => Ok(()),
            Some(_) => Err(format!("too many fields: {}", self.line)),
        }
    }
}

/// The records of a text whose first record is one of `headers` (the newest last), and which one (its index).
fn records<'a>(text: &'a str, headers: &[&str]) -> Result<(usize, impl Iterator<Item = &'a str>), String> {
    let mut lines = text.lines().filter(|l| is_record(l));
    let newest = headers.last().copied().unwrap_or_default();
    match lines.next() {
        Some(l) => match headers.iter().position(|h| *h == l) {
            Some(i) => Ok((i, lines)),
            None => {
                Err(format!("`{l}` isn't `{newest}` (another version of the format? a newer one: update the tool)"))
            }
        },
        None => Err(format!("empty (no `{newest}`)")),
    }
}

impl Set {
    pub fn parse(text: &str) -> Result<Set, String> {
        let mut set = Set::default();
        let (format, lines) = records(text, SET_HEADERS)?;
        for line in lines {
            let mut f = Fields::new(line);
            match f.next()?.as_str() {
                "set" => set.version = Some(Version::parse(&f.next()?)?),
                "core" => set.core = Some(Version::parse(&f.next()?)?),
                "crate" => {
                    let c = SetCrate {
                        name: f.next()?,
                        version: Version::parse(&f.next()?)?,
                        part: Part::parse(&f.next()?)?,
                        library: f.opt()?,
                        core: f.opt()?.map(|r| VersionReq::parse(&r)).transpose()?,
                    };
                    if c.part == Part::Umbrella && format == 0 {
                        return Err(format!("the part `umbrella` is format 2's, not {}'s: {line}", SET_HEADERS[0]));
                    }
                    set.crates.push(c);
                }
                "android" => set.android.push(Android {
                    krate: f.next()?,
                    module: f.next()?,
                    namespace: f.next()?,
                    min_sdk: f.next()?.parse().map_err(|_| format!("min SDK isn't a number: {line}"))?,
                    compile_sdk: f.next()?.parse().map_err(|_| format!("compile SDK isn't a number: {line}"))?,
                    maven: f.list()?,
                }),
                "web" => set.web.push(Web { krate: f.next()?, module: f.next()?, files: f.list()? }),
                "system" => set.system.push(System {
                    krate: f.next()?,
                    name: f.next()?,
                    version: f.opt()?.map(|r| VersionReq::parse(&r)).transpose()?,
                    required: f.next()? == "1",
                    platforms: f.list()?,
                    files: f.list()?,
                    note: f.next()?,
                }),
                other => return Err(format!("unknown record `{other}`: {line}")),
            }
            f.end()?;
        }
        Ok(set)
    }

    /// The set as its file holds it, `comment` (lines without their `# `) first.
    pub fn write(&self, comment: &str) -> String {
        let mut out = String::new();
        for l in comment.lines() {
            out += if l.is_empty() { "#\n".to_string() } else { format!("# {l}\n") }.as_str();
        }
        out += SET_HEADER;
        out.push('\n');
        if let Some(v) = &self.version {
            let _ = writeln!(out, "set\t{v}");
        }
        if let Some(v) = &self.core {
            let _ = writeln!(out, "core\t{v}");
        }
        for c in &self.crates {
            let _ = writeln!(
                out,
                "crate\t{}\t{}\t{}\t{}\t{}",
                escape(&c.name),
                c.version,
                c.part.as_str(),
                escape(c.library.as_deref().unwrap_or("-")),
                escape(c.core.as_ref().map_or("-", |r| r.as_str())),
            );
        }
        for a in &self.android {
            let _ = write!(
                out,
                "android\t{}\t{}\t{}\t{}\t{}",
                escape(&a.krate),
                escape(&a.module),
                escape(&a.namespace),
                a.min_sdk,
                a.compile_sdk
            );
            list(&mut out, &a.maven);
            out.push('\n');
        }
        for w in &self.web {
            let _ = write!(out, "web\t{}\t{}", escape(&w.krate), escape(&w.module));
            list(&mut out, &w.files);
            out.push('\n');
        }
        for s in &self.system {
            let _ = write!(
                out,
                "system\t{}\t{}\t{}\t{}",
                escape(&s.krate),
                escape(&s.name),
                escape(s.version.as_ref().map_or("-", |r| r.as_str())),
                if s.required { 1 } else { 0 }
            );
            list(&mut out, &s.platforms);
            list(&mut out, &s.files);
            let _ = writeln!(out, "\t{}", escape(&s.note));
        }
        out
    }

    /// The set's package of that name.
    pub fn krate(&self, name: &str) -> Option<&SetCrate> {
        self.crates.iter().find(|c| c.name == name)
    }
}

/// The compatibility matrix: the (package version, core version) pairs CI built together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matrix {
    /// (crate, its version, the core's version), sorted.
    pub tested: Vec<(String, Version, Version)>,
}

impl Matrix {
    pub fn parse(text: &str) -> Result<Matrix, String> {
        let mut m = Matrix::default();
        for line in records(text, &[MATRIX_HEADER])?.1 {
            let mut f = Fields::new(line);
            match f.next()?.as_str() {
                "tested" => {
                    m.tested.push((f.next()?, Version::parse(&f.next()?)?, Version::parse(&f.next()?)?));
                }
                other => return Err(format!("unknown record `{other}`: {line}")),
            }
            f.end()?;
        }
        m.tested.sort();
        Ok(m)
    }

    pub fn write(&self, comment: &str) -> String {
        let mut out = String::new();
        for l in comment.lines() {
            out += if l.is_empty() { "#\n".to_string() } else { format!("# {l}\n") }.as_str();
        }
        out += MATRIX_HEADER;
        out.push('\n');
        let mut rows = self.tested.clone();
        rows.sort();
        rows.dedup();
        for (c, v, core) in rows {
            let _ = writeln!(out, "tested\t{}\t{v}\t{core}", escape(&c));
        }
        out
    }

    /// Whether `krate` `version` was built with core `core`.
    pub fn tested(&self, krate: &str, version: &Version, core: &Version) -> bool {
        self.tested.iter().any(|(c, v, k)| c == krate && v == version && k == core)
    }

    /// The newest version of `krate` tested with core `core`.
    pub fn newest_for_core(&self, krate: &str, core: &Version) -> Option<&Version> {
        self.tested.iter().filter(|(c, _, k)| c == krate && k == core).map(|(_, v, _)| v).max()
    }

    /// The versions of `krate` the matrix has (each once), oldest first.
    pub fn versions_of(&self, krate: &str) -> Vec<&Version> {
        let mut versions: Vec<&Version> =
            self.tested.iter().filter(|(c, _, _)| c == krate).map(|(_, v, _)| v).collect();
        versions.sort();
        versions.dedup();
        versions
    }

    /// The cores the matrix has (each once), oldest first.
    pub fn cores(&self) -> Vec<&Version> {
        let mut cores: Vec<&Version> = self.tested.iter().map(|(_, _, k)| k).collect();
        cores.sort();
        cores.dedup();
        cores
    }

    /// The umbrella's versions the matrix has, each with the core of its set (oldest first); none in a matrix of a
    /// KompozR whose umbrella had the core's version (before its rows: up to 0.6.0).
    pub fn umbrella_cores(&self) -> Vec<(&Version, &Version)> {
        self.tested.iter().filter(|(c, _, _)| c == UMBRELLA).map(|(_, v, k)| (v, k)).collect()
    }

    /// The cores `krate` `version` was tested with, oldest first.
    pub fn cores_of(&self, krate: &str, version: &Version) -> Vec<&Version> {
        let mut cores: Vec<&Version> =
            self.tested.iter().filter(|(c, v, _)| c == krate && v == version).map(|(_, _, k)| k).collect();
        cores.sort();
        cores
    }
}

/// A package of an app's resolved graph, as `kompoz doctor` and the build's check see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    pub name: String,
    pub version: Version,
    /// What its manifest declares (`[package.metadata.kompoz] core`), if it is a KompozR library or tool.
    pub core: Option<VersionReq>,
}

/// What a check of an app's packages found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Finding {
    /// A package declares a core the app's isn't; `newest` is its newest version tested with the app's core (the
    /// matrix's), if any.
    NeedsOtherCore { krate: String, version: Version, wants: VersionReq, core: Version, newest: Option<Version> },
    /// A package's version and the core were never built together (declared compatible, absent from the matrix).
    Untested { krate: String, version: Version, core: Version },
}

impl fmt::Display for Finding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Finding::NeedsOtherCore { krate, version, wants, core, newest } => {
                write!(f, "{krate} {version} works with KompozR's core {wants}, and this app's core is {core}: ")?;
                match newest {
                    Some(n) => {
                        write!(f, "use {krate} {n} (the newest one tested with core {core}), or a core it takes")
                    }
                    None => write!(f, "use a core it takes ({wants}); no version of {krate} was tested with {core}"),
                }
            }
            Finding::Untested { krate, version, core } => {
                write!(f, "{krate} {version} declares core {core} but was never built with it (not in the matrix)")
            }
        }
    }
}

/// The findings of an app's packages against its core `core` (the core's crates' version): each package whose
/// declaration doesn't take it (with the newest version the matrix has tested with that core), and — with a
/// matrix — each one that takes it but was never built with it.
pub fn check(packages: &[Resolved], core: &Version, matrix: Option<&Matrix>) -> Vec<Finding> {
    let mut out = Vec::new();
    for p in packages {
        let Some(wants) = &p.core else { continue };
        if !wants.matches(core) {
            out.push(Finding::NeedsOtherCore {
                krate: p.name.clone(),
                version: p.version.clone(),
                wants: wants.clone(),
                core: core.clone(),
                newest: matrix.and_then(|m| m.newest_for_core(&p.name, core)).cloned(),
            });
        } else if let Some(m) = matrix
            && !m.tested(&p.name, &p.version, core)
        {
            out.push(Finding::Untested { krate: p.name.clone(), version: p.version.clone(), core: core.clone() });
        }
    }
    out
}

/// A manifest's `[package.metadata.kompoz]` string value of `key` (`part`, `core`); none where it has none. Read as
/// text (the manifest of a package cargo downloaded, a path package's), lines `key = "value"` of that table.
pub fn manifest_value(manifest: &str, key: &str) -> Option<String> {
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[package.metadata.kompoz]";
            continue;
        }
        if !inside {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else { continue };
        if k.trim().trim_matches('"') != key {
            continue;
        }
        let v = v.trim();
        let q = v.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let end = v[1..].find(q)?;
        return Some(v[1..1 + end].to_string());
    }
    None
}

/// A manifest's `[package] version` when it is written there (not `version.workspace = true`).
pub fn manifest_version(manifest: &str) -> Option<String> {
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if line.starts_with('[') {
            inside = line == "[package]";
            continue;
        }
        if inside
            && let Some((k, v)) = line.split_once('=')
            && k.trim() == "version"
        {
            let v = v.trim();
            let v = v.strip_prefix('"')?;
            return Some(v[..v.find('"')?].to_string());
        }
    }
    None
}

/// The build's check (the macros', at a crate's first expansion): each package in `dirs` (the graph's, their
/// directories) whose manifest declares a core that `core` (the macros' own version: the core's) isn't, said as
/// one error with what to do. Packages without a declaration, or whose manifests can't be read, are passed over.
pub fn check_dirs(dirs: &[(String, std::path::PathBuf)], core: &str) -> Result<(), String> {
    let Ok(core) = Version::parse(core) else { return Ok(()) };
    let mut packages = Vec::new();
    for (name, dir) in dirs {
        let Ok(manifest) = std::fs::read_to_string(dir.join("Cargo.toml")) else { continue };
        let Some(wants) = manifest_value(&manifest, "core") else { continue };
        let Ok(wants) = VersionReq::parse(&wants) else { continue };
        // (a workspace's own package with `version.workspace = true`: built from the same tree as the core)
        let Some(version) = manifest_version(&manifest).and_then(|v| Version::parse(&v).ok()) else { continue };
        packages.push(Resolved { name: name.clone(), version, core: Some(wants) });
    }
    let findings = check(&packages, &core, None);
    if findings.is_empty() {
        return Ok(());
    }
    let mut message = String::from("KompozR's versions don't fit together:");
    for f in &findings {
        let _ = write!(message, "\n  - {f}");
    }
    message +=
        "\n(`kompoz doctor` tells the versions that fit; the umbrella `kompoz` with features takes a tested set)";
    Err(message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(s: &str) -> Version {
        Version::parse(s).unwrap()
    }

    fn m(req: &str, version: &str) -> bool {
        VersionReq::parse(req).unwrap().matches(&v(version))
    }

    #[test]
    fn versions_order() {
        assert!(v("0.3.0") < v("0.3.1"));
        assert!(v("0.4.0-dev") < v("0.4.0"));
        assert!(v("0.4.0-dev.2") < v("0.4.0-dev.10"));
        assert!(v("0.4.0-alpha") < v("0.4.0-beta"));
        assert!(v("1.0.0-1") < v("1.0.0-a"));
        assert_eq!(v("1.2.3+build").to_string(), "1.2.3");
        assert!(Version::parse("1.2").is_err());
    }

    #[test]
    fn requirements_as_cargo_reads_them() {
        assert!(m("0.3.0", "0.3.0") && m("0.3.0", "0.3.9") && !m("0.3.0", "0.4.0") && !m("0.3.1", "0.3.0"));
        assert!(m("1.2", "1.9.0") && !m("1.2", "2.0.0") && !m("1.2", "1.1.0"));
        assert!(m("0.0.3", "0.0.3") && !m("0.0.3", "0.0.4"));
        assert!(m("~1.2.3", "1.2.9") && !m("~1.2.3", "1.3.0"));
        assert!(m("=0.3.1", "0.3.1") && !m("=0.3.1", "0.3.2"));
        assert!(m(">=1.22, <2", "1.24.0") && !m(">=1.22, <2", "1.20.0") && !m(">=1.22, <2", "2.0.0"));
        assert!(m("*", "7.1.0") && m("1.*", "1.5.0") && !m("1.*", "2.0.0") && m("0.3.x", "0.3.4"));
        assert!(m(">0.3", "0.4.0") && !m(">0.3", "0.3.5") && m("<=0.3", "0.3.9") && !m("<=0.3", "0.4.0"));
        // (pre-releases only by a comparator naming one of the same numbers)
        assert!(!m("0.3", "0.4.0-dev") && !m("<0.4.0", "0.4.0-dev"));
        assert!(m("0.4.0-dev", "0.4.0-dev.3") && m("0.4.0-dev", "0.4.0") && !m("0.4.0-dev", "0.5.0"));
        assert!(
            VersionReq::parse("").is_err() && VersionReq::parse("abc").is_err() && VersionReq::parse(">=1.*").is_err()
        );
    }

    #[test]
    fn the_set_round_trips() {
        let set = Set {
            version: Some(v("0.3.0")),
            core: Some(v("0.3.0")),
            crates: vec![
                SetCrate {
                    name: "kompoz".into(),
                    version: v("0.7.0"),
                    part: Part::Umbrella,
                    library: None,
                    core: None,
                },
                SetCrate { name: "kompoz-ui".into(), version: v("0.3.0"), part: Part::Core, library: None, core: None },
                SetCrate {
                    name: "kompoz-media".into(),
                    version: v("0.3.0"),
                    part: Part::Library,
                    library: Some("media".into()),
                    core: Some(VersionReq::parse("0.3.0").unwrap()),
                },
            ],
            android: vec![Android {
                krate: "kompoz-media-hls".into(),
                module: "android".into(),
                namespace: "dev.kompozr.media.hls".into(),
                min_sdk: 29,
                compile_sdk: 36,
                maven: vec!["androidx.media3:media3-exoplayer-hls:1.11.1".into()],
            }],
            web: vec![Web { krate: "kompoz-media".into(), module: "src/web/media.js".into(), files: vec![] }],
            system: vec![System {
                krate: "kompoz-mpv".into(),
                name: "libmpv".into(),
                version: Some(VersionReq::parse(">=0.35").unwrap()),
                required: false,
                platforms: vec!["linux".into(), "windows".into()],
                files: vec!["libmpv.so.2".into()],
                note: "client API 2.x\twith a tab".into(),
            }],
        };
        let text = set.write("a comment\n\nmore");
        assert!(text.starts_with("# a comment\n#\n# more\nkompoz-set 2\n"));
        assert_eq!(Set::parse(&text).unwrap(), set);
        assert!(Set::parse("kompoz-set 3\n").unwrap_err().contains("update the tool"));
        assert!(Set::parse("kompoz-set 2\ncrate\tx\n").is_err());
        // (format 1: KompozR 0.6.0's, the umbrella a crate of the core; it has no `umbrella` part)
        let old = Set::parse("kompoz-set 1\nset\t0.6.0\ncore\t0.6.0\ncrate\tkompoz\t0.6.0\tcore\t-\t-\n").unwrap();
        assert_eq!((old.version, old.crates[0].part), (Some(v("0.6.0")), Part::Core));
        assert!(Set::parse("kompoz-set 1\ncrate\tkompoz\t0.7.0\tumbrella\t-\t-\n").is_err());
    }

    #[test]
    fn the_check_says_what_to_use() {
        let mut matrix = Matrix::default();
        matrix.tested.push(("kompoz-media".into(), v("0.3.2"), v("0.3.0")));
        matrix.tested.push(("kompoz-media".into(), v("0.4.0"), v("0.4.0")));
        let text = matrix.write("");
        assert_eq!(Matrix::parse(&text).unwrap(), matrix);
        assert!(matrix.umbrella_cores().is_empty());
        matrix.tested.push(("kompoz".into(), v("0.7.0"), v("0.6.0")));
        assert_eq!(matrix.umbrella_cores(), [(&v("0.7.0"), &v("0.6.0"))]);
        matrix.tested.pop();
        let app = [
            Resolved {
                name: "kompoz-media".into(),
                version: v("0.4.0"),
                core: Some(VersionReq::parse("0.4.0").unwrap()),
            },
            Resolved { name: "kompoz-ui".into(), version: v("0.3.0"), core: None },
        ];
        let found = check(&app, &v("0.3.0"), Some(&matrix));
        assert_eq!(found.len(), 1);
        let text = found[0].to_string();
        assert!(text.contains("kompoz-media 0.4.0 works with KompozR's core 0.4.0"), "{text}");
        assert!(text.contains("use kompoz-media 0.3.2"), "{text}");
        let untested = [Resolved { name: "kompoz-media".into(), version: v("0.3.1"), core: app[0].core.clone() }];
        assert_eq!(
            check(&untested, &v("0.4.0"), Some(&matrix)),
            vec![Finding::Untested { krate: "kompoz-media".into(), version: v("0.3.1"), core: v("0.4.0") }]
        );
        assert!(check(&untested, &v("0.4.0"), None).is_empty());
    }

    #[test]
    fn manifests_are_read() {
        let manifest = "[package]\nname = \"x\"\nversion = \"0.3.1\"\n\n[package.metadata.kompoz]\npart = \"library\"\ncore = \">=0.3, <0.5\" # the cores\n\n[dependencies]\ncore = \"1\"\n";
        assert_eq!(manifest_value(manifest, "core").as_deref(), Some(">=0.3, <0.5"));
        assert_eq!(manifest_value(manifest, "part").as_deref(), Some("library"));
        assert_eq!(manifest_version(manifest).as_deref(), Some("0.3.1"));
        assert_eq!(manifest_version("[package]\nversion.workspace = true\n"), None);
    }
}
