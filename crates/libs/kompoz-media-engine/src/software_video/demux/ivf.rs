//! IVF (libvpx's and libaom's raw stream files): a 32-byte header (the codec's FourCC, the size, the time base),
//! then each frame's size, time and data. Its frames are indexed as it opens (12 bytes of header and the first
//! bytes of each, which say whether it is a key frame), so seeks go straight to a key frame.

use super::{Container, Demuxed, DemuxedTrack, KeyIndex, Reader, Source, VideoStream, ticks_us};
use crate::software_video::presenter::SourceNext;
use crate::software_video::{CodedFrame, StreamHints, VideoCodec};
use crate::types::TrackType;

/// The most frames indexed (a day at 60 frames a second).
const MAX_FRAMES: usize = 5_184_000;

pub(super) struct Ivf {
    codec: VideoCodec,
    /// Each frame: where its data is, its size, its time in µs.
    frames: Vec<(u64, u32, i64)>,
    keys: KeyIndex,
    next: usize,
}

impl Ivf {
    pub(super) fn open(source: &mut Source) -> Option<(Ivf, Demuxed)> {
        let h = source.read(0, 32);
        if h.len() < 32 || &h[..4] != b"DKIF" {
            return None;
        }
        let le16 = |at: usize| u16::from_le_bytes([h[at], h[at + 1]]);
        let le32 = |at: usize| u32::from_le_bytes([h[at], h[at + 1], h[at + 2], h[at + 3]]);
        let header_size = u64::from(le16(6)).max(32);
        let fourcc: [u8; 4] = h[8..12].try_into().ok()?;
        let codec = VideoCodec::of_fourcc(&fourcc);
        let (width, height) = (i32::from(le16(12)), i32::from(le16(14)));
        // (a time base of `numerator / denominator` seconds: libvpx's and FFmpeg's are 1 / the frame rate)
        let (denominator, numerator) = (le32(16).max(1), u64::from(le32(20)).max(1));
        let mut frames = Vec::new();
        let mut keys = KeyIndex::default();
        let mut at = header_size;
        while frames.len() < MAX_FRAMES {
            let fh = source.read(at, 12 + 64);
            if fh.len() < 12 {
                break;
            }
            let size = u32::from_le_bytes([fh[0], fh[1], fh[2], fh[3]]);
            let pts = i64::from_le_bytes(fh[4..12].try_into().ok()?);
            if at + 12 + u64::from(size) > source.len {
                break;
            }
            // (a frame whose time is past what µs can count ends the index, as one whose data runs past the end)
            let Some(us) = ticks_us(i128::from(pts), numerator, denominator) else { break };
            if codec.is_some_and(|c| c.is_key_frame(&fh[12..])) {
                keys.add(us, frames.len() as u64);
            }
            frames.push((at + 12, size, us));
            at += 12 + u64::from(size);
        }
        // (the first two frames' times apart: a frame's duration, unless further apart than an i64 of µs, when no
        // frame rate is said; the last frame's end is the duration, at most the furthest time there is)
        let step = frames.windows(2).next().and_then(|w| w[1].2.checked_sub(w[0].2)).unwrap_or(0).max(0);
        let duration_us = frames.last().map_or(0, |f| f.2.saturating_add(step));
        let frame_rate = (step > 0).then_some((1e6 / step as f64) as f32);
        let video =
            VideoStream { id: 1, codec, config: Vec::new(), hints: StreamHints::default(), width, height, frame_rate };
        let track = DemuxedTrack {
            id: 1,
            kind: TrackType::VIDEO,
            mime: codec.map(|c| c.mime().to_string()),
            language: None,
            label: None,
            width,
            height,
            default: true,
        };
        let info = Demuxed {
            container: Container::Ivf,
            webm: false,
            tracks: vec![track],
            video: Some(video),
            sound: Vec::new(),
            duration_us,
        };
        Some((Ivf { codec: codec.unwrap_or(VideoCodec::Vp8), frames, keys, next: 0 }, info))
    }
}

impl Reader for Ivf {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        let Some(&(at, size, pts_us)) = self.frames.get(self.next) else { return SourceNext::End };
        self.next += 1;
        let data = source.read(at, u64::from(size));
        let key = self.codec.is_key_frame(&data);
        SourceNext::Frame(CodedFrame { pts_us, key, data, t35: None })
    }

    fn seek(&mut self, _: &mut Source, us: i64) -> Option<i64> {
        let (time, index) = self.keys.before(us).unwrap_or((0, 0));
        self.next = index as usize;
        Some(time)
    }
}
