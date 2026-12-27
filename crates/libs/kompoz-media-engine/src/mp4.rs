//! Fragmented MP4 (ISO/IEC 14496-12), what adaptive streams are played as where the platform plays segments itself
//! (Media Source Extensions): an initialization segment written for tracks described by their codec data (Smooth
//! Streaming's manifest, a transport stream's headers), media fragments written from samples, and the boxes a
//! player reads in segments (`emsg` events: DASH's in-band events, timed ID3).

use crate::types::TrackType;

/// Writes boxes: each opened with [`begin`](Self::begin), its size set by [`end`](Self::end).
#[derive(Default)]
pub struct BoxWriter {
    pub out: Vec<u8>,
}

impl BoxWriter {
    pub fn new() -> BoxWriter {
        BoxWriter::default()
    }
    /// Opens a box of `kind`; its start, for [`end`](Self::end).
    pub fn begin(&mut self, kind: &[u8; 4]) -> usize {
        let at = self.out.len();
        self.out.extend_from_slice(&[0, 0, 0, 0]);
        self.out.extend_from_slice(kind);
        at
    }
    /// Opens a full box (version and flags).
    pub fn begin_full(&mut self, kind: &[u8; 4], version: u8, flags: u32) -> usize {
        let at = self.begin(kind);
        self.u32((u32::from(version) << 24) | (flags & 0xff_ffff));
        at
    }
    /// Closes the box opened at `at`.
    pub fn end(&mut self, at: usize) {
        let size = (self.out.len() - at) as u32;
        self.out[at..at + 4].copy_from_slice(&size.to_be_bytes());
    }
    pub fn u8(&mut self, v: u8) {
        self.out.push(v);
    }
    pub fn u16(&mut self, v: u16) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }
    pub fn u32(&mut self, v: u32) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }
    pub fn u64(&mut self, v: u64) {
        self.out.extend_from_slice(&v.to_be_bytes());
    }
    pub fn bytes(&mut self, v: &[u8]) {
        self.out.extend_from_slice(v);
    }
    pub fn zeros(&mut self, n: usize) {
        self.out.resize(self.out.len() + n, 0);
    }
    /// A NUL-terminated string.
    pub fn cstr(&mut self, s: &str) {
        self.out.extend_from_slice(s.as_bytes());
        self.out.push(0);
    }
}

/// A track's codec, as its sample entry describes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Codec {
    /// H.264: its `AVCDecoderConfigurationRecord` (`avcC`).
    Avc { config: Vec<u8> },
    /// H.265: its `HEVCDecoderConfigurationRecord` (`hvcC`).
    Hevc { config: Vec<u8> },
    /// AAC: its `AudioSpecificConfig`.
    Aac { config: Vec<u8> },
    /// MPEG-1/2 audio layer III.
    Mp3,
    /// AC-3: its `dac3` box's three bytes.
    Ac3 { config: Vec<u8> },
    /// Enhanced AC-3: its `dec3` box's body.
    Eac3 { config: Vec<u8> },
    /// (stage 20) Opus: its `dOps` box's body ([`opus_config`]).
    Opus { config: Vec<u8> },
}

/// (stage 20) A video's colours as a `colr` box of type `nclx` says them (ITU-T H.273's code points).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nclx {
    pub primaries: u16,
    pub transfer: u16,
    pub matrix: u16,
    pub full_range: bool,
}

/// One track of an initialization segment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackConfig {
    pub id: u32,
    pub kind: TrackType,
    /// Its time units per second.
    pub timescale: u32,
    pub width: u16,
    pub height: u16,
    pub channels: u16,
    pub sample_rate: u32,
    pub codec: Codec,
    /// ISO 639-2/T (`und` when unknown).
    pub language: String,
    /// (stage 20) The turn a player shows the video at (degrees clockwise: 0, 90, 180, 270), its track's matrix.
    pub rotation_degrees: i32,
    /// (stage 20) The video's colours (a `colr` box in its sample entry), none: what its stream says.
    pub colour: Option<Nclx>,
    /// (stage 20) An edit moving the whole track (its `edts`): what is at this time (the track's timescale) is shown
    /// at 0 — an encoder's priming left unplayed; none: no edit.
    pub edit_media_time: Option<u64>,
}

impl TrackConfig {
    /// (stage 20) A video track `id` of `codec`, `width` × `height`, timed in 90 kHz units.
    pub fn video(id: u32, codec: Codec, width: u16, height: u16) -> TrackConfig {
        TrackConfig {
            id,
            kind: TrackType::VIDEO,
            timescale: 90_000,
            width,
            height,
            channels: 0,
            sample_rate: 0,
            codec,
            language: "und".into(),
            rotation_degrees: 0,
            colour: None,
            edit_media_time: None,
        }
    }

    /// (stage 20) A sound track `id` of `codec`, `channels` at `sample_rate`, timed in its samples.
    pub fn audio(id: u32, codec: Codec, sample_rate: u32, channels: u16) -> TrackConfig {
        TrackConfig {
            id,
            kind: TrackType::AUDIO,
            timescale: sample_rate.max(1),
            width: 0,
            height: 0,
            channels,
            sample_rate,
            codec,
            language: "und".into(),
            rotation_degrees: 0,
            colour: None,
            edit_media_time: None,
        }
    }
}

/// One sample of a fragment.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sample {
    /// In the track's timescale.
    pub duration: u32,
    /// A sync sample (a key frame): playback can start at it.
    pub key: bool,
    /// Presentation minus decode time, in the track's timescale.
    pub composition_offset: i32,
    pub data: Vec<u8>,
}

/// A track's samples in one fragment, from `base_decode_time` (its timescale).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TrackRun {
    pub track_id: u32,
    pub base_decode_time: u64,
    pub samples: Vec<Sample>,
}

/// The `ftyp` and `moov` of `tracks`: what a fragmented MP4 starts with.
pub fn init_segment(tracks: &[TrackConfig]) -> Vec<u8> {
    let mut w = BoxWriter::new();
    let ftyp = w.begin(b"ftyp");
    w.bytes(b"isom");
    w.u32(0x200);
    for brand in [b"isom", b"iso6", b"mp41", b"cmfc"] {
        w.bytes(brand);
    }
    w.end(ftyp);
    let moov = w.begin(b"moov");
    let mvhd = w.begin_full(b"mvhd", 0, 0);
    w.u32(0);
    w.u32(0);
    w.u32(1000);
    w.u32(0); // duration: fragments tell
    w.u32(0x0001_0000);
    w.u16(0x0100);
    w.zeros(10);
    matrix(&mut w);
    w.zeros(24);
    w.u32(tracks.iter().map(|t| t.id).max().unwrap_or(0) + 1);
    w.end(mvhd);
    for t in tracks {
        trak(&mut w, t);
    }
    let mvex = w.begin(b"mvex");
    for t in tracks {
        let trex = w.begin_full(b"trex", 0, 0);
        w.u32(t.id);
        w.u32(1);
        w.u32(0);
        w.u32(0);
        w.u32(0);
        w.end(trex);
    }
    w.end(mvex);
    w.end(moov);
    w.out
}

fn matrix(w: &mut BoxWriter) {
    turned_matrix(w, 0);
}

/// A track's matrix turning its picture `degrees` clockwise (ISO 14496-12's 8.2.2.3, 16.16 fixed point; what
/// Media3's muxer writes).
fn turned_matrix(w: &mut BoxWriter, degrees: i32) {
    let (one, minus) = (0x0001_0000u32, 0xffff_0000u32);
    let (a, b, c, d) = match degrees.rem_euclid(360) {
        90 => (0, one, minus, 0),
        180 => (minus, 0, 0, minus),
        270 => (0, minus, one, 0),
        _ => (one, 0, 0, one),
    };
    for v in [a, b, 0, c, d, 0, 0, 0, 0x4000_0000u32] {
        w.u32(v);
    }
}

fn trak(w: &mut BoxWriter, t: &TrackConfig) {
    let video = t.kind == TrackType::VIDEO;
    let trak = w.begin(b"trak");
    let tkhd = w.begin_full(b"tkhd", 0, 7);
    w.u32(0);
    w.u32(0);
    w.u32(t.id);
    w.u32(0);
    w.u32(0);
    w.zeros(8);
    w.u16(0);
    w.u16(0);
    w.u16(if video { 0 } else { 0x0100 });
    w.u16(0);
    turned_matrix(w, if video { t.rotation_degrees } else { 0 });
    w.u32(if video { u32::from(t.width) << 16 } else { 0 });
    w.u32(if video { u32::from(t.height) << 16 } else { 0 });
    w.end(tkhd);
    if let Some(media_time) = t.edit_media_time {
        // (one edit of no duration: the whole timeline moved, as fragmented files say an encoder's delay)
        let edts = w.begin(b"edts");
        let elst = w.begin_full(b"elst", 1, 0);
        w.u32(1);
        w.u64(0);
        w.u64(media_time);
        w.u16(1);
        w.u16(0);
        w.end(elst);
        w.end(edts);
    }
    let mdia = w.begin(b"mdia");
    let mdhd = w.begin_full(b"mdhd", 0, 0);
    w.u32(0);
    w.u32(0);
    w.u32(t.timescale);
    w.u32(0);
    let lang = t.language.as_bytes();
    let code = if lang.len() == 3 && lang.iter().all(u8::is_ascii_lowercase) {
        lang.iter().fold(0u16, |acc, c| (acc << 5) | u16::from(c - 0x60))
    } else {
        0x55c4 // und
    };
    w.u16(code);
    w.u16(0);
    w.end(mdhd);
    let hdlr = w.begin_full(b"hdlr", 0, 0);
    w.u32(0);
    w.bytes(if video { b"vide" } else { b"soun" });
    w.zeros(12);
    w.cstr(if video { "VideoHandler" } else { "SoundHandler" });
    w.end(hdlr);
    let minf = w.begin(b"minf");
    if video {
        let vmhd = w.begin_full(b"vmhd", 0, 1);
        w.zeros(8);
        w.end(vmhd);
    } else {
        let smhd = w.begin_full(b"smhd", 0, 0);
        w.zeros(4);
        w.end(smhd);
    }
    let dinf = w.begin(b"dinf");
    let dref = w.begin_full(b"dref", 0, 0);
    w.u32(1);
    let url = w.begin_full(b"url ", 0, 1);
    w.end(url);
    w.end(dref);
    w.end(dinf);
    let stbl = w.begin(b"stbl");
    let stsd = w.begin_full(b"stsd", 0, 0);
    w.u32(1);
    sample_entry(w, t);
    w.end(stsd);
    for kind in [b"stts", b"stsc", b"stco"] {
        let b = w.begin_full(kind, 0, 0);
        w.u32(0);
        w.end(b);
    }
    let stsz = w.begin_full(b"stsz", 0, 0);
    w.u32(0);
    w.u32(0);
    w.end(stsz);
    w.end(stbl);
    w.end(minf);
    w.end(mdia);
    w.end(trak);
}

fn sample_entry(w: &mut BoxWriter, t: &TrackConfig) {
    match &t.codec {
        Codec::Avc { config } | Codec::Hevc { config } => {
            let (entry, cfg): (&[u8; 4], &[u8; 4]) =
                if matches!(t.codec, Codec::Avc { .. }) { (b"avc1", b"avcC") } else { (b"hvc1", b"hvcC") };
            let e = w.begin(entry);
            w.zeros(6);
            w.u16(1);
            w.zeros(16);
            w.u16(t.width);
            w.u16(t.height);
            w.u32(0x0048_0000);
            w.u32(0x0048_0000);
            w.u32(0);
            w.u16(1);
            w.zeros(32);
            w.u16(0x18);
            w.u16(0xffff);
            let c = w.begin(cfg);
            w.bytes(config);
            w.end(c);
            if let Some(n) = t.colour {
                let colr = w.begin(b"colr");
                w.bytes(b"nclx");
                w.u16(n.primaries);
                w.u16(n.transfer);
                w.u16(n.matrix);
                w.u8(if n.full_range { 0x80 } else { 0 });
                w.end(colr);
            }
            w.end(e);
        }
        Codec::Aac { .. } | Codec::Mp3 | Codec::Ac3 { .. } | Codec::Eac3 { .. } | Codec::Opus { .. } => {
            let kind: &[u8; 4] = match t.codec {
                Codec::Ac3 { .. } => b"ac-3",
                Codec::Eac3 { .. } => b"ec-3",
                Codec::Opus { .. } => b"Opus",
                _ => b"mp4a",
            };
            let e = w.begin(kind);
            w.zeros(6);
            w.u16(1);
            w.zeros(8);
            w.u16(t.channels.max(1));
            w.u16(16);
            w.u32(0);
            w.u32(t.sample_rate.min(0xffff) << 16);
            match &t.codec {
                Codec::Ac3 { config } => {
                    let b = w.begin(b"dac3");
                    w.bytes(config);
                    w.end(b);
                }
                Codec::Eac3 { config } => {
                    let b = w.begin(b"dec3");
                    w.bytes(config);
                    w.end(b);
                }
                Codec::Opus { config } => {
                    let b = w.begin(b"dOps");
                    w.bytes(config);
                    w.end(b);
                }
                codec => esds(w, t.id, codec),
            }
            w.end(e);
        }
    }
}

/// The `esds` of an MPEG-4 audio track: its decoder config descriptor (AAC's `AudioSpecificConfig`; MP3's object
/// type alone).
fn esds(w: &mut BoxWriter, id: u32, codec: &Codec) {
    let (object_type, config): (u8, &[u8]) = match codec {
        Codec::Aac { config } => (0x40, config),
        _ => (0x6b, &[]),
    };
    let descriptor = |tag: u8, body: Vec<u8>| {
        let mut out = vec![tag];
        let n = body.len();
        // (lengths in four 7-bit groups, as the encoders write them)
        out.extend_from_slice(&[
            0x80 | (n >> 21) as u8 & 0x7f,
            0x80 | (n >> 14) as u8 & 0x7f,
            0x80 | (n >> 7) as u8 & 0x7f,
            n as u8 & 0x7f,
        ]);
        out.extend(body);
        out
    };
    let specific = if config.is_empty() { Vec::new() } else { descriptor(0x05, config.to_vec()) };
    let mut dcd = vec![object_type, 0x15, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    dcd.extend(specific);
    let mut es = vec![(id >> 8) as u8, id as u8, 0];
    es.extend(descriptor(0x04, dcd));
    es.extend(descriptor(0x06, vec![2]));
    let b = w.begin_full(b"esds", 0, 0);
    w.bytes(&descriptor(0x03, es));
    w.end(b);
}

/// One `moof` + `mdat` of `runs` (one track fragment each), numbered `sequence`.
pub fn fragment(sequence: u32, runs: &[TrackRun]) -> Vec<u8> {
    let mut w = BoxWriter::new();
    let moof = w.begin(b"moof");
    let mfhd = w.begin_full(b"mfhd", 0, 0);
    w.u32(sequence);
    w.end(mfhd);
    let mut offsets = Vec::new();
    for run in runs {
        let traf = w.begin(b"traf");
        // default-base-is-moof: data offsets from the moof's start.
        let tfhd = w.begin_full(b"tfhd", 0, 0x02_0000);
        w.u32(run.track_id);
        w.end(tfhd);
        let tfdt = w.begin_full(b"tfdt", 1, 0);
        w.u64(run.base_decode_time);
        w.end(tfdt);
        // data offset, duration, size, flags, composition offset per sample
        let trun = w.begin_full(b"trun", 1, 0x0001 | 0x0100 | 0x0200 | 0x0400 | 0x0800);
        w.u32(run.samples.len() as u32);
        offsets.push(w.out.len());
        w.u32(0);
        for s in &run.samples {
            w.u32(s.duration);
            w.u32(s.data.len() as u32);
            w.u32(if s.key { 0x0200_0000 } else { 0x0101_0000 });
            w.u32(s.composition_offset as u32);
        }
        w.end(trun);
        w.end(traf);
    }
    w.end(moof);
    let mdat = w.begin(b"mdat");
    let mut at = w.out.len();
    for (run, offset) in runs.iter().zip(offsets) {
        w.out[offset..offset + 4].copy_from_slice(&(at as u32).to_be_bytes());
        for s in &run.samples {
            w.bytes(&s.data);
        }
        at = w.out.len();
    }
    w.end(mdat);
    w.out
}

/// (stage 20) A sync sample a fragmented file's index points at: its presentation time (the track's timescale), the
/// offset of the `moof` holding it in the file, and its place there (its `traf`, `trun` and sample, from 1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RandomAccess {
    pub time: u64,
    pub moof_offset: u64,
    pub traf: u32,
    pub trun: u32,
    pub sample: u32,
}

/// (stage 20) A fragmented file's index (ISO 14496-12's 8.8.9–8.8.11): an `mfra` of one `tfra` per track (version
/// 1: 64-bit times and offsets; the numbers in as few bytes as their largest takes), then its `mfro` (the `mfra`'s
/// size, for a reader seeking from the file's end).
pub fn mfra(tracks: &[(u32, Vec<RandomAccess>)]) -> Vec<u8> {
    let mut w = BoxWriter::new();
    let mfra = w.begin(b"mfra");
    for (track_id, entries) in tracks {
        let bytes = |n: fn(&RandomAccess) -> u32| {
            let largest = entries.iter().map(n).max().unwrap_or(0);
            (1..4u32).find(|b| u64::from(largest) < 1u64 << (8 * b)).unwrap_or(4)
        };
        let sizes = [bytes(|e| e.traf), bytes(|e| e.trun), bytes(|e| e.sample)];
        let tfra = w.begin_full(b"tfra", 1, 0);
        w.u32(*track_id);
        w.u32(((sizes[0] - 1) << 4) | ((sizes[1] - 1) << 2) | (sizes[2] - 1));
        w.u32(entries.len() as u32);
        for e in entries {
            w.u64(e.time);
            w.u64(e.moof_offset);
            for (value, size) in [e.traf, e.trun, e.sample].into_iter().zip(sizes) {
                w.bytes(&value.to_be_bytes()[4 - size as usize..]);
            }
        }
        w.end(tfra);
    }
    let size_at = w.out.len();
    let mfro = w.begin_full(b"mfro", 0, 0);
    w.u32(0);
    w.end(mfro);
    w.end(mfra);
    let size = w.out.len() as u32;
    w.out[size_at + 12..size_at + 16].copy_from_slice(&size.to_be_bytes());
    w.out
}

/// An `emsg` box, version 1 (its time absolute in `timescale`): an event carried in a segment.
pub fn emsg(e: &Emsg) -> Vec<u8> {
    let mut w = BoxWriter::new();
    let b = w.begin_full(b"emsg", 1, 0);
    w.u32(e.timescale);
    w.u64(e.presentation_time);
    w.u32(e.duration);
    w.u32(e.id);
    w.cstr(&e.scheme_id_uri);
    w.cstr(&e.value);
    w.bytes(&e.message);
    w.end(b);
    w.out
}

/// The scheme of timed ID3 carried in `emsg` boxes (AOM's, as Apple's HLS and CMAF write it).
pub const ID3_EMSG_SCHEME: &str = "https://aomedia.org/emsg/ID3";

/// A box of a buffer: its type and body (after its header).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mp4Box<'a> {
    pub kind: [u8; 4],
    /// Where it starts in the buffer read, its header included.
    pub offset: usize,
    pub header: usize,
    pub body: &'a [u8],
}

impl Mp4Box<'_> {
    /// The whole box's size.
    pub fn size(&self) -> usize {
        self.header + self.body.len()
    }
}

/// The boxes of `data` at its top level, until one doesn't fit.
pub fn boxes(data: &[u8]) -> Vec<Mp4Box<'_>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 8 <= data.len() {
        let size32 = u32::from_be_bytes([data[at], data[at + 1], data[at + 2], data[at + 3]]) as usize;
        let kind = [data[at + 4], data[at + 5], data[at + 6], data[at + 7]];
        let (size, header) = match size32 {
            0 => (data.len() - at, 8),
            1 if at + 16 <= data.len() => {
                let mut b = [0u8; 8];
                b.copy_from_slice(&data[at + 8..at + 16]);
                (u64::from_be_bytes(b) as usize, 16)
            }
            n => (n, 8),
        };
        if size < header || at + size > data.len() {
            break;
        }
        out.push(Mp4Box { kind, offset: at, header, body: &data[at + header..at + size] });
        at += size;
    }
    out
}

/// The first box of `kind` among `data`'s top-level boxes.
pub fn find<'a>(data: &'a [u8], kind: &[u8; 4]) -> Option<Mp4Box<'a>> {
    boxes(data).into_iter().find(|b| &b.kind == kind)
}

/// An event message (`emsg`): DASH's in-band events, timed ID3.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Emsg {
    pub scheme_id_uri: String,
    pub value: String,
    pub timescale: u32,
    /// Version 1: absolute, in `timescale`. Version 0: relative to its segment's start
    /// ([`relative`](Self::relative)).
    pub presentation_time: u64,
    pub relative: bool,
    pub duration: u32,
    pub id: u32,
    pub message: Vec<u8>,
}

fn be32(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn cstring(b: &[u8], at: &mut usize) -> Option<String> {
    let end = b.get(*at..)?.iter().position(|c| *c == 0)? + *at;
    let s = String::from_utf8_lossy(&b[*at..end]).into_owned();
    *at = end + 1;
    Some(s)
}

/// The `emsg` boxes at a segment's top level.
pub fn emsgs(segment: &[u8]) -> Vec<Emsg> {
    boxes(segment).into_iter().filter(|b| &b.kind == b"emsg").filter_map(|b| parse_emsg(b.body)).collect()
}

fn parse_emsg(b: &[u8]) -> Option<Emsg> {
    let version = *b.first()?;
    let mut at = 4;
    let mut e = Emsg::default();
    if version == 0 {
        e.scheme_id_uri = cstring(b, &mut at)?;
        e.value = cstring(b, &mut at)?;
        e.timescale = be32(b, at)?;
        e.presentation_time = u64::from(be32(b, at + 4)?);
        e.relative = true;
        e.duration = be32(b, at + 8)?;
        e.id = be32(b, at + 12)?;
        at += 16;
    } else {
        e.timescale = be32(b, at)?;
        e.presentation_time = (u64::from(be32(b, at + 4)?) << 32) | u64::from(be32(b, at + 8)?);
        e.duration = be32(b, at + 12)?;
        e.id = be32(b, at + 16)?;
        at += 20;
        e.scheme_id_uri = cstring(b, &mut at)?;
        e.value = cstring(b, &mut at)?;
    }
    e.message = b.get(at..)?.to_vec();
    Some(e)
}

/// The text frames of an ID3v2 tag (`T???` frames, `TXXX` with its description; Nucleus's web decoding): (frame id,
/// description, text).
pub fn id3_text_frames(tag: &[u8]) -> Vec<(String, String, String)> {
    let mut frames = Vec::new();
    if tag.len() < 10 || &tag[..3] != b"ID3" {
        return frames;
    }
    let syncsafe =
        |b: &[u8]| (u32::from(b[0]) << 21) | (u32::from(b[1]) << 14) | (u32::from(b[2]) << 7) | u32::from(b[3]);
    let version = tag[3];
    let end = (10 + syncsafe(&tag[6..10]) as usize).min(tag.len());
    let mut at = 10;
    while at + 10 <= end {
        let id = &tag[at..at + 4];
        if id[0] == 0 {
            break;
        }
        let size = if version >= 4 { syncsafe(&tag[at + 4..at + 8]) } else { be32(tag, at + 4).unwrap_or(0) } as usize;
        if size == 0 {
            break;
        }
        let body = &tag[at + 10..(at + 10 + size).min(end)];
        if id[0] == b'T' && !body.is_empty() {
            let text = decode_id3_text(&body[1..], body[0]);
            let text = text.trim_end_matches('\0').to_string();
            let id = String::from_utf8_lossy(id).into_owned();
            let (info, text) = if id == "TXXX" {
                match text.split_once('\0') {
                    Some((d, t)) => (d.to_string(), t.to_string()),
                    None => (String::new(), text),
                }
            } else {
                (String::new(), text)
            };
            frames.push((id, info, text));
        }
        at += 10 + size;
    }
    frames
}

fn decode_id3_text(bytes: &[u8], encoding: u8) -> String {
    match encoding {
        1 | 2 => {
            let (mut little, mut start) = (encoding == 1, 0);
            if encoding == 1 && bytes.len() >= 2 {
                match (bytes[0], bytes[1]) {
                    (0xff, 0xfe) => start = 2,
                    (0xfe, 0xff) => {
                        little = false;
                        start = 2;
                    }
                    _ => {}
                }
            }
            let units: Vec<u16> = bytes[start..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|c| if little { u16::from_le_bytes(*c) } else { u16::from_be_bytes(*c) })
                .collect();
            String::from_utf16_lossy(&units)
        }
        3 => String::from_utf8_lossy(bytes).into_owned(),
        _ => bytes.iter().map(|b| *b as char).collect(),
    }
}

/// The `tfdt` (base media decode time) of each track fragment of a media segment: (track id, time).
pub fn decode_times(segment: &[u8]) -> Vec<(u32, u64)> {
    let mut out = Vec::new();
    for moof in boxes(segment).into_iter().filter(|b| &b.kind == b"moof") {
        for traf in boxes(moof.body).into_iter().filter(|b| &b.kind == b"traf") {
            let id = find(traf.body, b"tfhd").and_then(|b| be32(b.body, 4));
            let time = find(traf.body, b"tfdt").and_then(|b| match b.body.first()? {
                1 => Some((u64::from(be32(b.body, 4)?) << 32) | u64::from(be32(b.body, 8)?)),
                _ => be32(b.body, 4).map(u64::from),
            });
            if let (Some(id), Some(time)) = (id, time) {
                out.push((id, time));
            }
        }
    }
    out
}

/// The tracks of an initialization segment: (id, timescale, handler: `vide`/`soun`/…).
pub fn init_tracks(init: &[u8]) -> Vec<(u32, u32, [u8; 4])> {
    let mut out = Vec::new();
    let Some(moov) = find(init, b"moov") else { return out };
    for trak in boxes(moov.body).into_iter().filter(|b| &b.kind == b"trak") {
        let id = find(trak.body, b"tkhd").and_then(|b| be32(b.body, if b.body[0] == 1 { 20 } else { 12 }));
        let mdia = find(trak.body, b"mdia");
        let scale =
            mdia.and_then(|m| find(m.body, b"mdhd")).and_then(|b| be32(b.body, if b.body[0] == 1 { 20 } else { 12 }));
        let handler = mdia.and_then(|m| find(m.body, b"hdlr")).and_then(|b| b.body.get(8..12)?.try_into().ok());
        if let (Some(id), Some(scale), Some(handler)) = (id, scale, handler) {
            out.push((id, scale, handler));
        }
    }
    out
}

/// RFC 6381's codec strings of an initialization segment's tracks (`avc1.42c00d`, `mp4a.40.2`, …), from their
/// sample entries: what a Media Source Extensions buffer is made for when a manifest doesn't name them (a transport
/// stream remuxed, an HLS playlist without `CODECS`). Unknown sample entries are left out.
pub fn codecs_of_init(init: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let Some(moov) = find(init, b"moov") else { return out };
    for trak in boxes(moov.body).into_iter().filter(|b| &b.kind == b"trak") {
        let entry = find(trak.body, b"mdia")
            .and_then(|m| find(m.body, b"minf"))
            .and_then(|m| find(m.body, b"stbl"))
            .and_then(|s| find(s.body, b"stsd"))
            // (the full box's version and flags, the entry count)
            .and_then(|s| boxes(s.body.get(8..)?).into_iter().next());
        let Some(entry) = entry else { continue };
        // Children after a visual sample entry's 78 bytes, an audio one's 28.
        let children = |skip: usize| entry.body.get(skip..).map(boxes).unwrap_or_default();
        let codec = match &entry.kind {
            b"avc1" | b"avc3" => children(78)
                .into_iter()
                .find(|b| &b.kind == b"avcC")
                .and_then(|c| avc_codecs(&String::from_utf8_lossy(&entry.kind), c.body)),
            b"hvc1" | b"hev1" => children(78)
                .into_iter()
                .find(|b| &b.kind == b"hvcC")
                .and_then(|c| hevc_codecs(&String::from_utf8_lossy(&entry.kind), c.body)),
            b"mp4a" => children(28).into_iter().find(|b| &b.kind == b"esds").map(|e| {
                let (object, config) = esds_codec(e.body.get(4..).unwrap_or(&[]));
                match object {
                    Some(0x6b) | Some(0x69) => "mp4a.6b".to_string(),
                    Some(o) if o != 0x40 => format!("mp4a.{o:x}"),
                    _ => format!(
                        "mp4a.40.{}",
                        config.and_then(|c| c.first().map(|b| b >> 3)).filter(|a| *a > 0).unwrap_or(2)
                    ),
                }
            }),
            b"Opus" => Some("opus".into()),
            b"fLaC" => Some("flac".into()),
            b"ac-3" => Some("ac-3".into()),
            b"ec-3" => Some("ec-3".into()),
            b"vp09" => Some("vp09.00.10.08".into()),
            b"av01" => Some("av01.0.04M.08".into()),
            _ => None,
        };
        out.extend(codec);
    }
    out
}

/// RFC 6381's string of an H.264 track of sample entry `entry` from its `avcC` record.
pub(crate) fn avc_codecs(entry: &str, record: &[u8]) -> Option<String> {
    record.get(1..4).map(|p| format!("{entry}.{:02x}{:02x}{:02x}", p[0], p[1], p[2]))
}

/// RFC 6381's string of an HEVC track of sample entry `entry` from its `hvcC` record (ISO 14496-15's annex E).
pub(crate) fn hevc_codecs(entry: &str, b: &[u8]) -> Option<String> {
    let first = *b.get(1)?;
    let (space, tier, idc) = (first >> 6, (first >> 5) & 1, first & 0x1f);
    let compat = u32::from_be_bytes(b.get(2..6)?.try_into().ok()?).reverse_bits();
    let level = *b.get(12)?;
    let mut constraints: Vec<u8> = b.get(6..12)?.to_vec();
    while constraints.last() == Some(&0) {
        constraints.pop();
    }
    let space = ["", "A", "B", "C"][space as usize];
    let mut s = format!("{entry}.{space}{idc}.{compat:x}.{}{level}", if tier == 1 { 'H' } else { 'L' });
    for c in constraints {
        s.push_str(&format!(".{c:x}"));
    }
    Some(s)
}

/// An `esds` body's (after its version and flags) object type and decoder specific info: ES_Descriptor (tag 3: its
/// id, flags and what they say follows) → DecoderConfigDescriptor (tag 4: the object type, 12 bytes more) →
/// DecoderSpecificInfo (tag 5).
pub(crate) fn esds_codec(b: &[u8]) -> (Option<u8>, Option<&[u8]>) {
    // A descriptor's tag at `at`: its body's start and length (lengths in 7-bit groups).
    let descriptor = |at: usize, tag: u8| -> Option<(usize, usize)> {
        if *b.get(at)? != tag {
            return None;
        }
        let (mut i, mut length) = (at + 1, 0usize);
        for _ in 0..4 {
            let byte = *b.get(i)?;
            length = (length << 7) | usize::from(byte & 0x7f);
            i += 1;
            if byte & 0x80 == 0 {
                break;
            }
        }
        Some((i, length))
    };
    let Some((es, _)) = descriptor(0, 0x03) else { return (None, None) };
    let flags = b.get(es + 2).copied().unwrap_or(0);
    let mut at = es + 3;
    if flags & 0x80 != 0 {
        at += 2;
    }
    if flags & 0x40 != 0 {
        at += 1 + b.get(at).map_or(0, |n| usize::from(*n));
    }
    if flags & 0x20 != 0 {
        at += 2;
    }
    let Some((dcd, _)) = descriptor(at, 0x04) else { return (None, None) };
    let object = b.get(dcd).copied();
    let config = descriptor(dcd + 13, 0x05).and_then(|(s, n)| b.get(s..s + n));
    (object, config)
}

/// RFC 6381's codec string of an H.264 stream from its sequence parameter set (`avc1.PPCCLL`).
pub fn avc_codec_string(sps: &[u8]) -> String {
    match sps {
        [_, p, c, l, ..] => format!("avc1.{p:02x}{c:02x}{l:02x}"),
        _ => "avc1.42e01e".into(),
    }
}

/// An `AVCDecoderConfigurationRecord` of one SPS and its PPSs (NAL units without start codes).
pub fn avc_config(sps: &[u8], pps: &[&[u8]]) -> Vec<u8> {
    let mut c = vec![
        1,
        sps.get(1).copied().unwrap_or(0x42),
        sps.get(2).copied().unwrap_or(0),
        sps.get(3).copied().unwrap_or(0x1e),
        0xff,
        0xe1,
    ];
    c.extend_from_slice(&(sps.len() as u16).to_be_bytes());
    c.extend_from_slice(sps);
    c.push(pps.len() as u8);
    for p in pps {
        c.extend_from_slice(&(p.len() as u16).to_be_bytes());
        c.extend_from_slice(p);
    }
    c
}

/// An AAC `AudioSpecificConfig` (two bytes) of an object type, a sampling frequency index and a channel count.
pub fn aac_config(object_type: u8, frequency_index: u8, channels: u8) -> Vec<u8> {
    vec![(object_type << 3) | (frequency_index >> 1), ((frequency_index & 1) << 7) | (channels << 3)]
}

/// (stage 20) An `HEVCDecoderConfigurationRecord` (ISO 14496-15's 8.3.3) of a stream's parameter sets (NAL units
/// without start codes): its profile, tier, level, chroma format and depths read from the first SPS, NAL units of 4
/// bytes' length. None without an SPS that reads.
pub fn hevc_config(vps: &[&[u8]], sps: &[&[u8]], pps: &[&[u8]]) -> Option<Vec<u8>> {
    use crate::probe::codec::Bits;
    let rbsp = kompoz_video::dynamic::unescape(sps.first()?.get(2..)?);
    let mut b = Bits::new(&rbsp);
    b.u(4)?;
    let sub_layers = b.u(3)? as usize;
    let nested = b.u(1)?;
    // (the general profile, tier and level: 12 bytes as they are)
    let general = rbsp.get(1..13)?.to_vec();
    b.skip(96)?;
    let mut present = Vec::new();
    for _ in 0..sub_layers {
        present.push((b.flag()?, b.flag()?));
    }
    if sub_layers > 0 {
        b.skip(2 * (8 - sub_layers))?;
    }
    for (profile, level) in present {
        b.skip(if profile { 88 } else { 0 } + if level { 8 } else { 0 })?;
    }
    b.ue()?;
    let chroma = b.ue()?.min(3);
    if chroma == 3 {
        b.u(1)?;
    }
    b.ue()?;
    b.ue()?;
    if b.flag()? {
        for _ in 0..4 {
            b.ue()?;
        }
    }
    let (luma, chroma_depth) = (b.ue()?.min(7), b.ue()?.min(7));
    let mut c = vec![1];
    c.extend_from_slice(&general);
    c.extend_from_slice(&[0xf0, 0x00, 0xfc, 0xfc | chroma as u8, 0xf8 | luma as u8, 0xf8 | chroma_depth as u8, 0, 0]);
    c.push((((sub_layers as u8) + 1) << 3) | ((nested as u8) << 2) | 3);
    let arrays: Vec<(u8, &[&[u8]])> =
        [(32u8, vps), (33, sps), (34, pps)].into_iter().filter(|(_, units)| !units.is_empty()).collect();
    c.push(arrays.len() as u8);
    for (kind, units) in arrays {
        c.push(0x80 | kind);
        c.extend_from_slice(&(units.len() as u16).to_be_bytes());
        for u in units {
            c.extend_from_slice(&(u.len() as u16).to_be_bytes());
            c.extend_from_slice(u);
        }
    }
    Some(c)
}

/// (stage 20) The body of an `Opus` sample entry's `dOps` box (the Opus in ISO BMFF spec's 4.3.2): mapping family 0
/// (mono or stereo).
pub fn opus_config(channels: u8, pre_skip: u16, input_sample_rate: u32) -> Vec<u8> {
    let mut c = vec![0, channels];
    c.extend_from_slice(&pre_skip.to_be_bytes());
    c.extend_from_slice(&input_sample_rate.to_be_bytes());
    c.extend_from_slice(&[0, 0, 0]);
    c
}

/// (stage 20) The `dOps` body of an Ogg Opus identification header (`OpusHead`, RFC 7845's 5.1: little-endian where
/// `dOps` is big-endian; a channel mapping table kept as it is). None if it isn't one.
pub fn opus_config_of_head(head: &[u8]) -> Option<Vec<u8>> {
    if head.len() < 19 || &head[..8] != b"OpusHead" {
        return None;
    }
    let mut c = vec![0, head[9]];
    c.extend_from_slice(&u16::from_le_bytes([head[10], head[11]]).to_be_bytes());
    c.extend_from_slice(&u32::from_le_bytes([head[12], head[13], head[14], head[15]]).to_be_bytes());
    c.extend_from_slice(&i16::from_le_bytes([head[16], head[17]]).to_be_bytes());
    c.push(head[18]);
    c.extend_from_slice(&head[19..]);
    Some(c)
}

/// (stage 20) An access unit of H.264 or HEVC as MP4 holds it: its NAL units each after its length in 4 bytes (an
/// encoder's Annex B start codes replaced; already so: as it is).
/// (stage 20) An H.264 or HEVC encoder's parameter sets in Annex B (MediaCodec's `csd-0` and `csd-1`, joined) as
/// the MP4 sample entry's codec: `avcC` from its SPS and PPS, `hvcC` from its VPS, SPS and PPS. None without an
/// SPS.
pub fn video_codec_of_parameter_sets(hevc: bool, annex_b: &[u8]) -> Option<Codec> {
    let units = kompoz_video::dynamic::nal_units(annex_b, 4);
    if hevc {
        let of = |kind: u8| -> Vec<&[u8]> {
            units.iter().copied().filter(|u| u.first().is_some_and(|b| (b >> 1) & 0x3f == kind)).collect()
        };
        let config = hevc_config(&of(32), &of(33), &of(34))?;
        Some(Codec::Hevc { config })
    } else {
        let sps = units.iter().copied().find(|u| u.first().is_some_and(|b| b & 0x1f == 7))?;
        let pps: Vec<&[u8]> = units.iter().copied().filter(|u| u.first().is_some_and(|b| b & 0x1f == 8)).collect();
        Some(Codec::Avc { config: avc_config(sps, &pps) })
    }
}

pub fn length_prefixed(access_unit: &[u8]) -> Vec<u8> {
    if !(access_unit.starts_with(&[0, 0, 1]) || access_unit.starts_with(&[0, 0, 0, 1])) {
        return access_unit.to_vec();
    }
    let mut out = Vec::with_capacity(access_unit.len() + 16);
    for nal in kompoz_video::dynamic::nal_units(access_unit, 4) {
        out.extend_from_slice(&(nal.len() as u32).to_be_bytes());
        out.extend_from_slice(nal);
    }
    out
}

/// AAC's sampling frequencies by index.
pub const AAC_FREQUENCIES: [u32; 13] =
    [96000, 88200, 64000, 48000, 44100, 32000, 24000, 22050, 16000, 12000, 11025, 8000, 7350];

#[cfg(test)]
mod tests {
    use super::*;

    fn avc_track() -> TrackConfig {
        TrackConfig::video(
            1,
            Codec::Avc { config: avc_config(&[0x67, 0x42, 0xc0, 0x14, 0xaa], &[&[0x68, 0xce]]) },
            320,
            240,
        )
    }

    #[test]
    fn an_encoders_parameter_sets_become_its_sample_entrys_configuration() {
        // (MediaCodec's csd-0 and csd-1: the SPS and PPS with their start codes; an access unit made length-prefixed)
        let sets = [&[0, 0, 0, 1, 0x67, 0x42, 0xc0, 0x14, 0xaa][..], &[0, 0, 0, 1, 0x68, 0xce]].concat();
        let Some(Codec::Avc { config }) = video_codec_of_parameter_sets(false, &sets) else { panic!("no avcC") };
        assert_eq!(config, avc_config(&[0x67, 0x42, 0xc0, 0x14, 0xaa], &[&[0x68, 0xce]]));
        assert!(video_codec_of_parameter_sets(false, &[0, 0, 0, 1, 0x68, 0xce]).is_none());
        assert_eq!(
            length_prefixed(&[0, 0, 0, 1, 0x65, 1, 2, 0, 0, 1, 0x06, 3]),
            [0, 0, 0, 3, 0x65, 1, 2, 0, 0, 0, 2, 0x06, 3]
        );
    }

    #[test]
    fn an_init_segment_reads_back() {
        let aac = TrackConfig {
            language: "eng".into(),
            ..TrackConfig::audio(2, Codec::Aac { config: aac_config(2, 3, 2) }, 48000, 2)
        };
        let init = init_segment(&[avc_track(), aac]);
        let top: Vec<[u8; 4]> = boxes(&init).iter().map(|b| b.kind).collect();
        assert_eq!(top, [*b"ftyp", *b"moov"]);
        assert_eq!(init_tracks(&init), [(1, 90000, *b"vide"), (2, 48000, *b"soun")]);
        assert_eq!(codecs_of_init(&init), ["avc1.42c014", "mp4a.40.2"]);
        // ffmpeg's (the stream fixtures')
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/streams");
        assert_eq!(codecs_of_init(&std::fs::read(format!("{dir}/v240-init.mp4")).unwrap()), ["avc1.42c00d"]);
        assert_eq!(codecs_of_init(&std::fs::read(format!("{dir}/a-en-init.mp4")).unwrap()), ["mp4a.40.2"]);
        assert_eq!(aac_config(2, 3, 2), [0x11, 0x90]);
    }

    #[test]
    fn a_fragment_points_at_its_samples() {
        let run = TrackRun {
            track_id: 1,
            base_decode_time: 180_000,
            samples: vec![
                Sample { duration: 3000, key: true, composition_offset: 0, data: vec![1, 2, 3] },
                Sample { duration: 3000, key: false, composition_offset: 3000, data: vec![4, 5] },
            ],
        };
        let f = fragment(7, &[run]);
        assert_eq!(decode_times(&f), [(1, 180_000)]);
        let moof = find(&f, b"moof").unwrap();
        let traf = find(moof.body, b"traf").unwrap();
        let trun = find(traf.body, b"trun").unwrap();
        let offset = be32(trun.body, 8).unwrap() as usize;
        assert_eq!(&f[offset..offset + 5], &[1, 2, 3, 4, 5]);
    }

    #[test]
    fn events_and_id3_read_back() {
        let mut tag = b"ID3\x04\x00\x00\x00\x00\x00\x1b".to_vec();
        tag.extend_from_slice(b"TXXX\x00\x00\x00\x11\x00\x00\x03desc\x00hello world");
        let e = Emsg {
            scheme_id_uri: ID3_EMSG_SCHEME.into(),
            value: String::new(),
            timescale: 1000,
            presentation_time: 2500,
            relative: false,
            duration: 0,
            id: 3,
            message: tag.clone(),
        };
        let mut segment = emsg(&e);
        segment.extend(fragment(1, &[]));
        let read = emsgs(&segment);
        assert_eq!(read, [e]);
        assert_eq!(id3_text_frames(&tag), [("TXXX".into(), "desc".into(), "hello world".into())]);
    }
}
