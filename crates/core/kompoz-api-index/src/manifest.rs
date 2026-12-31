//! (stage 20) The manifest standard: what a package's `[package.metadata.kompoz]` may say, and what each key means
//! to the tools — one table, read by xtask (`cargo xtask manifests --check` holds the workspace's manifests and the
//! reference's pages to it) and by the `kompoz` tool (its packaging, `kompoz check`).
//!
//! Two kinds of package carry the table:
//! - **an app** (no `part`): its identity on every platform and what its packages say of it ([`APP`]: `id`, `name`,
//!   `icons`, `mime_types` …); its version is Cargo's (`[package] version`);
//! - **a KompozR package** (`part = "core" | "library" | "tool" | "umbrella"`: the framework's crates, an add-on
//!   library, a third party's library on top of KompozR, the umbrella `kompoz`): what it is, the core it works with, and what Cargo doesn't see of it — its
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
    /// `true`, `false`, or a table of the keys under it (`mpv = true`, `mpv = { codecs_left_out = ["hevc"] }`).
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
        "mpv.codecs_left_out",
        Type::Texts,
        "the codecs the libmpv its packages ship has neither a decoder nor an encoder of (`[\"hevc\", \"vvc\"]`, \
         patent licensing): each FFmpeg's name of a codec, its decoders and encoders (its own and the hardware ones) \
         left out of the build; the kompoz tool \
         ships the prebuilt package built so, and says which sets it offers",
    ),
    key("android", Type::Table, "what its Android package says beyond its libraries' (the app's own manifest's part)"),
    key("android.queries", Type::Table, "the other apps it sees on Android 11 and later (the manifest's `<queries>`)"),
    key(
        "android.queries.packages",
        Type::Texts,
        "the package names of the apps it opens or asks about (`com.example.gallery`: `<package android:name>` each; \
         `open_app` finds no app it doesn't name); never all of them (QUERY_ALL_PACKAGES)",
    ),
    key(
        "android.queries.intents",
        Type::Tables,
        "the intents whose apps it resolves or lists (`<intent>` each: an action, its data's scheme, host and type, \
         categories; `resolve_activity` and `query_intent_activities` see no app it doesn't ask about)",
    ),
    Key {
        path: "android.queries.intents.action",
        ty: Type::Text,
        required: true,
        doc: "the intent's action (`android.intent.action.VIEW`)",
    },
    key("android.queries.intents.scheme", Type::Text, "its data's URI scheme (`geo`, `https`, `mailto`)"),
    key("android.queries.intents.host", Type::Text, "its data's host (`maps.example.com`; with `scheme`)"),
    key("android.queries.intents.mime_type", Type::Text, "its data's MIME type (`image/*`, `text/plain`)"),
    key("android.queries.intents.categories", Type::Texts, "its categories (`android.intent.category.BROWSABLE`)"),
    key(
        "android.queries.providers",
        Type::Texts,
        "the authorities of the other apps' content providers it calls (`com.example.notes.provider`: `<provider \
         android:authorities>` each)",
    ),
    key(
        "linux",
        Type::Table,
        "what its Linux packages say beyond the keys above (the AppImage's update information, the D-Bus names the \
         bus starts it for, its privileged helpers)",
    ),
    key(
        "linux.appimage_update",
        Type::Text,
        "the AppImage's update information, the AppImage specification's (`gh-releases-zsync|owner|repo|latest|\
         notes-*-linux-x86_64.AppImage.zsync`, `zsync|https://…`, `pling-v1-zsync|id|file`): embedded in the \
         AppImage (its `.upd_info` section), its `.zsync` written beside it, so AppImageUpdate updates it; none and \
         `updates.github` given: that repository's releases' (`gh-releases-zsync|owner|repo|latest|<package>-*-linux-\
         <arch>.AppImage.zsync`)",
    ),
    key(
        "linux.privileged_helpers",
        Type::Tables,
        "(stage 21) each small program of the app's own its Linux packages install to run as root through polkit \
         (the privileged library's `run_privileged_helper`): the program at `<prefix>/libexec/<id>/<name>`, and a \
         polkit action `<id>.<name>` for it in `/usr/share/polkit-1/actions/<id>.policy` (`App::polkit_policy`)",
    ),
    Key {
        path: "linux.privileged_helpers.name",
        ty: Type::Text,
        required: true,
        doc: "the helper's name: its program's (a binary of the app's package of that name, or a file beside the \
              manifest) and its action's last part; lower-case letters, digits and `-`",
    },
    Key {
        path: "linux.privileged_helpers.message",
        ty: Type::Text,
        required: true,
        doc: "what the desktop's prompt says (polkit's `<message>`: `Authentication is required to change a file's \
              owner`)",
    },
    key(
        "linux.privileged_helpers.allow",
        Type::Text,
        "who may run it in the user's active session, polkit's `allow_active`: `auth_admin_keep` (default: an \
         administrator's password, kept a few minutes), `auth_admin`, `auth_self_keep`, `auth_self`, `yes`, `no`",
    ),
    key(
        "linux.dbus_services",
        Type::Texts,
        "the D-Bus names the app serves that the session bus starts it for (`[\"org.freedesktop.FileManager1\"]`: \
         the desktop's file manager, kompoz-file-manager-service): a service file each in its packages \
         (`share/dbus-1/services/<id>.<the name's last part>.service`, `Name=` the name, `Exec=` the app), so a \
         request to the name starts it where it isn't running; a bus name each (two parts or more, letters, digits, \
         `_` and `-`, no part starting with a digit, at most 255 bytes), each once",
    ),
    key(
        "updates",
        Type::Table,
        "where the app updates itself from (the updater library, `app_updates!()` at build time): its GitHub releases",
    ),
    key("updates.github", Type::Text, "the GitHub repository of its releases, `owner/repo` (required in `updates`)"),
    key("updates.prereleases", Type::Bool, "whether it also updates to pre-releases (default false)"),
    key(
        "updates.public_key",
        Type::Text,
        "signify's Ed25519 public key (its file's second line: `RWQ…`, base64 of `Ed`, the key number and the key): \
         a release's SHA256SUMS must be signed by it (SHA256SUMS.sig); none: SHA256SUMS unsigned",
    ),
];

/// A KompozR package's keys (the framework's, an add-on library's, a third party's library's).
pub const PACKAGE: &[Key] = &[
    Key {
        path: "part",
        ty: Type::Text,
        required: true,
        doc: "what it is: \"core\" (a crate of the core, released with it), \"library\" (an add-on), \"tool\", \
              \"umbrella\" (`kompoz`: the tested set's, its version the set's number)",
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
    if let Err(e) = codecs(&m.get("mpv").get("codecs_left_out").strings()) {
        problems.push(format!("{name}: {e}"));
    }
    if let Err(e) = query_packages(&m.get("android").get("queries").get("packages").strings()) {
        problems.push(format!("{name}: {e}"));
    }
    if let Err(e) = query_intents(m.get("android").get("queries").get("intents"), false) {
        problems.push(format!("{name}: {e}"));
    }
    if let Err(e) = query_providers(&m.get("android").get("queries").get("providers").strings()) {
        problems.push(format!("{name}: {e}"));
    }
    if let Some(info) = text(m.get("linux"), "appimage_update")
        && let Err(e) = appimage_update(info)
    {
        problems.push(format!("{name}: {e}"));
    }
    if let Err(e) = privileged_helpers(m.get("linux").get("privileged_helpers")) {
        problems.push(format!("{name}: {e}"));
    }
    if let Err(e) = dbus_services(&m.get("linux").get("dbus_services").strings()) {
        problems.push(format!("{name}: {e}"));
    }
    if let Err(e) = updates(m.get("updates")) {
        problems.push(format!("{name}: {e}"));
    }
}

/// polkit's answers an action's `allow_active` takes.
const POLKIT_ALLOW: &[&str] = &["auth_admin_keep", "auth_admin", "auth_self_keep", "auth_self", "yes", "no"];

/// (stage 21) `linux.privileged_helpers`' entries read and checked (their keys' types are [`check`]'s): each name
/// lower-case letters, digits and `-` (a program's name and an action id's part), once; `allow` one of polkit's.
fn privileged_helpers(entries: &Json) -> Result<Vec<PrivilegedHelper>, String> {
    let mut helpers: Vec<PrivilegedHelper> = Vec::new();
    for e in entries.as_array() {
        let (Some(name), Some(message)) = (e.get("name").as_str(), e.get("message").as_str()) else { continue };
        let first = name.chars().next();
        if !first.is_some_and(|c| c.is_ascii_lowercase())
            || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        {
            return Err(format!(
                "`linux.privileged_helpers`: the name {name:?} isn't a helper's (a lower-case letter, then lower-case \
                 letters, digits and -: chown-helper)"
            ));
        }
        if helpers.iter().any(|h| h.name == name) {
            return Err(format!("`linux.privileged_helpers`: {name:?} is named twice"));
        }
        let allow = e.get("allow").as_str().unwrap_or("auth_admin_keep");
        if !POLKIT_ALLOW.contains(&allow) {
            return Err(format!(
                "`linux.privileged_helpers`: {name:?}'s `allow` = {allow:?}: one of {}",
                POLKIT_ALLOW.join(", ")
            ));
        }
        helpers.push(PrivilegedHelper { name: name.into(), message: message.into(), allow: allow.into() });
    }
    Ok(helpers)
}

/// `updates`' values read and checked (its keys' types are [`check`]'s): none where the table has no `updates`.
/// `public_key` is checked as signify's key ([`signify_public_key`]) with the feature `crypto`: the builds that use
/// the key have it (the updater's, through kompoz-macros' `updates`; the kompoz tool's and the xtask's), the others
/// read the table without building the cryptography.
fn updates(table: &Json) -> Result<Option<Updates>, String> {
    if !matches!(table, Json::Object(_)) {
        return Ok(None);
    }
    let Some(github) = table.get("github").as_str() else {
        return Err(
            "[package.metadata.kompoz.updates] has no `github` (the repository of its releases: `owner/repo`)".into()
        );
    };
    github_repository(github)?;
    let public_key = table.get("public_key").as_str().map(String::from);
    #[cfg(feature = "crypto")]
    if let Some(key) = &public_key {
        signify_public_key(key)?;
    }
    Ok(Some(Updates {
        github: github.to_string(),
        prereleases: table.get("prereleases").as_bool().unwrap_or(false),
        public_key,
    }))
}

/// `android.queries.packages`' names: package names as Android takes them (two parts or more split by `.`, each a
/// letter, then letters, digits and `_`: `com.example.gallery`), each once.
fn query_packages(names: &[String]) -> Result<(), String> {
    for (i, p) in names.iter().enumerate() {
        let part = |s: &str| {
            s.starts_with(|c: char| c.is_ascii_alphabetic()) && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        };
        if !(p.contains('.') && p.split('.').all(part)) {
            return Err(format!(
                "`android.queries.packages`: {p:?} isn't a package name (two parts or more, letters, digits and _: \
                 com.example.gallery)"
            ));
        }
        if names[..i].contains(p) {
            return Err(format!("`android.queries.packages`: {p:?} is named twice"));
        }
    }
    Ok(())
}

/// (stage 21) `linux.dbus_services`' names: D-Bus well-known names (the D-Bus specification's: two elements or more
/// of letters, digits, `_` and `-`, none empty or starting with a digit, at most 255 bytes), each once.
pub fn dbus_services(names: &[String]) -> Result<(), String> {
    for (i, n) in names.iter().enumerate() {
        let element = |e: &str| {
            !e.is_empty()
                && !e.starts_with(|c: char| c.is_ascii_digit())
                && e.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        };
        if n.len() > 255 || !(n.contains('.') && n.split('.').all(element)) {
            return Err(format!(
                "`linux.dbus_services`: {n:?} isn't a D-Bus name (two parts or more, letters, digits, _ and -, no \
                 part starting with a digit, at most 255 bytes: org.freedesktop.FileManager1)"
            ));
        }
        if names[..i].contains(n) {
            return Err(format!("`linux.dbus_services`: {n:?} is named twice"));
        }
    }
    Ok(())
}

/// (stage 21) An intent `android.queries.intents` names: the other apps that take it are the ones the app sees
/// (`<queries>`' `<intent>`: an `<action>`, a `<category>` each, a `<data>` of the scheme, host and type given).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryIntent {
    pub action: String,
    pub scheme: Option<String>,
    pub host: Option<String>,
    pub mime_type: Option<String>,
    pub categories: Vec<String>,
}

/// An intent's action or category as Android names them: parts of letters, digits and `_` split by `.`
/// (`android.intent.action.VIEW`, `com.example.action.SYNC`).
fn is_intent_name(name: &str) -> bool {
    !name.is_empty()
        && name.split('.').all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'))
}

/// `android.queries.intents`' entries read and checked (none where there are none): each an action, then a scheme
/// (a URI's: a letter, then letters, digits, `+`, `-` and `.`), a host (letters, digits, `-` and `.`, `*.` first for
/// any subdomain; only with a scheme), a MIME type (`type/subtype`, `*` either), categories (as an action), each
/// intent once.
///
/// An entry without its action is an error where `whole` (reading the table), else left to [`check`]'s own
/// message of a required key.
fn query_intents(entries: &Json, whole: bool) -> Result<Vec<QueryIntent>, String> {
    let Json::Array(entries) = entries else { return Ok(Vec::new()) };
    let mut found: Vec<QueryIntent> = Vec::new();
    for e in entries {
        let text = |k: &str| e.get(k).as_str().map(String::from);
        let Some(action) = text("action") else {
            if !whole {
                continue;
            }
            return Err("an `android.queries.intents` entry has no `action` (`android.intent.action.VIEW`)".into());
        };
        let intent = QueryIntent {
            action,
            scheme: text("scheme"),
            host: text("host"),
            mime_type: text("mime_type"),
            categories: e.get("categories").strings(),
        };
        let bad = |what: &str, v: &str, form: &str| {
            Err(format!("`android.queries.intents`: {what} {v:?} isn't one ({form})"))
        };
        if !is_intent_name(&intent.action) {
            return bad(
                "the action",
                &intent.action,
                "parts of letters, digits and _ split by .: android.intent.action.VIEW",
            );
        }
        for c in &intent.categories {
            if !is_intent_name(c) {
                return bad("the category", c, "android.intent.category.BROWSABLE");
            }
        }
        if let Some(s) = &intent.scheme
            && !(s.starts_with(|c: char| c.is_ascii_alphabetic())
                && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
        {
            return bad("the scheme", s, "a URI's scheme: geo, https, mailto");
        }
        if let Some(h) = &intent.host {
            let rest = h.strip_prefix("*.").unwrap_or(h);
            if rest.is_empty() || !rest.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.')) {
                return bad("the host", h, "a host name: maps.example.com, *.example.com");
            }
            if intent.scheme.is_none() {
                return Err(format!(
                    "`android.queries.intents`: the host {h:?} without a `scheme` (Android takes a host only with one)"
                ));
            }
        }
        if let Some(t) = &intent.mime_type
            && !(t == "*"
                || (is_mime_type(t)
                    && t.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '/' | '*' | '+' | '-' | '.' | '_'))))
        {
            return bad("the MIME type", t, "type/subtype: image/*, text/plain");
        }
        if found.contains(&intent) {
            return Err(format!("`android.queries.intents`: the intent of {:?} is named twice", intent.action));
        }
        found.push(intent);
    }
    Ok(found)
}

/// `android.queries.providers`' authorities: parts of letters, digits, `_` and `-` split by `.`
/// (`com.example.notes.provider`), each once.
fn query_providers(authorities: &[String]) -> Result<(), String> {
    for (i, a) in authorities.iter().enumerate() {
        let part = |p: &str| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'));
        if !a.split('.').all(part) {
            return Err(format!(
                "`android.queries.providers`: {a:?} isn't a provider's authority (parts of letters, digits, _ and - \
                 split by .: com.example.notes.provider)"
            ));
        }
        if authorities[..i].contains(a) {
            return Err(format!("`android.queries.providers`: {a:?} is named twice"));
        }
    }
    Ok(())
}

/// (stage 21) The D-Bus service file a Linux package installs for one of `linux.dbus_services`' names: its file
/// name in `share/dbus-1/services/` (`<app id>.<the name's last part>.service`: the app's own, beside other apps'
/// for the same name) and its text, the bus starting `exec` for the name.
pub fn dbus_service_file(app_id: &str, name: &str, exec: &str) -> (String, String) {
    let last = name.rsplit('.').next().unwrap_or(name);
    (format!("{app_id}.{last}.service"), format!("[D-BUS Service]\nName={name}\nExec={exec}\n"))
}

/// `mpv.codecs_left_out`'s names: FFmpeg's codec names (lowercase letters, digits and `_`: `hevc`, `vvc`), each
/// once.
fn codecs(names: &[String]) -> Result<(), String> {
    for (i, d) in names.iter().enumerate() {
        if d.is_empty() || !d.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
            return Err(format!(
                "`mpv.codecs_left_out`: {d:?} isn't a codec's name as FFmpeg names codecs (`hevc`, `vvc`)"
            ));
        }
        if names[..i].contains(d) {
            return Err(format!("`mpv.codecs_left_out`: {d:?} is named twice"));
        }
    }
    Ok(())
}

/// The core release this crate is of (a crate of the core: its version is the core's, the workspace's): the `core`
/// a package without one is told to declare.
const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

fn values_of_package(name: &str, m: &Json, problems: &mut Vec<String>) {
    let part = text(m, "part").map(Part::parse);
    if let Some(Err(e)) = &part {
        problems.push(format!("{name}: {e}"));
    }
    match (part, text(m, "core")) {
        (Some(Ok(Part::Core)), Some(_)) => {
            problems.push(format!("{name}: a crate of the core has no `core` (its version is the core's)"));
        }
        (Some(Ok(Part::Umbrella)), Some(_)) => {
            problems.push(format!("{name}: the umbrella has no `core` (its dependencies are the set's core's crates)"));
        }
        (Some(Ok(Part::Library | Part::Tool)), None) => {
            problems.push(format!("{name}: no `core`: the core releases it works with (\"{CORE_VERSION}\")"));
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
    /// `mpv.codecs_left_out`: the codecs the shipped libmpv has no FFmpeg decoder or encoder of (none: every codec).
    pub mpv_codecs_left_out: Vec<String>,
    /// `android.queries.packages`: the other apps' packages it sees on Android 11 and later (its manifest's
    /// `<queries>`: [`App::android_manifest`]).
    pub android_query_packages: Vec<String>,
    /// (stage 21) `android.queries.intents`: the intents whose apps it sees (its manifest's `<queries>`' `<intent>`s).
    pub android_query_intents: Vec<QueryIntent>,
    /// (stage 21) `android.queries.providers`: the other apps' content providers it sees, by authority.
    pub android_query_providers: Vec<String>,
    /// `linux.appimage_update`: the AppImage's update information ([`appimage_update`]'s forms; none: the AppImage
    /// has none, and no `.zsync` is made).
    pub linux_appimage_update: Option<String>,
    /// `linux.privileged_helpers`: the programs its Linux packages install to run as root through polkit
    /// ([`App::polkit_policy`]).
    pub linux_privileged_helpers: Vec<PrivilegedHelper>,
    /// (stage 21) `linux.dbus_services`: the D-Bus names the session bus starts the app for ([`dbus_service_file`]
    /// each in its packages); none: it has no service file.
    pub linux_dbus_services: Vec<String>,
    /// `updates`: where the app updates itself from; none where the table has no `updates`.
    pub updates: Option<Updates>,
}

/// (stage 21) A `[[package.metadata.kompoz.linux.privileged_helpers]]` entry: a program of the app's run as root
/// through polkit (the privileged library's `run_privileged_helper`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivilegedHelper {
    /// Its name: its program's, installed at `<prefix>/libexec/<id>/<name>`, and its action's last part.
    pub name: String,
    /// What the desktop's prompt says.
    pub message: String,
    /// polkit's `allow_active` of its action (`auth_admin_keep` where the table says nothing).
    pub allow: String,
}

/// (stage 20) `[package.metadata.kompoz.updates]`: the releases an app updates itself from (the updater library;
/// `app_updates!()` reads it at build time).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Updates {
    /// `updates.github`: the GitHub repository of its releases, `owner/repo` ([`github_repository`]'s form).
    pub github: String,
    /// `updates.prereleases`: whether it also takes pre-releases (false where the table says nothing).
    pub prereleases: bool,
    /// `updates.public_key`: signify's Ed25519 public key ([`signify_public_key`]'s form) a release's SHA256SUMS
    /// must be signed by; none: SHA256SUMS is taken unsigned.
    pub public_key: Option<String>,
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
            mpv_codecs_left_out: table.get("mpv").get("codecs_left_out").strings(),
            android_query_packages: table.get("android").get("queries").get("packages").strings(),
            android_query_intents: query_intents(table.get("android").get("queries").get("intents"), true)
                .map_err(|e| format!("{name}: {e}"))?,
            android_query_providers: table.get("android").get("queries").get("providers").strings(),
            linux_appimage_update: table.get("linux").get("appimage_update").as_str().map(String::from),
            linux_privileged_helpers: privileged_helpers(table.get("linux").get("privileged_helpers"))
                .map_err(|e| format!("{name}: {e}"))?,
            linux_dbus_services: table.get("linux").get("dbus_services").strings(),
            updates: updates(table.get("updates")).map_err(|e| format!("{name}: {e}"))?,
        };
        if let Some(id) = &app.id {
            app_id(id).map_err(|e| format!("{name}: {e}"))?;
        }
        if let Some(mime) = app.mime_types.iter().find(|m| !is_mime_type(m)) {
            return Err(format!("{name}: `mime_types`: {mime:?} isn't a MIME type (`type/subtype`)"));
        }
        codecs(&app.mpv_codecs_left_out).map_err(|e| format!("{name}: {e}"))?;
        query_packages(&app.android_query_packages).map_err(|e| format!("{name}: {e}"))?;
        query_providers(&app.android_query_providers).map_err(|e| format!("{name}: {e}"))?;
        if let Some(info) = &app.linux_appimage_update {
            appimage_update(info).map_err(|e| format!("{name}: {e}"))?;
        }
        dbus_services(&app.linux_dbus_services).map_err(|e| format!("{name}: {e}"))?;
        Ok(app)
    }

    /// (stage 20) The AppImage's update information for the package `package` (Cargo's name) of the arch `arch`
    /// (`x86_64`, `aarch64`): `linux.appimage_update` where given, else derived from `updates.github` — its
    /// releases' `.zsync` of the same arch,
    /// `gh-releases-zsync|<owner>|<repo>|latest|<package>-*-linux-<arch>.AppImage.zsync` (`latest-all` where
    /// `updates.prereleases`: the newest release, a pre-release too, as the app's own updater takes) — so
    /// AppImageUpdate updates its AppImage from the releases the app updates itself from; none where it has neither.
    pub fn appimage_update(&self, package: &str, arch: &str) -> Option<String> {
        if let Some(info) = &self.linux_appimage_update {
            return Some(info.clone());
        }
        let updates = self.updates.as_ref()?;
        let (owner, repo) = updates.github.split_once('/')?;
        let release = if updates.prereleases { "latest-all" } else { "latest" };
        Some(format!("gh-releases-zsync|{owner}|{repo}|{release}|{package}-*-linux-{arch}.AppImage.zsync"))
    }

    /// (stage 21) The polkit action id of the app's helper `name`: the app's id in lower case (`_` as `-`, polkit's
    /// ids' characters) and the helper's name, `<id>.<name>` — what the privileged library's `helper_action_id`
    /// says at run time.
    pub fn polkit_action_id(id: &str, name: &str) -> String {
        format!("{}.{name}", id.to_ascii_lowercase().replace('_', "-"))
    }

    /// (stage 21) The polkit policy file its Linux packages install as `/usr/share/polkit-1/actions/<id>.policy`
    /// (where `prefix` is `/usr`; `<prefix>/share/polkit-1/actions` otherwise, which polkit reads only where the
    /// system's is a link to it): an action of each of `linux.privileged_helpers`, `pkexec` running the program
    /// `<prefix>/libexec/<id>/<name>` (`org.freedesktop.policykit.exec.path`) and the desktop's prompt saying its
    /// message; an administrator's password asked outside the active session. None where it names no helper or
    /// has no id.
    pub fn polkit_policy(&self, prefix: &str) -> Option<String> {
        let id = self.id.as_deref()?;
        self.polkit_policy_in(&format!("{}/libexec/{id}", prefix.trim_end_matches('/')))
    }

    /// (stage 21) [`App::polkit_policy`] of the helpers' programs in the folder `dir`: `<dir>/<name>` each — a
    /// distribution's own place where it isn't `<prefix>/libexec/<id>` (Arch Linux, which has no libexec:
    /// `/usr/lib/<id>`, as the kompoz tool's AUR package installs them; the privileged library's `helper_path`
    /// finds either).
    pub fn polkit_policy_in(&self, dir: &str) -> Option<String> {
        let id = self.id.as_deref()?;
        if self.linux_privileged_helpers.is_empty() {
            return None;
        }
        let escaped =
            |t: &str| t.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;");
        let vendor = self.developer.clone().or_else(|| self.name.clone()).unwrap_or_else(|| id.to_string());
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE policyconfig PUBLIC \"-//freedesktop//DTD polkit \
             Policy Configuration 1.0//EN\"\n  \"http://www.freedesktop.org/software/polkit/policyconfig-1.dtd\">\n\
             <!-- Made from [package.metadata.kompoz.linux] of the app's Cargo.toml. -->\n<policyconfig>\n",
        );
        xml.push_str(&format!("  <vendor>{}</vendor>\n", escaped(&vendor)));
        let dir = escaped(dir.trim_end_matches('/'));
        for h in &self.linux_privileged_helpers {
            // (the id and the name are checked as the table was read: nothing in them to escape)
            xml.push_str(&format!(
                "  <action id=\"{}\">\n    <message>{}</message>\n    <defaults>\n      \
                 <allow_any>auth_admin</allow_any>\n      <allow_inactive>auth_admin</allow_inactive>\n      \
                 <allow_active>{}</allow_active>\n    </defaults>\n    <annotate \
                 key=\"org.freedesktop.policykit.exec.path\">{dir}/{}</annotate>\n  </action>\n",
                App::polkit_action_id(id, &h.name),
                escaped(&h.message),
                h.allow,
                h.name,
            ));
        }
        xml.push_str("</policyconfig>\n");
        Some(xml)
    }

    /// (stage 20) The app's own part of its Android manifest that its table says (`android.*`), merged into the
    /// manifest its package is built with (the kompoz tool's builds with Gradle and without it, KompozR's showcase):
    /// `<queries>` with a `<package>` of each of `android.queries.packages`, (stage 21) an `<intent>` of each of
    /// `android.queries.intents` (its `<action>`, a `<category>` each, a `<data>` of its scheme, host and type) and a
    /// `<provider>` of each of `android.queries.providers`. None where the table says nothing of it.
    pub fn android_manifest(&self) -> Option<String> {
        if self.android_query_packages.is_empty()
            && self.android_query_intents.is_empty()
            && self.android_query_providers.is_empty()
        {
            return None;
        }
        let mut xml = String::from(
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- Made from [package.metadata.kompoz.android] of the \
             app's Cargo.toml. -->\n<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">\n    \
             <queries>\n",
        );
        // (the values are checked as the table was read — names, schemes, hosts, types: nothing in them to escape)
        for p in &self.android_query_packages {
            xml.push_str(&format!("        <package android:name=\"{p}\" />\n"));
        }
        for i in &self.android_query_intents {
            xml.push_str("        <intent>\n");
            xml.push_str(&format!("            <action android:name=\"{}\" />\n", i.action));
            for c in &i.categories {
                xml.push_str(&format!("            <category android:name=\"{c}\" />\n"));
            }
            let mut data = String::new();
            for (attribute, value) in [("scheme", &i.scheme), ("host", &i.host), ("mimeType", &i.mime_type)] {
                if let Some(v) = value {
                    data.push_str(&format!(" android:{attribute}=\"{v}\""));
                }
            }
            if !data.is_empty() {
                xml.push_str(&format!("            <data{data} />\n"));
            }
            xml.push_str("        </intent>\n");
        }
        for a in &self.android_query_providers {
            xml.push_str(&format!("        <provider android:authorities=\"{a}\" />\n"));
        }
        xml.push_str("    </queries>\n</manifest>\n");
        Some(xml)
    }
}

/// (stage 20) `linux.appimage_update`'s value: AppImage update information as the AppImage specification has it
/// (what an AppImage's `.upd_info` section holds, which AppImageUpdate and the AppImage launchers read), one of
/// - `gh-releases-zsync|<owner>|<repo>|<release>|<file>`: the `.zsync` file `<file>` (`*` any text, as the next
///   versions' names differ) of a GitHub repository's release `<release>` (`latest`, or a tag's name);
/// - `zsync|<URL>`: the `.zsync` file at an `http://` or `https://` URL;
/// - `pling-v1-zsync|<product id>|<file>`: the `.zsync` file `<file>` of a Pling (OpenDesktop) product.
///
/// Printable ASCII without spaces, at most 1023 bytes (the AppImage runtime's 1024-byte section, with its NUL).
pub fn appimage_update(info: &str) -> Result<(), String> {
    let bad = |why: &str| {
        Err(format!(
            "`linux.appimage_update` = {info:?}: {why} (AppImage update information: \
             `gh-releases-zsync|<owner>|<repo>|<release>|<file>.zsync`, `zsync|<https URL>` or \
             `pling-v1-zsync|<product id>|<file>.zsync`)"
        ))
    };
    if info.is_empty() || !info.bytes().all(|b| b.is_ascii_graphic()) {
        return bad("printable ASCII without spaces");
    }
    if info.len() > 1023 {
        return bad("longer than the AppImage's 1023 bytes");
    }
    let fields: Vec<&str> = info.split('|').collect();
    let zsync_file = |file: &str| file.len() > ".zsync".len() && file.ends_with(".zsync") && !file.contains('/');
    match fields[0] {
        "gh-releases-zsync" => {
            let [_, owner, repo, release, file] = fields[..] else {
                return bad("gh-releases-zsync has five fields split by `|`");
            };
            if !github_owner(owner) {
                return bad("the owner isn't a GitHub user's or organization's name");
            }
            if !github_repo(repo) {
                return bad("the repository isn't a GitHub repository's name");
            }
            if release.is_empty() {
                return bad("no release (`latest`, or a tag's name)");
            }
            if !zsync_file(file) {
                return bad("the file isn't a `.zsync` file's name");
            }
        }
        "zsync" => {
            let [_, url] = fields[..] else { return bad("zsync has two fields split by `|`") };
            let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"));
            if !rest.is_some_and(|r| r.split('/').next().is_some_and(|host| !host.is_empty())) {
                return bad("the URL isn't an http:// or https:// one");
            }
        }
        "pling-v1-zsync" => {
            let [_, product, file] = fields[..] else { return bad("pling-v1-zsync has three fields split by `|`") };
            if product.is_empty() || !product.chars().all(|c| c.is_ascii_digit()) {
                return bad("the product id isn't a number");
            }
            if !zsync_file(file) {
                return bad("the file isn't a `.zsync` file's name");
            }
        }
        _ => return bad("an unknown transport"),
    }
    Ok(())
}

/// A GitHub user's or organization's name: letters, digits and `-`, not first.
fn github_owner(owner: &str) -> bool {
    !owner.is_empty() && !owner.starts_with('-') && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// A GitHub repository's name: letters, digits, `-`, `_` and `.`, neither `.` nor `..`.
fn github_repo(repo: &str) -> bool {
    !repo.is_empty()
        && !matches!(repo, "." | "..")
        && repo.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// (stage 20) `updates.github`'s value: a GitHub repository, `owner/repo` (`kasimtmc/Raf`) by GitHub's names.
pub fn github_repository(repository: &str) -> Result<(), String> {
    match repository.split_once('/') {
        Some((owner, repo)) if github_owner(owner) && github_repo(repo) => Ok(()),
        _ => Err(format!(
            "`updates.github` = {repository:?} isn't a GitHub repository (`owner/repo`: the owner's letters, digits \
             and -, the repository's also _ and .)"
        )),
    }
}

/// (stage 20) `updates.public_key`'s value: signify's Ed25519 public key as its key file's second line has it
/// (`signify -G`'s, `kompoz keys generate`'s): the standard base64 of 42 bytes — `Ed` (the algorithm), the 8-byte
/// key number a signature names, the 32-byte key — in 56 characters; read as the updater reads it
/// (kompoz-crypto's signify), its key a point of the curve. With the feature `crypto`.
#[cfg(feature = "crypto")]
pub fn signify_public_key(key: &str) -> Result<(), String> {
    let bad = |why: &str| {
        Err(format!(
            "`updates.public_key` = {key:?}: {why} (signify's Ed25519 public key: its key file's second line, 56 \
             characters of base64 starting `RWQ`)"
        ))
    };
    if key.contains("untrusted comment") || key.contains('\n') {
        return bad("the key's line alone, without the file's comment line");
    }
    let Some(bytes) = kompoz_crypto::base64::decode(key) else { return bad("not base64") };
    if bytes.len() != 42 {
        return bad(&format!("{} bytes, not a public key's 42", bytes.len()));
    }
    if &bytes[..2] != b"Ed" {
        return bad("not an Ed25519 key (its bytes start `Ed`)");
    }
    match kompoz_crypto::signify::PublicKey::parse(key) {
        Ok(_) => Ok(()),
        Err(e) => bad(&format!("not an Ed25519 key that verifies ({e})")),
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
    use kompoz_crypto::base64::encode;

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
            "mpv.codecs_left_out",
            "android",
            "android.queries",
            "android.queries.packages",
            "android.queries.intents",
            "android.queries.intents.action",
            "android.queries.intents.scheme",
            "android.queries.intents.host",
            "android.queries.intents.mime_type",
            "android.queries.intents.categories",
            "android.queries.providers",
            "linux",
            "linux.appimage_update",
            "linux.privileged_helpers",
            "linux.privileged_helpers.name",
            "linux.privileged_helpers.message",
            "linux.privileged_helpers.allow",
            "linux.dbus_services",
            "updates",
            "updates.github",
            "updates.prereleases",
            "updates.public_key",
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
        // `mpv` as a table: libmpv shipped, built without the codecs it names.
        let table = parse(r#"{"mpv":{"codecs_left_out":["hevc","vvc"]}}"#).unwrap();
        let app = App::read("notes", &table).unwrap();
        assert_eq!((app.mpv, app.mpv_codecs_left_out), (Some(true), vec!["hevc".to_string(), "vvc".into()]));
        let app = App::read("notes", &parse(r#"{"mpv":true}"#).unwrap()).unwrap();
        assert_eq!((app.mpv, app.mpv_codecs_left_out.len()), (Some(true), 0));
        for bad in [
            r#"{"id":"notes"}"#,
            r#"{"opens":"all"}"#,
            r#"{"mime_types":["png"]}"#,
            r#"{"mpv":{"codecs_left_out":["HEVC"]}}"#,
            r#"{"mpv":{"codecs_left_out":["hevc","hevc"]}}"#,
            r#"{"android":{"queries":{"packages":["sergi"]}}}"#,
            r#"{"android":{"queries":{"packages":["com.plyg.sergi","com.plyg.sergi"]}}}"#,
            r#"{"android":{"queries":{"intents":[{"scheme":"geo"}]}}}"#,
            r#"{"android":{"queries":{"intents":[{"action":"VIEW now"}]}}}"#,
            r#"{"android":{"queries":{"intents":[{"action":"a.V","host":"x.org"}]}}}"#,
            r#"{"android":{"queries":{"intents":[{"action":"a.V","mime_type":"png"}]}}}"#,
            r#"{"android":{"queries":{"intents":[{"action":"a.V","scheme":"1geo"}]}}}"#,
            r#"{"android":{"queries":{"intents":[{"action":"a.V"},{"action":"a.V"}]}}}"#,
            r#"{"android":{"queries":{"providers":["com.x/provider"]}}}"#,
            r#"{"android":{"queries":{"providers":["com.x","com.x"]}}}"#,
            r#"{"linux":{"appimage_update":"gh-releases-zsync|kasimtmc|Raf|latest"}}"#,
        ] {
            assert!(App::read("notes", &parse(bad).unwrap()).unwrap_err().starts_with("notes: "), "{bad}");
        }
    }

    #[test]
    fn an_apps_dbus_services_are_bus_names_with_service_files() {
        let table =
            parse(r#"{"id":"dev.kompozr.Raf","linux":{"dbus_services":["org.freedesktop.FileManager1"]}}"#).unwrap();
        let app = App::read("raf", &table).unwrap();
        assert_eq!(app.linux_dbus_services, ["org.freedesktop.FileManager1"]);
        assert!(check("raf", &table).is_empty());
        assert!(App::read("raf", &Json::Null).unwrap().linux_dbus_services.is_empty());
        assert_eq!(
            dbus_service_file("dev.kompozr.Raf", "org.freedesktop.FileManager1", "/usr/bin/raf"),
            (
                "dev.kompozr.Raf.FileManager1.service".to_string(),
                "[D-BUS Service]\nName=org.freedesktop.FileManager1\nExec=/usr/bin/raf\n".to_string()
            )
        );
        for good in ["org.freedesktop.FileManager1", "com.example.my-app_2.Service", "a.b"] {
            assert_eq!(dbus_services(&[good.to_string()]), Ok(()), "{good}");
        }
        for bad in ["FileManager1", "org..x", "org.1x", "org.free desktop.x", ".org.x", "org.x."] {
            let e = dbus_services(&[bad.to_string()]).unwrap_err();
            assert!(e.contains("isn't a D-Bus name"), "{bad}: {e}");
        }
        assert!(dbus_services(&[format!("org.{}", "x".repeat(260))]).is_err());
        let twice = ["a.b".to_string(), "a.b".to_string()];
        assert!(dbus_services(&twice).unwrap_err().contains("named twice"));
        let p = check("raf", &parse(r#"{"linux":{"dbus_services":["FileManager1"]}}"#).unwrap()).join("\n");
        assert!(p.contains("raf: `linux.dbus_services`: \"FileManager1\" isn't a D-Bus name"), "{p}");
        let p = check("raf", &parse(r#"{"linux":{"dbus_services":"org.x.Y"}}"#).unwrap()).join("\n");
        assert!(p.contains("`linux.dbus_services`"), "{p}");
        assert!(App::read("raf", &parse(r#"{"linux":{"dbus_services":["x"]}}"#).unwrap()).is_err());
    }

    #[test]
    fn an_apps_appimage_update_information_is_the_specifications() {
        let info = "gh-releases-zsync|kasimtmc|Raf|latest|raf-*-linux-x86_64.AppImage.zsync";
        let table = parse(&format!(r#"{{"linux":{{"appimage_update":"{info}"}}}}"#)).unwrap();
        assert!(check("raf", &table).is_empty(), "{:?}", check("raf", &table));
        assert_eq!(App::read("raf", &table).unwrap().linux_appimage_update.as_deref(), Some(info));
        assert_eq!(App::read("raf", &Json::Null).unwrap().linux_appimage_update, None);
        for good in [
            info,
            "gh-releases-zsync|kasimtmc|KompozR|v0.5.0|showcase-0.5.0-linux-x86_64.AppImage.zsync",
            "gh-releases-zsync|some-org|my_app.rs|latest-pre|My*App*.zsync",
            "zsync|https://example.com/notes/latest/Notes-x86_64.AppImage.zsync",
            "zsync|http://example.com/notes.zsync?job=build",
            "pling-v1-zsync|1234567|notes-*-x86_64.AppImage.zsync",
        ] {
            assert_eq!(appimage_update(good), Ok(()), "{good}");
        }
        for (bad, why) in [
            ("", "printable ASCII"),
            ("gh-releases-zsync|kasimtmc|Raf|latest|raf *.zsync", "printable ASCII"),
            ("gh-releases-zsync|kasimtmc|Raf|latest", "five fields"),
            ("gh-releases-zsync|kasimtmc|Raf|latest|raf.zsync|x", "five fields"),
            ("gh-releases-zsync||Raf|latest|raf.zsync", "the owner"),
            ("gh-releases-zsync|kasim_tmc|Raf|latest|raf.zsync", "the owner"),
            ("gh-releases-zsync|kasimtmc|..|latest|raf.zsync", "the repository"),
            ("gh-releases-zsync|kasimtmc|Raf||raf.zsync", "no release"),
            ("gh-releases-zsync|kasimtmc|Raf|latest|raf-*.AppImage", "`.zsync` file"),
            ("gh-releases-zsync|kasimtmc|Raf|latest|dir/raf.zsync", "`.zsync` file"),
            ("zsync|ftp://example.com/raf.zsync", "http://"),
            ("zsync|https://", "http://"),
            ("zsync|https://example.com/a.zsync|b", "two fields"),
            ("pling-v1-zsync|raf|raf.zsync", "product id"),
            ("pling-v1-zsync|123|raf", "`.zsync` file"),
            ("bintray-zsync|a|b|c|d", "unknown transport"),
        ] {
            let e = appimage_update(bad).unwrap_err();
            assert!(e.starts_with("`linux.appimage_update` = ") && e.contains(why), "{bad}: {e}");
        }
        let long = format!("zsync|https://example.com/{}.zsync", "a".repeat(1000));
        assert!(appimage_update(&long).unwrap_err().contains("1023 bytes"));
        // `check` says it too, and that a `linux` key it doesn't know is a typo.
        let p = check("raf", &parse(r#"{"linux":{"appimage_update":"zsync|raf.zsync"}}"#).unwrap()).join("\n");
        assert!(p.contains("raf: `linux.appimage_update` = \"zsync|raf.zsync\": the URL"), "{p}");
        let p = check("raf", &parse(r#"{"linux":{"appimage-update":"zsync|https://a.b/c"}}"#).unwrap()).join("\n");
        assert!(p.contains("(`linux.appimage_update`?)"), "{p}");
        let p = check("raf", &parse(r#"{"linux":{"appimage_update":["x"]}}"#).unwrap()).join("\n");
        assert!(p.contains("`linux.appimage_update` is an array, not a text"), "{p}");
    }

    /// signify's public key of a key pair made for these tests (`RWQ…`: `Ed`, the key number, the key).
    const KEY: &str = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";

    #[test]
    fn an_apps_updates_are_read_and_checked() {
        let table =
            parse(&format!(r#"{{"updates":{{"github":"kasimtmc/Raf","prereleases":true,"public_key":"{KEY}"}}}}"#))
                .unwrap();
        assert!(check("raf", &table).is_empty(), "{:?}", check("raf", &table));
        let app = App::read("raf", &table).unwrap();
        let want = Updates { github: "kasimtmc/Raf".into(), prereleases: true, public_key: Some(KEY.into()) };
        assert_eq!(app.updates.as_ref(), Some(&want));
        // Only `github` given: no pre-releases, SHA256SUMS unsigned.
        let app = App::read("raf", &parse(r#"{"updates":{"github":"some-org/my_app.rs"}}"#).unwrap()).unwrap();
        let want = Updates { github: "some-org/my_app.rs".into(), prereleases: false, public_key: None };
        assert_eq!(app.updates, Some(want));
        assert_eq!(App::read("raf", &Json::Null).unwrap().updates, None);
        // What a table can get wrong: check says each, App::read refuses the values.
        for (bad, want) in [
            (r#"{"updates":{}}"#.to_string(), "[package.metadata.kompoz.updates] has no `github`"),
            (r#"{"updates":{"prereleases":true}}"#.into(), "has no `github`"),
            (r#"{"updates":{"github":"Raf"}}"#.into(), "`updates.github` = \"Raf\" isn't a GitHub repository"),
            (r#"{"updates":{"github":"kasimtmc/Raf/releases"}}"#.into(), "isn't a GitHub repository"),
            (r#"{"updates":{"github":"-kasim/Raf"}}"#.into(), "isn't a GitHub repository"),
            (r#"{"updates":{"github":"kasimtmc/.."}}"#.into(), "isn't a GitHub repository"),
            (r#"{"updates":{"github":"https://github.com/kasimtmc/Raf"}}"#.into(), "isn't a GitHub repository"),
            (r#"{"updates":{"github":"a/b","public_key":"RWQ"}}"#.into(), "`updates.public_key` = \"RWQ\": not base64"),
        ] {
            let table = parse(&bad).unwrap();
            let p = check("raf", &table).join("\n");
            assert!(p.contains(want), "{bad}: {p}");
            let e = App::read("raf", &table).unwrap_err();
            assert!(e.starts_with("raf: ") && e.contains(want), "{bad}: {e}");
        }
        // The keys' types, and a typo.
        let p = check(
            "raf",
            &parse(r#"{"updates":{"github":"a/b","prereleases":"yes","public-key":"x","publickey":1}}"#).unwrap(),
        )
        .join("\n");
        for want in [
            "`updates.prereleases` is a text, not true or false",
            "`updates.public-key` isn't an app's key of [package.metadata.kompoz] (`updates.public_key`?)",
            "`updates.publickey` isn't an app's key of [package.metadata.kompoz] (`updates.public_key`?)",
        ] {
            assert!(p.contains(want), "{want} in:\n{p}");
        }
        let p = check("raf", &parse(r#"{"updates":"kasimtmc/Raf"}"#).unwrap()).join("\n");
        assert!(p.contains("`updates` is a text, not a table"), "{p}");
        // A KompozR package has none.
        let p = check("kompoz-x", &parse(r#"{"part":"library","core":"0.5","updates":{}}"#).unwrap()).join("\n");
        assert!(p.contains("`updates` is an app's key: a package with `part` hasn't it"), "{p}");
    }

    #[test]
    fn a_public_key_is_signifys() {
        assert_eq!(signify_public_key(KEY), Ok(()));
        // (`Ed`, a key number and 32 bytes of 0xff: no point of the curve)
        let ones = encode(&[b"Ed".as_slice(), &[0xff; 40]].concat());
        for (bad, why) in [
            ("", "0 bytes"),
            (&KEY[..52], "39 bytes"),
            (&format!("{KEY}AAAA"), "45 bytes"),
            (&KEY[1..], "not base64"),
            (&format!("{} ", &KEY[..55]), "not base64"),
            (&KEY.replace('Q', "-"), "not base64"),
            (&KEY.replace('R', "_"), "not base64"),
            (&format!("untrusted comment: signify public key\n{KEY}"), "without the file's comment line"),
            (&format!("{KEY}\n"), "without the file's comment line"),
            // a signature's 74 bytes, a secret key's 104
            (&encode(&[b"Ed".as_slice(), &[1; 72]].concat()), "74 bytes"),
            (&encode(&[b"Ed".as_slice(), &[0; 102]].concat()), "104 bytes"),
            // another algorithm
            (&encode(&[b"BK".as_slice(), &[7; 40]].concat()), "not an Ed25519 key"),
            (&ones, "not an Ed25519 key that verifies"),
        ] {
            let e = signify_public_key(bad).unwrap_err();
            assert!(e.starts_with("`updates.public_key` = ") && e.contains(why), "{bad:?}: {e}");
        }
    }

    #[test]
    fn the_appimage_update_information_is_derived_from_updates() {
        let read = |json: &str| App::read("raf", &parse(json).unwrap()).unwrap();
        let app = read(r#"{"updates":{"github":"kasimtmc/Raf"}}"#);
        let derived = app.appimage_update("raf", "x86_64").unwrap();
        assert_eq!(derived, "gh-releases-zsync|kasimtmc|Raf|latest|raf-*-linux-x86_64.AppImage.zsync");
        assert_eq!(appimage_update(&derived), Ok(()));
        // Of the package's arch: another arch's AppImage doesn't update from it.
        assert_eq!(
            app.appimage_update("raf", "aarch64").as_deref(),
            Some("gh-releases-zsync|kasimtmc|Raf|latest|raf-*-linux-aarch64.AppImage.zsync")
        );
        // Pre-releases taken: the newest release of all.
        let app = read(r#"{"updates":{"github":"some-org/my_app.rs","prereleases":true}}"#);
        let derived = app.appimage_update("my-app", "x86_64").unwrap();
        assert_eq!(derived, "gh-releases-zsync|some-org|my_app.rs|latest-all|my-app-*-linux-x86_64.AppImage.zsync");
        assert_eq!(appimage_update(&derived), Ok(()));
        // Given, it is the app's own.
        let app =
            read(r#"{"updates":{"github":"kasimtmc/Raf"},"linux":{"appimage_update":"zsync|https://a.b/c.zsync"}}"#);
        assert_eq!(app.appimage_update("raf", "x86_64").as_deref(), Some("zsync|https://a.b/c.zsync"));
        // Neither: none (no update information, no `.zsync`).
        assert_eq!(read("{}").appimage_update("raf", "x86_64"), None);
    }

    #[test]
    fn an_apps_privileged_helpers_make_its_polkit_policy() {
        let table = parse(
            r#"{"id":"com.plyg.my_raf","developer":"Plyg & co","linux":{"privileged_helpers":[
                {"name":"chown-helper","message":"Change a file's <owner>"},
                {"name":"mount2","message":"Mount a disk","allow":"auth_self"}]}}"#,
        )
        .unwrap();
        assert!(check("raf", &table).is_empty(), "{:?}", check("raf", &table));
        let app = App::read("raf", &table).unwrap();
        assert_eq!(app.linux_privileged_helpers.len(), 2);
        assert_eq!(app.linux_privileged_helpers[0].allow, "auth_admin_keep");
        assert_eq!(App::polkit_action_id("com.plyg.my_raf", "mount2"), "com.plyg.my-raf.mount2");
        let xml = app.polkit_policy("/usr/").unwrap();
        let parsed = crate::xml::parse(&xml).unwrap();
        let vendor = parsed.elements().find(|e| e.name == "vendor").unwrap();
        assert_eq!(vendor.text(), "Plyg & co");
        let actions: Vec<_> = parsed.elements().filter(|e| e.name == "action").collect();
        let ids: Vec<&str> = actions.iter().filter_map(|a| a.attribute("id")).collect();
        assert_eq!(ids, ["com.plyg.my-raf.chown-helper", "com.plyg.my-raf.mount2"]);
        let child = |a: &crate::xml::Element, name: &str| a.elements().find(|e| e.name == name).unwrap().text();
        assert_eq!(child(actions[0], "message"), "Change a file's <owner>");
        assert_eq!(child(actions[0], "annotate"), "/usr/libexec/com.plyg.my_raf/chown-helper");
        let defaults = actions[1].elements().find(|e| e.name == "defaults").unwrap();
        assert_eq!(child(defaults, "allow_active"), "auth_self");
        assert_eq!(child(defaults, "allow_any"), "auth_admin");
        // (Arch's place: the same actions, the programs in the folder given)
        let arch = app.polkit_policy_in("/usr/lib/com.plyg.my_raf/").unwrap();
        assert_eq!(arch, xml.replace("/usr/libexec/com.plyg.my_raf/", "/usr/lib/com.plyg.my_raf/"));
        // Nothing named, nothing made.
        assert_eq!(App::read("raf", &parse(r#"{"id":"a.b.c"}"#).unwrap()).unwrap().polkit_policy("/usr"), None);
        assert_eq!(App::read("raf", &parse(r#"{"id":"a.b.c"}"#).unwrap()).unwrap().polkit_policy_in("/x"), None);
        // What the table can get wrong.
        for (bad, why) in [
            (r#"[{"name":"Chown","message":"m"}]"#, "isn't a helper's"),
            (r#"[{"name":"a","message":"m"},{"name":"a","message":"n"}]"#, "named twice"),
            (r#"[{"name":"a","message":"m","allow":"always"}]"#, "one of auth_admin_keep"),
        ] {
            let t = parse(&format!(r#"{{"linux":{{"privileged_helpers":{bad}}}}}"#)).unwrap();
            let p = check("raf", &t).join("\n");
            assert!(p.contains(why), "{bad}: {p}");
            assert!(App::read("raf", &t).unwrap_err().contains(why));
        }
        let t = parse(r#"{"linux":{"privileged_helpers":[{"name":"a"}]}}"#).unwrap();
        assert!(check("raf", &t).join("\n").contains("entry has no `message`"), "{:?}", check("raf", &t));
    }

    #[test]
    fn an_apps_android_queries_make_its_manifests_part() {
        let table = parse(r#"{"android":{"queries":{"packages":["com.plyg.sergi","com.android.settings"]}}}"#).unwrap();
        assert!(check("raf", &table).is_empty(), "{:?}", check("raf", &table));
        let app = App::read("raf", &table).unwrap();
        assert_eq!(app.android_query_packages, ["com.plyg.sergi", "com.android.settings"]);
        let xml = app.android_manifest().unwrap();
        assert_eq!(
            xml,
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- Made from [package.metadata.kompoz.android] of the \
             app's Cargo.toml. -->\n<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">\n    \
             <queries>\n        <package android:name=\"com.plyg.sergi\" />\n        <package \
             android:name=\"com.android.settings\" />\n    </queries>\n</manifest>\n"
        );
        // It parses as the manifest it is.
        let parsed = crate::xml::parse(&xml).unwrap();
        let queries = parsed.elements().find(|e| e.name == "queries").unwrap();
        let names: Vec<&str> = queries.elements().filter_map(|e| e.attribute("android:name")).collect();
        assert_eq!(names, ["com.plyg.sergi", "com.android.settings"]);
        // Nothing said, nothing made.
        assert_eq!(App::read("raf", &parse(r#"{"android":{}}"#).unwrap()).unwrap().android_manifest(), None);
        assert_eq!(App::default().android_manifest(), None);
        // What the table can get wrong.
        let bad = parse(
            r#"{"android":{"module":"android","queries":{"package":["a.b"],"packages":["com.x","Sergi","com.x"]}}}"#,
        )
        .unwrap();
        let p = check("raf", &bad).join("\n");
        for want in [
            "`android.module` is a package's key: an app hasn't it",
            "`android.queries.package` isn't an app's key of [package.metadata.kompoz] (`android.queries.packages`?)",
            "\"Sergi\" isn't a package name",
        ] {
            assert!(p.contains(want), "{want} in:\n{p}");
        }
        let p = check("raf", &parse(r#"{"android":{"queries":{"packages":["com.x","com.x"]}}}"#).unwrap()).join("\n");
        assert!(p.contains("\"com.x\" is named twice"), "{p}");
        let p = check("raf", &parse(r#"{"android":{"queries":["com.x"]}}"#).unwrap()).join("\n");
        assert!(p.contains("`android.queries` is an array, not a table"), "{p}");
    }

    #[test]
    fn an_apps_queried_intents_and_providers_make_its_manifests_part() {
        let table = parse(
            r#"{"android":{"queries":{"intents":[
                {"action":"android.intent.action.VIEW","scheme":"geo"},
                {"action":"android.intent.action.SEND","mime_type":"text/plain"},
                {"action":"android.intent.action.VIEW","scheme":"https","host":"*.example.com",
                 "categories":["android.intent.category.BROWSABLE"]},
                {"action":"android.settings.SETTINGS"}],
                "providers":["com.example.notes.provider"]}}}"#,
        )
        .unwrap();
        assert!(check("raf", &table).is_empty(), "{:?}", check("raf", &table));
        let app = App::read("raf", &table).unwrap();
        assert_eq!(app.android_query_intents.len(), 4);
        assert_eq!(app.android_query_intents[2].host.as_deref(), Some("*.example.com"));
        assert_eq!(app.android_query_providers, ["com.example.notes.provider"]);
        let xml = app.android_manifest().unwrap();
        assert_eq!(
            xml,
            "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!-- Made from [package.metadata.kompoz.android] of the \
             app's Cargo.toml. -->\n<manifest xmlns:android=\"http://schemas.android.com/apk/res/android\">\n    \
             <queries>\n\
             \x20       <intent>\n\
             \x20           <action android:name=\"android.intent.action.VIEW\" />\n\
             \x20           <data android:scheme=\"geo\" />\n\
             \x20       </intent>\n\
             \x20       <intent>\n\
             \x20           <action android:name=\"android.intent.action.SEND\" />\n\
             \x20           <data android:mimeType=\"text/plain\" />\n\
             \x20       </intent>\n\
             \x20       <intent>\n\
             \x20           <action android:name=\"android.intent.action.VIEW\" />\n\
             \x20           <category android:name=\"android.intent.category.BROWSABLE\" />\n\
             \x20           <data android:scheme=\"https\" android:host=\"*.example.com\" />\n\
             \x20       </intent>\n\
             \x20       <intent>\n\
             \x20           <action android:name=\"android.settings.SETTINGS\" />\n\
             \x20       </intent>\n\
             \x20       <provider android:authorities=\"com.example.notes.provider\" />\n    \
             </queries>\n</manifest>\n"
        );
        let parsed = crate::xml::parse(&xml).unwrap();
        let queries = parsed.elements().find(|e| e.name == "queries").unwrap();
        let kinds: Vec<&str> = queries.elements().map(|e| e.name.as_str()).collect();
        assert_eq!(kinds, ["intent", "intent", "intent", "intent", "provider"]);
        // What the table can get wrong.
        let bad = parse(
            r#"{"android":{"queries":{"intents":[{"scheme":"geo","mime":"x/y"},{"action":"a.V","host":"x.org"},
                {"action":"a.V","mime_type":"text plain"},{"action":"a b"}],"providers":["com.x","com.x"]}}}"#,
        )
        .unwrap();
        let p = check("raf", &bad).join("\n");
        for want in [
            "a `android.queries.intents` entry has no `action`",
            "`android.queries.intents.mime` isn't an app's key of [package.metadata.kompoz]",
            "`android.queries.providers`: \"com.x\" is named twice",
        ] {
            assert!(p.contains(want), "{want} in:\n{p}");
        }
        for (bad, why) in [
            (r#"[{"action":"a.V","host":"x.org"}]"#, "without a `scheme`"),
            (r#"[{"action":"a.V","mime_type":"text plain"}]"#, "the MIME type \"text plain\" isn't one"),
            (r#"[{"action":"a b"}]"#, "the action \"a b\" isn't one"),
            (r#"[{"action":"a.V","categories":["c..d"]}]"#, "the category \"c..d\" isn't one"),
            (r#"[{"action":"a.V","scheme":"geo"},{"action":"a.V","scheme":"geo"}]"#, "is named twice"),
        ] {
            let e = query_intents(&parse(bad).unwrap(), true).unwrap_err();
            assert!(e.contains(why), "{bad}: {e}");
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
        let table = parse(r#"{"id":"com.example.notes","mpv":{"codecs_left_out":["hevc","vvc"]}}"#).unwrap();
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
        let bad = parse(r#"{"mpv":{"codecs_left_out":"hevc","codec":["vvc"]}}"#).unwrap();
        let p = check("notes", &bad).join("\n");
        for want in ["`mpv.codecs_left_out` is a text, not an array of texts", "`mpv.codec` isn't an app's key"] {
            assert!(p.contains(want), "{want} in:\n{p}");
        }
        let p = check("notes", &parse(r#"{"mpv":"yes"}"#).unwrap()).join("\n");
        assert!(p.contains("`mpv` is a text, not true, false or a table"), "{p}");
        let p = check("notes", &parse(r#"{"mpv":{"codecs_left_out":["h.265"]}}"#).unwrap()).join("\n");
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
        let no_core = format!("no `core`: the core releases it works with (\"{}\")", env!("CARGO_PKG_VERSION"));
        assert!(VersionReq::parse(CORE_VERSION).is_ok(), "{CORE_VERSION}");
        for want in [
            no_core.as_str(),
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
