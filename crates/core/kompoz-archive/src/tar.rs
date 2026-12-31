//! tar archives: POSIX ustar (a path in its prefix and name fields), the older GNU and v7 headers, GNU's long names
//! and link targets (`././@LongLink` records, `L` and `K`), GNU's base-256 numbers (a size past 8 GiB), and pax
//! extended headers (`x`: `path`, `linkpath`, `size`, `mtime`; global ones, `g`, read and left aside). Each header's
//! checksum is checked. GNU's sparse files and multi-volume archives are refused as [`Error::Unsupported`]; a type
//! this doesn't know is too, rather than unpacked as something it may not be.
//!
//! [`TarStream`] reads a tar as it comes (a `.tar.xz` decoded as it is read: one entry's data at a time);
//! [`TarReader`] holds one in memory, its entries' data at hand.

use std::io::{self, Read};
use std::path::Path;

use crate::{Entry, EntryKind, Error, checked_path};

/// A tar's entries, read from its bytes. Every entry's path was checked when it was opened (the crate's
/// documentation).
pub struct TarReader {
    label: String,
    bytes: Vec<u8>,
    entries: Vec<Entry>,
    /// Where each entry's data starts in `bytes`.
    starts: Vec<usize>,
}

/// The longest record of names and pax keys read (a GNU long name, a pax header).
const LONGEST_RECORD: u64 = 1 << 20;

impl TarReader {
    /// The tar in the file at `path`, compressed (gzip, xz, Zstandard: told by its first bytes, each with its
    /// feature on) or not; a compressed one decompressed to `limit` bytes at most.
    pub fn open(path: &Path, limit: usize) -> Result<TarReader, Error> {
        let label = path.display().to_string();
        let bytes = std::fs::read(path).map_err(|e| Error::Io(format!("{label}: {e}")))?;
        let bytes = decompressed(bytes, limit).map_err(|e| e.within(&label))?;
        TarReader::read(bytes, label)
    }

    /// The tar `bytes` are (not compressed).
    pub fn new(bytes: Vec<u8>) -> Result<TarReader, Error> {
        TarReader::read(bytes, "tar".into())
    }

    /// The tar in the gzip stream `data` (a `.tar.gz`), decompressed to `limit` bytes at most.
    #[cfg(feature = "gz")]
    pub fn from_gzip(data: &[u8], limit: usize) -> Result<TarReader, Error> {
        TarReader::read(crate::gzip::decompress(data, limit)?, "tar.gz".into())
    }

    fn read(bytes: Vec<u8>, label: String) -> Result<TarReader, Error> {
        let (mut entries, mut starts) = (Vec::new(), Vec::new());
        let mut stream = TarStream::new(&bytes[..]);
        while let Some(entry) = stream.next_entry().map_err(|e| e.within(&label))? {
            starts.push(stream.at as usize);
            entries.push(entry);
        }
        Ok(TarReader { label, bytes, entries, starts })
    }

    /// Its entries, in the archive's order (its top folder itself, `./`, left out).
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The data of the entry at `index` of [`TarReader::entries`] (a file's; none for other entries).
    pub fn data(&self, index: usize) -> &[u8] {
        let entry = &self.entries[index];
        if entry.kind != EntryKind::File {
            return &[];
        }
        &self.bytes[self.starts[index]..self.starts[index] + entry.size as usize]
    }

    /// The data of the file `path`.
    pub fn file(&self, path: &str) -> Result<&[u8], Error> {
        let i = self
            .entries
            .iter()
            .position(|e| e.path == path && e.kind == EntryKind::File)
            .ok_or_else(|| Error::Malformed(format!("{}: no file {path}", self.label)))?;
        Ok(self.data(i))
    }

    /// Every entry unpacked into `dir` (made where it isn't; new or empty), kept under it (the crate's
    /// documentation).
    pub fn extract(&self, dir: &Path) -> Result<(), Error> {
        crate::extract::extract(&self.entries, |i| Ok(self.data(i).into()), dir).map_err(|e| e.within(&self.label))
    }
}

/// `bytes` decompressed where they are compressed (by their first bytes), to `limit` bytes at most.
fn decompressed(bytes: Vec<u8>, limit: usize) -> Result<Vec<u8>, Error> {
    use crate::format::{Compression, compression_of};
    let _ = limit;
    match compression_of(&bytes) {
        Compression::None => Ok(bytes),
        #[cfg(feature = "gz")]
        Compression::Gz => crate::gzip::decompress(&bytes, limit),
        #[cfg(feature = "xz")]
        Compression::Xz => crate::xz::decompress(&bytes, limit),
        #[cfg(feature = "zst")]
        Compression::Zst => crate::zstd::decompress(&bytes, limit),
        #[allow(unreachable_patterns)]
        other => Err(Error::Unsupported(format!("a tar in {other:?}, whose feature isn't on"))),
    }
}

/// What a pax header or GNU's long records say of the entry after them.
#[derive(Default)]
struct Pending {
    path: Option<String>,
    link: Option<String>,
    size: Option<u64>,
    mtime: Option<u64>,
}

/// A tar read as it comes from `R`: its entries one after the other ([`TarStream::next_entry`]), the file each one
/// is read from the stream itself (its [`Read`]) until the next entry is asked for.
pub struct TarStream<R: Read> {
    input: R,
    /// The place in the archive: of the next header, or of the entry's data being read.
    at: u64,
    /// The entry's data left to read, and the padding after it.
    left: u64,
    padding: u64,
    /// The entry being read is a file (its data is given out; others' is skipped).
    file: bool,
    ended: bool,
    any: bool,
}

fn input_error(e: io::Error) -> Error {
    crate::from_io(e)
}

impl<R: Read> TarStream<R> {
    pub fn new(input: R) -> TarStream<R> {
        TarStream { input, at: 0, left: 0, padding: 0, file: false, ended: false, any: false }
    }

    /// The stream it reads.
    pub fn into_inner(self) -> R {
        self.input
    }

    /// How far into the archive it has read.
    pub fn position(&self) -> u64 {
        self.at
    }

    /// Reads up to `buf.len()` bytes; how many there were (fewer only at the input's end).
    fn fill(&mut self, buf: &mut [u8]) -> Result<usize, Error> {
        let mut got = 0;
        while got < buf.len() {
            match self.input.read(&mut buf[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(input_error(e)),
            }
        }
        Ok(got)
    }

    /// `n` bytes passed over.
    fn skip(&mut self, n: u64, header_at: u64) -> Result<(), Error> {
        let skipped = io::copy(&mut (&mut self.input).take(n), &mut io::sink()).map_err(input_error)?;
        self.at += skipped;
        if skipped != n {
            return Err(Error::Malformed(format!("the entry at byte {header_at}: its data past the archive's end")));
        }
        Ok(())
    }

    /// The next entry (what is left of the one before skipped), its path checked; `None` at the archive's end.
    pub fn next_entry(&mut self) -> Result<Option<Entry>, Error> {
        if self.ended {
            return Ok(None);
        }
        let here = self.at;
        self.skip(self.left + self.padding, here)?;
        (self.left, self.padding, self.file) = (0, 0, false);
        let mut pending = Pending::default();
        loop {
            let at = self.at;
            let mut block = [0u8; 512];
            let got = self.fill(&mut block)?;
            self.at += got as u64;
            // (the end: a zero block, usually two; or the input's end after a whole entry)
            if got < 512 {
                if got == 0 && self.any {
                    self.ended = true;
                    return Ok(None);
                }
                return Err(Error::Malformed(format!("cut short at byte {}", at + got as u64)));
            }
            if block.iter().all(|&c| c == 0) {
                self.ended = true;
                return Ok(None);
            }
            check_sum(&block, at)?;
            let flag = block[156];
            let size = match pending.size.take() {
                Some(size) if !matches!(flag, b'x' | b'g' | b'L' | b'K') => size,
                other => {
                    pending.size = other;
                    number(&block[124..136], "size", at)?
                }
            };
            let padding = size.next_multiple_of(512) - size;
            let mut record = || -> Result<Vec<u8>, Error> {
                if size > LONGEST_RECORD {
                    return Err(Error::TooLarge(format!("the entry at byte {at}: a name or pax record over 1 MiB")));
                }
                let mut data = vec![0u8; size as usize];
                let got = self.fill(&mut data)?;
                self.at += got as u64;
                if got as u64 != size {
                    return Err(Error::Malformed(format!("the entry at byte {at}: its data past the archive's end")));
                }
                self.skip(padding, at)?;
                Ok(data)
            };
            match flag {
                b'L' => pending.path = Some(text(until_nul(&record()?))),
                b'K' => pending.link = Some(text(until_nul(&record()?))),
                b'x' => pax(&record()?, &mut pending, at)?,
                b'g' => pax(&record()?, &mut Pending::default(), at)?,
                // (a GNU volume label: no entry)
                b'V' => self.skip(size + padding, at)?,
                b'S' => return Err(Error::Unsupported(format!("the entry at byte {at}: a GNU sparse file"))),
                b'M' | b'N' => {
                    return Err(Error::Unsupported(format!("the entry at byte {at}: a multi-volume archive")));
                }
                b'0' | 0 | b'7' | b'1' | b'2' | b'3' | b'4' | b'5' | b'6' | b'D' => {
                    let pending = std::mem::take(&mut pending);
                    let raw_name = pending.path.unwrap_or_else(|| ustar_name(&block));
                    let link = pending.link.unwrap_or_else(|| text(until_nul(&block[157..257])));
                    let kind = match flag {
                        b'0' | 0 | b'7' if raw_name.ends_with('/') => EntryKind::Directory,
                        b'0' | 0 | b'7' => EntryKind::File,
                        b'1' => EntryKind::HardLink(checked_path(&link)?),
                        b'2' => EntryKind::Symlink(link),
                        b'5' | b'D' => EntryKind::Directory,
                        _ => EntryKind::Special,
                    };
                    let path = checked_path(&raw_name)?;
                    let mtime = match pending.mtime {
                        Some(mtime) => mtime,
                        None => number(&block[136..148], "mtime", at)?,
                    };
                    let mode = (number(&block[100..108], "mode", at)? & 0o7777) as u32;
                    if path.is_empty() {
                        if kind != EntryKind::Directory {
                            return Err(Error::Malformed(format!("the entry at byte {at}: a file without a name")));
                        }
                        self.skip(size + padding, at)?;
                        continue;
                    }
                    self.any = true;
                    (self.left, self.padding, self.file) = (size, padding, kind == EntryKind::File);
                    let size = if kind == EntryKind::File { size } else { 0 };
                    return Ok(Some(Entry { path, kind, mode, size, mtime }));
                }
                other => {
                    return Err(Error::Unsupported(format!(
                        "the entry at byte {at}: a type this doesn't read ({:?})",
                        char::from(other)
                    )));
                }
            }
        }
    }
}

impl<R: Read> Read for TarStream<R> {
    /// The current entry's data (a file's; nothing for others), 0 at its end.
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if !self.file || self.left == 0 {
            return Ok(0);
        }
        let n = buf.len().min(self.left.min(usize::MAX as u64) as usize);
        let got = self.input.read(&mut buf[..n])?;
        if got == 0 && n > 0 {
            return Err(crate::to_io(Error::Malformed(format!(
                "a file's data past the archive's end (at byte {})",
                self.at
            ))));
        }
        self.left -= got as u64;
        self.at += got as u64;
        Ok(got)
    }
}

/// A header's checksum checked: its bytes summed with its own field as spaces (unsigned, as POSIX says; signed too,
/// as some old tars summed).
fn check_sum(block: &[u8], at: u64) -> Result<(), Error> {
    let stored = number(&block[148..156], "checksum", at)?;
    let (mut unsigned, mut signed) = (0u64, 0i64);
    for (i, &c) in block.iter().enumerate() {
        let c = if (148..156).contains(&i) { b' ' } else { c };
        unsigned += u64::from(c);
        signed += i64::from(c as i8);
    }
    if stored != unsigned && stored as i64 != signed {
        return Err(Error::Malformed(format!("the header at byte {at}: its checksum is wrong (not a tar?)")));
    }
    Ok(())
}

/// A numeric field: octal digits (leading spaces and NULs allowed, ended by a space or a NUL), or GNU's base-256
/// (its first byte's high bit set).
fn number(field: &[u8], what: &str, at: u64) -> Result<u64, Error> {
    let bad = || Error::Malformed(format!("the header at byte {at}: its {what} isn't a number"));
    if field[0] & 0x80 != 0 {
        if field[0] == 0xFF {
            return Err(bad());
        }
        let mut value = u64::from(field[0] & 0x7F);
        for &c in &field[1..] {
            value = value.checked_mul(256).ok_or_else(bad)? | u64::from(c);
        }
        return Ok(value);
    }
    let digits = field.iter().skip_while(|&&c| c == b' ' || c == 0).take_while(|&&c| c != b' ' && c != 0);
    let mut value = 0u64;
    for &c in digits {
        if !(b'0'..=b'7').contains(&c) {
            return Err(bad());
        }
        value = value.checked_mul(8).ok_or_else(bad)? + u64::from(c - b'0');
    }
    Ok(value)
}

fn until_nul(field: &[u8]) -> &[u8] {
    field.iter().position(|&c| c == 0).map_or(field, |end| &field[..end])
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// A header's own path: ustar's prefix and name (a POSIX header's; GNU's and v7's have no prefix field).
fn ustar_name(block: &[u8]) -> String {
    let name = text(until_nul(&block[..100]));
    if &block[257..263] == b"ustar\0" {
        let prefix = until_nul(&block[345..500]);
        if !prefix.is_empty() {
            return format!("{}/{name}", text(prefix));
        }
    }
    name
}

/// A pax header's records (`<length> <key>=<value>\n`), the ones read kept in `pending`.
fn pax(data: &[u8], pending: &mut Pending, at: u64) -> Result<(), Error> {
    let bad = || Error::Malformed(format!("the pax header at byte {at} is damaged"));
    let mut rest = data;
    while !rest.is_empty() {
        let space = rest.iter().position(|&c| c == b' ').ok_or_else(bad)?;
        let length: usize = std::str::from_utf8(&rest[..space]).ok().and_then(|l| l.parse().ok()).ok_or_else(bad)?;
        if length <= space + 1 || length > rest.len() || rest[length - 1] != b'\n' {
            return Err(bad());
        }
        let record = &rest[space + 1..length - 1];
        let equals = record.iter().position(|&c| c == b'=').ok_or_else(bad)?;
        let key = std::str::from_utf8(&record[..equals]).map_err(|_| bad())?;
        let value = &record[equals + 1..];
        let decimal = || -> Result<u64, Error> {
            let value = std::str::from_utf8(value).map_err(|_| bad())?;
            // (a time may have a fraction, and be before 1970: the seconds kept, 0 for a time before)
            let whole = value.split('.').next().unwrap_or("");
            if whole.starts_with('-') {
                return Ok(0);
            }
            whole.parse().map_err(|_| bad())
        };
        match key {
            "path" => pending.path = Some(text(value)),
            "linkpath" => pending.link = Some(text(value)),
            "size" => pending.size = Some(decimal()?),
            "mtime" => pending.mtime = Some(decimal()?),
            key if key.starts_with("GNU.sparse.") => {
                return Err(Error::Unsupported(format!("the entry after byte {at}: a GNU sparse file")));
            }
            _ => {}
        }
        rest = &rest[length..];
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A header as a tar writes one, its checksum right.
    pub(crate) fn header(name: &[u8], flag: u8, size: u64, link: &[u8]) -> [u8; 512] {
        let mut h = [0u8; 512];
        h[..name.len()].copy_from_slice(name);
        h[100..108].copy_from_slice(b"0000644\0");
        h[108..116].copy_from_slice(b"0000000\0");
        h[116..124].copy_from_slice(b"0000000\0");
        h[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
        h[136..148].copy_from_slice(b"00000000001\0");
        h[156] = flag;
        h[157..157 + link.len()].copy_from_slice(link);
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        h[148..156].copy_from_slice(b"        ");
        let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        h
    }

    fn archive(parts: &[(&[u8], u8, &[u8], &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        for (name, flag, data, link) in parts {
            out.extend_from_slice(&header(name, *flag, data.len() as u64, link));
            out.extend_from_slice(data);
            out.resize(out.len().div_ceil(512) * 512, 0);
        }
        out.resize(out.len() + 1024, 0);
        out
    }

    #[test]
    fn numbers_are_octal_or_base_256() {
        assert_eq!(number(b"0000644\0", "", 0).unwrap(), 0o644);
        assert_eq!(number(b"  644 \0\0", "", 0).unwrap(), 0o644);
        assert_eq!(number(b"\0\0\0\0\0\0\0\0", "", 0).unwrap(), 0);
        assert_eq!(number(&[0x80, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0, 0], "", 0).unwrap(), 2 << 32);
        assert!(number(b"0000x44\0", "", 0).is_err());
        assert!(number(&[0xFF; 12], "", 0).is_err());
    }

    #[test]
    fn pax_records_override_the_header() {
        let record = |k: &str, v: &str| {
            let body = format!(" {k}={v}\n");
            let mut n = body.len() + 1;
            n += format!("{n}").len() - 1;
            format!("{n}{body}")
        };
        let long = format!("{}/file", "d".repeat(150));
        let pax_data = [record("path", &long), record("mtime", "1700000000.25"), record("x.other", "a=b")].concat();
        let tar = archive(&[(b"PaxHeader/file", b'x', pax_data.as_bytes(), b""), (b"short", b'0', b"data", b"")]);
        let tar = TarReader::new(tar).unwrap();
        assert_eq!(tar.entries()[0].path, long);
        assert_eq!(tar.entries()[0].mtime, 1_700_000_000);
        assert_eq!(tar.data(0), b"data");
        let sparse = archive(&[(b"p", b'x', record("GNU.sparse.map", "0,1").as_bytes(), b""), (b"f", b'0', b"", b"")]);
        assert!(matches!(TarReader::new(sparse), Err(Error::Unsupported(_))));
        let damaged = archive(&[(b"p", b'x', b"99 path=x\n", b""), (b"f", b'0', b"", b"")]);
        assert!(matches!(TarReader::new(damaged), Err(Error::Malformed(_))));
    }

    #[test]
    fn gnu_long_names_and_links_are_read() {
        let name = format!("{}/{}", "a".repeat(120), "b".repeat(120));
        let mut long = name.clone().into_bytes();
        long.push(0);
        let tar = archive(&[
            (b"././@LongLink", b'L', &long, b""),
            (&name.as_bytes()[..100], b'0', b"x", b""),
            (b"././@LongLink", b'K', b"target/of/the/link\0", b""),
            (b"l", b'2', b"", b"cut"),
        ]);
        let tar = TarReader::new(tar).unwrap();
        assert_eq!(tar.entries()[0].path, name);
        assert_eq!(tar.entries()[1].kind, EntryKind::Symlink("target/of/the/link".into()));
    }

    #[test]
    fn damage_is_refused() {
        let good = archive(&[(b"a", b'0', b"hello", b"")]);
        let mut sum = good.clone();
        sum[0] = b'b';
        assert!(matches!(TarReader::new(sum), Err(Error::Malformed(_))));
        assert!(matches!(TarReader::new(good[..600].to_vec()), Err(Error::Malformed(_))));
        let mut past = archive(&[(b"a", b'0', b"", b"")]);
        past[..512].copy_from_slice(&header(b"a", b'0', 1 << 30, b""));
        assert!(matches!(TarReader::new(past), Err(Error::Malformed(_))));
        assert!(matches!(TarReader::new(archive(&[(b"a", b'S', b"", b"")])), Err(Error::Unsupported(_))));
        assert!(matches!(TarReader::new(archive(&[(b"a", b'Z', b"", b"")])), Err(Error::Unsupported(_))));
        assert!(matches!(TarReader::new(Vec::new()), Err(Error::Malformed(_))));
        // (the end of the bytes right after an entry, without the zero blocks, is an end)
        assert_eq!(TarReader::new(good[..1024].to_vec()).unwrap().entries().len(), 1);
    }

    #[test]
    fn traversal_is_refused_when_opened() {
        for name in [&b"../evil"[..], b"/etc/evil", b"a/../../evil", b"a\\..\\evil"] {
            let tar = archive(&[(name, b'0', b"x", b"")]);
            assert!(matches!(TarReader::new(tar), Err(Error::UnsafePath(_))), "{}", String::from_utf8_lossy(name));
        }
        let hard = archive(&[(b"a", b'1', b"", b"../../etc/passwd")]);
        assert!(matches!(TarReader::new(hard), Err(Error::UnsafePath(_))));
        // (a prefix field joined to its name is checked as one path)
        let mut prefixed = archive(&[(b"evil", b'0', b"x", b"")]);
        prefixed[345..347].copy_from_slice(b"..");
        let mut h = [0u8; 512];
        h.copy_from_slice(&prefixed[..512]);
        h[148..156].copy_from_slice(b"        ");
        let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
        prefixed[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        assert!(matches!(TarReader::new(prefixed), Err(Error::UnsafePath(_))));
        // (a pax path the same)
        let tar = archive(&[(b"p", b'x', b"16 path=../evil\n", b""), (b"fine", b'0', b"x", b"")]);
        assert!(matches!(TarReader::new(tar), Err(Error::UnsafePath(_))));
    }
}
