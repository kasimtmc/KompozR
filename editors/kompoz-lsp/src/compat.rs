//! (stage 20) A `Cargo.toml`'s compatibility warnings: on the dependency line of a KompozR library that doesn't go
//! with the app's core (or of the dependency that brings one, or a sibling library in two versions), what
//! `kompoz doctor` says of it, in its words, and the quick fixes that do what it says in one step — the version
//! `kompoz add` would choose set, or the core changed to one the library takes, with the other libraries that change
//! affects named and moved with it.
//!
//! The rule isn't here: it is KompozR's own, [`kompoz_api_index::compat::graph`], the one the `kompoz` tool reports
//! with. This maps its problems to a manifest's lines ([`crate::manifest`]) and its suggestions to edits.
//!
//! # Where the facts come from
//!
//! [`graph::load`], offline and without writing anything: the app's resolved graph as its `Cargo.lock` has it
//! (`cargo metadata --locked --offline`), with the tested set and the compatibility matrix the app's own `kompoz`
//! ships. A line the graph was resolved with gets the graph's problems. A line written since (the text in the
//! editor asks another version than the lock file has), and every line where cargo can't resolve the graph at all,
//! is checked as written, against the core and the matrix ([`graph::declared`]). Before the app's first build —
//! no lock file, nothing downloaded — nothing is known and nothing is said.
//!
//! # What is never said
//!
//! Versions aren't what chooses a path's or a Git repository's package: such a line gets only what the resolved
//! graph has against it (a library whose manifest declares another core is refused by the build wherever it comes
//! from), never a guess from the matrix, and no version is offered for it. A `workspace = true` line is marked where
//! it is, and says where its version is (`[workspace.dependencies]` of the workspace's root, which the quick fix
//! edits).

use crate::json::Json;
use crate::manifest::{self, Entry, Table, Text};
use crate::text::Lines;
use kompoz_api_index::compat::graph::{self, App, Kind, Problem};
use kompoz_api_index::compat::{Finding, Version, VersionReq};
use std::ops::Range;
use std::path::{Path, PathBuf};

/// The diagnostics' source.
pub const SOURCE: &str = "kompoz";

/// A diagnostic's code: a library that works with other cores than the app's (an error: the build refuses it).
pub const OTHER_CORE: &str = "other-core";
/// Two or more cores in one app (an error: cargo refuses to resolve them).
pub const TWO_CORES: &str = "two-cores";
/// A sibling library in two or more versions (a warning).
pub const TWO_VERSIONS: &str = "two-versions";
/// A library declared compatible with the app's core, never built with it (information).
pub const UNTESTED: &str = "untested";

/// LSP's severities.
pub const ERROR: u8 = 1;
pub const WARNING: u8 = 2;
pub const INFORMATION: u8 = 3;

/// A change of a manifest's text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Edit {
    /// The workspace's root manifest (`[workspace.dependencies]`); none: the document itself.
    pub root: bool,
    pub span: Range<usize>,
    pub text: String,
}

/// A quick fix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fix {
    pub title: String,
    /// The one `kompoz add` would choose.
    pub preferred: bool,
    pub edits: Vec<Edit>,
}

/// A diagnostic of a manifest's dependency, with its quick fixes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Where, in the document: the version's string where the dependency has one there, else the dependency.
    pub span: Range<usize>,
    pub severity: u8,
    pub code: &'static str,
    pub message: String,
    /// Where the dependency's version is, in the workspace's root manifest (a `workspace = true` line).
    pub related: Option<Range<usize>>,
    pub fixes: Vec<Fix>,
}

/// The workspace's root manifest a member's `workspace = true` lines take their versions from: the nearest
/// `Cargo.toml` above `manifest`'s folder with a `[workspace]` table.
pub fn workspace_manifest(manifest: &Path) -> Option<PathBuf> {
    manifest.parent()?.ancestors().skip(1).map(|d| d.join("Cargo.toml")).find(|m| {
        std::fs::read_to_string(m)
            .is_ok_and(|t| t.lines().map(str::trim).any(|l| l == "[workspace]" || l.starts_with("[workspace.")))
    })
}

/// Whether a manifest (or its workspace's root's) names KompozR at all: its compatibility is looked into only then.
pub fn names_kompozr(text: &str, root: Option<&str>) -> bool {
    let named =
        |t: &str| manifest::entries(t).iter().any(|e| e.package == graph::UMBRELLA || e.package.starts_with("kompoz-"));
    named(text) || root.is_some_and(named)
}

/// The workspace's root manifest of the manifest `path` whose text is `text`, where it is another file and a line
/// of `text` takes its version from it (`workspace = true`): its path and its text — `open`'s (the editor's, where
/// it has the file open), else the file's.
pub fn root_of(path: &Path, text: &str, open: impl Fn(&Path) -> Option<String>) -> Option<(PathBuf, String)> {
    if !manifest::entries(text).iter().any(|e| e.workspace) {
        return None;
    }
    let root = workspace_manifest(path)?;
    let text = open(&root).or_else(|| std::fs::read_to_string(&root).ok())?;
    Some((root, text))
}

/// A manifest's diagnostics and quick fixes as LSP says them: the document's URI and text, and its workspace's root
/// manifest's where a line's version is there.
pub struct Said<'a> {
    pub uri: &'a str,
    pub text: &'a str,
    pub root: Option<(&'a str, &'a str)>,
}

impl Said<'_> {
    fn range(text: &str, span: &Range<usize>) -> Json {
        Lines::new(text).range(text, span.start, span.end)
    }

    /// A diagnostic: on the dependency's line, from `kompoz`, with its code.
    pub fn diagnostic(&self, found: &Found) -> Json {
        let mut d = Json::object([
            ("range", Said::range(self.text, &found.span)),
            ("severity", i64::from(found.severity).into()),
            ("code", found.code.into()),
            ("source", SOURCE.into()),
            ("message", found.message.as_str().into()),
        ]);
        if let (Some(span), Some((uri, text))) = (&found.related, self.root) {
            let location = Json::object([("uri", uri.into()), ("range", Said::range(text, span))]);
            let related = Json::object([("location", location), ("message", "its version is here".into())]);
            d.set("relatedInformation", Json::Array(vec![related]));
        }
        d
    }

    /// The quick fixes of the diagnostics that touch `range` (an LSP range), as code actions.
    pub fn actions(&self, found: &[Found], range: &Json) -> Json {
        let lines = Lines::new(self.text);
        let (from, to) = (lines.offset_of(self.text, &range["start"]), lines.offset_of(self.text, &range["end"]));
        // (a cursor anywhere on the dependency's line asks for its fixes: the lines the range and the mark share)
        let touches = |span: &Range<usize>| {
            lines.line_of(span.start) <= lines.line_of(to) && lines.line_of(from) <= lines.line_of(span.end)
        };
        let files = [(false, Some((self.uri, self.text))), (true, self.root)];
        let mut out = Vec::new();
        for f in found.iter().filter(|f| touches(&f.span)) {
            for fix in &f.fixes {
                let mut changes = Json::new_object();
                for (root, file) in files {
                    let Some((uri, text)) = file else { continue };
                    let edits: Vec<Json> = fix
                        .edits
                        .iter()
                        .filter(|e| e.root == root)
                        .map(|e| {
                            Json::object([("range", Said::range(text, &e.span)), ("newText", e.text.as_str().into())])
                        })
                        .collect();
                    if !edits.is_empty() {
                        changes.set(uri, Json::Array(edits));
                    }
                }
                let mut action = Json::object([
                    ("title", fix.title.as_str().into()),
                    ("kind", "quickfix".into()),
                    ("diagnostics", Json::Array(vec![self.diagnostic(f)])),
                    ("edit", Json::object([("changes", changes)])),
                ]);
                if fix.preferred {
                    action.set("isPreferred", true);
                }
                out.push(action);
            }
        }
        Json::Array(out)
    }
}

/// A dependency as it is in effect: the document's own entry, and where its version is.
struct Dep<'a> {
    entry: &'a Entry,
    package: &'a str,
    /// Its version requirement: the entry's own, or — `workspace = true` — the root's.
    version: Option<&'a Text>,
    /// The version is in the workspace's root manifest.
    in_root: bool,
    /// Its version chooses the package (a registry's).
    by_version: bool,
}

impl Dep<'_> {
    fn req(&self) -> Option<VersionReq> {
        VersionReq::parse(&self.version?.value).ok()
    }

    /// The edit setting its version, where its version chooses the package.
    fn set(&self, version: &Version) -> Option<Edit> {
        let at = self.version.filter(|_| self.by_version)?;
        Some(Edit { root: self.in_root, span: at.inner.clone(), text: version.to_string() })
    }
}

fn join(items: &[String]) -> String {
    items.join(", ")
}

/// The diagnostics of the manifest `path` whose text is `text` (the editor's), for the app `app`; `root`: the text
/// of its workspace's root manifest, where it is another file.
pub fn check(path: &Path, text: &str, root: Option<&str>, app: &App) -> Vec<Found> {
    let entries = manifest::entries(text);
    let root_entries: Vec<Entry> =
        root.map(manifest::entries).unwrap_or_default().into_iter().filter(|e| e.table == Table::Workspace).collect();
    let deps: Vec<Dep> = entries
        .iter()
        .filter_map(|entry| {
            if !entry.workspace {
                return Some(Dep {
                    entry,
                    package: &entry.package,
                    version: entry.version.as_ref(),
                    in_root: false,
                    by_version: entry.by_version(),
                });
            }
            // (the workspace's: named by the member's key there; its package and version the root's)
            let shared = root_entries.iter().find(|r| r.key == entry.key)?;
            Some(Dep {
                entry,
                package: &shared.package,
                version: shared.version.as_ref(),
                in_root: true,
                by_version: shared.by_version(),
            })
        })
        .collect();
    // (the dependencies whose version chooses the core: the core's crates, and the umbrella, whose version is a
    // set's, of one core)
    let is_core = |krate: &str| match &app.graph {
        Some(g) => krate == graph::UMBRELLA || g.is_core(krate),
        None => app.tested.chooses_core(krate),
    };
    // The core the manifest asks for, as written: the lock file's while the core's dependencies still take it,
    // else what cargo would resolve them to (the umbrella's first: the core of the set it asks for).
    let core_deps: Vec<&Dep> = deps.iter().filter(|d| d.by_version && is_core(d.package)).collect();
    let asked = core_deps.iter().find(|d| d.package == graph::UMBRELLA).or(core_deps.first());
    let core = match asked.and_then(|d| Some((d.package == graph::UMBRELLA, d.req()?))) {
        Some((true, req)) => app.tested.core_of_umbrella(&req, app.core.as_ref()),
        Some((false, req)) => app.tested.core_for(&req, app.core.as_ref()),
        None => app.core.clone(),
    };
    // (the graph's report holds while the core it was resolved with is still the one asked for)
    let graph = app.graph.as_ref().filter(|_| core == app.core);
    let mut found = Vec::new();
    for dep in &deps {
        // A line the graph was resolved with: no version of its own to compare, or the same requirement.
        let resolved = graph.filter(|g| {
            !dep.by_version
                || dep.req().is_some_and(|req| g.requirements(path, dep.package).iter().any(|r| r.same(&req)))
        });
        // (in the document: the version's string where it is here, else the dependency)
        let span = match dep.version.filter(|_| !dep.in_root && dep.by_version) {
            Some(v) => v.outer(),
            None => dep.entry.span.clone(),
        };
        let related = dep.version.filter(|_| dep.in_root).map(Text::outer);
        let mut say = |severity: u8, code: &'static str, message: String, fixes: Vec<Fix>| {
            let message = match (&related, root) {
                (Some(_), Some(_)) => {
                    format!("{message}\n(its version is in the workspace's [workspace.dependencies])")
                }
                _ => message,
            };
            found.push(Found { span: span.clone(), severity, code, message, related: related.clone(), fixes });
        };
        match resolved {
            Some(g) => {
                for problem in &g.report.problems {
                    // (the versions of the package the problem is about: the dependencies bringing them)
                    let about: Vec<(&str, &Version)> = match &problem.kind {
                        Kind::OtherCore { krate, version, .. } => vec![(krate, version)],
                        // (every core, every version but the newest: what an update would bring to it)
                        Kind::Cores { cores } => cores.iter().rev().skip(1).map(|v| (graph::CORE_CRATE, v)).collect(),
                        Kind::Versions { krate, versions } => {
                            versions.iter().rev().skip(1).map(|v| (krate.as_str(), v)).collect()
                        }
                    };
                    if !about.iter().any(|(k, v)| g.brought_by(path, k, v).iter().any(|b| b == dep.package)) {
                        continue;
                    }
                    let (severity, code) = match &problem.kind {
                        Kind::OtherCore { .. } => (ERROR, OTHER_CORE),
                        Kind::Cores { .. } => (ERROR, TWO_CORES),
                        Kind::Versions { .. } => (WARNING, TWO_VERSIONS),
                    };
                    say(severity, code, problem.message(), fixes(problem, dep, &deps, app, &is_core));
                }
                // (a library of the matrix's, from a registry: one KompozR's CI builds, in a pair it didn't; a
                // third party's library is in no matrix, and a line saying so on each would say nothing)
                let in_matrix =
                    |krate: &str| app.tested.matrix.as_ref().is_some_and(|m| !m.versions_of(krate).is_empty());
                for finding in &g.report.untested {
                    if let Finding::Untested { krate, version, .. } = finding
                        && krate == dep.package
                        && dep.by_version
                        && in_matrix(krate)
                        && g.from_registry(krate, version)
                    {
                        say(INFORMATION, UNTESTED, finding.to_string(), Vec::new());
                    }
                }
            }
            None => {
                // As written, against the core and the matrix: only where the version chooses the package.
                let (Some(req), Some(core)) = (dep.req().filter(|_| dep.by_version), &core) else { continue };
                if let Some(problem) = graph::declared(dep.package, &req, core, &app.tested) {
                    say(ERROR, OTHER_CORE, problem.message(), fixes(&problem, dep, &deps, app, &is_core));
                }
            }
        }
    }
    found
}

/// The quick fixes of `problem` on the line of `dep`: what its suggestion says, as edits.
fn fixes(problem: &Problem, dep: &Dep, deps: &[Dep], app: &App, is_core: &dyn Fn(&str) -> bool) -> Vec<Fix> {
    let Kind::OtherCore { krate, version, core, newest, cores, .. } = &problem.kind else { return Vec::new() };
    let mut out = Vec::new();
    // The version of it that goes with the app's core: the one `kompoz add` chooses.
    if let Some(newest) = newest
        && krate == dep.package
        && let Some(edit) = dep.set(newest)
    {
        out.push(Fix {
            title: format!("Use {krate} {newest}, the newest one tested with core {core}"),
            preferred: true,
            edits: vec![edit],
        });
    }
    // A core it takes: the newest its version was tested with, set on every dependency on the core's crates, the
    // other libraries moved to their versions for that core — and those without one said.
    let Some(target) = cores.last().filter(|c| *c != core) else { return out };
    let core_deps: Vec<&Dep> = deps.iter().filter(|d| is_core(d.package)).collect();
    // (a core that isn't chosen by a version here — a path's, a Git repository's — isn't this file's to change)
    if core_deps.is_empty() || core_deps.iter().any(|d| !d.by_version) {
        return out;
    }
    let mut edits: Vec<Edit> = Vec::new();
    let mut push = |edit: Edit| {
        if !edits.iter().any(|e| e.root == edit.root && e.span == edit.span) {
            edits.push(edit);
        }
    };
    // (the umbrella's version: the set's of that core)
    let umbrella = app.tested.umbrella_for(target);
    for d in &core_deps {
        let wanted = if d.package == graph::UMBRELLA {
            match &umbrella {
                Some(v) => v,
                // (no set of that core known: the umbrella's version for it can't be told)
                None => return out,
            }
        } else {
            target
        };
        if !d.req().is_some_and(|r| r.matches(wanted))
            && let Some(edit) = d.set(wanted)
        {
            push(edit);
        }
    }
    let (mut moved, mut left): (Vec<String>, Vec<String>) = (Vec::new(), Vec::new());
    for d in deps.iter().filter(|d| {
        d.by_version && !is_core(d.package) && !(d.package == krate && d.req().is_some_and(|r| r.matches(version)))
    }) {
        let Some(req) = d.req() else { continue };
        let Some(Problem { kind: Kind::OtherCore { newest, .. }, .. }) =
            graph::declared(d.package, &req, target, &app.tested)
        else {
            continue;
        };
        match newest.as_ref().and_then(|n| Some((n, d.set(n)?))) {
            Some((n, edit)) => {
                let name = format!("{} {n}", d.package);
                if !moved.contains(&name) {
                    moved.push(name);
                }
                push(edit);
            }
            None if !left.contains(&d.package.to_string()) => left.push(d.package.to_string()),
            None => {}
        }
    }
    if edits.is_empty() {
        return out;
    }
    let mut title = format!("Use KompozR's core {target}, which {krate} {version} works with");
    if !moved.is_empty() {
        title += &format!("; with it {}", join(&moved));
    }
    if !left.is_empty() {
        title += &format!(" (no version of {} was tested with core {target})", join(&left));
    }
    out.push(Fix { title, preferred: false, edits });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_api_index::compat::graph::Tested;
    use kompoz_api_index::compat::{Matrix, Set};

    fn tested() -> Tested {
        Tested {
            set: Some(
                Set::parse(
                    "kompoz-set 1\nset\t0.4.0\ncore\t0.4.0\ncrate\tkompoz\t0.4.0\tcore\t-\t-\n\
                     crate\tkompoz-runtime\t0.4.0\tcore\t-\t-\ncrate\tkompoz-ui\t0.4.0\tcore\t-\t-\n\
                     crate\tkompoz-camera\t0.4.0\tlibrary\tcamera\t0.4.0\n\
                     crate\tkompoz-media\t0.4.0\tlibrary\tmedia\t0.4.0\n",
                )
                .unwrap(),
            ),
            matrix: Some(
                Matrix::parse(
                    "kompoz-compat-matrix 1\ntested\tkompoz-camera\t0.3.0\t0.3.0\ntested\tkompoz-camera\t0.3.1\t0.3.0\n\
                     tested\tkompoz-camera\t0.4.0\t0.4.0\ntested\tkompoz-media\t0.3.2\t0.3.0\n\
                     tested\tkompoz-media\t0.4.0\t0.4.0\ntested\tkompoz-qr\t0.3.0\t0.3.0\n\
                     tested\tkompoz-qr\t0.3.0\t0.4.0\ntested\tkompoz-old\t0.3.0\t0.3.0\n\
                     tested\tkompoz-extra\t0.3.0\t0.3.0\n",
                )
                .unwrap(),
            ),
        }
    }

    /// An app known by its lock file alone (cargo couldn't resolve it): core 0.3.0.
    fn app() -> App {
        App { core: Some(Version::new(0, 3, 0)), tested: tested(), graph: None, notes: Vec::new(), umbrella: None }
    }

    fn apply(text: &str, edits: &[Edit]) -> String {
        let mut edits: Vec<&Edit> = edits.iter().filter(|e| !e.root).collect();
        edits.sort_by_key(|e| std::cmp::Reverse(e.span.start));
        let mut out = text.to_string();
        for e in edits {
            out.replace_range(e.span.clone(), &e.text);
        }
        out
    }

    const APP: &str = "[package]\nname = \"app\"\n\n[dependencies]\nkompoz = { version = \"0.3\", features = [\"material3\"] }  # the umbrella\n# the camera\nkompoz-camera = \"0.4\"   # newer\nkompoz-media = { version = \"0.3\", features = [\"hls\"] }\nkompoz-qr = \"0.3\"\nkompoz-old = \"0.3\"\nserde = \"1\"\n";

    #[test]
    fn a_requirement_as_written_is_marked_on_its_version() {
        let path = Path::new("/app/Cargo.toml");
        let found = check(path, APP, None, &app());
        assert_eq!(found.len(), 1, "{found:?}");
        let f = &found[0];
        assert_eq!((&APP[f.span.clone()], f.severity, f.code), ("\"0.4\"", ERROR, OTHER_CORE));
        assert_eq!(
            f.message,
            "kompoz-camera 0.4.0: works with KompozR's core 0.4.0, the app's is 0.3.0\n→ use kompoz-camera 0.3.1, the \
             newest one tested with core 0.3.0 (`cargo update -p kompoz-camera --precise 0.3.1`, its requirement in \
             Cargo.toml changed where it doesn't take 0.3.1), or a core it takes (0.4.0)"
        );
        // The version `kompoz add` would choose: the preferred fix; the file's comments and layout as they were.
        assert_eq!(f.fixes.len(), 2, "{:?}", f.fixes);
        assert_eq!(f.fixes[0].title, "Use kompoz-camera 0.3.1, the newest one tested with core 0.3.0");
        assert!(f.fixes[0].preferred && !f.fixes[1].preferred);
        let fixed = apply(APP, &f.fixes[0].edits);
        assert_eq!(fixed, APP.replace("kompoz-camera = \"0.4\"   # newer", "kompoz-camera = \"0.3.1\"   # newer"));
        assert!(check(path, &fixed, None, &app()).is_empty());
        // The core raised: the umbrella's version, and the libraries that change affects, each to its version for
        // that core; the one that has none said (kompoz-qr 0.3 was tested with both: left as it is).
        assert_eq!(
            f.fixes[1].title,
            "Use KompozR's core 0.4.0, which kompoz-camera 0.4.0 works with; with it kompoz-media 0.4.0 (no version \
             of kompoz-old was tested with core 0.4.0)"
        );
        let raised = apply(APP, &f.fixes[1].edits);
        assert_eq!(
            raised,
            APP.replace("kompoz = { version = \"0.3\"", "kompoz = { version = \"0.4.0\"")
                .replace("kompoz-media = { version = \"0.3\"", "kompoz-media = { version = \"0.4.0\"")
        );
        // (what is left after it: the library without a version for that core, with nothing to choose)
        let after = check(path, &raised, None, &app());
        assert_eq!(after.len(), 1, "{after:?}");
        assert!(
            after[0].message.starts_with("kompoz-old 0.3.0: was tested with KompozR's core 0.3.0, the app's is 0.4.0")
        );
        assert_eq!(after[0].fixes.len(), 1);
        assert!(after[0].fixes[0].title.starts_with("Use KompozR's core 0.3.0, which kompoz-old 0.3.0 works with"));
    }

    #[test]
    fn the_umbrellas_version_is_its_sets_not_the_cores() {
        // (KompozR 0.7.0 on: the umbrella's version is the set's number; the matrix says each one's core)
        let tested = Tested {
            set: Some(
                Set::parse(
                    "kompoz-set 2\nset\t0.8.0\ncore\t0.7.0\ncrate\tkompoz\t0.8.0\tumbrella\t-\t-\n\
                     crate\tkompoz-runtime\t0.7.0\tcore\t-\t-\ncrate\tkompoz-camera\t0.8.0\tlibrary\tcamera\t0.7.0\n",
                )
                .unwrap(),
            ),
            matrix: Some(
                Matrix::parse(
                    "kompoz-compat-matrix 1\ntested\tkompoz\t0.7.0\t0.6.0\ntested\tkompoz\t0.8.0\t0.7.0\n\
                     tested\tkompoz-camera\t0.7.0\t0.6.0\ntested\tkompoz-camera\t0.8.0\t0.7.0\n",
                )
                .unwrap(),
            ),
        };
        let app = App { core: Some(Version::new(0, 6, 0)), tested, graph: None, notes: Vec::new(), umbrella: None };
        let path = Path::new("/app/Cargo.toml");
        let text = "[dependencies]\nkompoz = \"0.7\"\nkompoz-camera = \"0.8\"\n";
        let found = check(path, text, None, &app);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(&text[found[0].span.clone()], "\"0.8\"");
        assert!(found[0].message.contains("the app's is 0.6.0"), "{}", found[0].message);
        assert_eq!(found[0].fixes[0].title, "Use kompoz-camera 0.7.0, the newest one tested with core 0.6.0");
        // (the core raised: the umbrella to the set of that core, 0.8.0, not to the core's 0.7.0)
        let raised = apply(text, &found[0].fixes[1].edits);
        assert_eq!(raised, "[dependencies]\nkompoz = \"0.8.0\"\nkompoz-camera = \"0.8\"\n");
        assert!(check(path, &raised, None, &app).is_empty());
        // (the umbrella asking for 0.8: the core of its set, 0.7.0)
        assert!(check(path, "[dependencies]\nkompoz = \"0.8\"\nkompoz-camera = \"0.8\"\n", None, &app).is_empty());
    }

    #[test]
    fn every_form_of_a_dependency_and_none_where_versions_dont_apply() {
        let path = Path::new("/app/Cargo.toml");
        let text = "[dependencies]\nkompoz = \"0.3\"\ncam = { package = \"kompoz-camera\", version = \"0.4\" }\nkompoz-media = { path = \"../media\", version = \"0.4\" }\nkompoz-qr = { git = \"https://example.org/qr\" }\nkompoz-maps = \"9\"\n\n[dependencies.kompoz-old]\nversion = \"0.3\"\n\n[target.'cfg(unix)'.dependencies.kompoz-camera]\nversion = \"0.4.0\"\n";
        let found = check(path, text, None, &app());
        // (renamed: its package's; a table of its own: its version's line; a path's, a Git one's, a third party's:
        // nothing)
        let at: Vec<&str> = found.iter().map(|f| &text[f.span.clone()]).collect();
        assert_eq!(at, ["\"0.4\"", "\"0.4.0\""], "{found:?}");
        assert!(found[0].message.starts_with("kompoz-camera 0.4.0: "));
        let fixed = apply(text, &found[1].fixes[0].edits);
        assert!(fixed.ends_with("[target.'cfg(unix)'.dependencies.kompoz-camera]\nversion = \"0.3.1\"\n"), "{fixed}");
        // (a core that is a path's: its version isn't this file's to change, no core is offered)
        let local = text.replace("kompoz = \"0.3\"", "kompoz = { path = \"../kompoz\" }");
        let found = check(path, &local, None, &app());
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|f| f.fixes.len() == 1 && f.fixes[0].preferred), "{found:?}");
        // (nothing known of the app: nothing said)
        assert!(check(path, text, None, &App::default()).is_empty());
    }

    #[test]
    fn the_core_as_written_is_the_one_checked_against() {
        let path = Path::new("/app/Cargo.toml");
        // (the lock file has core 0.3.0; the text asks 0.4: cargo would resolve the newest known that it takes)
        let text = "[dependencies]\nkompoz = \"0.4\"\nkompoz-camera = \"0.3\"\nkompoz-media = \"0.4\"\n";
        let found = check(path, text, None, &app());
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(&text[found[0].span.clone()], "\"0.3\"");
        assert!(found[0].message.contains("the app's is 0.4.0"), "{}", found[0].message);
        assert_eq!(found[0].fixes[0].title, "Use kompoz-camera 0.4.0, the newest one tested with core 0.4.0");
        assert_eq!(
            found[0].fixes[1].title,
            "Use KompozR's core 0.3.0, which kompoz-camera 0.3.1 works with; with it kompoz-media 0.3.2"
        );
        // (a core nothing is known of: nothing said)
        assert!(
            check(path, &text.replace("\"0.4\"\nkompoz-camera", "\"0.9\"\nkompoz-camera"), None, &app()).is_empty()
        );
    }

    #[test]
    fn a_workspaces_version_is_marked_where_it_is_used_and_fixed_where_it_is() {
        let root = "[workspace]\nmembers = [\"app\"]\n\n[workspace.dependencies]\nkompoz = \"0.3\"\nkompoz-camera = { version = \"0.4\" }\n";
        let member =
            "[dependencies]\nkompoz.workspace = true\nkompoz-camera = { workspace = true, features = [\"x\"] }\n";
        let found = check(Path::new("/ws/app/Cargo.toml"), member, Some(root), &app());
        assert_eq!(found.len(), 1, "{found:?}");
        let f = &found[0];
        assert_eq!(&member[f.span.clone()], "kompoz-camera = { workspace = true, features = [\"x\"] }");
        assert_eq!(&root[f.related.clone().unwrap()], "\"0.4\"");
        assert!(f.message.ends_with("\n(its version is in the workspace's [workspace.dependencies])"), "{}", f.message);
        assert!(f.fixes[0].edits[0].root);
        assert_eq!(&root[f.fixes[0].edits[0].span.clone()], "0.4");
        // (the core's version is the root's too)
        assert!(f.fixes[1].edits.iter().all(|e| e.root) && f.fixes[1].edits.len() == 1);
        // The root itself, open: its own lines.
        let found = check(Path::new("/ws/Cargo.toml"), root, None, &app());
        assert_eq!(found.len(), 1);
        assert_eq!((&root[found[0].span.clone()], found[0].related.clone()), ("\"0.4\"", None));
        assert!(!found[0].fixes[0].edits[0].root);
        assert!(names_kompozr(member, None) && names_kompozr("[dependencies]\nserde = \"1\"\n", Some(root)));
        assert!(!names_kompozr("[dependencies]\nserde = \"1\"\n", None));
    }

    /// An app resolved: `cargo metadata`'s JSON of an app at `<root>/app` depending on `deps` (name, requirement
    /// — none: not the app's own dependency —, the version resolved, its `metadata`, what it depends on), each a
    /// registry's package in `root`, where the umbrella's folder has the fixture's set and matrix.
    fn resolved(root: &Path, deps: &[(&str, &str, &str, &str, &[(&str, &str)])]) -> App {
        let umbrella = root.join("kompoz-0.3.0");
        std::fs::create_dir_all(&umbrella).unwrap();
        let t = tested();
        std::fs::write(umbrella.join(kompoz_api_index::compat::SET_FILE), t.set.unwrap().write("")).unwrap();
        std::fs::write(umbrella.join(graph::MATRIX_FILE), t.matrix.unwrap().write("")).unwrap();
        let r = root.to_string_lossy().replace('\\', "/");
        let id = |n: &str, v: &str| format!("registry+https://example.org/index#{n}@{v}");
        let mut packages = vec![format!(
            r#"{{"name":"app","version":"0.1.0","id":"path+file:///r/app#0.1.0","source":null,"manifest_path":"{r}/app/Cargo.toml","metadata":null,"dependencies":[{}]}}"#,
            deps.iter()
                .filter(|d| !d.1.is_empty())
                .map(|(n, r, _, _, _)| format!(r#"{{"name":"{n}","req":"{r}","kind":null}}"#))
                .collect::<Vec<_>>()
                .join(",")
        )];
        let mut nodes = vec![format!(
            r#"{{"id":"path+file:///r/app#0.1.0","deps":[{}]}}"#,
            deps.iter()
                .filter(|d| !d.1.is_empty())
                .map(|(n, _, v, _, _)| format!(r#"{{"pkg":"{}"}}"#, id(n, v)))
                .collect::<Vec<_>>()
                .join(",")
        )];
        for (n, _, v, meta, of) in deps {
            packages.push(format!(
                r#"{{"name":"{n}","version":"{v}","id":"{}","source":"registry+https://example.org/index","manifest_path":"{r}/{n}-{v}/Cargo.toml","metadata":{meta},"dependencies":[]}}"#,
                id(n, v)
            ));
            nodes.push(format!(
                r#"{{"id":"{}","deps":[{}]}}"#,
                id(n, v),
                of.iter().map(|(n, v)| format!(r#"{{"pkg":"{}"}}"#, id(n, v))).collect::<Vec<_>>().join(",")
            ));
        }
        let metadata = kompoz_api_index::json::parse(&format!(
            r#"{{"packages":[{}],"workspace_members":["path+file:///r/app#0.1.0"],"workspace_root":"{r}/app","resolve":{{"nodes":[{}]}}}}"#,
            packages.join(","),
            nodes.join(",")
        ))
        .unwrap();
        let g = graph::Graph::new(metadata);
        let _ = std::fs::remove_dir_all(root);
        App {
            core: g.report.cores.last().cloned(),
            tested: g.report.tested.clone(),
            graph: Some(g),
            notes: Vec::new(),
            umbrella: None,
        }
    }

    const CORE: &str = r#"{"kompoz":{"part":"core"}}"#;
    const FOR_03: &str = r#"{"kompoz":{"part":"library","core":"0.3"}}"#;
    const FOR_04: &str = r#"{"kompoz":{"part":"library","core":"0.4"}}"#;

    #[test]
    fn the_resolved_graphs_problems_are_on_the_lines_that_bring_them() {
        let root = std::env::temp_dir().join(format!("kompoz-lsp-compat-{}", std::process::id()));
        let path = &root.join("app").join("Cargo.toml");
        let app = resolved(
            &root,
            &[
                ("kompoz", "^0.3", "0.3.0", CORE, &[("kompoz-runtime", "0.3.0")]),
                ("kompoz-runtime", "", "0.3.0", CORE, &[]),
                // (a third party's library for another core, and one bringing a KompozR library for another core)
                ("maps", "^1", "1.0.0", FOR_04, &[]),
                ("charts", "^2", "2.0.0", FOR_03, &[("kompoz-video", "0.4.0")]),
                ("kompoz-video", "", "0.4.0", FOR_04, &[]),
                ("kompoz-extra", "^0.3", "0.3.5", FOR_03, &[]),
            ],
        );
        assert!(app.tested.matrix.is_some() && app.core == Some(Version::new(0, 3, 0)));
        let text =
            "[dependencies]\nkompoz = \"0.3\"\nmaps = \"1\"\ncharts = \"2\"\nkompoz-extra = \"0.3\"\nserde = \"1\"\n";
        let found = check(path, text, None, &app);
        let said: Vec<(&str, &str, u8)> = found.iter().map(|f| (&text[f.span.clone()], f.code, f.severity)).collect();
        assert_eq!(
            said,
            [("\"1\"", OTHER_CORE, ERROR), ("\"2\"", OTHER_CORE, ERROR), ("\"0.3\"", UNTESTED, INFORMATION)],
            "{found:?}"
        );
        assert!(found[0].message.starts_with("maps 1.0.0: works with KompozR's core 0.4, the app's is 0.3.0\n→ no version of maps was tested with core 0.3.0"));
        assert!(
            found[1].message.starts_with("kompoz-video 0.4.0: works with KompozR's core 0.4"),
            "{}",
            found[1].message
        );
        // (what comes through another library has no version of its own to set here)
        assert!(found[1].fixes.iter().all(|f| !f.preferred), "{:?}", found[1].fixes);
        assert_eq!(
            found[2].message,
            "kompoz-extra 0.3.5 declares core 0.3.0 but was never built with it (not in the matrix)"
        );
        // A line written since the graph was resolved is checked as written; the others keep the graph's.
        let edited = text.replace("kompoz-extra = \"0.3\"", "kompoz-extra = \"0.4\"");
        let found = check(path, &edited, None, &app);
        assert_eq!(found.len(), 2, "{found:?}");
        // (and all of them as written, by the matrix alone, once the core asked for is another)
        let raised = text.replace("kompoz = \"0.3\"", "kompoz = \"0.4\"");
        let found = check(path, &raised, None, &app);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(
            found[0]
                .message
                .starts_with("kompoz-extra 0.3.0: was tested with KompozR's core 0.3.0, the app's is 0.4.0")
        );
    }
}
