//! KompozR's file icons, a KompozR library (stage 20): what kind of file a MIME type, a name or a file's bytes are
//! ([`FileType`]) and its Material icon, in each of Material's themes — what a file manager's list shows beside a
//! name:
//!
//! ```text
//! Icon(FileType.ofMimeType(file.mimeType).outlinedIcon(), contentDescription = null)
//! Icon(FileType.ofFileName("Cargo.toml").filledIcon(), contentDescription = null)   // Code
//! Icon(FileType.Folder.roundedIcon(), contentDescription = null)
//! ```
//!
//! A type is read through kompoz-mime (its other names, its parameters aside: `application/x-zip-compressed` is an
//! archive, `text/plain; charset=utf-8` text); a name by kompoz-mime's table (its whole name where it is one known
//! so — `Makefile`, `Dockerfile` —, else its extension: `backup.tar.gz` an archive); a file by its name, else its
//! first bytes ([`FileType::of_file`]: a download without an extension still has its icon).
//!
//! The icons are the extended Material icons' ([`FileType::filled_icon`], [`outlined_icon`](FileType::outlined_icon),
//! [`rounded_icon`](FileType::rounded_icon), [`sharp_icon`](FileType::sharp_icon),
//! [`two_tone_icon`](FileType::two_tone_icon)): each theme a cargo feature, as the icons' are (the umbrella's
//! `icons-<theme>` feature gives this library's of the same theme), mirrored right to left where Material mirrors them
//! (Compose's `Icons.AutoMirrored`).

#![deny(unsafe_code)]

#[cfg(any(feature = "filled", feature = "outlined", feature = "rounded", feature = "sharp", feature = "two-tone"))]
mod icons;
// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

use kompoz_mime::{ANDROID_MIME_TYPE_DIR, MIME_TYPE_DIR, canonical_mime_type, guess_content_type_from_name};

/// What kind of file something is, as a file manager shows it: its icon's.
///
/// Kotlin: `FileType`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FileType {
    /// A folder (`inode/directory`, Android's `vnd.android.document/directory`).
    Folder,
    /// A picture (`image/*`, a camera's raw files, SVG).
    Image,
    /// A video (`video/*`).
    Video,
    /// A sound (`audio/*`, a playlist).
    Audio,
    /// A PDF document.
    Pdf,
    /// An archive (ZIP, tar, gzip, 7-Zip, RAR, a JAR, a Debian or RPM package…).
    Archive,
    /// Source code, markup and data a program reads (Rust, Kotlin, C, Python, shell scripts, HTML, JSON, XML,
    /// YAML, TOML, SQL…).
    Code,
    /// Plain text (a `.txt`, Markdown, a log).
    Text,
    /// A word processor's document (Word, OpenDocument text, RTF, Pages, PostScript).
    Document,
    /// A spreadsheet (Excel, OpenDocument spreadsheet, Numbers, CSV, TSV).
    Spreadsheet,
    /// A presentation (PowerPoint, OpenDocument presentation, Keynote).
    Presentation,
    /// An e-book (EPUB, Mobipocket, Kindle, FictionBook, DjVu, a comic book archive).
    Ebook,
    /// An Android app's package (APK).
    Apk,
    /// A font (TrueType, OpenType, WOFF, a collection).
    Font,
    /// A program or a library of one (ELF, Windows' `.exe`, `.dll` and `.msi`, Mach-O, an AppImage, a class file,
    /// WebAssembly).
    Executable,
    /// A disk's image (ISO, DMG, a virtual machine's disk).
    DiskImage,
    /// A calendar (iCalendar).
    Calendar,
    /// A contact (vCard).
    Contact,
    /// An email (`message/rfc822`).
    Email,
    /// Subtitles (SubRip, WebVTT, SSA).
    Subtitles,
    /// A database (SQLite, OpenDocument database).
    Database,
    /// A 3D model (`model/*`: glTF, OBJ, STL).
    Model,
    /// A key or certificate (PEM, PKCS #12, X.509, PGP, a KeePass database).
    Key,
    /// Anything else: bytes of no kind known.
    #[default]
    Unknown,
}

/// Types told by name before their top-level type is (an e-book `image/vnd.djvu` isn't a picture).
const BY_NAME: &[(&str, FileType)] = &[
    ("application/pdf", FileType::Pdf),
    ("application/x-pdf", FileType::Pdf),
    ("application/vnd.android.package-archive", FileType::Apk),
    ("image/vnd.djvu", FileType::Ebook),
    ("application/epub+zip", FileType::Ebook),
    ("application/x-mobipocket-ebook", FileType::Ebook),
    ("application/vnd.amazon.ebook", FileType::Ebook),
    ("application/vnd.amazon.mobi8-ebook", FileType::Ebook),
    ("application/x-fictionbook+xml", FileType::Ebook),
    ("application/vnd.comicbook-rar", FileType::Ebook),
    ("application/vnd.comicbook+zip", FileType::Ebook),
    ("text/calendar", FileType::Calendar),
    ("text/x-vcalendar", FileType::Calendar),
    ("text/vcard", FileType::Contact),
    ("text/x-vcard", FileType::Contact),
    ("message/rfc822", FileType::Email),
    ("application/x-subrip", FileType::Subtitles),
    ("text/vtt", FileType::Subtitles),
    ("text/x-ssa", FileType::Subtitles),
    ("audio/x-mpegurl", FileType::Audio),
    ("application/vnd.apple.mpegurl", FileType::Video),
    ("application/dash+xml", FileType::Video),
    ("application/vnd.rn-realmedia", FileType::Video),
    ("application/vnd.ms-fontobject", FileType::Font),
    // archives and packages
    ("application/zip", FileType::Archive),
    ("application/gzip", FileType::Archive),
    ("application/x-7z-compressed", FileType::Archive),
    ("application/vnd.rar", FileType::Archive),
    ("application/x-tar", FileType::Archive),
    ("application/x-bzip2", FileType::Archive),
    ("application/x-xz", FileType::Archive),
    ("application/zstd", FileType::Archive),
    ("application/x-lz4", FileType::Archive),
    ("application/x-lzip", FileType::Archive),
    ("application/x-lzma", FileType::Archive),
    ("application/x-compress", FileType::Archive),
    ("application/x-compressed-tar", FileType::Archive),
    ("application/x-bzip2-compressed-tar", FileType::Archive),
    ("application/x-xz-compressed-tar", FileType::Archive),
    ("application/x-zstd-compressed-tar", FileType::Archive),
    ("application/x-lzma-compressed-tar", FileType::Archive),
    ("application/x-lzip-compressed-tar", FileType::Archive),
    ("application/vnd.ms-cab-compressed", FileType::Archive),
    ("application/x-cpio", FileType::Archive),
    ("application/x-archive", FileType::Archive),
    ("application/x-lha", FileType::Archive),
    ("application/java-archive", FileType::Archive),
    ("application/x-xpinstall", FileType::Archive),
    ("application/vnd.debian.binary-package", FileType::Archive),
    ("application/x-rpm", FileType::Archive),
    ("application/vnd.google-earth.kmz", FileType::Archive),
    // disk images
    ("application/x-iso9660-image", FileType::DiskImage),
    ("application/x-apple-diskimage", FileType::DiskImage),
    ("application/x-raw-disk-image", FileType::DiskImage),
    ("application/x-vhd-disk", FileType::DiskImage),
    ("application/x-vhdx-disk", FileType::DiskImage),
    ("application/x-vmdk", FileType::DiskImage),
    ("application/x-virtualbox-vdi", FileType::DiskImage),
    ("application/x-cue", FileType::DiskImage),
    // programs
    ("application/x-executable", FileType::Executable),
    ("application/x-sharedlib", FileType::Executable),
    ("application/x-object", FileType::Executable),
    ("application/x-core", FileType::Executable),
    ("application/x-msdownload", FileType::Executable),
    ("application/x-msdos-program", FileType::Executable),
    ("application/x-msi", FileType::Executable),
    ("application/x-mach-binary", FileType::Executable),
    ("application/vnd.appimage", FileType::Executable),
    ("application/vnd.flatpak", FileType::Executable),
    ("application/vnd.flatpak.ref", FileType::Executable),
    ("application/java-vm", FileType::Executable),
    ("application/vnd.android.dex", FileType::Executable),
    ("application/wasm", FileType::Executable),
    // documents
    ("application/msword", FileType::Document),
    ("application/rtf", FileType::Document),
    ("application/vnd.apple.pages", FileType::Document),
    ("application/x-abiword", FileType::Document),
    ("application/vnd.wordperfect", FileType::Document),
    ("application/vnd.ms-works", FileType::Document),
    ("application/x-mspublisher", FileType::Document),
    ("application/x-ole-storage", FileType::Document),
    ("application/postscript", FileType::Document),
    ("application/vnd.oasis.opendocument.graphics", FileType::Document),
    ("application/vnd.oasis.opendocument.formula", FileType::Document),
    // spreadsheets, presentations
    ("text/csv", FileType::Spreadsheet),
    ("text/tab-separated-values", FileType::Spreadsheet),
    ("application/vnd.apple.numbers", FileType::Spreadsheet),
    ("application/vnd.apple.keynote", FileType::Presentation),
    // databases, keys
    ("application/vnd.sqlite3", FileType::Database),
    ("application/vnd.oasis.opendocument.database", FileType::Database),
    ("application/pkix-cert", FileType::Key),
    ("application/x-x509-ca-cert", FileType::Key),
    ("application/x-pem-file", FileType::Key),
    ("application/x-pkcs12", FileType::Key),
    ("application/pgp-signature", FileType::Key),
    ("application/pgp-encrypted", FileType::Key),
    ("application/x-keepass2", FileType::Key),
    // text that isn't code
    ("text/plain", FileType::Text),
    ("text/markdown", FileType::Text),
    ("text/mdx", FileType::Text),
    ("text/x-log", FileType::Text),
    ("text/x-rst", FileType::Text),
    ("text/x-gettext-translation", FileType::Text),
    // code and data a program reads
    ("application/json", FileType::Code),
    ("application/json5", FileType::Code),
    ("application/jsonl", FileType::Code),
    ("application/xml", FileType::Code),
    ("application/xhtml+xml", FileType::Code),
    ("application/xslt+xml", FileType::Code),
    ("application/yaml", FileType::Code),
    ("application/toml", FileType::Code),
    ("application/sql", FileType::Code),
    ("application/graphql", FileType::Code),
    ("application/x-shellscript", FileType::Code),
    ("application/x-csh", FileType::Code),
    ("application/x-perl", FileType::Code),
    ("application/x-php", FileType::Code),
    ("application/x-powershell", FileType::Code),
    ("application/x-ipynb+json", FileType::Code),
    ("application/x-latex", FileType::Code),
    ("application/manifest+json", FileType::Code),
    ("application/rss+xml", FileType::Code),
    ("application/gpx+xml", FileType::Code),
    ("application/xspf+xml", FileType::Audio),
    ("application/vnd.google-earth.kml+xml", FileType::Code),
];

impl FileType {
    /// The kind of a MIME type (`image/png`: [`Image`](FileType::Image); `application/zip`: an archive), its case,
    /// parameters and other names aside; [`Unknown`](FileType::Unknown) for none known (`application/octet-stream`).
    pub fn of_mime_type(mime_type: &str) -> FileType {
        let mime = canonical_mime_type(mime_type);
        if mime == MIME_TYPE_DIR || mime == ANDROID_MIME_TYPE_DIR {
            return FileType::Folder;
        }
        // (the table's names compared by their main names too: the desktop's database may name a type otherwise —
        // shared MIME info 2.4's `application/vnd.efi.iso` for `application/x-iso9660-image`)
        if let Some((_, t)) = BY_NAME.iter().find(|(m, _)| *m == mime).or_else(|| {
            kompoz_mime::uses_shared_mime_info()
                .then(|| BY_NAME.iter().find(|(m, _)| kompoz_mime::canonical_mime_type(m) == mime))
                .flatten()
        }) {
            return *t;
        }
        let (top, sub) = mime.split_once('/').unwrap_or((mime.as_str(), ""));
        let has = |part: &str| sub.contains(part);
        match top {
            "image" => FileType::Image,
            "video" => FileType::Video,
            "audio" => FileType::Audio,
            "font" => FileType::Font,
            "model" => FileType::Model,
            "text" if sub.starts_with("x-") || sub.starts_with("vnd.") => FileType::Code,
            "text" if matches!(sub, "html" | "css" | "javascript" | "rust" | "jsx" | "xml") => FileType::Code,
            "text" => FileType::Text,
            "application" if has("wordprocessingml") || has("ms-word") || has("opendocument.text") => {
                FileType::Document
            }
            "application" if has("spreadsheetml") || has("ms-excel") || has("opendocument.spreadsheet") => {
                FileType::Spreadsheet
            }
            "application" if has("presentationml") || has("ms-powerpoint") || has("opendocument.presentation") => {
                FileType::Presentation
            }
            "application" if sub.starts_with("x-font") || sub.starts_with("font-") => FileType::Font,
            "application" if sub.ends_with("+json") || sub.ends_with("+xml") => FileType::Code,
            _ => FileType::Unknown,
        }
    }

    /// The kind of a file by its name (kompoz-mime's [`guess_content_type_from_name`]: its whole name where it is
    /// known so, `Makefile`, else its extension); a path or a URL by its last segment;
    /// [`Unknown`](FileType::Unknown) where the name says nothing.
    pub fn of_file_name(name: &str) -> FileType {
        guess_content_type_from_name(name).map_or(FileType::Unknown, FileType::of_mime_type)
    }

    /// The kind of a file by its extension, without its dot (`"pdf"`).
    pub fn of_extension(extension: &str) -> FileType {
        kompoz_mime::MimeTypeMap::get_singleton()
            .get_mime_type_from_extension(extension)
            .map_or(FileType::Unknown, FileType::of_mime_type)
    }

    /// The kind of a file as a file manager knows it: a folder, else its type where it has one (a content URI's,
    /// as its provider said) and that type is known, else its name's.
    pub fn of(name: &str, mime_type: Option<&str>, is_directory: bool) -> FileType {
        if is_directory {
            return FileType::Folder;
        }
        match mime_type.map(FileType::of_mime_type) {
            Some(t) if t != FileType::Unknown => t,
            _ => FileType::of_file_name(name),
        }
    }

    /// The kind of the file at `path`: a folder, its name's, else its first bytes' (kompoz-mime's
    /// `guess_content_type_from_file`: a download without an extension). Reads the file: off the UI thread for many.
    pub fn of_file(path: impl AsRef<std::path::Path>) -> FileType {
        kompoz_mime::guess_content_type_from_file(path).map_or(FileType::Unknown, FileType::of_mime_type)
    }

    /// Every kind, in their order.
    pub fn entries() -> &'static [FileType] {
        use FileType::*;
        &[
            Folder,
            Image,
            Video,
            Audio,
            Pdf,
            Archive,
            Code,
            Text,
            Document,
            Spreadsheet,
            Presentation,
            Ebook,
            Apk,
            Font,
            Executable,
            DiskImage,
            Calendar,
            Contact,
            Email,
            Subtitles,
            Database,
            Model,
            Key,
            Unknown,
        ]
    }
}

#[cfg(test)]
mod tests;
