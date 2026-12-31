//! zip archives (PKWARE's APPNOTE): the entries listed from the central directory (zip64's records and extra fields
//! where an archive or an entry is past 4 GiB or 65535 entries), stored and deflated entries read with their CRC-32
//! checked. An entry made on Unix keeps its mode and, where it is one, its symbolic link (the mode in the external
//! attributes' upper half, the link's target its data); its time is the UTC one of its extra fields where it has one
//! (NTFS's, else the extended timestamp's `UT`, else Info-ZIP's older Unix field's), else its MS-DOS time read in
//! this machine's local time (the `dostime` module: how a local time clocks showed twice or never is resolved). A
//! name not marked UTF-8 is read as UTF-8 where it is (Info-ZIP's Unicode path field
//! where it has one). Encrypted entries, other compression methods and split archives are refused as
//! [`Error::Unsupported`].

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use crate::deflate::Inflate;
use crate::dostime::LocalZone;
use crate::{Crc32, Entry, EntryKind, Error, checked_path, crc32, to_io};

/// A zip's entries, read from its file (as each one is asked for, never loaded whole) or its bytes. Every entry's
/// path was checked when it was opened (the crate's documentation).
pub struct ZipReader {
    label: String,
    source: Source,
    entries: Vec<Entry>,
    stored: Vec<Stored>,
}

/// Where an entry's data is and how it is kept.
struct Stored {
    name: String,
    flags: u16,
    method: u16,
    crc: u32,
    compressed_size: u64,
    local_header: u64,
}

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
const END64: u32 = 0x0606_4b50;
const END64_LOCATOR: u32 = 0x0706_4b50;
/// The longest symbolic link target read (Linux's `PATH_MAX`).
const LONGEST_LINK: u64 = 4096;

/// A zip's bytes: in memory, or in its file (read where asked, from any thread's place: `pread`, `ReadFile` at an
/// offset).
enum Source {
    Bytes(Vec<u8>),
    File { file: FileAt, len: u64 },
}

/// A file read at offsets.
struct FileAt(#[cfg(any(unix, windows))] File, #[cfg(not(any(unix, windows)))] std::sync::Mutex<File>);

impl FileAt {
    fn new(file: File) -> FileAt {
        #[cfg(any(unix, windows))]
        return FileAt(file);
        #[cfg(not(any(unix, windows)))]
        return FileAt(std::sync::Mutex::new(file));
    }

    fn read_exact_at(&self, mut buf: &mut [u8], mut offset: u64) -> io::Result<()> {
        while !buf.is_empty() {
            #[cfg(unix)]
            let n = std::os::unix::fs::FileExt::read_at(&self.0, buf, offset)?;
            #[cfg(windows)]
            let n = std::os::windows::fs::FileExt::seek_read(&self.0, buf, offset)?;
            #[cfg(not(any(unix, windows)))]
            let n = {
                use std::io::{Seek, SeekFrom};
                let mut file = self.0.lock().unwrap_or_else(|e| e.into_inner());
                file.seek(SeekFrom::Start(offset))?;
                file.read(buf)?
            };
            if n == 0 {
                return Err(io::ErrorKind::UnexpectedEof.into());
            }
            buf = &mut buf[n..];
            offset += n as u64;
        }
        Ok(())
    }
}

impl Source {
    fn len(&self) -> u64 {
        match self {
            Source::Bytes(b) => b.len() as u64,
            Source::File { len, .. } => *len,
        }
    }

    /// `len` bytes at `offset`, which the zip must have.
    fn read(&self, offset: u64, len: usize) -> Result<Vec<u8>, Error> {
        let short = || Error::Malformed("its data is past the file's end".into());
        let end = offset.checked_add(len as u64).filter(|&e| e <= self.len()).ok_or_else(short)?;
        match self {
            Source::Bytes(b) => Ok(b[offset as usize..end as usize].to_vec()),
            Source::File { file, .. } => {
                let mut buf = vec![0u8; len];
                file.read_exact_at(&mut buf, offset).map_err(|e| Error::Io(e.to_string()))?;
                Ok(buf)
            }
        }
    }
}

/// The bytes `[at, end)` of a zip, read as a stream.
struct Span<'a> {
    source: &'a Source,
    at: u64,
    end: u64,
}

impl Read for Span<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = (buf.len() as u64).min(self.end - self.at).min(1 << 20) as usize;
        if n == 0 {
            return Ok(0);
        }
        match self.source {
            Source::Bytes(b) => buf[..n].copy_from_slice(&b[self.at as usize..self.at as usize + n]),
            Source::File { file, .. } => file.read_exact_at(&mut buf[..n], self.at)?,
        }
        self.at += n as u64;
        Ok(n)
    }
}

/// An entry's data as it is read: inflated (or stored), at most its size, its CRC-32 and size checked at its end.
pub struct EntryReader<'a> {
    inner: Body<'a>,
    crc: Crc32,
    expected_crc: u32,
    left: u64,
    size: u64,
    label: String,
}

enum Body<'a> {
    Stored(Span<'a>),
    Deflated(Box<Inflate<Span<'a>>>),
}

impl Read for EntryReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        // (one byte more than its size asked for: an entry inflating past it is found)
        let want = buf.len().min(self.left.saturating_add(1).min(usize::MAX as u64) as usize);
        let n = match &mut self.inner {
            Body::Stored(s) => s.read(&mut buf[..want])?,
            Body::Deflated(d) => d.read(&mut buf[..want])?,
        };
        let fail = |e: Error| to_io(e.within(&self.label));
        if n as u64 > self.left {
            return Err(fail(Error::TooLarge(format!("it inflates past its size ({} bytes)", self.size))));
        }
        self.left -= n as u64;
        self.crc.update(&buf[..n]);
        if n == 0 {
            if self.left != 0 {
                return Err(fail(Error::Malformed(format!("{} bytes, not its {}", self.size - self.left, self.size))));
            }
            if self.crc.value() != self.expected_crc {
                return Err(fail(Error::Malformed("its CRC-32 is wrong".into())));
            }
        }
        Ok(n)
    }
}

impl ZipReader {
    /// The zip in the file at `path`, read from it as its entries are asked for.
    pub fn open(path: &Path) -> Result<ZipReader, Error> {
        let label = path.display().to_string();
        let file = File::open(path).map_err(|e| Error::Io(format!("{label}: {e}")))?;
        let len = file.metadata().map_err(|e| Error::Io(format!("{label}: {e}")))?.len();
        ZipReader::read(Source::File { file: FileAt::new(file), len }, label)
    }

    /// The zip `bytes` are.
    pub fn new(bytes: Vec<u8>) -> Result<ZipReader, Error> {
        ZipReader::read(Source::Bytes(bytes), "zip".into())
    }

    fn read(source: Source, label: String) -> Result<ZipReader, Error> {
        let (entries, stored) = match central_directory(&source) {
            Ok(found) => found,
            Err(e) => return Err(e.within(&label)),
        };
        let mut zip = ZipReader { label, source, entries, stored };
        // (a link's target is its data: read now, so that the list says it)
        for i in 0..zip.entries.len() {
            if zip.entries[i].kind == EntryKind::Symlink(String::new()) {
                if zip.entries[i].size > LONGEST_LINK {
                    return Err(Error::Malformed(format!("{}: a link's target over 4096 bytes", zip.entries[i].path))
                        .within(&zip.label));
                }
                let target = String::from_utf8(zip.data(i)?).map_err(|_| {
                    Error::Malformed(format!("{}: {}: a link's target isn't UTF-8", zip.label, zip.entries[i].path))
                })?;
                zip.entries[i].kind = EntryKind::Symlink(target);
            }
        }
        Ok(zip)
    }

    /// Its entries, in the archive's order (its top folder itself, `./`, left out).
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The names (as the archive has them: a folder's ends in `/`) of its entries under `prefix` ending in `suffix`,
    /// sorted.
    pub fn names(&self, prefix: &str, suffix: &str) -> Vec<String> {
        let mut names: Vec<String> = self
            .stored
            .iter()
            .filter(|s| s.name.starts_with(prefix) && s.name.ends_with(suffix))
            .map(|s| s.name.clone())
            .collect();
        names.sort();
        names
    }

    /// Every entry's name as the archive has it, in the archive's order.
    pub fn all_names(&self) -> Vec<String> {
        self.stored.iter().map(|s| s.name.clone()).collect()
    }

    /// Whether the entry `name` (its name in the archive, or its path) is compressed in the archive.
    pub fn deflated(&self, name: &str) -> bool {
        self.index(name).is_some_and(|i| self.stored[i].method != 0)
    }

    /// The entry `name`'s (its name in the archive, or its path) text (UTF-8).
    pub fn text(&self, name: &str) -> Result<String, Error> {
        String::from_utf8(self.bytes(name)?)
            .map_err(|_| Error::Malformed(format!("{}: entry {name} isn't UTF-8", self.label)))
    }

    /// The entry `name`'s (its name in the archive, or its path) bytes, inflated.
    pub fn bytes(&self, name: &str) -> Result<Vec<u8>, Error> {
        let i = self.index(name).ok_or_else(|| Error::Malformed(format!("{}: no entry {name}", self.label)))?;
        self.data(i)
    }

    /// The bytes of the entry at `index` of [`ZipReader::entries`], inflated and checked against its CRC-32 and
    /// size (a folder's are none, a link's its target).
    pub fn data(&self, index: usize) -> Result<Vec<u8>, Error> {
        let size = usize::try_from(self.entries[index].size).map_err(|_| {
            Error::TooLarge("over this machine's memory".into())
                .within(&format!("{}: entry {}", self.label, self.stored[index].name))
        })?;
        let mut reader = self.reader(index)?;
        let mut out = Vec::with_capacity(size.min(64 << 20));
        reader.read_to_end(&mut out).map_err(crate::from_io)?;
        Ok(out)
    }

    /// The entry at `index` of [`ZipReader::entries`] as a stream: inflated as it is read, checked against its size
    /// and CRC-32 at its end (an error of kind `InvalidData` holding the [`Error`]: [`crate::from_io`]).
    pub fn reader(&self, index: usize) -> Result<EntryReader<'_>, Error> {
        let (entry, s) = (&self.entries[index], &self.stored[index]);
        let label = format!("{}: entry {}", self.label, s.name);
        let fail = |e: Error| e.within(&label);
        let bad = || fail(Error::Malformed("its data can't be read".into()));
        if s.flags & 1 != 0 {
            return Err(fail(Error::Unsupported("it is encrypted".into())));
        }
        let header = self.source.read(s.local_header, 30).map_err(|_| bad())?;
        if u32_at(&header, 0) != Some(LOCAL) {
            return Err(bad());
        }
        let name_len = u64::from(u16_at(&header, 26).ok_or_else(bad)?);
        let extra_len = u64::from(u16_at(&header, 28).ok_or_else(bad)?);
        let start = s.local_header + 30 + name_len + extra_len;
        let end = start.checked_add(s.compressed_size).filter(|&e| e <= self.source.len()).ok_or_else(bad)?;
        let span = Span { source: &self.source, at: start, end };
        let inner = match s.method {
            0 => Body::Stored(span),
            8 => Body::Deflated(Box::new(Inflate::new(span, "zip"))),
            m => return Err(fail(Error::Unsupported(format!("it is compressed by method {m}")))),
        };
        Ok(EntryReader { inner, crc: Crc32::new(), expected_crc: s.crc, left: entry.size, size: entry.size, label })
    }

    /// Every entry unpacked into `dir` (made where it isn't; new or empty), kept under it (the crate's
    /// documentation).
    pub fn extract(&self, dir: &Path) -> Result<(), Error> {
        // (an entry's data says the archive already; the other errors are given it here)
        let mut of_data = false;
        let data = |i| self.data(i).map(Into::into).inspect_err(|_| of_data = true);
        crate::extract::extract(&self.entries, data, dir).map_err(|e| if of_data { e } else { e.within(&self.label) })
    }

    pub(crate) fn index(&self, name: &str) -> Option<usize> {
        self.stored.iter().position(|s| s.name == name).or_else(|| self.entries.iter().position(|e| e.path == name))
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at.checked_add(2)?)?.try_into().ok()?))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

fn u64_at(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(b.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// Where the central directory is and how many entries it has: the end record's, or zip64's where it has one.
fn directory_place(source: &Source) -> Result<(u64, u64, usize), Error> {
    let not_zip = || Error::Malformed("not a zip file (no end of central directory record)".into());
    // (the record is 22 bytes and a comment of up to 64 KiB, with zip64's locator of 20 before it)
    let len = source.len();
    let tail_len = len.min(22 + 0xFFFF + 20);
    let tail_start = len - tail_len;
    let b = source.read(tail_start, tail_len as usize)?;
    let last = b.len().checked_sub(22).ok_or_else(not_zip)?;
    let lowest = last.saturating_sub(0xFFFF);
    let eocd = (lowest..=last).rev().find(|&i| u32_at(&b, i) == Some(END)).ok_or_else(not_zip)?;
    let short = || Error::Malformed("the end of central directory record is cut short".into());
    let (disk, directory_disk) = (u16_at(&b, eocd + 4).ok_or_else(short)?, u16_at(&b, eocd + 6).ok_or_else(short)?);
    let mut count = u64::from(u16_at(&b, eocd + 10).ok_or_else(short)?);
    let mut size = u64::from(u32_at(&b, eocd + 12).ok_or_else(short)?);
    let mut offset = u64::from(u32_at(&b, eocd + 16).ok_or_else(short)?);
    let zip64 = eocd.checked_sub(20).filter(|&l| u32_at(&b, l) == Some(END64_LOCATOR));
    if let Some(locator) = zip64 {
        let bad = || Error::Malformed("the zip64 end of central directory record is damaged".into());
        let at = u64_at(&b, locator + 8).ok_or_else(bad)?;
        let record = source.read(at, 56).map_err(|_| bad())?;
        if u32_at(&record, 0) != Some(END64) {
            return Err(bad());
        }
        if u32_at(&b, locator + 16) != Some(1) || u32_at(&record, 16) != Some(0) || u32_at(&record, 20) != Some(0) {
            return Err(Error::Unsupported("a zip split over several disks".into()));
        }
        count = u64_at(&record, 32).ok_or_else(bad)?;
        size = u64_at(&record, 40).ok_or_else(bad)?;
        offset = u64_at(&record, 48).ok_or_else(bad)?;
    } else if disk != 0 || directory_disk != 0 {
        return Err(Error::Unsupported("a zip split over several disks".into()));
    }
    // (a count no directory of that size can hold: a damaged record, not a reason to allocate)
    if count.saturating_mul(46) > size || offset.saturating_add(size) > len {
        return Err(Error::Malformed("the central directory is past the file's end".into()));
    }
    Ok((offset, size, count as usize))
}

/// The entries the central directory lists, each one's path checked, none sharing its data with another (the
/// overlapping zip bomb's way).
fn central_directory(source: &Source) -> Result<(Vec<Entry>, Vec<Stored>), Error> {
    let (offset, size, count) = directory_place(source)?;
    let b = source.read(
        offset,
        usize::try_from(size).map_err(|_| Error::TooLarge("a central directory over this machine's memory".into()))?,
    )?;
    let mut at = 0usize;
    let (mut entries, mut stored) = (Vec::with_capacity(count), Vec::with_capacity(count));
    // (each entry's data: where its local header is, and where its data ends at the least: its header's fixed part
    // and its compressed size after it)
    let mut spans = Vec::with_capacity(count);
    // (the machine's zone, read when an entry first needs it: one with only an MS-DOS time)
    let mut zone: Option<LocalZone> = None;
    for n in 0..count {
        let bad = || Error::Malformed(format!("the central directory's entry {n} is damaged"));
        let b = &b[..];
        if u32_at(b, at) != Some(CENTRAL) {
            return Err(bad());
        }
        let field16 = |o: usize| u16_at(b, at + o).ok_or_else(bad);
        let field32 = |o: usize| u32_at(b, at + o).ok_or_else(bad);
        let (made_by, flags, method) = (field16(4)?, field16(8)?, field16(10)?);
        let (time, date, crc) = (field16(12)?, field16(14)?, field32(16)?);
        let (mut compressed_size, mut size) = (u64::from(field32(20)?), u64::from(field32(24)?));
        let (name_len, extra_len, comment_len) =
            (usize::from(field16(28)?), usize::from(field16(30)?), usize::from(field16(32)?));
        let disk = field16(34)?;
        let external = field32(38)?;
        let mut local_header = u64::from(field32(42)?);
        let name_bytes = b.get(at + 46..at + 46 + name_len).ok_or_else(bad)?;
        let extra = b.get(at + 46 + name_len..at + 46 + name_len + extra_len).ok_or_else(bad)?;
        let mut name = match std::str::from_utf8(name_bytes) {
            Ok(name) => name.to_string(),
            Err(_) => String::from_utf8_lossy(name_bytes).into_owned(),
        };
        // (the UTC times of the extra fields: NTFS's, the extended timestamp's, Info-ZIP's older Unix field's)
        let (mut ntfs, mut ut, mut ux) = (None, None, None);
        // (the extra fields: zip64's sizes and offset, the times, Info-ZIP's Unicode path)
        let mut e = 0;
        while e + 4 <= extra.len() {
            let id = u16::from_le_bytes([extra[e], extra[e + 1]]);
            let len = usize::from(u16::from_le_bytes([extra[e + 2], extra[e + 3]]));
            let field = extra.get(e + 4..e + 4 + len).ok_or_else(bad)?;
            match id {
                0x0001 => {
                    let mut values = field.as_chunks::<8>().0.iter().map(|c| u64::from_le_bytes(*c));
                    let mut wide = |v: &mut u64| -> Result<(), Error> {
                        if *v == 0xFFFF_FFFF {
                            *v = values.next().ok_or_else(bad)?;
                        }
                        Ok(())
                    };
                    wide(&mut size)?;
                    wide(&mut compressed_size)?;
                    wide(&mut local_header)?;
                }
                // (Info-ZIP's extended timestamp: its flags, then the modification time first where bit 0 says so,
                // signed seconds since 1970, UTC)
                0x5455 if field.len() >= 5 && field[0] & 1 != 0 => {
                    ut = Some(i64::from(i32::from_le_bytes(field[1..5].try_into().unwrap())));
                }
                // (NTFS's times, 7-Zip's and Windows': 4 reserved bytes, then tagged attributes; attribute 1's 24
                // bytes the modification, access and creation times, in 100 ns since 1601, UTC)
                0x000A => {
                    let mut a = 4;
                    while a + 4 <= field.len() {
                        let tag = u16::from_le_bytes([field[a], field[a + 1]]);
                        let size = usize::from(u16::from_le_bytes([field[a + 2], field[a + 3]]));
                        if tag == 1 && size >= 8 && a + 12 <= field.len() {
                            let filetime = u64::from_le_bytes(field[a + 4..a + 12].try_into().unwrap());
                            ntfs = Some((filetime / 10_000_000) as i64 - 11_644_473_600);
                            break;
                        }
                        a += 4 + size;
                    }
                }
                // (Info-ZIP's older Unix field, "UX": the access time, then the modification time, seconds since
                // 1970, UTC; the uid and gid after them in a local header. Its newer 0x7855 holds only ids.)
                0x5855 if field.len() >= 8 => {
                    ux = Some(i64::from(i32::from_le_bytes(field[4..8].try_into().unwrap())));
                }
                0x7075 if field.len() > 5 && field[0] == 1 => {
                    let header_crc = u32::from_le_bytes(field[1..5].try_into().unwrap());
                    if let (true, Ok(unicode)) = (header_crc == crc32(name_bytes), std::str::from_utf8(&field[5..])) {
                        name = unicode.to_string();
                    }
                }
                _ => {}
            }
            e += 4 + len;
        }
        let mtime = match ntfs.or(ut).or(ux) {
            Some(utc) => utc,
            None => match crate::dostime::civil_of_dos(time, date) {
                Some(civil) => zone.get_or_insert_with(LocalZone::current).utc_of(civil),
                None => 0,
            },
        }
        .max(0) as u64;
        if disk != 0 && disk != 0xFFFF {
            return Err(Error::Unsupported("a zip split over several disks".into()));
        }
        let path = checked_path(&name)?;
        let unix = made_by >> 8 == 3 && external >> 16 != 0;
        let unix_mode = external >> 16;
        let kind = if name.ends_with('/') || (!unix && external & 0x10 != 0) {
            EntryKind::Directory
        } else if unix {
            match unix_mode & 0o170_000 {
                0o040_000 => EntryKind::Directory,
                0o120_000 => EntryKind::Symlink(String::new()),
                0o100_000 | 0 => EntryKind::File,
                _ => EntryKind::Special,
            }
        } else {
            EntryKind::File
        };
        let mode = match (unix, &kind) {
            (true, _) => unix_mode & 0o7777,
            (false, EntryKind::Directory) => 0o755,
            (false, _) => 0o644,
        };
        at += 46 + name_len + extra_len + comment_len;
        if path.is_empty() {
            if kind != EntryKind::Directory {
                return Err(Error::Malformed(format!("{name:?}: a file without a name")));
            }
            continue;
        }
        let size = if kind == EntryKind::Directory { 0 } else { size };
        entries.push(Entry { path, kind, mode, size, mtime });
        stored.push(Stored { name, flags, method, crc, compressed_size, local_header });
        spans.push((local_header, local_header.saturating_add(30).saturating_add(compressed_size)));
    }
    spans.sort_unstable();
    if spans.windows(2).any(|w| w[0].1 > w[1].0) {
        return Err(Error::Malformed("entries that share their data (a zip bomb's way)".into()));
    }
    Ok((entries, stored))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_isnt_a_zip_is_refused() {
        assert!(matches!(ZipReader::new(Vec::new()), Err(Error::Malformed(_))));
        assert!(matches!(ZipReader::new(vec![0; 100]), Err(Error::Malformed(_))));
        // (an end record claiming more entries than its directory holds)
        let mut end = 0x0605_4b50u32.to_le_bytes().to_vec();
        end.extend_from_slice(&[0, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF, 10, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert!(matches!(ZipReader::new(end), Err(Error::Malformed(_))));
    }
}
