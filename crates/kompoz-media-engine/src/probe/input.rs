//! A media file read within bounds: every read counts against a budget of reads and bytes, so that no file, however
//! damaged or hostile, is read (or allocated for) without end. A file whose budget is spent reads as if it ended.

use kompoz_graphics::video::container::{ByteSource, vint};

/// The most read into memory at once.
const MAX_READ: u64 = 1 << 20;

/// What a file may cost to look into.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    /// How many reads.
    pub reads: u32,
    /// How many bytes in all.
    pub bytes: u64,
    /// Whether the whole file may be walked, header by header, for what nothing else tells (a fragmented file's
    /// duration without an index): a file on the disk, where a read costs no request.
    pub walk: bool,
}

impl Budget {
    /// A file on the disk or in memory.
    pub const LOCAL: Budget = Budget { reads: 400_000, bytes: 64 << 20, walk: true };
    /// A file read over the network.
    pub const REMOTE: Budget = Budget { reads: 4_000, bytes: 16 << 20, walk: false };
}

/// A media file being looked into.
pub struct Input<'a> {
    source: &'a mut dyn ByteSource,
    len: u64,
    budget: Budget,
}

impl<'a> Input<'a> {
    pub fn new(source: &'a mut dyn ByteSource, budget: Budget) -> Input<'a> {
        let len = source.len();
        Input { source, len, budget }
    }

    pub fn len(&self) -> u64 {
        self.len
    }

    /// Whether the budget ran out: what was read last may not be all there is.
    pub fn spent(&self) -> bool {
        self.budget.reads == 0 || self.budget.bytes == 0
    }

    pub fn may_walk(&self) -> bool {
        self.budget.walk
    }

    /// `n` bytes at `at` (fewer at the end, at most 1 MiB).
    pub fn read(&mut self, at: u64, n: u64) -> Vec<u8> {
        let n = n.min(self.len.saturating_sub(at)).min(MAX_READ).min(self.budget.bytes) as usize;
        if n == 0 || self.budget.reads == 0 {
            return Vec::new();
        }
        self.budget.reads -= 1;
        self.budget.bytes -= n as u64;
        let mut out = vec![0; n];
        let got = self.source.read_at(at, &mut out).min(n);
        out.truncate(got);
        out
    }

    /// The MP4 box at `at`, inside something ending at `end`.
    pub fn mp4_box(&mut self, at: u64, end: u64) -> Option<Mp4Box> {
        if at >= end {
            return None;
        }
        let h = self.read(at, 16);
        let size32 = u32::from_be_bytes(h.get(..4)?.try_into().ok()?);
        let kind = h.get(4..8)?.try_into().ok()?;
        let (header, size) = match size32 {
            1 => (16, u64::from_be_bytes(h.get(8..16)?.try_into().ok()?)),
            0 => (8, end - at),
            n => (8, u64::from(n)),
        };
        if size < header {
            return None;
        }
        Some(Mp4Box { kind, at, body: at.saturating_add(header).min(end), end: at.saturating_add(size).min(end) })
    }

    /// The Matroska element at `at`, inside something ending at `end`.
    pub fn element(&mut self, at: u64, end: u64) -> Option<Element> {
        if at >= end {
            return None;
        }
        let h = self.read(at, 12);
        let (id, id_len) = vint(&h, true)?;
        let (size, size_len) = vint(h.get(id_len..)?, false)?;
        // (all ones: unknown size)
        let unknown = size == (1u64 << (7 * size_len)) - 1;
        let body = at.saturating_add((id_len + size_len) as u64).min(end);
        let to = if unknown { end } else { body.saturating_add(size).min(end) };
        Some(Element { id: u32::try_from(id).ok()?, body, end: to, unknown })
    }
}

impl ByteSource for Input<'_> {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let data = self.read(at, buf.len() as u64);
        buf[..data.len()].copy_from_slice(&data);
        data.len()
    }
}

/// A box of an MP4 file: its kind, where it starts, where its body does, where it ends.
#[derive(Clone, Copy, Debug)]
pub struct Mp4Box {
    pub kind: [u8; 4],
    pub at: u64,
    pub body: u64,
    pub end: u64,
}

impl Mp4Box {
    pub fn size(&self) -> u64 {
        self.end - self.body
    }
}

/// An element of a Matroska file (`end` its parent's end where its size is `unknown`).
#[derive(Clone, Copy, Debug)]
pub struct Element {
    pub id: u32,
    pub body: u64,
    pub end: u64,
    pub unknown: bool,
}

impl Element {
    pub fn size(&self) -> u64 {
        self.end - self.body
    }
}
