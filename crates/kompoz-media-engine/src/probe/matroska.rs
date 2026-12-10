//! Matroska and WebM files: their header elements read up to the first cluster, what comes after the clusters (tags)
//! found through the seek head.

use super::codec::{self, AudioShape, Codes, VideoConfig};
use super::input::{Element, Input};
use super::language::bcp47;
use super::{FoundVideo, ProbeOutcome, ProbedAudioTrack, ProbedSubtitleTrack, Samples, finish_video, text};
use crate::MediaProbe;
use crate::sound::{Coding, DTS_EXPRESS, MatroskaMap, SoundTrack};
use kompoz_graphics::video::container::{elements, uint, vint};
use kompoz_graphics::video::dynamic::{Hdr10Plus, SampleCodec};
use kompoz_graphics::video::{DolbyVisionConfig, HdrMetadata, LogCurve};

const SEGMENT: u32 = 0x1853_8067;
const CLUSTER: u32 = 0x1F43_B675;
const TRACKS: u32 = 0x1654_AE6B;
const INFO: u32 = 0x1549_A966;
const TAGS: u32 = 0x1254_C367;
const SEEK_HEAD: u32 = 0x114D_9B74;
const CUES: u32 = 0x1C53_BB6B;
const TIMESTAMP: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const BLOCK_ADDITIONS: u32 = 0x75A1;

/// The end of a file looked into for its last cluster.
const TAIL: u64 = 1 << 20;

pub(crate) fn find(data: &[u8], id: u32) -> Option<&[u8]> {
    elements(data).find(|e| e.0 == id).map(|e| e.1)
}

pub(crate) fn number(data: &[u8], id: u32) -> Option<u64> {
    find(data, id).map(uint)
}

pub(crate) fn float(data: &[u8], id: u32) -> Option<f64> {
    let b = find(data, id)?;
    let v = match b.len() {
        4 => f32::from_be_bytes(b.try_into().ok()?).into(),
        8 => f64::from_be_bytes(b.try_into().ok()?),
        _ => return None,
    };
    v.is_finite().then_some(v)
}

/// A number as an `i32` (none past its range).
fn int(data: &[u8], id: u32) -> Option<i32> {
    number(data, id).and_then(|n| i32::try_from(n).ok())
}

/// A block of the track looked for.
struct FoundBlock {
    /// Its time, in the file's ticks.
    time: i64,
    at: u64,
    size: u32,
    hdr10plus: bool,
}

/// The header elements' bodies.
#[derive(Default)]
struct Header {
    info: Vec<u8>,
    tracks: Vec<u8>,
    tags: Vec<u8>,
    first_cluster: Option<Element>,
    /// Where that starts, and the index.
    cluster_at: u64,
    cues: Option<u64>,
}

/// Looks into a Matroska or WebM file.
pub fn read(input: &mut Input) -> ProbeOutcome {
    let Some((webm, segment)) = segment(input) else { return ProbeOutcome::Unreadable };
    let h = header(input, segment);
    let scale = number(&h.info, 0x2A_D7B1).filter(|s| *s > 0).unwrap_or(1_000_000);
    let mut metadata = h.info.clone();
    metadata.push(0);
    metadata.extend_from_slice(&h.tags[..h.tags.len().min(512 * 1024)]);
    let log = LogCurve::detect(&metadata);
    let entries = || elements(&h.tracks).filter(|e| e.0 == 0xAE).map(|e| e.1);
    let of_kind = |kind: u64| entries().filter(move |t| number(t, 0x83) == Some(kind));
    // (unless it is said not to be: enabled)
    let enabled = of_kind(1).find(|t| number(t, 0xB9) != Some(0));
    let video = enabled.or_else(|| of_kind(1).next()).map(|t| {
        let found = video_of(input, t, &h, segment.end, scale, log);
        finish_video(input, found)
    });
    let audio_tracks: Vec<ProbedAudioTrack> = of_kind(2).map(audio_of).collect();
    let subtitle_tracks: Vec<ProbedSubtitleTrack> = of_kind(17).map(subtitles_of).collect();
    if video.is_none() && audio_tracks.is_empty() && subtitle_tracks.is_empty() {
        return ProbeOutcome::Unreadable;
    }
    let ticks = float(&h.info, 0x4489).filter(|d| *d > 0.0).or_else(|| measured(input, &h, segment));
    let mime = match (webm, video.is_some()) {
        (true, true) => "video/webm",
        (true, false) => "audio/webm",
        (false, true) => "video/x-matroska",
        (false, false) => "audio/x-matroska",
    };
    ProbeOutcome::Known(MediaProbe {
        duration_ms: ticks.map(|t| (t * scale as f64 / 1e6).round() as i64).filter(|ms| *ms > 0),
        mime_type: Some(mime.into()),
        video,
        audio_tracks,
        subtitle_tracks,
    })
}

/// Whether the file is WebM, and its Segment.
fn segment(input: &mut Input) -> Option<(bool, Element)> {
    let mut webm = false;
    let mut at = 0;
    for _ in 0..16 {
        let e = input.element(at, input.len())?;
        if e.id == SEGMENT {
            return Some((webm, e));
        }
        if e.id == 0x1A45_DFA3 {
            webm = find(&input.read(e.body, e.size()), 0x4282).is_some_and(|d| d.starts_with(b"webm"));
        }
        at = e.end;
    }
    None
}

fn header(input: &mut Input, segment: Element) -> Header {
    let mut h = Header::default();
    let mut seeks: Vec<(u32, u64)> = Vec::new();
    let mut at = segment.body;
    for _ in 0..1024 {
        let Some(e) = input.element(at, segment.end) else { break };
        match e.id {
            INFO => h.info = input.read(e.body, e.size()),
            TRACKS => h.tracks = input.read(e.body, e.size()),
            TAGS => h.tags = input.read(e.body, e.size()),
            SEEK_HEAD => {
                let body = input.read(e.body, e.size());
                for (_, seek) in elements(&body).filter(|e| e.0 == 0x4DBB).take(64) {
                    if let (Some(id), Some(to)) = (number(seek, 0x53AB), number(seek, 0x53AC)) {
                        seeks.push((id as u32, segment.body.saturating_add(to)));
                    }
                }
            }
            CUES => h.cues = Some(at),
            CLUSTER => {
                (h.first_cluster, h.cluster_at) = (Some(e), at);
                break;
            }
            _ if e.unknown => break,
            _ => {}
        }
        at = e.end;
    }
    for (id, at) in seeks {
        let into = match id {
            INFO => &mut h.info,
            TRACKS => &mut h.tracks,
            TAGS => &mut h.tags,
            CUES => {
                h.cues = h.cues.or(Some(at));
                continue;
            }
            _ => continue,
        };
        if into.is_empty()
            && let Some(e) = input.element(at, segment.end).filter(|e| e.id == id)
        {
            *into = input.read(e.body, e.size());
        }
    }
    h
}

/// The bitrate a muxer's statistics tags (mkvmerge's `BPS`) say of the track `uid`.
fn tagged_bitrate(tags: &[u8], uid: u64) -> Option<i64> {
    let of_track = |tag: &&[u8]| find(tag, 0x63C0).and_then(|t| number(t, 0x63C5)) == Some(uid);
    elements(tags).filter(|e| e.0 == 0x7373).map(|e| e.1).filter(of_track).find_map(|tag| {
        let simple = elements(tag).filter(|e| e.0 == 0x67C8).map(|e| e.1);
        let bps = simple.filter(|t| find(t, 0x45A3).is_some_and(|n| n == b"BPS")).find_map(|t| find(t, 0x4487))?;
        text(bps)?.parse().ok().filter(|b| *b > 0)
    })
}

fn language(track: &[u8]) -> Option<String> {
    let said = find(track, 0x22_B59D).or_else(|| find(track, 0x22_B59C));
    // (English where a file says none: the format's default)
    said.map_or(Some("en".into()), |l| bcp47(&text(l)?))
}

fn video_of(input: &mut Input, track: &[u8], h: &Header, end: u64, scale: u64, log: Option<LogCurve>) -> FoundVideo {
    let id = find(track, 0x86).and_then(text).unwrap_or_default();
    let private = find(track, 0x63A2).unwrap_or(&[]);
    let video = find(track, 0xE0).unwrap_or(&[]);
    let mut config = VideoConfig { length_size: 4, ..VideoConfig::default() };
    let mut codec = None;
    let mime = match id.as_str() {
        "V_MPEG4/ISO/AVC" => {
            (codec, config) = (Some(SampleCodec::H264), codec::avc("avc1", private));
            Some("video/avc")
        }
        "V_MPEGH/ISO/HEVC" => {
            (codec, config) = (Some(SampleCodec::Hevc), codec::hevc("hvc1", private));
            Some("video/hevc")
        }
        "V_AV1" => {
            (codec, config) = (Some(SampleCodec::Av1), codec::av1(private));
            Some("video/av01")
        }
        "V_VP9" => {
            config = codec::vp9_features(private);
            Some("video/x-vnd.on2.vp9")
        }
        "V_VP8" => Some("video/x-vnd.on2.vp8"),
        "V_MPEG1" => Some("video/mpeg"),
        "V_MPEG2" => Some("video/mpeg2"),
        "V_THEORA" => Some("video/theora"),
        "V_MJPEG" => Some("video/mjpeg"),
        "V_PRORES" => Some("video/prores"),
        _ if id.starts_with("V_MPEG4/") => Some("video/mp4v-es"),
        // (a BITMAPINFOHEADER: its FourCC)
        "V_MS/VFW/FOURCC" => match private.get(16..20) {
            Some(b"XVID" | b"xvid" | b"DIVX" | b"divx" | b"DX50" | b"FMP4" | b"mp4v") => Some("video/mp4v-es"),
            Some(b"H264" | b"h264" | b"avc1" | b"X264" | b"x264") => Some("video/avc"),
            Some(b"MJPG" | b"mjpg") => Some("video/mjpeg"),
            Some(b"WVC1") => Some("video/wvc1"),
            _ => None,
        },
        _ => None,
    };
    if matches!(mime, Some("video/x-vnd.on2.vp8" | "video/mp4v-es" | "video/mpeg" | "video/mpeg2" | "video/mjpeg")) {
        config.bit_depth = Some(8);
    }
    let size = |id: u32, crops: [u32; 2]| {
        let crop: i64 = crops.iter().map(|c| i64::from(int(video, *c).unwrap_or(0))).sum();
        (i64::from(int(video, id).unwrap_or(0)) - crop).max(0) as i32
    };
    let (width, height) = (size(0xB0, [0x54CC, 0x54DD]), size(0xBA, [0x54AA, 0x54BB]));
    // (the size it is displayed at, in pixels, centimetres, inches or as a ratio: its shape either way)
    let display = number(video, 0x54B0).zip(number(video, 0x54BA)).filter(|(w, h)| *w > 0 && *h > 0);
    let display = display.filter(|_| number(video, 0x54B2).unwrap_or(0) <= 3 && width > 0 && height > 0);
    let aspect = display.map(|(w, h)| (w as f64 * f64::from(height)) / (h as f64 * f64::from(width)));
    // (a flat picture's roll, counterclockwise)
    let projection = find(video, 0x7670).filter(|p| number(p, 0x7671).unwrap_or(0) == 0);
    let roll = projection.and_then(|p| float(p, 0x7675)).filter(|r| r.abs() <= 360.0).unwrap_or(0.0);
    let rotation = (-(roll / 90.0).round() as i32 * 90).rem_euclid(360);
    let colour = find(video, 0x55B0).unwrap_or(&[]);
    let code = |id: u32| number(colour, id).and_then(|n| u32::try_from(n).ok()).unwrap_or(2);
    let range = match number(colour, 0x55B9) {
        Some(1) => Some(false),
        Some(2) => Some(true),
        _ => None,
    };
    let codes = Codes::new(code(0x55BB), code(0x55BA), code(0x55B1), range);
    let said_depth = int(colour, 0x55B2).filter(|b| (8..=16).contains(b));
    config.bit_depth = config.bit_depth.or(said_depth);
    let dolby_vision = elements(track).filter(|e| e.0 == 0x41E4).find_map(|(_, mapping)| {
        let kind = (number(mapping, 0x41E7)? as u32).to_be_bytes();
        matches!(&kind, b"dvcC" | b"dvvC" | b"dvwC").then(|| DolbyVisionConfig::parse(find(mapping, 0x41ED)?))?
    });
    let mut frame_rate = number(track, 0x23_E383).and_then(|ns| codec::rate(1_000_000_000, ns));

    // What only the pictures tell: HDR10+, VP9's depth, the frame rate of a file that says none.
    let vp9 = id == "V_VP9";
    let no_rate = frame_rate.or(config.frame_rate).is_none();
    let untold = config.size.is_none() && codec.is_some();
    let pq = codes.or(config.codes).transfer == Some(16);
    let mut blocks = Vec::new();
    // (encrypted or compressed blocks: not looked into, but for their times)
    let coded = find(track, 0x6D80).is_some();
    if (pq || no_rate || untold || (vp9 && (config.bit_depth.is_none() || config.codecs.is_none())))
        && let Some(cluster) = h.first_cluster
        && let Some(n) = number(track, 0xD7)
    {
        blocks = first_blocks(input, cluster, end, n, if no_rate { 12 } else { 3 });
    }
    if no_rate {
        frame_rate = measured_rate(blocks.iter().map(|b| b.time).collect(), scale);
    }
    let samples: Samples = if coded { Vec::new() } else { blocks.iter().take(3).map(|b| (b.at, b.size)).collect() };
    if vp9 && let Some(&(at, size)) = samples.first() {
        let profile = codec::vp9_frame(&input.read(at, u64::from(size).min(64)), &mut config);
        if config.codecs.is_none()
            && let (Some(profile), Some(depth), Some(rate)) = (profile, config.bit_depth, frame_rate)
        {
            config.codecs = codec::vp9_codecs(profile, depth, width, height, rate);
        }
    }
    FoundVideo {
        mime: mime.map(Into::into),
        codec,
        config,
        width,
        height,
        rotation,
        pixel_aspect: aspect,
        frame_rate,
        bitrate: number(track, 0x73C5).and_then(|uid| tagged_bitrate(&h.tags, uid)),
        codes,
        hdr: hdr_metadata(colour),
        dolby_vision,
        dolby_vision_entry: None,
        log,
        samples,
        hdr10plus: !coded && blocks.iter().any(|b| b.hdr10plus),
    }
}

pub(crate) fn hdr_metadata(colour: &[u8]) -> Option<HdrMetadata> {
    let mastering = find(colour, 0x55D0);
    let (content, average) = (number(colour, 0x55BC), number(colour, 0x55BD));
    if mastering.is_none() && content.is_none() && average.is_none() {
        return None;
    }
    let value = |id: u32| mastering.and_then(|m| float(m, id)).unwrap_or(0.0) as f32;
    Some(HdrMetadata {
        red: (value(0x55D1), value(0x55D2)),
        green: (value(0x55D3), value(0x55D4)),
        blue: (value(0x55D5), value(0x55D6)),
        white: (value(0x55D7), value(0x55D8)),
        max_mastering_luminance: value(0x55D9),
        min_mastering_luminance: value(0x55DA),
        max_content_light_level: content.unwrap_or(0) as f32,
        max_frame_average_light_level: average.unwrap_or(0) as f32,
    })
}

/// The frame rate of pictures shown at `times` (in ticks of `scale` ns, the first of a file, in coding order): the
/// last few left out, as pictures shown between them may come later.
pub fn measured_rate(mut times: Vec<i64>, scale: u64) -> Option<f32> {
    times.sort_unstable();
    times.dedup();
    let n = if times.len() > 8 { times.len() - 4 } else { times.len() };
    let ticks = u64::try_from(times.get(n.checked_sub(1)?)?.checked_sub(*times.first()?)?).ok()?;
    codec::rate((n as u64 - 1) * 1_000_000_000, ticks.checked_mul(scale)?)
}

/// A block's track and time (relative to its cluster's), where its frame starts, whether it is laced.
fn block(input: &mut Input, at: u64, end: u64) -> Option<(u64, i64, u64, bool)> {
    let h = input.read(at, end.saturating_sub(at).min(12));
    let (track, n) = vint(&h, false)?;
    let time = i16::from_be_bytes([*h.get(n)?, *h.get(n + 1)?]);
    let laced = h.get(n + 2)? & 6 != 0;
    Some((track, time.into(), at + n as u64 + 3, laced))
}

/// The first `want` blocks of the track `number` in the first cluster.
fn first_blocks(input: &mut Input, cluster: Element, end: u64, number: u64, want: usize) -> Vec<FoundBlock> {
    let found = |input: &mut Input, b: Element, cluster_time: i64| {
        let (track, relative, at, laced) = block(input, b.body, b.end)?;
        let size = b.end.saturating_sub(at).min(u32::MAX.into()) as u32;
        let time = cluster_time.saturating_add(relative);
        (track == number && !laced && size > 0).then_some(FoundBlock { time, at, size, hdr10plus: false })
    };
    let mut out = Vec::new();
    let (mut at, mut time) = (cluster.body, 0i64);
    let end = if cluster.unknown { end } else { cluster.end };
    for _ in 0..512 {
        let Some(e) = input.element(at, end).filter(|e| e.id != CLUSTER && !e.unknown) else { break };
        at = e.end;
        match e.id {
            TIMESTAMP => time = uint(&input.read(e.body, e.size().min(8))) as i64,
            SIMPLE_BLOCK => out.extend(found(input, e, time)),
            BLOCK_GROUP => {
                let (mut inner, mut ours) = (e.body, None);
                for _ in 0..16 {
                    let Some(c) = input.element(inner, e.end) else { break };
                    inner = c.end;
                    match (c.id, &mut ours) {
                        (BLOCK, None) => ours = found(input, c, time),
                        (BLOCK_ADDITIONS, Some(b)) => {
                            b.hdr10plus = carries_hdr10plus(&input.read(c.body, c.size().min(64 * 1024)));
                        }
                        _ => {}
                    }
                }
                out.extend(ours);
            }
            _ => {}
        }
        if out.len() >= want {
            break;
        }
    }
    out
}

/// Whether a block's additions have HDR10+'s (an ITU-T T.35 message under the id 4).
fn carries_hdr10plus(additions: &[u8]) -> bool {
    elements(additions).filter(|e| e.0 == 0xA6).any(|(_, more)| {
        number(more, 0xEE) == Some(4) && find(more, 0xA5).is_some_and(|p| Hdr10Plus::parse_t35(p).is_some())
    })
}

/// How long a file that doesn't say lasts, in ticks (a live recording's: a browser's MediaRecorder): until the last
/// block of its last cluster, found at its end, or by walking the file where that costs nothing.
fn measured(input: &mut Input, h: &Header, segment: Element) -> Option<f64> {
    let first = h.first_cluster?;
    let start = first_time(input, first)?;
    let tail_at = segment.end.saturating_sub(TAIL).max(first.body.saturating_sub(12).min(segment.end));
    let tail = input.read(tail_at, segment.end - tail_at);
    let starts = (0..tail.len().saturating_sub(3)).rev().filter(|i| tail[*i..*i + 4] == CLUSTER.to_be_bytes());
    let mut last = starts.take(8).find_map(|i| last_time(&tail[i..]));
    if last.is_none() && input.may_walk() {
        // (not a part of it: a budget spent on the way)
        last = walked(input, first, segment.end).filter(|_| !input.spent());
    }
    last.and_then(|l| l.checked_sub(start)).filter(|t| *t > 0).map(|t| t as f64)
}

/// A cluster's own time.
fn first_time(input: &mut Input, cluster: Element) -> Option<i64> {
    let mut at = cluster.body;
    for _ in 0..8 {
        let e = input.element(at, cluster.end)?;
        if e.id == TIMESTAMP {
            return i64::try_from(uint(&input.read(e.body, e.size().min(8)))).ok();
        }
        at = e.end;
    }
    None
}

/// The time of the last block of the cluster `data` starts with (none if it isn't one: coded pictures can hold any
/// bytes).
fn last_time(data: &[u8]) -> Option<i64> {
    let (size, n) = vint(data.get(4..)?, false)?;
    let body = data.get(4 + n..)?;
    // (all ones: unknown size, to the end)
    let size = if size == (1u64 << (7 * n)) - 1 { u64::MAX } else { size };
    let body = &body[..size.min(body.len() as u64) as usize];
    let time = i64::try_from(number(body.get(..body.len().min(64))?, TIMESTAMP)?).ok()?;
    let relative = |b: &[u8]| {
        let (_, n) = vint(b, false)?;
        Some(i64::from(i16::from_be_bytes([*b.get(n)?, *b.get(n + 1)?])))
    };
    let blocks = elements(body).take_while(|e| e.0 != CLUSTER && e.0 != CUES).filter_map(|(id, b)| match id {
        SIMPLE_BLOCK => relative(b),
        BLOCK_GROUP => relative(find(b, BLOCK)?),
        _ => None,
    });
    blocks.max().and_then(|r| time.checked_add(r))
}

/// The same for the whole file, from its first cluster on: a cluster whose size is known is passed over (the last
/// one's blocks read), one of unknown size walked into.
fn walked(input: &mut Input, first: Element, end: u64) -> Option<i64> {
    let mut cluster = first;
    let mut last = None;
    loop {
        let mut at = cluster.end;
        if cluster.unknown {
            let (time, next) = walked_blocks(input, cluster, end);
            last = last.max(time);
            at = next;
        }
        let mut next = None;
        while let Some(e) = input.element(at, end) {
            if e.id == CLUSTER {
                next = Some(e);
                break;
            }
            at = e.end;
        }
        match next {
            Some(e) => cluster = e,
            None if cluster.unknown => return last,
            None => return last.max(walked_blocks(input, cluster, cluster.end).0),
        }
    }
}

/// The time of the last block of a cluster, and where what follows it starts.
fn walked_blocks(input: &mut Input, cluster: Element, end: u64) -> (Option<i64>, u64) {
    let (mut at, mut time, mut last) = (cluster.body, 0i64, None);
    while let Some(e) = input.element(at, end) {
        let b = match e.id {
            CLUSTER | CUES | TAGS => break,
            TIMESTAMP => {
                time = uint(&input.read(e.body, e.size().min(8))) as i64;
                None
            }
            SIMPLE_BLOCK => Some(e),
            BLOCK_GROUP => input.element(e.body, e.end).filter(|b| b.id == BLOCK),
            _ => None,
        };
        if let Some((_, relative, ..)) = b.and_then(|b| block(input, b.body, b.end)) {
            last = last.max(time.checked_add(relative));
        }
        at = e.end;
    }
    (last, at)
}

pub(crate) fn audio_of(track: &[u8]) -> ProbedAudioTrack {
    let id = find(track, 0x86).and_then(text).unwrap_or_default();
    let private = find(track, 0x63A2).unwrap_or(&[]);
    let audio = find(track, 0xE1).unwrap_or(&[]);
    let (mime, shape): (_, AudioShape) = match id.as_str() {
        _ if id.starts_with("A_AAC") => (Some("audio/mp4a-latm"), codec::aac(private)),
        "A_OPUS" => (Some("audio/opus"), (None, Some(48_000))),
        "A_VORBIS" => (Some("audio/vorbis"), (None, None)),
        "A_FLAC" => (Some("audio/flac"), codec::flac(private.get(4..).unwrap_or(&[]))),
        "A_ALAC" => (Some("audio/alac"), codec::alac(private)),
        "A_MPEG/L3" => (Some("audio/mpeg"), (None, None)),
        "A_MPEG/L2" => (Some("audio/mpeg-L2"), (None, None)),
        "A_MPEG/L1" => (Some("audio/mpeg-L1"), (None, None)),
        "A_EAC3" => (Some("audio/eac3"), (None, None)),
        _ if id.starts_with("A_AC3") => (Some("audio/ac3"), (None, None)),
        "A_DTS/LOSSLESS" => (Some("audio/vnd.dts.hd"), (None, None)),
        "A_DTS/EXPRESS" => (Some(DTS_EXPRESS), (None, None)),
        _ if id.starts_with("A_DTS") => (Some("audio/vnd.dts"), (None, None)),
        "A_TRUEHD" | "A_MLP" => (Some("audio/true-hd"), (None, None)),
        _ if id.starts_with("A_PCM/") => (Some("audio/raw"), (None, None)),
        _ => (None, (None, None)),
    };
    let rate = float(audio, 0x78B5).or_else(|| float(audio, 0xB5)).unwrap_or(8_000.0);
    ProbedAudioTrack {
        mime_type: mime.map(Into::into),
        channels: shape.0.or(Some(int(audio, 0x9F).unwrap_or(1)).filter(|c| *c > 0)),
        sample_rate: shape.1.or(Some(rate as i32).filter(|r| *r > 0)),
        language: language(track),
        label: find(track, 0x536E).and_then(text),
        is_default: number(track, 0x88) != Some(0),
    }
}

/// A Matroska file's sound tracks, and where its blocks are.
pub fn sound(input: &mut Input) -> Option<(Vec<SoundTrack>, MatroskaMap)> {
    let (_, segment) = segment(input)?;
    let h = header(input, segment);
    let scale = number(&h.info, 0x2A_D7B1).filter(|s| *s > 0).unwrap_or(1_000_000);
    let tracks = elements(&h.tracks).filter(|e| e.0 == 0xAE && number(e.1, 0x83) == Some(2)).map(|e| sound_of(e.1));
    let first_cluster = if h.first_cluster.is_some() { h.cluster_at } else { segment.end };
    let map = MatroskaMap { segment: segment.body, end: segment.end, first_cluster, cues: h.cues, scale };
    Some((tracks.collect(), map))
}

fn sound_of(track: &[u8]) -> SoundTrack {
    let told = audio_of(track);
    let coding = match told.mime_type.as_deref() {
        Some("audio/ac3" | "audio/eac3") => Some(Coding::Ac3),
        Some("audio/vnd.dts" | "audio/vnd.dts.hd" | DTS_EXPRESS) => Some(Coding::Dts),
        Some("audio/mp4a-latm") => Some(Coding::Aac),
        Some("audio/mpeg" | "audio/mpeg-L1" | "audio/mpeg-L2") => Some(Coding::Mpeg),
        Some("audio/true-hd") => Some(Coding::TrueHd),
        _ => None,
    };
    let prefix = left_out(track);
    let config = find(track, 0x63A2).filter(|_| coding == Some(Coding::Aac)).unwrap_or_default().to_vec();
    SoundTrack {
        id: number(track, 0xD7).unwrap_or(0),
        coding: coding.filter(|c| prefix.is_some() && (*c != Coding::Aac || !config.is_empty())),
        prefix: prefix.unwrap_or_default().to_vec(),
        config,
        frame_us: number(track, 0x23_E383).filter(|ns| *ns < 10_000_000_000).map(|ns| ns as f64 / 1000.0),
        track: told,
    }
}

/// What was left out of the start of each of a track's frames (older mkvmerges leave out what AC-3's and DTS's frames
/// all start with); none where they are compressed or encrypted otherwise.
fn left_out(track: &[u8]) -> Option<&[u8]> {
    let mut encodings = elements(find(track, 0x6D80).unwrap_or(&[])).filter(|e| e.0 == 0x6240).map(|e| e.1);
    let Some(encoding) = encodings.next() else { return Some(&[]) };
    // (compression 3: their start left out; scope 1: the frames, not only the track's configuration)
    let compression = find(encoding, 0x5034).filter(|c| number(c, 0x4254) == Some(3))?;
    let frames = number(encoding, 0x5032).unwrap_or(1) & 1 == 1;
    let alone = encodings.next().is_none() && number(encoding, 0x5033).unwrap_or(0) == 0;
    (frames && alone).then(|| find(compression, 0x4255).unwrap_or(&[])).filter(|p| p.len() <= 64)
}

pub(crate) fn subtitles_of(track: &[u8]) -> ProbedSubtitleTrack {
    let id = find(track, 0x86).and_then(text).unwrap_or_default();
    let mime = match id.as_str() {
        "S_TEXT/UTF8" | "S_TEXT/ASCII" => Some("application/x-subrip"),
        "S_TEXT/ASS" | "S_TEXT/SSA" | "S_ASS" | "S_SSA" => Some("text/x-ssa"),
        "S_TEXT/WEBVTT" | "D_WEBVTT/SUBTITLES" | "D_WEBVTT/CAPTIONS" => Some("text/vtt"),
        "S_HDMV/PGS" => Some("application/pgs"),
        "S_VOBSUB" => Some("application/vobsub"),
        "S_DVBSUB" => Some("application/dvbsubs"),
        _ => None,
    };
    ProbedSubtitleTrack {
        mime_type: mime.map(Into::into),
        language: language(track),
        label: find(track, 0x536E).and_then(text),
        is_default: number(track, 0x88) != Some(0),
    }
}
