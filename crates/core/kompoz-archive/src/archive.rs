//! [`Archive`]: any archive this build reads (none without a format's feature: [`Format::is_available`] says),
//! opened by its first bytes, listed like a folder, one file of it read, and one entry, a selection or all of it
//! unpacked as a file manager does.

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::{Path, PathBuf};

use crate::extract::{self, DataSource, Item, Run};
use crate::format::{Compression, compression_of};
use crate::ops::{Failure, Observer, Progress, Report, Silent};
use crate::{Entry, EntryKind, Error, Format};

/// What an [`Archive`] takes on at most: the guard against an archive (a zip bomb) that unpacks to far more than
/// it is, or asks for more memory than it should.
///
/// Kotlin: `Limits()`, changed as `Limits().withMaxSize(…)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// The bytes all its entries unpack to (their sizes declared, and what decoding a compressed tar gives).
    pub max_size: u64,
    /// How many entries it has.
    pub max_entries: u64,
    /// The memory a Zstandard window or an xz dictionary may ask for.
    pub max_window: u64,
}

impl Default for Limits {
    /// 64 GiB unpacked, a million entries, a window of 128 MiB (zstd's and `xz -9e`'s fit).
    fn default() -> Limits {
        Limits { max_size: 64 << 30, max_entries: 1 << 20, max_window: 128 << 20 }
    }
}

/// How [`Archive::extract`] places what it unpacks.
///
/// Kotlin: `ExtractOptions()`, changed as `ExtractOptions().withFullPaths(true)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExtractOptions {
    /// Each selected entry under its own name in the target (`false`, as a file manager drags it out: `a/b/c`
    /// selected is `c`), or under its whole path in the archive (`true`: `a/b/c`).
    pub full_paths: bool,
    /// The suffix of the hidden part name a file is written under until it is whole (`.<name>.<suffix>`).
    pub part_suffix: String,
}

impl Default for ExtractOptions {
    fn default() -> ExtractOptions {
        ExtractOptions { full_paths: false, part_suffix: "part".into() }
    }
}

impl ExtractOptions {
    /// These options with [`ExtractOptions::full_paths`] set.
    pub fn with_full_paths(self, full_paths: bool) -> ExtractOptions {
        ExtractOptions { full_paths, ..self }
    }

    /// These options with [`ExtractOptions::part_suffix`] set.
    pub fn with_part_suffix(self, part_suffix: String) -> ExtractOptions {
        ExtractOptions { part_suffix, ..self }
    }
}

impl Limits {
    /// These limits with [`Limits::max_size`] set.
    pub fn with_max_size(self, max_size: u64) -> Limits {
        Limits { max_size, ..self }
    }

    /// These limits with [`Limits::max_entries`] set.
    pub fn with_max_entries(self, max_entries: u64) -> Limits {
        Limits { max_entries, ..self }
    }

    /// These limits with [`Limits::max_window`] set.
    pub fn with_max_window(self, max_window: u64) -> Limits {
        Limits { max_window, ..self }
    }
}

/// [`ExtractOptions::default`] as Kotlin writes it: `ExtractOptions()`.
#[allow(non_snake_case)]
pub fn ExtractOptions() -> ExtractOptions {
    ExtractOptions::default()
}

/// [`Limits::default`] as Kotlin writes it: `Limits()`.
#[allow(non_snake_case)]
pub fn Limits() -> Limits {
    Limits::default()
}

/// An archive opened: its entries (and the folders they imply), and where its data is read from.
pub struct Archive {
    path: PathBuf,
    format: Format,
    limits: Limits,
    entries: Vec<Entry>,
    /// How many of `entries` the archive has (the rest are the folders its paths imply).
    real: usize,
    /// Each folder's entries (by their index), "" the top one's.
    children: BTreeMap<String, Vec<usize>>,
    #[cfg(feature = "zip")]
    zip: Option<crate::zip::ZipReader>,
}

/// A file read with what was read of it told (as progress) and the observer's cancelling asked between pieces.
struct Watched<'a, R> {
    inner: R,
    observer: &'a dyn Observer,
    progress: Progress,
}

impl<R: Read> Read for Watched<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.observer.cancelled() {
            return Err(io::Error::other(Cancelled));
        }
        let n = self.inner.read(buf)?;
        self.progress.bytes_done += n as u64;
        self.observer.progress(&self.progress);
        Ok(n)
    }
}

/// (the cancelling, carried through a decoder as an I/O error)
#[derive(Debug)]
struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// A stream past its limit: an error of kind `InvalidData` holding [`Error::TooLarge`].
struct Limited<R> {
    inner: R,
    left: u64,
}

impl<R: Read> Read for Limited<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if n as u64 > self.left {
            return Err(crate::to_io(Error::TooLarge("it decodes to more than its limit".into())));
        }
        self.left -= n as u64;
        Ok(n)
    }
}

/// `input` decoded as `compression` says, the decoders' memory limited.
fn decoder<'a>(
    compression: Compression,
    input: Box<dyn Read + 'a>,
    limits: &Limits,
) -> Result<Box<dyn Read + 'a>, Error> {
    let _ = limits;
    Ok(match compression {
        Compression::None => input,
        #[cfg(feature = "gz")]
        Compression::Gz => Box::new(crate::gzip::GzDecoder::new(input)),
        #[cfg(feature = "xz")]
        Compression::Xz => Box::new(crate::xz::XzDecoder::new(input).dictionary_limit(limits.max_window)),
        #[cfg(feature = "zst")]
        Compression::Zst => Box::new(crate::zstd::ZstdDecoder::new(input).window_limit(limits.max_window)),
        #[allow(unreachable_patterns)]
        other => return Err(Error::Unsupported(format!("{other:?}, whose feature isn't on in this build"))),
    })
}

/// Whether `block` is a tar header (its checksum right).
fn is_tar_header(block: &[u8]) -> bool {
    if block.len() < 512 || block[..512].iter().all(|&b| b == 0) {
        return block.len() >= 1024 && block[..1024].iter().all(|&b| b == 0);
    }
    let field = &block[148..156];
    let digits: String = field
        .iter()
        .skip_while(|&&c| c == b' ' || c == 0)
        .take_while(|&&c| (b'0'..=b'7').contains(&c))
        .map(|&c| c as char)
        .collect();
    let Ok(stored) = u64::from_str_radix(&digits, 8) else { return false };
    let sum: u64 =
        block[..512].iter().enumerate().map(|(i, &c)| if (148..156).contains(&i) { 32 } else { u64::from(c) }).sum();
    stored == sum
}

/// The failure an I/O error of reading the archive is: the observer's cancelling where it cancelled.
fn io_failure(path: &Path, e: io::Error, observer: &dyn Observer) -> Failure {
    if observer.cancelled() { Failure::Cancelled } else { Failure::of(path, crate::from_io(e)) }
}

impl Archive {
    /// The archive at `path`, of any format this build reads (by its first bytes), with the default [`Limits`].
    pub fn open(path: impl AsRef<Path>) -> Result<Archive, Error> {
        match Archive::open_with(path, Limits::default(), &Silent) {
            Ok(archive) => Ok(archive),
            Err(Failure::Failed { error, .. }) => Err(error),
            Err(Failure::Cancelled) => Err(Error::Io("cancelled".into())),
        }
    }

    /// The same with `limits`; a compressed tar's listing (it is decoded through to list it) told to `observer`
    /// as progress (the archive file's bytes read of all), and cancelled when it says.
    pub fn open_with(path: impl AsRef<Path>, limits: Limits, observer: &dyn Observer) -> Result<Archive, Failure> {
        let path = path.as_ref();
        let fail = |e: Error| Failure::of(path, e);
        let label = path.display().to_string();
        // (the file closed before it is opened again as what it is)
        let (len, head, got, mtime) = {
            let mut file = File::open(path).map_err(|e| fail(Error::Io(e.to_string())))?;
            let metadata = file.metadata().map_err(|e| fail(Error::Io(e.to_string())))?;
            let mtime = metadata
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            let mut head = [0u8; 1024];
            let mut got = 0;
            while got < head.len() {
                match file.read(&mut head[got..]) {
                    Ok(0) => break,
                    Ok(n) => got += n,
                    Err(e) => return Err(fail(Error::Io(e.to_string()))),
                }
            }
            (metadata.len(), head, got, mtime)
        };
        let head = &head[..got];
        if crate::format::is_zip(head) {
            #[cfg(feature = "zip")]
            {
                let zip = crate::zip::ZipReader::open(path).map_err(fail)?;
                let entries = zip.entries().to_vec();
                let mut archive = Archive::listed(path, Format::Zip, limits, entries).map_err(fail)?;
                archive.zip = Some(zip);
                return Ok(archive);
            }
            #[cfg(not(feature = "zip"))]
            return Err(fail(Error::Unsupported(format!(
                "{label}: a zip, whose feature (`zip`) isn't on in this build"
            ))));
        }
        let compression = compression_of(head);
        // (what it decodes to: a tar, or a single file)
        let mut input = decoder(
            compression,
            Box::new(BufReader::new(File::open(path).map_err(|e| fail(Error::Io(e.to_string())))?)),
            &limits,
        )
        .map_err(|e| fail(e.within(&label)))?;
        let mut start = vec![0u8; 1024];
        let mut got = 0;
        while got < start.len() {
            match input.read(&mut start[got..]) {
                Ok(0) => break,
                Ok(n) => got += n,
                Err(e) => return Err(io_failure(path, e, observer)),
            }
        }
        start.truncate(got);
        drop(input);
        let tar = is_tar_header(&start) || (compression == Compression::None && got == 0);
        if !tar && compression == Compression::None {
            return Err(fail(Error::Malformed(format!("{label}: not an archive this reads"))));
        }
        let format = Format::of(compression, tar);
        if !format.is_available() {
            return Err(fail(Error::Unsupported(format!(
                "{label}: a {format:?}, whose features aren't on in this build"
            ))));
        }
        let progress = Progress { bytes_total: len, ..Progress::default() };
        let file = File::open(path).map_err(|e| fail(Error::Io(e.to_string())))?;
        let watched = Watched { inner: BufReader::new(file), observer, progress };
        let decoded = decoder(compression, Box::new(watched), &limits).map_err(fail)?;
        let mut limited = Limited { inner: decoded, left: limits.max_size };
        let entries = if tar {
            Archive::tar_entries(path, &mut limited, &limits, observer)?
        } else {
            // (a single compressed file: its size is what it decodes to)
            let size = io::copy(&mut limited, &mut io::sink()).map_err(|e| io_failure(path, e, observer))?;
            let name = path.file_stem().map_or_else(|| "file".into(), |s| s.to_string_lossy().into_owned());
            let name = crate::checked_path(&name)
                .ok()
                .filter(|n| !n.is_empty() && !n.contains('/'))
                .unwrap_or_else(|| "file".into());
            vec![Entry { path: name, kind: EntryKind::File, mode: 0o644, size, mtime }]
        };
        Archive::listed(path, format, limits, entries).map_err(fail)
    }

    #[cfg(feature = "tar")]
    fn tar_entries(
        path: &Path,
        input: &mut dyn Read,
        limits: &Limits,
        observer: &dyn Observer,
    ) -> Result<Vec<Entry>, Failure> {
        let mut stream = crate::tar::TarStream::new(input);
        let mut entries = Vec::new();
        loop {
            match stream.next_entry() {
                Ok(Some(entry)) => {
                    if entries.len() as u64 >= limits.max_entries {
                        return Err(Failure::of(path, Error::TooLarge(format!("over {} entries", limits.max_entries))));
                    }
                    entries.push(entry);
                }
                Ok(None) => return Ok(entries),
                Err(_) if observer.cancelled() => return Err(Failure::Cancelled),
                Err(e) => return Err(Failure::of(path, e)),
            }
        }
    }

    #[cfg(not(feature = "tar"))]
    fn tar_entries(path: &Path, _: &mut dyn Read, _: &Limits, _: &dyn Observer) -> Result<Vec<Entry>, Failure> {
        Err(Failure::of(path, Error::Unsupported("a tar, whose feature (`tar`) isn't on in this build".into())))
    }

    /// The archive with its entries listed: the limits checked, the folders its paths imply added, each folder's
    /// entries indexed.
    fn listed(path: &Path, format: Format, limits: Limits, mut entries: Vec<Entry>) -> Result<Archive, Error> {
        if entries.len() as u64 > limits.max_entries {
            return Err(Error::TooLarge(format!("over {} entries", limits.max_entries)));
        }
        let total = entries.iter().filter(|e| e.kind == EntryKind::File).fold(0u64, |t, e| t.saturating_add(e.size));
        if total > limits.max_size {
            return Err(Error::TooLarge(format!(
                "its entries unpack to {total} bytes, over the limit of {}",
                limits.max_size
            )));
        }
        let real = entries.len();
        let mut folders: HashSet<String> =
            entries.iter().filter(|e| e.kind == EntryKind::Directory).map(|e| e.path.clone()).collect();
        for i in 0..real {
            let mut parent = entries[i].path.clone();
            while let Some((up, _)) = parent.rsplit_once('/') {
                let up = up.to_string();
                if folders.insert(up.clone()) {
                    entries.push(Entry {
                        path: up.clone(),
                        kind: EntryKind::Directory,
                        mode: 0o755,
                        size: 0,
                        mtime: 0,
                    });
                }
                parent = up;
            }
        }
        let mut children: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut listed = HashSet::new();
        for (i, e) in entries.iter().enumerate() {
            // (a folder listed twice, as a tar may: once)
            if e.kind == EntryKind::Directory && !listed.insert(e.path.clone()) {
                continue;
            }
            let parent = e.path.rsplit_once('/').map_or("", |(p, _)| p);
            children.entry(parent.to_string()).or_default().push(i);
        }
        for list in children.values_mut() {
            list.sort_by(|&a, &b| entries[a].path.cmp(&entries[b].path));
        }
        Ok(Archive {
            path: path.to_path_buf(),
            format,
            limits,
            entries,
            real,
            children,
            #[cfg(feature = "zip")]
            zip: None,
        })
    }

    /// Its file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Its format.
    pub fn format(&self) -> Format {
        self.format
    }

    /// Every entry: the archive's, in its order, then the folders its paths imply but it doesn't list.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// The entry at `path` (a folder's too, implied or not).
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        let path = path.trim_matches('/');
        self.entries.iter().find(|e| e.path == path)
    }

    /// What the folder `folder` holds ("" the archive's top), by name; empty for a path that is no folder.
    pub fn list(&self, folder: &str) -> Vec<&Entry> {
        self.children
            .get(folder.trim_matches('/'))
            .map_or_else(Vec::new, |l| l.iter().map(|&i| &self.entries[i]).collect())
    }

    /// The bytes the entry at `path` unpacks to: a file's size, a folder's files' under it (all of them, "").
    pub fn size_of(&self, path: &str) -> u64 {
        let path = path.trim_matches('/');
        self.entries
            .iter()
            .filter(|e| {
                e.kind == EntryKind::File
                    && (path.is_empty() || e.path == path || e.path.starts_with(&format!("{path}/")))
            })
            .map(|e| e.size)
            .sum()
    }

    /// The file at `path`'s bytes (at most the limits' size).
    pub fn read_file(&self, path: &str) -> Result<Vec<u8>, Error> {
        let mut out = Vec::new();
        self.copy_file(path, &mut out)?;
        Ok(out)
    }

    /// The file at `path` written to `out` as it is read; how many bytes it was.
    pub fn copy_file(&self, path: &str, out: &mut dyn io::Write) -> Result<u64, Error> {
        let path = path.trim_matches('/');
        let index = self.entries[..self.real]
            .iter()
            .position(|e| e.path == path && e.kind == EntryKind::File)
            .ok_or_else(|| Error::Malformed(format!("{}: no file {path}", self.path.display())))?;
        let mut source = self.source(&Silent);
        let mut reader = source.reader(index)?;
        io::copy(&mut reader, out).map_err(crate::from_io)
    }

    fn source<'a>(&'a self, observer: &'a dyn Observer) -> Box<dyn DataSource + 'a> {
        #[cfg(feature = "zip")]
        if let Some(zip) = &self.zip {
            struct Zip<'a>(&'a crate::zip::ZipReader);
            impl DataSource for Zip<'_> {
                fn reader(&mut self, index: usize) -> Result<Box<dyn Read + '_>, Error> {
                    Ok(Box::new(self.0.reader(index)?))
                }
            }
            return Box::new(Zip(zip));
        }
        Box::new(Stream { archive: self, observer, stream: None, next: 0 })
    }

    /// Every entry unpacked into `into` under its whole path: [`Archive::extract`] of the whole archive.
    pub fn extract_all(
        &self,
        into: impl AsRef<Path>,
        options: &ExtractOptions,
        observer: &dyn Observer,
    ) -> Result<Report, Failure> {
        self.extract(&[""], into, options, observer)
    }

    /// The entries at `selection` (each with what is under it; `""` or none: all of them) unpacked into `into`
    /// (made where it isn't) as `options` place them, `observer` told and asked throughout (the [`crate::ops`]
    /// module's). [`Report::placed`] lists where each selected entry went.
    pub fn extract(
        &self,
        selection: &[impl AsRef<str>],
        into: impl AsRef<Path>,
        options: &ExtractOptions,
        observer: &dyn Observer,
    ) -> Result<Report, Failure> {
        let into = into.as_ref();
        let mut items = Vec::new();
        let mut roots = HashSet::new();
        let mut taken = HashSet::new();
        let selection: Vec<String> = selection.iter().map(|s| s.as_ref().trim_matches('/').to_string()).collect();
        for s in &selection {
            if !s.is_empty() && self.entry(s).is_none() {
                return Err(Failure::of(s, Error::Malformed(format!("{}: no entry {s}", self.path.display()))));
            }
        }
        let whole = selection.is_empty() || selection.iter().any(|s| s.is_empty());
        for (index, e) in self.entries.iter().enumerate() {
            let chosen = if whole {
                Some("")
            } else {
                selection.iter().map(String::as_str).find(|s| e.path == *s || e.path.starts_with(&format!("{s}/")))
            };
            let Some(root) = chosen else { continue };
            // (a folder the archive lists twice, or lists and implies: once)
            if e.kind == EntryKind::Directory && !taken.insert(e.path.clone()) {
                continue;
            }
            let dest = if options.full_paths || root.is_empty() {
                e.path.clone()
            } else {
                let base = root.rsplit_once('/').map_or("", |(p, _)| p);
                if base.is_empty() { e.path.clone() } else { e.path[base.len() + 1..].to_string() }
            };
            if e.path == root || (root.is_empty() && !e.path.contains('/')) {
                roots.insert(index);
            }
            items.push(Item { index, dest });
        }
        // (the implied folders first where they come before what they hold: by path, folders before what is in them,
        // the archive's order otherwise)
        items.sort_by_key(|item| {
            let implied = item.index >= self.real;
            (if implied { depth_key(&self.entries[item.index].path) } else { (usize::MAX, 0) }, item.index)
        });
        let run = Run {
            entries: &self.entries,
            items,
            into,
            part_suffix: &options.part_suffix,
            observer,
            fresh: false,
            roots,
        };
        let mut source = self.source(observer);
        extract::run(&run, &mut *source)
    }
}

/// (the implied folders made before the entries: the shallowest first)
fn depth_key(path: &str) -> (usize, usize) {
    (0, path.matches('/').count())
}

/// A compressed (or plain) tar's or a single file's data, read through from its start as entries are asked for (in
/// the archive's order; an entry before the last one asked for reads it through again).
struct Stream<'a> {
    archive: &'a Archive,
    observer: &'a dyn Observer,
    stream: Option<StreamState>,
    /// The index of the next entry the stream gives.
    next: usize,
}

enum StreamState {
    #[cfg(feature = "tar")]
    Tar(crate::tar::TarStream<Box<dyn Read>>),
    Single(Box<dyn Read>),
}

/// A reader that reads nothing past what it is given, its errors the observer's cancelling where it cancelled.
struct Cancellable<'a, R> {
    inner: R,
    observer: &'a dyn Observer,
}

impl<R: Read> Read for Cancellable<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.observer.cancelled() {
            return Err(io::Error::other(Cancelled));
        }
        self.inner.read(buf)
    }
}

impl DataSource for Stream<'_> {
    fn reader(&mut self, index: usize) -> Result<Box<dyn Read + '_>, Error> {
        let archive = self.archive;
        if index >= archive.real {
            return Ok(Box::new(io::empty()));
        }
        if self.stream.is_none() || index < self.next {
            let file = File::open(&archive.path).map_err(|e| Error::Io(format!("{}: {e}", archive.path.display())))?;
            let decoded = decoder(archive.format.compression(), Box::new(BufReader::new(file)), &archive.limits)?;
            let limited: Box<dyn Read> = Box::new(Limited { inner: decoded, left: archive.limits.max_size });
            self.stream = Some(match archive.format {
                #[cfg(feature = "tar")]
                Format::Tar | Format::TarGz | Format::TarXz | Format::TarZst => {
                    StreamState::Tar(crate::tar::TarStream::new(limited))
                }
                _ => StreamState::Single(limited),
            });
            self.next = 0;
        }
        let observer = self.observer;
        match self.stream.as_mut().unwrap() {
            #[cfg(feature = "tar")]
            StreamState::Tar(stream) => {
                while self.next <= index {
                    let entry = stream
                        .next_entry()?
                        .ok_or_else(|| Error::Malformed("the archive changed since it was opened".into()))?;
                    if entry != archive.entries[self.next] {
                        return Err(Error::Malformed("the archive changed since it was opened".into()));
                    }
                    self.next += 1;
                }
                Ok(Box::new(Cancellable { inner: stream, observer }))
            }
            StreamState::Single(input) => {
                self.next = 1;
                Ok(Box::new(Cancellable { inner: input, observer }))
            }
        }
    }
}
