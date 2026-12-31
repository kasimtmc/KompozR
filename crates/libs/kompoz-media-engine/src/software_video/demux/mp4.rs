//! MP4 and QuickTime (ISO/IEC 14496-12): the `moov`'s tracks, the video track's sample tables (or, for a
//! fragmented file, its fragments' runs) read into one table of samples — place, size, time, whether a sync sample —
//! so that a seek goes straight to the sync sample before its target. AV1 (`av01`, its `av1C`), VP9 (`vp09`) and
//! VP8 (`vp08`) are KompozR's; the others are listed.

use super::{
    Container, Demuxed, DemuxedTrack, KeyIndex, Reader, SoundStream, Source, VideoStream, h273, reduced, ticks_us,
};
use crate::probe::mp4::{hdr_metadata, rotation};
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::{PcmFormat, SoundCodec};
use crate::software_video::{CodedFrame, StreamHints, VideoCodec};
use crate::types::TrackType;
use kompoz_video::container::{be32, be64, boxes, child};

/// The most samples a table holds (a day at 60 frames a second).
const MAX_SAMPLES: usize = 5_184_000;
/// The largest `moov` or `moof` read.
const MAX_BOX: u64 = 64 << 20;

/// A box at the file's top level: its kind, where its body starts, where it ends.
fn top_box(source: &mut Source, at: u64) -> Option<([u8; 4], u64, u64)> {
    let h = source.read(at, 16);
    if h.len() < 8 {
        return None;
    }
    let size = u64::from(be32(&h, 0)?);
    let kind: [u8; 4] = h[4..8].try_into().ok()?;
    let (body, end) = match size {
        0 => (at + 8, source.len),
        1 => (at + 16, at.checked_add(be64(&h, 8)?)?),
        _ => (at + 8, at.checked_add(size)?),
    };
    (end > at && body <= end).then_some((kind, body, end))
}

fn full(body: &[u8]) -> (u8, &[u8]) {
    (body.first().copied().unwrap_or(0), body.get(4..).unwrap_or(&[]))
}

/// A sample of the video track.
#[derive(Clone, Copy, Debug)]
struct Sample {
    at: u64,
    size: u32,
    pts_us: i64,
    key: bool,
}

/// What a track's boxes say.
#[derive(Default)]
struct Track {
    id: u32,
    handler: [u8; 4],
    timescale: u32,
    language: Option<String>,
    entry: Option<([u8; 4], Vec<u8>)>,
    matrix: Vec<u8>,
    /// Ticks taken off every time (the edit list's start), and an empty edit's µs put before.
    media_start: i64,
    empty_us: i64,
    samples: Vec<Sample>,
}

pub(super) struct Mp4 {
    samples: Vec<Sample>,
    keys: KeyIndex,
    next: usize,
    /// (stage 20) A fragmented MP4 read as it arrives: its fragments read one by one as its samples are reached.
    live: Option<Live>,
}

/// (stage 20) The track a progressive fragmented MP4 is read for, and where its next top-level box starts: its
/// fragments' samples are added to `track.samples` (those given dropped, the last kept: a fragment without a
/// `tfdt` follows it) as `next` reaches their end.
struct Live {
    track: Track,
    defaults: [u32; 3],
    next_box: u64,
}

impl Mp4 {
    /// The file's video track's reader, or its sound track `sound`'s.
    pub(super) fn open(source: &mut Source, sound: Option<u64>) -> Option<(Mp4, Demuxed)> {
        let mut at = 0u64;
        let mut moov = None;
        let mut moofs = Vec::new();
        // (stage 20: a stream read as it arrives is read up to its first fragment, or its first `mdat` — a file whose
        // samples its `moov` lists, read on forward —; its `moov` must come first)
        let mut first_moof = None;
        for _ in 0..100_000 {
            let Some((kind, body, end)) = top_box(source, at) else { break };
            match &kind {
                b"moov" => moov = Some(source.read(body, (end - body).min(MAX_BOX))),
                b"moof" if source.progressive => {
                    first_moof = Some(at);
                    break;
                }
                b"moof" => moofs.push((at, body, end)),
                b"mdat" if source.progressive => break,
                _ => {}
            }
            if end >= source.len {
                break;
            }
            at = end;
        }
        let moov = moov?;
        let movie_scale =
            child(&moov, b"mvhd").map(full).and_then(|(v, b)| Some(if v == 1 { be32(b, 16)? } else { be32(b, 8)? }));
        let movie_duration = child(&moov, b"mvhd")
            .map(full)
            .and_then(|(v, b)| Some(if v == 1 { be64(b, 20)? } else { u64::from(be32(b, 12)?) }));
        let trex: Vec<(u32, [u32; 3])> = child(&moov, b"mvex")
            .map(|mvex| {
                boxes(mvex)
                    .filter(|(k, _)| k == b"trex")
                    .filter_map(|(_, b)| {
                        let (_, b) = full(b);
                        Some((be32(b, 0)?, [be32(b, 8)?, be32(b, 12)?, be32(b, 16)?]))
                    })
                    .collect()
            })
            .unwrap_or_default();
        // (a fragmented file's whole duration, where its `mvex` says it: `mehd`)
        let fragments_duration = child(&moov, b"mvex")
            .and_then(|mvex| child(mvex, b"mehd"))
            .map(full)
            .and_then(|(v, b)| if v == 1 { be64(b, 0) } else { be32(b, 0).map(u64::from) })
            .filter(|d| *d > 0);
        let known_duration = movie_duration.filter(|d| *d > 0 && *d != u64::from(u32::MAX)).or(fragments_duration);

        let mut tracks: Vec<Track> =
            boxes(&moov).filter(|(k, _)| k == b"trak").map(|(_, t)| track(t, movie_scale)).collect();
        let chosen = match sound {
            Some(id) => tracks.iter().position(|t| &t.handler == b"soun" && u64::from(t.id) == id),
            None => tracks
                .iter()
                .position(|t| &t.handler == b"vide" && entry_codec(t).is_some_and(VideoCodec::decodes))
                .or_else(|| tracks.iter().position(|t| &t.handler == b"vide")),
        };
        if let Some(i) = chosen
            && !moofs.is_empty()
        {
            let defaults = trex.iter().find(|(id, _)| *id == tracks[i].id).map_or([0; 3], |t| t.1);
            for (moof_at, body, end) in moofs {
                let moof = source.read(body, (end - body).min(MAX_BOX));
                fragment(&moof, moof_at, &mut tracks[i], defaults);
                if tracks[i].samples.len() >= MAX_SAMPLES {
                    break;
                }
            }
        }

        let mut listed = Vec::new();
        let mut video = None;
        let mut sounds = Vec::new();
        for (i, t) in tracks.iter().enumerate() {
            let fourcc = t.entry.as_ref().map(|e| String::from_utf8_lossy(&e.0).into_owned()).unwrap_or_default();
            let (kind, mime) = match &t.handler {
                b"vide" => (
                    TrackType::VIDEO,
                    entry_codec(t).map(|c| c.mime()).or_else(|| crate::codec_mime::of_codec(&fourcc)),
                ),
                b"soun" => {
                    let stream = sound_stream(t);
                    let mime = stream.codec.map(SoundCodec::mime).or_else(|| crate::codec_mime::of_codec(&fourcc));
                    sounds.push(stream);
                    (TrackType::AUDIO, mime)
                }
                b"text" | b"sbtl" | b"subt" => (TrackType::TEXT, crate::codec_mime::of_codec(&fourcc)),
                _ => continue,
            };
            let (w, h) = t.entry.as_ref().filter(|_| kind == TrackType::VIDEO).map_or((0, 0), |(_, e)| {
                let at = |o: usize| e.get(o..o + 2).map_or(0, |b| i32::from(u16::from_be_bytes([b[0], b[1]])));
                (at(24), at(26))
            });
            listed.push(DemuxedTrack {
                id: u64::from(t.id),
                kind,
                mime: mime.map(Into::into),
                language: t.language.clone(),
                label: None,
                width: w,
                height: h,
                default: true,
            });
            if Some(i) == chosen && kind == TrackType::VIDEO {
                let (_, entry) = t.entry.clone().unwrap_or_default();
                let children = entry.get(78..).unwrap_or(&[]);
                let codec = entry_codec(t);
                let config = match codec {
                    Some(VideoCodec::Av1) => child(children, b"av1C").unwrap_or(&[]).to_vec(),
                    _ => Vec::new(),
                };
                let mut hints = entry_hints(children, codec);
                hints.quarter_turns = rotation(&t.matrix) / 90;
                let step = t.samples.windows(2).map(|w| w[1].pts_us.abs_diff(w[0].pts_us)).filter(|d| *d > 0).min();
                video = Some(VideoStream {
                    id: u64::from(t.id),
                    codec,
                    config,
                    hints,
                    width: w,
                    height: h,
                    frame_rate: step.map(|s| (1e6 / s as f64) as f32),
                });
            }
        }
        let mut samples = chosen.map(|i| std::mem::take(&mut tracks[i].samples)).unwrap_or_default();
        samples.truncate(MAX_SAMPLES);
        let mut keys = KeyIndex::default();
        for (i, s) in samples.iter().enumerate() {
            if s.key {
                keys.add(s.pts_us, i as u64);
            }
        }
        let last = samples.iter().map(|s| s.pts_us).max().unwrap_or(0);
        let step = samples.windows(2).map(|w| w[1].pts_us.abs_diff(w[0].pts_us)).filter(|d| *d > 0).min().unwrap_or(0);
        let duration_us = match (movie_duration, movie_scale) {
            (Some(d), Some(s)) if d > 0 && s > 0 && d != u64::from(u32::MAX) => (d as f64 * 1e6 / f64::from(s)) as i64,
            // (stage 20: a stream read as it arrives: what its `mehd` says, else unknown — a live stream's)
            (_, Some(s)) if source.progressive && s > 0 => {
                fragments_duration.map_or(0, |d| (d as f64 * 1e6 / f64::from(s)) as i64)
            }
            _ if source.progressive => 0,
            // (the last sample's end, at most the furthest time there is)
            _ => last.saturating_add_unsigned(step),
        };
        // (a sound's end: the movie's duration (the edit list leaves an encoder's padding out))
        if known_duration.is_some() && duration_us > 0 {
            for s in &mut sounds {
                s.end_us = Some(duration_us);
            }
        }
        let info =
            Demuxed { container: Container::Mp4, webm: false, tracks: listed, video, sound: sounds, duration_us };
        let live = match (first_moof, chosen) {
            (Some(next_box), Some(i)) => {
                let defaults = trex.iter().find(|(id, _)| *id == tracks[i].id).map_or([0; 3], |t| t.1);
                Some(Live { track: std::mem::take(&mut tracks[i]), defaults, next_box })
            }
            _ => None,
        };
        Some((Mp4 { samples, keys, next: 0, live }, info))
    }
}

/// The codec of a video track's sample entry.
fn entry_codec(t: &Track) -> Option<VideoCodec> {
    VideoCodec::of_fourcc(&t.entry.as_ref()?.0)
}

/// What a `trak` says: its ID, kind, clock, language, first sample entry, matrix, edit, and its samples (from its
/// sample tables; a fragmented file's come from its fragments).
fn track(trak: &[u8], movie_scale: Option<u32>) -> Track {
    let mut t = Track::default();
    if let Some((v, b)) = child(trak, b"tkhd").map(full) {
        t.id = if v == 1 { be32(b, 16) } else { be32(b, 8) }.unwrap_or(0);
        let matrix_at = if v == 1 { 48 } else { 36 };
        t.matrix = b.get(matrix_at..matrix_at + 36).unwrap_or(&[]).to_vec();
    }
    let Some(mdia) = child(trak, b"mdia") else { return t };
    if let Some((v, b)) = child(mdia, b"mdhd").map(full) {
        t.timescale = if v == 1 { be32(b, 16) } else { be32(b, 8) }.unwrap_or(0);
        let lang_at = if v == 1 { 28 } else { 16 };
        if let Some(l) = b.get(lang_at..lang_at + 2) {
            let packed = u16::from_be_bytes([l[0], l[1]]);
            let code: String = [(packed >> 10) & 31, (packed >> 5) & 31, packed & 31]
                .iter()
                .map(|c| char::from(*c as u8 + 0x60))
                .collect();
            t.language = crate::bcp47(&code);
        }
    }
    if let Some(h) = child(mdia, b"hdlr") {
        t.handler = h.get(8..12).and_then(|k| k.try_into().ok()).unwrap_or([0; 4]);
    }
    if let Some(elst) = child(trak, b"edts").and_then(|e| child(e, b"elst")) {
        let (v, b) = full(elst);
        let count = be32(b, 0).unwrap_or(0);
        let entry = |i: usize| -> Option<(u64, i64)> {
            Some(if v == 1 {
                (be64(b, 4 + i * 20)?, be64(b, 12 + i * 20)? as i64)
            } else {
                (u64::from(be32(b, 4 + i * 12)?), i64::from(be32(b, 8 + i * 12)? as i32))
            })
        };
        let mut i = 0;
        if count > 1
            && let Some((duration, -1)) = entry(0)
        {
            t.empty_us = (duration as f64 * 1e6 / f64::from(movie_scale.unwrap_or(1).max(1))) as i64;
            i = 1;
        }
        if let Some((_, start)) = entry(i).filter(|e| e.1 >= 0) {
            t.media_start = start;
        }
    }
    let Some(stbl) = child(mdia, b"minf").and_then(|m| child(m, b"stbl")) else { return t };
    if let Some(stsd) = child(stbl, b"stsd") {
        let (_, b) = full(stsd);
        if let Some((kind, entry)) = boxes(b.get(4..).unwrap_or(&[])).next() {
            t.entry = Some((kind, entry.to_vec()));
        }
    }
    if &t.handler == b"vide" && t.timescale > 0 {
        t.samples = samples(stbl, &t);
    } else if &t.handler == b"soun" && t.timescale > 0 {
        t.samples = match sound_stream(&t).codec {
            Some(SoundCodec::Pcm(f)) => pcm_chunks(stbl, &t, f.bytes() * sound_stream(&t).channels.max(1)),
            _ => samples(stbl, &t),
        };
    }
    t
}

/// A track's samples from its sample tables.
fn samples(stbl: &[u8], t: &Track) -> Vec<Sample> {
    let table = |kind: &[u8; 4]| child(stbl, kind).map(|b| full(b).1).unwrap_or(&[]);
    let (stsz, stsc, stts, ctts, stss) =
        (table(b"stsz"), table(b"stsc"), table(b"stts"), table(b"ctts"), child(stbl, b"stss"));
    let ctts_v1 = child(stbl, b"ctts").is_some_and(|b| b.first() == Some(&1));
    let chunks: Vec<u64> = if let Some(co) = child(stbl, b"co64") {
        let b = full(co).1;
        (0..be32(b, 0).unwrap_or(0) as usize).map_while(|i| be64(b, 4 + i * 8)).collect()
    } else {
        let b = table(b"stco");
        (0..be32(b, 0).unwrap_or(0) as usize).map_while(|i| be32(b, 4 + i * 4).map(u64::from)).collect()
    };
    let fixed = be32(stsz, 0).unwrap_or(0);
    let count = (be32(stsz, 4).unwrap_or(0) as usize).min(MAX_SAMPLES);
    let size = |i: usize| if fixed > 0 { Some(fixed) } else { be32(stsz, 8 + i * 4) };
    let mut out = Vec::with_capacity(count);
    // (where each sample is: chunk by chunk, as many as stsc says)
    let runs: Vec<(u32, u32)> = (0..be32(stsc, 0).unwrap_or(0) as usize)
        .map_while(|i| Some((be32(stsc, 4 + i * 12)?, be32(stsc, 8 + i * 12)?)))
        .collect();
    let mut places = Vec::with_capacity(count);
    'chunks: for (c, &chunk_at) in chunks.iter().enumerate() {
        let number = c as u32 + 1;
        let per = runs.iter().rev().find(|r| r.0 <= number).map_or(0, |r| r.1);
        let mut at = chunk_at;
        for _ in 0..per {
            let i = places.len();
            if i >= count {
                break 'chunks;
            }
            let Some(s) = size(i) else { break 'chunks };
            places.push((at, s));
            at = at.saturating_add(u64::from(s));
        }
    }
    let mut deltas = (0..be32(stts, 0).unwrap_or(0) as usize)
        .map_while(|i| Some((be32(stts, 4 + i * 8)?, be32(stts, 8 + i * 8)?)))
        .flat_map(|(n, d)| std::iter::repeat_n(d, n as usize));
    let mut offsets = (0..be32(ctts, 0).unwrap_or(0) as usize)
        .map_while(|i| {
            let o = be32(ctts, 8 + i * 8)?;
            Some((be32(ctts, 4 + i * 8)?, if ctts_v1 { i64::from(o as i32) } else { i64::from(o) }))
        })
        .flat_map(|(n, o)| std::iter::repeat_n(o, n as usize));
    let sync: Option<Vec<u32>> = stss.map(|b| {
        let b = full(b).1;
        (0..be32(b, 0).unwrap_or(0) as usize).map_while(|i| be32(b, 4 + i * 4)).collect()
    });
    let mut dts = 0i128;
    for (i, (at, size)) in places.into_iter().enumerate() {
        let cts = offsets.next().unwrap_or(0);
        let key = sync.as_ref().is_none_or(|s| s.binary_search(&(i as u32 + 1)).is_ok());
        if let Some(pts_us) = sample_us(dts + i128::from(cts), t) {
            out.push(Sample { at, size, pts_us, key });
        }
        dts += i128::from(deltas.next().unwrap_or(0));
    }
    out
}

/// A sample's time in µs: `ticks` of track `t`'s timescale (its decoding time and composition offset, summed in
/// `i128` as every time here), less the edit list's start, after its empty edit; none for a time past what µs can
/// count (a damaged or hostile file's: the sample is refused).
fn sample_us(ticks: i128, t: &Track) -> Option<i64> {
    ticks_us(ticks - i128::from(t.media_start), 1, t.timescale)?.checked_add(t.empty_us)
}

/// The samples a `moof` adds to track `t` (`defaults`: its `trex`'s duration, size and flags).
fn fragment(moof: &[u8], moof_at: u64, t: &mut Track, defaults: [u32; 3]) {
    for (_, traf) in boxes(moof).filter(|(k, _)| k == b"traf") {
        let Some((_, tfhd)) = child(traf, b"tfhd").map(|b| (b[0], b)) else { continue };
        let flags = be32(tfhd, 0).unwrap_or(0) & 0xFF_FFFF;
        if be32(tfhd, 4) != Some(t.id) {
            continue;
        }
        let mut at = 8;
        let mut base = moof_at;
        if flags & 1 != 0 {
            base = be64(tfhd, at).unwrap_or(moof_at);
            at += 8;
        }
        if flags & 2 != 0 {
            at += 4;
        }
        let [mut duration, mut size, mut sample_flags] = defaults;
        for (bit, slot) in [(8, &mut duration), (0x10, &mut size), (0x20, &mut sample_flags)] {
            if flags & bit != 0 {
                *slot = be32(tfhd, at).unwrap_or(*slot);
                at += 4;
            }
        }
        // (an unsigned decoding time, of 32 or 64 bits)
        let mut dts = child(traf, b"tfdt").map_or(0, |b| {
            let (v, b) = full(b);
            if v == 1 { i128::from(be64(b, 0).unwrap_or(0)) } else { i128::from(be32(b, 0).unwrap_or(0)) }
        });
        if dts == 0
            && let Some(last) = t.samples.last()
        {
            dts = i128::from(last.pts_us) * i128::from(t.timescale) / 1_000_000 + i128::from(duration);
        }
        let mut data_end = base;
        for (_, trun) in boxes(traf).filter(|(k, _)| k == b"trun") {
            let (version, body) = full(trun);
            let tflags = be32(trun, 0).unwrap_or(0) & 0xFF_FFFF;
            let count = be32(body, 0).unwrap_or(0) as usize;
            let mut at = 4;
            let mut data = data_end;
            if tflags & 1 != 0 {
                data = base.saturating_add_signed(i64::from(be32(body, at).unwrap_or(0) as i32));
                at += 4;
            }
            let mut first_flags = None;
            if tflags & 4 != 0 {
                first_flags = be32(body, at);
                at += 4;
            }
            for i in 0..count {
                if t.samples.len() >= MAX_SAMPLES {
                    return;
                }
                let mut field = |bit: u32, default: u32| {
                    if tflags & bit != 0 {
                        let v = be32(body, at).unwrap_or(default);
                        at += 4;
                        v
                    } else {
                        default
                    }
                };
                let d = field(0x100, duration);
                let s = field(0x200, size);
                let f = field(0x400, if i == 0 { first_flags.unwrap_or(sample_flags) } else { sample_flags });
                let cto = field(0x800, 0);
                let cto = if version == 1 { i128::from(cto as i32) } else { i128::from(cto) };
                // (sample_is_non_sync_sample)
                let key = f & 0x1_0000 == 0;
                if let Some(pts_us) = sample_us(dts + cto, t) {
                    t.samples.push(Sample { at: data, size: s, pts_us, key });
                }
                data = data.saturating_add(u64::from(s));
                dts += i128::from(d);
            }
            data_end = data;
        }
    }
}

/// What a video sample entry's boxes say of its pictures: `colr` (nclx), VP9's `vpcC` colour fields, `pasp`, HDR10's
/// `mdcv` and `clli`.
fn entry_hints(children: &[u8], codec: Option<VideoCodec>) -> StreamHints {
    let mut hints = StreamHints::default();
    for (kind, body) in boxes(children) {
        match &kind {
            b"colr" if body.get(..4) == Some(b"nclx") || body.get(..4) == Some(b"nclc") => {
                let at = |o: usize| body.get(o..o + 2).map_or(2, |b| u64::from(u16::from_be_bytes([b[0], b[1]])));
                hints.h273 = h273(at(4), at(6), at(8));
            }
            b"vpcC" if hints.h273.is_none() && codec == Some(VideoCodec::Vp9) => {
                // (version 1: profile, level, bit depth / chroma / range, primaries, transfer, matrix)
                let (_, b) = full(body);
                if let (Some(p), Some(t), Some(m)) = (b.get(3), b.get(4), b.get(5)) {
                    hints.h273 = h273(u64::from(*p), u64::from(*t), u64::from(*m));
                }
            }
            // (stage 18) Dolby Vision's record: its base layer's colours, its RPUs' level 1
            b"dvcC" | b"dvvC" | b"dvwC" => hints.dolby_vision = kompoz_video::DolbyVisionConfig::parse(body),
            b"pasp" => {
                if let (Some(h), Some(v)) = (be32(body, 0), be32(body, 4)) {
                    hints.pixel_aspect = reduced(u64::from(h), u64::from(v)).filter(|r| *r != (1, 1));
                }
            }
            _ => {}
        }
    }
    hints.hdr = hdr_metadata(children);
    hints
}

impl Mp4 {
    /// (stage 20) What comes next of a fragmented MP4 read as it arrives: its next sample, its fragments' boxes read
    /// on as they come — pending while what is to be read next hasn't come (the player's thread waits a moment and
    /// asks again: it shows frames meanwhile) —; the end where the stream ends.
    fn next_live(live: &mut Live, next: &mut usize, source: &mut Source) -> Result<Sample, SourceNext> {
        loop {
            if let Some(&s) = live.track.samples.get(*next) {
                if !source.has_arrived(s.at, u64::from(s.size)) {
                    return Err(SourceNext::Pending);
                }
                *next += 1;
                return Ok(s);
            }
            // (what was given dropped; the last kept: a fragment without a `tfdt` follows it)
            if live.track.samples.len() > 1 {
                let last = live.track.samples.pop();
                live.track.samples.clear();
                live.track.samples.extend(last);
                *next = 1;
            }
            let before = live.track.samples.len();
            while live.track.samples.len() == before {
                let at = live.next_box;
                if !source.has_arrived(at, 16) {
                    return Err(SourceNext::Pending);
                }
                let (kind, body, end) = top_box(source, at).ok_or(SourceNext::End)?;
                if &kind == b"moof" {
                    let size = end - body;
                    if size > MAX_BOX {
                        return Err(SourceNext::End);
                    }
                    if !source.has_arrived(body, size) {
                        return Err(SourceNext::Pending);
                    }
                    let moof = source.read(body, size);
                    if moof.len() as u64 != size {
                        // (the stream ended inside it)
                        return Err(SourceNext::End);
                    }
                    fragment(&moof, at, &mut live.track, live.defaults);
                }
                live.next_box = end;
            }
        }
    }
}

impl Reader for Mp4 {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        let s = match &mut self.live {
            Some(live) => match Mp4::next_live(live, &mut self.next, source) {
                Ok(s) => s,
                Err(next) => return next,
            },
            None => match self.samples.get(self.next).copied() {
                // (stage 20: a file whose samples its `moov` lists, read as it arrives)
                Some(s) if !source.has_arrived(s.at, u64::from(s.size)) => return SourceNext::Pending,
                Some(s) => {
                    self.next += 1;
                    s
                }
                None => return SourceNext::End,
            },
        };
        SourceNext::Frame(CodedFrame {
            pts_us: s.pts_us,
            key: s.key,
            data: source.read(s.at, u64::from(s.size)),
            t35: None,
        })
    }

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        // (stage 20: a stream read as it arrives is read forward: nothing to seek to)
        if source.progressive {
            return None;
        }
        let (time, index) = self.keys.before(us).unwrap_or((0, 0));
        self.next = index as usize;
        Some(time)
    }
}

/// A sound sample entry's fields: (version, channels, sample size, rate) and where its child boxes start.
fn sound_entry(entry: &[u8]) -> (u16, usize, u32, u32, usize) {
    let u16at = |o: usize| entry.get(o..o + 2).map_or(0, |b| u16::from_be_bytes([b[0], b[1]]));
    let version = u16at(8);
    let mut channels = usize::from(u16at(16));
    let mut bits = u32::from(u16at(18));
    let mut rate = be32(entry, 24).unwrap_or(0) >> 16;
    let children = match version {
        1 => 44,
        2 => {
            rate = entry.get(32..40).map_or(0, |b| f64::from_be_bytes(b.try_into().unwrap_or([0; 8])) as u32);
            channels = be32(entry, 40).unwrap_or(0) as usize;
            bits = be32(entry, 48).unwrap_or(0);
            64
        }
        _ => 28,
    };
    (version, channels, bits, rate, children)
}

/// A sound track's codec as KompozR decodes it, with its decoder's configuration.
fn sound_stream(t: &Track) -> SoundStream {
    let mut stream = SoundStream { id: u64::from(t.id), ..SoundStream::default() };
    let Some((fourcc, entry)) = &t.entry else { return stream };
    let (version, channels, bits, rate, at) = sound_entry(entry);
    stream.rate = if rate > 0 { rate } else { t.timescale };
    stream.channels = channels;
    let children = entry.get(at..).unwrap_or(&[]);
    // (QuickTime keeps some boxes inside a `wave` box)
    let find = |kind: &[u8; 4]| child(children, kind).or_else(|| child(children, b"wave").and_then(|w| child(w, kind)));
    let little = find(b"enda").is_some_and(|b| b.get(1).is_some_and(|v| *v != 0) || b.first() == Some(&1));
    let bits8 = u8::try_from(bits).unwrap_or(16);
    let int = |bits: u8, big_endian: bool| {
        SoundCodec::Pcm(PcmFormat::Int { bits, bytes: bits.div_ceil(8), big_endian, signed: bits > 8 })
    };
    stream.codec = match fourcc {
        b"Opus" => find(b"dOps").and_then(opus_head_of_dops).map(|head| {
            stream.config = head;
            stream.rate = 48_000;
            SoundCodec::Opus
        }),
        b"fLaC" => find(b"dfLa").and_then(|b| b.get(4..)).map(|blocks| {
            stream.config = [b"fLaC".as_slice(), blocks].concat();
            SoundCodec::Flac
        }),
        // (stage 21) ALAC: its magic cookie, the `alac` box inside the entry (or QuickTime's `wave`)
        b"alac" => find(b"alac").map(|cookie| {
            stream.config = cookie.to_vec();
            SoundCodec::Alac
        }),
        b".mp3" => Some(SoundCodec::Mpeg { layer: 3 }),
        b"mp4a" => match find(b"esds").and_then(object_type) {
            Some(0x69 | 0x6B) => Some(SoundCodec::Mpeg { layer: 3 }),
            _ => None,
        },
        b"sowt" => Some(int(16, false)),
        b"twos" => Some(if bits8 == 8 { int(8, true) } else { int(16, true) }),
        b"raw " => Some(SoundCodec::Pcm(PcmFormat::Int { bits: 8, bytes: 1, big_endian: false, signed: false })),
        b"in24" => Some(int(24, !little)),
        b"in32" => Some(int(32, !little)),
        b"fl32" => Some(SoundCodec::Pcm(PcmFormat::Float { bits: 32, big_endian: !little })),
        b"fl64" => Some(SoundCodec::Pcm(PcmFormat::Float { bits: 64, big_endian: !little })),
        b"ulaw" => Some(SoundCodec::Pcm(PcmFormat::MuLaw)),
        b"alaw" => Some(SoundCodec::Pcm(PcmFormat::ALaw)),
        b"lpcm" if version == 2 => {
            let flags = be32(entry, 52).unwrap_or(0);
            let big_endian = flags & 2 != 0;
            if flags & 1 != 0 {
                Some(SoundCodec::Pcm(PcmFormat::Float { bits: bits8, big_endian }))
            } else {
                Some(SoundCodec::Pcm(PcmFormat::Int {
                    bits: bits8,
                    bytes: bits8.div_ceil(8),
                    big_endian,
                    signed: flags & 4 != 0,
                }))
            }
        }
        b"ipcm" | b"fpcm" => find(b"pcmC").and_then(|b| {
            let (_, b) = full(b);
            let (flags, size) = (*b.first()?, *b.get(1)?);
            let big_endian = flags & 1 == 0;
            Some(if fourcc == b"fpcm" {
                SoundCodec::Pcm(PcmFormat::Float { bits: size, big_endian })
            } else {
                int(size, big_endian)
            })
        }),
        _ => None,
    };
    stream
}

/// An `OpusHead` packet made of MP4's `dOps` (big-endian fields, RFC 7845's otherwise).
fn opus_head_of_dops(dops: &[u8]) -> Option<Vec<u8>> {
    let channels = *dops.get(1)?;
    let pre_skip = u16::from_be_bytes(dops.get(2..4)?.try_into().ok()?);
    let rate = u32::from_be_bytes(dops.get(4..8)?.try_into().ok()?);
    let gain = i16::from_be_bytes(dops.get(8..10)?.try_into().ok()?);
    let family = *dops.get(10)?;
    let mut head = b"OpusHead".to_vec();
    head.push(1);
    head.push(channels);
    head.extend(pre_skip.to_le_bytes());
    head.extend(rate.to_le_bytes());
    head.extend(gain.to_le_bytes());
    head.push(family);
    if family != 0 {
        // (stream count, coupled count, the channel mapping)
        head.extend_from_slice(dops.get(11..13 + usize::from(channels))?);
    }
    Some(head)
}

/// The object type of an `esds`'s DecoderConfigDescriptor.
fn object_type(esds: &[u8]) -> Option<u8> {
    let (_, mut b) = full(esds);
    // (descriptors: a tag, a size of up to four 7-bit bytes, the body)
    let header = |b: &[u8]| -> Option<(u8, usize, usize)> {
        let tag = *b.first()?;
        let (mut size, mut at) = (0usize, 1);
        for _ in 0..4 {
            let x = *b.get(at)?;
            at += 1;
            size = (size << 7) | usize::from(x & 0x7F);
            if x & 0x80 == 0 {
                break;
            }
        }
        Some((tag, at, size))
    };
    let (tag, at, _) = header(b)?;
    if tag != 3 {
        return None;
    }
    b = b.get(at..)?;
    // (ES_ID, flags, and what the flags say comes after them)
    let flags = *b.get(2)?;
    let mut skip = 3;
    if flags & 0x80 != 0 {
        skip += 2;
    }
    if flags & 0x40 != 0 {
        skip += 1 + usize::from(*b.get(skip)?);
    }
    if flags & 0x20 != 0 {
        skip += 2;
    }
    let b = b.get(skip..)?;
    let (tag, at, _) = header(b)?;
    (tag == 4).then(|| b.get(at).copied())?
}

/// A PCM track's chunks as its samples (a sample is one frame of `frame_bytes`: one per chunk is read).
fn pcm_chunks(stbl: &[u8], t: &Track, frame_bytes: usize) -> Vec<Sample> {
    let table = |kind: &[u8; 4]| child(stbl, kind).map(|b| full(b).1).unwrap_or(&[]);
    let (stsc, stts) = (table(b"stsc"), table(b"stts"));
    let chunks: Vec<u64> = if let Some(co) = child(stbl, b"co64") {
        let b = full(co).1;
        (0..be32(b, 0).unwrap_or(0) as usize).map_while(|i| be64(b, 4 + i * 8)).collect()
    } else {
        let b = table(b"stco");
        (0..be32(b, 0).unwrap_or(0) as usize).map_while(|i| be32(b, 4 + i * 4).map(u64::from)).collect()
    };
    let runs: Vec<(u32, u32)> = (0..be32(stsc, 0).unwrap_or(0) as usize)
        .map_while(|i| Some((be32(stsc, 4 + i * 12)?, be32(stsc, 8 + i * 12)?)))
        .collect();
    // (a frame's ticks: PCM's stts is one entry)
    let delta = i128::from(be32(stts, 8).unwrap_or(1).max(1));
    let mut out = Vec::with_capacity(chunks.len().min(MAX_SAMPLES));
    let mut dts = 0i128;
    for (c, &at) in chunks.iter().enumerate().take(MAX_SAMPLES) {
        let number = c as u32 + 1;
        let per = runs.iter().rev().find(|r| r.0 <= number).map_or(0, |r| r.1);
        let size = u64::from(per) * frame_bytes as u64;
        let Ok(size) = u32::try_from(size) else { break };
        if let Some(pts_us) = sample_us(dts, t) {
            out.push(Sample { at, size, pts_us, key: true });
        }
        dts += i128::from(per) * delta;
    }
    out
}
