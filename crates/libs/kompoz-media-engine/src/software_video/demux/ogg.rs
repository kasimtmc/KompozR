//! Ogg with Theora: the headers read where the file starts, the duration from the stream's last page (found from the
//! file's end), the packets put together by kompoz-theora's Ogg reader. A page's granule position names the frame its
//! last packet completes and the key frame before it; a Theora packet is a frame: each is given its number from the
//! granule position of the page that completes it, counting back. A seek starts at the page before the key frame the
//! target's page names, both pages found by an interpolated bisection over the pages' frames (as libvorbisfile
//! seeks): only the file's start, its end and a few places near the target are read — a file read by ranges (the
//! web's decoding worker) isn't read whole.

use super::{Container, Demuxed, DemuxedTrack, Reader, Source, VideoStream, ticks_us};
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
/// Where a seek's bisection stops, reading the pages on one after another (a read of the web's ranges brings 1 MiB).
const NEAR: u64 = 256 << 10;
/// The most guesses of a seek's.
const GUESSES: usize = 40;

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
    /// The number of the stream's last frame (its last page's).
    last_frame: Option<i64>,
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
        let (num, den) = info.frame_rate;
        let last_frame = last_frames(source, serial, &info).map(|f| f.0);
        let duration_us = last_frame.and_then(|f| frame_us(f + 1, num, den)).unwrap_or(0);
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
            frame_rate: (num > 0 && den > 0).then_some(num as f32 / den as f32),
        };
        let mut ogg = Ogg {
            serial,
            info,
            last_frame,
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

    fn us(&self, frame: i64) -> Option<i64> {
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
            // (a frame whose time is past what µs can count is refused)
            let Some(pts_us) = self.us(frame) else { continue };
            self.ready.push_back(CodedFrame { pts_us, key, data, t35: None });
        }
    }
}

/// Frame `frame`'s time at `num / den` frames a second (none of them: 0); none past what µs can count.
fn frame_us(frame: i64, num: u32, den: u32) -> Option<i64> {
    if num == 0 {
        return Some(0);
    }
    ticks_us(i128::from(frame), u64::from(den), num)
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
                        let Some(pts_us) = self.us(first + i as i64) else { continue };
                        self.ready.push_back(CodedFrame { pts_us, key, data, t35: None });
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

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        let (num, den) = self.info.frame_rate;
        // (a time past the furthest frame number there is: the last frame before it is sought)
        let target = if den == 0 {
            0
        } else {
            i64::try_from(i128::from(us.max(0)) * i128::from(num) / (i128::from(den) * 1_000_000)).unwrap_or(i64::MAX)
        };
        // (the last page whose frame isn't past the target names the key frame before it)
        let key = self.last_page(source, target).map_or(0, |p| p.2);
        // (reading starts at the last page that ends before the key frame: the key frame's packet starts in it or
        // after it)
        let start = if key > 0 { self.last_page(source, key - 1).map_or(0, |p| p.0) } else { 0 };
        self.reader = OggReader::new();
        self.at = start;
        self.unnumbered.clear();
        self.ready.clear();
        self.last = None;
        self.await_key = true;
        self.us(key)
    }
}

impl Ogg {
    /// The last page of the stream whose frame is at or before `frame`: where it is, its frame and the key frame
    /// before it (none: none is). An interpolated bisection over the file (each guess where the frame would be
    /// between what is known on either side of it), then the pages read on from near it.
    fn last_page(&self, source: &mut Source, frame: i64) -> Option<(u64, i64, i64)> {
        let (serial, info) = (self.serial, &self.info);
        let (mut lo, mut lo_f) = (0u64, 0i64);
        let (mut hi, mut hi_f) = (source.len, self.last_frame.map(|f| f + 1));
        let mut best = None;
        // (after two guesses past the frame in a row, the next halves what is left: an uneven bitrate's
        // guesses don't stall; after one, the next is interpolated again from what that one found)
        let mut past = 0;
        for _ in 0..GUESSES {
            if hi <= lo + NEAR {
                break;
            }
            let span = (hi - lo) as f64;
            let fraction = match hi_f {
                Some(h) if past < 2 && h > lo_f => ((frame - lo_f) as f64 / (h - lo_f) as f64).clamp(0.0, 1.0),
                _ => 0.5,
            };
            // (a little before where it would be; never so near either side that the search stalls)
            let guess = lo + ((span * fraction) as u64).saturating_sub(NEAR / 4).clamp(NEAR / 8, hi - lo - NEAR / 8);
            match next_frame_page(source, guess, hi, serial, info) {
                Some((at, (f, key), len)) if f <= frame => {
                    best = Some((at, f, key));
                    lo = at + len;
                    lo_f = f;
                    past = 0;
                }
                Some((_, (f, _), _)) => {
                    hi = guess;
                    hi_f = Some(f);
                    past += 1;
                }
                None => {
                    hi = guess;
                    past += 1;
                }
            }
        }
        // (the pages on from `lo` up to the first past the frame)
        let mut at = lo;
        while let Some((p, (f, key), len)) = next_frame_page(source, at, source.len, serial, info) {
            if f > frame {
                break;
            }
            best = Some((p, f, key));
            at = p + len;
        }
        best
    }
}

/// The next page of stream `serial` that names a frame, from `at` on (a page's start, else found), before `limit`:
/// where it is, its frame and the key frame before it, its length.
fn next_frame_page(
    source: &mut Source,
    mut at: u64,
    limit: u64,
    serial: u32,
    info: &Info,
) -> Option<(u64, (i64, i64), u64)> {
    while at < limit {
        match page(source, at) {
            Some((s, granule, len)) => {
                if s == serial
                    && granule != -1
                    && let Some(f) = frames(info, granule)
                {
                    return Some((at, f, len));
                }
                at += len;
            }
            None => at = resync(source, at + 1)?,
        }
    }
    None
}

/// The frame of stream `serial`'s last page and the key frame before it: the pages of the file's end read (more of
/// it where none is there).
fn last_frames(source: &mut Source, serial: u32, info: &Info) -> Option<(i64, i64)> {
    let mut window = 64u64 << 10;
    loop {
        let from = source.len.saturating_sub(window);
        let mut last = None;
        let mut at = if from == 0 { 0 } else { resync(source, from).unwrap_or(source.len) };
        while let Some((p, f, len)) = next_frame_page(source, at, source.len, serial, info) {
            last = Some(f);
            at = p + len;
        }
        if last.is_some() || from == 0 {
            return last;
        }
        window *= 4;
    }
}

/// The frame a granule position names and the key frame before it (Theora 3.2.1 and later count from 1).
fn frames(info: &Info, granule: i64) -> Option<(i64, i64)> {
    let frame = info.granule_frame(granule)?;
    let one = i64::from(info.version >= (3, 2, 1));
    let key = (granule >> u32::from(info.keyframe_granule_shift)) - one;
    Some((frame, key.clamp(0, frame.max(0))))
}
