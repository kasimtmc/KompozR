//! The formats an [`crate::Archive`] is read in and [`crate::create`] writes, which of them this build has (its
//! features), and how a file's is told: by its first bytes when reading, by its name when making one.

use std::path::Path;

/// An archive's format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Format {
    /// A zip (`.zip`; a `.jar`, an `.apk` are zips too).
    Zip,
    /// A tar, uncompressed (`.tar`).
    Tar,
    /// A tar in gzip (`.tar.gz`, `.tgz`).
    TarGz,
    /// A tar in xz (`.tar.xz`, `.txz`).
    TarXz,
    /// A tar in Zstandard (`.tar.zst`, `.tzst`).
    TarZst,
    /// One file in gzip (`.gz`): read as an archive of that file.
    Gz,
    /// One file in xz (`.xz`).
    Xz,
    /// One file in Zstandard (`.zst`).
    Zst,
}

/// What a stream's first bytes are compressed with, if anything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(any(feature = "zip", feature = "tar"))]
pub(crate) enum Compression {
    None,
    Gz,
    Xz,
    Zst,
}

impl Format {
    /// Every format.
    pub const ALL: [Format; 8] =
        [Format::Zip, Format::Tar, Format::TarGz, Format::TarXz, Format::TarZst, Format::Gz, Format::Xz, Format::Zst];

    /// Whether this build reads it (its features are on: `zip`; `tar`; `tar` and `gz`; …; `gz` for a single
    /// `.gz` file, but an [`crate::Archive`] needs `zip` or `tar` on to open any).
    pub fn is_available(self) -> bool {
        let archive = cfg!(any(feature = "zip", feature = "tar"));
        archive
            && match self {
                Format::Zip => cfg!(feature = "zip"),
                Format::Tar => cfg!(feature = "tar"),
                Format::TarGz => cfg!(all(feature = "tar", feature = "gz")),
                Format::TarXz => cfg!(all(feature = "tar", feature = "xz")),
                Format::TarZst => cfg!(all(feature = "tar", feature = "zst")),
                Format::Gz => cfg!(feature = "gz"),
                Format::Xz => cfg!(feature = "xz"),
                Format::Zst => cfg!(feature = "zst"),
            }
    }

    /// Whether [`crate::create`] writes it here: it is read here, `write` is on, and it holds files and folders (a
    /// single `.gz`, `.xz` or `.zst` file is the encoders' to write: [`crate::gzip::GzEncoder`] …).
    pub fn can_create(self) -> bool {
        cfg!(feature = "write") && self.is_available() && !matches!(self, Format::Gz | Format::Xz | Format::Zst)
    }

    /// Its usual extension, with its dot (`.tar.gz`).
    pub fn extension(self) -> &'static str {
        match self {
            Format::Zip => ".zip",
            Format::Tar => ".tar",
            Format::TarGz => ".tar.gz",
            Format::TarXz => ".tar.xz",
            Format::TarZst => ".tar.zst",
            Format::Gz => ".gz",
            Format::Xz => ".xz",
            Format::Zst => ".zst",
        }
    }

    /// The format a file's name says (its extension, any case): what [`crate::create`] is asked for by a name.
    pub fn for_name(path: &Path) -> Option<Format> {
        let name = path.file_name()?.to_string_lossy().to_lowercase();
        let ends = |s: &str| name.len() > s.len() && name.ends_with(s);
        Some(if ends(".tar.gz") || ends(".tgz") {
            Format::TarGz
        } else if ends(".tar.xz") || ends(".txz") {
            Format::TarXz
        } else if ends(".tar.zst") || ends(".tzst") {
            Format::TarZst
        } else if ends(".tar") {
            Format::Tar
        } else if ends(".zip") || ends(".jar") || ends(".apk") {
            Format::Zip
        } else if ends(".gz") {
            Format::Gz
        } else if ends(".xz") {
            Format::Xz
        } else if ends(".zst") {
            Format::Zst
        } else {
            return None;
        })
    }

    #[cfg(any(feature = "zip", feature = "tar"))]
    /// The tar in `compression`, or the single file.
    pub(crate) fn of(compression: Compression, tar: bool) -> Format {
        match (compression, tar) {
            (Compression::None, _) => Format::Tar,
            (Compression::Gz, true) => Format::TarGz,
            (Compression::Xz, true) => Format::TarXz,
            (Compression::Zst, true) => Format::TarZst,
            (Compression::Gz, false) => Format::Gz,
            (Compression::Xz, false) => Format::Xz,
            (Compression::Zst, false) => Format::Zst,
        }
    }

    #[cfg(any(feature = "zip", feature = "tar"))]
    /// Its compression.
    pub(crate) fn compression(self) -> Compression {
        match self {
            Format::Zip | Format::Tar => Compression::None,
            Format::TarGz | Format::Gz => Compression::Gz,
            Format::TarXz | Format::Xz => Compression::Xz,
            Format::TarZst | Format::Zst => Compression::Zst,
        }
    }
}

#[cfg(any(feature = "zip", feature = "tar"))]
/// What a stream starting with `head` is compressed with (by its magic number).
pub(crate) fn compression_of(head: &[u8]) -> Compression {
    if head.starts_with(&[0x1f, 0x8b]) {
        Compression::Gz
    } else if head.starts_with(&[0xFD, b'7', b'z', b'X', b'Z', 0]) {
        Compression::Xz
    } else if head.len() >= 4
        && (head[..4] == [0x28, 0xB5, 0x2F, 0xFD] || (head[0] & 0xF0 == 0x50 && head[1..4] == [0x2A, 0x4D, 0x18]))
    {
        Compression::Zst
    } else {
        Compression::None
    }
}

#[cfg(any(feature = "zip", feature = "tar"))]
/// Whether `head` starts as a zip does (a local header, or an empty zip's end record).
pub(crate) fn is_zip(head: &[u8]) -> bool {
    head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") || head.starts_with(b"PK\x07\x08")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_and_magic_numbers_say_the_format() {
        assert_eq!(Format::for_name(Path::new("a/Backup.TGZ")), Some(Format::TarGz));
        assert_eq!(Format::for_name(Path::new("x.tar.zst")), Some(Format::TarZst));
        assert_eq!(Format::for_name(Path::new("notes.txt.xz")), Some(Format::Xz));
        assert_eq!(Format::for_name(Path::new(".zip")), None);
        assert_eq!(compression_of(&[0x28, 0xB5, 0x2F, 0xFD, 0]), Compression::Zst);
        assert_eq!(compression_of(&[0x5A, 0x2A, 0x4D, 0x18]), Compression::Zst);
        assert_eq!(compression_of(b"\xFD7zXZ\0\0"), Compression::Xz);
        assert_eq!(compression_of(b"ustar"), Compression::None);
        for f in Format::ALL {
            assert!(!f.can_create() || f.is_available());
        }
    }
}
