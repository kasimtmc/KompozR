//! What a media file's container says about its video's colours beyond the codec's own tags (stage 17 V9), read the
//! same way for every platform's engine: a camera's log encoding named in its metadata ([`LogCurve`]), its Dolby
//! Vision configuration (`dvcC`/`dvvC`/`dvwC` in MP4, Matroska's block addition mapping) and, through the file's own
//! sample tables, the HDR10+ metadata each frame carries ([`Hdr10PlusIndex`]) — for the engines whose platform
//! decoder doesn't hand it over with its pictures.
//!
//! The file is read through [`ByteSource`]: a file (seeked, only the boxes and elements needed) or, where reading at
//! will isn't possible (a page's fetched head and tail), the windows of it that were fetched.

use super::dynamic::{DolbyVisionConfig, DynamicHdr, SampleCodec, dynamic_in_sample};
use super::grading::LogCurve;
use super::{ColorPrimaries, ColorTransfer, VideoColor, YCbCrMatrix};

/// Bytes of a media file read at given offsets.
pub trait ByteSource {
    /// The file's length in bytes.
    fn len(&self) -> u64;
    /// Reads at `at` into `buf`, as many bytes as there are (fewer at the end, 0 where nothing can be read).
    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize;
    /// Whether it has no bytes.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// (stage 20) Whether it is a stream read as it arrives (an HTTP response of no known length — a live stream —
    /// read forward on its one connection): [`len`](Self::len) is `u64::MAX`, a read waits for its bytes (fewer only
    /// where the stream ended), bytes far behind the furthest read are gone (read as none), and it can't be opened
    /// again: a second reader of it is [`another_reader`](Self::another_reader)'s. What reads it goes forward and
    /// doesn't seek.
    fn is_progressive(&self) -> bool {
        false
    }
    /// (stage 20) Another reader of the same bytes, for a source that can't be opened again (a progressive stream's:
    /// the same connection read); none for the others.
    fn another_reader(&self) -> Option<Box<dyn ByteSource + Send>> {
        None
    }
    /// (stage 20) Whether a read of `len` bytes at `at` would get them without waiting (a progressive stream's that
    /// came, or where it ended); a reader that mustn't wait (a player's thread, which shows frames between reads)
    /// reads once they have. Always for the others.
    fn has_arrived(&mut self, at: u64, len: u64) -> bool {
        let _ = (at, len);
        true
    }
    /// (stage 20) Gives up the source for every reader of it (a progressive stream's: reads waiting for its bytes
    /// end at once, its connection closes); nothing for the others.
    fn close(&self) {}
}

impl ByteSource for std::fs::File {
    fn len(&self) -> u64 {
        self.metadata().map_or(0, |m| m.len())
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        use std::io::{Read, Seek, SeekFrom};
        if self.seek(SeekFrom::Start(at)).is_err() {
            return 0;
        }
        let mut n = 0;
        while n < buf.len() {
            match self.read(&mut buf[n..]) {
                Ok(0) | Err(_) => break,
                Ok(k) => n += k,
            }
        }
        n
    }
}

/// A file's bytes in memory.
pub struct Bytes<'a>(pub &'a [u8]);

impl ByteSource for Bytes<'_> {
    fn len(&self) -> u64 {
        self.0.len() as u64
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let at = (at.min(self.0.len() as u64)) as usize;
        let n = (self.0.len() - at).min(buf.len());
        buf[..n].copy_from_slice(&self.0[at..at + n]);
        n
    }
}

/// A reader that seeks (an engine's own source reader) as a [`ByteSource`] of `.1` bytes.
pub struct Seekable<R>(pub R, pub u64);

impl<R: std::io::Read + std::io::Seek> ByteSource for Seekable<R> {
    fn len(&self) -> u64 {
        self.1
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        if self.0.seek(std::io::SeekFrom::Start(at)).is_err() {
            return 0;
        }
        let mut n = 0;
        while n < buf.len() {
            match self.0.read(&mut buf[n..]) {
                Ok(0) | Err(_) => break,
                Ok(k) => n += k,
            }
        }
        n
    }
}

/// The parts of a file that were fetched: its leading bytes and its last ones (`len` the whole file's length; reads
/// elsewhere give nothing).
pub struct HeadAndTail {
    pub head: Vec<u8>,
    pub tail: Vec<u8>,
    pub len: u64,
}

impl ByteSource for HeadAndTail {
    fn len(&self) -> u64 {
        self.len
    }

    fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
        let copy = |from: &[u8], at: usize, buf: &mut [u8]| {
            let n = from.len().saturating_sub(at).min(buf.len());
            buf[..n].copy_from_slice(&from[at..at + n]);
            n
        };
        if at < self.head.len() as u64 {
            return copy(&self.head, at as usize, buf);
        }
        let tail_start = self.len.saturating_sub(self.tail.len() as u64);
        if at >= tail_start {
            return copy(&self.tail, (at - tail_start) as usize, buf);
        }
        0
    }
}

/// What a file's container says of its video's colours.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct ContainerColor {
    /// The log encoding its camera metadata names.
    pub log: Option<LogCurve>,
    /// Its video track's Dolby Vision configuration.
    pub dolby_vision: Option<DolbyVisionConfig>,
    /// Whether its first video samples carry dynamic HDR metadata: HDR10+'s, or (stage 18) a Dolby Vision RPU's
    /// level 1.
    pub hdr10plus: bool,
}

impl ContainerColor {
    /// The colours a decoder's frames are taken as: `forced` (a Dolby Vision base layer's, see
    /// [`DolbyVisionConfig::decide`]) over what the frame says, then log footage's transfer where the frame isn't
    /// HDR (cameras tag their log video as BT.709 or leave it untagged).
    pub fn apply(&self, color: &mut VideoColor, forced: Option<(ColorTransfer, ColorPrimaries, YCbCrMatrix)>) {
        apply_colors(color, forced, self.log);
    }
}

/// `forced` colours (a Dolby Vision base layer's) set over `color`'s, then `log`'s transfer where it isn't HDR.
pub fn apply_colors(
    color: &mut VideoColor,
    forced: Option<(ColorTransfer, ColorPrimaries, YCbCrMatrix)>,
    log: Option<LogCurve>,
) {
    if let Some((transfer, primaries, matrix)) = forced {
        color.transfer = transfer;
        color.primaries = primaries;
        color.matrix = matrix;
    }
    if let Some(curve) = log
        && !color.transfer.is_hdr()
    {
        color.transfer = ColorTransfer::Log(curve);
    }
}

/// What `source` (an MP4/MOV or Matroska/WebM file) says of its video's colours; nothing for other files.
pub fn probe(source: &mut dyn ByteSource) -> ContainerColor {
    match Container::read(source, 2) {
        Some(mut c) => ContainerColor {
            log: c.log,
            dolby_vision: c.dolby_vision,
            hdr10plus: c.video.as_mut().is_some_and(|v| v.first_has_hdr10plus(source)),
        },
        None => ContainerColor::default(),
    }
}

/// [`probe`] of a file on disk (nothing if it can't be opened).
pub fn probe_file(path: &std::path::Path) -> ContainerColor {
    std::fs::File::open(path).map(|mut f| probe(&mut f)).unwrap_or_default()
}

/// The local file a media URI names (a path, `file://` URI), if it is one.
pub fn local_path(uri: &str) -> Option<std::path::PathBuf> {
    if let Some(rest) = uri.strip_prefix("file://") {
        let rest = rest.strip_prefix("localhost").unwrap_or(rest);
        let decoded = percent_decode(rest);
        // (file:///C:/… on Windows)
        let decoded = match decoded.as_bytes() {
            [b'/', d, b':', ..] if d.is_ascii_alphabetic() => decoded[1..].to_string(),
            _ => decoded,
        };
        return Some(decoded.into());
    }
    if uri.contains("://") || uri.starts_with("content:") || uri.starts_with("asset:") || uri.starts_with("fd:") {
        return None;
    }
    Some(uri.into())
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex =
            b.get(i + 1..i + 3).and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        match hex {
            Some(v) if b[i] == b'%' => {
                out.push(v);
                i += 3;
            }
            _ => {
                out.push(b[i]);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A camera's log encoding named in an MP4/MOV file's metadata (the `udta`, `meta`, `uuid` and `XMP_` boxes of the
/// file, its `moov` and tracks: where Sony's XAVC XML, Panasonic's, Canon's and phones' camera keys are), read from
/// the file's leading bytes and its last ones (`moov` comes first or last). Only metadata boxes are looked into:
/// coded pictures could hold any bytes.
pub fn log_curve_in_mp4(head: &[u8], tail: &[u8]) -> Option<LogCurve> {
    let mut found = Vec::new();
    collect_metadata(head, 0, &mut found);
    // (the tail: from the first box header that parses — `moov` at the end of a file written in one pass)
    if let Some(at) = tail.windows(4).position(|w| w == b"moov").filter(|&p| p >= 4) {
        collect_metadata(&tail[at - 4..], 0, &mut found);
    }
    LogCurve::detect(&found)
}

fn collect_metadata(data: &[u8], depth: usize, out: &mut Vec<u8>) {
    for (kind, body) in boxes(data) {
        match &kind {
            b"moov" | b"trak" | b"mdia" | b"minf" | b"stbl" | b"edts" if depth < 6 => {
                collect_metadata(body, depth + 1, out)
            }
            b"udta" | b"meta" | b"uuid" | b"XMP_" | b"keys" | b"ilst" => {
                out.extend_from_slice(&body[..body.len().min(256 * 1024)]);
                out.push(0);
            }
            _ => {}
        }
    }
}

/// The boxes of `data` (an MP4 box's body, or a file's bytes): kind and body, until one doesn't fit.
#[doc(hidden)]
pub fn boxes(data: &[u8]) -> impl Iterator<Item = ([u8; 4], &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        if at + 8 > data.len() {
            return None;
        }
        let size32 = u32::from_be_bytes(data[at..at + 4].try_into().ok()?) as usize;
        let kind: [u8; 4] = data[at + 4..at + 8].try_into().ok()?;
        let (header, size) = match size32 {
            1 if at + 16 <= data.len() => (16, u64::from_be_bytes(data[at + 8..at + 16].try_into().ok()?) as usize),
            0 => (8, data.len() - at),
            n => (8, n),
        };
        if size < header {
            return None;
        }
        let end = at.saturating_add(size).min(data.len());
        let body = &data[(at + header).min(end)..end];
        at = if size == 0 { data.len() } else { end };
        Some((kind, body))
    })
}

#[doc(hidden)]
pub fn child<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<&'a [u8]> {
    boxes(data).find(|(k, _)| k == kind).map(|(_, b)| b)
}

#[doc(hidden)]
pub fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

#[doc(hidden)]
pub fn be64(b: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_be_bytes(b.get(at..at + 8)?.try_into().ok()?))
}

/// A video track's samples: presentation time (µs), file offset, size; sorted by time.
#[derive(Clone, Debug, Default)]
struct VideoSamples {
    codec: Option<SampleCodec>,
    length_size: usize,
    samples: Vec<(i64, u64, u32)>,
    /// HDR10+ carried beside the samples (Matroska's BlockAdditional, ITU-T T.35): time and payload's dynamic.
    additions: Vec<(i64, DynamicHdr)>,
    /// (stage 18) Matroska's clusters not walked yet (an index walks them as the times asked for come).
    walk: Option<MatroskaWalk>,
}

/// (stage 18) A Matroska file's clusters (body start and end), walked in order up to `next`.
#[derive(Clone, Debug, Default)]
struct MatroskaWalk {
    clusters: Vec<(u64, u64)>,
    next: usize,
    number: u64,
    scale_ns: u64,
}

impl VideoSamples {
    /// Matroska's clusters walked (their blocks and BlockAdditions read) until one has a frame after `pts_us`.
    fn walk_to(&mut self, source: &mut dyn ByteSource, pts_us: i64) {
        let Some(mut walk) = self.walk.take() else { return };
        while walk.next < walk.clusters.len() && self.samples.last().is_none_or(|s| s.0 <= pts_us + 1000) {
            let (from, to) = walk.clusters[walk.next];
            walk.next += 1;
            let (samples, additions) = (self.samples.len(), self.additions.len());
            matroska_cluster(source, from, to, walk.number, walk.scale_ns, self);
            // (a cluster's frames come after the ones before; within it, in decoding order)
            self.samples[samples..].sort_by_key(|s| s.0);
            self.additions[additions..].sort_by_key(|s| s.0);
            if samples > 0 && self.samples[samples - 1].0 > self.samples.get(samples).map_or(i64::MAX, |s| s.0) {
                self.samples.sort_by_key(|s| s.0);
                self.additions.sort_by_key(|s| s.0);
            }
        }
        self.walk = Some(walk);
    }

    fn first_has_hdr10plus(&mut self, source: &mut dyn ByteSource) -> bool {
        self.walk_to(source, 0);
        if !self.additions.is_empty() {
            return true;
        }
        let Some(codec) = self.codec else { return false };
        self.samples
            .iter()
            .take(8)
            .any(|&(_, offset, size)| read_hdr10plus(source, codec, self.length_size, offset, size).is_some())
    }
}

fn read_hdr10plus(
    source: &mut dyn ByteSource,
    codec: SampleCodec,
    length_size: usize,
    offset: u64,
    size: u32,
) -> Option<DynamicHdr> {
    // (the metadata comes before the picture's slices: the sample's first bytes are enough)
    let mut buf = vec![0; (size as usize).min(64 * 1024)];
    let n = source.read_at(offset, &mut buf);
    dynamic_in_sample(&buf[..n], codec, length_size)
}

/// What [`Container::read`] found.
#[derive(Default)]
struct Container {
    log: Option<LogCurve>,
    dolby_vision: Option<DolbyVisionConfig>,
    video: Option<VideoSamples>,
}

/// The most of a `moov` (or of Matroska's elements other than clusters) read into memory.
const MAX_HEADER: u64 = 64 << 20;

impl Container {
    fn read(source: &mut dyn ByteSource, clusters: usize) -> Option<Container> {
        Container::read_with(source, clusters, false)
    }

    /// (stage 18) As [`read`](Container::read), Matroska's clusters listed but their blocks left to walk (`lazy`).
    fn read_with(source: &mut dyn ByteSource, clusters: usize, lazy: bool) -> Option<Container> {
        let mut magic = [0u8; 12];
        if source.read_at(0, &mut magic) < 8 {
            return None;
        }
        if magic[..4] == [0x1A, 0x45, 0xDF, 0xA3] {
            return Some(matroska(source, clusters, lazy));
        }
        if matches!(&magic[4..8], b"ftyp" | b"moov" | b"mdat" | b"free" | b"wide" | b"skip" | b"pnot") {
            return Some(mp4(source));
        }
        None
    }
}

fn mp4(source: &mut dyn ByteSource) -> Container {
    let mut c = Container::default();
    let mut metadata = Vec::new();
    let len = source.len();
    let mut at = 0u64;
    while at + 8 <= len {
        let mut h = [0u8; 16];
        if source.read_at(at, &mut h) < 8 {
            break;
        }
        let size32 = u32::from_be_bytes([h[0], h[1], h[2], h[3]]) as u64;
        let kind = [h[4], h[5], h[6], h[7]];
        let (header, size) = match size32 {
            1 => (16, u64::from_be_bytes(h[8..16].try_into().unwrap_or_default())),
            0 => (8, len - at),
            n => (8, n),
        };
        if size < header {
            break;
        }
        if matches!(&kind, b"moov" | b"udta" | b"meta" | b"uuid" | b"XMP_") && size - header <= MAX_HEADER {
            // (as much of its body as the file holds)
            let mut body = vec![0; (size - header).min((len - at).saturating_sub(header)) as usize];
            let n = source.read_at(at + header, &mut body);
            body.truncate(n);
            if &kind == b"moov" {
                collect_metadata(&body, 1, &mut metadata);
                for (k, trak) in boxes(&body) {
                    if &k == b"trak"
                        && c.video.is_none()
                        && let Some((samples, dv)) = mp4_video_track(trak)
                    {
                        c.video = Some(samples);
                        c.dolby_vision = dv;
                    }
                }
            } else {
                metadata.extend_from_slice(&body[..body.len().min(256 * 1024)]);
                metadata.push(0);
            }
        }
        // (a box running past the file's end is its last: the file was cut short, and nothing follows it)
        match at.checked_add(size) {
            Some(end) if end <= len => at = end,
            _ => break,
        }
    }
    c.log = LogCurve::detect(&metadata);
    c
}

/// A `trak` that is video: its samples' table and its Dolby Vision configuration.
fn mp4_video_track(trak: &[u8]) -> Option<(VideoSamples, Option<DolbyVisionConfig>)> {
    let mdia = child(trak, b"mdia")?;
    let hdlr = child(mdia, b"hdlr")?;
    if hdlr.get(8..12)? != b"vide" {
        return None;
    }
    let mdhd = child(mdia, b"mdhd")?;
    let timescale = if mdhd.first() == Some(&1) { be32(mdhd, 20)? } else { be32(mdhd, 12)? }.max(1) as i64;
    let stbl = child(child(mdia, b"minf")?, b"stbl")?;
    let stsd = child(stbl, b"stsd")?;
    let (entry_kind, entry) = boxes(stsd.get(8..)?).next()?;
    // (a visual sample entry's 78 bytes, then its boxes)
    let children = entry.get(78..).unwrap_or(&[]);
    let mut codec = match &entry_kind {
        b"hvc1" | b"hev1" | b"dvh1" | b"dvhe" => Some(SampleCodec::Hevc),
        b"avc1" | b"avc3" | b"dva1" | b"dvav" => Some(SampleCodec::H264),
        b"av01" | b"dav1" => Some(SampleCodec::Av1),
        _ => None,
    };
    let mut length_size = 4;
    if let Some(hvcc) = child(children, b"hvcC") {
        length_size = usize::from(hvcc.get(21).map_or(3, |b| b & 3)) + 1;
        codec = Some(SampleCodec::Hevc);
    } else if let Some(avcc) = child(children, b"avcC") {
        length_size = usize::from(avcc.get(4).map_or(3, |b| b & 3)) + 1;
        codec = Some(SampleCodec::H264);
    }
    let dv = [b"dvcC", b"dvvC", b"dvwC"].iter().find_map(|k| child(children, k)).and_then(DolbyVisionConfig::parse);
    // Times: decoding (stts) + composition offsets (ctts) - the edit list's start.
    let stsz = child(stbl, b"stsz")?;
    let fixed = be32(stsz, 4)?;
    // (a sample's size each, unless they all have the same one: then at most 10 million)
    let samples_said = (be32(stsz, 8)? as usize).min(if fixed == 0 { stsz.len() / 4 } else { 10_000_000 });
    let mut dts = Vec::new();
    let mut t = 0i64;
    if let Some(stts) = child(stbl, b"stts") {
        for i in 0..be32(stts, 4).unwrap_or(0) as usize {
            let (Some(count), Some(delta)) = (be32(stts, 8 + i * 8), be32(stts, 12 + i * 8)) else { break };
            // (no more than the samples there are: a damaged table's counts aren't believed)
            for _ in 0..(count as usize).min(samples_said.saturating_sub(dts.len())) {
                dts.push(t);
                t += i64::from(delta);
            }
        }
    }
    let n = dts.len();
    let mut cts = vec![0i64; n];
    if let Some(ctts) = child(stbl, b"ctts") {
        let signed = ctts.first() == Some(&1);
        let mut s = 0;
        for i in 0..be32(ctts, 4).unwrap_or(0) as usize {
            let (Some(count), Some(off)) = (be32(ctts, 8 + i * 8), be32(ctts, 12 + i * 8)) else { break };
            let off = if signed { i64::from(off as i32) } else { i64::from(off) };
            for _ in 0..(count as usize).min(n - s) {
                cts[s] = off;
                s += 1;
            }
        }
    }
    let shift = child(trak, b"edts")
        .and_then(|e| child(e, b"elst"))
        .and_then(|elst| {
            let v1 = elst.first() == Some(&1);
            let count = be32(elst, 4)? as usize;
            (0..count).find_map(|i| {
                let media_time =
                    if v1 { be64(elst, 8 + i * 20 + 8)? as i64 } else { i64::from(be32(elst, 8 + i * 12 + 4)? as i32) };
                (media_time >= 0).then_some(media_time)
            })
        })
        .unwrap_or(0);
    // Sizes and offsets: stsz, stsc's chunks of stco/co64.
    let count = samples_said;
    let size = |i: usize| if fixed != 0 { Some(fixed) } else { be32(stsz, 12 + i * 4) };
    let chunks: Vec<u64> = if let Some(stco) = child(stbl, b"stco") {
        (0..be32(stco, 4)? as usize).map_while(|i| be32(stco, 8 + i * 4).map(u64::from)).collect()
    } else {
        let co64 = child(stbl, b"co64")?;
        (0..be32(co64, 4)? as usize).map_while(|i| be64(co64, 8 + i * 8)).collect()
    };
    let stsc = child(stbl, b"stsc")?;
    let runs: Vec<(usize, u32)> = (0..be32(stsc, 4)? as usize)
        .map_while(|i| Some((be32(stsc, 8 + i * 12)? as usize, be32(stsc, 12 + i * 12)?)))
        .collect();
    let mut samples = Vec::with_capacity(count);
    let mut sample = 0usize;
    for (r, &(first, per_chunk)) in runs.iter().enumerate() {
        let last = runs.get(r + 1).map_or(chunks.len() + 1, |n| n.0);
        for chunk in first..last {
            let Some(&base) = chunks.get(chunk.wrapping_sub(1)) else { break };
            let mut offset = base;
            for _ in 0..per_chunk {
                if sample >= count.min(n) {
                    break;
                }
                let Some(s) = size(sample) else { break };
                let pts = (i128::from(dts[sample]) + i128::from(cts[sample]) - i128::from(shift)) * 1_000_000
                    / i128::from(timescale);
                samples.push((pts as i64, offset, s));
                offset = offset.saturating_add(u64::from(s));
                sample += 1;
            }
        }
    }
    samples.sort_by_key(|s| s.0);
    Some((VideoSamples { codec, length_size, samples, additions: Vec::new(), walk: None }, dv))
}

// ---- Matroska ----

/// An EBML element's ID (with its length marker bits) and data size at `at`, and its header's length.
fn ebml_header(source: &mut dyn ByteSource, at: u64) -> Option<(u32, Option<u64>, u64)> {
    let mut h = [0u8; 12];
    let n = source.read_at(at, &mut h);
    let (id, id_len) = vint(&h[..n], true)?;
    let (size, size_len) = vint(&h[id_len..n], false)?;
    // (all ones: unknown size)
    let unknown = size == (1u64 << (7 * size_len)) - 1;
    Some((id as u32, (!unknown).then_some(size), (id_len + size_len) as u64))
}

/// An EBML variable-length integer (`keep_marker`: an ID, its marker kept) and its length.
#[doc(hidden)]
pub fn vint(b: &[u8], keep_marker: bool) -> Option<(u64, usize)> {
    let first = *b.first()?;
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || b.len() < len {
        return None;
    }
    let mut v = if keep_marker { u64::from(first) } else { u64::from(first) & (0xFF >> len) };
    for &x in &b[1..len] {
        v = (v << 8) | u64::from(x);
    }
    Some((v, len))
}

#[doc(hidden)]
pub fn uint(b: &[u8]) -> u64 {
    b.iter().take(8).fold(0, |v, &x| (v << 8) | u64::from(x))
}

/// The child elements of an element's body in memory: ID and data.
#[doc(hidden)]
pub fn elements(data: &[u8]) -> impl Iterator<Item = (u32, &[u8])> {
    let mut at = 0usize;
    std::iter::from_fn(move || {
        let (id, il) = vint(data.get(at..)?, true)?;
        let (size, sl) = vint(data.get(at + il..)?, false)?;
        let start = at + il + sl;
        let end = start.saturating_add(size as usize).min(data.len());
        if start > data.len() {
            return None;
        }
        at = end;
        Some((id as u32, &data[start..end]))
    })
}

const SEGMENT: u32 = 0x1853_8067;
const CLUSTER: u32 = 0x1F43_B675;
const TRACKS: u32 = 0x1654_AE6B;
const INFO: u32 = 0x1549_A966;
const TAGS: u32 = 0x1254_C367;
const SEEK_HEAD: u32 = 0x114D_9B74;

fn matroska(source: &mut dyn ByteSource, max_clusters: usize, lazy: bool) -> Container {
    let mut c = Container::default();
    let len = source.len();
    let mut at = 0u64;
    // EBML header, then the Segment.
    let mut segment = None;
    while let Some((id, size, header)) = ebml_header(source, at) {
        if id == SEGMENT {
            segment = Some((at + header, size.map_or(len, |s| (at + header).saturating_add(s).min(len))));
            break;
        }
        at = at.saturating_add(header + size.unwrap_or(0));
        if at >= len {
            break;
        }
    }
    let Some((start, end)) = segment else { return c };
    let mut metadata = Vec::new();
    let mut scale_ns = 1_000_000u64;
    let mut track: Option<(u64, VideoSamples)> = None;
    let mut clusters = Vec::new();
    let mut seen_tags = false;
    let mut tags_at = None;
    let read_body = |source: &mut dyn ByteSource, from: u64, size: u64| {
        let mut body = vec![0; size.min(MAX_HEADER) as usize];
        let n = source.read_at(from, &mut body);
        body.truncate(n);
        body
    };
    let mut at = start;
    // (no further than the clusters asked for: each one's header is a read, over HTTP a request, and the tags at a
    // file's end are found through its seek head)
    while at < end && clusters.len() < max_clusters {
        let Some((id, size, header)) = ebml_header(source, at) else { break };
        let body_at = at + header;
        let Some(size) = size else {
            // (an unknown-sized cluster: a live file; its blocks to the end)
            if id == CLUSTER {
                clusters.push((body_at, end));
            }
            break;
        };
        match id {
            INFO => {
                let body = read_body(source, body_at, size);
                if let Some((_, s)) = elements(&body).find(|e| e.0 == 0x2A_D7B1) {
                    scale_ns = uint(s).max(1);
                }
                metadata.extend_from_slice(&body);
                metadata.push(0);
            }
            TRACKS => {
                let body = read_body(source, body_at, size);
                for (_, entry) in elements(&body).filter(|e| e.0 == 0xAE) {
                    if track.is_none()
                        && let Some((number, samples, dv)) = matroska_video_track(entry)
                    {
                        track = Some((number, samples));
                        c.dolby_vision = dv;
                    }
                }
            }
            TAGS => {
                seen_tags = true;
                metadata.extend_from_slice(&read_body(source, body_at, size));
                metadata.push(0);
            }
            SEEK_HEAD => {
                let body = read_body(source, body_at, size);
                for (_, seek) in elements(&body).filter(|e| e.0 == 0x4DBB) {
                    let id = elements(seek).find(|e| e.0 == 0x53AB).map(|e| uint(e.1) as u32);
                    let pos = elements(seek).find(|e| e.0 == 0x53AC).map(|e| uint(e.1));
                    if id == Some(TAGS) {
                        tags_at = pos.map(|p| start.saturating_add(p));
                    }
                }
            }
            CLUSTER => clusters.push((body_at, body_at.saturating_add(size).min(end))),
            _ => {}
        }
        at = body_at.saturating_add(size);
    }
    if !seen_tags
        && let Some(tags) = tags_at
        && let Some((TAGS, Some(size), header)) = ebml_header(source, tags)
    {
        metadata.extend_from_slice(&read_body(source, tags.saturating_add(header), size));
    }
    c.log = LogCurve::detect(&metadata);
    if let Some((number, mut samples)) = track {
        if lazy {
            samples.walk = Some(MatroskaWalk { clusters, next: 0, number, scale_ns });
            c.video = Some(samples);
            return c;
        }
        for (from, to) in clusters.into_iter().take(max_clusters) {
            matroska_cluster(source, from, to, number, scale_ns, &mut samples);
        }
        samples.samples.sort_by_key(|s| s.0);
        samples.additions.sort_by_key(|s| s.0);
        c.video = Some(samples);
    }
    c
}

fn matroska_video_track(entry: &[u8]) -> Option<(u64, VideoSamples, Option<DolbyVisionConfig>)> {
    let mut number = None;
    let mut video = false;
    let mut codec = None;
    let mut private: &[u8] = &[];
    let mut dv = None;
    for (id, data) in elements(entry) {
        match id {
            0xD7 => number = Some(uint(data)),
            0x83 => video = uint(data) == 1,
            0x86 => {
                codec = match data {
                    b"V_MPEGH/ISO/HEVC" => Some(SampleCodec::Hevc),
                    b"V_MPEG4/ISO/AVC" => Some(SampleCodec::H264),
                    b"V_AV1" => Some(SampleCodec::Av1),
                    _ => None,
                }
            }
            0x63A2 => private = data,
            // BlockAdditionMapping: its type 'dvcC'/'dvvC'/'dvwC' and the record
            0x41E4 => {
                let kind = elements(data).find(|e| e.0 == 0x41E7).map(|e| uint(e.1) as u32);
                if matches!(kind.map(u32::to_be_bytes).as_ref(), Some(b"dvcC" | b"dvvC" | b"dvwC")) {
                    dv = elements(data).find(|e| e.0 == 0x41ED).and_then(|e| DolbyVisionConfig::parse(e.1));
                }
            }
            _ => {}
        }
    }
    if !video {
        return None;
    }
    let length_size = match codec {
        Some(SampleCodec::Hevc) => usize::from(private.get(21).map_or(3, |b| b & 3)) + 1,
        Some(SampleCodec::H264) => usize::from(private.get(4).map_or(3, |b| b & 3)) + 1,
        _ => 4,
    };
    Some((number?, VideoSamples { codec, length_size, ..VideoSamples::default() }, dv))
}

/// A cluster's blocks of track `number` into `samples` (their data's offset and size, at their time).
fn matroska_cluster(
    source: &mut dyn ByteSource,
    from: u64,
    to: u64,
    number: u64,
    scale_ns: u64,
    samples: &mut VideoSamples,
) {
    let mut cluster_time = 0u64;
    let mut at = from;
    let us = |t: i64| (t as i128 * scale_ns as i128 / 1000) as i64;
    while at < to {
        let Some((id, Some(size), header)) = ebml_header(source, at) else { break };
        let body = at + header;
        match id {
            0xE7 => {
                let mut b = vec![0; size.min(8) as usize];
                source.read_at(body, &mut b);
                cluster_time = uint(&b);
            }
            // SimpleBlock
            0xA3 => {
                if let Some((time, data_at)) = block(source, body, number) {
                    samples.samples.push((
                        us((cluster_time as i64).saturating_add(time)),
                        data_at,
                        body.saturating_add(size).saturating_sub(data_at) as u32,
                    ));
                }
            }
            // BlockGroup: its Block and the HDR10+ its BlockAdditions carry (its children's headers read, the
            // frame's data skipped: only the additions are read whole)
            0xA0 => {
                let end = body.saturating_add(size);
                let (mut child, mut time, mut adds) = (body, None, Vec::new());
                while child < end {
                    let Some((id, Some(child_size), header)) = ebml_header(source, child) else { break };
                    let child_body = child + header;
                    match id {
                        0xA1 => {
                            if let Some((t, data_at)) = block(source, child_body, number) {
                                let t = us((cluster_time as i64).saturating_add(t));
                                time = Some(t);
                                let data_end = child_body.saturating_add(child_size);
                                samples.samples.push((t, data_at, data_end.saturating_sub(data_at) as u32));
                            }
                        }
                        0x75A1 => {
                            let mut b = vec![0; child_size.min(1 << 20) as usize];
                            let n = source.read_at(child_body, &mut b);
                            b.truncate(n);
                            adds = b;
                        }
                        _ => {}
                    }
                    child = child_body.saturating_add(child_size);
                }
                if let Some(time) = time {
                    for (_, more) in elements(&adds).filter(|e| e.0 == 0xA6) {
                        let id = elements(more).find(|e| e.0 == 0xEE).map_or(1, |e| uint(e.1));
                        if id == 4
                            && let Some((_, payload)) = elements(more).find(|e| e.0 == 0xA5)
                            && let Some(h) = super::dynamic::Hdr10Plus::parse_t35(payload)
                        {
                            samples.additions.push((time, h.dynamic()));
                        }
                    }
                }
            }
            _ => {}
        }
        at = body.saturating_add(size);
    }
}

/// A block's time (relative to its cluster) and where its frame's data starts, if it is of track `number` (laced
/// blocks: not taken).
fn block(source: &mut dyn ByteSource, at: u64, number: u64) -> Option<(i64, u64)> {
    let mut h = [0u8; 12];
    let n = source.read_at(at, &mut h);
    let (track, len) = vint(&h[..n], false)?;
    if track != number || n < len + 3 {
        return None;
    }
    let time = i16::from_be_bytes([h[len], h[len + 1]]) as i64;
    let flags = h[len + 2];
    if flags & 0x06 != 0 {
        return None;
    }
    Some((time, at + len as u64 + 3))
}

/// The HDR10+ metadata of a file's video frames, read from its own samples when a frame is shown (the engines
/// whose platform decoder doesn't hand it over): MP4/MOV through its sample tables, Matroska/WebM through its
/// clusters' blocks (and their BlockAdditional T.35 metadata, VP9's).
pub struct Hdr10PlusIndex {
    source: Box<dyn ByteSource + Send>,
    video: VideoSamples,
    last: Option<(usize, Option<DynamicHdr>)>,
}

impl std::fmt::Debug for Hdr10PlusIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Hdr10PlusIndex({} samples)", self.video.samples.len())
    }
}

impl Hdr10PlusIndex {
    /// The index of a file whose video carries HDR10+ (none for other files: nothing to look up).
    pub fn open(mut source: Box<dyn ByteSource + Send>) -> Option<Hdr10PlusIndex> {
        let container = Container::read_with(source.as_mut(), usize::MAX, true)?;
        let mut video = container.video?;
        if !video.first_has_hdr10plus(source.as_mut()) {
            return None;
        }
        Some(Hdr10PlusIndex { source, video, last: None })
    }

    /// [`open`](Hdr10PlusIndex::open) of a file on disk.
    pub fn open_file(path: &std::path::Path) -> Option<Hdr10PlusIndex> {
        let file = std::fs::File::open(path).ok()?;
        Hdr10PlusIndex::open(Box::new(file))
    }

    /// The metadata of the frame shown at `pts_us` (the latest frame at or before it, within a millisecond).
    pub fn at(&mut self, pts_us: i64) -> Option<DynamicHdr> {
        self.video.walk_to(self.source.as_mut(), pts_us);
        let target = pts_us.saturating_add(1000);
        if !self.video.additions.is_empty() {
            let i = self.video.additions.partition_point(|a| a.0 <= target);
            return i.checked_sub(1).map(|i| self.video.additions[i].1);
        }
        let i = self.video.samples.partition_point(|s| s.0 <= target).checked_sub(1)?;
        if let Some((j, d)) = self.last
            && j == i
        {
            return d;
        }
        let (_, offset, size) = self.video.samples[i];
        let d = read_hdr10plus(self.source.as_mut(), self.video.codec?, self.video.length_size, offset, size);
        self.last = Some((i, d));
        d
    }

    /// (stage 18) The metadata carried beside the frame at `pts_us` itself (within a millisecond): Matroska's
    /// BlockAdditional of that block (VP9's HDR10+), what a demuxer that reads it gives the frame's decoder; none for
    /// a frame without (not the one before's).
    pub fn exact(&mut self, pts_us: i64) -> Option<DynamicHdr> {
        self.video.walk_to(self.source.as_mut(), pts_us);
        let i = self.video.additions.partition_point(|a| a.0 < pts_us.saturating_sub(1000));
        self.video.additions.get(i).filter(|a| a.0 <= pts_us.saturating_add(1000)).map(|a| a.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn boxed(kind: &[u8], body: &[u8]) -> Vec<u8> {
        let mut b = ((body.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend_from_slice(kind);
        b.extend_from_slice(body);
        b
    }

    #[test]
    fn a_log_encoding_is_found_only_in_metadata_boxes() {
        let xml = boxed(b"meta", b"<NonRealTimeMeta><CaptureGammaEquation value=\"s-log3-cine\"/>");
        let moov = boxed(b"moov", &[boxed(b"mvhd", &[0; 20]), boxed(b"udta", &xml)].concat());
        let file = [boxed(b"ftyp", b"XAVC"), moov.clone(), boxed(b"mdat", b"v-log in the pictures")].concat();
        assert_eq!(log_curve_in_mp4(&file, &[]), Some(LogCurve::SLog3));
        assert_eq!(
            probe(&mut HeadAndTail { len: file.len() as u64, head: file.clone(), tail: vec![] }).log,
            Some(LogCurve::SLog3)
        );
        // (log named only in the coded data: not log)
        let plain = [boxed(b"ftyp", b"isom"), boxed(b"mdat", b"v-log s-log3")].concat();
        assert_eq!(log_curve_in_mp4(&plain, &[]), None);
        // (moov at the end)
        assert_eq!(log_curve_in_mp4(&plain, &moov), Some(LogCurve::SLog3));
        let both = [plain.clone(), moov.clone()].concat();
        let mut windows =
            HeadAndTail { len: both.len() as u64, head: both[..20].to_vec(), tail: both[plain.len()..].to_vec() };
        assert_eq!(probe(&mut windows).log, Some(LogCurve::SLog3));
    }

    #[test]
    fn a_box_running_past_the_file_end_is_its_last() {
        // (the weekly fuzz run's finding, run 51679848052: a box of a 64-bit size of 2^64 - 1 after the ftyp; the
        // walk's next place saturated, and the loop's `at + 8` overflowed)
        let file = std::fs::read(fixture("fuzz/box-past-the-end.mp4")).unwrap();
        let c = probe(&mut Bytes(&file));
        assert!(c.log.is_none() && c.dolby_vision.is_none() && !c.hdr10plus);
        // (the run's own input: a moov, then a box whose size runs past the end)
        let found = std::fs::read(fixture("fuzz/box-past-the-end-found.mp4")).unwrap();
        let _ = probe(&mut Bytes(&found));
        // A moov cut short (a download's first bytes) is read as far as it goes: its metadata still found.
        let xml = boxed(b"meta", b"<NonRealTimeMeta><CaptureGammaEquation value=\"s-log3-cine\"/>");
        let moov = boxed(b"moov", &[boxed(b"mvhd", &[0; 20]), boxed(b"udta", &xml), boxed(b"free", &[0; 64])].concat());
        let file = [boxed(b"ftyp", b"XAVC"), boxed(b"mdat", &[0; 64]), moov].concat();
        assert_eq!(probe(&mut Bytes(&file[..file.len() - 40])).log, Some(LogCurve::SLog3));
    }

    fn fixture(name: &str) -> std::path::PathBuf {
        // (kompoz-media's media fixtures: tests/media/make-advanced.sh)
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../kompoz-media/tests/media").join(name)
    }

    #[test]
    fn what_real_files_say_is_read_from_mp4_and_matroska() {
        for name in ["dv-p81.mp4", "dv-p81.mkv"] {
            let c = probe_file(&fixture(name));
            let dv = c.dolby_vision.unwrap_or_else(|| panic!("{name}: its dvcC"));
            assert_eq!((dv.profile, dv.level, dv.bl_compatibility, dv.rpu_present), (8, 4, 1, true), "{name}");
            assert_eq!(
                dv.decide(false, |m| m == "video/hevc"),
                Ok(Some((ColorTransfer::Pq, ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020)))
            );
            // (stage 18) their RPUs' level 1 (max 3079 of 4095: 1000 cd/m²) is each frame's dynamic metadata
            assert!(c.log.is_none() && c.hdr10plus, "{name}: {c:?}");
            let mut index = Hdr10PlusIndex::open_file(&fixture(name)).unwrap_or_else(|| panic!("{name}: an index"));
            let peak = index.at(300_000).map(|d| d.scene_peak_nits).unwrap_or_default();
            assert!((peak - 1000.0).abs() < 15.0, "{name}: {peak}");
        }
        let p5 = probe_file(&fixture("dv-p5.mp4")).dolby_vision.expect("profile 5");
        assert_eq!(p5.profile, 5);
        assert!(p5.decide(false, |_| true).unwrap_err().contains("profile 5"));
        assert_eq!(p5.decide(true, |_| true), Ok(None));
        for name in ["log.mp4", "log.mkv", "log.webm"] {
            assert_eq!(probe_file(&fixture(name)).log, Some(LogCurve::SLog3), "{name}");
        }
        assert_eq!(probe_file(&fixture("hdr10.mp4")), ContainerColor::default());
    }

    #[test]
    fn a_probe_reads_no_further_than_the_clusters_it_needs() {
        /// Where a file of `.0`'s bytes was read.
        struct Watched(Vec<u8>, Vec<u64>);
        impl ByteSource for Watched {
            fn len(&self) -> u64 {
                self.0.len() as u64
            }
            fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
                self.1.push(at);
                Bytes(&self.0).read_at(at, buf)
            }
        }
        fn element(id: u32, body: &[u8]) -> Vec<u8> {
            let mut out: Vec<u8> = id.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
            out.extend((0x0100_0000_0000_0000u64 | body.len() as u64).to_be_bytes());
            out.extend_from_slice(body);
            out
        }
        // (the seek head's size doesn't depend on the position it holds)
        let seek_head = |tags: u64| {
            let seek = [element(0x53AB, &TAGS.to_be_bytes()), element(0x53AC, &tags.to_be_bytes())].concat();
            element(SEEK_HEAD, &element(0x4DBB, &seek))
        };
        let tracks = element(TRACKS, &element(0xAE, &[element(0xD7, &[1]), element(0x83, &[1])].concat()));
        let clusters: Vec<u8> = (0..1000u16).flat_map(|i| element(CLUSTER, &element(0xE7, &i.to_be_bytes()))).collect();
        let tags_at = (seek_head(0).len() + tracks.len() + clusters.len()) as u64;
        let tags = element(TAGS, b"CaptureGammaEquation s-log3-cine");
        let segment = element(SEGMENT, &[seek_head(tags_at), tracks, clusters, tags].concat());
        let mut file = Watched([element(0x1A45_DFA3, &[]), segment].concat(), Vec::new());
        assert_eq!(probe(&mut file).log, Some(LogCurve::SLog3), "the tags after the clusters");
        assert!(file.1.len() < 40, "{} reads", file.1.len());
    }

    #[test]
    fn hdr10plus_is_looked_up_at_the_time_of_each_frame() {
        for name in ["hdr10plus.mp4", "hdr10plus.mkv"] {
            assert!(probe_file(&fixture(name)).hdr10plus, "{name}");
            let mut index = Hdr10PlusIndex::open_file(&fixture(name)).unwrap_or_else(|| panic!("{name}: an index"));
            // (frames 0-4: 800 cd/m², 5-9: 400, at 10 fps)
            for frame in 0..10 {
                let peak = index.at(frame * 100_000).map(|d| d.scene_peak_nits);
                assert_eq!(peak, Some(if frame < 5 { 800.0 } else { 400.0 }), "{name} frame {frame}");
            }
        }
        assert!(Hdr10PlusIndex::open_file(&fixture("hdr10.mp4")).is_none());
    }

    #[test]
    fn file_uris_name_their_local_paths() {
        assert_eq!(local_path("file:///home/a%20b/c.mp4"), Some("/home/a b/c.mp4".into()));
        assert_eq!(local_path("file:///C:/v/c.mp4"), Some("C:/v/c.mp4".into()));
        assert_eq!(local_path("/v/c.mp4"), Some("/v/c.mp4".into()));
        assert_eq!(local_path("https://x/c.mp4"), None);
        assert_eq!(local_path("content://x/1"), None);
    }
}
