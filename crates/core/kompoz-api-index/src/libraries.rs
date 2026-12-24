//! (stage 20) The umbrella crate's table of libraries: `libraries.txt` beside `kompoz`'s manifest
//! (`crates/core/kompoz/libraries.txt` in a checkout, published with the crate). Which library and feature each of
//! KompozR's crates is, and what the prelude does with the names several crates' packages have.
//!
//! This module is the table's one model and parser: KompozR's own tasks read it through here (`cargo xtask
//! kotlin-index`, `features`, `catalog`, `versions`, `android-packages`, the web's tests: [`Mode::Strict`]), and so
//! does the `kompoz` tool, which reads the table of whichever KompozR an app has ([`Mode::Reader`]). Nothing else
//! parses the file: a record kind added here is known to every reader that takes this crate.
//!
//! # The format
//!
//! Text, one record a line, its fields separated by spaces; `#` starts a comment line; empty lines mean nothing.
//!
//! ```text
//! format <major>.<minor>                     the table's format: the first record ([`FORMAT`])
//! library <name> <feature | -> <crate>…      a library: the umbrella's feature enabling it (`-`: the core, always
//!                                            there) and its crates (`kompoz_ui`: Rust's names)
//! pick <Name> <crate> <path>                 the prelude's pick of a name several crates' packages have: that
//!                                            crate's item, at that path in it (`draw::Canvas`)
//! none <Name>                                a name the packages' catalogs have that no crate's prelude has as an item
//! only <Name> <crate>                        a name only this crate's prelude has as a Rust item of that name
//! by-import <Name>                           a name of several crates' packages the prelude has none of: a Kotlin
//!                                            file says which by its import
//! icon-theme <Theme> <feature> [core]        a Material icon theme, the feature having every icon of it; `core`:
//!                                            the `icons` library has the core set's icons of it
//! ```
//!
//! No crate is in two libraries, and no name is decided twice (`pick`, `none`, `only`, `by-import` together).
//!
//! # The format's version
//!
//! The rule is [`crate::format`]'s. For this table:
//!
//! - **1.0** is the table as KompozR 0.4.0 published it: `library`, `pick`, `none`, `only`, `icon-theme`, and no
//!   `format` record. A table without the record is read as 1.0 by a reader; KompozR's own (strict) must say its
//!   format.
//! - **1.1** added the `format` record and `by-import`.
//!
//! A new kind of record that a parser not knowing it can leave out is a new minor: add it to [`Table::parse`] and to
//! the list above, move [`FORMAT`]'s minor and the table's `format` record together (the strict parser refuses one
//! without the other), and note it in this list. Anything else — a kind's fields or meaning changed, a kind removed,
//! a new kind that changes how the others are read — is a new major: every `kompoz` tool older than it refuses the
//! table and says to update, so it is done only with a release that says so.
//!
//! - **Strict** ([`Mode::Strict`], KompozR's own checks): the first record is `format` of [`FORMAT`] exactly; an
//!   unknown kind of record is an error with its file and line.
//! - **Reader** ([`Mode::Reader`], the tool): a table of a newer minor is read, its unknown kinds of record left out
//!   ([`Table::skipped`] has them); a table of a newer major is refused ("this KompozR's table of libraries (format
//!   2.0) is newer than this kompoz tool understands (format 1.1): update the tool"); an unknown kind in a table that
//!   isn't newer is an error. A record of a known kind that doesn't read is an error in both modes.

pub use crate::format::{Format, Mode};
use std::collections::BTreeMap;
use std::path::Path;

/// The table's file, beside the umbrella's manifest.
pub const FILE: &str = "libraries.txt";
/// Its place in a KompozR checkout.
pub const PATH: &str = "crates/core/kompoz/libraries.txt";
/// The format this parser is of (the module's list says what each version added).
pub const FORMAT: Format = Format::new(1, 1);
/// The format of a table without a `format` record: KompozR 0.4.0's.
pub const UNVERSIONED: Format = Format::new(1, 0);

/// A library of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library {
    pub name: String,
    /// The umbrella's feature enabling it; `None` for the core.
    pub feature: Option<String>,
    /// Its crates, by Rust's names (`kompoz_media_engine`).
    pub crates: Vec<String>,
}

/// A pick of the prelude.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub name: String,
    pub krate: String,
    /// Its path in the crate (`draw::Canvas`).
    pub path: String,
}

/// A name several crates' packages have that only one crate's prelude has as a Rust item of that name (the others'
/// Kotlin name is another Rust one's: Material 3's `WindowSizeClass` is `Material3WindowSizeClass`). Not a pick:
/// Kotlin's files go on naming theirs by their imports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Only {
    pub name: String,
    pub krate: String,
}

/// An icon theme of the table: its Kotlin name (`Outlined`), the umbrella's feature having every icon of it, and
/// whether the `icons` library has the core set's icons of it (`Filled`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconTheme {
    pub theme: String,
    pub feature: String,
    pub core: bool,
}

/// A record a reader left out: of a kind a newer minor of the format added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// Its line in the file, from 1.
    pub line: usize,
    /// Its kind (its first word).
    pub kind: String,
}

/// The table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// The format the table says ([`UNVERSIONED`] where it says none).
    pub format: Format,
    pub libraries: Vec<Library>,
    /// Material's icon themes (`icon-theme`).
    pub icon_themes: Vec<IconTheme>,
    pub picks: Vec<Pick>,
    /// The names the packages' catalogs have that no crate's prelude has as an item (a method's, a variant's, a
    /// private module's): never the prelude's (`none`).
    pub nones: Vec<String>,
    pub onlys: Vec<Only>,
    /// The names several crates' packages have that the prelude has none of and that have no Compose default
    /// (`MediaInfo`: the media engine's, Nucleus's, and the UI's host's): a Kotlin file says which by its import
    /// (`by-import`).
    pub by_imports: Vec<String>,
    /// The records a reader left out (a newer minor's kinds); none in a strict parse.
    pub skipped: Vec<Skipped>,
}

impl Default for Table {
    /// A table of no library (an app whose graph has no umbrella crate).
    fn default() -> Table {
        Table {
            format: FORMAT,
            libraries: Vec::new(),
            icon_themes: Vec::new(),
            picks: Vec::new(),
            nones: Vec::new(),
            onlys: Vec::new(),
            by_imports: Vec::new(),
            skipped: Vec::new(),
        }
    }
}

impl Table {
    /// The table of `text`. `file` is what the errors call it (`crates/core/kompoz/libraries.txt`, or the path
    /// it was read from): each is `<file>:<line>: …`.
    pub fn parse(text: &str, file: &str, mode: Mode) -> Result<Table, String> {
        const WHAT: &str = "this KompozR's table of libraries";
        let mut t = Table { format: UNVERSIONED, ..Table::default() };
        let mut skip_unknown = None;
        // (where each crate and each decided name is, for the second one's error)
        let mut crates: BTreeMap<&str, usize> = BTreeMap::new();
        let mut names: BTreeMap<&str, usize> = BTreeMap::new();
        for (n, line) in text.lines().enumerate().map(|(n, l)| (n + 1, l.trim())) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let words: Vec<&str> = line.split_whitespace().collect();
            let first = skip_unknown.is_none();
            if let ["format", ..] = words[..] {
                let version = match words[..] {
                    [_, v] if first => Format::parse(v),
                    _ if !first => return Err(format!("{file}:{n}: `format` is the table's first record")),
                    _ => None,
                };
                t.format = version.ok_or_else(|| format!("{file}:{n}: not `format <major>.<minor>`: {line}"))?;
                skip_unknown = Some(FORMAT.admits(t.format, mode, WHAT).map_err(|e| format!("{file}:{n}: {e}"))?);
                continue;
            }
            if first {
                if mode == Mode::Strict {
                    return Err(format!("{file}:{n}: the table's first record is `format {FORMAT}`, not: {line}"));
                }
                skip_unknown = Some(false);
            }
            let mut decide = |name| match names.insert(name, n) {
                Some(other) => Err(format!("{file}:{n}: `{name}` is picked twice (line {other} too)")),
                None => Ok(()),
            };
            match words[..] {
                ["library", name, feature, ref of @ ..] if !of.is_empty() => {
                    for k in of {
                        if let Some(other) = crates.insert(k, n) {
                            return Err(format!("{file}:{n}: the crate {k} is in two libraries (line {other} too)"));
                        }
                    }
                    t.libraries.push(Library {
                        name: name.to_string(),
                        feature: (feature != "-").then(|| feature.to_string()),
                        crates: of.iter().map(|c| c.to_string()).collect(),
                    });
                }
                ["pick", name, krate, path] => {
                    decide(name)?;
                    t.picks.push(Pick { name: name.to_string(), krate: krate.to_string(), path: path.to_string() });
                }
                ["none", name] => {
                    decide(name)?;
                    t.nones.push(name.to_string());
                }
                ["only", name, krate] => {
                    decide(name)?;
                    t.onlys.push(Only { name: name.to_string(), krate: krate.to_string() });
                }
                ["by-import", name] => {
                    decide(name)?;
                    t.by_imports.push(name.to_string());
                }
                ["icon-theme", theme, feature, ref rest @ ..] if matches!(rest, [] | ["core"]) => t
                    .icon_themes
                    .push(IconTheme { theme: theme.to_string(), feature: feature.to_string(), core: !rest.is_empty() }),
                [kind @ ("library" | "pick" | "none" | "only" | "by-import" | "icon-theme"), ..] => {
                    return Err(format!("{file}:{n}: a `{kind}` record doesn't read so: {line}"));
                }
                [kind, ..] if skip_unknown == Some(true) => t.skipped.push(Skipped { line: n, kind: kind.to_string() }),
                _ => {
                    return Err(format!(
                        "{file}:{n}: neither `library …`, `pick …`, `none …`, `only …`, `by-import …` nor \
                         `icon-theme …` (format {}): {line}",
                        t.format
                    ));
                }
            }
        }
        if skip_unknown.is_none() && mode == Mode::Strict {
            return Err(format!("{file}: the table's first record is `format {FORMAT}`: it has no record"));
        }
        Ok(t)
    }

    /// The table read from the file at `path` (its errors name that path).
    pub fn read(path: &Path, mode: Mode) -> Result<Table, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        Table::parse(&text, &path.display().to_string(), mode)
    }

    /// The table of the umbrella crate in `dir` (its [`FILE`]).
    pub fn of_umbrella(dir: &Path, mode: Mode) -> Result<Table, String> {
        Table::read(&dir.join(FILE), mode)
    }

    /// The library `krate` is part of, by Rust's name of the crate or its package's (`kompoz_media_engine`,
    /// `kompoz-media-engine`).
    pub fn library_of(&self, krate: &str) -> Option<&Library> {
        let same = |c: &String| c.len() == krate.len() && c.bytes().zip(krate.bytes()).all(|(a, b)| a == dash(b));
        self.libraries.iter().find(|l| l.crates.iter().any(same))
    }

    /// The library whose umbrella feature is `feature`.
    pub fn by_feature(&self, feature: &str) -> Option<&Library> {
        self.libraries.iter().find(|l| l.feature.as_deref() == Some(feature))
    }

    /// The library named `name` (`media`, `core`).
    pub fn by_name(&self, name: &str) -> Option<&Library> {
        self.libraries.iter().find(|l| l.name == name)
    }
}

/// A package name's `-` as the crate name's `_`.
fn dash(b: u8) -> u8 {
    if b == b'-' { b'_' } else { b }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "kompoz/libraries.txt";

    /// Every kind of record of format 1.1.
    const ALL: &str = "# KompozR's libraries\n\
                       format 1.1\n\
                       \n\
                       library core - kompoz_runtime kompoz_ui\n\
                       library media media kompoz_media kompoz_media_engine\n\
                       pick Canvas kompoz_ui draw::Canvas\n\
                       none Item\n\
                       only WindowSizeClass kompoz_material3_adaptive\n\
                       by-import MediaInfo\n\
                       icon-theme Filled icons-filled core\n\
                       icon-theme TwoTone icons-twotone\n";

    fn strict(text: &str) -> Result<Table, String> {
        Table::parse(text, FILE, Mode::Strict)
    }

    fn reader(text: &str) -> Result<Table, String> {
        Table::parse(text, FILE, Mode::Reader)
    }

    #[test]
    fn every_kind_of_record_is_read() {
        let t = strict(ALL).unwrap();
        assert_eq!(t.format, FORMAT);
        assert_eq!(t.libraries.len(), 2);
        assert_eq!(
            t.libraries[0],
            Library { name: "core".into(), feature: None, crates: vec!["kompoz_runtime".into(), "kompoz_ui".into()] }
        );
        assert_eq!(t.libraries[1].feature.as_deref(), Some("media"));
        assert_eq!(t.picks, [Pick { name: "Canvas".into(), krate: "kompoz_ui".into(), path: "draw::Canvas".into() }]);
        assert_eq!(t.nones, ["Item"]);
        assert_eq!(t.onlys, [Only { name: "WindowSizeClass".into(), krate: "kompoz_material3_adaptive".into() }]);
        assert_eq!(t.by_imports, ["MediaInfo"]);
        assert_eq!(t.icon_themes[0], IconTheme { theme: "Filled".into(), feature: "icons-filled".into(), core: true });
        assert_eq!(
            t.icon_themes[1],
            IconTheme { theme: "TwoTone".into(), feature: "icons-twotone".into(), core: false }
        );
        assert!(t.skipped.is_empty());
        // (both modes read a table of the parser's own format alike)
        assert_eq!(reader(ALL).unwrap(), t);
    }

    #[test]
    fn a_library_is_found_by_its_crate_feature_and_name() {
        let t = strict(ALL).unwrap();
        assert_eq!(t.library_of("kompoz_media_engine").map(|l| l.name.as_str()), Some("media"));
        assert_eq!(t.library_of("kompoz-media-engine").map(|l| l.name.as_str()), Some("media"));
        assert_eq!(t.library_of("kompoz_media_engin"), None);
        assert_eq!(t.library_of("libc"), None);
        assert_eq!(t.by_feature("media").map(|l| l.crates.len()), Some(2));
        assert_eq!(t.by_feature("core"), None, "the core has no feature");
        assert_eq!(t.by_name("core").map(|l| l.feature.is_none()), Some(true));
        assert_eq!(Table::default().library_of("kompoz_ui"), None);
    }

    #[test]
    fn strict_wants_the_parsers_format_first() {
        // no `format` record: KompozR's own table says its format
        let e = strict("library core - kompoz_ui\n").unwrap_err();
        assert_eq!(
            e,
            "kompoz/libraries.txt:1: the table's first record is `format 1.1`, not: library core - kompoz_ui"
        );
        assert!(strict("# only a comment\n").unwrap_err().contains("no record"));
        // an older and a newer format, a newer major: the record's line
        let e = strict("# c\nformat 1.0\nlibrary core - kompoz_ui\n").unwrap_err();
        assert!(e.starts_with("kompoz/libraries.txt:2: ") && e.contains("older") && e.contains("`format 1.1`"), "{e}");
        let e = strict("format 1.2\n").unwrap_err();
        assert!(e.starts_with("kompoz/libraries.txt:1: ") && e.contains("newer"), "{e}");
        assert!(strict("format 2.0\n").unwrap_err().contains("newer"));
    }

    #[test]
    fn strict_refuses_an_unknown_kind_at_its_line() {
        let e = strict("format 1.1\n# c\nlibrary core - kompoz_ui\nfrobnicate Canvas\n").unwrap_err();
        assert!(e.starts_with("kompoz/libraries.txt:4: neither `library …`"), "{e}");
        assert!(e.ends_with(": frobnicate Canvas"), "{e}");
    }

    #[test]
    fn the_format_record_is_the_first_and_reads() {
        for mode in [Mode::Strict, Mode::Reader] {
            let e = Table::parse("format 1.1\nlibrary core - kompoz_ui\nformat 1.1\n", FILE, mode).unwrap_err();
            assert_eq!(e, "kompoz/libraries.txt:3: `format` is the table's first record");
            for bad in ["format\n", "format one\n", "format 1.1 extra\n", "format 1.\n"] {
                let e = Table::parse(bad, FILE, mode).unwrap_err();
                assert!(e.starts_with("kompoz/libraries.txt:1: not `format <major>.<minor>`"), "{e}");
            }
        }
    }

    #[test]
    fn a_reader_takes_a_table_without_its_format_as_0_4_0s() {
        // (KompozR 0.4.0's table: no `format` record, no `by-import`)
        let t = reader("library core - kompoz_ui\npick Canvas kompoz_ui draw::Canvas\nnone Item\n").unwrap();
        assert_eq!(t.format, UNVERSIONED);
        assert_eq!((t.libraries.len(), t.picks.len(), t.nones.len()), (1, 1, 1));
        // (a kind a later minor added is read where it is, said or not)
        assert_eq!(reader("library core - kompoz_ui\nby-import MediaInfo\n").unwrap().by_imports, ["MediaInfo"]);
        // an unknown kind there is a mistake: the table isn't newer than the reader
        let e = reader("library core - kompoz_ui\nfrobnicate Canvas\n").unwrap_err();
        assert!(e.starts_with("kompoz/libraries.txt:2: neither `library …`") && e.contains("(format 1.0)"), "{e}");
        assert!(reader("format 1.1\nfrobnicate Canvas\n").is_err());
        assert_eq!(reader("").unwrap(), Table { format: UNVERSIONED, ..Table::default() });
    }

    #[test]
    fn a_reader_leaves_out_a_newer_minors_unknown_kinds() {
        let newer = "format 1.4\nlibrary core - kompoz_ui\nalias Canvas Tuval\npick Canvas kompoz_ui draw::Canvas\n\
                     renamed-in 0.6 Canvas\n";
        let t = reader(newer).unwrap();
        assert_eq!(t.format, Format::new(1, 4));
        assert_eq!((t.libraries.len(), t.picks.len()), (1, 1), "the known records are read");
        assert_eq!(
            t.skipped,
            [Skipped { line: 3, kind: "alias".into() }, Skipped { line: 5, kind: "renamed-in".into() }]
        );
        // a known kind that doesn't read is an error still: its fields changing is a new major
        let e = reader("format 1.4\npick Canvas kompoz_ui\n").unwrap_err();
        assert_eq!(e, "kompoz/libraries.txt:2: a `pick` record doesn't read so: pick Canvas kompoz_ui");
        // strict never skips
        assert!(strict(newer).unwrap_err().contains("newer"));
    }

    #[test]
    fn a_reader_refuses_a_newer_major_saying_to_update() {
        let e = reader("# c\nformat 2.0\nlibrary core - kompoz_ui\n").unwrap_err();
        assert_eq!(
            e,
            "kompoz/libraries.txt:2: this KompozR's table of libraries (format 2.0) is newer than this kompoz tool \
             understands (format 1.1): update the tool"
        );
        assert!(reader("format 0.9\n").unwrap_err().contains("older than this kompoz tool reads"));
    }

    #[test]
    fn a_known_kind_that_doesnt_read_is_an_error_in_both_modes() {
        for bad in [
            "library core -",
            "library core",
            "pick Canvas kompoz_ui draw::Canvas extra",
            "none",
            "none A B",
            "only WindowSizeClass",
            "by-import",
            "by-import A B",
            "icon-theme Filled",
            "icon-theme Filled icons-filled extra",
        ] {
            for mode in [Mode::Strict, Mode::Reader] {
                let e = Table::parse(&format!("format 1.1\n{bad}\n"), FILE, mode).unwrap_err();
                assert!(e.starts_with("kompoz/libraries.txt:2: a `") && e.ends_with(bad), "{e}");
            }
        }
    }

    #[test]
    fn no_crate_is_in_two_libraries_and_no_name_decided_twice() {
        let e = strict("format 1.1\nlibrary a a kompoz_x\nlibrary b b kompoz_y kompoz_x\n").unwrap_err();
        assert_eq!(e, "kompoz/libraries.txt:3: the crate kompoz_x is in two libraries (line 2 too)");
        assert!(strict("format 1.1\nlibrary a a kompoz_x kompoz_x\n").unwrap_err().contains("two libraries"));
        for (first, second) in [
            ("pick Canvas kompoz_ui draw::Canvas", "pick Canvas kompoz_foundation Canvas"),
            ("pick Canvas kompoz_ui draw::Canvas", "none Canvas"),
            ("none Canvas", "only Canvas kompoz_ui"),
            ("only Canvas kompoz_ui", "by-import Canvas"),
            ("by-import Canvas", "by-import Canvas"),
        ] {
            let e = reader(&format!("{first}\n# c\n{second}\n")).unwrap_err();
            assert_eq!(e, "kompoz/libraries.txt:3: `Canvas` is picked twice (line 1 too)");
        }
    }

    #[test]
    fn a_file_is_read_with_its_path_in_the_errors() {
        let dir = std::env::temp_dir().join(format!("kompoz-libraries-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let missing = Table::of_umbrella(&dir, Mode::Reader).unwrap_err();
        assert!(missing.starts_with(&dir.join(super::FILE).display().to_string()), "{missing}");
        std::fs::write(dir.join(super::FILE), "format 1.1\nlibrary core - kompoz_ui\nnonsense\n").unwrap();
        let e = Table::of_umbrella(&dir, Mode::Reader).unwrap_err();
        assert!(e.starts_with(&format!("{}:3: ", dir.join(super::FILE).display())), "{e}");
        std::fs::write(dir.join(super::FILE), "format 1.1\nlibrary core - kompoz_ui\n").unwrap();
        assert!(Table::read(&dir.join(super::FILE), Mode::Strict).unwrap().by_name("core").is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
