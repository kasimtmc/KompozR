//! Ogg with Theora: the headers read where the file starts (the identification header by the engine: no decoder is
//! needed to demux), the duration from the stream's last page (found from the file's end), the packets put together
//! page by page as the sound streams' are (`ogg_sound`'s pages). A page's granule position names the frame its
//! last packet completes and the key frame before it; a Theora packet is a frame: each is given its number from the
//! granule position of the page that completes it, counting back. A seek starts at the page before the key frame the
//! target's page names, both pages found by an interpolated bisection over the pages' frames (as libvorbisfile
//! seeks): only the file's start, its end and a few places near the target are read — a file read by ranges (the
//! web's decoding worker) isn't read whole.

use super::ogg_sound::{Assembler, Page, header, page, resync};
use super::{Container, Demuxed, DemuxedTrack, Reader, Source, VideoStream, ticks_us};
use crate::software_video::presenter::SourceNext;
use crate::software_video::theora_id::{TheoraId as Info, is_header_packet};
use crate::software_video::{CodedFrame, StreamHints, VideoCodec, xiph_lace};
use crate::types::TrackType;
use std::collections::VecDeque;

/// How much of the file's start is read for the headers.
const HEADERS: u64 = 4 << 20;
/// Where a seek's bisection stops, reading the pages on one after another (a read of the web's ranges brings 1 MiB).
const NEAR: u64 = 256 << 10;
/// The most guesses of a seek's.
const GUESSES: usize = 40;

pub(super) struct Ogg {
    serial: u32,
    info: Info,
    /// The number of the stream's last frame (its last page's).
    last_frame: Option<i64>,
    /// The stream's packets put together from its pages.
    assembler: Assembler,
    /// The next page's place.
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
        // (the streams' first pages come first: each one's first packet says what it is; the Theora stream's three
        // headers follow, then its frames — those of the page completing the headers kept)
        let mut firsts: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut theora: Option<(u32, Assembler, Vec<Vec<u8>>)> = None;
        let mut kept: Vec<(Vec<u8>, Option<i64>)> = Vec::new();
        let mut at = 0u64;
        let limit = HEADERS.min(source.len);
        while at < limit {
            let Some(p) = page(source, at) else {
                at = resync(source, at + 1)?;
                continue;
            };
            at += p.len;
            let begins = p.flags & 2 != 0;
            if begins && theora.is_none() {
                let mut assembler = Assembler::default();
                let packets = assembler.page(&p);
                let first = packets.first().cloned().unwrap_or_default();
                if first.starts_with(b"\x80theora") {
                    theora = Some((p.serial, assembler, packets));
                    continue;
                }
                firsts.push((p.serial, first));
                continue;
            }
            if begins {
                let first = Assembler::default().page(&p).into_iter().next().unwrap_or_default();
                firsts.push((p.serial, first));
                continue;
            }
            let Some((serial, assembler, headers)) = &mut theora else { continue };
            if p.serial != *serial {
                continue;
            }
            let packets = assembler.page(&p);
            let last = packets.len().saturating_sub(1);
            for (i, packet) in packets.into_iter().enumerate() {
                if headers.len() < 3 {
                    headers.push(packet);
                } else {
                    kept.push((packet, (i == last && p.granule != -1).then_some(p.granule)));
                }
            }
            if headers.len() >= 3 {
                break;
            }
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
        let (serial, assembler, headers) = theora?;
        if headers.len() < 3 || !headers[1].starts_with(b"\x81theora") || !headers[2].starts_with(b"\x82theora") {
            return None;
        }
        let info = Info::parse(&headers[0])?;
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
            assembler,
            at,
            unnumbered: Vec::new(),
            last: None,
            ready: VecDeque::new(),
            await_key: false,
        };
        // (the packets already read: the stream's after its headers)
        for (packet, granule) in kept {
            ogg.take(packet, granule);
        }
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

    /// A packet of the stream, numbered now or when a page tells a granule position (`granule`: the page's, given
    /// with the last packet it completes).
    fn take(&mut self, packet: Vec<u8>, granule: Option<i64>) {
        if is_header_packet(&packet) {
            return;
        }
        self.unnumbered.push(packet);
        let numbered = match granule.and_then(|g| self.info.granule_frame(g)) {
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

impl Ogg {
    /// A page of the file: the stream's packets it completes taken (the page's granule position the last one's).
    fn take_page(&mut self, p: &Page) {
        if p.serial != self.serial {
            return;
        }
        let packets = self.assembler.page(p);
        let last = packets.len().saturating_sub(1);
        for (i, packet) in packets.into_iter().enumerate() {
            self.take(packet, (i == last && p.granule != -1).then_some(p.granule));
        }
    }
}

impl Reader for Ogg {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        for _ in 0..100_000 {
            if let Some(frame) = self.ready.pop_front() {
                return SourceNext::Frame(frame);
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
            let Some(p) = page(source, self.at) else {
                // (a damaged page: the next one found, the packet it was in lost)
                self.at = resync(source, self.at + 1).unwrap_or(source.len);
                self.assembler.clear();
                continue;
            };
            self.at += p.len;
            self.take_page(&p);
        }
        SourceNext::Pending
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
        self.assembler.clear();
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
        match header(source, at) {
            Some((s, granule, _, _, len)) => {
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
