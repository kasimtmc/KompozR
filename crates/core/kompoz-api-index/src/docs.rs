//! (stage 20) A library's documentation for the editors, `kompoz-index/docs.txt` ([`crate::DOCS`]): its one model
//! and parser. What a Kotlin user reads of the library's items in a hover, a completion's documentation and signature
//! help — each item's description, its parameters', and the defaults Kotlin shows — as Markdown for a Kotlin reader
//! (Kotlin's names, Rust's examples left out: [`crate::kotlin_text`]'s rules).
//!
//! Tools read it (kompoz-lsp, of the crate of an item it shows, when it first shows one); a build never does: the
//! Kotlin front end reads `kotlin.txt` only, and nobody's build reads or waits for the documentation of a library
//! (the file is in the package, as the fragment is). `cargo xtask kotlin-index` writes KompozR's own from the
//! sources' doc comments; a third party writes it by hand, or not at all (its items are then shown without text, and
//! with the defaults `kotlin.txt` has).
//!
//! # The format
//!
//! As `kotlin.txt`'s ([`crate`]'s "The text format"): UTF-8, a record per line, tab-separated fields escaped by
//! [`crate::escape`], blank lines and `#` comments ignored. The first line `kompoz-docs-index <major>.<minor>`
//! ([`header`]), then `crate <name>`, then:
//!
//! ```text
//! doc <module> <owner> <rust> <text>
//! param <kotlin> <text>
//! default <kotlin> <expression>
//! sample <name> <code>
//! type <module> <rust> <text>
//! ```
//!
//! - `doc`: the description of the item `rust` of the type `owner` (empty: a free item) in `module` of the crate (an
//!   `item` record's fields of `kotlin.txt`), Markdown (line feeds escaped `\n`); empty where it only has the
//!   records after it.
//! - `param`: the description of a parameter of the `doc` before it, by its Kotlin name.
//! - `default`: the default Kotlin shows for a parameter of the `doc` before it (`rememberLazyListState()`), where it
//!   isn't the one `kotlin.txt` has written as Kotlin (a Rust `Option`'s `None` that stands for a value the function
//!   makes: hover, completion and signature help show this; a call still gets the function's own default).
//! - `sample`: (1.1) a sample of the `doc` before it, as Compose's KDoc `@sample` shows one: the function `name`
//!   of the library's `samples/*.kr` ([`crate::samples`]) whose `@Sample(…)` names the item, and its body, Kotlin
//!   (line feeds escaped `\n`), shown after the description and the parameters. An item may have several, in order.
//! - `type`: the description of the type `rust` of `module` (a struct, an enum, a trait, an alias).
//!
//! The format's versions follow [`crate::format`]'s rule: **1.0** has `doc`, `param`, `default` and `type`; **1.1**
//! adds `sample`. A parser in [`Mode::Reader`] leaves out the kinds of record a newer minor added (a 1.0 reader, a
//! 1.1 file's samples), and reads an older minor's file (a 1.0 file has no samples).

pub use crate::format::{Format, Mode, Skipped};
use crate::unescape;
use std::collections::HashMap;

/// The format this parser is of.
pub const FORMAT: Format = Format::new(1, 1);
/// The first word of the file's first line; the format's version follows it.
pub const HEADER: &str = "kompoz-docs-index";
/// The kinds of record of [`FORMAT`].
pub const KINDS: &[&str] = &["doc", "param", "default", "sample", "type"];

/// The file's first line in `format`: `kompoz-docs-index 1.1`.
pub fn header(format: Format) -> String {
    format!("{HEADER} {format}")
}

/// An item's documentation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ItemDoc {
    /// Its description, Markdown (may be empty).
    pub text: String,
    /// Its parameters' descriptions: (Kotlin name, Markdown), in order.
    pub params: Vec<(String, String)>,
    /// The defaults Kotlin shows: (Kotlin name, Kotlin expression).
    pub defaults: Vec<(String, String)>,
    /// (1.1) Its samples: (the sample function's name, its body's Kotlin), in order.
    pub samples: Vec<(String, String)>,
}

impl ItemDoc {
    /// The default Kotlin shows for the parameter `kotlin`, where the file says one.
    pub fn default_of(&self, kotlin: &str) -> Option<&str> {
        self.defaults.iter().find(|(k, _)| k == kotlin).map(|(_, d)| d.as_str())
    }

    /// The description of the parameter `kotlin`.
    pub fn param(&self, kotlin: &str) -> Option<&str> {
        self.params.iter().find(|(k, _)| k == kotlin).map(|(_, d)| d.as_str())
    }
}

/// A crate's documentation read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Docs {
    pub format: Option<Format>,
    /// The crate, as Rust names it.
    pub krate: String,
    /// Its items' by (module, owner, Rust name).
    pub items: HashMap<(String, String, String), ItemDoc>,
    /// Its types' by (module, Rust name).
    pub types: HashMap<(String, String), String>,
    /// The records left out ([`Mode::Reader`]: of kinds a newer minor added).
    pub skipped: Vec<Skipped>,
}

impl Docs {
    /// The documentation of the item `rust` of `owner` in `module`.
    pub fn item(&self, module: &str, owner: &str, rust: &str) -> Option<&ItemDoc> {
        self.items.get(&(module.to_string(), owner.to_string(), rust.to_string()))
    }

    /// The description of the type `rust` of `module`.
    pub fn ty(&self, module: &str, rust: &str) -> Option<&str> {
        self.types.get(&(module.to_string(), rust.to_string())).map(String::as_str)
    }
}

/// The file of `text` read (`mode`: [`crate::format`]'s): every record, or the first error, `line 12: …`.
pub fn read(text: &str, mode: Mode) -> Result<Docs, String> {
    let mut lines = text.lines().enumerate().filter(|(_, l)| crate::is_record(l));
    let Some((n, first)) = lines.next() else { return Err("an empty documentation file".to_string()) };
    let format = first
        .strip_prefix(HEADER)
        .and_then(|rest| rest.strip_prefix(' '))
        .and_then(Format::parse)
        .ok_or_else(|| format!("line {}: `{first}` isn't `{}`: the file's first line", n + 1, header(FORMAT)))?;
    let skip_unknown = FORMAT
        .admits_for(format, mode, "this documentation file", crate::format::Reader::KOMPOZR)
        .map_err(|e| format!("line {}: {e}", n + 1))?;
    let krate = match lines.next() {
        Some((_, l)) if l.starts_with("crate\t") && !l["crate\t".len()..].contains('\t') => {
            unescape(&l["crate\t".len()..]).into_owned()
        }
        Some((n, l)) => return Err(format!("line {}: `{l}` isn't `crate <name>`: the record after the header", n + 1)),
        None => return Err("no `crate <name>` record after the header".to_string()),
    };
    let mut docs = Docs { format: Some(format), krate, ..Docs::default() };
    let mut current: Option<(String, String, String)> = None;
    for (n, line) in lines {
        let fields: Vec<String> = line.split('\t').map(|f| unescape(f).into_owned()).collect();
        let kind = fields[0].as_str();
        if !KINDS.contains(&kind) {
            if skip_unknown {
                docs.skipped.push(Skipped { line: n + 1, kind: kind.to_string() });
                continue;
            }
            return Err(format!(
                "line {}: an unknown kind of record `{kind}` (format {format}; the kinds: {})",
                n + 1,
                KINDS.join(", ")
            ));
        }
        let wanted = match kind {
            "doc" => 5,
            "type" => 4,
            _ => 3,
        };
        if fields.len() != wanted {
            return Err(format!(
                "line {}: a `{kind}` record has {} fields, not {} (a tab in a field is written `\\t`)",
                n + 1,
                fields.len() - 1,
                wanted - 1
            ));
        }
        match kind {
            "doc" => {
                let key = (fields[1].clone(), fields[2].clone(), fields[3].clone());
                if docs.items.contains_key(&key) {
                    return Err(format!("line {}: a second `doc` of `{}`", n + 1, path(&key)));
                }
                docs.items.insert(key.clone(), ItemDoc { text: fields[4].clone(), ..ItemDoc::default() });
                current = Some(key);
            }
            "type" => {
                let key = (fields[1].clone(), fields[2].clone());
                if docs.types.insert(key, fields[3].clone()).is_some() {
                    return Err(format!("line {}: a second `type` of `{}`", n + 1, fields[2]));
                }
                current = None;
            }
            _ => {
                let Some(key) = &current else {
                    return Err(format!("line {}: a `{kind}` record not after a `doc`", n + 1));
                };
                let item = docs.items.get_mut(key).expect("the current item's");
                let list = match kind {
                    "param" => &mut item.params,
                    "default" => &mut item.defaults,
                    _ => &mut item.samples,
                };
                if list.iter().any(|(k, _)| *k == fields[1]) {
                    return Err(format!("line {}: a second `{kind}` of `{}` of `{}`", n + 1, fields[1], path(key)));
                }
                list.push((fields[1].clone(), fields[2].clone()));
            }
        }
    }
    Ok(docs)
}

fn path((module, owner, rust): &(String, String, String)) -> String {
    [module.as_str(), owner.as_str(), rust.as_str()]
        .iter()
        .filter(|s| !s.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join("::")
}

/// A library's documentation file checked, as its author's tools check it (`cargo xtask kotlin-index` on KompozR's
/// test library; the `kompoz` tool's `index check` doesn't call it yet): it reads ([`read`], in `mode`), and, given the library's fragment (`kotlin.txt`'s text, where it reads),
/// it is of the fragment's crate, each `doc` an item the fragment has and each `param` and `default` a parameter of
/// it. The errors are each `<file>[:<line>]: …`.
pub fn check(text: &str, file: &str, mode: Mode, fragment: Option<&str>) -> Result<Docs, Vec<String>> {
    let said = |e: &str| match e.strip_prefix("line ").and_then(|rest| rest.split_once(": ")) {
        Some((line, rest)) if line.bytes().all(|b| b.is_ascii_digit()) => format!("{file}:{line}: {rest}"),
        _ => format!("{file}: {e}"),
    };
    let docs = read(text, mode).map_err(|e| vec![said(&e)])?;
    let Some(reader) = fragment.and_then(|f| crate::fragment::Reader::open(f, Mode::Reader).ok()) else {
        return Ok(docs);
    };
    if reader.krate != docs.krate {
        return Err(vec![format!(
            "{file}: the documentation of the crate `{}`, its fragment's is `{}`",
            docs.krate, reader.krate
        )]);
    }
    // (the fragment's items, each with its parameters' Kotlin names)
    let mut items: HashMap<(String, String, String), Vec<String>> = HashMap::new();
    let mut last: Option<(String, String, String)> = None;
    for record in reader.flatten() {
        match record.1 {
            crate::fragment::Record::Item { rust, module, owner, .. } => {
                let key = (module.to_string(), owner.to_string(), rust.to_string());
                items.entry(key.clone()).or_default();
                last = Some(key);
            }
            crate::fragment::Record::Param { kotlin, .. } => {
                if let Some(key) = &last {
                    items.entry(key.clone()).or_default().push(kotlin.to_string());
                }
            }
            _ => last = None,
        }
    }
    let mut errors = Vec::new();
    let mut keys: Vec<_> = docs.items.iter().collect();
    keys.sort_by(|a, b| a.0.cmp(b.0));
    for (key, doc) in keys {
        let Some(params) = items.get(key) else {
            errors.push(format!("{file}: `doc` of `{}`, an item its fragment hasn't", path(key)));
            continue;
        };
        for (name, what) in
            doc.params.iter().map(|p| (&p.0, "param")).chain(doc.defaults.iter().map(|d| (&d.0, "default")))
        {
            if !params.contains(name) {
                errors.push(format!("{file}: `{what}` `{name}` of `{}`, a parameter it hasn't", path(key)));
            }
        }
    }
    if errors.is_empty() { Ok(docs) } else { Err(errors) }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "kompoz-docs-index 1.1\n# a comment\ncrate\texample_charts\n\
        doc\tchart\t\tLineChart\tA line chart.\\nIts `points` joined.\n\
        param\tpoints\tthe values, in order\n\
        default\tstate\trememberChartState()\n\
        sample\tLineChartSample\tLineChart(listOf(1f, 2f))\n\
        type\tchart\tChartState\tWhere a chart is scrolled.\n";

    #[test]
    fn a_file_is_read() {
        let d = read(FILE, Mode::Strict).unwrap();
        assert_eq!(d.krate, "example_charts");
        let item = d.item("chart", "", "LineChart").unwrap();
        assert_eq!(item.text, "A line chart.\nIts `points` joined.");
        assert_eq!(item.param("points"), Some("the values, in order"));
        assert_eq!(item.default_of("state"), Some("rememberChartState()"));
        assert_eq!(d.ty("chart", "ChartState"), Some("Where a chart is scrolled."));
        assert_eq!(item.samples, [("LineChartSample".to_string(), "LineChart(listOf(1f, 2f))".to_string())]);
        assert_eq!(header(FORMAT), "kompoz-docs-index 1.1");
    }

    #[test]
    fn mistakes_are_told_by_line() {
        let bad = |text: &str| read(text, Mode::Strict).unwrap_err();
        assert!(bad("").contains("empty"));
        assert!(bad("kompoz-docs 1\n").contains("first line"));
        assert!(bad("kompoz-docs-index 1.1\ncrate\tx\nparam\ta\tb\n").contains("line 3: a `param` record not after"));
        assert!(bad("kompoz-docs-index 1.1\ncrate\tx\ndoc\tm\t\tf\n").contains("has 3 fields, not 4"));
        assert!(bad("kompoz-docs-index 1.1\ncrate\tx\nnote\ta\n").contains("unknown kind of record `note`"));
        assert!(
            bad("kompoz-docs-index 1.1\ncrate\tx\ndoc\tm\t\tf\ta\ndoc\tm\t\tf\tb\n")
                .contains("a second `doc` of `m::f`")
        );
        assert!(bad("kompoz-docs-index 1.2\ncrate\tx\n").contains("newer than its parser's"));
        let e = check("kompoz-docs-index 1.1\ncrate\tx\nparam\ta\tb\n", "docs.txt", Mode::Strict, None).unwrap_err();
        assert_eq!(e, ["docs.txt:3: a `param` record not after a `doc`"]);
        let fragment = |krate: &str| {
            format!(
                "kompoz-kotlin-index 1.1\ncrate\t{krate}\nitem\tLineChart\tLineChart\tFunction\tchart\t\t\tNone\t()\t\n\
                 param\tpoints\tpoints\tVec<f32>\tnone\t\t0\n"
            )
        };
        let e = check(FILE, "docs.txt", Mode::Strict, Some(&fragment("other"))).unwrap_err();
        assert!(e[0].contains("its fragment's is `other`"), "{e:?}");
        // (what the fragment hasn't: an item, a parameter)
        let e = check(FILE, "docs.txt", Mode::Strict, Some(&fragment("example_charts"))).unwrap_err();
        assert_eq!(e, ["docs.txt: `default` `state` of `chart::LineChart`, a parameter it hasn't"]);
        let more = format!("{FILE}doc\tchart\t\tPieChart\tA pie.\n");
        let e = check(&more, "docs.txt", Mode::Strict, Some(&fragment("example_charts"))).unwrap_err();
        assert!(e.contains(&"docs.txt: `doc` of `chart::PieChart`, an item its fragment hasn't".to_string()), "{e:?}");
    }

    #[test]
    fn a_reader_leaves_out_a_newer_minors_records() {
        let d = read("kompoz-docs-index 1.4\ncrate\tx\nnote\ta\tb\ndoc\tm\t\tf\tText\n", Mode::Reader).unwrap();
        assert_eq!(d.skipped, [Skipped { line: 3, kind: "note".to_string() }]);
        assert_eq!(d.item("m", "", "f").map(|i| i.text.as_str()), Some("Text"));
        assert!(read("kompoz-docs-index 2.0\ncrate\tx\n", Mode::Reader).unwrap_err().contains("update KompozR"));
        // (a 1.0 file, before samples: read, without them; strictly, it is older than the parser's)
        let old = "kompoz-docs-index 1.0\ncrate\tx\ndoc\tm\t\tf\tText\n";
        assert_eq!(read(old, Mode::Reader).unwrap().item("m", "", "f").map(|i| i.samples.len()), Some(0));
        assert!(read(old, Mode::Strict).unwrap_err().contains("older"));
    }
}
