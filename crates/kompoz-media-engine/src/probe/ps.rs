//! (stage 19) MPEG program streams (`.mpg`, `.vob`, `.mpeg`: MPEG-1 system streams and MPEG-2's): packs of PES
//! packets. The start says what streams there are (a picture's sequence header, a sound's first frame header), the
//! first and last times of each stream — the start's and the end's — how long it lasts.

use super::codec::{VideoConfig, mpeg_video};
use super::input::Input;
use super::{MediaProbe, ProbeOutcome, ProbedAudioTrack, ProbedSubtitleTrack, plain_video};
use crate::sound::frames::{Coding, header};
use crate::sound::ts::{micros, since};
use std::collections::BTreeMap;

/// As Media3 names the container.
pub const MIME: &str = "video/mp2p";
/// How much of the start, and of the end, is looked into.
const SPAN: u64 = 1 << 20;
/// How much of a picture's start is kept for its sequence header.
const PICTURE_HEAD: usize = 64 * 1024;

/// A stream: its PES stream id, and a private stream's own (DVD's sound and subpictures in stream 0xBD).
type Id = (u8, u8);

/// What is known of a stream.
#[derive(Default)]
struct Stream {
    /// Its first time and its last (90 kHz).
    first: Option<i64>,
    last: Option<i64>,
    /// Its payload's bytes, and pictures begun, from its last time's packet on: what lasts past that time.
    after_bytes: usize,
    after_pictures: usize,
    /// Its payload's start.
    head: Vec<u8>,
}

impl Stream {
    /// A packet's payload, and its time (none: it goes on from the last).
    fn add(&mut self, time: Option<i64>, payload: &[u8]) {
        let pictures = payload.windows(4).filter(|w| *w == [0, 0, 1, 0]).count();
        if time.is_some() {
            self.last = time;
            (self.after_bytes, self.after_pictures) = (0, 0);
        }
        self.after_bytes += payload.len();
        self.after_pictures += pictures;
    }
}

/// A PES packet at the start of `b`: its stream, its time, its payload's range in `b`, and its whole length.
fn packet(b: &[u8]) -> Option<(Id, Option<i64>, std::ops::Range<usize>, usize)> {
    let id = *b.get(3)?;
    let length = usize::from(u16::from_be_bytes(b.get(4..6)?.try_into().ok()?));
    let end = (6 + length).min(b.len());
    let mut at = 6;
    let mut time = None;
    if b.get(6)? & 0xC0 == 0x80 {
        // MPEG-2: flags, the header's length, then the time.
        let flags = b.get(7)? >> 6;
        let header_length = usize::from(*b.get(8)?);
        if flags & 2 != 0 {
            time = pts(b.get(9..14)?);
        }
        at = 9 + header_length;
    } else {
        // MPEG-1: stuffing, a buffer's size, then the time.
        while b.get(at) == Some(&0xFF) && at < 6 + 16 {
            at += 1;
        }
        if b.get(at)? & 0xC0 == 0x40 {
            at += 2;
        }
        match b.get(at)? >> 4 {
            2 => (time, at) = (pts(b.get(at..at + 5)?), at + 5),
            3 => (time, at) = (pts(b.get(at..at + 5)?), at + 10),
            _ => at += 1,
        }
    }
    let at = at.min(end);
    let sub = if id == 0xBD { *b.get(at)? } else { 0 };
    Some(((id, sub), time, at..end, 6 + length))
}

/// A 33-bit time in its five bytes.
fn pts(b: &[u8]) -> Option<i64> {
    if b.len() < 5 {
        return None;
    }
    let t = (i64::from(b[0] >> 1 & 7) << 30)
        | (i64::from(b[1]) << 22)
        | (i64::from(b[2] >> 1) << 15)
        | (i64::from(b[3]) << 7)
        | i64::from(b[4] >> 1);
    Some(t)
}

/// Whether a stream id is one whose packets carry media (or a private stream's).
fn carries_media(id: u8) -> bool {
    matches!(id, 0xBD | 0xC0..=0xEF | 0xFD)
}

/// The PES packets of `data` (a part of the file from a pack's start), each given to `f`.
fn walk(data: &[u8], f: &mut impl FnMut(Id, Option<i64>, &[u8])) {
    let mut at = 0;
    while at + 4 <= data.len() {
        let Some(found) = data[at..].windows(3).position(|w| w == [0, 0, 1]) else { break };
        at += found;
        let Some(&code) = data.get(at + 3) else { break };
        let rest = &data[at..];
        let step = match code {
            // A pack's header: MPEG-2's, its stuffing after it; MPEG-1's.
            0xBA => match rest.get(4) {
                Some(b) if b & 0xC0 == 0x40 => 14 + usize::from(rest.get(13).map_or(0, |s| s & 7)),
                Some(_) => 12,
                None => break,
            },
            0xB9 => 4,
            id if carries_media(id) => match packet(rest) {
                Some((id, time, payload, length)) => {
                    f(id, time, &rest[payload]);
                    length
                }
                None => break,
            },
            // (the system header, padding, the second private stream, a stream's map: their lengths)
            0xBB..=0xFF => match rest.get(4..6) {
                Some(l) => 6 + usize::from(u16::from_be_bytes([l[0], l[1]])),
                None => break,
            },
            _ => 3,
        };
        at += step.max(3);
    }
}

/// Looks into an MPEG program stream (its first bytes a pack's header).
pub fn read(input: &mut Input) -> ProbeOutcome {
    let len = input.len();
    let start = input.read(0, SPAN);
    let mut streams: BTreeMap<Id, Stream> = BTreeMap::new();
    walk(&start, &mut |id, time, payload| {
        let s = streams.entry(id).or_default();
        if s.first.is_none() {
            s.first = time;
        }
        s.add(time, payload);
        if s.head.len() < PICTURE_HEAD {
            let n = payload.len().min(PICTURE_HEAD - s.head.len());
            s.head.extend_from_slice(&payload[..n]);
        }
    });
    // The end's last times (from its first pack's start on).
    if len > SPAN {
        let from = len - SPAN;
        let end = input.read(from, SPAN);
        let pack = end.windows(4).position(|w| w == [0, 0, 1, 0xBA]).unwrap_or(end.len());
        let mut timed = std::collections::BTreeSet::new();
        walk(&end[pack..], &mut |id, time, payload| {
            if let Some(s) = streams.get_mut(&id)
                && (time.is_some() || timed.contains(&id))
            {
                timed.insert(id);
                s.add(time, payload);
            }
        });
    }
    let video_id = streams.keys().copied().find(|(id, _)| (0xE0..=0xEF).contains(id));
    let video_config = video_id.map(|id| mpeg_video(&streams[&id].head)).unwrap_or_default();
    let mut audio_tracks = Vec::new();
    let mut subtitle_tracks = Vec::new();
    // How long each sound's frame lasts (µs) and its size, for where it ends.
    let mut frames: BTreeMap<Id, (f64, usize)> = BTreeMap::new();
    for (&(id, sub), s) in &streams {
        let sound = match (id, sub) {
            (0xC0..=0xDF, _) => header(Coding::Mpeg, &s.head).map(|h| (h, mpeg_mime(h.layer))),
            // (DVD's: a count of frames and where the first starts come before them)
            (0xBD, 0x80..=0x87) => header(Coding::Ac3, s.head.get(4..).unwrap_or_default()).map(|h| (h, "audio/ac3")),
            (0xBD, 0x88..=0x8F) => {
                header(Coding::Dts, s.head.get(4..).unwrap_or_default()).map(|h| (h, "audio/vnd.dts"))
            }
            (0xBD, 0xA0..=0xA7) => {
                audio_tracks.push(ProbedAudioTrack { mime_type: Some("audio/raw".into()), ..Default::default() });
                None
            }
            (0xBD, 0x20..=0x3F) => {
                subtitle_tracks.push(ProbedSubtitleTrack {
                    mime_type: Some("application/vobsub".into()),
                    ..ProbedSubtitleTrack::default()
                });
                None
            }
            _ => None,
        };
        if let Some((h, mime)) = sound {
            frames.insert((id, sub), (h.duration_us(), h.size));
            audio_tracks.push(ProbedAudioTrack {
                mime_type: Some(mime.into()),
                channels: (h.channels > 0).then_some(h.channels as i32),
                sample_rate: i32::try_from(h.rate).ok().filter(|r| *r > 0),
                ..ProbedAudioTrack::default()
            });
        }
    }
    if video_id.is_none() && audio_tracks.is_empty() {
        return ProbeOutcome::Unknown;
    }
    let duration_ms = duration(&streams, video_id, &video_config, &frames);
    let video = video_id.map(|_| {
        let (width, height) = video_config.size.map_or((0, 0), |(w, h)| (w as i32, h as i32));
        let mpeg2 = video_config.pixel_aspect.is_some() || streams_mpeg2(&streams, video_id);
        let mime = if mpeg2 { "video/mpeg2" } else { "video/mpeg" };
        let mut v = plain_video(input, Some(mime), width, height, video_config.frame_rate);
        v.bit_depth = video_config.bit_depth;
        v
    });
    ProbeOutcome::Known(MediaProbe { duration_ms, mime_type: Some(MIME.into()), video, audio_tracks, subtitle_tracks })
}

/// Whether the picture's stream has MPEG-2's sequence extension.
fn streams_mpeg2(streams: &BTreeMap<Id, Stream>, video: Option<Id>) -> bool {
    video.and_then(|id| streams.get(&id)).is_some_and(|s| s.head.windows(4).any(|w| w == [0, 0, 1, 0xB5]))
}

/// MPEG audio's MIME type by its layer.
fn mpeg_mime(layer: u8) -> &'static str {
    match layer {
        1 => "audio/mpeg-L1",
        2 => "audio/mpeg-L2",
        _ => "audio/mpeg",
    }
}

/// From the earliest first time to where the last stream ends (its last time, and the frames after it: the pictures
/// begun since, the sound's bytes in frames of the first one's size), ms.
fn duration(
    streams: &BTreeMap<Id, Stream>,
    video: Option<Id>,
    video_config: &VideoConfig,
    frames: &BTreeMap<Id, (f64, usize)>,
) -> Option<i64> {
    let zero = streams.values().filter_map(|s| s.first).min_by_key(|t| *t)?;
    let start = streams.values().filter_map(|s| s.first).map(|t| since(zero, t)).min()?;
    let end = streams
        .iter()
        .filter_map(|(id, s)| {
            let last = since(zero, s.last?);
            let after = if Some(*id) == video {
                let picture = video_config.frame_rate.map_or(0.0, |r| 90_000.0 / f64::from(r));
                picture * s.after_pictures.max(1) as f64
            } else {
                frames.get(id).map_or(0.0, |&(us, size)| us * 0.09 * (s.after_bytes / size.max(1)).max(1) as f64)
            };
            Some(last + after as i64)
        })
        .max()?;
    let ms = (micros(end - start) + 500) / 1000;
    (ms > 0).then_some(ms)
}
