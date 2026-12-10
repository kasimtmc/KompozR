//! Ogg with Theora: the pages' headers indexed as the file opens (where each page is, its stream, its granule
//! position: the frame its last packet completes and the key frame before it), the packets put together by
//! kompoz-theora's Ogg reader. A Theora packet is a frame: each is given its number from the granule position of
//! the page that completes it, counting back. A seek starts at the page before the key frame the target's page
//! names.

use super::{Container, Demuxed, DemuxedTrack, Reader, Source, VideoStream};
use crate::software_video::presenter::SourceNext;
use crate::software_video::{CodedFrame, StreamHints, VideoCodec, xiph_lace};
use crate::types::TrackType;
use kompoz_theora::Info;
use kompoz_theora::ogg::{OggPacket, OggReader};
use std::collections::VecDeque;

/// How much of the file's start is read for the headers.
const HEADERS: u64 = 4 << 20;
/// How much is read at a time.
const CHUNK: u64 = 64 << 10;
/// The most pages indexed.
const MAX_PAGES: usize = 4_000_000;

/// A page's header: where it is, its stream, its granule position, its length.
fn page(source: &mut Source, at: u64) -> Option<(u32, i64, u64)> {
    let h = source.read(at, 27 + 255);
    if h.len() < 27 || &h[..4] != b"OggS" {
        return None;
    }
    let granule = i64::from_le_bytes(h[6..14].try_into().ok()?);
    let serial = u32::from_le_bytes(h[14..18].try_into().ok()?);
    let segments = usize::from(h[26]);
    let table = h.get(27..27 + segments)?;
    let body: u64 = table.iter().map(|&b| u64::from(b)).sum();
    Some((serial, granule, 27 + segments as u64 + body))
}

pub(super) struct Ogg {
    serial: u32,
    info: Info,
    /// Our stream's pages: where each is, and the frame its granule position names and the key frame before it
    /// (none: no packet ends there).
    pages: Vec<(u64, Option<(i64, i64)>)>,
    reader: OggReader,
    at: u64,
    /// Packets of the stream not yet numbered (no page has told a granule position since).
    unnumbered: Vec<Vec<u8>>,
    /// The number of the last frame given.
    last: Option<i64>,
    ready: VecDeque<CodedFrame>,
    await_key: bool,
}

impl Ogg {
    pub(super) fn open(source: &mut Source) -> Option<(Ogg, Demuxed)> {
        let mut reader = OggReader::new();
        let mut at = 0u64;
        let mut firsts: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut kept: Vec<OggPacket> = Vec::new();
        let headers = loop {
            if at >= HEADERS.min(source.len) {
                break None;
            }
            reader.push(&source.read(at, CHUNK));
            at += CHUNK;
            if let Some(found) = reader.theora_headers() {
                break Some(found);
            }
        };
        while let Some(p) = reader.next_packet() {
            if p.first {
                firsts.push((p.serial, p.data.clone()));
            }
            kept.push(p);
        }
        let mut tracks = Vec::new();
        for (serial, data) in &firsts {
            let mime = if data.starts_with(b"\x01vorbis") {
                "audio/vorbis"
            } else if data.starts_with(b"OpusHead") {
                "audio/opus"
            } else if data.starts_with(b"\x7fFLAC") {
                "audio/flac"
            } else if data.starts_with(b"Speex") {
                "audio/speex"
            } else {
                continue;
            };
            tracks.push(DemuxedTrack {
                id: u64::from(*serial),
                kind: TrackType::AUDIO,
                mime: Some(mime.into()),
                language: None,
                label: None,
                width: 0,
                height: 0,
                default: true,
            });
        }
        let (serial, headers) = headers?;
        let decoder = kompoz_theora::TheoraDecoder::new(headers.iter().map(Vec::as_slice)).ok()?;
        let info = decoder.info().clone();
        let (width, height) = (info.picture_width as i32, info.picture_height as i32);
        tracks.insert(
            0,
            DemuxedTrack {
                id: u64::from(serial),
                kind: TrackType::VIDEO,
                mime: Some(VideoCodec::Theora.mime().into()),
                language: None,
                label: None,
                width,
                height,
                default: true,
            },
        );
        // (the pages of the stream, all of the file walked by their headers)
        let mut pages = Vec::new();
        let mut p = 0u64;
        while pages.len() < MAX_PAGES {
            let Some((s, granule, len)) = page(source, p) else {
                // (damage: the next page looked for)
                let Some(next) = resync(source, p + 1) else { break };
                p = next;
                continue;
            };
            if s == serial {
                pages.push((p, frames(&info, granule)));
            }
            p += len;
        }
        let (num, den) = info.frame_rate;
        let last_frame = pages.iter().rev().find_map(|p| p.1).map(|f| f.0);
        let duration_us = last_frame.map_or(0, |f| frame_us(f + 1, num, den));
        let pixel_aspect =
            (info.pixel_aspect.0 > 0 && info.pixel_aspect.1 > 0 && info.pixel_aspect.0 != info.pixel_aspect.1)
                .then_some(info.pixel_aspect);
        let video = VideoStream {
            id: u64::from(serial),
            codec: Some(VideoCodec::Theora),
            config: xiph_lace(&[&headers[0], &headers[1], &headers[2]]),
            hints: StreamHints { pixel_aspect, ..StreamHints::default() },
            width,
            height,
            frame_rate: (num > 0 && den > 0).then(|| num as f32 / den as f32),
        };
        let mut ogg = Ogg {
            serial,
            info,
            pages,
            reader: OggReader::new(),
            at: 0,
            unnumbered: Vec::new(),
            last: None,
            ready: VecDeque::new(),
            await_key: false,
        };
        // (the packets already read: the stream's after its headers)
        for p in kept {
            ogg.take(p);
        }
        ogg.reader = reader;
        ogg.at = at;
        let demuxed = Demuxed {
            container: Container::Ogg,
            webm: false,
            tracks,
            video: Some(video),
            sound: Vec::new(),
            duration_us,
        };
        Some((ogg, demuxed))
    }

    fn us(&self, frame: i64) -> i64 {
        frame_us(frame, self.info.frame_rate.0, self.info.frame_rate.1)
    }

    /// A packet of the file: the stream's numbered (now, or when a page tells its granule position).
    fn take(&mut self, p: OggPacket) {
        if p.serial != self.serial || kompoz_theora::is_header_packet(&p.data) {
            return;
        }
        self.unnumbered.push(p.data);
        let numbered = match p.granule_position.and_then(|g| self.info.granule_frame(g)) {
            Some(frame) => Some(frame + 1 - self.unnumbered.len() as i64),
            None => self.last.map(|l| l + 1 - (self.unnumbered.len() as i64 - 1)),
        };
        let Some(first) = numbered else { return };
        for (i, data) in std::mem::take(&mut self.unnumbered).into_iter().enumerate() {
            let frame = first + i as i64;
            self.last = Some(frame);
            let key = VideoCodec::Theora.is_key_frame(&data);
            if self.await_key && !key {
                continue;
            }
            self.await_key = false;
            self.ready.push_back(CodedFrame { pts_us: self.us(frame), key, data, t35: None });
        }
    }
}

fn frame_us(frame: i64, num: u32, den: u32) -> i64 {
    if num == 0 {
        return 0;
    }
    (i128::from(frame) * i128::from(den) * 1_000_000 / i128::from(num)) as i64
}

/// The next page's place from `at` on (a damaged file's).
fn resync(source: &mut Source, mut at: u64) -> Option<u64> {
    while at < source.len {
        let chunk = source.read(at, CHUNK);
        if chunk.len() < 4 {
            return None;
        }
        if let Some(i) = chunk.windows(4).position(|w| w == b"OggS") {
            return Some(at + i as u64);
        }
        at += chunk.len() as u64 - 3;
    }
    None
}

impl Reader for Ogg {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        loop {
            if let Some(frame) = self.ready.pop_front() {
                return SourceNext::Frame(frame);
            }
            while let Some(p) = self.reader.next_packet() {
                self.take(p);
            }
            if !self.ready.is_empty() {
                continue;
            }
            if self.at >= source.len {
                // (packets no page numbered: after the last known frame)
                if !self.unnumbered.is_empty() && self.last.is_some() {
                    let first = self.last.unwrap_or(0) + 1;
                    for (i, data) in std::mem::take(&mut self.unnumbered).into_iter().enumerate() {
                        let key = VideoCodec::Theora.is_key_frame(&data);
                        self.ready.push_back(CodedFrame { pts_us: self.us(first + i as i64), key, data, t35: None });
                    }
                    continue;
                }
                return SourceNext::End;
            }
            let chunk = source.read(self.at, CHUNK);
            if chunk.is_empty() {
                self.at = source.len;
                continue;
            }
            self.at += chunk.len() as u64;
            self.reader.push(&chunk);
        }
    }

    fn seek(&mut self, _: &mut Source, us: i64) -> Option<i64> {
        let (num, den) = self.info.frame_rate;
        let target =
            if den == 0 { 0 } else { (i128::from(us.max(0)) * i128::from(num) / (i128::from(den) * 1_000_000)) as i64 };
        // (the last page whose frame isn't past the target names the key frame before it)
        let key = self.pages.iter().rev().filter_map(|p| p.1).find(|f| f.0 <= target).map_or(0, |f| f.1);
        // (reading starts at the last page that ends before the key frame: the key frame's packet starts in it or
        // after it)
        let start = self.pages.iter().rev().find(|p| p.1.is_some_and(|f| f.0 < key)).map_or(0, |p| p.0);
        self.reader = OggReader::new();
        self.at = start;
        self.unnumbered.clear();
        self.ready.clear();
        self.last = None;
        self.await_key = true;
        Some(self.us(key))
    }
}

/// The frame a granule position names and the key frame before it (Theora 3.2.1 and later count from 1).
fn frames(info: &Info, granule: i64) -> Option<(i64, i64)> {
    let frame = info.granule_frame(granule)?;
    let one = i64::from(info.version >= (3, 2, 1));
    let key = (granule >> u32::from(info.keyframe_granule_shift)) - one;
    Some((frame, key.clamp(0, frame.max(0))))
}
