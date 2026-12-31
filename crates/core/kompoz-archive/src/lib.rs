//! KompozR's archives: zip, tar, gzip, xz and Zstandard read, listed like a folder and unpacked, and archives made
//! from files and folders; each format a feature of its own, so a program builds only the formats it reads or
//! writes (nobody builds what they didn't add).
//!
//! | feature | what it adds |
//! |---|---|
//! | `zip` | [`zip::ZipReader`]: a zip's entries from its central directory (zip64 too), stored or deflated ones read with their CRC-32 checked, each entry's Unix mode and symbolic link where the zip was made on Unix (Info-ZIP's, bsdtar's and 7-Zip's way: the mode in the external attributes' upper half); read from the file as needed, never loaded whole |
//! | `tar` | [`tar::TarReader`] and [`tar::TarStream`]: POSIX ustar (its name and prefix fields), GNU's long names and links (`././@LongLink`), GNU's base-256 sizes, pax extended headers' `path`, `linkpath`, `size` and `mtime`; a stream read as it comes |
//! | `gz` | [`gzip`]: RFC 1952's members (one or several, as `gzip -d` reads them), each one's CRC-32 and length checked, decoded in memory or as a stream ([`gzip::GzDecoder`]) |
//! | `xz` | [`xz`]: the .xz container (its streams, blocks, index and checks: CRC-32, CRC-64, SHA-256) KompozR's own, LZMA2 and the BCJ and delta filters lzma-rust2's (pure Rust); the dictionary limited |
//! | `zst` | [`zstd`]: Zstandard (RFC 8878), KompozR's own decoder (and encoder); the window limited |
//! | `write` | the writers of the formats on: [`create`] (an archive of files and folders), the encoders ([`gzip::GzEncoder`], [`xz::XzEncoder`], [`zstd::ZstdEncoder`]), and [`write`]'s reproducible package writers of the kompoz tool |
//!
//! With `zip` or `tar` on, [`Archive`] opens any of them by its first bytes (`.zip`, `.tar`, `.tar.gz`, `.tar.xz`,
//! `.tar.zst`, and a single `.gz`, `.xz` or `.zst` file as an archive of one file), lists it like a folder
//! ([`Archive::list`]: each folder's entries, with their sizes, modes, times and links; the folders an archive
//! implies but doesn't list among them), reads one file of it, and unpacks one entry, a selection or all of it
//! ([`Archive::extract`]) as a file manager does: its [`ops::Progress`] told, cancelled when asked, an entry's error
//! answered retry / skip / abort, a name taken answered replace / skip / keep both / merge, each file written under
//! a hidden part name and renamed when whole. [`create`] makes a zip, a tar or a `.tar.gz` / `.tar.xz` / `.tar.zst`
//! of files and folders the same way, the archive taking the first free name ("name (2).zip") where its own was
//! taken meanwhile; each entry's mode and time go with it, a link as a link (in a zip too: Info-ZIP's way).
//! [`Format::is_available`] says which formats this build reads, [`Format::can_create`] which it writes.
//!
//! # Paths, and what is refused
//!
//! An archive comes from elsewhere (a download, an app's update), so every entry's path is checked when the archive
//! is opened, and an archive with one that could leave the folder it is unpacked into is refused
//! ([`Error::UnsafePath`]): an absolute path (`/etc/passwd`, `\x`, `C:x`), a `..` component, a backslash (a
//! separator on Windows, so `..\x` can't hide in a name), a NUL. A path is kept `/`-separated and relative, without
//! `.` components, empty ones or a trailing `/` (a tar's `./bin/app` is `bin/app`; the folder `./` itself is no
//! entry).
//!
//! Unpacking keeps everything under the target folder:
//!
//! - A symbolic link's target must be relative, its `..` components only at its start and no more of them than the
//!   link's own folder is deep where it is unpacked (`lib/a -> ../share/a`, never `../../x` from `lib/`, `/usr/x`
//!   or `b/../../x`): every `..` is then taken from a real folder of the target, so no chain of links leads out of
//!   it. The links are made last, after every file, so nothing is written through one (on Windows, where the user
//!   may make links: Developer Mode, or an administrator; else unpacking one fails).
//! - Nothing is written under a link or a file: an entry whose folder is a link or a file of the archive, or a link
//!   already in the target, is refused; a file is created anew, never opened through an existing link.
//! - A hard link (tar) must name a file the archive had before it, and becomes a copy of that file.
//! - Device files and FIFOs are refused; so is one path twice (but for folders).
//! - Modes keep their permission bits (`0o777`): setuid, setgid and sticky bits are dropped.
//!
//! # Zip bombs
//!
//! Sizes are checked as entries are read: a zip entry inflating past its declared size, a stream past the limit its
//! caller gives, a tar entry past the archive's end are refused ([`Error::TooLarge`], [`Error::Malformed`]); a zip
//! whose entries share their data (the overlapping "non-recursive" bomb) is refused when opened. [`Limits`] bound
//! what [`Archive`] takes on: the bytes all its entries unpack to (declared and decoded), how many entries it has,
//! and the memory a zstd window or an xz dictionary may ask for. Archives inside archives are never opened by
//! themselves.

use std::fmt;

#[cfg(any(feature = "zip", feature = "tar"))]
mod archive;
#[cfg(all(feature = "write", any(feature = "zip", feature = "tar")))]
mod create;
#[cfg(any(feature = "zip", feature = "gz"))]
mod deflate;
#[cfg(any(feature = "zip", feature = "tar"))]
mod extract;
mod format;
#[cfg(feature = "gz")]
pub mod gzip;
pub mod ops;
#[cfg(feature = "tar")]
pub mod tar;
#[cfg(test)]
mod testdata;
#[cfg(all(feature = "write", any(feature = "zip", feature = "tar")))]
pub mod write;
#[cfg(feature = "xz")]
pub mod xz;
#[cfg(feature = "zip")]
pub mod zip;
#[cfg(feature = "zst")]
pub mod zstd;

#[cfg(any(feature = "zip", feature = "tar"))]
pub use archive::{Archive, ExtractOptions, Limits};
#[cfg(all(feature = "write", any(feature = "zip", feature = "tar")))]
pub use create::{CreateOptions, create};
pub use format::Format;

/// Why an archive couldn't be read or unpacked.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum Error {
    /// Not an archive of its kind, or a damaged one: what is wrong.
    Malformed(String),
    /// What this reader doesn't read: an encrypted zip entry, a compression method other than deflate, a split
    /// zip, a GNU sparse file.
    Unsupported(String),
    /// An entry whose path or link target could leave the folder it is unpacked into, a device file, or a path
    /// that two entries have.
    UnsafePath(String),
    /// An entry or a stream past its size or limit.
    TooLarge(String),
    /// A file that couldn't be read or written.
    Io(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (Error::Malformed(m) | Error::Unsupported(m) | Error::UnsafePath(m) | Error::TooLarge(m) | Error::Io(m)) =
            self;
        f.write_str(m)
    }
}

impl std::error::Error for Error {}

impl From<Error> for String {
    fn from(e: Error) -> String {
        e.to_string()
    }
}

impl Error {
    #[cfg(any(feature = "zip", feature = "tar"))]
    /// The same error, its message after `context: ` (the archive's file).
    pub(crate) fn within(self, context: &str) -> Error {
        let with = |m: String| format!("{context}: {m}");
        match self {
            Error::Malformed(m) => Error::Malformed(with(m)),
            Error::Unsupported(m) => Error::Unsupported(with(m)),
            Error::UnsafePath(m) => Error::UnsafePath(with(m)),
            Error::TooLarge(m) => Error::TooLarge(with(m)),
            Error::Io(m) => Error::Io(with(m)),
        }
    }
}

/// The [`Error`] an I/O error is: the one a decoding stream ([`zstd::ZstdDecoder`], [`xz::XzDecoder`],
/// [`gzip::GzDecoder`]) carried in it, else [`Error::Io`].
pub fn from_io(e: std::io::Error) -> Error {
    match e.get_ref().and_then(|inner| inner.downcast_ref::<Error>()) {
        Some(inner) => inner.clone(),
        None => Error::Io(e.to_string()),
    }
}

#[cfg(any(feature = "zip", feature = "tar", feature = "gz", feature = "xz"))]
/// An I/O error carrying `e` (what [`from_io`] gives back).
pub(crate) fn to_io(e: Error) -> std::io::Error {
    std::io::Error::new(std::io::ErrorKind::InvalidData, e)
}

/// An entry of an archive, as [`Archive::entries`], [`zip::ZipReader::entries`] and [`tar::TarReader::entries`]
/// list them.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub struct Entry {
    /// Its path: relative, `/`-separated, checked (the crate's documentation), without a trailing `/`.
    pub path: String,
    pub kind: EntryKind,
    /// Its Unix permission bits (`0o755` for a program): the archive's, else `0o755` for a folder and `0o644` for
    /// a file (a zip made on Windows has none).
    pub mode: u32,
    /// Its data's length (a file's; a link's and a folder's 0).
    pub size: u64,
    /// When it was last modified, in seconds since 1970 (UTC; a zip without an extended or NTFS timestamp keeps a
    /// local time without its zone, read as UTC).
    pub mtime: u64,
}

/// What an [`Entry`] is.
#[derive(Clone, PartialEq, Eq, Debug)]
#[non_exhaustive]
pub enum EntryKind {
    File,
    Directory,
    /// A symbolic link and its target, as written.
    Symlink(String),
    /// (tar) Another name of a file the archive had before: that file's path.
    HardLink(String),
    /// (tar, a zip made on Unix) A device file or a FIFO: listed, never unpacked.
    Special,
}

/// The CRC-32 of `data` (ISO 3309, as zip, gzip and PNG use it).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = Crc32::new();
    crc.update(data);
    crc.value()
}

/// A CRC-32 taken a piece at a time.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Crc32(u32);

const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
};

impl Crc32 {
    pub(crate) fn new() -> Crc32 {
        Crc32(!0)
    }

    pub(crate) fn update(&mut self, data: &[u8]) {
        self.0 = data.iter().fold(self.0, |c, &b| CRC_TABLE[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8));
    }

    pub(crate) fn value(&self) -> u32 {
        !self.0
    }
}

#[cfg(any(feature = "zip", feature = "tar"))]
/// `raw` as an entry's path (the crate's documentation): `/`-separated, relative, without `.` or empty components;
/// empty for the archive's top folder itself (`./`).
pub(crate) fn checked_path(raw: &str) -> Result<String, Error> {
    let unsafe_path = |why: &str| Err(Error::UnsafePath(format!("{raw:?}: {why}")));
    if raw.contains('\0') {
        return unsafe_path("a NUL in the path");
    }
    if raw.contains('\\') {
        return unsafe_path("a backslash in the path (a separator on Windows)");
    }
    if raw.starts_with('/') {
        return unsafe_path("an absolute path");
    }
    if has_drive(raw) {
        return unsafe_path("a drive letter");
    }
    let mut parts = Vec::new();
    for part in raw.split('/') {
        match part {
            "" | "." => {}
            ".." => return unsafe_path("a `..` component, which leaves the folder"),
            part => parts.push(part),
        }
    }
    Ok(parts.join("/"))
}

#[cfg(any(feature = "zip", feature = "tar"))]
/// Whether a path starts with a Windows drive (`C:`).
fn has_drive(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

#[cfg(any(feature = "zip", feature = "tar"))]
/// Whether the symbolic link at `path` (checked) with `target` stays in the folder it is unpacked into: a relative
/// target whose `..` components are all at its start, no more of them than `path`'s folder is deep.
pub(crate) fn check_link(path: &str, target: &str) -> Result<(), Error> {
    let refuse = |why: &str| Err(Error::UnsafePath(format!("{path:?}: a link to {target:?}: {why}")));
    if target.is_empty() || target.contains('\0') {
        return refuse("an empty target or a NUL in it");
    }
    if target.contains('\\') {
        return refuse("a backslash in the target (a separator on Windows)");
    }
    if target.starts_with('/') || has_drive(target) {
        return refuse("an absolute target");
    }
    let depth = path.split('/').count() - 1;
    let (mut up, mut down) = (0, false);
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." if down => return refuse("a `..` after a name (it would be taken from where that name leads)"),
            ".." => up += 1,
            _ => down = true,
        }
    }
    if up > depth {
        return refuse("it leads out of the folder");
    }
    Ok(())
}

#[cfg(feature = "gz")]
/// `input`'s raw deflate stream inflated, at most `limit` bytes (`Err(None)` past it), and how many bytes of
/// `input` it took (a gzip member's trailer follows).
pub(crate) fn inflate(input: &[u8], limit: usize, hint: usize) -> Result<(Vec<u8>, usize), Option<String>> {
    use miniz_oxide::inflate::TINFLStatus;
    use miniz_oxide::inflate::core::{DecompressorOxide, decompress, inflate_flags};
    let flags = inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF;
    let mut out = vec![0; hint.clamp(64, limit.max(64)).min(limit.max(1))];
    let mut state = Box::<DecompressorOxide>::default();
    let (mut at, mut written) = (0, 0);
    loop {
        let (status, consumed, made) = decompress(&mut state, &input[at..], &mut out, written, flags);
        at += consumed;
        written += made;
        match status {
            // (the buffer is a byte at least, so a limit of 0 can be passed by one)
            TINFLStatus::Done if written > limit => return Err(None),
            TINFLStatus::Done => {
                out.truncate(written);
                return Ok((out, at));
            }
            TINFLStatus::HasMoreOutput => {
                if out.len() >= limit {
                    return Err(None);
                }
                let grown = out.len().saturating_mul(2).min(limit);
                out.resize(grown, 0);
            }
            status => return Err(Some(format!("its deflated data is damaged ({status:?})"))),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_is_iso_3309s() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(crc32(b"The quick brown fox jumps over the lazy dog"), 0x414F_A339);
    }

    #[test]
    fn paths_are_checked_and_made_plain() {
        assert_eq!(checked_path("a/b/c").unwrap(), "a/b/c");
        assert_eq!(checked_path("./bin//app/").unwrap(), "bin/app");
        assert_eq!(checked_path("./").unwrap(), "");
        assert_eq!(checked_path("a..b/..c/c..").unwrap(), "a..b/..c/c..");
        for bad in
            ["../x", "a/../../x", "a/..", "/etc/passwd", "//x", "\\x", "..\\x", "a\\b", "C:x", "c:/x", "a\0b", ".."]
        {
            assert!(matches!(checked_path(bad), Err(Error::UnsafePath(_))), "{bad:?}");
        }
    }

    #[test]
    fn links_must_stay_in_the_folder() {
        for (path, target) in [
            ("a", "b"),
            ("a", "./b/c"),
            ("lib/a", "../share/a"),
            ("x/y/z", "../../w"),
            ("x/y/z", "../.././w/./v"),
            ("x/l", ".."),
            ("x/l", "."),
        ] {
            assert_eq!(check_link(path, target), Ok(()), "{path} -> {target}");
        }
        for (path, target) in [
            ("a", ".."),
            ("a", "../b"),
            ("lib/a", "../../x"),
            ("a", "/usr/bin/x"),
            ("a", "C:/x"),
            ("a", "b/../../x"),
            ("x/a", "b/../c"),
            ("a", "..\\x"),
            ("a", ""),
            ("a", "b\0"),
        ] {
            assert!(matches!(check_link(path, target), Err(Error::UnsafePath(_))), "{path} -> {target}");
        }
    }

    #[cfg(any(feature = "zip", feature = "gz"))]
    #[test]
    fn inflate_stops_at_its_limit_and_tells_what_it_took() {
        let data = vec![7u8; 100_000];
        let mut stream = miniz_oxide::deflate::compress_to_vec(&data, 6);
        let len = stream.len();
        stream.extend_from_slice(b"trailer");
        let (out, took) = inflate(&stream, data.len(), 16).unwrap();
        assert_eq!((out, took), (data.clone(), len));
        assert_eq!(inflate(&stream, data.len() - 1, 16), Err(None));
        assert!(matches!(inflate(&stream[..len / 2], data.len(), 16), Err(Some(_))));
    }
}
