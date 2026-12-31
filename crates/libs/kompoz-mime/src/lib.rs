//! KompozR's MIME types, a KompozR library (stage 20): what kind of file a name or its bytes are, the same on every
//! platform — Android's `MimeTypeMap` (a type from an extension and back), `URLConnection`'s guesses (from a name,
//! from a file's first bytes), `Intent.normalizeMimeType` and `ClipDescription.compareMimeTypes`:
//!
//! ```text
//! val map = MimeTypeMap.getSingleton()
//! map.getMimeTypeFromExtension("pdf")              // "application/pdf"
//! map.getExtensionFromMimeType("image/jpeg")       // "jpg"
//! guessContentTypeFromName("Cargo.toml")           // "application/toml"
//! guessContentTypeFromFile("/sdcard/Download/x")   // "image/png", by its bytes where its name says nothing
//! compareMimeTypes("image/png", "image/*")         // true
//! ```
//!
//! The table is KompozR's own (Android's `MimeMap` with the freedesktop shared MIME database's names for the rest:
//! source code, archives, disk images, office documents, fonts, e-books), not the system's, so that a type is the same
//! on Android, the desktops and the web. A file's bytes are read for their magic numbers
//! ([`guess_content_type_from_bytes`]): images, sound, video, documents, archives (a ZIP told apart as an APK, a JAR,
//! an EPUB, an OpenDocument or an Office Open XML document), executables, fonts, databases, and text.
//!
//! (stage 21) On Linux the feature `shared-mime-info` makes the desktop's own database answer first, as its file
//! managers do: the shared MIME info of the XDG data directories (`$XDG_DATA_HOME/mime`, then each of
//! `$XDG_DATA_DIRS`' `mime`; each one's `mime.cache`, else its `globs2`, `magic`, `aliases` and `subclasses`), read
//! once, the way GLib's xdgmime and GIO read it — a name's type by its globs (literal names, then the longest
//! `*.ext` suffix, then the other patterns; the most weighted first; case-insensitive unless a glob says it is
//! case-sensitive), bytes' by the magic of the highest priority, a file's by its name where one type matches it, else
//! by its bytes deciding among them ([`guess_content_type_from_file`]), a type's other names and parents
//! ([`mime_type_parents`], [`is_mime_type_a`]) the database's. The table answers for what the database says nothing
//! of, and on the other platforms (and with the feature off) it alone: [`uses_shared_mime_info`] tells which.
//!
//! kompoz-filekit's `PlatformFile.mimeType` of a path is this table's; kompoz-file-icons draws a type's icon.

#![deny(unsafe_code)]

mod magic;
// (stage 21) The desktop's shared MIME database (Linux, the feature `shared-mime-info`); elsewhere none.
#[cfg(all(target_os = "linux", feature = "shared-mime-info"))]
mod shared;
#[cfg(not(all(target_os = "linux", feature = "shared-mime-info")))]
mod shared {
    /// No database: the platform has none, or the feature is off.
    pub(crate) enum Database {}

    impl Database {
        pub(crate) fn canonical(&self, _: &str) -> String {
            match *self {}
        }
        pub(crate) fn parents_of(&self, _: &str) -> Vec<String> {
            match *self {}
        }
        pub(crate) fn has_type(&self, _: &str) -> bool {
            match *self {}
        }
        pub(crate) fn by_extension(&self, _: &str) -> Option<&str> {
            match *self {}
        }
        pub(crate) fn extension_of(&self, _: &str) -> Option<&str> {
            match *self {}
        }
        pub(crate) fn type_of_name(&self, _: &str) -> Option<&str> {
            match *self {}
        }
        pub(crate) fn type_of_bytes(&self, _: &[u8]) -> Option<&str> {
            match *self {}
        }
        pub(crate) fn type_of_file(&self, _: &std::path::Path) -> Option<&str> {
            match *self {}
        }
    }

    pub(crate) fn system() -> Option<&'static Database> {
        None
    }
}
mod table;

/// The type a file's first bytes say (the more of them, the surer: [`SNIFF_LENGTH`] tell a ZIP's kind): where the
/// desktop's database is in use ([`uses_shared_mime_info`]), its magic of the highest priority that matches; else
/// (and where none does) the table's — an image, a sound, a video, a document, an archive (a ZIP told apart as an
/// APK, a JAR, an EPUB, an OpenDocument or an Office Open XML document), an executable, a font, a database, a script
/// by its `#!` line, an XML, HTML or SVG document, a calendar, a contact; `text/plain` for other text (UTF-8, or
/// UTF-16 with its byte order mark); none for bytes of no kind it knows.
pub fn guess_content_type_from_bytes(bytes: &[u8]) -> Option<&'static str> {
    if let Some(t) = shared::system().and_then(|db| db.type_of_bytes(bytes)) {
        return Some(t);
    }
    magic::guess_content_type_from_bytes(bytes)
}

/// A folder's type in the freedesktop shared MIME database (what file managers on Linux call a directory).
pub const MIME_TYPE_DIR: &str = "inode/directory";

/// A folder's type in Android's documents provider (`DocumentsContract.Document.MIME_TYPE_DIR`).
pub const ANDROID_MIME_TYPE_DIR: &str = "vnd.android.document/directory";

/// The type of bytes of no known kind.
pub const OCTET_STREAM: &str = "application/octet-stream";

/// How many of a file's first bytes [`guess_content_type_from_file`] reads for their magic numbers.
pub const SNIFF_LENGTH: usize = 16 * 1024;

/// The table of extensions and MIME types (Android's `android.webkit.MimeTypeMap`): one, the process's
/// ([`get_singleton`](MimeTypeMap::get_singleton)). Extensions are taken without their dot and whatever their case;
/// types whatever their case and parameters (`text/plain; charset=utf-8`), and by their other names
/// (`application/x-zip-compressed` is `application/zip`).
///
/// Kotlin: `MimeTypeMap`
#[derive(Debug, PartialEq, Eq)]
pub struct MimeTypeMap {
    _private: (),
}

static SINGLETON: MimeTypeMap = MimeTypeMap { _private: () };

impl MimeTypeMap {
    /// The table (Android's `MimeTypeMap.getSingleton()`).
    pub fn get_singleton() -> &'static MimeTypeMap {
        &SINGLETON
    }

    /// Whether the table has this type.
    pub fn has_mime_type(&self, mime_type: &str) -> bool {
        let mime = table_name(mime_type);
        table::BY_EXTENSION.iter().any(|(_, t)| *t == mime)
            || shared::system().is_some_and(|db| db.has_type(&canonical(mime_type)))
    }

    /// The type of files of this extension (`"pdf"`: `application/pdf`); none for one the table hasn't. Where the
    /// desktop's database is in use, its `*.<extension>` globs' most weighted type first.
    pub fn get_mime_type_from_extension(&self, extension: &str) -> Option<&'static str> {
        let e = extension.strip_prefix('.').unwrap_or(extension);
        if let Some(t) = shared::system().and_then(|db| db.by_extension(e)) {
            return Some(t);
        }
        let e = e.to_ascii_lowercase();
        table::BY_EXTENSION.binary_search_by(|(x, _)| (*x).cmp(e.as_str())).ok().map(|i| table::BY_EXTENSION[i].1)
    }

    /// Whether the table has this extension.
    pub fn has_extension(&self, extension: &str) -> bool {
        self.get_mime_type_from_extension(extension).is_some()
    }

    /// The extension files of this type are given (`image/jpeg`: `jpg`); none for a type the table hasn't.
    pub fn get_extension_from_mime_type(&self, mime_type: &str) -> Option<&'static str> {
        let mime = table_name(mime_type);
        if let Some((_, e)) = table::PREFERRED.iter().find(|(t, _)| *t == mime) {
            return Some(e);
        }
        table::BY_EXTENSION
            .iter()
            .find(|(_, t)| *t == mime)
            .map(|(e, _)| *e)
            .or_else(|| shared::system().and_then(|db| db.extension_of(&canonical(mime_type))))
    }

    /// The extension of a URL's or a path's file, as Android's `MimeTypeMap.getFileExtensionFromUrl`: its fragment
    /// and query left out, the text after the last dot of its last segment, empty where it has none or the name has
    /// characters a URL's file name doesn't (spaces: a URL's are `%20`).
    pub fn get_file_extension_from_url(url: &str) -> String {
        let url = url.split('#').next().unwrap_or("");
        let url = url.split('?').next().unwrap_or("");
        let name = url.rsplit('/').next().unwrap_or("");
        let ok =
            |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-' | '(' | ')' | '%' | '~' | '+' | '!');
        if name.is_empty() || !name.chars().all(ok) {
            return String::new();
        }
        match name.rfind('.') {
            Some(dot) => name[dot + 1..].to_string(),
            None => String::new(),
        }
    }
}

/// A type by its main name: lowercase, without its parameters (`text/xml`: `application/xml`) — the desktop's
/// database's name where it is in use, else the table's.
fn canonical(mime_type: &str) -> String {
    match shared::system() {
        Some(db) => db.canonical(mime_type),
        None => own_canonical(mime_type),
    }
}

/// A type as the table has it (its main name, then the table's).
fn table_name(mime_type: &str) -> String {
    own_canonical(&canonical(mime_type))
}

/// A type by the table's main name.
pub(crate) fn own_canonical(mime_type: &str) -> String {
    let mime = normalize_mime_type(mime_type);
    match table::ALIASES.iter().find(|(alias, _)| *alias == mime) {
        Some((_, name)) => name.to_string(),
        None => mime,
    }
}

/// A type as Android's `Intent.normalizeMimeType` makes it: lowercase, its parameters (`; charset=utf-8`) and
/// whitespace left out.
pub fn normalize_mime_type(mime_type: &str) -> String {
    mime_type.split(';').next().unwrap_or("").trim().to_ascii_lowercase()
}

/// The type the table has for a type's other name (`application/x-zip-compressed`: `application/zip`), normalized
/// ([`normalize_mime_type`]); the type itself, normalized, where it has no other. Where the desktop's database is in
/// use ([`uses_shared_mime_info`]), its other names (its `aliases`) first.
pub fn canonical_mime_type(mime_type: &str) -> String {
    canonical(mime_type)
}

/// Whether `concrete_type` is of `desired_type`, a type or a pattern (Android's
/// `ClipDescription.compareMimeTypes`: `image/*` any image, `*/*` anything), their case, parameters and other
/// names aside.
pub fn compare_mime_types(concrete_type: &str, desired_type: &str) -> bool {
    type_matches(&canonical(concrete_type), &canonical(desired_type))
}

/// Whether the type `concrete` is `desired`, a type or a pattern (both by their main names).
fn type_matches(concrete: &str, desired: &str) -> bool {
    let split = |t: &str| -> (String, String) {
        match t.split_once('/') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (t.to_string(), String::new()),
        }
    };
    let ((ct, cs), (dt, ds)) = (split(concrete), split(desired));
    (dt == "*" || dt == ct) && (ds == "*" || ds == cs)
}

/// (stage 21) The types `mime_type` (by its main name: [`canonical_mime_type`]) is directly a kind of: the
/// desktop's database's parents where it is in use (its `subclasses`: an SVG image a kind of `application/xml`),
/// then those the shared MIME info specification gives every type — a text (`text/...`) a kind of `text/plain`, any
/// other type with no parent but a folder and the like (`inode/...`) a kind of `application/octet-stream`.
/// `application/octet-stream` and the `inode/...` types have none but the database's.
///
/// Kotlin: `mimeTypeParents(mimeType: String): List<String>`
pub fn mime_type_parents(mime_type: &str) -> Vec<String> {
    match shared::system() {
        Some(db) => db.parents_of(mime_type),
        None => {
            let mut list = Vec::new();
            implicit_parents(&own_canonical(mime_type), &mut list);
            list
        }
    }
}

/// The specification's parents of every type, after `list` (the type's own): `text/plain` for a text, else
/// `application/octet-stream` for a type with none, but `inode/...`.
pub(crate) fn implicit_parents(mime: &str, list: &mut Vec<String>) {
    if mime.starts_with("text/") && mime != "text/plain" && !list.iter().any(|p| p == "text/plain") {
        list.push("text/plain".into());
    }
    if list.is_empty() && !mime.starts_with("inode/") && mime != OCTET_STREAM && mime.contains('/') {
        list.push(OCTET_STREAM.into());
    }
}

/// (stage 21) Whether `mime_type` is `supertype` or a kind of it, through its parents ([`mime_type_parents`]) and
/// theirs, as GIO's `g_content_type_is_a`: a C source is a text (`text/plain`), every file's type a kind of
/// `application/octet-stream`; both by their main names ([`canonical_mime_type`]). `supertype` may be a pattern
/// (`image/*`, `*/*`) as [`compare_mime_types`] takes one.
///
/// ```text
/// isMimeTypeA("text/x-csrc", "text/plain")          // true
/// isMimeTypeA("image/svg+xml", "application/xml")   // true where the desktop's database says so
/// ```
///
/// Kotlin: `isMimeTypeA(mimeType: String, supertype: String): Boolean`
pub fn is_mime_type_a(mime_type: &str, supertype: &str) -> bool {
    is_a_with(mime_type, supertype, &canonical, &mime_type_parents)
}

/// Whether `mime_type` is `supertype` or a kind of it, by `canonical`'s names and `parents`.
pub(crate) fn is_a_with(
    mime_type: &str,
    supertype: &str,
    canonical: &dyn Fn(&str) -> String,
    parents: &dyn Fn(&str) -> Vec<String>,
) -> bool {
    let desired = canonical(supertype);
    let mut seen: Vec<String> = Vec::new();
    let mut todo = vec![canonical(mime_type)];
    while let Some(t) = todo.pop() {
        if seen.contains(&t) {
            continue;
        }
        if type_matches(&t, &desired) {
            return true;
        }
        todo.extend(parents(&t));
        seen.push(t);
        // (a database whose parents go round, or too far)
        if seen.len() > 256 {
            break;
        }
    }
    false
}

/// (stage 21) Whether this library's answers follow the desktop's own MIME database: Linux's shared MIME info (the
/// XDG data directories' `mime` databases), with the feature `shared-mime-info` on and a database found. Where it
/// doesn't (the other platforms, the feature off, no database), and for what the database says nothing of, they are
/// KompozR's own table's, the same on every platform.
///
/// Kotlin: `usesSharedMimeInfo(): Boolean`
pub fn uses_shared_mime_info() -> bool {
    shared::system().is_some()
}

/// Files known by their whole name, not an extension: their types.
const NAMES: &[(&str, &str)] = &[
    ("makefile", "text/x-makefile"),
    ("gnumakefile", "text/x-makefile"),
    ("cmakelists.txt", "text/x-cmake"),
    ("dockerfile", "text/x-dockerfile"),
    ("containerfile", "text/x-dockerfile"),
    ("vagrantfile", "text/x-ruby"),
    ("gemfile", "text/x-ruby"),
    ("rakefile", "text/x-ruby"),
    ("podfile", "text/x-ruby"),
    ("build", "text/x-bazel"),
    ("workspace", "text/x-bazel"),
    ("pkgbuild", "application/x-shellscript"),
    ("apkbuild", "application/x-shellscript"),
    (".bashrc", "application/x-shellscript"),
    (".bash_profile", "application/x-shellscript"),
    (".profile", "application/x-shellscript"),
    (".zshrc", "application/x-shellscript"),
    (".gitignore", "text/plain"),
    (".gitattributes", "text/plain"),
    (".editorconfig", "text/plain"),
    ("readme", "text/plain"),
    ("license", "text/plain"),
    ("copying", "text/plain"),
    ("changelog", "text/plain"),
];

/// The type of a file by its name (Java's `URLConnection.guessContentTypeFromName`): its whole name where it is one
/// of those known so (`Makefile`, `Dockerfile`, `.bashrc`), else its extension's; none where neither says. A path
/// or a URL is taken by its last segment; a URL's query and fragment (`?dl=1`, `#t=30`) are not part of it, while a
/// plain name or path keeps every character (`Sinfonia #20.flac`, `what?.pdf`: both valid file names).
/// Where the desktop's database is in use ([`uses_shared_mime_info`]), its globs first: the likeliest type of
/// those its literal names, its longest `*.ext` suffix or its other patterns give (the most weighted, then the
/// longest pattern).
pub fn guess_content_type_from_name(name: &str) -> Option<&'static str> {
    let file = file_name_of(name);
    if let Some(t) = shared::system().and_then(|db| db.type_of_name(file)) {
        return Some(t);
    }
    own_type_of_file_name(file)
}

/// A name's file: a URL's or a path's last segment (a URL's query and fragment left out).
fn file_name_of(name: &str) -> &str {
    let name = if has_scheme(name) { name.split(['?', '#']).next().unwrap_or("") } else { name };
    name.rsplit(['/', '\\']).next().unwrap_or("")
}

/// The table's type of a file's name (its last segment).
pub(crate) fn own_type_of_file_name(file: &str) -> Option<&'static str> {
    let lower = file.to_ascii_lowercase();
    if let Some((_, t)) = NAMES.iter().find(|(n, _)| *n == lower) {
        return Some(t);
    }
    // (a name of a dot and no other, `.bashrc`, has no extension)
    let dot = lower.rfind('.').filter(|&i| i > 0)?;
    // (`archive.tar.gz` is a compressed tar, as the shared MIME database has it)
    for (double, t) in [
        (".tar.gz", "application/x-compressed-tar"),
        (".tar.bz2", "application/x-bzip2-compressed-tar"),
        (".tar.xz", "application/x-xz-compressed-tar"),
        (".tar.zst", "application/x-zstd-compressed-tar"),
        (".tar.lz", "application/x-lzip-compressed-tar"),
        (".tar.lzma", "application/x-lzma-compressed-tar"),
    ] {
        if lower.ends_with(double) && lower.len() > double.len() {
            return Some(t);
        }
    }
    MimeTypeMap::get_singleton().get_mime_type_from_extension(&lower[dot + 1..])
}

/// Whether `s` is a URL with an authority (`https://`, `content://`, `file:///`): a scheme (a letter, then letters,
/// digits, `+`, `-` or `.`, RFC 3986) and `://` — not a plain name or path, a Windows one's drive (`C:\`) included.
fn has_scheme(s: &str) -> bool {
    let Some(end) = s.find("://") else { return false };
    let scheme = &s.as_bytes()[..end];
    scheme.first().is_some_and(u8::is_ascii_alphabetic)
        && scheme.iter().all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

/// The type of the file at `path`: [`MIME_TYPE_DIR`] for a folder, its name's ([`guess_content_type_from_name`]),
/// else its first [`SNIFF_LENGTH`] bytes' ([`guess_content_type_from_bytes`]); none where it can't be read and its
/// name says nothing, or neither tells. Where the desktop's database is in use ([`uses_shared_mime_info`]) as GIO's
/// `g_content_type_guess` decides: a device's, a FIFO's and a socket's `inode/…` types; a name one glob type matches,
/// that type; else its bytes read — a magic of priority 80 or more wins, else the first of the name's types that is a
/// kind of the bytes' ([`is_mime_type_a`]: a text named `x.doc` where both a document and a text are named so), else
/// the first of the name's; a name of no type: the magic's, the table's by the name, by the bytes.
pub fn guess_content_type_from_file(path: impl AsRef<std::path::Path>) -> Option<&'static str> {
    let path = path.as_ref();
    if let Some(db) = shared::system() {
        return db.type_of_file(path);
    }
    if path.is_dir() {
        return Some(MIME_TYPE_DIR);
    }
    if let Some(t) = path.file_name().and_then(|n| n.to_str()).and_then(guess_content_type_from_name) {
        return Some(t);
    }
    use std::io::Read;
    let mut head = Vec::with_capacity(SNIFF_LENGTH);
    std::fs::File::open(path).ok()?.take(SNIFF_LENGTH as u64).read_to_end(&mut head).ok()?;
    guess_content_type_from_bytes(&head)
}

#[cfg(test)]
mod tests;
