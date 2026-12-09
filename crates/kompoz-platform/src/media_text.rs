//! A media file's own subtitle tracks and their cues, read from the container itself: Matroska's (SubRip, SSA/ASS,
//! WebVTT) and MP4's (3GPP timed text, QuickTime text, WebVTT). Plain Rust over any `Read + Seek` (a file, an HTTP
//! source read by ranges), tested on every host against the bundled fixtures.
//!
//! Why the engine reads them itself: Media Foundation's sources don't hand subtitle streams to anyone on the
//! systems we run on — neither its Matroska source nor its MPEG-4 one lists them (CI's Windows Server shows only the
//! picture and the sound), the media engine's IMFTimedText proved unreliable to Nucleus, and a source reader sees
//! exactly what the source lists. The containers' layout is public and small enough to read here. (Stage 17 V8:
//! Android's MediaCodec engine reads them through this too — its MediaExtractor lists MP4's timed text but none of
//! Matroska's subtitles.)
//!
//! Two passes: [`read`] without cues stops once the tracks are known (Matroska's Tracks, before its first Cluster;
//! MP4's `moov`), so the tracks are listed at once; with cues it reads the subtitle samples too (Matroska's blocks
//! anywhere in the file, the others' skipped unread; MP4's sample tables, then only those samples).

use std::io::{self, Read, Seek, SeekFrom};

/// A subtitle track's format: how its samples become text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextCodec {
    SubRip,
    /// SSA/ASS: a dialogue line's fields, its text last.
    Ssa,
    WebVtt,
    /// MP4's: 3GPP timed text (and QuickTime text): a 16-bit length, the text, then style boxes.
    TimedText,
    /// MP4's WebVTT: boxes, the text in `payl`.
    WebVttBoxes,
}

impl TextCodec {
    /// Its MIME type, as Android and Media3 name it (a track's `sample_mime_type`).
    pub fn mime(self) -> &'static str {
        match self {
            TextCodec::SubRip => "application/x-subrip",
            TextCodec::Ssa => "text/x-ssa",
            TextCodec::WebVtt | TextCodec::WebVttBoxes => "text/vtt",
            TextCodec::TimedText => "text/3gpp-tt",
        }
    }
}

/// A subtitle track of the media.
#[derive(Clone, Debug, PartialEq)]
pub struct TextStream {
    /// The container's own number (Matroska's track number, MP4's track ID).
    pub id: u64,
    pub codec: TextCodec,
    /// BCP 47 as the other engines report it (ISO 639-2's three letters turned to the two of ISO 639-1 where there
    /// are two: "tur" is "tr").
    pub language: Option<String>,
    pub label: Option<String>,
    /// The track shows unless another is chosen: Matroska's default flag (on when not written) or its forced one —
    /// what Media3's track selector shows a subtitle track by.
    pub default: bool,
}

/// A cue: its track (an index of the streams), when it shows and its text.
#[derive(Clone, Debug, PartialEq)]
pub struct TextCue {
    pub stream: usize,
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

/// What [`read`] found.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextTracks {
    pub streams: Vec<TextStream>,
    pub cues: Vec<TextCue>,
    /// The audio tracks, in the file's order (what Media Foundation's sources get wrong of them: their names, the
    /// default one).
    pub audio: Vec<AudioTrack>,
}

/// An audio track as the container describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct AudioTrack {
    pub id: u64,
    pub language: Option<String>,
    pub label: Option<String>,
    /// The track plays by default (Matroska's default flag, MP4's enabled one).
    pub default: bool,
}

/// How long a cue without a duration shows when nothing follows it.
const DEFAULT_CUE_MS: i64 = 3_000;
/// The largest sample read (a subtitle's is a few hundred bytes).
const MAX_SAMPLE: u64 = 1 << 20;

/// The subtitle tracks of the media `input` holds (none for another container), with their cues when `cues`.
pub fn read<R: Read + Seek>(input: R, cues: bool) -> io::Result<TextTracks> {
    let mut input = Input::new(input);
    let mut head = [0u8; 8];
    let n = input.read_up_to(&mut head)?;
    input.seek_to(0)?;
    let mut found = if n >= 4 && uint(&head[..4]) == EBML_HEADER {
        matroska(&mut input, cues)?
    } else if n >= 8
        && [b"ftyp", b"moov", b"mdat", b"free", b"skip", b"wide"].contains(&&[head[4], head[5], head[6], head[7]])
    {
        mp4(&mut input, cues)?
    } else {
        TextTracks::default()
    };
    finish(&mut found);
    Ok(found)
}

/// The cues in order, those without an end given one (the next cue of their track, else a few seconds).
fn finish(found: &mut TextTracks) {
    found.cues.sort_by_key(|c| (c.stream, c.start_ms));
    for i in 0..found.cues.len() {
        if found.cues[i].end_ms <= found.cues[i].start_ms {
            let next = found.cues[i + 1..]
                .iter()
                .find(|c| c.stream == found.cues[i].stream && c.start_ms > found.cues[i].start_ms);
            found.cues[i].end_ms = next.map_or(found.cues[i].start_ms + DEFAULT_CUE_MS, |n| n.start_ms);
        }
    }
    found.cues.retain(|c| !c.text.is_empty());
    found.cues.sort_by_key(|c| c.start_ms);
}

// ---- Input: a buffer over the source, cheap small reads and skips ----

struct Input<R> {
    inner: R,
    buffer: Vec<u8>,
    /// The source's offset of `buffer[0]`.
    start: u64,
    at: usize,
}

const CHUNK: usize = 64 * 1024;

impl<R: Read + Seek> Input<R> {
    fn new(inner: R) -> Input<R> {
        Input { inner, buffer: Vec::new(), start: 0, at: 0 }
    }

    fn pos(&self) -> u64 {
        self.start + self.at as u64
    }

    fn seek_to(&mut self, pos: u64) -> io::Result<()> {
        if pos >= self.start && pos <= self.start + self.buffer.len() as u64 {
            self.at = (pos - self.start) as usize;
        } else {
            self.inner.seek(SeekFrom::Start(pos))?;
            self.buffer.clear();
            self.start = pos;
            self.at = 0;
        }
        Ok(())
    }

    /// More of the source in the buffer; false at its end.
    fn fill(&mut self) -> io::Result<bool> {
        if self.at > 0 {
            self.buffer.drain(..self.at);
            self.start += self.at as u64;
            self.at = 0;
        }
        let had = self.buffer.len();
        self.buffer.resize(had + CHUNK, 0);
        let n = loop {
            match self.inner.read(&mut self.buffer[had..]) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                r => break r,
            }
        };
        let n = match n {
            Ok(n) => n,
            Err(e) => {
                self.buffer.truncate(had);
                return Err(e);
            }
        };
        self.buffer.truncate(had + n);
        Ok(n > 0)
    }

    fn read_up_to(&mut self, out: &mut [u8]) -> io::Result<usize> {
        while self.buffer.len() - self.at < out.len() {
            if !self.fill()? {
                break;
            }
        }
        let n = out.len().min(self.buffer.len() - self.at);
        out[..n].copy_from_slice(&self.buffer[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }

    /// `n` bytes, or none at the source's end.
    fn bytes(&mut self, n: u64) -> io::Result<Option<Vec<u8>>> {
        if n > MAX_SAMPLE {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "an element too large"));
        }
        let mut out = vec![0u8; n as usize];
        Ok((self.read_up_to(&mut out)? == out.len()).then_some(out))
    }

    fn byte(&mut self) -> io::Result<Option<u8>> {
        let mut b = [0u8; 1];
        Ok((self.read_up_to(&mut b)? == 1).then_some(b[0]))
    }
}

// ---- Matroska ----

const EBML_HEADER: u64 = 0x1A45DFA3;
const SEGMENT: u64 = 0x18538067;
const INFO: u64 = 0x1549A966;
const TIMESTAMP_SCALE: u64 = 0x2AD7B1;
const TRACKS: u64 = 0x1654AE6B;
const TRACK_ENTRY: u64 = 0xAE;
const TRACK_NUMBER: u64 = 0xD7;
const TRACK_TYPE: u64 = 0x83;
const CODEC_ID: u64 = 0x86;
const NAME: u64 = 0x536E;
const LANGUAGE: u64 = 0x22B59C;
const LANGUAGE_BCP47: u64 = 0x22B59D;
const DEFAULT_DURATION: u64 = 0x23E383;
const FLAG_DEFAULT: u64 = 0x88;
const FLAG_ENABLED: u64 = 0xB9;
const FLAG_FORCED: u64 = 0x55AA;
const CLUSTER: u64 = 0x1F43B675;
const CLUSTER_TIMESTAMP: u64 = 0xE7;
const SIMPLE_BLOCK: u64 = 0xA3;
const BLOCK_GROUP: u64 = 0xA0;
const BLOCK: u64 = 0xA1;
const BLOCK_DURATION: u64 = 0x9B;
/// Matroska's track type of subtitles.
const SUBTITLE_TRACK: u64 = 0x11;
const AUDIO_TRACK: u64 = 2;
/// The masters read into (the rest is skipped whole).
const MASTERS: [u64; 6] = [SEGMENT, INFO, TRACKS, TRACK_ENTRY, CLUSTER, BLOCK_GROUP];

/// An EBML variable-length integer: its value (with its length marker for an ID) and whether it is "unknown" (all
/// its value bits set: a size not known); none at the source's end.
fn vint<R: Read + Seek>(input: &mut Input<R>, id: bool) -> io::Result<Option<(u64, bool)>> {
    let Some(first) = input.byte()? else { return Ok(None) };
    let len = first.leading_zeros() as usize + 1;
    if len > 8 {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "not EBML"));
    }
    let mut value = if id { first as u64 } else { (first & (0xFFu16 >> len) as u8) as u64 };
    for _ in 1..len {
        let Some(b) = input.byte()? else { return Ok(None) };
        value = (value << 8) | b as u64;
    }
    let unknown = !id && value == (1u64 << (7 * len)) - 1;
    Ok(Some((value, unknown)))
}

fn uint(bytes: &[u8]) -> u64 {
    bytes.iter().take(8).fold(0, |v, &b| (v << 8) | b as u64)
}

fn string(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).trim_end_matches('\0').to_string()
}

#[derive(Default)]
struct MkvTrack {
    number: u64,
    kind: u64,
    codec: String,
    name: Option<String>,
    language: Option<String>,
    language_bcp47: Option<String>,
    default_duration_ns: u64,
    /// Matroska's flags (both on when not written).
    flag_default: Option<u64>,
    flag_enabled: Option<u64>,
    /// (off when not written)
    flag_forced: Option<u64>,
}

#[derive(Default)]
struct MkvBlock {
    data: Option<Vec<u8>>,
    duration: Option<u64>,
}

fn matroska<R: Read + Seek>(input: &mut Input<R>, with_cues: bool) -> io::Result<TextTracks> {
    let mut found = TextTracks::default();
    let mut scale_ns = 1_000_000u64;
    // The subtitle tracks' numbers and default durations (ns), in the order of their streams.
    let mut subtitles: Vec<(u64, u64)> = Vec::new();
    // The masters entered: their IDs and ends (none: unknown size).
    let mut open: Vec<(u64, Option<u64>)> = Vec::new();
    let mut track = MkvTrack::default();
    let mut group = MkvBlock::default();
    let mut cluster_time = 0u64;
    loop {
        let pos = input.pos();
        // Masters whose end is reached are over.
        while let Some(&(id, end)) = open.last() {
            if !end.is_some_and(|e| pos >= e) {
                break;
            }
            open.pop();
            close(id, &mut track, &mut group, &mut found, &mut subtitles, cluster_time, scale_ns);
        }
        let Some((id, _)) = vint(input, true)? else { break };
        let Some((size, unknown)) = vint(input, false)? else { break };
        // A cluster of unknown size ends where the next one (or another of the segment's children) starts.
        if id == CLUSTER || id == TRACKS || id == INFO {
            while let Some(&(open_id, None)) = open.last() {
                if open_id == SEGMENT {
                    break;
                }
                open.pop();
                close(open_id, &mut track, &mut group, &mut found, &mut subtitles, cluster_time, scale_ns);
            }
        }
        // (the tracks come before the clusters: listing them is done there)
        if id == CLUSTER && (!with_cues || subtitles.is_empty()) {
            break;
        }
        let body = input.pos();
        let end = (!unknown).then(|| body + size);
        if MASTERS.contains(&id) {
            if id == TRACK_ENTRY {
                track = MkvTrack::default();
            } else if id == BLOCK_GROUP {
                group = MkvBlock::default();
            }
            open.push((id, end));
            continue;
        }
        let inside = open.last().map(|o| o.0);
        let wanted = match (inside, id) {
            (Some(INFO), TIMESTAMP_SCALE) => true,
            (
                Some(TRACK_ENTRY),
                TRACK_NUMBER | TRACK_TYPE | CODEC_ID | NAME | LANGUAGE | LANGUAGE_BCP47 | DEFAULT_DURATION
                | FLAG_DEFAULT | FLAG_ENABLED | FLAG_FORCED,
            ) => true,
            (Some(CLUSTER), CLUSTER_TIMESTAMP) => true,
            (Some(CLUSTER), SIMPLE_BLOCK) | (Some(BLOCK_GROUP), BLOCK) => {
                // Only the subtitles' blocks are read: the track number first.
                let Some((number, _)) = vint(input, false)? else { break };
                if subtitles.iter().any(|s| s.0 == number) {
                    input.seek_to(body)?;
                    true
                } else {
                    false
                }
            }
            (Some(BLOCK_GROUP), BLOCK_DURATION) => true,
            _ => false,
        };
        if unknown {
            // (only masters may have an unknown size)
            return Err(io::Error::new(io::ErrorKind::InvalidData, "a leaf of unknown size"));
        }
        if !wanted {
            input.seek_to(body + size)?;
            continue;
        }
        let Some(bytes) = input.bytes(size)? else { break };
        match (inside, id) {
            (_, TIMESTAMP_SCALE) => scale_ns = uint(&bytes).max(1),
            (_, TRACK_NUMBER) => track.number = uint(&bytes),
            (_, TRACK_TYPE) => track.kind = uint(&bytes),
            (_, CODEC_ID) => track.codec = string(&bytes),
            (_, NAME) => track.name = Some(string(&bytes)).filter(|s| !s.is_empty()),
            (_, LANGUAGE) => track.language = Some(string(&bytes)),
            (_, LANGUAGE_BCP47) => track.language_bcp47 = Some(string(&bytes)),
            (_, DEFAULT_DURATION) => track.default_duration_ns = uint(&bytes),
            (_, FLAG_DEFAULT) => track.flag_default = Some(uint(&bytes)),
            (_, FLAG_ENABLED) => track.flag_enabled = Some(uint(&bytes)),
            (_, FLAG_FORCED) => track.flag_forced = Some(uint(&bytes)),
            (_, CLUSTER_TIMESTAMP) => cluster_time = uint(&bytes),
            (_, SIMPLE_BLOCK) => {
                let block = MkvBlock { data: Some(bytes), duration: None };
                add_block(&block, &mut found, &subtitles, cluster_time, scale_ns);
            }
            (_, BLOCK) => group.data = Some(bytes),
            (_, BLOCK_DURATION) => group.duration = Some(uint(&bytes)),
            _ => {}
        }
    }
    while let Some((id, _)) = open.pop() {
        close(id, &mut track, &mut group, &mut found, &mut subtitles, cluster_time, scale_ns);
    }
    Ok(found)
}

/// A master's end: a track entry kept if it is a subtitle track of a format read here, a block group's block added.
fn close(
    id: u64,
    track: &mut MkvTrack,
    group: &mut MkvBlock,
    found: &mut TextTracks,
    subtitles: &mut Vec<(u64, u64)>,
    cluster_time: u64,
    scale_ns: u64,
) {
    match id {
        TRACK_ENTRY => {
            let t = std::mem::take(track);
            // (Matroska's language when none is written is English)
            let language = t
                .language_bcp47
                .clone()
                .filter(|l| !l.is_empty())
                .or_else(|| t.language.clone().or(Some("eng".into())));
            if t.kind == AUDIO_TRACK {
                found.audio.push(AudioTrack {
                    id: t.number,
                    language: bcp47(language),
                    label: t.name,
                    default: t.flag_default.unwrap_or(1) != 0 && t.flag_enabled.unwrap_or(1) != 0,
                });
                return;
            }
            let codec = match t.codec.as_str() {
                "S_TEXT/UTF8" | "S_TEXT/ASCII" => TextCodec::SubRip,
                "S_TEXT/SSA" | "S_TEXT/ASS" | "S_SSA" | "S_ASS" => TextCodec::Ssa,
                "S_TEXT/WEBVTT" | "D_WEBVTT/SUBTITLES" | "D_WEBVTT/CAPTIONS" => TextCodec::WebVtt,
                _ => return,
            };
            if t.kind != SUBTITLE_TRACK {
                return;
            }
            subtitles.push((t.number, t.default_duration_ns));
            let default = t.flag_enabled.unwrap_or(1) != 0
                && (t.flag_default.unwrap_or(1) != 0 || t.flag_forced.unwrap_or(0) != 0);
            found.streams.push(TextStream { id: t.number, codec, language: bcp47(language), label: t.name, default });
        }
        BLOCK_GROUP => {
            let g = std::mem::take(group);
            add_block(&g, found, subtitles, cluster_time, scale_ns);
        }
        _ => {}
    }
}

/// A subtitle block's cue (a laced block, which subtitles never are, is passed over).
fn add_block(block: &MkvBlock, found: &mut TextTracks, subtitles: &[(u64, u64)], cluster_time: u64, scale_ns: u64) {
    let Some(data) = &block.data else { return };
    let Some(first) = data.first() else { return };
    let len = first.leading_zeros() as usize + 1;
    if len > 8 || data.len() < len + 3 {
        return;
    }
    let number = data[1..len].iter().fold((first & (0xFFu16 >> len) as u8) as u64, |v, &b| (v << 8) | b as u64);
    let Some(stream) = subtitles.iter().position(|s| s.0 == number) else { return };
    let relative = i16::from_be_bytes([data[len], data[len + 1]]) as i64;
    let flags = data[len + 2];
    if flags & 0x06 != 0 {
        return;
    }
    let ms = |units: i64| (units as i128 * scale_ns as i128 / 1_000_000) as i64;
    let start_ms = ms(cluster_time as i64 + relative);
    let end_ms = match block.duration {
        Some(d) => start_ms + ms(d as i64),
        None if subtitles[stream].1 > 0 => start_ms + (subtitles[stream].1 / 1_000_000) as i64,
        None => start_ms,
    };
    let text = cue_text(found.streams[stream].codec, &data[len + 3..]);
    found.cues.push(TextCue { stream, start_ms, end_ms, text });
}

// ---- MP4 ----

/// A box's type and its body's start and end; none at the source's end.
fn mp4_box<R: Read + Seek>(input: &mut Input<R>, end: u64) -> io::Result<Option<([u8; 4], u64, u64)>> {
    let at = input.pos();
    if at + 8 > end {
        return Ok(None);
    }
    let Some(head) = input.bytes(8)? else { return Ok(None) };
    let size = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as u64;
    let kind = [head[4], head[5], head[6], head[7]];
    let (body, size) = match size {
        1 => {
            let Some(large) = input.bytes(8)? else { return Ok(None) };
            (at + 16, uint(&large))
        }
        0 => (at + 8, end - at),
        n => (at + 8, n),
    };
    if size < body - at || at + size > end {
        return Ok(None);
    }
    Ok(Some((kind, body, at + size)))
}

#[derive(Default)]
struct Mp4Track {
    id: u64,
    /// `tkhd`'s flags (1: enabled).
    flags: u64,
    handler: [u8; 4],
    codec: Option<TextCodec>,
    timescale: u64,
    language: Option<String>,
    label: Option<String>,
    /// (count, delta) of `stts`.
    times: Vec<(u64, u64)>,
    /// (first chunk, samples per chunk) of `stsc`.
    chunks: Vec<(u64, u64)>,
    sizes: Vec<u64>,
    offsets: Vec<u64>,
    /// The edit list's shift of the media's times, in the movie's timescale (an empty first edit) and the media's
    /// (where it starts).
    empty_edit: u64,
    media_start: i64,
}

fn be32(b: &[u8], at: usize) -> u64 {
    b.get(at..at + 4).map_or(0, |s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]) as u64)
}

fn be64(b: &[u8], at: usize) -> u64 {
    b.get(at..at + 8).map_or(0, uint)
}

fn mp4<R: Read + Seek>(input: &mut Input<R>, with_cues: bool) -> io::Result<TextTracks> {
    let mut found = TextTracks::default();
    let mut movie_timescale = 1000u64;
    let mut tracks = Vec::new();
    // The top level, then into moov.
    while let Some((kind, body, end)) = mp4_box(input, u64::MAX)? {
        if &kind == b"moov" {
            while let Some((kind, b, e)) = mp4_box(input, end)? {
                match &kind {
                    b"mvhd" => {
                        if let Some(d) = input.bytes(e - b)? {
                            movie_timescale = if d.first() == Some(&1) { be32(&d, 20) } else { be32(&d, 12) }.max(1);
                        }
                    }
                    b"trak" => tracks.push(mp4_track(input, e)?),
                    _ => {}
                }
                input.seek_to(e)?;
            }
            break;
        }
        let _ = body;
        input.seek_to(end)?;
    }
    for track in tracks {
        if &track.handler == b"soun" {
            found.audio.push(AudioTrack {
                id: track.id,
                language: bcp47(track.language.clone()),
                label: track.label.clone(),
                default: track.flags & 1 != 0,
            });
            continue;
        }
        let Some(codec) = track.codec else { continue };
        if !matches!(&track.handler, b"sbtl" | b"text" | b"subt") {
            continue;
        }
        let stream = found.streams.len();
        found.streams.push(TextStream {
            id: track.id,
            codec,
            language: bcp47(track.language.clone()),
            label: track.label.clone(),
            // (MP4 has no flag a subtitle track is shown by: Media3's extractor leaves its selection flags off)
            default: false,
        });
        if with_cues {
            mp4_cues(input, &track, stream, movie_timescale, &mut found)?;
        }
    }
    Ok(found)
}

fn mp4_track<R: Read + Seek>(input: &mut Input<R>, end: u64) -> io::Result<Mp4Track> {
    let mut t = Mp4Track::default();
    // The boxes read into, and those read whole.
    const INTO: [&[u8; 4]; 5] = [b"mdia", b"minf", b"stbl", b"edts", b"udta"];
    let mut ends = vec![end];
    loop {
        let limit = *ends.last().expect("the track's end");
        let Some((kind, body, e)) = mp4_box(input, limit)? else {
            ends.pop();
            match ends.last() {
                Some(_) => {
                    input.seek_to(limit)?;
                    continue;
                }
                None => break,
            }
        };
        if INTO.contains(&&kind) {
            ends.push(e);
            continue;
        }
        let whole = matches!(
            &kind,
            b"tkhd" | b"mdhd" | b"hdlr" | b"stsd" | b"stts" | b"stsc" | b"stsz" | b"stco" | b"co64" | b"elst" | b"name"
        );
        if whole && e - body <= 64 << 20 {
            let mut d = vec![0u8; (e - body) as usize];
            if input.read_up_to(&mut d)? != d.len() {
                break;
            }
            let v1 = d.first() == Some(&1);
            match &kind {
                b"tkhd" => {
                    t.id = if v1 { be32(&d, 20) } else { be32(&d, 12) };
                    t.flags = be32(&d, 0) & 0xFF_FFFF;
                }
                b"mdhd" => {
                    t.timescale = if v1 { be32(&d, 20) } else { be32(&d, 12) }.max(1);
                    let packed = d
                        .get(if v1 { 32 } else { 20 }..)
                        .and_then(|s| s.get(..2))
                        .map_or(0, |s| u16::from_be_bytes([s[0], s[1]]));
                    let letters: String =
                        [10, 5, 0].iter().map(|s| (((packed >> s) & 0x1F) as u8 + 0x60) as char).collect();
                    t.language = letters.chars().all(|c| c.is_ascii_lowercase()).then_some(letters);
                }
                b"hdlr" => t.handler = d.get(8..12).map_or([0; 4], |s| [s[0], s[1], s[2], s[3]]),
                b"stsd" => {
                    t.codec = match d.get(12..16) {
                        Some(b"tx3g") | Some(b"text") => Some(TextCodec::TimedText),
                        Some(b"wvtt") => Some(TextCodec::WebVttBoxes),
                        _ => None,
                    }
                }
                b"stts" => {
                    t.times = (0..be32(&d, 4))
                        .map(|i| (be32(&d, 8 + 8 * i as usize), be32(&d, 12 + 8 * i as usize)))
                        .collect()
                }
                b"stsc" => {
                    t.chunks = (0..be32(&d, 4))
                        .map(|i| (be32(&d, 8 + 12 * i as usize), be32(&d, 12 + 12 * i as usize)))
                        .collect()
                }
                b"stsz" => {
                    let (fixed, count) = (be32(&d, 4), be32(&d, 8));
                    t.sizes =
                        (0..count).map(|i| if fixed > 0 { fixed } else { be32(&d, 12 + 4 * i as usize) }).collect();
                }
                b"stco" => t.offsets = (0..be32(&d, 4)).map(|i| be32(&d, 8 + 4 * i as usize)).collect(),
                b"co64" => t.offsets = (0..be32(&d, 4)).map(|i| be64(&d, 8 + 8 * i as usize)).collect(),
                b"elst" => {
                    // The first edits: an empty one (a delay), then where the media starts.
                    let count = be32(&d, 4) as usize;
                    let entry = if v1 { 20 } else { 12 };
                    for i in 0..count.min(2) {
                        let at = 8 + i * entry;
                        let (duration, media) = if v1 {
                            (be64(&d, at), be64(&d, at + 8) as i64)
                        } else {
                            (be32(&d, at), be32(&d, at + 4) as u32 as i32 as i64)
                        };
                        if media == -1 {
                            t.empty_edit += duration;
                        } else {
                            t.media_start = media;
                            break;
                        }
                    }
                }
                b"name" => t.label = Some(string(&d)).filter(|s| !s.is_empty()),
                _ => {}
            }
        }
        input.seek_to(e)?;
    }
    Ok(t)
}

fn mp4_cues<R: Read + Seek>(
    input: &mut Input<R>,
    t: &Mp4Track,
    stream: usize,
    movie_timescale: u64,
    found: &mut TextTracks,
) -> io::Result<()> {
    // Each sample's offset: chunk by chunk, as `stsc` spreads the samples over them.
    let mut offsets = Vec::with_capacity(t.sizes.len());
    for (chunk, &offset) in t.offsets.iter().enumerate() {
        let chunk = chunk as u64 + 1;
        let per = t.chunks.iter().rev().find(|c| c.0 <= chunk).map_or(1, |c| c.1);
        let mut at = offset;
        for _ in 0..per {
            let Some(&size) = t.sizes.get(offsets.len()) else { break };
            offsets.push((at, size));
            at += size;
        }
    }
    let shift_ms = (t.empty_edit as i128 * 1000 / movie_timescale as i128) as i64
        - (t.media_start as i128 * 1000 / t.timescale as i128) as i64;
    let ms = |units: u64| (units as i128 * 1000 / t.timescale as i128) as i64 + shift_ms;
    let mut time = 0u64;
    let mut sample = 0usize;
    for &(count, delta) in &t.times {
        for _ in 0..count {
            let Some(&(offset, size)) = offsets.get(sample) else { return Ok(()) };
            sample += 1;
            let (start, end) = (time, time + delta);
            time = end;
            if size == 0 || size > MAX_SAMPLE {
                continue;
            }
            input.seek_to(offset)?;
            let Some(bytes) = input.bytes(size)? else { return Ok(()) };
            let text = cue_text(t.codec.unwrap_or(TextCodec::TimedText), &bytes);
            found.cues.push(TextCue { stream, start_ms: ms(start), end_ms: ms(end), text });
        }
    }
    Ok(())
}

// ---- Text ----

/// A sample's text: SSA's dialogue line reduced to its text, timed text's length prefix removed, MP4 WebVTT's boxes
/// opened, markup (SubRip's and WebVTT's tags, SSA's override blocks) dropped.
pub fn cue_text(codec: TextCodec, bytes: &[u8]) -> String {
    let mut text = match codec {
        TextCodec::TimedText => {
            let n = bytes.get(..2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]) as usize);
            string(bytes.get(2..2 + n).unwrap_or(&[]))
        }
        TextCodec::WebVttBoxes => {
            // vttc boxes, each with its payl; vtte is a gap.
            let mut lines = Vec::new();
            let mut at = 0;
            while at + 8 <= bytes.len() {
                let size = be32(bytes, at) as usize;
                if size < 8 || at + size > bytes.len() {
                    break;
                }
                if &bytes[at + 4..at + 8] == b"vttc" {
                    let mut inner = at + 8;
                    while inner + 8 <= at + size {
                        let s = be32(bytes, inner) as usize;
                        if s < 8 || inner + s > at + size {
                            break;
                        }
                        if &bytes[inner + 4..inner + 8] == b"payl" {
                            lines.push(string(&bytes[inner + 8..inner + s]));
                        }
                        inner += s;
                    }
                }
                at += size;
            }
            lines.join("\n")
        }
        _ => string(bytes),
    };
    if codec == TextCodec::Ssa {
        // Matroska's SSA: ReadOrder, Layer, Style, Name, MarginL, MarginR, MarginV, Effect, Text.
        if let Some(t) = text.splitn(9, ',').nth(8) {
            text = t.to_string();
        }
        text = text.replace("\\N", "\n").replace("\\n", "\n");
    }
    let mut plain = String::new();
    let mut skip: Option<char> = None;
    for c in text.chars() {
        match (skip, c) {
            (None, '<') => skip = Some('>'),
            (None, '{') if codec == TextCodec::Ssa => skip = Some('}'),
            (Some(end), c) if c == end => skip = None,
            (Some(_), _) => {}
            (None, c) => plain.push(c),
        }
    }
    plain
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("\r\n", "\n")
        .trim()
        .to_string()
}

/// A container's language as BCP 47: ISO 639-2's codes (Matroska's and MP4's) turned to ISO 639-1's where there is
/// one, "und" none.
fn bcp47(language: Option<String>) -> Option<String> {
    let l = language?.trim().to_string();
    if l.is_empty() || l == "und" || l == "zxx" || l == "mis" || l == "mul" {
        return None;
    }
    let (primary, rest) = match l.split_once('-') {
        Some((p, r)) => (p.to_ascii_lowercase(), Some(r)),
        None => (l.to_ascii_lowercase(), None),
    };
    let primary = match ISO_639_2_TO_1.binary_search_by(|(three, _)| (*three).cmp(primary.as_str())) {
        Ok(i) => ISO_639_2_TO_1[i].1.to_string(),
        Err(_) => primary,
    };
    Some(match rest {
        Some(r) => format!("{primary}-{r}"),
        None => primary,
    })
}

/// ISO 639-2 (its terminology and bibliographic codes) to ISO 639-1, sorted (the iso-codes project's table).
const ISO_639_2_TO_1: [(&str, &str); 203] = [
    ("aar", "aa"),
    ("abk", "ab"),
    ("afr", "af"),
    ("aka", "ak"),
    ("alb", "sq"),
    ("amh", "am"),
    ("ara", "ar"),
    ("arg", "an"),
    ("arm", "hy"),
    ("asm", "as"),
    ("ava", "av"),
    ("ave", "ae"),
    ("aym", "ay"),
    ("aze", "az"),
    ("bak", "ba"),
    ("bam", "bm"),
    ("baq", "eu"),
    ("bel", "be"),
    ("ben", "bn"),
    ("bis", "bi"),
    ("bod", "bo"),
    ("bos", "bs"),
    ("bre", "br"),
    ("bul", "bg"),
    ("bur", "my"),
    ("cat", "ca"),
    ("ces", "cs"),
    ("cha", "ch"),
    ("che", "ce"),
    ("chi", "zh"),
    ("chu", "cu"),
    ("chv", "cv"),
    ("cor", "kw"),
    ("cos", "co"),
    ("cre", "cr"),
    ("cym", "cy"),
    ("cze", "cs"),
    ("dan", "da"),
    ("deu", "de"),
    ("div", "dv"),
    ("dut", "nl"),
    ("dzo", "dz"),
    ("ell", "el"),
    ("eng", "en"),
    ("epo", "eo"),
    ("est", "et"),
    ("eus", "eu"),
    ("ewe", "ee"),
    ("fao", "fo"),
    ("fas", "fa"),
    ("fij", "fj"),
    ("fin", "fi"),
    ("fra", "fr"),
    ("fre", "fr"),
    ("fry", "fy"),
    ("ful", "ff"),
    ("geo", "ka"),
    ("ger", "de"),
    ("gla", "gd"),
    ("gle", "ga"),
    ("glg", "gl"),
    ("glv", "gv"),
    ("gre", "el"),
    ("grn", "gn"),
    ("guj", "gu"),
    ("hat", "ht"),
    ("hau", "ha"),
    ("heb", "he"),
    ("her", "hz"),
    ("hin", "hi"),
    ("hmo", "ho"),
    ("hrv", "hr"),
    ("hun", "hu"),
    ("hye", "hy"),
    ("ibo", "ig"),
    ("ice", "is"),
    ("ido", "io"),
    ("iii", "ii"),
    ("iku", "iu"),
    ("ile", "ie"),
    ("ina", "ia"),
    ("ind", "id"),
    ("ipk", "ik"),
    ("isl", "is"),
    ("ita", "it"),
    ("jav", "jv"),
    ("jpn", "ja"),
    ("kal", "kl"),
    ("kan", "kn"),
    ("kas", "ks"),
    ("kat", "ka"),
    ("kau", "kr"),
    ("kaz", "kk"),
    ("khm", "km"),
    ("kik", "ki"),
    ("kin", "rw"),
    ("kir", "ky"),
    ("kom", "kv"),
    ("kon", "kg"),
    ("kor", "ko"),
    ("kua", "kj"),
    ("kur", "ku"),
    ("lao", "lo"),
    ("lat", "la"),
    ("lav", "lv"),
    ("lim", "li"),
    ("lin", "ln"),
    ("lit", "lt"),
    ("ltz", "lb"),
    ("lub", "lu"),
    ("lug", "lg"),
    ("mac", "mk"),
    ("mah", "mh"),
    ("mal", "ml"),
    ("mao", "mi"),
    ("mar", "mr"),
    ("may", "ms"),
    ("mkd", "mk"),
    ("mlg", "mg"),
    ("mlt", "mt"),
    ("mon", "mn"),
    ("mri", "mi"),
    ("msa", "ms"),
    ("mya", "my"),
    ("nau", "na"),
    ("nav", "nv"),
    ("nbl", "nr"),
    ("nde", "nd"),
    ("ndo", "ng"),
    ("nep", "ne"),
    ("nld", "nl"),
    ("nno", "nn"),
    ("nob", "nb"),
    ("nor", "no"),
    ("nya", "ny"),
    ("oci", "oc"),
    ("oji", "oj"),
    ("ori", "or"),
    ("orm", "om"),
    ("oss", "os"),
    ("pan", "pa"),
    ("per", "fa"),
    ("pli", "pi"),
    ("pol", "pl"),
    ("por", "pt"),
    ("pus", "ps"),
    ("que", "qu"),
    ("roh", "rm"),
    ("ron", "ro"),
    ("rum", "ro"),
    ("run", "rn"),
    ("rus", "ru"),
    ("sag", "sg"),
    ("san", "sa"),
    ("sin", "si"),
    ("slk", "sk"),
    ("slo", "sk"),
    ("slv", "sl"),
    ("sme", "se"),
    ("smo", "sm"),
    ("sna", "sn"),
    ("snd", "sd"),
    ("som", "so"),
    ("sot", "st"),
    ("spa", "es"),
    ("sqi", "sq"),
    ("srd", "sc"),
    ("srp", "sr"),
    ("ssw", "ss"),
    ("sun", "su"),
    ("swa", "sw"),
    ("swe", "sv"),
    ("tah", "ty"),
    ("tam", "ta"),
    ("tat", "tt"),
    ("tel", "te"),
    ("tgk", "tg"),
    ("tgl", "tl"),
    ("tha", "th"),
    ("tib", "bo"),
    ("tir", "ti"),
    ("ton", "to"),
    ("tsn", "tn"),
    ("tso", "ts"),
    ("tuk", "tk"),
    ("tur", "tr"),
    ("twi", "tw"),
    ("uig", "ug"),
    ("ukr", "uk"),
    ("urd", "ur"),
    ("uzb", "uz"),
    ("ven", "ve"),
    ("vie", "vi"),
    ("vol", "vo"),
    ("wel", "cy"),
    ("wln", "wa"),
    ("wol", "wo"),
    ("xho", "xh"),
    ("yid", "yi"),
    ("yor", "yo"),
    ("zha", "za"),
    ("zho", "zh"),
    ("zul", "zu"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> std::fs::File {
        std::fs::File::open(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/media").join(name))
            .expect("the bundled fixture")
    }

    /// The clip's tracks: its audio's names are the MP4's only (the Matroska clip has none).
    fn expect_clip(found: &TextTracks, codec: TextCodec, named: bool) {
        let audio: Vec<_> =
            found.audio.iter().map(|a| (a.language.as_deref(), a.label.as_deref(), a.default)).collect();
        let (en, fr) = if named { (Some("English"), Some("Français")) } else { (None, None) };
        assert_eq!(audio, [(Some("en"), en, true), (Some("fr"), fr, false)]);
        assert_eq!(found.streams.len(), 1, "{found:?}");
        assert_eq!(found.streams[0].codec, codec);
        assert_eq!(found.streams[0].language.as_deref(), Some("tr"));
        let cues: Vec<_> = found.cues.iter().map(|c| (c.start_ms, c.end_ms, c.text.as_str())).collect();
        assert_eq!(cues, [(500, 1500, "Merhaba"), (2000, 2800, "Dünya")]);
    }

    /// Matroska's default and forced flags make a subtitle track the one shown by default (ffmpeg's file: one with
    /// neither, one default, one forced; ffmpeg writes the default flag off where it's off).
    #[test]
    fn matroska_default_and_forced_subtitles_show_by_default() {
        let tracks = read(fixture("subtitle-flags.mkv"), false).expect("read");
        let shown: Vec<bool> = tracks.streams.iter().map(|s| s.default).collect();
        assert_eq!(shown, [false, true, true]);
    }

    #[test]
    fn matroska_subrip_tracks_and_cues() {
        let tracks = read(fixture("clip.mkv"), false).expect("read");
        assert_eq!(tracks.streams.len(), 1);
        assert!(tracks.cues.is_empty(), "no cues asked for");
        assert_eq!(tracks.streams[0].label.as_deref(), Some("Türkçe"));
        expect_clip(&read(fixture("clip.mkv"), true).expect("read"), TextCodec::SubRip, false);
    }

    #[test]
    fn mp4_timed_text_tracks_and_cues() {
        assert_eq!(read(fixture("clip.mp4"), false).expect("read").streams.len(), 1);
        expect_clip(&read(fixture("clip.mp4"), true).expect("read"), TextCodec::TimedText, true);
    }

    #[test]
    fn media_without_subtitles_has_none() {
        let short = read(fixture("short.mp4"), true).expect("read");
        assert!(short.streams.is_empty() && short.cues.is_empty());
        assert_eq!(short.audio.len(), 1);
        assert_eq!(
            read(std::io::Cursor::new(b"not media at all".to_vec()), true).expect("read"),
            TextTracks::default()
        );
    }

    #[test]
    fn cue_texts_lose_their_markup() {
        assert_eq!(cue_text(TextCodec::SubRip, b"<i>Merhaba</i> &amp; d\xc3\xbcnya\r\n"), "Merhaba & dünya");
        assert_eq!(cue_text(TextCodec::Ssa, b"0,0,Default,,0,0,0,,{\\i1}Bir\\Niki"), "Bir\niki");
        // 3GPP timed text: its length first, style boxes after.
        assert_eq!(cue_text(TextCodec::TimedText, b"\x00\x07Merhaba\x00\x00\x00\x0cstyl"), "Merhaba");
        assert_eq!(cue_text(TextCodec::WebVttBoxes, b"\x00\x00\x00\x13vttc\x00\x00\x00\x0bpaylHey"), "Hey");
    }

    #[test]
    fn languages_are_bcp47() {
        assert_eq!(bcp47(Some("tur".into())).as_deref(), Some("tr"));
        assert_eq!(bcp47(Some("fre".into())).as_deref(), Some("fr"));
        assert_eq!(bcp47(Some("fra".into())).as_deref(), Some("fr"));
        assert_eq!(bcp47(Some("pt-BR".into())).as_deref(), Some("pt-BR"));
        assert_eq!(bcp47(Some("haw".into())).as_deref(), Some("haw"));
        assert_eq!(bcp47(Some("und".into())), None);
        assert!(ISO_639_2_TO_1.windows(2).all(|w| w[0].0 < w[1].0), "sorted");
    }
}
