//! (stage 20) A KompozR library added to an app: what is written in its `Cargo.toml`, and how — one rule for the
//! `kompoz` tool (`kompoz add media`) and the language server (the quick fix of "`VideoPlayerSurface` needs the
//! `media` library": *Add the `media` library*), so that an editor's click and the command write the same thing.
//!
//! - **What is added** ([`plan`]): for an app with the umbrella (`kompoz` among its dependencies), the library's
//!   feature in the `kompoz` dependency's `features`; for an app with KompozR's crates directly (or a library the
//!   umbrella has no feature for), the library's crates, each from where the app's other KompozR crates come
//!   ([`source`]): the same checkout's folder for a path, the same repository and revision for Git, and for a
//!   registry the version that goes with the app's core ([`Tested::version_for`]: the newest the compatibility
//!   matrix has tested with it — the choice the compatibility warnings' quick fix makes too).
//! - **How it is written** ([`enable`], [`depend`]): as edits of the manifest's text ([`Edit`]), which keep its
//!   comments, its layout and every other key — a string added to the features' list, a version alone made a table
//!   with its features, a line at the end of `[dependencies]`.
//! - **The words of the error** ([`needs`]) and their reading back ([`Needed::of`]): the Kotlin syntax's generator,
//!   the umbrella's feature markers and the language server say and read one text.

use crate::compat::Version;
use crate::compat::graph::{CORE_CRATE, Tested, UMBRELLA};
use crate::dependencies::{self, Entry, Table};
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

/// The code of the diagnostic that a name needs a library the app doesn't have ([`needs`]), where an editor shows
/// it (the language server's; rustc gives a `compile_error!` none).
pub const MISSING_LIBRARY: &str = "missing-library";

/// What is said of a name of a library the app doesn't have: "`VideoPlayerSurface` needs the `media` library
/// (feature `media` of `kompoz`)"; without the feature where the umbrella has none for it.
pub fn needs(name: &str, library: &str, feature: Option<&str>) -> String {
    match feature {
        Some(feature) => format!("`{name}` needs the `{library}` library (feature `{feature}` of `{UMBRELLA}`)"),
        None => format!("`{name}` needs the `{library}` library"),
    }
}

/// What a message made by [`needs`] says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Needed {
    pub name: String,
    pub library: String,
    /// The umbrella's feature that enables it, where the message names one.
    pub feature: Option<String>,
}

impl Needed {
    /// The need a message tells, wherever in it (rustc's and the generator's messages have words around it:
    /// "`import dev.kompozr.media.player.X`: `dev.kompozr.media.player` needs the `media` library (…)").
    pub fn of(message: &str) -> Option<Needed> {
        const NEEDS: &str = "` needs the `";
        let at = message.find(NEEDS)?;
        let name = &message[message[..at].rfind('`')? + 1..at];
        let rest = &message[at + NEEDS.len()..];
        let (library, rest) = rest.split_once("` library")?;
        let feature = rest
            .strip_prefix(" (feature `")
            .and_then(|r| r.split_once(&format!("` of `{UMBRELLA}`)")))
            .map(|(feature, _)| feature.to_string());
        let plain = |s: &str| !s.is_empty() && !s.contains(['`', '\n']);
        (plain(name) && plain(library) && feature.as_deref().is_none_or(plain)).then(|| Needed {
            name: name.to_string(),
            library: library.to_string(),
            feature,
        })
    }
}

/// A change of a manifest's text: `text` in the place of the bytes of `span` (an empty span: inserted there).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    pub span: Range<usize>,
    pub text: String,
}

/// `text` with `edits` made (they don't overlap).
pub fn apply(text: &str, edits: &[Edit]) -> String {
    let mut ordered: Vec<&Edit> = edits.iter().collect();
    ordered.sort_by_key(|e| std::cmp::Reverse(e.span.start));
    let mut out = text.to_string();
    for e in ordered {
        out.replace_range(e.span.clone(), &e.text);
    }
    out
}

/// A TOML basic string of `s`.
fn quoted(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// The line end the manifest is written with.
fn line_end(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// The end of the line `at` is in (before its line end): a new line goes after a statement's comment, not into it.
fn end_of_line(text: &str, at: usize) -> usize {
    let end = text[at..].find('\n').map_or(text.len(), |i| at + i);
    if text[at..end].ends_with('\r') { end - 1 } else { end }
}

/// The edits that turn `feature` on in the manifest's `kompoz` dependency (none where it is on already), however
/// the dependency is written:
///
/// ```toml
/// kompoz = "0.4"                                  # → kompoz = { version = "0.4", features = ["media"] }
/// kompoz = { version = "0.4" }                    # → kompoz = { version = "0.4", features = ["media"] }
/// kompoz = { version = "0.4", features = ["a"] }  # → … features = ["a", "media"] }   (a list over several lines too)
/// kompoz.version = "0.4"                          # + kompoz.features = ["media"]
/// [dependencies.kompoz]                           # + features = ["media"]
/// ```
pub fn enable(text: &str, feature: &str) -> Result<Vec<Edit>, String> {
    let all = dependencies::entries(text);
    let kompoz = all
        .iter()
        .find(|e| e.table == Table::Normal && e.key == UMBRELLA)
        .ok_or_else(|| format!("Cargo.toml: no `{UMBRELLA}` dependency"))?;
    let item = quoted(feature);
    let insert = |at: usize, text: String| Ok(vec![Edit { span: at..at, text }]);
    if let Some((items, list)) = &kompoz.features {
        if items.iter().any(|i| i.value == feature) {
            return Ok(Vec::new());
        }
        return match items.last() {
            Some(last) => insert(last.outer().end, format!(", {item}")),
            None => Ok(vec![Edit { span: list.start + 1..list.end - 1, text: item }]),
        };
    }
    let features = format!("features = [{item}]");
    match (&kompoz.value, &kompoz.keys) {
        // (a version alone becomes a table, to hold the features)
        (Some((span, false)), _) => {
            Ok(vec![Edit { span: span.clone(), text: format!("{{ version = {}, {features} }}", &text[span.clone()]) }])
        }
        (Some((span, true)), _) => {
            let inside = &text[span.start + 1..span.end - 1];
            match inside.trim().is_empty() {
                true => Ok(vec![Edit { span: span.start + 1..span.end - 1, text: format!(" {features} ") }]),
                false => insert(span.start + 1 + inside.trim_end().len(), format!(", {features}")),
            }
        }
        (None, Some(prefix)) => insert(end_of_line(text, kompoz.end), format!("{}{prefix}{features}", line_end(text))),
        (None, None) => Err(format!("Cargo.toml: `{UMBRELLA}` isn't written as a dependency")),
    }
}

/// The edits that add `crates` (each with the keys of its source: [`source`]) to the manifest's `[dependencies]`,
/// one line each at the table's end (`kompoz-media = { version = "0.4.0" }`); none for a crate that is a
/// dependency already; the table itself where the manifest has none.
pub fn depend(text: &str, crates: &[(String, Vec<(String, String)>)]) -> Vec<Edit> {
    let all = dependencies::entries(text);
    let has = |name: &str| all.iter().any(|e| e.table == Table::Normal && (e.key == name || e.package == name));
    let nl = line_end(text);
    let lines: Vec<String> = crates
        .iter()
        .filter(|(name, _)| !has(name))
        .map(|(name, keys)| {
            let keys: Vec<String> = keys.iter().map(|(k, v)| format!("{k} = {}", quoted(v))).collect();
            format!("{name} = {{ {} }}", keys.join(", "))
        })
        .collect();
    if lines.is_empty() {
        return Vec::new();
    }
    match dependencies::dependencies_end(text) {
        Some(at) => {
            let at = end_of_line(text, at);
            vec![Edit { span: at..at, text: lines.iter().map(|l| format!("{nl}{l}")).collect() }]
        }
        None => {
            let gap = if text.is_empty() || text.ends_with(&format!("{nl}{nl}")) {
                ""
            } else if text.ends_with('\n') {
                nl
            } else {
                "\n\n"
            };
            let table: String = lines.iter().map(|l| format!("{l}{nl}")).collect();
            vec![Edit { span: text.len()..text.len(), text: format!("{gap}[dependencies]{nl}{table}") }]
        }
    }
}

/// The dependency the app's KompozR is written as, whose source a library's crates take: the umbrella's, else the
/// platform's or the core crate's.
pub fn base(entries: &[Entry]) -> Option<&Entry> {
    [UMBRELLA, "kompoz-platform", CORE_CRATE]
        .iter()
        .find_map(|name| entries.iter().find(|e| e.table == Table::Normal && e.key == *name))
}

/// `path` from `base`, by their components (`/a/KompozR/crates/libs/x` from `/a/app` → `../KompozR/crates/libs/x`).
fn relative(path: &Path, base: &Path) -> PathBuf {
    let (p, b): (Vec<Component>, Vec<Component>) = (path.components().collect(), base.components().collect());
    let common = p.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut out = PathBuf::new();
    for _ in common..b.len() {
        out.push("..");
    }
    for c in &p[common..] {
        out.push(c);
    }
    out
}

/// The keys a library's crate `krate` is written with in the app in `app_dir`, from those of the app's KompozR
/// (`base`: [`base`]): a path is the same checkout's crate folder (`../KompozR/crates/core/kompoz` →
/// `../KompozR/crates/libs/kompoz-media`), a Git source the same repository and revision, a version the one that
/// goes with the app's core `core` ([`Tested::version_for`]), else the requirement the app's KompozR is written
/// with where that is a crate of the core's (the umbrella's is a set's number, no library's), else the core's minor.
pub fn source(
    base: &Entry,
    krate: &str,
    app_dir: &Path,
    tested: &Tested,
    core: Option<&Version>,
) -> Result<Vec<(String, String)>, String> {
    let key = |name: &str| base.source.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str());
    if let Some(path) = key("path") {
        let dir = app_dir.join(path);
        let checkout = dir
            .ancestors()
            .skip(1)
            .find(|d| d.join("crates/core/kompoz/Cargo.toml").is_file())
            .ok_or_else(|| format!("{path}: not in a KompozR checkout"))?;
        let target = ["crates/core", "crates/libs"]
            .iter()
            .map(|group| checkout.join(group).join(krate))
            .find(|d| d.join("Cargo.toml").is_file())
            .ok_or_else(|| format!("{krate}: not in {}", checkout.display()))?;
        let written = if Path::new(path).is_absolute() { target } else { relative(&target, app_dir) };
        Ok(vec![("path".to_string(), written.to_string_lossy().replace('\\', "/"))])
    } else if base.git {
        let keys = ["git", "tag", "branch", "rev"];
        Ok(keys.iter().filter_map(|k| Some((k.to_string(), key(k)?.to_string()))).collect())
    } else if base.workspace {
        Err(format!(
            "the app takes KompozR from its workspace's dependencies: add {krate} to [workspace.dependencies] too"
        ))
    } else {
        let version = core
            .and_then(|core| tested.version_for(krate, core))
            .map(|v| v.to_string())
            .or_else(|| base.version.as_ref().filter(|_| base.package != UMBRELLA).map(|v| v.value.clone()))
            .or_else(|| core.map(|c| format!("{}.{}", c.major, c.minor)))
            .ok_or("no version of KompozR's to give the library")?;
        Ok(vec![("version".to_string(), version)])
    }
}

/// A library's crates by their packages' names (`kompoz-media-engine`), from the umbrella's table.
pub fn crates_of(table: &crate::libraries::Table, library: &str) -> Option<Vec<String>> {
    Some(table.by_name(library)?.crates.iter().map(|c| c.replace('_', "-")).collect())
}

/// What adding a library to an app writes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plan {
    /// A feature of the umbrella, in the `kompoz` dependency's `features`.
    Feature(String),
    /// Crates, each with the keys of its source.
    Crates(Vec<(String, Vec<(String, String)>)>),
}

/// What gives the app whose manifest's text is `text` (in `app_dir`) what `needed` needs: the feature it names
/// where the app has the umbrella (the library's, by `table`, where it names none), else the library's crates
/// (`table`: the umbrella's table of the app's KompozR) from where the app's KompozR comes.
pub fn plan(
    text: &str,
    needed: &Needed,
    table: Option<&crate::libraries::Table>,
    app_dir: &Path,
    tested: &Tested,
    core: Option<&Version>,
) -> Result<Plan, String> {
    let all = dependencies::entries(text);
    let umbrella = all.iter().any(|e| e.table == Table::Normal && e.key == UMBRELLA);
    let library = table.and_then(|t| t.by_name(&needed.library));
    let feature = needed.feature.clone().or_else(|| library.and_then(|l| l.feature.clone()));
    if let Some(feature) = feature.filter(|_| umbrella) {
        return Ok(Plan::Feature(feature));
    }
    let table = table.ok_or("the app's KompozR isn't on this machine yet: build the app once")?;
    let crates = crates_of(table, &needed.library)
        .ok_or_else(|| format!("`{}` is no library of the app's KompozR", needed.library))?;
    let base = base(&all).ok_or("the app has no KompozR dependency to take the library's source from")?;
    let crates: Result<Vec<_>, String> =
        crates.into_iter().map(|c| Ok((c.clone(), source(base, &c, app_dir, tested, core)?))).collect();
    Ok(Plan::Crates(crates?))
}

/// The edits of the manifest's text that make `plan` ([`enable`], [`depend`]); none where it is there already.
pub fn edits(text: &str, plan: &Plan) -> Result<Vec<Edit>, String> {
    match plan {
        Plan::Feature(feature) => enable(text, feature),
        Plan::Crates(crates) => Ok(depend(text, crates)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_are_read_back() {
        let said = needs("Icons.Filled.Add", "icons", Some("icons"));
        assert_eq!(said, "`Icons.Filled.Add` needs the `icons` library (feature `icons` of `kompoz`)");
        let needed = Needed::of(&said).unwrap();
        assert_eq!(
            (needed.name.as_str(), needed.library.as_str(), needed.feature.as_deref()),
            ("Icons.Filled.Add", "icons", Some("icons"))
        );
        // (rustc's and the generator's words around it; a library the umbrella has no feature for)
        let rustc =
            format!("use of deprecated unit struct `kompoz::prelude::X`: {}", needs("X", "media", Some("media-hls")));
        assert_eq!(Needed::of(&rustc).unwrap().feature.as_deref(), Some("media-hls"));
        let import = format!("`import dev.kompozr.maps.Map`: {}", needs("dev.kompozr.maps", "maps", None));
        let needed = Needed::of(&import).unwrap();
        assert_eq!((needed.name.as_str(), needed.library.as_str(), needed.feature), ("dev.kompozr.maps", "maps", None));
        for other in ["`x` is more than one item's name", "needs the `media` library", "`a` needs the `` library", ""] {
            assert_eq!(Needed::of(other), None, "{other}");
        }
    }

    fn enabled(text: &str, feature: &str) -> String {
        apply(text, &enable(text, feature).unwrap())
    }

    #[test]
    fn a_feature_is_turned_on_however_the_dependency_is_written() {
        let d = "[dependencies]\n";
        let one = |line: &str| format!("{d}# KompozR\n{line}   # the umbrella\nserde = \"1\"\n");
        assert_eq!(
            enabled(&one("kompoz = \"0.4\""), "icons"),
            one("kompoz = { version = \"0.4\", features = [\"icons\"] }")
        );
        assert_eq!(
            enabled(&one("kompoz = { version = \"0.4\" }"), "icons"),
            one("kompoz = { version = \"0.4\", features = [\"icons\"] }")
        );
        assert_eq!(enabled(&one("kompoz = {}"), "icons"), one("kompoz = { features = [\"icons\"] }"));
        assert_eq!(
            enabled(&one("kompoz = { path = \"../k\", features = [\"material3\"] }"), "icons"),
            one("kompoz = { path = \"../k\", features = [\"material3\", \"icons\"] }")
        );
        assert_eq!(
            enabled(&one("kompoz = { version = \"0.4\", features = [] }"), "icons"),
            one("kompoz = { version = \"0.4\", features = [\"icons\"] }")
        );
        let lines = "[dependencies]\nkompoz = { version = \"0.4\", features = [\n    \"material3\",  # Material 3\n    \"media\",\n] }\n";
        assert_eq!(enabled(lines, "icons"), lines.replace("\"media\",", "\"media\", \"icons\","));
        assert_eq!(
            enabled("[dependencies]\nkompoz.version = \"0.4\"  # dotted\nserde = \"1\"\n", "icons"),
            "[dependencies]\nkompoz.version = \"0.4\"  # dotted\nkompoz.features = [\"icons\"]\nserde = \"1\"\n"
        );
        assert_eq!(
            enabled("[dependencies.kompoz]\nversion = \"0.4\"\r\n\r\n[features]\r\n", "icons"),
            "[dependencies.kompoz]\nversion = \"0.4\"\r\nfeatures = [\"icons\"]\r\n\r\n[features]\r\n"
        );
        assert_eq!(
            enabled("[dependencies.kompoz]\n[features]\n", "icons"),
            "[dependencies.kompoz]\nfeatures = [\"icons\"]\n[features]\n"
        );
        // (on already: nothing; no umbrella: an error; a dev-dependency isn't the app's)
        let on = one("kompoz = { version = \"0.4\", features = [\"icons\"] }");
        assert_eq!(enable(&on, "icons"), Ok(Vec::new()));
        assert!(enable("[dependencies]\nserde = \"1\"\n", "icons").is_err());
        assert!(enable("[dev-dependencies]\nkompoz = \"0.4\"\n", "icons").is_err());
    }

    #[test]
    fn crates_are_added_at_the_tables_end() {
        let keys = |k: &str, v: &str| vec![(k.to_string(), v.to_string())];
        let crates = [
            ("kompoz-media".to_string(), keys("version", "0.4.1")),
            ("kompoz-runtime".to_string(), keys("version", "0.4.0")),
            (
                "kompoz-media-engine".to_string(),
                vec![("git".to_string(), "https://example.org/k".to_string()), ("rev".to_string(), "abc".to_string())],
            ),
        ];
        let text =
            "[package]\nname = \"app\"\n\n[dependencies]\nkompoz-runtime = \"0.4\"  # the core\n\n[features]\nx = []\n";
        assert_eq!(
            apply(text, &depend(text, &crates)),
            "[package]\nname = \"app\"\n\n[dependencies]\nkompoz-runtime = \"0.4\"  # the core\n\
             kompoz-media = { version = \"0.4.1\" }\n\
             kompoz-media-engine = { git = \"https://example.org/k\", rev = \"abc\" }\n\n[features]\nx = []\n"
        );
        assert_eq!(
            apply("[package]\nname = \"app\"\n", &depend("[package]\nname = \"app\"\n", &crates[..1])),
            "[package]\nname = \"app\"\n\n[dependencies]\nkompoz-media = { version = \"0.4.1\" }\n"
        );
        assert_eq!(depend(text, &crates[1..2]), []);
    }

    #[test]
    fn a_librarys_source_is_the_apps_kompozrs() {
        let tested = Tested {
            set: None,
            matrix: Some(
                crate::compat::Matrix::parse(
                    "kompoz-compat-matrix 1\ntested\tkompoz-media\t0.3.2\t0.3.0\ntested\tkompoz-media\t0.4.0\t0.4.0\n",
                )
                .unwrap(),
            ),
        };
        let core = Version::new(0, 3, 0);
        let of = |line: &str, krate: &str| {
            let text = format!("[dependencies]\n{line}\n");
            let all = dependencies::entries(&text);
            source(base(&all).unwrap(), krate, Path::new("/a/app"), &tested, Some(&core))
        };
        let keys = |k: &str, v: &str| Ok(vec![(k.to_string(), v.to_string())]);
        // (a registry's: the version tested with the app's core; else as the app's KompozR is written)
        assert_eq!(of("kompoz = \"0.3\"", "kompoz-media"), keys("version", "0.3.2"));
        assert_eq!(of("kompoz-runtime = { version = \"0.3\" }", "kompoz-camera"), keys("version", "0.3"));
        // (the umbrella's requirement is a set's number, no library's: the core's minor then)
        assert_eq!(of("kompoz = \"0.9\"", "kompoz-camera"), keys("version", "0.3"));
        assert_eq!(
            of("kompoz-platform = { git = \"https://example.org/k\", tag = \"v1\" }", "kompoz-media"),
            Ok(vec![("git".to_string(), "https://example.org/k".to_string()), ("tag".to_string(), "v1".to_string())])
        );
        assert!(of("kompoz = { workspace = true }", "kompoz-media").unwrap_err().contains("[workspace.dependencies]"));
        assert!(of("kompoz = { path = \"../nowhere/crates/core/kompoz\" }", "kompoz-media").is_err());
        // (a path: the same checkout's folder of the crate — this one's)
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        let app = here.parent().unwrap().join("kompoz");
        let text = "[dependencies]\nkompoz-runtime = { path = \"../kompoz-runtime\" }\n";
        let all = dependencies::entries(text);
        assert_eq!(
            source(base(&all).unwrap(), "kompoz-media", &app, &tested, Some(&core)),
            keys("path", "../../libs/kompoz-media")
        );
    }

    #[test]
    fn what_is_added_is_the_feature_or_the_crates() {
        let table = crate::libraries::Table::parse(
            "library core - kompoz_runtime\nlibrary media media kompoz_media kompoz_media_engine\n",
            "t",
            crate::format::Mode::Reader,
        )
        .unwrap();
        let tested = Tested::default();
        let core = Version::new(0, 4, 0);
        let needed = Needed::of(&needs("VideoPlayerSurface", "media", Some("media"))).unwrap();
        let of = |text: &str, needed: &Needed, table: Option<&crate::libraries::Table>| {
            plan(text, needed, table, Path::new("/a/app"), &tested, Some(&core))
        };
        let umbrella = "[dependencies]\nkompoz = \"0.4\"\n";
        assert_eq!(of(umbrella, &needed, None), Ok(Plan::Feature("media".into())));
        let unnamed = Needed { feature: None, ..needed.clone() };
        assert_eq!(of(umbrella, &unnamed, Some(&table)), Ok(Plan::Feature("media".into())));
        let direct = "[dependencies]\nkompoz-runtime = \"0.4\"\n";
        let version = |k: &str| (k.to_string(), vec![("version".to_string(), "0.4".to_string())]);
        assert_eq!(
            of(direct, &needed, Some(&table)),
            Ok(Plan::Crates(vec![version("kompoz-media"), version("kompoz-media-engine")]))
        );
        assert!(of(direct, &needed, None).is_err());
        let made = edits(direct, &of(direct, &needed, Some(&table)).unwrap()).unwrap();
        assert_eq!(
            apply(direct, &made),
            "[dependencies]\nkompoz-runtime = \"0.4\"\nkompoz-media = { version = \"0.4\" }\n\
             kompoz-media-engine = { version = \"0.4\" }\n"
        );
    }
}
