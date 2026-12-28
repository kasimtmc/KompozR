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
//! kompoz-filekit's `PlatformFile.mimeType` of a path is this table's; kompoz-file-icons draws a type's icon.

#![deny(unsafe_code)]

mod magic;
mod table;

pub use magic::guess_content_type_from_bytes;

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
        let mime = canonical(mime_type);
        table::BY_EXTENSION.iter().any(|(_, t)| *t == mime)
    }

    /// The type of files of this extension (`"pdf"`: `application/pdf`); none for one the table hasn't.
    pub fn get_mime_type_from_extension(&self, extension: &str) -> Option<&'static str> {
        let e = extension.strip_prefix('.').unwrap_or(extension).to_ascii_lowercase();
        table::BY_EXTENSION.binary_search_by(|(x, _)| (*x).cmp(e.as_str())).ok().map(|i| table::BY_EXTENSION[i].1)
    }

    /// Whether the table has this extension.
    pub fn has_extension(&self, extension: &str) -> bool {
        self.get_mime_type_from_extension(extension).is_some()
    }

    /// The extension files of this type are given (`image/jpeg`: `jpg`); none for a type the table hasn't.
    pub fn get_extension_from_mime_type(&self, mime_type: &str) -> Option<&'static str> {
        let mime = canonical(mime_type);
        if let Some((_, e)) = table::PREFERRED.iter().find(|(t, _)| *t == mime) {
            return Some(e);
        }
        table::BY_EXTENSION.iter().find(|(_, t)| *t == mime).map(|(e, _)| *e)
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

/// A type as the table has it: lowercase, without its parameters, by its main name (`text/xml`: `application/xml`).
fn canonical(mime_type: &str) -> String {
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
/// ([`normalize_mime_type`]); the type itself, normalized, where it has no other.
pub fn canonical_mime_type(mime_type: &str) -> String {
    canonical(mime_type)
}

/// Whether `concrete_type` is of `desired_type`, a type or a pattern (Android's
/// `ClipDescription.compareMimeTypes`: `image/*` any image, `*/*` anything), their case, parameters and other
/// names aside.
pub fn compare_mime_types(concrete_type: &str, desired_type: &str) -> bool {
    let (concrete, desired) = (canonical(concrete_type), canonical(desired_type));
    let split = |t: &str| -> (String, String) {
        match t.split_once('/') {
            Some((a, b)) => (a.to_string(), b.to_string()),
            None => (t.to_string(), String::new()),
        }
    };
    let ((ct, cs), (dt, ds)) = (split(&concrete), split(&desired));
    (dt == "*" || dt == ct) && (ds == "*" || ds == cs)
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
pub fn guess_content_type_from_name(name: &str) -> Option<&'static str> {
    let name = if has_scheme(name) { name.split(['?', '#']).next().unwrap_or("") } else { name };
    let file = name.rsplit(['/', '\\']).next().unwrap_or("");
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
/// name says nothing, or neither tells.
pub fn guess_content_type_from_file(path: impl AsRef<std::path::Path>) -> Option<&'static str> {
    let path = path.as_ref();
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
