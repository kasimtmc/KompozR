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
use crate::json::Value;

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
    key("mpv", Type::Bool, "whether its packages ship libmpv (else: when it links the mpv library)"),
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
];

/// The platforms a system library's `platforms` names.
pub const PLATFORMS: &[&str] = &["linux", "windows", "macos", "android", "web"];

/// What is wrong with `table` (`[package.metadata.kompoz]` as cargo metadata gives it) of the package `name`: none
/// when it keeps the standard. A table with `part` is a KompozR package's, else an app's.
pub fn check(name: &str, table: &Value) -> Vec<String> {
    let mut problems = Vec::new();
    let Value::Object(members) = table else {
        if table != &Value::Null {
            problems.push(format!("{name}: [package.metadata.kompoz] is {}, not a table", kind_of(table)));
        }
        return problems;
    };
    let package = members.contains_key("part");
    let (keys, other) = if package { (PACKAGE, APP) } else { (APP, PACKAGE) };
    walk(name, "", members, keys, other, package, &mut problems);
    for k in keys.iter().filter(|k| k.required && !k.path.contains('.')) {
        if !members.contains_key(k.path) {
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

fn kind_of(v: &Value) -> &'static str {
    match v {
        Value::Null => "nothing",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "a text",
        Value::Array(_) => "an array",
        Value::Object(_) => "a table",
    }
}

fn fits(ty: Type, v: &Value) -> bool {
    match ty {
        Type::Text => matches!(v, Value::String(_)),
        Type::Bool => matches!(v, Value::Bool(_)),
        Type::Integer => matches!(v, Value::Number(n) if n.parse::<u64>().is_ok()),
        Type::Texts => matches!(v, Value::Array(a) if a.iter().all(|i| matches!(i, Value::String(_)))),
        Type::Table => matches!(v, Value::Object(_)),
        Type::Tables => matches!(v, Value::Array(a) if a.iter().all(|i| matches!(i, Value::Object(_)))),
    }
}

/// The keys of a table at `prefix` checked against the standard's.
fn walk(
    name: &str,
    prefix: &str,
    members: &std::collections::BTreeMap<String, Value>,
    keys: &[Key],
    other: &[Key],
    package: bool,
    problems: &mut Vec<String>,
) {
    for (k, v) in members {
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
            (Type::Table, Value::Object(m)) => walk(name, &path, m, keys, other, package, problems),
            (Type::Tables, Value::Array(a)) => {
                for t in a {
                    if let Value::Object(m) = t {
                        walk(name, &path, m, keys, other, package, problems);
                        for r in
                            keys.iter().filter(|r| r.required && r.path.strip_prefix(&format!("{path}.")).is_some())
                        {
                            let leaf = &r.path[path.len() + 1..];
                            if !m.contains_key(leaf) {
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

fn text<'a>(m: &'a std::collections::BTreeMap<String, Value>, key: &str) -> Option<&'a str> {
    m.get(key).and_then(Value::as_str)
}

fn values_of_app(name: &str, m: &std::collections::BTreeMap<String, Value>, problems: &mut Vec<String>) {
    if let Some(id) = text(m, "id")
        && let Err(e) = app_id(id)
    {
        problems.push(format!("{name}: {e}"));
    }
    for mime in m.get("mime_types").map(Value::items).unwrap_or_default().iter().filter_map(Value::as_str) {
        let ok = mime.split_once('/').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty() && !b.contains('/'))
            && !mime.contains([';', ' ', '\n']);
        if !ok {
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
    for icon in m.get("icons").map(Value::items).unwrap_or_default().iter().filter_map(Value::as_str) {
        if !icon.to_ascii_lowercase().ends_with(".png") {
            problems.push(format!("{name}: `icons`: {icon:?} isn't a PNG file"));
        }
    }
    for c in m.get("categories").map(Value::items).unwrap_or_default().iter().filter_map(Value::as_str) {
        if c.is_empty() || c.contains([';', ' ']) {
            problems.push(format!("{name}: `categories`: {c:?} isn't a category (freedesktop's: `Utility`)"));
        }
    }
}

fn values_of_package(name: &str, m: &std::collections::BTreeMap<String, Value>, problems: &mut Vec<String>) {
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
    if let Some(Value::Object(a)) = m.get("android") {
        for k in ["module", "namespace", "min-sdk", "compile-sdk"] {
            if !a.contains_key(k) {
                problems.push(format!("{name}: [package.metadata.kompoz.android] has no `{k}`"));
            }
        }
        if let Some(ns) = text(a, "namespace")
            && !ns.split('.').all(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
        {
            problems.push(format!("{name}: `android.namespace` = {ns:?} isn't a Java package name"));
        }
        for artifact in a.get("maven").map(Value::items).unwrap_or_default().iter().filter_map(Value::as_str) {
            if artifact.split(':').count() != 3 || artifact.split(':').any(str::is_empty) {
                problems.push(format!("{name}: `android.maven`: {artifact:?} isn't `group:artifact:version`"));
            }
        }
    }
    if let Some(Value::Object(w)) = m.get("web")
        && !w.contains_key("module")
    {
        problems.push(format!("{name}: [package.metadata.kompoz.web] has no `module`"));
    }
    for s in m.get("system").map(Value::items).unwrap_or_default() {
        if let Some(v) = s.get("version").and_then(Value::as_str)
            && let Err(e) = VersionReq::parse(v)
        {
            problems.push(format!("{name}: a `system` entry's `version` = {v:?}: {e}"));
        }
        for p in s.get("platforms").map(Value::items).unwrap_or_default().iter().filter_map(Value::as_str) {
            if !PLATFORMS.contains(&p) {
                problems.push(format!("{name}: a `system` entry's platform {p:?}: one of {}", PLATFORMS.join(", ")));
            }
        }
    }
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
    fn an_apps_table_is_checked() {
        let ok = parse(
            r#"{"id":"com.example.notes","name":"Notes","icons":["icons/a.png"],"mime_types":["image/png",
            "x-scheme-handler/notes"],"opens":"uris","maintainer":"A B <a@b.c>","mpv":false}"#,
        )
        .unwrap();
        assert!(check("notes", &ok).is_empty(), "{:?}", check("notes", &ok));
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
