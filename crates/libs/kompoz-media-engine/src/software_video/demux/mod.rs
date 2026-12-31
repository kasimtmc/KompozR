//! A media file's coded video frames and sound packets for KompozR's own decoders, where the platform hands none
//! over: Matroska and WebM, MP4 and QuickTime (fragmented too), Ogg (Theora, Vorbis, Opus, FLAC), IVF, and the sound
//! files FLAC, MP3 (MPEG audio) and WAV; (stage 21) AIFF and AIFF-C, CAF, WavPack, Monkey's Audio, DSF and DSDIFF.
//! Plain Rust over a [`ByteSource`] (a file, a fetched file's bytes): the
//! tracks it lists (subtitles' too, for the track list), the video track KompozR decodes and its frames one by one
//! with their times and key frames, seeks to the key frame before a time; a sound track's packets the same way
//! ([`VideoDemuxer::open_sound`]: a second reader of the same file, as Android's players read a file's sound and
//! picture through two extractors).
//!
//! (stage 20) A progressive source ([`ByteSource::is_progressive`]: a live stream read as it arrives, of no known
//! length) is read when it is a fragmented MP4 whose `moov` comes first (CMAF's): its fragments one after another
//! as they come, nothing sought (a seek finds nothing), its duration what its header says (none for a live stream's).
//! Other containers aren't read from such a source (their readers look at a file's end, which such a stream has
//! not).
//!
//! Files may be damaged or hostile: nothing here panics, every read is bounded, a size a file says is checked
//! before anything is allocated for it, and a reader that finds nothing it can read ends.

mod aiff;
mod ape;
mod caf;
mod dsd;
mod flac;
mod ivf;
mod matroska;
mod mp4;
mod mpa;
mod ogg;
mod ogg_sound;
mod wav;
mod wv;

use super::presenter::{CodedSource, SourceNext};
use super::sound::SoundCodec;
use super::{StreamHints, VideoCodec};
use crate::types::TrackType;
use kompoz_video::container::ByteSource;

/// The largest coded frame read (a 4K key frame is a few megabytes).
const MAX_FRAME: u64 = 64 << 20;

/// `ticks` of `num / den` seconds each in µs; none for a time no `i64` of µs holds (±292,000 years: a damaged or
/// hostile file's, whose frame or sample is refused). A container's times are added up (or offset) in `i128`
/// first, so that no sum of a file's numbers overflows on the way. (`den` is a `u32`: a product past an `i128`
/// is a time past an `i64` of µs too.)
fn ticks_us(ticks: i128, num: u64, den: u32) -> Option<i64> {
    let us = ticks.checked_mul(i128::from(num))?.checked_mul(1_000_000)? / i128::from(den.max(1));
    i64::try_from(us).ok()
}

/// What kind of file a [`VideoDemuxer`] reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Container {
    Matroska,
    Mp4,
    Ogg,
    Ivf,
    Flac,
    /// MPEG audio frames one after another (an `.mp3`, `.mp2` file).
    Mpa,
    Wav,
    /// (stage 21) AIFF and AIFF-C.
    Aiff,
    /// (stage 21) Apple's Core Audio Format.
    Caf,
    /// (stage 21) WavPack's own files (`.wv`).
    WavPack,
    /// (stage 21) Monkey's Audio's (`.ape`).
    Ape,
    /// (stage 21) DSD Stream File (`.dsf`).
    Dsf,
    /// (stage 21) DSDIFF (`.dff`).
    Dff,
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
            Container::Flac => "audio/flac",
            Container::Mpa => "audio/mpeg",
            Container::Wav => "audio/wav",
            Container::Aiff => "audio/aiff",
            Container::Caf => "audio/x-caf",
            Container::WavPack => "audio/x-wavpack",
            Container::Ape => "audio/x-ape",
            Container::Dsf => "audio/x-dsf",
            Container::Dff => "audio/x-dff",
        }
    }

    /// The MIME type of a file of this kind with no picture.
    pub fn sound_mime(self, webm: bool) -> &'static str {
        match self {
            Container::Matroska if webm => "audio/webm",
            Container::Matroska => "audio/x-matroska",
            Container::Mp4 => "audio/mp4",
            Container::Ogg => "audio/ogg",
            other => other.mime(webm),
        }
    }
}

/// (stage 21) The sound-only container KompozR's demuxer reads of a file of these first bytes (16 or more of them;
/// empty when unknown, as a URL's) and `extension` (none: no extension), of those the platforms' own engines mostly
/// don't read — AIFF and AIFF-C, CAF, WavPack, Monkey's Audio, DSF, DSDIFF —; the players play them on KompozR's
/// own engine where their platform's doesn't. Without the bytes, or before a Monkey's Audio file's ID3v2 tag (an MP3
/// starts so too), its extension says it.
pub fn sound_container(head: &[u8], extension: &str) -> Option<Container> {
    if head.len() >= 16 && !head.starts_with(b"ID3") {
        return if head.starts_with(b"FORM") && matches!(&head[8..12], b"AIFF" | b"AIFC") {
            Some(Container::Aiff)
        } else if head.starts_with(b"caff") {
            Some(Container::Caf)
        } else if head.starts_with(b"wvpk") {
            Some(Container::WavPack)
        } else if head.starts_with(b"MAC ") {
            Some(Container::Ape)
        } else if head.starts_with(b"DSD ") {
            Some(Container::Dsf)
        } else if head.starts_with(b"FRM8") && &head[12..16] == b"DSD " {
            Some(Container::Dff)
        } else {
            None
        };
    }
    let by_extension = match extension.to_ascii_lowercase().as_str() {
        "aif" | "aiff" | "aifc" => Container::Aiff,
        "caf" => Container::Caf,
        "wv" => Container::WavPack,
        "ape" => Container::Ape,
        "dsf" => Container::Dsf,
        "dff" => Container::Dff,
        _ => return None,
    };
    (!head.starts_with(b"ID3") || by_extension == Container::Ape).then_some(by_extension)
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

/// A sound track KompozR may decode, as the container describes it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SoundStream {
    /// Its [`DemuxedTrack::id`].
    pub id: u64,
    pub codec: Option<SoundCodec>,
    /// What its decoder is made with ([`SoundDecoder::new`](super::sound::SoundDecoder::new)'s `config`: Opus's
    /// `OpusHead`, Vorbis's headers Xiph-laced, FLAC's `fLaC` and metadata blocks).
    pub config: Vec<u8>,
    /// Its samples a second and channels as the container says (0: unknown).
    pub rate: u32,
    pub channels: usize,
    /// Where its sound ends (its last sample's end, where the container says: Ogg's last granule position, MP3's
    /// encoder padding): what is decoded past it is dropped.
    pub end_us: Option<i64>,
}

/// Times of sound packets the container doesn't give (a laced block's later frames, an Ogg page's packets after
/// the first): they follow the packet before.
pub const UNKNOWN_US: i64 = i64::MIN;

/// What a file is, as a [`VideoDemuxer`] read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Demuxed {
    pub container: Container,
    /// A WebM file (its DocType says so).
    pub webm: bool,
    pub tracks: Vec<DemuxedTrack>,
    /// The video track read (the first of a codec this build decodes, else the first one), if any.
    pub video: Option<VideoStream>,
    /// The sound tracks, in the file's order (those KompozR doesn't decode too, `codec` none).
    pub sound: Vec<SoundStream>,
    /// How long it lasts in microseconds, 0 when the file doesn't say.
    pub duration_us: i64,
}

/// (stage 21) What a sound file of one track lists: the track, its stream, its length.
fn sound_file(container: Container, stream: SoundStream, duration_us: i64) -> Demuxed {
    let track = DemuxedTrack {
        id: stream.id,
        kind: TrackType::AUDIO,
        mime: Some(stream.codec.map_or("audio/unknown", SoundCodec::mime).into()),
        language: None,
        label: None,
        width: 0,
        height: 0,
        default: true,
    };
    Demuxed { container, webm: false, tracks: vec![track], video: None, sound: vec![stream], duration_us }
}

/// (stage 21) `samples` at `rate` in µs (0 at no rate).
fn samples_us(samples: u64, rate: u64) -> i64 {
    if rate == 0 { 0 } else { i64::try_from(u128::from(samples) * 1_000_000 / u128::from(rate)).unwrap_or(i64::MAX) }
}

/// What reads one kind of container.
trait Reader: Send {
    fn next(&mut self, source: &mut Source) -> SourceNext;
    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64>;
    /// The padding at the end of the frame just given (µs).
    fn discard_us(&self) -> i64 {
        0
    }
}

/// The file, read within bounds.
pub(crate) struct Source {
    inner: Box<dyn ByteSource + Send>,
    len: u64,
    /// (stage 20) Read as it arrives ([`ByteSource::is_progressive`]): `len` unknown, read forward only.
    progressive: bool,
}

impl Source {
    fn new(inner: Box<dyn ByteSource + Send>) -> Source {
        let len = inner.len();
        let progressive = inner.is_progressive();
        Source { inner, len, progressive }
    }

    /// (stage 20) Whether `n` bytes at `at` can be read without waiting (always but for a progressive source's not
    /// yet come): a reader of such a source gives [`SourceNext::Pending`] until they have.
    fn has_arrived(&mut self, at: u64, n: u64) -> bool {
        !self.progressive || self.inner.has_arrived(at, n.min(MAX_FRAME))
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
    /// [`Demuxed::video`]'s codec says): its video track's frames (a file without a picture: its first sound
    /// track's packets).
    pub fn open(source: Box<dyn ByteSource + Send>) -> Option<VideoDemuxer> {
        VideoDemuxer::open_for(source, None)
    }

    /// The file read through `source` for its sound track `track` ([`SoundStream::id`]): its packets, every one
    /// a key frame, their times where the container says ([`UNKNOWN_US`] where not).
    pub fn open_sound(source: Box<dyn ByteSource + Send>, track: u64) -> Option<VideoDemuxer> {
        VideoDemuxer::open_for(source, Some(track))
    }

    fn open_for(source: Box<dyn ByteSource + Send>, sound: Option<u64>) -> Option<VideoDemuxer> {
        let mut source = Source::new(source);
        let head = source.read(0, 16);
        let mp4 =
            head.get(4..8).is_some_and(|k| matches!(k, b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip"));
        // (stage 20: a stream read as it arrives is read when it is a fragmented MP4's: module docs)
        if source.progressive && !mp4 {
            return None;
        }
        let (reader, info): (Box<dyn Reader>, Demuxed) = if head.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
            let (r, i) = matroska::Matroska::open(&mut source, sound)?;
            (Box::new(r), i)
        } else if head.starts_with(b"DKIF") {
            if sound.is_some() {
                return None;
            }
            let (r, i) = ivf::Ivf::open(&mut source)?;
            (Box::new(r), i)
        } else if head.starts_with(b"OggS") {
            let streams = ogg_sound::streams(&mut source);
            let video = if sound.is_none() { ogg::Ogg::open(&mut source) } else { None };
            match video {
                Some((r, mut i)) => {
                    i.sound = streams.into_iter().map(|s| s.stream).collect();
                    (Box::new(r) as Box<dyn Reader>, i)
                }
                None => {
                    let (r, i) = ogg_sound::OggSound::open(&mut source, streams, sound)?;
                    (Box::new(r), i)
                }
            }
        } else if mp4 {
            let (r, i) = mp4::Mp4::open(&mut source, sound)?;
            (Box::new(r), i)
        } else if head.starts_with(b"fLaC") {
            let (r, i) = flac::Flac::open(&mut source)?;
            (Box::new(r), i)
        } else if (head.starts_with(b"RIFF") || head.starts_with(b"RF64")) && head.get(8..12) == Some(b"WAVE") {
            let (r, i) = wav::Wav::open(&mut source)?;
            (Box::new(r), i)
        } else if head.starts_with(b"FORM") && matches!(head.get(8..12), Some(b"AIFF" | b"AIFC")) {
            let (r, i) = aiff::Aiff::open(&mut source)?;
            (Box::new(r), i)
        } else if head.starts_with(b"caff") {
            let (r, i) = caf::Caf::open(&mut source)?;
            (Box::new(r), i)
        } else if head.starts_with(b"wvpk") {
            let (r, i) = wv::WavPack::open(&mut source)?;
            (Box::new(r), i)
        } else if ape::starts(&mut source) {
            let (r, i) = ape::Ape::open(&mut source)?;
            (Box::new(r), i)
        } else if head.starts_with(b"DSD ") || (head.starts_with(b"FRM8") && head.get(12..16) == Some(b"DSD ")) {
            let (r, i) = dsd::Dsd::open(&mut source)?;
            (Box::new(r), i)
        } else if let Some((r, i)) = mpa::Mpa::open(&mut source) {
            (Box::new(r), i)
        } else {
            return None;
        };
        if let Some(track) = sound
            && !info.sound.iter().any(|s| s.id == track)
        {
            return None;
        }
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

    /// (stage 20) Whether it reads a stream as it arrives ([`ByteSource::is_progressive`]): forward only, no seeking.
    pub fn is_progressive(&self) -> bool {
        self.source.progressive
    }
}

impl CodedSource for VideoDemuxer {
    fn next(&mut self) -> SourceNext {
        self.reader.next(&mut self.source)
    }

    fn seek(&mut self, us: i64) -> Option<i64> {
        self.reader.seek(&mut self.source, us)
    }

    fn discard_us(&self) -> i64 {
        self.reader.discard_us()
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
