//! MP4 and QuickTime files: their boxes walked, only the small ones read (a long film's sample tables are megabytes
//! of its `moov`: passed over).

use super::codec::{self, AudioShape, Codes, VideoConfig};
use super::input::{Input, Mp4Box};
use super::language::{bcp47, mp4_language};
use super::{FoundVideo, ProbeOutcome, ProbedAudioTrack, ProbedSubtitleTrack, Samples, finish_video, millis, text};
use crate::MediaProbe;
use crate::mp4::esds_codec;
use crate::sound::{DTS_EXPRESS, SoundTrack};
use kompoz_graphics::video::container::{be32, be64, boxes, child};
use kompoz_graphics::video::dynamic::SampleCodec;
use kompoz_graphics::video::{DolbyVisionConfig, HdrMetadata, LogCurve};

/// The most of the metadata boxes looked into for a camera's log.
const MAX_METADATA: usize = 512 * 1024;
/// The largest table of sample sizes added up for a track's bitrate.
const MAX_SIZES: u64 = 256 * 1024;
/// More tracks than any file has.
const MAX_TRACKS: usize = 1024;

#[derive(Default)]
struct Track {
    id: u32,
    enabled: bool,
    rotation: i32,
    handler: [u8; 4],
    timescale: u32,
    duration: u64,
    language: Option<String>,
    label: Option<String>,
    /// Its first sample description: the entry's kind and body.
    entry: Option<([u8; 4], Vec<u8>)>,
    sample_count: u32,
    /// Its samples' bytes in all, where they were added up.
    bytes: Option<u64>,
    first_sizes: Vec<u32>,
    first_offset: Option<u64>,
    first_chunk: u32,
    chapters: Vec<u32>,
}

/// What a fragment says of a track.
struct Run {
    track: u32,
    /// When its first sample is decoded, if it says.
    start: Option<u64>,
    duration: u64,
    samples: Samples,
    count: u32,
}

/// A fragmented file's defaults for a track (`trex`).
struct Defaults {
    track: u32,
    duration: u32,
    size: u32,
}

#[derive(Default)]
struct Movie {
    timescale: u32,
    duration: u64,
    fragments_duration: u64,
    fragmented: bool,
    defaults: Vec<Defaults>,
    tracks: Vec<Track>,
    metadata: Vec<u8>,
    /// Its `moov` is compressed (old QuickTime files): not read here.
    compressed: bool,
}

impl Movie {
    fn keep_metadata(&mut self, body: &[u8]) {
        let room = MAX_METADATA.saturating_sub(self.metadata.len());
        self.metadata.extend_from_slice(&body[..body.len().min(room)]);
        self.metadata.push(0);
    }

    fn moov(&mut self, input: &mut Input, moov: Mp4Box) {
        let mut at = moov.body;
        while let Some(b) = input.mp4_box(at, moov.end) {
            match &b.kind {
                b"mvhd" => {
                    let d = input.read(b.body, 32);
                    (self.timescale, self.duration) = clock(&d).unwrap_or_default();
                }
                b"mvex" => {
                    self.fragmented = true;
                    let d = input.read(b.body, b.size());
                    for (kind, body) in boxes(&d) {
                        match &kind {
                            b"mehd" => self.fragments_duration = versioned(body, 4, 4).unwrap_or(0),
                            b"trex" => self.defaults.push(Defaults {
                                track: be32(body, 4).unwrap_or(0),
                                duration: be32(body, 12).unwrap_or(0),
                                size: be32(body, 16).unwrap_or(0),
                            }),
                            _ => {}
                        }
                    }
                }
                b"cmov" => self.compressed = true,
                b"trak" if self.tracks.len() < MAX_TRACKS => {
                    let mut track = Track { first_chunk: 1, ..Track::default() };
                    self.track(input, b, &mut track, 0);
                    self.tracks.push(track);
                }
                b"udta" | b"meta" | b"uuid" | b"XMP_" => {
                    let d = input.read(b.body, b.size().min(MAX_METADATA as u64 / 2));
                    self.keep_metadata(&d);
                }
                _ => {}
            }
            at = b.end;
        }
    }

    fn track(&mut self, input: &mut Input, parent: Mp4Box, t: &mut Track, depth: u32) {
        let mut at = parent.body;
        while let Some(b) = input.mp4_box(at, parent.end) {
            at = b.end;
            match &b.kind {
                b"mdia" | b"minf" | b"stbl" | b"tref" if depth < 5 => self.track(input, b, t, depth + 1),
                b"tkhd" => {
                    let d = input.read(b.body, 104);
                    let v1 = d.first() == Some(&1);
                    t.enabled = d.get(3).is_some_and(|f| f & 1 != 0);
                    t.id = be32(&d, if v1 { 20 } else { 12 }).unwrap_or(0);
                    t.rotation = rotation(d.get(if v1 { 52 } else { 40 }..).unwrap_or(&[]));
                }
                b"mdhd" => {
                    let d = input.read(b.body, 40);
                    (t.timescale, t.duration) = clock(&d).unwrap_or_default();
                    let at = if d.first() == Some(&1) { 32 } else { 20 };
                    let code = d.get(at..at + 2).map(|c| u16::from_be_bytes([c[0], c[1]]));
                    t.language = t.language.take().or(code.and_then(mp4_language));
                }
                // (a language in BCP 47's own form)
                b"elng" => {
                    let d = input.read(b.body, b.size().min(64));
                    t.language = d.get(4..).and_then(text).and_then(|l| bcp47(&l)).or(t.language.take());
                }
                // (a QuickTime file's `minf` has one too: its data handler's)
                b"hdlr" if t.handler == [0; 4] => {
                    let d = input.read(b.body, 12);
                    t.handler = d.get(8..12).and_then(|h| h.try_into().ok()).unwrap_or_default();
                }
                b"chap" => {
                    let d = input.read(b.body, b.size().min(256));
                    t.chapters = (0..d.len() / 4).filter_map(|i| be32(&d, i * 4)).collect();
                }
                b"stsd" => {
                    let d = input.read(b.body, b.size());
                    t.entry = d.get(8..).and_then(|e| boxes(e).next()).map(|(kind, body)| (kind, body.to_vec()));
                }
                b"stsz" => {
                    // (a table too long to add up: its first sizes)
                    let whole = b.size() <= MAX_SIZES;
                    let d = input.read(b.body, if whole { b.size() } else { 32 });
                    let fixed = be32(&d, 4).unwrap_or(0);
                    t.sample_count = be32(&d, 8).unwrap_or(0);
                    if fixed != 0 {
                        t.bytes = Some(u64::from(fixed) * u64::from(t.sample_count));
                        t.first_sizes = vec![fixed; t.sample_count.min(3) as usize];
                    } else {
                        let count = (d.len().saturating_sub(12) / 4).min(t.sample_count as usize);
                        let sizes = (0..count).filter_map(|i| be32(&d, 12 + i * 4));
                        t.first_sizes = sizes.clone().take(3).collect();
                        // (a table cut short says nothing of the rest)
                        t.bytes = (whole && count == t.sample_count as usize).then(|| sizes.map(u64::from).sum());
                    }
                }
                b"stz2" => t.sample_count = be32(&input.read(b.body, 12), 8).unwrap_or(0),
                b"stsc" => t.first_chunk = be32(&input.read(b.body, 16), 12).unwrap_or(1),
                b"stco" => t.first_offset = be32(&input.read(b.body, 12), 8).map(u64::from),
                b"co64" => t.first_offset = be64(&input.read(b.body, 16), 8),
                b"udta" | b"meta" | b"uuid" | b"XMP_" => {
                    let d = input.read(b.body, b.size().min(MAX_METADATA as u64 / 4));
                    if &b.kind == b"udta" {
                        t.label = child(&d, b"name").and_then(text);
                    }
                    self.keep_metadata(&d);
                }
                _ => {}
            }
        }
    }

    /// The runs of a fragment.
    fn fragment(&self, input: &mut Input, moof: Mp4Box) -> Vec<Run> {
        let d = input.read(moof.body, moof.size());
        let mut runs = Vec::new();
        for (_, traf) in boxes(&d).filter(|(k, _)| k == b"traf") {
            let Some(head) = child(traf, b"tfhd") else { continue };
            let (Some(flags), Some(track)) = (be32(head, 0), be32(head, 4)) else { continue };
            let defaults = self.defaults.iter().find(|d| d.track == track);
            let mut at = 8;
            let mut base = moof.at;
            if flags & 1 != 0 {
                base = be64(head, at).unwrap_or(base);
                at += 8;
            }
            if flags & 2 != 0 {
                at += 4;
            }
            let mut field = |flag: u32, default: u32| {
                if flags & flag == 0 {
                    return default;
                }
                at += 4;
                be32(head, at - 4).unwrap_or(default)
            };
            let duration = field(8, defaults.map_or(0, |d| d.duration));
            let size = field(0x10, defaults.map_or(0, |d| d.size));
            let start = child(traf, b"tfdt").and_then(|t| versioned(t, 4, 4));
            let mut run = Run { track, start, duration: 0, samples: Samples::new(), count: 0 };
            for (_, trun) in boxes(traf).filter(|(k, _)| k == b"trun") {
                let (Some(flags), Some(count)) = (be32(trun, 0), be32(trun, 4)) else { continue };
                let mut at = 8;
                let mut offset = base;
                if flags & 1 != 0 {
                    offset = base.saturating_add_signed(i64::from(be32(trun, at).unwrap_or(0) as i32));
                    at += 4;
                }
                if flags & 4 != 0 {
                    at += 4;
                }
                let stride = [0x100, 0x200, 0x400, 0x800].iter().filter(|f| flags & **f != 0).count() * 4;
                run.count = run.count.saturating_add(count);
                if flags & 0x100 == 0 {
                    run.duration = run.duration.saturating_add(u64::from(count) * u64::from(duration));
                }
                // (samples with nothing of their own: all the same)
                let each = count.min(trun.len().checked_div(stride).map_or(3, |n| n as u32));
                for _ in 0..each {
                    if flags & 0x100 != 0 {
                        run.duration = run.duration.saturating_add(be32(trun, at).unwrap_or(0).into());
                    }
                    let own = if flags & 0x100 != 0 { at + 4 } else { at };
                    let size = if flags & 0x200 != 0 { be32(trun, own).unwrap_or(0) } else { size };
                    if run.samples.len() < 3 && size > 0 {
                        run.samples.push((offset, size));
                    }
                    offset = offset.saturating_add(size.into());
                    at += stride;
                }
            }
            runs.push(run);
        }
        runs
    }

    /// How long a fragmented file lasts, in ms: as its header says, as its index does, else from its last fragments
    /// (found through the index at its end, or by walking it where that costs nothing).
    fn fragments_ms(
        &self,
        input: &mut Input,
        first: Option<Mp4Box>,
        first_runs: &[Run],
        sidx: Option<Mp4Box>,
    ) -> Option<i64> {
        let said = millis(self.duration, self.timescale).filter(|ms| *ms > 0);
        if self.fragments_duration > 0 {
            return millis(self.fragments_duration, self.timescale);
        }
        let in_moov = self.tracks.iter().any(|t| t.sample_count > 0);
        if said.is_some() && !in_moov {
            return said;
        }
        let Some(first) = first else { return said };
        let indexed = sidx.and_then(|b| whole_sidx(input, b)).filter(|_| !in_moov);
        if indexed.is_some() {
            return indexed;
        }
        let from = match last_indexed_fragment(input).filter(|at| *at >= first.at) {
            Some(at) => at,
            None if input.may_walk() => first.at,
            None => return said,
        };
        // Each track's end, from its fragments' own times (or added up where they have none).
        let mut ends: Vec<(u32, u64)> = Vec::new();
        let mut at = from;
        while let Some(b) = input.mp4_box(at, input.len()) {
            if &b.kind == b"moof" {
                for run in self.fragment(input, b) {
                    if !self.tracks.iter().any(|t| t.id == run.track) {
                        continue;
                    }
                    let i = ends.iter().position(|e| e.0 == run.track).unwrap_or_else(|| {
                        ends.push((run.track, 0));
                        ends.len() - 1
                    });
                    ends[i].1 = ends[i].1.max(run.start.unwrap_or(ends[i].1).saturating_add(run.duration));
                }
            }
            at = b.end;
        }
        // (not a part of it: a budget spent on the way)
        if input.spent() {
            return said;
        }
        let lasts = ends.iter().filter_map(|(id, end)| {
            let track = self.tracks.iter().find(|t| t.id == *id)?;
            let start = if in_moov { None } else { first_runs.iter().find(|r| r.track == *id).and_then(|r| r.start) };
            millis(end.saturating_sub(start.unwrap_or(0)), track.timescale)
        });
        lasts.chain(said).max()
    }
}

/// An `mvhd`'s or `mdhd`'s timescale and duration (0: unknown).
fn clock(d: &[u8]) -> Option<(u32, u64)> {
    if d.first() == Some(&1) {
        let duration = be64(d, 24)?;
        return Some((be32(d, 20)?, if duration == u64::MAX { 0 } else { duration }));
    }
    let duration = be32(d, 16)?;
    Some((be32(d, 12)?, if duration == u32::MAX { 0 } else { duration.into() }))
}

/// A value of a full box: 32 bits at `v0` in its version 0, 64 at `v1` in its version 1.
fn versioned(body: &[u8], v0: usize, v1: usize) -> Option<u64> {
    if body.first() == Some(&1) { be64(body, v1) } else { be32(body, v0).map(u64::from) }
}

/// A `tkhd`'s matrix as the quarter turns, clockwise, its picture is shown with (a mirrored one: mirrored first).
pub(crate) fn rotation(matrix: &[u8]) -> i32 {
    let (Some(c), Some(d)) = (be32(matrix, 12), be32(matrix, 16)) else { return 0 };
    let degrees = f64::atan2(-f64::from(c as i32), f64::from(d as i32)).to_degrees();
    ((degrees / 90.0).round() as i32 * 90).rem_euclid(360)
}

/// How long the file an index (`sidx`) covers lasts, if it covers all of it (not only a segment).
fn whole_sidx(input: &mut Input, b: Mp4Box) -> Option<i64> {
    let d = input.read(b.body, b.size());
    let timescale = be32(&d, 8)?;
    let (offset, at) = if d.first() == Some(&1) { (be64(&d, 20)?, 28) } else { (be32(&d, 16)?.into(), 20) };
    let count = u16::from_be_bytes([*d.get(at + 2)?, *d.get(at + 3)?]) as usize;
    let (mut end, mut duration) = (b.end.saturating_add(offset), 0u64);
    for i in 0..count {
        end = end.saturating_add(u64::from(be32(&d, at + 4 + i * 12)? & 0x7fff_ffff));
        duration += u64::from(be32(&d, at + 8 + i * 12)?);
    }
    let whole = end >= input.len()
        || input.mp4_box(end, input.len()).is_some_and(|b| matches!(&b.kind, b"mfra" | b"free" | b"skip"));
    if whole { millis(duration, timescale).filter(|ms| *ms > 0) } else { None }
}

/// Where the last fragment the index at the file's end (`mfra`) names starts.
fn last_indexed_fragment(input: &mut Input) -> Option<u64> {
    let len = input.len();
    let end = input.read(len.checked_sub(16)?, 16);
    if end.get(4..8)? != b"mfro" {
        return None;
    }
    let mfra = input.mp4_box(len.checked_sub(be32(&end, 12)?.into())?, len).filter(|b| &b.kind == b"mfra")?;
    let d = input.read(mfra.body, mfra.size());
    let mut last = None;
    for (_, t) in boxes(&d).filter(|(k, _)| k == b"tfra") {
        let (Some(lengths), Some(count)) = (be32(t, 8), be32(t, 12)) else { continue };
        let wide = t.first() == Some(&1);
        let numbers = (lengths >> 4 & 3) + (lengths >> 2 & 3) + (lengths & 3) + 3;
        let stride = if wide { 16 } else { 8 } + numbers as usize;
        let Some(at) = (count as usize).checked_sub(1).and_then(|i| i.checked_mul(stride)) else { continue };
        let Some(at) = at.checked_add(16) else { continue };
        let offset = if wide { be64(t, at.saturating_add(8)) } else { be32(t, at.saturating_add(4)).map(u64::from) };
        last = last.max(offset);
    }
    last
}

/// Looks into an MP4 or QuickTime file.
pub fn read(input: &mut Input) -> ProbeOutcome {
    let mut movie = Movie::default();
    let mut brand = None;
    let (mut seen, mut first_fragment, mut sidx) = (false, None, None);
    let mut at = 0;
    // (as many as any file has before its first fragment)
    for _ in 0..1024 {
        let Some(b) = input.mp4_box(at, input.len()) else { break };
        match &b.kind {
            b"ftyp" => brand = input.read(b.body, 4).try_into().ok(),
            b"moov" if !seen => {
                seen = true;
                movie.moov(input, b);
            }
            b"meta" | b"uuid" | b"udta" | b"XMP_" => {
                let d = input.read(b.body, b.size().min(MAX_METADATA as u64 / 2));
                movie.keep_metadata(&d);
            }
            b"sidx" if sidx.is_none() => sidx = Some(b),
            b"moof" => {
                first_fragment = Some(b);
                break;
            }
            _ => {}
        }
        at = b.end;
    }
    if movie.compressed {
        return ProbeOutcome::Unknown;
    }
    let runs = first_fragment.map(|b| movie.fragment(input, b)).unwrap_or_default();
    let duration_ms = if movie.fragmented {
        movie.fragments_ms(input, first_fragment, &runs, sidx)
    } else {
        let longest = movie.tracks.iter().filter_map(|t| millis(t.duration, t.timescale)).max();
        millis(movie.duration, movie.timescale).filter(|ms| *ms > 0).or(longest)
    };
    let chapters: Vec<u32> = movie.tracks.iter().flat_map(|t| t.chapters.iter().copied()).collect();
    // (a still picture kept as a track is a cover, where there is a video)
    let videos = || movie.tracks.iter().filter(|t| &t.handler == b"vide" && t.entry.is_some());
    let still = |t: &Track| t.entry.as_ref().is_some_and(|e| matches!(&e.0, b"jpeg" | b"png "));
    let video = videos().filter(|t| !still(t)).find(|t| t.enabled).or_else(|| videos().find(|t| !still(t)));
    let video = video.or_else(|| videos().next()).map(|t| {
        let found = video_of(t, &runs, LogCurve::detect(&movie.metadata));
        finish_video(input, found)
    });
    let audio_tracks: Vec<ProbedAudioTrack> =
        movie.tracks.iter().filter(|t| &t.handler == b"soun").filter_map(audio_of).collect();
    let subtitle_tracks: Vec<ProbedSubtitleTrack> =
        movie.tracks.iter().filter(|t| !chapters.contains(&t.id)).filter_map(subtitles_of).collect();
    if video.is_none() && audio_tracks.is_empty() && subtitle_tracks.is_empty() {
        return ProbeOutcome::Unreadable;
    }
    let mime = match (brand.as_ref(), video.is_some()) {
        (None | Some(b"qt  "), _) => "video/quicktime",
        (Some([b'3', b'g', ..]), true) => "video/3gpp",
        (Some([b'3', b'g', ..]), false) => "audio/3gpp",
        (_, true) => "video/mp4",
        _ => "audio/mp4",
    };
    ProbeOutcome::Known(MediaProbe {
        duration_ms: duration_ms.filter(|ms| *ms > 0),
        mime_type: Some(mime.into()),
        video,
        audio_tracks,
        subtitle_tracks,
    })
}

/// A sample entry's kind (an encrypted one's original).
fn original(kind: [u8; 4], children: &[u8]) -> [u8; 4] {
    if !matches!(&kind, b"encv" | b"enca" | b"enct") {
        return kind;
    }
    let format = child(children, b"sinf").and_then(|s| child(s, b"frma"));
    format.and_then(|f| f.get(..4)?.try_into().ok()).unwrap_or(kind)
}

fn video_of(t: &Track, runs: &[Run], log: Option<LogCurve>) -> FoundVideo {
    let (kind, entry) = t.entry.as_ref().map_or((*b"    ", &[][..]), |(k, b)| (*k, b));
    let size = |at: usize| entry.get(at..at + 2).map_or(0, |v| i32::from(u16::from_be_bytes([v[0], v[1]])));
    // (a visual sample entry's 78 bytes, then its boxes)
    let children = entry.get(78..).unwrap_or(&[]);
    let encrypted = kind[..3] == *b"enc";
    let kind = original(kind, children);
    let name = String::from_utf8_lossy(&kind).into_owned();
    let record = |k: &[u8; 4]| child(children, k);
    let dolby_vision = [b"dvcC", b"dvvC", b"dvwC"].iter().find_map(|k| record(k)).and_then(DolbyVisionConfig::parse);
    let (mut mime, mut codec, mut config) = (None, None, VideoConfig { length_size: 4, ..VideoConfig::default() });
    match &kind {
        b"avc1" | b"avc2" | b"avc3" | b"avc4" | b"dva1" | b"dvav" => {
            (mime, codec) = (Some("video/avc"), Some(SampleCodec::H264));
            config = codec::avc(&name, record(b"avcC").unwrap_or(&[]));
        }
        b"hvc1" | b"hev1" | b"dvh1" | b"dvhe" => {
            (mime, codec) = (Some("video/hevc"), Some(SampleCodec::Hevc));
            config = codec::hevc(&name, record(b"hvcC").unwrap_or(&[]));
        }
        b"av01" | b"dav1" => {
            (mime, codec) = (Some("video/av01"), Some(SampleCodec::Av1));
            config = codec::av1(record(b"av1C").unwrap_or(&[]));
        }
        b"vp09" | b"vp08" => {
            mime = Some(if &kind == b"vp09" { "video/x-vnd.on2.vp9" } else { "video/x-vnd.on2.vp8" });
            config = codec::vpc(&name, record(b"vpcC").and_then(|r| r.get(4..)).unwrap_or(&[]));
        }
        b"mp4v" => {
            let esds = record(b"esds").and_then(|e| e.get(4..)).unwrap_or(&[]);
            let (object, private) = esds_codec(esds);
            mime = Some(match object {
                Some(0x60..=0x65) => "video/mpeg2",
                Some(0x6a) => "video/mpeg",
                Some(0x6c) => "video/mjpeg",
                _ => "video/mp4v-es",
            });
            config.bit_depth = Some(8);
            // (the visual object sequence's profile and level)
            if let Some(&[0, 0, 1, 0xb0, profile, ..]) = private {
                config.codecs = Some(format!("mp4v.20.{profile}"));
            }
        }
        b"s263" | b"h263" | b"H263" => (mime, config.bit_depth) = (Some("video/3gpp"), Some(8)),
        b"jpeg" | b"mjpa" | b"mjpb" | b"MJPG" => (mime, config.bit_depth) = (Some("video/mjpeg"), Some(8)),
        b"apch" | b"apcn" | b"apcs" | b"apco" => (mime, config.bit_depth) = (Some("video/prores"), Some(10)),
        b"ap4h" | b"ap4x" => (mime, config.bit_depth) = (Some("video/prores"), Some(12)),
        b"apv1" => mime = Some("video/apv"),
        b"vvc1" | b"vvi1" => mime = Some("video/vvc"),
        _ => {}
    }
    let mut codes = Codes::default();
    for (_, colr) in boxes(children).filter(|(k, _)| k == b"colr") {
        let code = |at: usize| colr.get(at..at + 2).map_or(2, |v| u32::from(u16::from_be_bytes([v[0], v[1]])));
        match colr.get(..4) {
            Some(b"nclx") => codes = Codes::new(code(4), code(6), code(8), colr.get(10).map(|f| f & 0x80 != 0)),
            Some(b"nclc") => codes = Codes::new(code(4), code(6), code(8), None),
            _ => {}
        }
    }
    let aspect = record(b"pasp").and_then(|p| Some((be32(p, 0)?, be32(p, 4)?))).filter(|(w, h)| *w > 0 && *h > 0);
    let run = runs.iter().find(|r| r.track == t.id);
    let ticks = u64::from(t.timescale);
    let mut frame_rate = codec::rate(u64::from(t.sample_count).saturating_mul(ticks), t.duration);
    let mut samples: Samples = Vec::new();
    if let Some(mut offset) = t.first_offset {
        for &size in t.first_sizes.iter().take(t.first_chunk as usize) {
            samples.push((offset, size));
            offset = offset.saturating_add(size.into());
        }
    }
    if t.sample_count == 0
        && let Some(run) = run
    {
        frame_rate = codec::rate(u64::from(run.count).saturating_mul(ticks), run.duration);
        samples.clone_from(&run.samples);
    }
    let average = record(b"btrt").and_then(|b| be32(b, 8)).filter(|b| *b > 0).map(i64::from);
    let added_up = t.bytes.filter(|b| *b > 0 && t.duration > 0 && t.timescale > 0);
    let added_up = added_up.map(|b| (u128::from(b) * 8 * u128::from(t.timescale) / u128::from(t.duration)) as i64);
    FoundVideo {
        mime: mime.map(Into::into),
        codec,
        config,
        width: size(24),
        height: size(26),
        rotation: t.rotation,
        pixel_aspect: aspect.map(|(w, h)| f64::from(w) / f64::from(h)),
        frame_rate,
        bitrate: added_up.or(average),
        codes,
        hdr: hdr_metadata(children),
        dolby_vision,
        dolby_vision_entry: (kind[..2] == *b"dv" || &kind == b"dav1").then_some(name),
        log,
        samples: if encrypted { Vec::new() } else { samples },
        hdr10plus: false,
    }
}

/// The mastering display (`mdcv`, WebM's `SmDm`) and the content's light levels (`clli`, `CoLL`).
pub(crate) fn hdr_metadata(children: &[u8]) -> Option<HdrMetadata> {
    let mut hdr = HdrMetadata::default();
    let mut found = false;
    let be16 = |b: &[u8], at: usize| b.get(at..at + 2).map(|v| f32::from(u16::from_be_bytes([v[0], v[1]])));
    for (kind, body) in boxes(children) {
        // (a green, blue, red order in steps of 0.00002 and 0.0001 cd/m²; WebM's red first, in 16.16-like fractions)
        let (body, order, step, peak, black) = match &kind {
            b"mdcv" => (body, [1, 2, 0], 50_000.0, 10_000.0, 10_000.0),
            b"SmDm" => (body.get(4..).unwrap_or(&[]), [0, 1, 2], 65_536.0, 256.0, 16_384.0),
            b"clli" | b"CoLL" => {
                let body = if &kind == b"CoLL" { body.get(4..).unwrap_or(&[]) } else { body };
                if let (Some(content), Some(average)) = (be16(body, 0), be16(body, 2)) {
                    hdr.max_content_light_level = content;
                    hdr.max_frame_average_light_level = average;
                    found = true;
                }
                continue;
            }
            _ => continue,
        };
        let xy = |i: usize| Some((be16(body, i * 4)? / step, be16(body, i * 4 + 2)? / step));
        let (Some(a), Some(b), Some(c), Some(white)) = (xy(0), xy(1), xy(2), xy(3)) else { continue };
        let (Some(max), Some(min)) = (be32(body, 16), be32(body, 20)) else { continue };
        for (slot, value) in order.into_iter().zip([a, b, c]) {
            *[&mut hdr.red, &mut hdr.green, &mut hdr.blue][slot] = value;
        }
        hdr.white = white;
        hdr.max_mastering_luminance = max as f32 / peak;
        hdr.min_mastering_luminance = min as f32 / black;
        found = true;
    }
    found.then_some(hdr)
}

/// An MP4 file's sound tracks (its `moov`'s; none without one).
pub fn sound(input: &mut Input) -> Option<Vec<SoundTrack>> {
    let mut at = 0;
    for _ in 0..1024 {
        let b = input.mp4_box(at, input.len())?;
        if &b.kind == b"moov" {
            let mut movie = Movie::default();
            movie.moov(input, b);
            let sounds = movie.tracks.iter().filter(|t| &t.handler == b"soun");
            let track = |t: &Track| Some(SoundTrack { id: t.id.into(), track: audio_of(t)?, ..SoundTrack::default() });
            return Some(sounds.filter_map(track).collect());
        }
        at = b.end;
    }
    None
}

fn audio_of(t: &Track) -> Option<ProbedAudioTrack> {
    let (kind, entry) = t.entry.as_ref()?;
    let be16 = |at: usize| entry.get(at..at + 2).map_or(0, |v| i32::from(u16::from_be_bytes([v[0], v[1]])));
    // (QuickTime's versions 1 and 2 have 16 and 36 bytes more, where a first box doesn't follow at once)
    let skip = match be16(8) {
        1 if entry.get(32..36).is_none_or(|k| !k.iter().all(u8::is_ascii_alphanumeric)) => 44,
        2 => 64,
        _ => 28,
    };
    let children = entry.get(skip..).unwrap_or(&[]);
    let (mut channels, mut rate) = (be16(16), be32(entry, 24).map_or(0, |r| (r >> 16) as i32));
    if skip == 64 {
        rate = be64(entry, 32).map_or(0, |r| f64::from_bits(r) as i32);
        channels = be32(entry, 40).and_then(|c| i32::try_from(c).ok()).unwrap_or(0);
    }
    // (QuickTime keeps the codec's records in a `wave`)
    let record = |k: &[u8; 4]| child(children, k).or_else(|| child(child(children, b"wave")?, k));
    let full = |k: &[u8; 4]| record(k).and_then(|r| r.get(4..)).unwrap_or(&[]);
    let (mime, shape): (&str, AudioShape) = match &original(*kind, children) {
        b"mp4a" => match esds_codec(full(b"esds")) {
            (Some(0x69 | 0x6b), _) => ("audio/mpeg", (None, None)),
            (Some(0xa5), _) => ("audio/ac3", (None, None)),
            (Some(0xa6), _) => ("audio/eac3", (None, None)),
            (Some(0xa9), _) => ("audio/vnd.dts", (None, None)),
            (Some(0xaa | 0xab), _) => ("audio/vnd.dts.hd", (None, None)),
            (Some(0xac), _) => (DTS_EXPRESS, (None, None)),
            (Some(0xad), _) => ("audio/opus", (None, None)),
            (Some(0xdd), _) => ("audio/vorbis", (None, None)),
            (_, config) => ("audio/mp4a-latm", codec::aac(config.unwrap_or(&[]))),
        },
        b".mp3" | b"ms\0\x55" => ("audio/mpeg", (None, None)),
        b"Opus" => ("audio/opus", (record(b"dOps").and_then(|o| o.get(1)).map(|c| i32::from(*c)), Some(48_000))),
        b"fLaC" => ("audio/flac", codec::flac(full(b"dfLa"))),
        b"alac" => ("audio/alac", codec::alac(full(b"alac"))),
        b"ac-3" => ("audio/ac3", codec::ac3(record(b"dac3").unwrap_or(&[]))),
        b"ec-3" => ("audio/eac3", codec::eac3(record(b"dec3").unwrap_or(&[]))),
        b"ac-4" => ("audio/ac4", (None, None)),
        b"dtsc" => ("audio/vnd.dts", (None, None)),
        b"dtsh" | b"dtsl" => ("audio/vnd.dts.hd", (None, None)),
        b"dtse" => (DTS_EXPRESS, (None, None)),
        b"mlpa" => ("audio/true-hd", (None, None)),
        b"samr" => ("audio/3gpp", (Some(1), Some(8_000))),
        b"sawb" => ("audio/amr-wb", (Some(1), Some(16_000))),
        b"ulaw" => ("audio/g711-mlaw", (None, None)),
        b"alaw" => ("audio/g711-alaw", (None, None)),
        b"mha1" | b"mhm1" => ("audio/mpeg-h", (None, None)),
        b"lpcm" | b"sowt" | b"twos" | b"raw " | b"in24" | b"in32" | b"fl32" | b"fl64" | b"ipcm" | b"fpcm" => {
            ("audio/raw", (None, None))
        }
        _ => ("", (None, None)),
    };
    Some(ProbedAudioTrack {
        mime_type: Some(mime.to_string()).filter(|m| !m.is_empty()),
        channels: shape.0.or(Some(channels).filter(|c| *c > 0)),
        sample_rate: shape.1.or(Some(rate).filter(|r| *r > 0)),
        language: t.language.clone(),
        label: t.label.clone(),
        is_default: t.enabled,
    })
}

fn subtitles_of(t: &Track) -> Option<ProbedSubtitleTrack> {
    if !matches!(&t.handler, b"sbtl" | b"subt" | b"text" | b"clcp" | b"subp") {
        return None;
    }
    let (kind, entry) = t.entry.as_ref()?;
    let mime = match &original(*kind, entry.get(8..).unwrap_or(&[])) {
        b"tx3g" | b"text" => Some("text/3gpp-tt"),
        b"wvtt" => Some("text/vtt"),
        b"stpp" | b"dfxp" => Some("application/ttml+xml"),
        b"c608" => Some("application/cea-608"),
        b"c708" => Some("application/cea-708"),
        b"mp4s" => Some("application/vobsub"),
        _ => None,
    };
    Some(ProbedSubtitleTrack {
        mime_type: mime.map(Into::into),
        language: t.language.clone(),
        label: t.label.clone(),
        is_default: t.enabled,
    })
}
