//! What goes wrong reading or writing a file's tags.

use std::fmt;

/// Why a file's tags couldn't be read or written.
///
/// Kotlin: `TagError`
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TagError {
    /// The file couldn't be opened, read or written: the system's words. A write that failed so left the file as
    /// [`AudioTags::save`](crate::AudioTags::save)'s guarantees say.
    Io(String),
    /// The file is none of the formats this reads (FLAC, MP3, MP4, Ogg Vorbis or Opus, WAV, AIFF, WavPack, Monkey's
    /// Audio, DSF, DSDIFF, CAF).
    UnknownFormat,
    /// The file is of a known format but its structure is broken where the tags are (what is wrong, in words):
    /// nothing is written to such a file.
    Malformed(String),
    /// What was asked can't be done to this file (why, in words): a tag the format can't hold, a structure this
    /// doesn't rewrite (a fragmented MP4 that would have to grow, an Ogg FLAC stream). The file is untouched.
    Unsupported(String),
}

impl TagError {
    pub(crate) fn malformed(what: impl Into<String>) -> TagError {
        TagError::Malformed(what.into())
    }

    pub(crate) fn unsupported(what: impl Into<String>) -> TagError {
        TagError::Unsupported(what.into())
    }
}

impl fmt::Display for TagError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TagError::Io(e) => write!(f, "kompoz-audio-tags: {e}"),
            TagError::UnknownFormat => f.write_str("kompoz-audio-tags: not an audio format whose tags this reads"),
            TagError::Malformed(e) => write!(f, "kompoz-audio-tags: a broken file: {e}"),
            TagError::Unsupported(e) => write!(f, "kompoz-audio-tags: not supported: {e}"),
        }
    }
}

impl std::error::Error for TagError {}

impl From<std::io::Error> for TagError {
    fn from(e: std::io::Error) -> TagError {
        if e.kind() == std::io::ErrorKind::UnexpectedEof {
            TagError::Malformed("the file ends early".into())
        } else {
            TagError::Io(e.to_string())
        }
    }
}

pub(crate) type Result<T> = std::result::Result<T, TagError>;
