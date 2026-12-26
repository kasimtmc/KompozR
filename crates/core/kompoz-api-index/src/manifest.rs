//! (stage 20) The manifest standard: what a package's `[package.metadata.kompoz]` may say, and what each key means
//! to the tools — one table, read by xtask (`cargo xtask manifests --check` holds the workspace's manifests and the
//! reference's pages to it) and by the `kompoz` tool (its packaging, `kompoz check`).
//!
//! Two kinds of package carry the table:
//! - **an app** (no `part`): its identity on every platform and what its packages say of it ([`APP`]: `id`, `name`,
//!   `icons`, `mime_types` …); its version is Cargo's (`[package] version`);
//! - **a KompozR package** (`part = "core" | "library" | "tool"`: the framework's crates, an add-on library, a third
//!   party's library on top of KompozR): what it is, the core it works with, and what Cargo doesn't see of it — its
//!   Android module, its JavaScript on the web, the system libraries it loads ([`PACKAGE`]; [`crate::compat`] reads
//!   them into the tested set).
//!
//! [`check`] says what is wrong with a table, as cargo metadata gives it (`packages[].metadata.kompoz`): an unknown
//! key (a typo is not silently ignored: the nearest known key is suggested), a value of the wrong type, a value a
//! key doesn't take (an id that isn't reverse DNS, a MIME type without its `/`, an SDK level that isn't a number …),
//! an app's key in a library or the other way round.

use crate::compat::{Part, VersionReq};
use crate::json::Json;

/// What a key holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Type {
    Text,
    Bool,
    Integer,
    /// An array of texts.
    Texts,
    /// A table of the keys under it.
    Table,
    /// An array of tables (`[[…]]`) of the keys under it.
    Tables,
    /// `true`, `false`, or a table of the keys under it (`mpv = true`, `mpv = { decoders_left_out = ["hevc"] }`).
    BoolOrTable,
}

impl Type {
    fn name(self) -> &'static str {
        match self {
            Type::Text => "a text",
            Type::Bool => "true or false",
            Type::Integer => "a whole number",
            Type::Texts => "an array of texts",
            Type::Table => "a table",
            Type::Tables => "an array of tables",
            Type::BoolOrTable => "true, false or a table",
        }
    }
}

/// A key of the standard: its path under `[package.metadata.kompoz]` (`android.min-sdk`, `system.name` for the
/// array of tables' entries), what it holds, whether it must be there, and what it is for.
#[derive(Clone, Copy, Debug)]
pub struct Key {
    pub path: &'static str,
    pub ty: Type,
    pub required: bool,
    pub doc: &'static str,
}

const fn key(path: &'static str, ty: Type, doc: &'static str) -> Key {
    Key { path, ty, required: false, doc }
}

/// An app's keys.
pub const APP: &[Key] = &[
    key(
        "id",
        Type::Text,
        "the app's id, reverse DNS (com.example.notes): Wayland's app_id, X11's WM_CLASS, Windows' AppUserModelID, the \
         desktop entry's and AppStream's id, macOS's bundle id, Android's application id, Flatpak's; `app_id!()` at \
         build time (required to package an app outside KompozR's own repository)",
    ),
    key("name", Type::Text, "the name people see (the menus, the window list, the stores); else the package's name"),
    key("summary", Type::Text, "one line of what it is (AppStream, .deb, .rpm); else the description's first sentence"),
    key("developer", Type::Text, "who makes it (AppStream's developer, macOS's copyright); else the id's domain"),
    key("maintainer", Type::Text, "`Name <mail@example.com>`: the .deb's, .rpm's and AUR package's maintainer"),
    key(
        "icons",
        Type::Texts,
        "its icons: square PNG files beside the manifest (16 to 512 pixels); else icons/*.png; `app_icon!()` embeds \
         one at build time (the running app's own icon)",
    ),
    key("categories", Type::Texts, "the menu's categories (freedesktop's: Utility, Development, AudioVideo …)"),
    key(
        "mime_types",
        Type::Texts,
        "the file types it opens (`image/png`) and URI schemes it handles (`x-scheme-handler/myapp`)",
    ),
    key("opens", Type::Text, "how it is given several: \"files\" (paths), \"uris\" or \"nothing\""),
    key("include", Type::Texts, "files and folders shipped beside the program (the paths it reads at run time)"),
    key("licenses", Type::Texts, "its own licence files besides its crate's (fonts, artwork), shipped with it"),
    key(
        "authentication",
        Type::Text,
        "why it asks for authentication (the authentication library's prompt: polkit's message on Linux)",
    ),
    key(
        "mpv",
        Type::BoolOrTable,
        "whether its packages ship libmpv (else: when it links the mpv library); a table: they ship it, built as the \
         table says",
    ),
    key(
        "mpv.decoders_left_out",
        Type::Texts,
        "FFmpeg's decoders the libmpv its packages ship hasn't (`[\"hevc\", \"vvc\"]`, patent licensing): each a \
         codec's name, its decoders (the codec's own and the hardware ones) left out of the build; the kompoz tool \
         ships the prebuilt package built so, and says which sets it offers",
    ),
];

/// A KompozR package's keys (the framework's, an add-on library's, a third party's library's).
pub const PACKAGE: &[Key] = &[
    Key {
        path: "part",
        ty: Type::Text,
        required: true,
        doc: "what it is: \"core\" (a crate of the core, released with it), \"library\" (an add-on), \"tool\"",
    },
    key(
        "core",
        Type::Text,
        "a library's and a tool's: the core releases it works with, Cargo's requirement syntax (\"0.3.0\", \">=0.3, <0.5\")",
    ),
    key("android", Type::Table, "its Android module, beside its crate (Gradle's, or prebuilt)"),
    key("android.module", Type::Text, "the module's directory beside the manifest (`android`)"),
    key(
        "android.project",
        Type::Text,
        "the module's Gradle project path (`:kompoz`, kompoz-platform's); else `:` and the crate's name",
    ),
    key("android.namespace", Type::Text, "the module's Android namespace, its Kotlin package (`dev.kompozr.media`)"),
    key("android.min-sdk", Type::Integer, "the lowest Android SDK level it runs on"),
    key("android.compile-sdk", Type::Integer, "the SDK level it is compiled against"),
    key("android.maven", Type::Texts, "the Maven artifacts it brings (`androidx.media3:media3-exoplayer:1.11.1`)"),
    key("web", Type::Table, "its JavaScript on the web"),
    key("web.module", Type::Text, "its part of the page's glue (`src/web/media.js`)"),
    key("web.files", Type::Texts, "the files served beside it (a worker's script)"),
    key("system", Type::Tables, "each system library it loads at run time"),
    Key { path: "system.name", ty: Type::Text, required: true, doc: "what it is (`libmpv`, `GStreamer`)" },
    key("system.version", Type::Text, "its versions that work (`>=0.35`); none: any"),
    key("system.platforms", Type::Texts, "where: `linux`, `windows`, `macos`, `android`, `web`"),
    key("system.files", Type::Texts, "the files loaded (`libmpv.so.2`, `libmpv-2.dll`)"),
    key("system.required", Type::Bool, "whether the package fails without it (else it says it is unavailable)"),
    key("system.note", Type::Text, "what else to know (the plugins it needs, a version's gain)"),
    key(
        "system.license",
        Type::Text,
        "its licence (SPDX): the app's licence report lists it where an app links the package",
    ),
    key(
        "system.shipped",
        Type::Text,
        "the prebuilt package (one of `prebuilt`'s) that has it, shipped with the app where installed",
    ),
    key("prebuilt", Type::Table, "the kompoz tool's prebuilt packages it needs, by platform (`linux = [\"libmpv\"]`)"),
    key("prebuilt.linux", Type::Texts, "those it needs on Linux"),
    key("prebuilt.windows", Type::Texts, "those it needs on Windows"),
    key("prebuilt.macos", Type::Texts, "those it needs on macOS"),
    key("prebuilt.android", Type::Texts, "those it needs on Android"),
    key("prebuilt.web", Type::Texts, "those it needs on the web"),
];

/// The platforms a system library's `platforms` names.
pub const PLATFORMS: &[&str] = &["linux", "windows", "macos", "android", "web"];

/// What is wrong with `table` (`[package.metadata.kompoz]` as cargo metadata gives it) of the package `name`: none
/// when it keeps the standard. A table with `part` is a KompozR package's, else an app's.
pub fn check(name: &str, table: &Json) -> Vec<String> {
    let mut problems = Vec::new();
    if !matches!(table, Json::Object(_)) {
        if !table.is_null() {
            problems.push(format!("{name}: [package.metadata.kompoz] is {}, not a table", kind_of(table)));
        }
        return problems;
    }
    let members = table;
    let package = has(members, "part");
    let (keys, other) = if package { (PACKAGE, APP) } else { (APP, PACKAGE) };
    walk(name, "", members, keys, other, package, &mut problems);
    for k in keys.iter().filter(|k| k.required && !k.path.contains('.')) {
        if !has(members, k.path) {
            problems.push(format!("{name}: [package.metadata.kompoz] has no `{}` ({})", k.path, k.doc));
        }
    }
    if package {
        values_of_package(name, members, &mut problems);
    } else {
        values_of_app(name, members, &mut problems);
    }
    problems
}

/// Whether a table has the key (TOML has no null: a key there has a value).
fn has(table: &Json, key: &str) -> bool {
    table.members().iter().any(|(k, _)| k == key)
}

fn kind_of(v: &Json) -> &'static str {
    match v {
        Json::Null => "nothing",
        Json::Bool(_) => "true or false",
        Json::Number(_) => "a number",
        Json::String(_) => "a text",
        Json::Array(_) => "an array",
        Json::Object(_) => "a table",
    }
}

fn fits(ty: Type, v: &Json) -> bool {
    match ty {
        Type::Text => matches!(v, Json::String(_)),
        Type::Bool => matches!(v, Json::Bool(_)),
        Type::Integer => v.as_u64().is_some(),
        Type::Texts => matches!(v, Json::Array(a) if a.iter().all(|i| matches!(i, Json::String(_)))),
        Type::Table => matches!(v, Json::Object(_)),
        Type::Tables => matches!(v, Json::Array(a) if a.iter().all(|i| matches!(i, Json::Object(_)))),
        Type::BoolOrTable => matches!(v, Json::Bool(_) | Json::Object(_)),
    }
}

/// The keys of a table at `prefix` checked against the standard's.
fn walk(
    name: &str,
    prefix: &str,
    members: &Json,
    keys: &[Key],
    other: &[Key],
    package: bool,
    problems: &mut Vec<String>,
) {
    // (in the keys' order, as TOML's tables are read: cargo metadata may give them in another)
    let mut sorted: Vec<&(String, Json)> = members.members().iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    for (k, v) in sorted {
        let path = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
        let Some(known) = keys.iter().find(|key| key.path == path) else {
            let whose = if package { "a KompozR package's" } else { "an app's" };
            if other.iter().any(|key| key.path == path) {
                let (it, not) = if package { ("an app's", "a package with `part`") } else { ("a package's", "an app") };
                problems.push(format!("{name}: `{path}` is {it} key: {not} hasn't it"));
            } else {
                let near = nearest(&path, keys).map(|n| format!(" (`{n}`?)")).unwrap_or_default();
                problems.push(format!("{name}: `{path}` isn't {whose} key of [package.metadata.kompoz]{near}"));
            }
            continue;
        };
        if !fits(known.ty, v) {
            problems.push(format!("{name}: `{path}` is {}, not {}", kind_of(v), known.ty.name()));
            continue;
        }
        match (known.ty, v) {
            (Type::Table | Type::BoolOrTable, Json::Object(_)) => walk(name, &path, v, keys, other, package, problems),
            (Type::Tables, Json::Array(a)) => {
                for m in a {
                    if matches!(m, Json::Object(_)) {
                        walk(name, &path, m, keys, other, package, problems);
                        for r in
                            keys.iter().filter(|r| r.required && r.path.strip_prefix(&format!("{path}.")).is_some())
                        {
                            let leaf = &r.path[path.len() + 1..];
                            if !has(m, leaf) {
                                problems.push(format!("{name}: a `{path}` entry has no `{leaf}` ({})", r.doc));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
}

/// The known key nearest `path` (an edit or two away, or the same but for `-` and `_`).
fn nearest<'a>(path: &str, keys: &'a [Key]) -> Option<&'a str> {
    let norm = |s: &str| s.replace(['-', '_'], "").to_lowercase();
    keys.iter().map(|k| (distance(&norm(path), &norm(k.path)), k.path)).filter(|(d, _)| *d <= 2).min().map(|(_, p)| p)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let cur = row[j + 1];
            row[j + 1] = (prev + usize::from(ca != *cb)).min(row[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    row[b.len()]
}

fn text<'a>(m: &'a Json, key: &str) -> Option<&'a str> {
    m.get(key).as_str()
}

fn values_of_app(name: &str, m: &Json, problems: &mut Vec<String>) {
    if let Some(id) = text(m, "id")
        && let Err(e) = app_id(id)
    {
        problems.push(format!("{name}: {e}"));
    }
    for mime in m.get("mime_types").as_array().iter().filter_map(Json::as_str) {
        if !is_mime_type(mime) {
            problems.push(format!("{name}: `mime_types`: {mime:?} isn't a MIME type (`type/subtype`)"));
        }
    }
    if let Some(o) = text(m, "opens")
        && !matches!(o, "files" | "uris" | "nothing")
    {
        problems.push(format!("{name}: `opens` = {o:?}: \"files\", \"uris\" or \"nothing\""));
    }
    if let Some(who) = text(m, "maintainer")
        && !(who.contains(" <") && who.ends_with('>') && who.contains('@'))
    {
        problems.push(format!("{name}: `maintainer` = {who:?}: `Name <mail@example.com>`"));
    }
    for icon in m.get("icons").as_array().iter().filter_map(Json::as_str) {
        if !icon.to_ascii_lowercase().ends_with(".png") {
            problems.push(format!("{name}: `icons`: {icon:?} isn't a PNG file"));
        }
    }
    for c in m.get("categories").as_array().iter().filter_map(Json::as_str) {
        if c.is_empty() || c.contains([';', ' ']) {
            problems.push(format!("{name}: `categories`: {c:?} isn't a category (freedesktop's: `Utility`)"));
        }
    }
    if let Err(e) = decoders(&m.get("mpv").get("decoders_left_out").strings()) {
        problems.push(format!("{name}: {e}"));
    }
}

/// `mpv.decoders_left_out`'s names: FFmpeg's codec names (lowercase letters, digits and `_`: `hevc`, `vvc`), each
/// once.
fn decoders(names: &[String]) -> Result<(), String> {
    for (i, d) in names.iter().enumerate() {
        if d.is_empty() || !d.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return Err(format!(
                "`mpv.decoders_left_out`: {d:?} isn't a codec's name as FFmpeg's decoders are named (`hevc`, `vvc`)"
            ));
        }
        if names[..i].contains(d) {
            return Err(format!("`mpv.decoders_left_out`: {d:?} is named twice"));
        }
    }
    Ok(())
}

fn values_of_package(name: &str, m: &Json, problems: &mut Vec<String>) {
    let part = text(m, "part").map(Part::parse);
    if let Some(Err(e)) = &part {
        problems.push(format!("{name}: {e}"));
    }
    match (part, text(m, "core")) {
        (Some(Ok(Part::Core)), Some(_)) => {
            problems.push(format!("{name}: a crate of the core has no `core` (its version is the core's)"));
        }
        (Some(Ok(Part::Library | Part::Tool)), None) => {
            problems.push(format!("{name}: no `core`: the core releases it works with (\"0.3.0\")"));
        }
        (_, Some(req)) => {
            if let Err(e) = VersionReq::parse(req) {
                problems.push(format!("{name}: `core` = {req:?}: {e}"));
            }
        }
        _ => {}
    }
    if let a @ Json::Object(_) = m.get("android") {
        for k in ["module", "namespace", "min-sdk", "compile-sdk"] {
            if !has(a, k) {
                problems.push(format!("{name}: [package.metadata.kompoz.android] has no `{k}`"));
            }
        }
        if let Some(ns) = text(a, "namespace")
            && !ns.split('.').all(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        {
            problems.push(format!("{name}: `android.namespace` = {ns:?} isn't a Java package name"));
        }
        for artifact in a.get("maven").as_array().iter().filter_map(Json::as_str) {
            if artifact.split(':').count() != 3 || artifact.split(':').any(str::is_empty) {
                problems.push(format!("{name}: `android.maven`: {artifact:?} isn't `group:artifact:version`"));
            }
        }
    }
    if let w @ Json::Object(_) = m.get("web")
        && !has(w, "module")
    {
        problems.push(format!("{name}: [package.metadata.kompoz.web] has no `module`"));
    }
    for s in m.get("system").as_array() {
        if let Some(v) = s.get("version").as_str()
            && let Err(e) = VersionReq::parse(v)
        {
            problems.push(format!("{name}: a `system` entry's `version` = {v:?}: {e}"));
        }
        for p in s.get("platforms").as_array().iter().filter_map(Json::as_str) {
            if !PLATFORMS.contains(&p) {
                problems.push(format!("{name}: a `system` entry's platform {p:?}: one of {}", PLATFORMS.join(", ")));
            }
        }
    }
}

/// How an app is given several files or URIs at once (`opens`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opens {
    /// Paths (a desktop entry's `%F`).
    Files,
    /// URIs (`%U`).
    Uris,
    /// None (`opens = "nothing"`).
    Nothing,
}

/// (stage 20) An app's table read: the values of [`APP`]'s keys as the table gives them (none where it hasn't a
/// key: what a key's absence means is the reader's — the tool's defaults), each read by its key's path here, so a
/// key is named once. [`App::read`] refuses the values a key doesn't take (an id that isn't reverse DNS, a MIME type
/// without its `/`, an `opens` other than the three); [`check`] also says what else is wrong (an unknown key, a
/// value of the wrong type).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct App {
    pub id: Option<String>,
    pub name: Option<String>,
    pub summary: Option<String>,
    pub developer: Option<String>,
    pub maintainer: Option<String>,
    /// None where the table names none (not an empty array).
    pub icons: Option<Vec<String>>,
    pub categories: Vec<String>,
    pub mime_types: Vec<String>,
    /// None where the table says nothing: the MIME types tell (a URI scheme's handler takes URIs).
    pub opens: Option<Opens>,
    pub include: Vec<String>,
    pub licenses: Vec<String>,
    pub authentication: Option<String>,
    /// Whether its packages ship libmpv: `mpv = true`/`false`, a table `true`; none where the table says nothing.
    pub mpv: Option<bool>,
    /// `mpv.decoders_left_out`: the codecs whose FFmpeg decoders the shipped libmpv hasn't (none: every decoder).
    pub mpv_decoders_left_out: Vec<String>,
}

impl App {
    /// `table` (`[package.metadata.kompoz]` as cargo metadata gives it; `Null` where the package has none) of the
    /// package `name`.
    pub fn read(name: &str, table: &Json) -> Result<App, String> {
        let text = |key: &str| table.get(key).as_str().map(String::from);
        let app = App {
            id: text("id"),
            name: text("name"),
            summary: text("summary"),
            developer: text("developer"),
            maintainer: text("maintainer"),
            icons: matches!(table.get("icons"), Json::Array(_)).then(|| table.get("icons").strings()),
            categories: table.get("categories").strings(),
            mime_types: table.get("mime_types").strings(),
            opens: match table.get("opens").as_str() {
                None => None,
                Some("files") => Some(Opens::Files),
                Some("uris") => Some(Opens::Uris),
                Some("nothing") => Some(Opens::Nothing),
                Some(o) => return Err(format!("{name}: `opens` = {o:?}: \"files\", \"uris\" or \"nothing\"")),
            },
            include: table.get("include").strings(),
            licenses: table.get("licenses").strings(),
            authentication: text("authentication"),
            mpv: match table.get("mpv") {
                Json::Bool(b) => Some(*b),
                Json::Object(_) => Some(true),
                _ => None,
            },
            mpv_decoders_left_out: table.get("mpv").get("decoders_left_out").strings(),
        };
        if let Some(id) = &app.id {
            app_id(id).map_err(|e| format!("{name}: {e}"))?;
        }
        if let Some(mime) = app.mime_types.iter().find(|m| !is_mime_type(m)) {
            return Err(format!("{name}: `mime_types`: {mime:?} isn't a MIME type (`type/subtype`)"));
        }
        decoders(&app.mpv_decoders_left_out).map_err(|e| format!("{name}: {e}"))?;
        Ok(app)
    }
}

/// A MIME type (`type/subtype`) or a URI scheme's (`x-scheme-handler/myapp`).
fn is_mime_type(mime: &str) -> bool {
    mime.split_once('/').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains('/'))
        && !mime.contains([';', ' ', '\n'])
}

/// An app's id as AppStream and Flatpak take it: reverse DNS of three parts or more, letters, digits and `_` (`-`
/// only outside the last), none starting with a digit.
pub fn app_id(id: &str) -> Result<(), String> {
    let parts: Vec<&str> = id.split('.').collect();
    let part_ok = |p: &&str| {
        !p.is_empty()
            && !p.starts_with(|c: char| c.is_ascii_digit())
            && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    };
    if parts.len() >= 3 && parts.iter().all(part_ok) && !parts[parts.len() - 1].contains('-') && id.len() <= 255 {
        Ok(())
    } else {
        Err(format!(
            "`id` = {id:?} isn't an app id (reverse DNS of three parts or more, letters, digits and _: com.example.my_app)"
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::parse;

    #[test]
    fn an_apps_table_is_read_by_the_standards_keys() {
        // (the keys App::read reads: a key added to APP is read there too)
        const READ: &[&str] = &[
            "id",
            "name",
            "summary",
            "developer",
            "maintainer",
            "icons",
            "categories",
            "mime_types",
            "opens",
            "include",
            "licenses",
            "authentication",
            "mpv",
            "mpv.decoders_left_out",
        ];
        let mut read: Vec<&str> = READ.to_vec();
        let mut standard: Vec<&str> = APP.iter().map(|k| k.path).collect();
        read.sort();
        standard.sort();
        assert_eq!(read, standard);
        let table = parse(
            r#"{"id":"com.example.notes","name":"Notes","icons":["icon.png"],"mime_types":["x-scheme-handler/notes"],
                "opens":"uris","include":["data"],"mpv":false}"#,
        )
        .unwrap();
        let app = App::read("notes", &table).unwrap();
        assert_eq!(app.id.as_deref(), Some("com.example.notes"));
        assert_eq!(app.icons, Some(vec!["icon.png".to_string()]));
        assert_eq!(app.opens, Some(Opens::Uris));
        assert_eq!((app.include, app.mpv, app.summary), (vec!["data".to_string()], Some(false), None));
        // Nothing given: nothing read (the reader's defaults are its own).
        assert_eq!(App::read("notes", &Json::Null), Ok(App::default()));
        // A value a key doesn't take.
        // `mpv` as a table: libmpv shipped, built without the decoders it names.
        let table = parse(r#"{"mpv":{"decoders_left_out":["hevc","vvc"]}}"#).unwrap();
        let app = App::read("notes", &table).unwrap();
        assert_eq!((app.mpv, app.mpv_decoders_left_out), (Some(true), vec!["hevc".to_string(), "vvc".into()]));
        let app = App::read("notes", &parse(r#"{"mpv":true}"#).unwrap()).unwrap();
        assert_eq!((app.mpv, app.mpv_decoders_left_out.len()), (Some(true), 0));
        for bad in [
            r#"{"id":"notes"}"#,
            r#"{"opens":"all"}"#,
            r#"{"mime_types":["png"]}"#,
            r#"{"mpv":{"decoders_left_out":["HEVC"]}}"#,
            r#"{"mpv":{"decoders_left_out":["hevc","hevc"]}}"#,
        ] {
            assert!(App::read("notes", &parse(bad).unwrap()).unwrap_err().starts_with("notes: "), "{bad}");
        }
    }

    #[test]
    fn an_apps_table_is_checked() {
        let ok = parse(
            r#"{"id":"com.example.notes","name":"Notes","icons":["icons/a.png"],"mime_types":["image/png",
            "x-scheme-handler/notes"],"opens":"uris","maintainer":"A B <a@b.c>","mpv":false}"#,
        )
        .unwrap();
        assert!(check("notes", &ok).is_empty(), "{:?}", check("notes", &ok));
        let table = parse(r#"{"id":"com.example.notes","mpv":{"decoders_left_out":["hevc","vvc"]}}"#).unwrap();
        assert!(check("notes", &table).is_empty(), "{:?}", check("notes", &table));
        let bad = parse(
            r#"{"id":"notes","mime_type":["image/png"],"opens":"all","icons":"a.png","core":"0.3.0","maintainer":"me"}"#,
        )
        .unwrap();
        let p = check("notes", &bad).join("\n");
        for want in [
            "`id` = \"notes\" isn't an app id",
            "`mime_type` isn't an app's key of [package.metadata.kompoz] (`mime_types`?)",
            "`opens` = \"all\"",
            "`icons` is a text, not an array of texts",
            "`core` is a package's key: an app hasn't it",
            "`maintainer` = \"me\"",
        ] {
            assert!(p.contains(want), "{want} in:\n{p}");
        }
        let bad = parse(r#"{"mpv":{"decoders_left_out":"hevc","decoder":["vvc"]}}"#).unwrap();
        let p = check("notes", &bad).join("\n");
        for want in ["`mpv.decoders_left_out` is a text, not an array of texts", "`mpv.decoder` isn't an app's key"] {
            assert!(p.contains(want), "{want} in:\n{p}");
        }
        let p = check("notes", &parse(r#"{"mpv":"yes"}"#).unwrap()).join("\n");
        assert!(p.contains("`mpv` is a text, not true, false or a table"), "{p}");
        let p = check("notes", &parse(r#"{"mpv":{"decoders_left_out":["h.265"]}}"#).unwrap()).join("\n");
        assert!(p.contains("\"h.265\" isn't a codec's name"), "{p}");
    }

    #[test]
    fn a_packages_table_is_checked() {
        let ok = parse(
            r#"{"part":"library","core":"0.3.0","android":{"module":"android","namespace":"dev.kompozr.media",
            "min-sdk":29,"compile-sdk":36,"maven":["a.b:c:1.0"]},"web":{"module":"src/web/m.js","files":[]},
            "system":[{"name":"libmpv","version":">=0.35","platforms":["linux"],"files":["libmpv.so.2"],
            "required":false,"note":"x"}]}"#,
        )
        .unwrap();
        assert!(check("kompoz-media", &ok).is_empty(), "{:?}", check("kompoz-media", &ok));
        let bad = parse(
            r#"{"part":"library","id":"a.b.c","android":{"module":"android","namespace":"dev..x","min-sdk":"29"},
            "system":[{"version":"x","platforms":["beos"]}]}"#,
        )
        .unwrap();
        let p = check("kompoz-x", &bad).join("\n");
        for want in [
            "no `core`",
            "`id` is an app's key: a package with `part` hasn't it",
            "`android.min-sdk` is a text, not a whole number",
            "has no `compile-sdk`",
            "isn't a Java package name",
            "a `system` entry has no `name`",
            "platform \"beos\"",
        ] {
            assert!(p.contains(want), "{want} in:\n{p}");
        }
        assert!(check("kompoz-ui", &parse(r#"{"part":"core","core":"0.3"}"#).unwrap())[0].contains("has no `core`"));
    }
}
