//! A media file's coded video frames for KompozR's own decoders, where the platform hands none over: Matroska and
//! WebM, MP4 and QuickTime (fragmented too), Ogg (Theora) and IVF. Plain Rust over a [`ByteSource`] (a file, a
//! fetched file's bytes): the tracks it lists (the sound's and subtitles' too, for the track list), the video track
//! KompozR decodes, its frames one by one with their times and key frames, seeks to the key frame before a time.
//!
//! Files may be damaged or hostile: nothing here panics, every read is bounded, a size a file says is checked
//! before anything is allocated for it, and a reader that finds nothing it can read ends.

mod ivf;
mod matroska;
mod mp4;
#[cfg(feature = "theora")]
mod ogg;

use super::presenter::{CodedSource, SourceNext};
use super::{StreamHints, VideoCodec};
use crate::types::TrackType;
use kompoz_graphics::video::container::ByteSource;

/// The largest coded frame read (a 4K key frame is a few megabytes).
const MAX_FRAME: u64 = 64 << 20;

/// What kind of file a [`VideoDemuxer`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Matroska,
    Mp4,
    Ogg,
    Ivf,
}

impl Container {
    /// The file's MIME type (a WebM's when its video is VP8, VP9 or AV1 and the file says it is WebM).
    pub fn mime(self, webm: bool) -> &'static str {
        match self {
            Container::Matroska if webm => "video/webm",
            Container::Matroska => "video/x-matroska",
            Container::Mp4 => "video/mp4",
            Container::Ogg => "video/ogg",
            Container::Ivf => "video/x-ivf",
        }
    }
}

/// A track as the container lists it.
#[derive(Clone, Debug, PartialEq)]
pub struct DemuxedTrack {
    /// The container's number for it (Matroska's track number, MP4's track ID, Ogg's serial number).
    pub id: u64,
    pub kind: TrackType,
    /// Its codec's MIME type, as Android names them, where it is one KompozR knows.
    pub mime: Option<String>,
    pub language: Option<String>,
    pub label: Option<String>,
    /// A video's stored size (0 for the others).
    pub width: i32,
    pub height: i32,
    /// Whether the container marks it as the one played unless another is chosen.
    pub default: bool,
}

/// The video track KompozR decodes, as the container describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoStream {
    /// Its [`DemuxedTrack::id`].
    pub id: u64,
    pub codec: Option<VideoCodec>,
    /// What its decoder is made with ([`SoftwareVideoDecoder::new`](super::SoftwareVideoDecoder::new)'s `config`).
    pub config: Vec<u8>,
    /// What the container says of its pictures.
    pub hints: StreamHints,
    /// Its stored size.
    pub width: i32,
    pub height: i32,
    /// Its frames a second, where the container says.
    pub frame_rate: Option<f32>,
}

impl VideoStream {
    /// Its size as shown: its pixels' aspect ratio applied, turned as the container says.
    pub fn display_size(&self) -> (i32, i32) {
        let (mut w, h) = (self.width, self.height);
        if let Some((n, d)) = self.hints.pixel_aspect
            && n > 0
            && d > 0
        {
            w = ((i64::from(w) * i64::from(n) + i64::from(d) / 2) / i64::from(d)) as i32;
        }
        if self.hints.quarter_turns.rem_euclid(2) == 1 { (h, w) } else { (w, h) }
    }
}

/// What a file is, as a [`VideoDemuxer`] read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Demuxed {
    pub container: Container,
    /// A WebM file (its DocType says so).
    pub webm: bool,
    pub tracks: Vec<DemuxedTrack>,
    /// The video track read (the first of a codec this build decodes, else the first one), if any.
    pub video: Option<VideoStream>,
    /// How long it lasts in microseconds, 0 when the file doesn't say.
    pub duration_us: i64,
}

/// What reads one kind of container.
trait Reader: Send {
    fn next(&mut self, source: &mut Source) -> SourceNext;
    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64>;
}

/// The file, read within bounds.
pub(crate) struct Source {
    inner: Box<dyn ByteSource + Send>,
    len: u64,
}

impl Source {
    fn new(inner: Box<dyn ByteSource + Send>) -> Source {
        let len = inner.len();
        Source { inner, len }
    }

    /// Up to `n` bytes at `at` (fewer at the end; none past it or for a size beyond [`MAX_FRAME`]).
    fn read(&mut self, at: u64, n: u64) -> Vec<u8> {
        let n = n.min(self.len.saturating_sub(at)).min(MAX_FRAME) as usize;
        let mut buf = vec![0; n];
        let got = self.inner.read_at(at, &mut buf);
        buf.truncate(got);
        buf
    }
}

/// A file's video frames for KompozR's decoders: what it lists, then its frames one by one.
pub struct VideoDemuxer {
    source: Source,
    reader: Box<dyn Reader>,
    info: Demuxed,
}

impl std::fmt::Debug for VideoDemuxer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "VideoDemuxer({:?})", self.info.container)
    }
}

impl VideoDemuxer {
    /// The file read through `source`, if it is a container this reads (whether its video is decodable or not:
    /// [`Demuxed::video`]'s codec says).
    pub fn open(source: Box<dyn ByteSource + Send>) -> Option<VideoDemuxer> {
        let mut source = Source::new(source);
        let head = source.read(0, 16);
        let (reader, info): (Box<dyn Reader>, Demuxed) = if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
            let (r, i) = matroska::Matroska::open(&mut source)?;
            (Box::new(r), i)
        } else if head.starts_with(b"DKIF") {
            let (r, i) = ivf::Ivf::open(&mut source)?;
            (Box::new(r), i)
        } else if head.starts_with(b"OggS") {
            #[cfg(feature = "theora")]
            {
                let (r, i) = ogg::Ogg::open(&mut source)?;
                (Box::new(r), i)
            }
            #[cfg(not(feature = "theora"))]
            return None;
        } else if head.get(4..8).is_some_and(|k| matches!(k, b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip"))
        {
            let (r, i) = mp4::Mp4::open(&mut source)?;
            (Box::new(r), i)
        } else {
            return None;
        };
        Some(VideoDemuxer { source, reader, info })
    }

    /// A file at `path`.
    pub fn open_file(path: &std::path::Path) -> Option<VideoDemuxer> {
        VideoDemuxer::open(Box::new(std::fs::File::open(path).ok()?))
    }

    /// A file's bytes.
    pub fn open_bytes(bytes: Vec<u8>) -> Option<VideoDemuxer> {
        VideoDemuxer::open(Box::new(OwnedBytes(bytes)))
    }

    pub fn info(&self) -> &Demuxed {
        &self.info
    }
}

impl CodedSource for VideoDemuxer {
    fn next(&mut self) -> SourceNext {
        self.reader.next(&mut self.source)
    }

    fn seek(&mut self, us: i64) -> Option<i64> {
        self.reader.seek(&mut self.source, us)
    }
}

/// A file's bytes held in memory.
struct OwnedBytes(Vec<u8>);

impl ByteSource for OwnedBytes {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let Some(rest) = usize::try_from(at).ok().and_then(|a| self.0.get(a..)) else { return 0 };
        let n = rest.len().min(buf.len());
        buf[..n].copy_from_slice(&rest[..n]);
        n
    }
}

/// The key frames a reader has seen (or a container lists), in time order: where a seek starts.
#[derive(Clone, Debug, Default)]
struct KeyIndex {
    /// (time in µs, where reading starts for it).
    points: Vec<(i64, u64)>,
}

impl KeyIndex {
    fn add(&mut self, us: i64, at: u64) {
        match self.points.last() {
            Some(&(t, _)) if t >= us => {
                if let Err(i) = self.points.binary_search_by_key(&us, |p| p.0) {
                    self.points.insert(i, (us, at));
                }
            }
            _ => self.points.push((us, at)),
        }
    }

    /// The last point at or before `us`, else the first.
    fn before(&self, us: i64) -> Option<(i64, u64)> {
        let i = self.points.partition_point(|p| p.0 <= us);
        self.points.get(i.saturating_sub(1)).copied()
    }

    fn last_time(&self) -> Option<i64> {
        self.points.last().map(|p| p.0)
    }
}

/// The ratio `n : d` at its smallest.
fn reduced(n: u64, d: u64) -> Option<(u32, u32)> {
    fn gcd(a: u64, b: u64) -> u64 {
        if b == 0 { a } else { gcd(b, a % b) }
    }
    if n == 0 || d == 0 {
        return None;
    }
    let g = gcd(n, d);
    Some((u32::try_from(n / g).ok()?, u32::try_from(d / g).ok()?))
}

/// H.273's code points as a container gives them (2, "unspecified", where it says nothing): none where it says
/// nothing of any. (Primaries and transfer 0 are reserved, taken as unspecified; matrix 0 is the identity, RGB.)
fn h273(primaries: u64, transfer: u64, matrix: u64) -> Option<(u8, u8, u8)> {
    let code = |v: u64, zero_reserved: bool| u8::try_from(v).ok().filter(|v| !(zero_reserved && *v == 0)).unwrap_or(2);
    let codes = (code(primaries, true), code(transfer, true), code(matrix, false));
    (codes != (2, 2, 2)).then_some(codes)
}
