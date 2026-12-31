//! [`create`] (feature `write`, and each format's own): an archive made of files and folders as a file manager makes
//! one — each source with all it holds under its own name, its entries' modes and times with them, a link as a
//! link; the observer told and asked throughout; the archive written under a hidden part name and given its name
//! only when whole (the first free one, "name (2).zip", where its own was taken meanwhile).
//!
//! - zip: each file deflated (stored where it is empty), its Unix mode in the external attributes and its time in
//!   an extended timestamp (Info-ZIP's way, so `unzip` and bsdtar restore both), a link's target as its data,
//!   zip64's records where an entry or the archive is past 4 GiB or 65535 entries; names in UTF-8.
//! - tar: POSIX ustar headers, a pax extended header before one whose path, link, size, time or ids don't fit
//!   ustar's fields; its uid and gid kept (Unix), no user or group names.
//! - `.tar.gz` / `.tar.xz` / `.tar.zst`: the tar through [`crate::gzip::GzEncoder`], [`crate::xz::XzEncoder`],
//!   [`crate::zstd::ZstdEncoder`]; a single `.gz` / `.xz` / `.zst` of one file the same.

use std::fs::{self, File, Metadata};
use std::io::{self, BufWriter, Read, Write};
#[cfg(all(feature = "write", feature = "zip"))]
use std::io::{Seek, SeekFrom};
use std::path::{Path, PathBuf};

use crate::format::Compression;
use crate::ops::{ErrorAnswer, Failure, Observer, Part, Progress, Report, free_name, part_name};
use crate::{Error, Format};

/// How [`create`] writes.
///
/// Kotlin: `CreateOptions()`, changed as `CreateOptions().withLevel(9u)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateOptions {
    /// The compression's level: deflate's and gzip's 0 to 9 (6 by default), xz's preset 0 to 9 (6), Zstandard's 1
    /// to 9 (3); `None` each one's default.
    pub level: Option<u32>,
    /// The suffix of the hidden part name the archive is written under until it is whole (`.<name>.<suffix>`).
    pub part_suffix: String,
}

impl Default for CreateOptions {
    fn default() -> CreateOptions {
        CreateOptions { level: None, part_suffix: "part".into() }
    }
}

impl CreateOptions {
    /// These options with [`CreateOptions::level`] set.
    pub fn with_level(self, level: u32) -> CreateOptions {
        CreateOptions { level: Some(level), ..self }
    }

    /// These options with [`CreateOptions::part_suffix`] set.
    pub fn with_part_suffix(self, part_suffix: String) -> CreateOptions {
        CreateOptions { part_suffix, ..self }
    }
}

/// [`CreateOptions::default`] as Kotlin writes it: `CreateOptions()`.
#[allow(non_snake_case)]
pub fn CreateOptions() -> CreateOptions {
    CreateOptions::default()
}

/// How big the read pieces of a file are.
const PIECE: usize = 1 << 20;

/// An entry going into the archive: where it is, its name in it (`/`-separated, a folder's without one at its end),
/// and what it is.
struct Item {
    path: PathBuf,
    name: String,
    meta: Metadata,
}

/// `sources` (files, folders, links: each with all it holds, under its own name) made into the archive `target`,
/// of `format` ([`Format::can_create`]; a single `.gz`, `.xz` or `.zst` of one file), `observer` told and asked
/// throughout. [`Report::placed`] is the archive's path (a free one where `target` was taken).
pub fn create(
    sources: &[impl AsRef<Path>],
    target: impl AsRef<Path>,
    format: Format,
    options: &CreateOptions,
    observer: &dyn Observer,
) -> Result<Report, Failure> {
    let target = target.as_ref();
    let single = matches!(format, Format::Gz | Format::Xz | Format::Zst);
    if !format.is_available() || !cfg!(feature = "write") {
        return Err(Failure::of(
            target,
            Error::Unsupported(format!("{format:?}: its features aren't on in this build")),
        ));
    }
    let mut packer = Packer { observer, progress: Progress::default(), report: Report::default() };
    let items = packer.gather(sources)?;
    if single && !(items.len() == 1 && items[0].meta.is_file()) {
        return Err(Failure::of(
            target,
            Error::Unsupported(format!("{format:?} holds one file, not {} entries or a folder", items.len())),
        ));
    }
    packer.progress.items_total = items.len() as u64;
    packer.progress.bytes_total = items.iter().filter(|i| i.meta.is_file()).map(|i| i.meta.len()).sum();
    observer.progress(&packer.progress);
    let part = Part(part_name(target, &options.part_suffix));
    let file = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&part.0)
        .map_err(|e| Failure::of(target, Error::Io(e.to_string())))?;
    let archive_error = |e: io::Error| Failure::of(target, crate::from_io(e));
    let out = BufWriter::new(file);
    let file = match format {
        #[cfg(all(feature = "write", feature = "zip"))]
        Format::Zip => packer.zip(out, &items, options.level.unwrap_or(6))?,
        _ if single => packer.single(out, &items[0], format.compression(), options.level)?,
        _ => packer.tar(out, &items, format.compression(), options.level)?,
    };
    // (the file closed before it is renamed)
    file.into_inner().map_err(|e| archive_error(e.into_error()))?.sync_all().map_err(archive_error)?;
    // (a name taken meanwhile: kept, the archive under a free one)
    let target = if fs::symlink_metadata(target).is_ok() { free_name(target) } else { target.to_path_buf() };
    part.finish(&target).map_err(|e| Failure::of(&target, Error::Io(e.to_string())))?;
    packer.progress.current = None;
    observer.progress(&packer.progress);
    packer.report.placed.push(target);
    Ok(packer.report)
}

struct Packer<'a> {
    observer: &'a dyn Observer,
    progress: Progress,
    report: Report,
}

/// Where the archive is written: its bytes counted (a zip's offsets).
#[cfg(all(feature = "write", feature = "zip"))]
struct Counted<W> {
    inner: W,
    at: u64,
}

#[cfg(all(feature = "write", feature = "zip"))]
impl<W: Write> Write for Counted<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.at += n as u64;
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn write_error(e: io::Error) -> Failure {
    Failure::of(PathBuf::new(), crate::from_io(e))
}

/// An entry's permissions as the archive keeps them.
#[cfg(unix)]
fn mode_of(meta: &Metadata) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o7777
}

#[cfg(not(unix))]
fn mode_of(meta: &Metadata) -> u32 {
    if meta.is_dir() { 0o755 } else { 0o644 }
}

/// An entry's owner (uid, gid): its own on Unix, root elsewhere.
#[cfg(unix)]
fn owner_of(meta: &Metadata) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    (u64::from(meta.uid()), u64::from(meta.gid()))
}

#[cfg(not(unix))]
fn owner_of(_: &Metadata) -> (u64, u64) {
    (0, 0)
}

fn mtime_of(meta: &Metadata) -> i64 {
    match meta.modified().ok().map(|t| t.duration_since(std::time::UNIX_EPOCH)) {
        Some(Ok(d)) => d.as_secs() as i64,
        Some(Err(e)) => -(e.duration().as_secs() as i64),
        None => 0,
    }
}

impl Packer<'_> {
    fn stop_if_cancelled(&self) -> Result<(), Failure> {
        if self.observer.cancelled() { Err(Failure::Cancelled) } else { Ok(()) }
    }

    /// What to do with `path`, which can't be read: true to try again, false to leave it.
    fn ask_error(&mut self, path: &Path, error: io::Error) -> Result<bool, Failure> {
        let error = Error::Io(format!("{}: {error}", path.display()));
        match self.observer.error(path, &error) {
            ErrorAnswer::Retry => Ok(true),
            ErrorAnswer::Skip => {
                self.report.skipped += 1;
                Ok(false)
            }
            ErrorAnswer::Abort => Err(Failure::of(path, error)),
        }
    }

    /// Every entry of `sources`, a folder before what it holds (in name order).
    fn gather(&mut self, sources: &[impl AsRef<Path>]) -> Result<Vec<Item>, Failure> {
        let mut items = Vec::new();
        for source in sources {
            let source = source.as_ref();
            let Some(name) = source.file_name() else { continue };
            self.walk(source, name.to_string_lossy().into_owned(), &mut items)?;
        }
        Ok(items)
    }

    fn walk(&mut self, path: &Path, name: String, items: &mut Vec<Item>) -> Result<(), Failure> {
        self.stop_if_cancelled()?;
        let meta = loop {
            match fs::symlink_metadata(path) {
                Ok(meta) => break meta,
                Err(error) => {
                    if !self.ask_error(path, error)? {
                        return Ok(());
                    }
                }
            }
        };
        let dir = meta.is_dir();
        items.push(Item { path: path.to_path_buf(), name: name.clone(), meta });
        if !dir {
            return Ok(());
        }
        let mut inside = loop {
            match fs::read_dir(path)
                .and_then(|list| list.map(|e| e.map(|e| e.file_name())).collect::<io::Result<Vec<_>>>())
            {
                Ok(names) => break names,
                Err(error) => {
                    if !self.ask_error(path, error)? {
                        return Ok(());
                    }
                }
            }
        };
        inside.sort();
        for child in inside {
            let child_name = format!("{name}/{}", child.to_string_lossy());
            self.walk(&path.join(&child), child_name, items)?;
        }
        Ok(())
    }

    /// `item` as it starts: the entry it is at told.
    fn begin(&mut self, item: &Item) -> Result<(), Failure> {
        self.stop_if_cancelled()?;
        self.progress.current = Some(item.path.clone());
        self.observer.progress(&self.progress);
        Ok(())
    }

    fn done(&mut self) {
        self.progress.items_done += 1;
        self.observer.progress(&self.progress);
    }

    /// A file opened to be read; none when it is left (what it would have counted counted done).
    fn open(&mut self, item: &Item) -> Result<Option<File>, Failure> {
        loop {
            match File::open(&item.path) {
                Ok(file) => return Ok(Some(file)),
                Err(error) => {
                    if !self.ask_error(&item.path, error)? {
                        self.progress.bytes_done += item.meta.len();
                        self.done();
                        return Ok(None);
                    }
                }
            }
        }
    }

    /// A link's target, as text with `/` separators; none when it is left.
    fn link(&mut self, item: &Item) -> Result<Option<String>, Failure> {
        loop {
            match fs::read_link(&item.path) {
                Ok(to) => return Ok(Some(to.to_string_lossy().replace('\\', "/"))),
                Err(error) => {
                    if !self.ask_error(&item.path, error)? {
                        self.done();
                        return Ok(None);
                    }
                }
            }
        }
    }

    /// `file`'s first `size` bytes written to `out` piece by piece, each piece told, stopping when asked to (a file
    /// that shrank meanwhile an error; one that grew cut at the size its header says).
    fn pour(&mut self, item: &Item, file: File, size: u64, out: &mut dyn Write) -> Result<(), Failure> {
        let mut piece = vec![0u8; PIECE.min(size.max(1) as usize)];
        let mut file = file.take(size);
        let mut left = size;
        while left > 0 {
            self.stop_if_cancelled()?;
            let read = file.read(&mut piece).map_err(|e| Failure::of(&item.path, Error::Io(e.to_string())))?;
            if read == 0 {
                return Err(Failure::of(&item.path, Error::Io("it shrank as it was read".into())));
            }
            out.write_all(&piece[..read]).map_err(write_error)?;
            left -= read as u64;
            self.progress.bytes_done += read as u64;
            self.observer.progress(&self.progress);
        }
        Ok(())
    }

    // ---- zip -------------------------------------------------------------------------------------------------------

    #[cfg(all(feature = "write", feature = "zip"))]
    fn zip(&mut self, out: BufWriter<File>, items: &[Item], level: u32) -> Result<BufWriter<File>, Failure> {
        let mut out = Counted { inner: out, at: 0 };
        let mut central = Vec::new();
        let mut count = 0u64;
        for item in items {
            self.begin(item)?;
            let mode = mode_of(&item.meta);
            let mtime = mtime_of(&item.meta);
            let (unix_mode, attributes, name, data): (u32, u32, String, ZipData) = if item.meta.is_dir() {
                (0o040_000 | mode, 0x10, format!("{}/", item.name), ZipData::None)
            } else if item.meta.is_symlink() {
                let Some(to) = self.link(item)? else { continue };
                (0o120_000 | 0o777, 0, item.name.clone(), ZipData::Bytes(to.into_bytes()))
            } else if item.meta.is_file() {
                let Some(file) = self.open(item)? else { continue };
                (0o100_000 | mode, 0, item.name.clone(), ZipData::File(file, item.meta.len()))
            } else {
                // (a device, a pipe, a socket: not something an archive holds)
                self.report.skipped += 1;
                self.done();
                continue;
            };
            let entry = self.zip_entry(&mut out, item, &name, mtime, data, level)?;
            let wide = entry.size >= 0xFFFF_FFFF || entry.compressed >= 0xFFFF_FFFF || entry.offset >= 0xFFFF_FFFF;
            // (the central directory's record)
            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            // (made by: Unix, 3.0; needed: 2.0, or 4.5 for zip64)
            central.extend_from_slice(&((3u16 << 8) | 30).to_le_bytes());
            central.extend_from_slice(&(if wide { 45u16 } else { 20 }).to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&entry.method.to_le_bytes());
            central.extend_from_slice(&entry.dos_time.to_le_bytes());
            central.extend_from_slice(&entry.dos_date.to_le_bytes());
            central.extend_from_slice(&entry.crc.to_le_bytes());
            let clamp = |v: u64| if wide { 0xFFFF_FFFFu32 } else { v as u32 };
            central.extend_from_slice(&clamp(entry.compressed).to_le_bytes());
            central.extend_from_slice(&clamp(entry.size).to_le_bytes());
            let mut extra = ut_field(mtime, false);
            if wide {
                extra.extend_from_slice(&0x0001u16.to_le_bytes());
                extra.extend_from_slice(&24u16.to_le_bytes());
                for v in [entry.size, entry.compressed, entry.offset] {
                    extra.extend_from_slice(&v.to_le_bytes());
                }
            }
            central.extend_from_slice(&(name.len() as u16).to_le_bytes());
            central.extend_from_slice(&(extra.len() as u16).to_le_bytes());
            central.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
            central.extend_from_slice(&((unix_mode << 16) | attributes).to_le_bytes());
            central.extend_from_slice(&clamp(entry.offset).to_le_bytes());
            central.extend_from_slice(name.as_bytes());
            central.extend_from_slice(&extra);
            count += 1;
            self.done();
        }
        let start = out.at;
        out.write_all(&central).map_err(write_error)?;
        let size = central.len() as u64;
        let wide = count >= 0xFFFF || start >= 0xFFFF_FFFF || size >= 0xFFFF_FFFF;
        let mut end = Vec::new();
        if wide {
            let record = out.at;
            end.extend_from_slice(&0x0606_4b50u32.to_le_bytes());
            end.extend_from_slice(&44u64.to_le_bytes());
            end.extend_from_slice(&((3u16 << 8) | 45).to_le_bytes());
            end.extend_from_slice(&45u16.to_le_bytes());
            end.extend_from_slice(&[0; 8]);
            for v in [count, count, size, start] {
                end.extend_from_slice(&v.to_le_bytes());
            }
            end.extend_from_slice(&0x0706_4b50u32.to_le_bytes());
            end.extend_from_slice(&0u32.to_le_bytes());
            end.extend_from_slice(&record.to_le_bytes());
            end.extend_from_slice(&1u32.to_le_bytes());
        }
        end.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        end.extend_from_slice(&[0, 0, 0, 0]);
        let short = |v: u64| if wide { 0xFFFF } else { v as u16 };
        end.extend_from_slice(&short(count).to_le_bytes());
        end.extend_from_slice(&short(count).to_le_bytes());
        end.extend_from_slice(&(if wide { 0xFFFF_FFFF } else { size as u32 }).to_le_bytes());
        end.extend_from_slice(&(if wide { 0xFFFF_FFFF } else { start as u32 }).to_le_bytes());
        end.extend_from_slice(&0u16.to_le_bytes());
        out.write_all(&end).map_err(write_error)?;
        Ok(out.inner)
    }

    /// One entry's local header and data, its CRC-32 and sizes written back into the header once known.
    #[cfg(all(feature = "write", feature = "zip"))]
    fn zip_entry(
        &mut self,
        out: &mut Counted<BufWriter<File>>,
        item: &Item,
        name: &str,
        mtime: i64,
        data: ZipData,
        level: u32,
    ) -> Result<ZipEntry, Failure> {
        let offset = out.at;
        let (dos_time, dos_date) = dos_time(mtime);
        let (method, known) = match &data {
            ZipData::None => (0u16, 0u64),
            ZipData::Bytes(b) => (0, b.len() as u64),
            ZipData::File(_, 0) => (0, 0),
            ZipData::File(_, size) => (8, *size),
        };
        // (zip64's extra field where the file could pass 4 GiB: its sizes written back into it)
        let wide = known >= 0xFFFF_FFFF - (1 << 20) || offset >= 0xFFFF_FFFF;
        let mut header = Vec::new();
        header.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
        header.extend_from_slice(&(if wide { 45u16 } else { 20 }).to_le_bytes());
        header.extend_from_slice(&0x0800u16.to_le_bytes());
        header.extend_from_slice(&method.to_le_bytes());
        header.extend_from_slice(&dos_time.to_le_bytes());
        header.extend_from_slice(&dos_date.to_le_bytes());
        // (the CRC-32 and sizes: written back)
        header.extend_from_slice(&[0; 4]);
        header.extend_from_slice(&(if wide { [0xFF; 8] } else { [0; 8] }));
        let mut extra = ut_field(mtime, true);
        let wide_at = extra.len() + 4;
        if wide {
            extra.extend_from_slice(&0x0001u16.to_le_bytes());
            extra.extend_from_slice(&16u16.to_le_bytes());
            extra.extend_from_slice(&[0; 16]);
        }
        header.extend_from_slice(&(name.len() as u16).to_le_bytes());
        header.extend_from_slice(&(extra.len() as u16).to_le_bytes());
        header.extend_from_slice(name.as_bytes());
        header.extend_from_slice(&extra);
        out.write_all(&header).map_err(write_error)?;
        let data_start = out.at;
        let mut crc = crate::Crc32::new();
        let size = match data {
            ZipData::None => 0,
            ZipData::Bytes(b) => {
                crc.update(&b);
                out.write_all(&b).map_err(write_error)?;
                b.len() as u64
            }
            ZipData::File(file, size) => {
                struct Crc<'w, W> {
                    out: &'w mut W,
                    crc: &'w mut crate::Crc32,
                }
                impl<W: Write> Write for Crc<'_, W> {
                    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                        let n = self.out.write(buf)?;
                        self.crc.update(&buf[..n]);
                        Ok(n)
                    }
                    fn flush(&mut self) -> io::Result<()> {
                        self.out.flush()
                    }
                }
                if method == 8 {
                    let mut deflate = crate::deflate::Deflate::new(&mut *out, level.min(9) as u8);
                    self.pour(item, file, size, &mut Crc { out: &mut deflate, crc: &mut crc })?;
                    deflate.finish().map_err(write_error)?;
                } else {
                    self.pour(item, file, size, &mut Crc { out: &mut *out, crc: &mut crc })?;
                }
                size
            }
        };
        let compressed = out.at - data_start;
        if !wide && (size >= 0xFFFF_FFFF || compressed >= 0xFFFF_FFFF) {
            return Err(Failure::of(&item.path, Error::Io("it grew past 4 GiB as it was read".into())));
        }
        // (the header's CRC-32 and sizes written back)
        let end = out.at;
        let inner = &mut out.inner;
        let mut back = |at: u64, bytes: &[u8]| -> io::Result<()> {
            inner.seek(SeekFrom::Start(at))?;
            inner.write_all(bytes)
        };
        let mut sizes = crc.value().to_le_bytes().to_vec();
        if wide {
            sizes.extend_from_slice(&[0xFF; 8]);
        } else {
            sizes.extend_from_slice(&(compressed as u32).to_le_bytes());
            sizes.extend_from_slice(&(size as u32).to_le_bytes());
        }
        back(offset + 14, &sizes).map_err(write_error)?;
        if wide {
            let mut both = size.to_le_bytes().to_vec();
            both.extend_from_slice(&compressed.to_le_bytes());
            back(offset + 30 + name.len() as u64 + wide_at as u64, &both).map_err(write_error)?;
        }
        inner.seek(SeekFrom::Start(end)).map_err(write_error)?;
        Ok(ZipEntry { offset, size, compressed, crc: crc.value(), method, dos_time, dos_date })
    }

    // ---- tar -------------------------------------------------------------------------------------------------------

    /// The tar of `items`, compressed as `compression` says.
    fn tar(
        &mut self,
        out: BufWriter<File>,
        items: &[Item],
        compression: Compression,
        level: Option<u32>,
    ) -> Result<BufWriter<File>, Failure> {
        let mut encoder = Encoder::new(out, compression, level).map_err(write_error)?;
        for item in items {
            self.begin(item)?;
            let mode = mode_of(&item.meta);
            let mtime = mtime_of(&item.meta);
            let owner = owner_of(&item.meta);
            if item.meta.is_dir() {
                tar_header(&mut encoder, &format!("{}/", item.name), b'5', mode, 0, mtime, owner, "")
                    .map_err(write_error)?;
            } else if item.meta.is_symlink() {
                let Some(to) = self.link(item)? else { continue };
                tar_header(&mut encoder, &item.name, b'2', 0o777, 0, mtime, owner, &to).map_err(write_error)?;
            } else if item.meta.is_file() {
                let Some(file) = self.open(item)? else { continue };
                let size = item.meta.len();
                tar_header(&mut encoder, &item.name, b'0', mode, size, mtime, owner, "").map_err(write_error)?;
                self.pour(item, file, size, &mut encoder)?;
                let padding = (512 - size % 512) % 512;
                encoder.write_all(&vec![0; padding as usize]).map_err(write_error)?;
            } else {
                self.report.skipped += 1;
                self.done();
                continue;
            }
            self.done();
        }
        encoder.write_all(&[0; 1024]).map_err(write_error)?;
        encoder.finish().map_err(write_error)
    }

    /// One file compressed as `compression` says (a single `.gz`, `.xz` or `.zst`).
    fn single(
        &mut self,
        out: BufWriter<File>,
        item: &Item,
        compression: Compression,
        level: Option<u32>,
    ) -> Result<BufWriter<File>, Failure> {
        let mut encoder = Encoder::new(out, compression, level).map_err(write_error)?;
        self.begin(item)?;
        if let Some(file) = self.open(item)? {
            self.pour(item, file, item.meta.len(), &mut encoder)?;
            self.done();
        }
        encoder.finish().map_err(write_error)
    }
}

/// What a zip entry holds.
#[cfg(all(feature = "write", feature = "zip"))]
enum ZipData {
    None,
    Bytes(Vec<u8>),
    File(File, u64),
}

/// A zip entry written: what its central directory record says of it.
#[cfg(all(feature = "write", feature = "zip"))]
struct ZipEntry {
    offset: u64,
    size: u64,
    compressed: u64,
    crc: u32,
    method: u16,
    dos_time: u16,
    dos_date: u16,
}

/// Info-ZIP's extended timestamp (`UT`): the modification time (the central directory's the same, without the
/// others).
#[cfg(all(feature = "write", feature = "zip"))]
fn ut_field(mtime: i64, _local: bool) -> Vec<u8> {
    let mut f = 0x5455u16.to_le_bytes().to_vec();
    f.extend_from_slice(&5u16.to_le_bytes());
    f.push(1);
    f.extend_from_slice(&(mtime.clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32).to_le_bytes());
    f
}

/// MS-DOS's date and time of `secs` (UTC), as zip's headers keep them (1980 to 2107).
#[cfg(all(feature = "write", feature = "zip"))]
fn dos_time(secs: i64) -> (u16, u16) {
    let secs = secs.clamp(315_532_800, 4_354_819_199);
    let (days, rest) = (secs.div_euclid(86_400), secs.rem_euclid(86_400));
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    let time = ((rest / 3600) << 11) as u16 | (((rest % 3600) / 60) << 5) as u16 | ((rest % 60) / 2) as u16;
    let date = (((y - 1980) as u16) << 9) | ((m as u16) << 5) | d as u16;
    (time, date)
}

/// The tar's stream: written as is, or through a compressor.
enum Encoder {
    None(BufWriter<File>),
    #[cfg(all(feature = "write", feature = "gz"))]
    Gz(crate::gzip::GzEncoder<BufWriter<File>>),
    #[cfg(all(feature = "write", feature = "xz"))]
    Xz(Box<crate::xz::XzEncoder<BufWriter<File>>>),
    #[cfg(all(feature = "write", feature = "zst"))]
    Zst(Box<crate::zstd::ZstdEncoder<BufWriter<File>>>),
}

impl Encoder {
    fn new(out: BufWriter<File>, compression: Compression, level: Option<u32>) -> io::Result<Encoder> {
        let _ = level;
        Ok(match compression {
            Compression::None => Encoder::None(out),
            #[cfg(all(feature = "write", feature = "gz"))]
            Compression::Gz => Encoder::Gz(crate::gzip::GzEncoder::new(out, level.unwrap_or(6))?),
            #[cfg(all(feature = "write", feature = "xz"))]
            Compression::Xz => Encoder::Xz(Box::new(crate::xz::XzEncoder::new(out, level.unwrap_or(6))?)),
            #[cfg(all(feature = "write", feature = "zst"))]
            Compression::Zst => Encoder::Zst(Box::new(crate::zstd::ZstdEncoder::new(out, level.unwrap_or(3)))),
            #[allow(unreachable_patterns)]
            other => {
                return Err(crate::to_io(Error::Unsupported(format!(
                    "{other:?}, whose feature isn't on in this build"
                ))));
            }
        })
    }

    fn finish(self) -> io::Result<BufWriter<File>> {
        match self {
            Encoder::None(w) => Ok(w),
            #[cfg(all(feature = "write", feature = "gz"))]
            Encoder::Gz(e) => e.finish(),
            #[cfg(all(feature = "write", feature = "xz"))]
            Encoder::Xz(e) => e.finish(),
            #[cfg(all(feature = "write", feature = "zst"))]
            Encoder::Zst(e) => e.finish(),
        }
    }
}

impl Write for Encoder {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Encoder::None(w) => w.write(buf),
            #[cfg(all(feature = "write", feature = "gz"))]
            Encoder::Gz(e) => e.write(buf),
            #[cfg(all(feature = "write", feature = "xz"))]
            Encoder::Xz(e) => e.write(buf),
            #[cfg(all(feature = "write", feature = "zst"))]
            Encoder::Zst(e) => e.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Encoder::None(w) => w.flush(),
            #[cfg(all(feature = "write", feature = "gz"))]
            Encoder::Gz(e) => e.flush(),
            #[cfg(all(feature = "write", feature = "xz"))]
            Encoder::Xz(e) => e.flush(),
            #[cfg(all(feature = "write", feature = "zst"))]
            Encoder::Zst(e) => e.flush(),
        }
    }
}

/// A pax record (`<length> <key>=<value>\n`, its length counting itself).
fn pax_record(key: &str, value: &str) -> String {
    let body = format!(" {key}={value}\n");
    let mut n = body.len() + 1;
    while format!("{n}").len() + body.len() != n {
        n = format!("{n}").len() + body.len();
    }
    format!("{n}{body}")
}

/// A ustar header (512 bytes) of what fits its fields.
#[allow(clippy::too_many_arguments)]
fn ustar(
    name: &[u8],
    prefix: &[u8],
    flag: u8,
    mode: u32,
    size: u64,
    mtime: u64,
    owner: (u64, u64),
    link: &[u8],
) -> [u8; 512] {
    let octal = |field: &mut [u8], value: u64| {
        let digits = field.len() - 1;
        let text = format!("{value:0digits$o}");
        field[..digits].copy_from_slice(&text.as_bytes()[text.len() - digits..]);
        field[digits] = 0;
    };
    let mut h = [0u8; 512];
    h[..name.len()].copy_from_slice(name);
    octal(&mut h[100..108], u64::from(mode));
    octal(&mut h[108..116], owner.0);
    octal(&mut h[116..124], owner.1);
    octal(&mut h[124..136], size);
    octal(&mut h[136..148], mtime);
    h[156] = flag;
    h[157..157 + link.len()].copy_from_slice(link);
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    h[345..345 + prefix.len()].copy_from_slice(prefix);
    h[148..156].copy_from_slice(b"        ");
    let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    h
}

/// `path` as ustar's name and prefix fields, where it fits them.
fn split_path(path: &str) -> Option<(&str, &str)> {
    if path.len() <= 100 {
        return Some((path, ""));
    }
    path.char_indices()
        .filter(|&(i, c)| c == '/' && i <= 155 && path.len() - i - 1 <= 100 && i > 0)
        .map(|(i, _)| (&path[i + 1..], &path[..i]))
        .next()
}

/// An entry's header: a pax extended header before it where its path, link, size, time or ids don't fit ustar's.
#[allow(clippy::too_many_arguments)]
fn tar_header(
    out: &mut dyn Write,
    path: &str,
    flag: u8,
    mode: u32,
    size: u64,
    mtime: i64,
    owner: (u64, u64),
    link: &str,
) -> io::Result<()> {
    let mut records = String::new();
    let split = split_path(path);
    if split.is_none() {
        records += &pax_record("path", path);
    }
    if link.len() > 100 {
        records += &pax_record("linkpath", link);
    }
    const OCTAL_11: u64 = 0o77_777_777_777;
    if size > OCTAL_11 {
        records += &pax_record("size", &size.to_string());
    }
    if !(0..=OCTAL_11 as i64).contains(&mtime) {
        records += &pax_record("mtime", &mtime.to_string());
    }
    if owner.0 > 0o7_777_777 {
        records += &pax_record("uid", &owner.0.to_string());
    }
    if owner.1 > 0o7_777_777 {
        records += &pax_record("gid", &owner.1.to_string());
    }
    let cut = |s: &str, n: usize| -> String {
        let mut end = s.len().min(n);
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        s[..end].to_string()
    };
    if !records.is_empty() {
        let name = format!("PaxHeaders/{}", cut(path.rsplit('/').next().unwrap_or(path), 80));
        out.write_all(&ustar(
            name.as_bytes(),
            b"",
            b'x',
            0o644,
            records.len() as u64,
            mtime.clamp(0, OCTAL_11 as i64) as u64,
            (0, 0),
            b"",
        ))?;
        out.write_all(records.as_bytes())?;
        out.write_all(&vec![0; (512 - records.len() % 512) % 512])?;
    }
    let (name, prefix) = split.map_or_else(|| (cut(path, 100), String::new()), |(n, p)| (n.to_string(), p.to_string()));
    let owner = (owner.0.min(0o7_777_777), owner.1.min(0o7_777_777));
    out.write_all(&ustar(
        name.as_bytes(),
        prefix.as_bytes(),
        flag,
        mode,
        size.min(OCTAL_11),
        mtime.clamp(0, OCTAL_11 as i64) as u64,
        owner,
        cut(link, 100).as_bytes(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pax_records_count_their_own_length() {
        assert_eq!(pax_record("path", "a"), "9 path=a\n");
        let long = "x".repeat(95);
        let r = pax_record("path", &long);
        assert_eq!(r.len(), r.split(' ').next().unwrap().parse::<usize>().unwrap());
    }

    #[cfg(all(feature = "write", feature = "zip"))]
    #[test]
    fn dos_times_are_clamped_to_their_range() {
        assert_eq!(dos_time(0), (0, (1 << 5) | 1));
        // (2025-12-01 13:45:30)
        assert_eq!(dos_time(1_764_596_730), ((13 << 11) | (45 << 5) | 15, ((2025 - 1980) << 9) | (12 << 5) | 1));
    }
}
