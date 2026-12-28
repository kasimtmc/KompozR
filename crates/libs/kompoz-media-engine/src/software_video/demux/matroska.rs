//! Matroska and WebM: the header elements up to the first cluster (and the cues, found through the seek head), then
//! the clusters' blocks of the video track, one by one. A seek starts at the cluster the cues name for the key frame
//! before the target; in a file without cues, at the last key frame seen so far, the clusters after it walked
//! (their block headers read, not their data) until the target.

use super::{
    Container, Demuxed, DemuxedTrack, KeyIndex, Reader, SoundStream, Source, UNKNOWN_US, VideoStream, h273, reduced,
    ticks_us,
};
use crate::probe::matroska::{audio_of, find, float, hdr_metadata, number, subtitles_of};
use crate::probe::text;
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::{PcmFormat, SoundCodec};
use crate::software_video::{CodedFrame, StreamHints, VideoCodec};
use crate::types::TrackType;
use kompoz_video::ChromaSiting;
use kompoz_video::container::elements;
use std::collections::VecDeque;

const EBML: u32 = 0x1A45_DFA3;
const SEGMENT: u32 = 0x1853_8067;
const SEEK_HEAD: u32 = 0x114D_9B74;
const INFO: u32 = 0x1549_A966;
const TRACKS: u32 = 0x1654_AE6B;
const CUES: u32 = 0x1C53_BB6B;
const CLUSTER: u32 = 0x1F43_B675;
const TIMESTAMP: u32 = 0xE7;
const SIMPLE_BLOCK: u32 = 0xA3;
const BLOCK_GROUP: u32 = 0xA0;
const BLOCK: u32 = 0xA1;
const REFERENCE_BLOCK: u32 = 0xFB;
/// The top-level elements (a cluster of unknown size ends at one of them).
const TOP_LEVEL: [u32; 8] = [CLUSTER, CUES, SEEK_HEAD, INFO, TRACKS, 0x1254_C367, 0x1941_A469, 0x1043_A770];
/// The largest header element read whole (tracks, cues: a long film's cues are a few hundred kilobytes).
const MAX_HEADER: u64 = 16 << 20;

/// An element: its ID, where its data starts, its size (none: unknown, to its parent's end).
#[derive(Clone, Copy, Debug)]
struct Element {
    id: u32,
    at: u64,
    data: u64,
    size: Option<u64>,
}

impl Element {
    fn end(&self) -> Option<u64> {
        self.size.map(|s| self.data.saturating_add(s))
    }
}

fn element(source: &mut Source, at: u64) -> Option<Element> {
    let b = source.read(at, 12);
    let first = *b.first()?;
    let il = first.leading_zeros() as usize + 1;
    if il > 4 || b.len() < il {
        return None;
    }
    let id = b[..il].iter().fold(0u32, |v, &x| (v << 8) | u32::from(x));
    let s0 = *b.get(il)?;
    let sl = s0.leading_zeros() as usize + 1;
    if sl > 8 || b.len() < il + sl {
        return None;
    }
    let mut size = u64::from(s0) & (0xFF >> sl);
    let mut unknown = size == (0xFF >> sl) as u64;
    for &x in &b[il + 1..il + sl] {
        size = (size << 8) | u64::from(x);
        unknown &= x == 0xFF;
    }
    Some(Element { id, at, data: at + (il + sl) as u64, size: (!unknown).then_some(size) })
}

/// Reads a Matroska file's video track.
pub(super) struct Matroska {
    segment: u64,
    segment_end: u64,
    /// Nanoseconds a tick.
    scale_ns: u64,
    track: u64,
    /// The track read is a sound track (every block a key frame), its CodecDelay taken off its times (µs).
    sound: bool,
    delay_us: i64,
    /// Frames a container lists as lasting this long, in µs.
    frame_us: Option<i64>,
    cues: KeyIndex,
    /// Key frames seen in clusters read (or walked), by cluster.
    seen: KeyIndex,
    /// The furthest cluster walked or read, and its end.
    reached: u64,
    /// Where the next element is read (in a cluster, or between them).
    at: u64,
    /// The cluster being read: its end (none: unknown size), its time in ticks.
    cluster: Option<(Option<u64>, u64)>,
    cluster_at: u64,
    pending: VecDeque<CodedFrame>,
    /// The padding at the end of each pending frame (µs), and of the frame given last.
    padding: VecDeque<i64>,
    given_padding: i64,
    /// After a seek: frames until the first key frame at or after this time are passed over (a cue names a cluster;
    /// the key frame may be anywhere in it).
    await_key: Option<i64>,
}

impl Matroska {
    /// The file's video track's reader, or its sound track `sound`'s.
    pub(super) fn open(source: &mut Source, sound: Option<u64>) -> Option<(Matroska, Demuxed)> {
        let ebml = element(source, 0).filter(|e| e.id == EBML)?;
        let header = source.read(ebml.data, ebml.size?.min(4096));
        let webm = find(&header, 0x4282).and_then(text).is_some_and(|t| t == "webm");
        let segment = element(source, ebml.end()?).filter(|e| e.id == SEGMENT)?;
        let segment_end = segment.end().unwrap_or(source.len).min(source.len);
        let mut scale_ns = 1_000_000u64;
        let mut duration = None;
        let mut tracks_body = None;
        let mut cues_at = None;
        let mut cues_body = None;
        let mut first_cluster = None;
        let mut at = segment.data;
        for _ in 0..256 {
            let Some(e) = element(source, at) else { break };
            match e.id {
                CLUSTER => {
                    first_cluster = Some(e.at);
                    break;
                }
                SEEK_HEAD | INFO | TRACKS | CUES => {
                    let body = source.read(e.data, e.size?.min(MAX_HEADER));
                    match e.id {
                        SEEK_HEAD => {
                            for (id, seek) in elements(&body) {
                                if id != 0x4DBB {
                                    continue;
                                }
                                let target =
                                    find(seek, 0x53AB).map(|b| b.iter().fold(0u32, |v, &x| (v << 8) | u32::from(x)));
                                if target == Some(CUES) {
                                    cues_at = number(seek, 0x53AC).map(|p| segment.data.saturating_add(p));
                                }
                            }
                        }
                        INFO => {
                            scale_ns = number(&body, 0x2A_D7B1).filter(|s| *s > 0).unwrap_or(1_000_000);
                            duration = float(&body, 0x4489);
                        }
                        TRACKS => tracks_body = Some(body),
                        _ => cues_body = Some(body),
                    }
                }
                _ => {}
            }
            let Some(end) = e.end() else { break };
            if end <= at || end >= segment_end {
                break;
            }
            at = end;
        }
        let tracks_body = tracks_body?;
        if cues_body.is_none()
            && let Some(c) = cues_at.and_then(|at| element(source, at)).filter(|e| e.id == CUES)
            && let Some(size) = c.size
        {
            cues_body = Some(source.read(c.data, size.min(MAX_HEADER)));
        }

        let mut tracks = Vec::new();
        let mut video: Option<(VideoStream, Option<i64>)> = None;
        let mut sounds = Vec::new();
        // (the sound track read: its frames' length and its delay, in µs)
        let mut sound_timing: (Option<i64>, i64) = (None, 0);
        for (id, entry) in elements(&tracks_body) {
            if id != 0xAE {
                continue;
            }
            let number_of = number(entry, 0xD7).unwrap_or(0);
            let codec_id = find(entry, 0x86).and_then(text).unwrap_or_default();
            let kind = number(entry, 0x83).unwrap_or(0);
            let default = number(entry, 0x88) != Some(0);
            match kind {
                1 => {
                    let codec = VideoCodec::of_matroska(&codec_id);
                    let v = find(entry, 0xE0).unwrap_or(&[]);
                    let (w, h) = (number(v, 0xB0).unwrap_or(0), number(v, 0xBA).unwrap_or(0));
                    tracks.push(DemuxedTrack {
                        id: number_of,
                        kind: TrackType::VIDEO,
                        mime: video_mime(&codec_id).map(Into::into),
                        language: None,
                        label: find(entry, 0x536E).and_then(text),
                        width: i32::try_from(w).unwrap_or(0),
                        height: i32::try_from(h).unwrap_or(0),
                        default,
                    });
                    // (the first track this build decodes, else the first: a compressed (header-stripped or
                    // encrypted) one can't be read)
                    let encoded = find(entry, 0x6D80).is_some();
                    let ours = codec.is_some_and(VideoCodec::decodes) && !encoded;
                    if video.as_ref().is_none_or(|(s, _)| !s.codec.is_some_and(VideoCodec::decodes) && ours) {
                        let frame_ns = number(entry, 0x23_E383).filter(|d| *d > 0);
                        let stream = VideoStream {
                            id: number_of,
                            codec: codec.filter(|_| !encoded),
                            config: find(entry, 0x63A2).unwrap_or(&[]).to_vec(),
                            hints: StreamHints {
                                // (stage 18) Dolby Vision's record, in a block addition mapping's extra data
                                dolby_vision: find(entry, 0x41E4)
                                    .and_then(|m| find(m, 0x41ED))
                                    .and_then(kompoz_video::DolbyVisionConfig::parse),
                                ..hints(v, w, h)
                            },
                            width: i32::try_from(w).unwrap_or(0),
                            height: i32::try_from(h).unwrap_or(0),
                            frame_rate: frame_ns.map(|d| (1e9 / d as f64) as f32),
                        };
                        video = Some((stream, frame_ns.map(|d| (d / 1000) as i64)));
                    }
                }
                2 => {
                    let a = audio_of(entry);
                    let (stream, delay_us) = sound_stream(entry, number_of, &codec_id);
                    if sound == Some(number_of) {
                        let frame_ns = number(entry, 0x23_E383).filter(|d| *d > 0);
                        sound_timing = (frame_ns.map(|d| (d / 1000) as i64), delay_us);
                    }
                    sounds.push(stream);
                    tracks.push(DemuxedTrack {
                        id: number_of,
                        kind: TrackType::AUDIO,
                        mime: a.mime_type,
                        language: a.language,
                        label: a.label,
                        width: 0,
                        height: 0,
                        default: a.is_default,
                    });
                }
                0x11 => {
                    let s = subtitles_of(entry);
                    tracks.push(DemuxedTrack {
                        id: number_of,
                        kind: TrackType::TEXT,
                        mime: s.mime_type,
                        language: s.language,
                        label: s.label,
                        width: 0,
                        height: 0,
                        default: s.is_default,
                    });
                }
                _ => {}
            }
        }
        let (stream, frame_us) = video.unzip();
        let (frame_us, track) = match sound {
            Some(id) => (sound_timing.0, id),
            None => (frame_us.flatten(), stream.as_ref().map_or(0, |s| s.id)),
        };
        let to_us = |ticks: u64| ticks_us(i128::from(ticks), scale_ns, 1_000_000_000);
        let mut cues = KeyIndex::default();
        if let Some(body) = cues_body {
            for (id, point) in elements(&body) {
                if id != 0xBB {
                    continue;
                }
                let Some(time) = number(point, 0xB3) else { continue };
                for (pid, position) in elements(point) {
                    // (a sound track is read from any track's cue: a cluster holds every track's blocks of its time)
                    if pid != 0xB7 || (sound.is_none() && number(position, 0xF7).is_some_and(|t| t != track)) {
                        continue;
                    }
                    // (a cue whose time is past what µs can count names no time: not taken)
                    if let Some(p) = number(position, 0xF1)
                        && let Some(us) = to_us(time)
                    {
                        cues.add(us, segment.data.saturating_add(p));
                    }
                }
            }
        }
        let first = first_cluster.unwrap_or(segment_end);
        let reader = Matroska {
            segment: segment.data,
            segment_end,
            scale_ns,
            track,
            sound: sound.is_some(),
            delay_us: sound_timing.1,
            frame_us,
            cues,
            seen: KeyIndex::default(),
            reached: first,
            at: first,
            cluster: None,
            cluster_at: first,
            pending: VecDeque::new(),
            padding: VecDeque::new(),
            given_padding: 0,
            await_key: None,
        };
        let duration_us = duration.map_or(0, |d| (d * scale_ns as f64 / 1000.0).round() as i64);
        // (a sound's end: the segment's duration (an encoder's padding, which DiscardPadding says, left out))
        if duration_us > 0 {
            for s in &mut sounds {
                s.end_us = Some(duration_us);
            }
        }
        let info = Demuxed { container: Container::Matroska, webm, tracks, video: stream, sound: sounds, duration_us };
        Some((reader, info))
    }

    /// A block's time (its cluster's ticks and its own, signed, relative to them) in µs; none past what µs can count.
    fn to_us(&self, cluster_time: u64, relative: i16) -> Option<i64> {
        ticks_us(i128::from(cluster_time) + i128::from(relative), self.scale_ns, 1_000_000_000)
    }

    /// Reads on until a frame of the track is pending, or the file ends.
    fn read(&mut self, source: &mut Source) -> bool {
        for _ in 0..4096 {
            if !self.pending.is_empty() {
                return true;
            }
            if self.at >= self.segment_end {
                return false;
            }
            let Some(e) = element(source, self.at) else { return false };
            match self.cluster {
                None => {
                    if e.id == CLUSTER {
                        self.cluster = Some((e.end(), 0));
                        self.cluster_at = e.at;
                        self.reached = self.reached.max(e.at);
                        self.at = e.data;
                        continue;
                    }
                    match e.end() {
                        Some(end) if end > self.at => self.at = end,
                        _ => return false,
                    }
                }
                Some((end, time)) => {
                    let past = end.is_some_and(|end| self.at >= end);
                    if past || (end.is_none() && TOP_LEVEL.contains(&e.id)) {
                        self.cluster = None;
                        if let Some(end) = end {
                            self.at = end;
                        }
                        continue;
                    }
                    let Some(next) = e.end().filter(|n| *n > self.at) else {
                        // (an element of unknown size inside a cluster: nothing more can be read)
                        return false;
                    };
                    match e.id {
                        TIMESTAMP => {
                            let b = source.read(e.data, e.size.unwrap_or(0).min(8));
                            let t = b.iter().fold(0u64, |v, &x| (v << 8) | u64::from(x));
                            self.cluster = Some((end, t));
                        }
                        SIMPLE_BLOCK => {
                            let body = source.read(e.data, e.size.unwrap_or(0));
                            self.block(&body, time, None, None);
                        }
                        BLOCK_GROUP => {
                            let group = source.read(e.data, e.size.unwrap_or(0));
                            let referenced = elements(&group).any(|(id, _)| id == REFERENCE_BLOCK);
                            if let Some(body) = elements(&group).find(|(id, _)| *id == BLOCK).map(|(_, b)| b) {
                                let before = self.pending.len();
                                self.block(body, time, Some(!referenced), t35_of(&group));
                                // (DiscardPadding, signed nanoseconds: the last frame's end; an empty signed
                                // integer element is 0, as EBML says, and one over 8 bytes is none)
                                let discard =
                                    find(&group, 0x75A2).filter(|b| (1..=8).contains(&b.len())).map_or(0, |b| {
                                        let v = b.iter().fold(0i64, |v, &x| (v << 8) | i64::from(x));
                                        let bits = 64 - 8 * b.len() as u32;
                                        (v << bits) >> bits
                                    });
                                if discard > 0 && self.pending.len() > before {
                                    *self.padding.back_mut().unwrap_or(&mut 0) = discard / 1000;
                                }
                            }
                        }
                        _ => {}
                    }
                    self.at = next;
                }
            }
        }
        !self.pending.is_empty()
    }

    /// A block's frames, if it is of the track (`key`: a BlockGroup's, else a SimpleBlock's flag says).
    fn block(&mut self, body: &[u8], cluster_time: u64, key: Option<bool>, mut t35: Option<Vec<u8>>) {
        let Some((track, n)) = kompoz_video::container::vint(body, false) else { return };
        if track != self.track || body.len() < n + 3 {
            return;
        }
        let relative = i16::from_be_bytes([body[n], body[n + 1]]);
        let flags = body[n + 2];
        let key = key.unwrap_or(flags & 0x80 != 0) || self.sound;
        // (a block whose time is past what µs can count is refused, as a damaged one)
        let Some(pts_us) = self.to_us(cluster_time, relative).and_then(|us| us.checked_sub(self.delay_us)) else {
            return;
        };
        if key {
            self.seen.add(pts_us, self.cluster_at);
        }
        let Some(frames) = crate::sound::matroska::laces((flags >> 1) & 3, &body[n + 3..]) else { return };
        for (i, data) in frames.into_iter().enumerate() {
            let pts_us = match self.frame_us {
                _ if i == 0 => pts_us,
                Some(d) => match (i as i64).checked_mul(d).and_then(|after| pts_us.checked_add(after)) {
                    Some(us) => us,
                    None => break,
                },
                None if self.sound => UNKNOWN_US,
                None => pts_us,
            };
            let key = key && (i == 0 || self.sound);
            if let Some(from) = self.await_key {
                if !key || (pts_us < from && pts_us != UNKNOWN_US) {
                    continue;
                }
                self.await_key = None;
            }
            self.pending.push_back(CodedFrame { pts_us, key, data: data.to_vec(), t35: t35.take() });
            self.padding.push_back(0);
        }
    }

    /// Walks clusters past the furthest reached, their key frames noted, until one starts past `us` (or the end).
    fn walk_to(&mut self, source: &mut Source, us: i64) {
        let mut at = self.reached;
        for _ in 0..1_000_000 {
            if self.seen.last_time().is_some_and(|t| t > us) || at >= self.segment_end {
                return;
            }
            let Some(cluster) = element(source, at) else { return };
            if cluster.id != CLUSTER {
                match cluster.end() {
                    Some(end) if end > at => {
                        at = end;
                        continue;
                    }
                    _ => return,
                }
            }
            self.reached = self.reached.max(at);
            let mut time = 0u64;
            let mut inner = cluster.data;
            let end = cluster.end().unwrap_or(self.segment_end);
            while inner < end {
                let Some(e) = element(source, inner) else { return };
                if cluster.size.is_none() && TOP_LEVEL.contains(&e.id) {
                    break;
                }
                let Some(next) = e.end().filter(|n| *n > inner) else { return };
                match e.id {
                    TIMESTAMP => {
                        let b = source.read(e.data, e.size.unwrap_or(0).min(8));
                        time = b.iter().fold(0u64, |v, &x| (v << 8) | u64::from(x));
                    }
                    SIMPLE_BLOCK => {
                        let head = source.read(e.data, 16.min(e.size.unwrap_or(0)));
                        if let Some((relative, true)) = block_key(&head, self.track, self.sound)
                            && let Some(us) = self.to_us(time, relative)
                        {
                            self.seen.add(us, at);
                        }
                    }
                    BLOCK_GROUP => {
                        // (its children's headers, not the frame)
                        if let Some(relative) = self.group_key(source, e)
                            && let Some(us) = self.to_us(time, relative)
                        {
                            self.seen.add(us, at);
                        }
                    }
                    _ => {}
                }
                inner = next;
            }
            at = if cluster.size.is_some() { end } else { inner };
            self.reached = self.reached.max(at);
        }
    }

    /// A BlockGroup's block time if it is a key frame of the track.
    fn group_key(&self, source: &mut Source, group: Element) -> Option<i16> {
        let end = group.end()?;
        let mut at = group.data;
        let (mut relative, mut referenced) = (None, false);
        while at < end {
            let e = element(source, at)?;
            match e.id {
                BLOCK => {
                    relative = block_key(&source.read(e.data, 16.min(e.size?)), self.track, self.sound).map(|k| k.0)
                }
                REFERENCE_BLOCK => referenced = true,
                _ => {}
            }
            at = e.end().filter(|n| *n > at)?;
        }
        relative.filter(|_| !referenced)
    }
}

/// A block header's time and key flag, if it is of `track`.
/// (stage 18) A BlockGroup's ITU-T T.35 message beside its frame: a BlockAdditional of BlockAddID 4 (WebM's
/// HDR10+, VP9's).
fn t35_of(group: &[u8]) -> Option<Vec<u8>> {
    elements(group)
        .filter(|(id, _)| *id == 0x75A1)
        .flat_map(|(_, adds)| elements(adds).filter(|(id, _)| *id == 0xA6))
        .find(|(_, more)| number(more, 0xEE).unwrap_or(1) == 4)
        .and_then(|(_, more)| find(more, 0xA5))
        .map(<[u8]>::to_vec)
}

fn block_key(head: &[u8], track: u64, sound: bool) -> Option<(i16, bool)> {
    let (t, n) = kompoz_video::container::vint(head, false)?;
    if t != track {
        return None;
    }
    let b = head.get(n..n + 3)?;
    Some((i16::from_be_bytes([b[0], b[1]]), sound || b[2] & 0x80 != 0))
}

impl Reader for Matroska {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        if self.read(source) {
            self.given_padding = self.padding.pop_front().unwrap_or(0);
            self.pending.pop_front().map_or(SourceNext::End, SourceNext::Frame)
        } else {
            SourceNext::End
        }
    }

    fn discard_us(&self) -> i64 {
        self.given_padding
    }

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        self.pending.clear();
        self.padding.clear();
        self.cluster = None;
        let point = if self.cues.points.is_empty() {
            self.walk_to(source, us);
            self.seen.before(us)
        } else {
            self.cues.before(us)
        };
        let (time, at) = point.unwrap_or((0, self.reached.min(self.segment_end)));
        self.at = if point.is_some() { at } else { self.first_cluster(source) };
        self.await_key = Some(if point.is_some() { time } else { i64::MIN });
        Some(time)
    }
}

impl Matroska {
    /// The first cluster's place.
    fn first_cluster(&mut self, source: &mut Source) -> u64 {
        let mut at = self.segment;
        for _ in 0..256 {
            let Some(e) = element(source, at) else { break };
            if e.id == CLUSTER {
                return e.at;
            }
            match e.end() {
                Some(end) if end > at => at = end,
                _ => break,
            }
        }
        self.segment_end
    }
}

/// A Matroska video codec ID's MIME type, as Android names them.
fn video_mime(id: &str) -> Option<&'static str> {
    if let Some(codec) = VideoCodec::of_matroska(id) {
        return Some(codec.mime());
    }
    Some(match id {
        "V_MPEG4/ISO/AVC" => "video/avc",
        "V_MPEGH/ISO/HEVC" => "video/hevc",
        "V_MPEG2" => "video/mpeg2",
        "V_MS/VFW/FOURCC" => return None,
        _ if id.starts_with("V_MPEG4/ISO/") => "video/mp4v-es",
        _ => return None,
    })
}

/// What a track's Video element says of its pictures: Colour (H.273 code points, chroma siting, HDR10's metadata),
/// the display size as a pixel aspect ratio, the projection's roll as a turn.
fn hints(video: &[u8], width: u64, height: u64) -> StreamHints {
    let mut hints = StreamHints::default();
    if let Some(colour) = find(video, 0x55B0) {
        let code = |id: u32| number(colour, id).unwrap_or(2);
        hints.h273 = h273(code(0x55BB), code(0x55BA), code(0x55B1));
        let (horizontal, vertical) = (number(colour, 0x55B7).unwrap_or(0), number(colour, 0x55B8).unwrap_or(0));
        if horizontal != 0 || vertical != 0 {
            hints.chroma_siting =
                Some(ChromaSiting { horizontal_center: horizontal == 2, vertical_top: vertical == 1 });
        }
        hints.hdr = hdr_metadata(colour);
    }
    // (DisplayUnit 0: pixels; the others (centimetres, inches, an aspect ratio) say the shape alike)
    let unit = number(video, 0x54B2).unwrap_or(0);
    if let (Some(dw), Some(dh)) = (number(video, 0x54B0), number(video, 0x54BA))
        && unit != 4
        && width > 0
        && height > 0
    {
        hints.pixel_aspect = reduced(dw * height, dh * width).filter(|r| *r != (1, 1));
    }
    if let Some(projection) = find(video, 0x7670) {
        // (a flat picture's roll, counterclockwise: as probe_media reads it)
        let roll = float(projection, 0x7675).filter(|r| r.abs() <= 360.0).unwrap_or(0.0);
        hints.quarter_turns = (-(roll / 90.0).round() as i32).rem_euclid(4);
    }
    hints
}

/// A Matroska sound track for KompozR's decoders, and its CodecDelay in µs.
fn sound_stream(entry: &[u8], id: u64, codec_id: &str) -> (SoundStream, i64) {
    let audio = find(entry, 0xE1).unwrap_or(&[]);
    let bits = number(audio, 0x6264).and_then(|b| u8::try_from(b).ok()).unwrap_or(16);
    let private = find(entry, 0x63A2).unwrap_or(&[]);
    let mut rate = float(audio, 0xB5).filter(|r| *r > 0.0 && *r < 1e7).map_or(8000, |r| r as u32);
    let mut channels = number(audio, 0x9F).and_then(|c| usize::try_from(c).ok()).filter(|c| *c > 0).unwrap_or(1);
    let encoded = find(entry, 0x6D80).is_some();
    let codec = if codec_id == "A_MS/ACM" {
        // (a WAVEFORMATEX: its format tag, channels, rate, bits)
        wave_format(private).map(|(codec, r, c)| {
            rate = r;
            channels = c;
            codec
        })
    } else {
        SoundCodec::of_matroska(codec_id, bits)
    };
    let delay_us = number(entry, 0x56AA).map_or(0, |ns| (ns / 1000) as i64);
    let stream =
        SoundStream { id, codec: codec.filter(|_| !encoded), config: private.to_vec(), rate, channels, end_us: None };
    (stream, delay_us)
}

/// A WAVEFORMATEX(TENSIBLE)'s codec, rate and channels (Matroska's `A_MS/ACM`, WAV's `fmt `).
pub(super) fn wave_format(fmt: &[u8]) -> Option<(SoundCodec, u32, usize)> {
    let u16le = |o: usize| fmt.get(o..o + 2).map(|b| u16::from_le_bytes([b[0], b[1]]));
    let mut tag = u16le(0)?;
    let channels = usize::from(u16le(2)?);
    let rate = u32::from_le_bytes(fmt.get(4..8)?.try_into().ok()?);
    let align = usize::from(u16le(12)?);
    let bits = u16le(14).unwrap_or(16);
    if tag == 0xFFFE {
        // (WAVE_FORMAT_EXTENSIBLE: the sub-format GUID's first two bytes are the tag)
        tag = u16le(24)?;
    }
    if channels == 0 || rate == 0 {
        return None;
    }
    let bytes = if channels > 0 && align >= channels { (align / channels) as u8 } else { bits.div_ceil(8) as u8 };
    let bits = u8::try_from(bits).ok()?;
    let codec = match tag {
        1 => SoundCodec::Pcm(PcmFormat::Int { bits, bytes, big_endian: false, signed: bits > 8 }),
        3 => SoundCodec::Pcm(PcmFormat::Float { bits, big_endian: false }),
        6 => SoundCodec::Pcm(PcmFormat::ALaw),
        7 => SoundCodec::Pcm(PcmFormat::MuLaw),
        0x50 => SoundCodec::Mpeg { layer: 2 },
        0x55 => SoundCodec::Mpeg { layer: 3 },
        _ => return None,
    };
    Some((codec, rate, channels))
}
