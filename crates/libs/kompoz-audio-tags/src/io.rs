//! Reading a file's parts, and writing a new layout of it safely.
//!
//! A format's writer describes the whole new file as a [`Plan`]: pieces that are new bytes (the tags) and pieces
//! copied from the old file (the audio, the tags kept). How it is written depends on the plan and on what the file
//! is:
//!
//! - every copied piece where it was and the length unchanged: the new bytes written over the old metadata
//!   ([`SaveOutcome::InPlace`]);
//! - every copied piece where it was, the length changed (tags after the audio, a chunk or a `moov` appended):
//!   the new bytes written past the old end first, synced, then those within it, then the length set
//!   ([`SaveOutcome::Resized`]); the audio's bytes are never written;
//! - a piece moved, over a path: the new file written beside the old one, synced, renamed over it
//!   ([`SaveOutcome::Replaced`]);
//! - a piece moved, over an open file: the moved pieces copied within the file, those moving toward its end from
//!   the end backwards, those moving toward its start from the start forwards, synced, then the new bytes written,
//!   then the length set ([`SaveOutcome::Shifted`]).

use crate::error::{Result, TagError};
use crate::model::SaveOutcome;
use std::fs::File;
use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// A file whose tags can be written in place: read, written, sought, its length set, synced. [`File`], a
/// [`Cursor`] over a `Vec<u8>` and `&mut` either are; implement it for another storage (a document provider's
/// stream that can seek and be cut).
pub trait TagFile: Read + Write + Seek {
    /// The file made `len` bytes long (cut, or grown with zeros).
    fn set_len(&mut self, len: u64) -> io::Result<()>;

    /// What was written made durable (a file's `fsync`); nothing for storage in memory.
    fn sync(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl TagFile for File {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        File::set_len(self, len)
    }

    fn sync(&mut self) -> io::Result<()> {
        self.sync_all()
    }
}

impl TagFile for Cursor<Vec<u8>> {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        let len = usize::try_from(len).map_err(|_| io::Error::other("too long for memory"))?;
        self.get_mut().resize(len, 0);
        Ok(())
    }
}

impl TagFile for Cursor<&mut Vec<u8>> {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        let len = usize::try_from(len).map_err(|_| io::Error::other("too long for memory"))?;
        self.get_mut().resize(len, 0);
        Ok(())
    }
}

impl<T: TagFile + ?Sized> TagFile for &mut T {
    fn set_len(&mut self, len: u64) -> io::Result<()> {
        (**self).set_len(len)
    }

    fn sync(&mut self) -> io::Result<()> {
        (**self).sync()
    }
}

/// What can be read and sought (the readers take it as a trait object).
pub(crate) trait ReadSeek: Read + Seek {}
impl<T: Read + Seek + ?Sized> ReadSeek for T {}

/// A file being read: its parts read by offset, never past its end (a length read from the file is checked
/// before anything is allocated for it).
pub(crate) struct Src<'a> {
    r: &'a mut dyn ReadSeek,
    pub(crate) len: u64,
}

impl<'a> Src<'a> {
    pub(crate) fn new(r: &'a mut dyn ReadSeek) -> Result<Src<'a>> {
        let len = r.seek(SeekFrom::End(0))?;
        Ok(Src { r, len })
    }

    /// `n` bytes at `at`; a malformed file's error where they are past its end.
    pub(crate) fn read(&mut self, at: u64, n: u64) -> Result<Vec<u8>> {
        if at.checked_add(n).is_none_or(|end| end > self.len) {
            return Err(TagError::malformed(format!("{n} bytes at {at} are past its end ({})", self.len)));
        }
        let n = usize::try_from(n).map_err(|_| TagError::unsupported("a part too large for memory"))?;
        let mut buf = vec![0; n];
        self.r.seek(SeekFrom::Start(at))?;
        self.r.read_exact(&mut buf)?;
        Ok(buf)
    }

    /// Up to `n` bytes at `at` (fewer at the end).
    pub(crate) fn read_up_to(&mut self, at: u64, n: u64) -> Result<Vec<u8>> {
        if at >= self.len {
            return Ok(Vec::new());
        }
        self.read(at, n.min(self.len - at))
    }
}

/// A piece of the new file.
#[derive(Clone, Debug)]
pub(crate) enum Seg {
    /// New bytes.
    Data(Vec<u8>),
    /// The old file's bytes `from..from + len`.
    Copy { from: u64, len: u64 },
    /// The old file's Ogg pages `from..from + len`, those of the stream `serial` numbered `delta` more (their
    /// checksums made again).
    OggRenumber { from: u64, len: u64, serial: u32, delta: u32 },
}

/// The whole new file, piece by piece.
#[derive(Clone, Debug, Default)]
pub(crate) struct Plan {
    pub(crate) segs: Vec<Seg>,
}

impl Plan {
    pub(crate) fn data(&mut self, bytes: Vec<u8>) {
        if bytes.is_empty() {
            return;
        }
        if let Some(Seg::Data(d)) = self.segs.last_mut() {
            d.extend_from_slice(&bytes);
        } else {
            self.segs.push(Seg::Data(bytes));
        }
    }

    pub(crate) fn copy(&mut self, from: u64, len: u64) {
        if len == 0 {
            return;
        }
        if let Some(Seg::Copy { from: f, len: l }) = self.segs.last_mut()
            && *f + *l == from
        {
            *l += len;
            return;
        }
        self.segs.push(Seg::Copy { from, len });
    }

    /// Metadata the new file keeps as it is: copied where it stays in place, else as new bytes (metadata moved
    /// within the metadata is written, never copied: only the audio is moved).
    pub(crate) fn keep(&mut self, src: &mut Src<'_>, from: u64, len: u64) -> Result<()> {
        if from == self.len() {
            self.copy(from, len);
        } else {
            self.data(src.read(from, len)?);
        }
        Ok(())
    }

    pub(crate) fn renumber(&mut self, from: u64, len: u64, serial: u32, delta: u32) {
        if delta == 0 {
            self.copy(from, len);
        } else if len > 0 {
            self.segs.push(Seg::OggRenumber { from, len, serial, delta });
        }
    }

    pub(crate) fn len(&self) -> u64 {
        self.segs
            .iter()
            .map(|s| match s {
                Seg::Data(d) => d.len() as u64,
                Seg::Copy { len, .. } | Seg::OggRenumber { len, .. } => *len,
            })
            .sum()
    }

    /// Whether every copied piece stays where it was (only new bytes written).
    pub(crate) fn copies_in_place(&self) -> bool {
        let mut at = 0u64;
        for s in &self.segs {
            match s {
                Seg::Data(d) => at += d.len() as u64,
                Seg::Copy { from, len } => {
                    if *from != at {
                        return false;
                    }
                    at += len;
                }
                Seg::OggRenumber { .. } => return false,
            }
        }
        true
    }

    /// The new bytes and where they go.
    fn writes(&self) -> Vec<(u64, &[u8])> {
        let mut at = 0u64;
        let mut out = Vec::new();
        for s in &self.segs {
            match s {
                Seg::Data(d) => {
                    out.push((at, d.as_slice()));
                    at += d.len() as u64;
                }
                Seg::Copy { len, .. } | Seg::OggRenumber { len, .. } => at += len,
            }
        }
        out
    }
}

/// Whether the plan writes nothing new: its copies in place, its length the file's, and its new bytes those the
/// file has where they go.
fn unchanged(plan: &Plan, src: &mut Src<'_>) -> Result<bool> {
    if plan.len() != src.len || !plan.copies_in_place() {
        return Ok(false);
    }
    for (at, bytes) in plan.writes() {
        if src.read(at, bytes.len() as u64)? != bytes {
            return Ok(false);
        }
    }
    Ok(true)
}

/// The size of the pieces copied at a time.
const CHUNK: usize = 1 << 20;

/// The plan written over the open file `f` (its old length `old_len`), as the module says.
pub(crate) fn apply_in_file(f: &mut dyn TagFileDyn, plan: &Plan) -> Result<SaveOutcome> {
    let old_len = f.seek(SeekFrom::End(0))?;
    {
        let mut src = Src::new(f.as_read_seek())?;
        if unchanged(plan, &mut src)? {
            return Ok(SaveOutcome::Unchanged);
        }
    }
    let new_len = plan.len();
    if plan.copies_in_place() {
        // (past the old end first, then within it: a reader of an interrupted write finds the old tags whole
        // where the new ones are appended — an MP4's new moov, a chunk moved to the end — until the few bytes
        // that point at the new ones are written)
        let writes = plan.writes();
        for (at, bytes) in writes.iter().filter(|(at, _)| *at >= old_len) {
            write_at(f, *at, bytes)?;
        }
        f.sync()?;
        for (at, bytes) in writes.iter().filter(|(at, _)| *at < old_len) {
            write_at(f, *at, bytes)?;
        }
        if new_len != old_len {
            f.set_len(new_len)?;
        }
        f.sync()?;
        return Ok(if new_len == old_len { SaveOutcome::InPlace } else { SaveOutcome::Resized });
    }
    // The moved pieces: (old offset, new offset, length, renumbering).
    let mut moves = Vec::new();
    let mut at = 0u64;
    for s in &plan.segs {
        match s {
            Seg::Data(d) => at += d.len() as u64,
            Seg::Copy { from, len } => {
                moves.push((*from, at, *len, None));
                at += len;
            }
            Seg::OggRenumber { from, len, serial, delta } => {
                moves.push((*from, at, *len, Some((*serial, *delta))));
                at += len;
            }
        }
    }
    // (toward the end, the last first, each from its end backwards; then toward the start, the first first)
    for &(from, to, len, _) in moves.iter().rev().filter(|m| m.1 > m.0) {
        let mut end = len;
        while end > 0 {
            let n = end.min(CHUNK as u64);
            let start = end - n;
            let mut buf = vec![0; n as usize];
            read_at(f, from + start, &mut buf)?;
            write_at(f, to + start, &buf)?;
            end = start;
        }
    }
    for &(from, to, len, _) in moves.iter().filter(|m| m.1 < m.0) {
        let mut start = 0;
        while start < len {
            let n = (len - start).min(CHUNK as u64);
            let mut buf = vec![0; n as usize];
            read_at(f, from + start, &mut buf)?;
            write_at(f, to + start, &buf)?;
            start += n;
        }
    }
    f.sync()?;
    for &(_, to, len, renumber) in &moves {
        if let Some((serial, delta)) = renumber {
            crate::ogg::renumber_in_place(f, to, len, serial, delta)?;
        }
    }
    for (at, bytes) in plan.writes() {
        write_at(f, at, bytes)?;
    }
    if new_len < old_len {
        f.set_len(new_len)?;
    }
    f.sync()?;
    Ok(SaveOutcome::Shifted)
}

/// A [`TagFile`] as a trait object, and its reading half.
pub(crate) trait TagFileDyn: TagFile {
    fn as_read_seek(&mut self) -> &mut dyn ReadSeek;
}
impl<T: TagFile> TagFileDyn for T {
    fn as_read_seek(&mut self) -> &mut dyn ReadSeek {
        self
    }
}

fn read_at(f: &mut dyn TagFileDyn, at: u64, buf: &mut [u8]) -> Result<()> {
    f.seek(SeekFrom::Start(at))?;
    f.read_exact(buf)?;
    Ok(())
}

fn write_at(f: &mut dyn TagFileDyn, at: u64, bytes: &[u8]) -> Result<()> {
    f.seek(SeekFrom::Start(at))?;
    f.write_all(bytes).map_err(|e| TagError::Io(e.to_string()))?;
    Ok(())
}

/// The plan written as a new file into `out`, from the old file `src`.
pub(crate) fn write_new(plan: &Plan, src: &mut Src<'_>, out: &mut dyn Write) -> Result<()> {
    for s in &plan.segs {
        match s {
            Seg::Data(d) => out.write_all(d).map_err(|e| TagError::Io(e.to_string()))?,
            Seg::Copy { from, len } => {
                let mut done = 0;
                while done < *len {
                    let n = (*len - done).min(CHUNK as u64);
                    let buf = src.read(from + done, n)?;
                    out.write_all(&buf).map_err(|e| TagError::Io(e.to_string()))?;
                    done += n;
                }
            }
            Seg::OggRenumber { from, len, serial, delta } => {
                crate::ogg::renumber_copy(src, *from, *len, *serial, *delta, out)?;
            }
        }
    }
    Ok(())
}

/// The file `path` names, symbolic links followed (what a rename must replace).
fn real_path(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The tags written to the file at `path` by the plan `make` gives of it: in place where nothing moves, else a new
/// file written beside it, synced and renamed over it.
pub(crate) fn save_path(path: &Path, make: impl FnOnce(&mut Src<'_>) -> Result<Plan>) -> Result<SaveOutcome> {
    let path = real_path(path);
    let mut file = File::open(&path)?;
    let (plan, in_place) = {
        let mut src = Src::new(&mut file)?;
        let plan = make(&mut src)?;
        if unchanged(&plan, &mut src)? {
            return Ok(SaveOutcome::Unchanged);
        }
        let in_place = plan.copies_in_place() && plan.len() == src.len;
        (plan, in_place)
    };
    if in_place {
        let mut f = std::fs::OpenOptions::new().read(true).write(true).open(&path)?;
        return apply_in_file(&mut f, &plan);
    }
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (temp, mut out) = temp_file(dir, &name)?;
    // (the closure owns both files: they're closed as it returns, before the rename)
    let written = (move || -> Result<()> {
        let mut src = Src::new(&mut file)?;
        let mut w = io::BufWriter::with_capacity(CHUNK, &mut out);
        write_new(&plan, &mut src, &mut w)?;
        w.flush().map_err(|e| TagError::Io(e.to_string()))?;
        drop(w);
        out.sync_all()?;
        if let Ok(meta) = file.metadata() {
            let _ = out.set_permissions(meta.permissions());
            #[cfg(unix)]
            {
                use std::os::unix::fs::MetadataExt;
                let _ = std::os::unix::fs::fchown(&out, Some(meta.uid()), Some(meta.gid()));
            }
        }
        Ok(())
    })();
    let renamed = written.and_then(|()| std::fs::rename(&temp, &path).map_err(TagError::from));
    if let Err(e) = renamed {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    // (the rename itself made durable: the folder synced, where a folder can be opened)
    #[cfg(unix)]
    if let Ok(d) = File::open(dir) {
        let _ = d.sync_all();
    }
    Ok(SaveOutcome::Replaced)
}

/// A new file in `dir` for `name`'s rewrite, made so that no other is overwritten.
fn temp_file(dir: &Path, name: &str) -> Result<(PathBuf, File)> {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNT: AtomicU32 = AtomicU32::new(0);
    for _ in 0..100 {
        let n = COUNT.fetch_add(1, Ordering::Relaxed);
        let temp = dir.join(format!(".{name}.{}-{n}.kompoz-tags", std::process::id()));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&temp) {
            Ok(f) => return Ok((temp, f)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(TagError::Io(format!("no new file could be made in {}", dir.display())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(old: &[u8], plan: &Plan) -> (Vec<u8>, SaveOutcome) {
        let mut c = Cursor::new(old.to_vec());
        let outcome = apply_in_file(&mut c, plan).unwrap();
        let mut viacopy = Vec::new();
        let mut r = Cursor::new(old.to_vec());
        write_new(plan, &mut Src::new(&mut r).unwrap(), &mut viacopy).unwrap();
        assert_eq!(c.get_ref(), &viacopy, "in place and as a new file the same");
        (c.into_inner(), outcome)
    }

    #[test]
    fn a_plan_moves_its_pieces_either_way() {
        let old: Vec<u8> = (0..=255u8).cycle().take(5000).collect();
        // (the head grows: the rest moves toward the end)
        let mut p = Plan::default();
        p.data(vec![1; 300]);
        p.copy(100, 4900);
        let (new, outcome) = run(&old, &p);
        assert_eq!(outcome, SaveOutcome::Shifted);
        assert_eq!(&new[300..], &old[100..]);
        // (the head shrinks)
        let mut p = Plan::default();
        p.data(vec![2; 10]);
        p.copy(100, 4900);
        let (new, _) = run(&old, &p);
        assert_eq!(new.len(), 4910);
        assert_eq!(&new[10..], &old[100..]);
        // (both: a piece toward the start, one toward the end)
        let mut p = Plan::default();
        p.data(vec![3; 10]);
        p.copy(100, 1000);
        p.data(vec![4; 2000]);
        p.copy(1100, 3900);
        let (new, _) = run(&old, &p);
        assert_eq!(&new[10..1010], &old[100..1100]);
        assert_eq!(&new[3010..], &old[1100..]);
    }

    #[test]
    fn a_plan_in_place_writes_only_its_bytes() {
        let old = vec![7u8; 100];
        let mut p = Plan::default();
        p.copy(0, 10);
        p.data(vec![9; 5]);
        p.copy(15, 85);
        let (new, outcome) = run(&old, &p);
        assert_eq!(outcome, SaveOutcome::InPlace);
        assert_eq!(&new[10..15], &[9; 5]);
        let mut same = Plan::default();
        same.copy(0, 100);
        assert_eq!(run(&old, &same).1, SaveOutcome::Unchanged);
        let mut grown = Plan::default();
        grown.copy(0, 100);
        grown.data(vec![1; 20]);
        assert_eq!(run(&old, &grown).1, SaveOutcome::Resized);
    }
}
