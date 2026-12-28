//! (stage 20) The version a text format of KompozR's says of itself, and what a parser does with a file of another
//! version: one rule for every file that outlives the parser reading it (the umbrella's table of libraries,
//! [`crate::libraries`]; the prebuilt Android bridges' index, [`crate::bridges`]; a library's index fragment for the
//! Kotlin front end, [`crate::fragment`]).
//!
//! Such a file is read by KompozR's own checks, which are of the same commit as the file, and by programs pinned to
//! an older KompozR: the `kompoz` tool reads the files of whichever KompozR an app has. So the file says its format,
//! `format <major>.<minor>` as its first record, and the two numbers say what changed:
//!
//! - **minor**: a new kind of record was added that a parser not knowing it can leave out without misreading the
//!   rest (the records it does know mean what they meant);
//! - **major**: anything else — a record kind's fields or meaning changed, one was removed, or a new one changes how
//!   the others are to be read.
//!
//! And a parser reads in one of two modes ([`Mode`]):
//!
//! - **strict** (KompozR's own checks: `cargo xtask …`): the file is of the parser's format exactly; an unknown kind
//!   of record, a newer or an older format is an error, at its file and line. Whoever adds a record kind moves the
//!   parser's format and the file's together;
//! - **reader** (the `kompoz` tool; anything pinned to an older parser): a file of a newer minor is read, its
//!   unknown kinds of record left out (and counted: the parser says which); a file of a newer major is refused, the
//!   error saying to update the tool; an unknown kind of record in a file that is *not* newer is an error, as it is
//!   a mistake in the file.

use std::fmt;

/// A format's version: `1.1`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Format {
    pub major: u32,
    pub minor: u32,
}

/// How a parser takes a file that isn't of its own format (the module's rule).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// KompozR's own checks: the parser's format exactly, nothing unknown.
    Strict,
    /// A program that may be older than the file: a newer minor's unknown records left out, a newer major refused.
    Reader,
}

/// A record a reader left out: of a kind a newer minor of the format added.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Skipped {
    /// Its line in the file, from 1.
    pub line: usize,
    /// Its kind (its first word).
    pub kind: String,
}

/// Who reads a file in [`Mode::Reader`], for the error of a file too new for it: what it is called and what to do
/// about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reader {
    /// `this kompoz tool`.
    pub who: &'static str,
    /// `update the tool`.
    pub remedy: &'static str,
}

impl Reader {
    /// The `kompoz` tool.
    pub const TOOL: Reader = Reader { who: "this kompoz tool", remedy: "update the tool" };
    /// KompozR's own crates reading another package's file (the Kotlin front end, a library's fragment).
    pub const KOMPOZR: Reader = Reader { who: "this KompozR", remedy: "update KompozR" };
}

impl Format {
    pub const fn new(major: u32, minor: u32) -> Format {
        Format { major, minor }
    }

    /// `1.1`; `1` is `1.0`.
    pub fn parse(text: &str) -> Option<Format> {
        let number = |s: &str| (!s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok())?;
        match text.split_once('.') {
            Some((major, minor)) => Some(Format { major: number(major)?, minor: number(minor)? }),
            None => Some(Format { major: number(text)?, minor: 0 }),
        }
    }

    /// Whether a parser of this format reads a file of format `file` in `mode`: whether the unknown kinds of record
    /// are to be left out (a reader of a newer minor), or why the file isn't read. `what` names the file in the
    /// error (`this KompozR's table of libraries`); the reader is the `kompoz` tool ([`Reader::TOOL`]).
    pub fn admits(self, file: Format, mode: Mode, what: &str) -> Result<bool, String> {
        self.admits_for(file, mode, what, Reader::TOOL)
    }

    /// [`Self::admits`] for another reader than the tool: its errors name `reader`.
    pub fn admits_for(self, file: Format, mode: Mode, what: &str, reader: Reader) -> Result<bool, String> {
        let Reader { who, remedy } = reader;
        match mode {
            Mode::Strict if file == self => Ok(false),
            Mode::Strict if file > self => {
                Err(format!("{what} says format {file}, newer than its parser's (format {self}): move the parser"))
            }
            Mode::Strict => {
                Err(format!("{what} says format {file}, older than its parser's: its first record is `format {self}`"))
            }
            Mode::Reader if file.major > self.major => {
                Err(format!("{what} (format {file}) is newer than {who} understands (format {self}): {remedy}"))
            }
            Mode::Reader if file.major < self.major => {
                Err(format!("{what} (format {file}) is older than {who} reads (format {self})"))
            }
            Mode::Reader => Ok(file.minor > self.minor),
        }
    }
}

impl fmt::Display for Format {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}", self.major, self.minor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_version_is_read_and_written() {
        assert_eq!(Format::parse("1.1"), Some(Format::new(1, 1)));
        assert_eq!(Format::parse("1"), Some(Format::new(1, 0)));
        assert_eq!(Format::parse("12.30").map(|f| f.to_string()).as_deref(), Some("12.30"));
        for bad in ["", "1.", ".1", "1.1.1", "a", "1.x", "-1", "+1.0", " 1"] {
            assert_eq!(Format::parse(bad), None, "{bad}");
        }
        assert!(Format::new(1, 9) < Format::new(2, 0) && Format::new(1, 1) < Format::new(1, 2));
    }

    #[test]
    fn strict_takes_its_own_format_only() {
        let own = Format::new(1, 1);
        assert_eq!(own.admits(own, Mode::Strict, "the table"), Ok(false));
        assert!(own.admits(Format::new(1, 2), Mode::Strict, "the table").unwrap_err().contains("newer"));
        assert!(own.admits(Format::new(2, 0), Mode::Strict, "the table").unwrap_err().contains("newer"));
        let older = own.admits(Format::new(1, 0), Mode::Strict, "the table").unwrap_err();
        assert!(older.contains("older") && older.contains("`format 1.1`"), "{older}");
    }

    #[test]
    fn a_reader_takes_a_newer_minor_and_refuses_another_major() {
        let own = Format::new(1, 1);
        assert_eq!(own.admits(own, Mode::Reader, "the table"), Ok(false));
        assert_eq!(own.admits(Format::new(1, 0), Mode::Reader, "the table"), Ok(false));
        assert_eq!(own.admits(Format::new(1, 7), Mode::Reader, "the table"), Ok(true));
        assert_eq!(
            own.admits(Format::new(2, 0), Mode::Reader, "this KompozR's table").unwrap_err(),
            "this KompozR's table (format 2.0) is newer than this kompoz tool understands (format 1.1): update the \
             tool"
        );
        assert!(Format::new(2, 0).admits(own, Mode::Reader, "the table").unwrap_err().contains("older"));
        // (another reader than the tool is named in its place)
        assert_eq!(
            own.admits_for(Format::new(2, 0), Mode::Reader, "a fragment", Reader::KOMPOZR).unwrap_err(),
            "a fragment (format 2.0) is newer than this KompozR understands (format 1.1): update KompozR"
        );
    }
}
