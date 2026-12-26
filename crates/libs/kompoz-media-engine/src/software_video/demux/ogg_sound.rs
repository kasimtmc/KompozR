//! Ogg's sound streams (Vorbis I, Opus (RFC 7845), FLAC's Ogg mapping): their headers read where the file starts,
//! the duration from the stream's last page (found from the file's end), their packets put together page by page. A
//! page's granule position is the sample its last packet completes; each packet's own start is counted back from it
//! by the packets' lengths (Vorbis: from the block sizes, `previous/4 + this/4`; Opus: from its TOC; FLAC: its frame
//! header's block size). A seek starts at the last page that ends before its target, found by an interpolated
//! bisection over the pages' granule positions (as libvorbisfile seeks): only the file's start, its end and a few
//! places around the target are read — a file read by ranges (the web's decoding worker) isn't read whole.

use super::{Container, Demuxed, DemuxedTrack, Reader, SoundStream, Source, UNKNOWN_US, ticks_us};
use crate::software_video::presenter::SourceNext;
use crate::software_video::sound::SoundCodec;
use crate::software_video::{CodedFrame, xiph_lace};
use crate::types::TrackType;
use kompoz_media_codec::PacketLengths;
use std::collections::VecDeque;

/// How much of the file's start is read for the headers.
const HEADERS: u64 = 4 << 20;
/// Where a seek's bisection stops, reading the pages on one after another (a read of the web's ranges brings 1 MiB).
const NEAR: u64 = 256 << 10;
/// The most guesses of a seek's.
const GUESSES: usize = 40;
/// The largest packet put together.
const MAX_PACKET: usize = 16 << 20;

/// A page: its stream, granule position, flags (continued 1, first 2, last 4), lacing values and body.
pub(super) struct Page {
    pub(super) serial: u32,
    pub(super) granule: i64,
    pub(super) flags: u8,
    lacing: Vec<u8>,
    body: Vec<u8>,
    pub(super) len: u64,
}

/// A page's header at `at`: its stream, granule position, flags, lacing values and whole length.
pub(super) fn header(source: &mut Source, at: u64) -> Option<(u32, i64, u8, Vec<u8>, u64)> {
    let h = source.read(at, 27 + 255);
    if h.len() < 27 || &h[..4] != b"OggS" {
        return None;
    }
    let granule = i64::from_le_bytes(h[6..14].try_into().ok()?);
    let serial = u32::from_le_bytes(h[14..18].try_into().ok()?);
    let segments = usize::from(h[26]);
    let lacing = h.get(27..27 + segments)?.to_vec();
    let body: u64 = lacing.iter().map(|&b| u64::from(b)).sum();
    Some((serial, granule, h[5], lacing, 27 + segments as u64 + body))
}

/// The page at `at`, read whole.
pub(super) fn page(source: &mut Source, at: u64) -> Option<Page> {
    let (serial, granule, flags, lacing, len) = header(source, at)?;
    let body_at = at + 27 + lacing.len() as u64;
    let body = source.read(body_at, len - 27 - lacing.len() as u64);
    (body.len() as u64 == len - 27 - lacing.len() as u64).then_some(Page { serial, granule, flags, lacing, body, len })
}

/// The next page's place from `at` on (a damaged file's).
pub(super) fn resync(source: &mut Source, mut at: u64) -> Option<u64> {
    while at < source.len {
        let chunk = source.read(at, 64 << 10);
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

/// Packets of one stream put together from its pages' segments.
#[derive(Default)]
pub(super) struct Assembler {
    partial: Vec<u8>,
    /// The partial packet is whole from its start (not a continuation of a packet begun before reading did).
    whole: bool,
}

impl Assembler {
    /// The packets a page completes.
    pub(super) fn page(&mut self, p: &Page) -> Vec<Vec<u8>> {
        if p.flags & 1 == 0 {
            self.partial.clear();
            self.whole = true;
        }
        let mut out = Vec::new();
        let mut at = 0usize;
        for &l in &p.lacing {
            let end = (at + usize::from(l)).min(p.body.len());
            if self.partial.len() < MAX_PACKET {
                self.partial.extend_from_slice(&p.body[at..end]);
            }
            at = end;
            if l < 255 {
                let packet = std::mem::take(&mut self.partial);
                if self.whole {
                    out.push(packet);
                }
                self.whole = true;
            }
        }
        out
    }

    pub(super) fn clear(&mut self) {
        self.partial.clear();
        self.whole = false;
    }
}

/// What each codec's packets say of their lengths: Opus's TOC read here; Vorbis's block sizes and FLAC's frame
/// headers by their codec libraries (none linked: not known).
#[derive(Clone)]
enum Lengths {
    /// A codec library's (each reader its own [`fresh`](PacketLengths::fresh) one).
    Codec(std::sync::Arc<dyn PacketLengths>),
    Opus,
    None,
}

impl Lengths {
    /// A codec library's lengths of a stream of `codec` and `config`.
    fn of(codec: SoundCodec, config: &[u8]) -> Lengths {
        kompoz_media_codec::packet_lengths(codec, config).map_or(Lengths::None, |l| Lengths::Codec(l.into()))
    }
}

/// A sound stream of an Ogg file.
#[derive(Clone)]
pub(super) struct OggStream {
    pub(super) stream: SoundStream,
    serial: u32,
    /// Opus's pre-skip (taken off its granule positions).
    pre_skip: i64,
    /// The granule positions' rate.
    granule_rate: u32,
    lengths: Lengths,
    mime: &'static str,
}

impl OggStream {
    /// A granule position's time (Opus's pre-skip taken off); none for one past what µs can count.
    fn us(&self, granule: i64) -> Option<i64> {
        ticks_us(i128::from(granule) - i128::from(self.pre_skip), 1, self.granule_rate)
    }

    /// A header packet (not sound): Vorbis's three, Opus's two, Ogg FLAC's first and its metadata blocks.
    fn is_header(&self, packet: &[u8]) -> bool {
        match self.mime {
            "audio/vorbis" => packet.first().is_some_and(|b| b & 1 == 1),
            "audio/opus" => packet.starts_with(b"OpusHead") || packet.starts_with(b"OpusTags"),
            "audio/flac" => packet.first().is_some_and(|b| *b != 0xFF),
            _ => false,
        }
    }
}

/// The sound streams of an Ogg file, their headers read.
pub(super) fn streams(source: &mut Source) -> Vec<OggStream> {
    let mut found: Vec<(u32, Vec<Vec<u8>>, Assembler)> = Vec::new();
    let mut at = 0u64;
    let limit = HEADERS.min(source.len);
    while at < limit {
        let Some(p) = page(source, at) else { break };
        at += p.len;
        if p.flags & 2 != 0 {
            found.push((p.serial, Vec::new(), Assembler::default()));
        }
        let Some(f) = found.iter_mut().find(|f| f.0 == p.serial) else { continue };
        if f.1.len() < 3 {
            let packets = f.2.page(&p);
            f.1.extend(packets.into_iter().take(3));
        }
        // (every stream's headers read: the first page of sound of each comes after them)
        if found
            .iter()
            .all(|f| f.1.len() >= 3 || f.1.first().is_some_and(|h| h.starts_with(b"OpusHead")) && f.1.len() >= 2)
            && p.flags & 2 == 0
        {
            break;
        }
    }
    found.iter().filter_map(|(serial, headers, _)| stream_of(*serial, headers)).collect()
}

/// A stream from its first packets.
fn stream_of(serial: u32, headers: &[Vec<u8>]) -> Option<OggStream> {
    let first = headers.first()?;
    let id = u64::from(serial);
    let le32 = |b: &[u8], o: usize| b.get(o..o + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap_or([0; 4])));
    if first.starts_with(b"\x01vorbis") {
        let rate = le32(first, 12)?;
        let channels = usize::from(*first.get(11)?);
        let config = (headers.len() >= 3).then(|| xiph_lace(&[&headers[0], &headers[1], &headers[2]]));
        let lengths = config.as_deref().map_or(Lengths::None, |c| Lengths::of(SoundCodec::Vorbis, c));
        return Some(OggStream {
            stream: SoundStream {
                id,
                codec: config.is_some().then_some(SoundCodec::Vorbis),
                config: config.unwrap_or_default(),
                rate,
                channels,
                end_us: None,
            },
            serial,
            pre_skip: 0,
            granule_rate: rate,
            lengths,
            mime: "audio/vorbis",
        });
    }
    if first.starts_with(b"OpusHead") {
        let channels = usize::from(*first.get(9)?);
        let pre_skip = i64::from(u16::from_le_bytes(first.get(10..12)?.try_into().ok()?));
        return Some(OggStream {
            stream: SoundStream {
                id,
                codec: Some(SoundCodec::Opus),
                config: first.clone(),
                rate: 48_000,
                channels,
                end_us: None,
            },
            serial,
            pre_skip,
            granule_rate: 48_000,
            lengths: Lengths::Opus,
            mime: "audio/opus",
        });
    }
    if first.starts_with(b"\x7fFLAC") {
        // ("\x7FFLAC", version (2), header packets (2), "fLaC", STREAMINFO's block: the one block the decoder needs,
        // marked the last)
        let mut config = first.get(9..)?.to_vec();
        *config.get_mut(4)? |= 0x80;
        let info = config.get(8..42)?;
        let rate = (u32::from(info[10]) << 12) | (u32::from(info[11]) << 4) | (u32::from(info[12]) >> 4);
        let channels = usize::from((info[12] >> 1) & 7) + 1;
        let lengths = Lengths::of(SoundCodec::Flac, &config);
        return Some(OggStream {
            stream: SoundStream { id, codec: Some(SoundCodec::Flac), config, rate, channels, end_us: None },
            serial,
            pre_skip: 0,
            granule_rate: rate,
            lengths,
            mime: "audio/flac",
        });
    }
    if first.starts_with(b"Speex") {
        return Some(OggStream {
            stream: SoundStream { id, ..SoundStream::default() },
            serial,
            pre_skip: 0,
            granule_rate: 1,
            lengths: Lengths::None,
            mime: "audio/speex",
        });
    }
    None
}

/// The samples (at 48 kHz) an Opus packet decodes to, from its TOC (RFC 6716 3.1).
fn opus_samples(packet: &[u8]) -> Option<i64> {
    let toc = *packet.first()?;
    let config = toc >> 3;
    let per_frame: i64 = match config {
        0..=11 => [480, 960, 1920, 2880][usize::from(config % 4)],
        12..=15 => [480, 960][usize::from(config % 2)],
        _ => [120, 240, 480, 960][usize::from(config % 4)],
    };
    let frames = match toc & 3 {
        0 => 1,
        1 | 2 => 2,
        _ => i64::from(*packet.get(1)? & 0x3F),
    };
    Some(per_frame * frames)
}

/// The next page of stream `serial` with a granule position from `at` on (a page's start, else found), before
/// `limit`: where it is, its granule position and its length.
fn next_granule_page(source: &mut Source, mut at: u64, limit: u64, serial: u32) -> Option<(u64, i64, u64)> {
    while at < limit {
        match header(source, at) {
            Some((s, granule, _, _, len)) => {
                if s == serial && granule != -1 {
                    return Some((at, granule, len));
                }
                at += len;
            }
            None => at = resync(source, at + 1)?,
        }
    }
    None
}

/// Where the first page of stream `serial` that isn't its headers' is (its first with a granule position past 0;
/// the file's start where none is found near it).
fn data_start(source: &mut Source, serial: u32) -> u64 {
    let limit = HEADERS.min(source.len);
    let mut at = 0;
    while let Some((p, granule, len)) = next_granule_page(source, at, limit, serial) {
        if granule > 0 {
            return p;
        }
        at = p + len;
    }
    0
}

/// The granule position of stream `serial`'s last page: the pages of the file's end read (more of it where none is
/// there).
fn last_granule(source: &mut Source, serial: u32) -> Option<i64> {
    let mut window = 64u64 << 10;
    loop {
        let from = source.len.saturating_sub(window);
        let mut last = None;
        let mut at = if from == 0 { 0 } else { resync(source, from).unwrap_or(source.len) };
        while let Some((p, granule, len)) = next_granule_page(source, at, source.len, serial) {
            last = Some(granule);
            at = p + len;
        }
        if last.is_some() || from == 0 {
            return last;
        }
        window *= 4;
    }
}

/// Reads one sound stream of an Ogg file.
pub(super) struct OggSound {
    stream: OggStream,
    /// Where the first page after the stream's headers is (a seek's bisection starts there).
    data_at: u64,
    /// The time of the stream's last page (its end).
    end_us: Option<i64>,
    at: u64,
    assembler: Assembler,
    ready: VecDeque<CodedFrame>,
    /// The codec library's packet lengths of this reader (Vorbis's: a packet's length depends on the one before).
    lengths: Option<Box<dyn PacketLengths>>,
    /// Header packets are passed over at the start.
    headers_done: bool,
    /// The last granule position read.
    previous: Option<i64>,
}

impl OggSound {
    /// The reader of stream `want` (none: the first KompozR decodes, else the first), with the file's tracks.
    pub(super) fn open(source: &mut Source, streams: Vec<OggStream>, want: Option<u64>) -> Option<(OggSound, Demuxed)> {
        let chosen = match want {
            Some(id) => streams.iter().find(|s| s.stream.id == id)?.clone(),
            None => {
                streams.iter().find(|s| s.stream.codec.is_some_and(SoundCodec::decodes)).or(streams.first())?.clone()
            }
        };
        let data_at = data_start(source, chosen.serial);
        let end_us = last_granule(source, chosen.serial).and_then(|g| chosen.us(g));
        let mut sound: Vec<SoundStream> = streams.iter().map(|s| s.stream.clone()).collect();
        for s in &mut sound {
            if s.id == chosen.stream.id {
                s.end_us = end_us;
            }
        }
        let tracks = streams
            .iter()
            .map(|s| DemuxedTrack {
                id: s.stream.id,
                kind: TrackType::AUDIO,
                mime: Some(s.mime.into()),
                language: None,
                label: None,
                width: 0,
                height: 0,
                default: s.serial == chosen.serial,
            })
            .collect();
        let lengths = match &chosen.lengths {
            Lengths::Codec(l) => Some(l.fresh()),
            _ => None,
        };
        let mut stream = chosen;
        stream.stream.end_us = end_us;
        let info = Demuxed {
            container: Container::Ogg,
            webm: false,
            tracks,
            video: None,
            sound,
            duration_us: end_us.unwrap_or(0).max(0),
        };
        let reader = OggSound {
            stream,
            data_at,
            end_us,
            at: 0,
            assembler: Assembler::default(),
            ready: VecDeque::new(),
            lengths,
            headers_done: false,
            previous: None,
        };
        Some((reader, info))
    }

    /// The last page of the stream ending before `us`: where it is and its granule position (none: the target is in
    /// the stream's first page, or before). An interpolated bisection over the file (each guess where the target's
    /// time would be between what is known on either side of it), then the pages read on from near it.
    fn page_before(&self, source: &mut Source, us: i64) -> Option<(u64, i64)> {
        let serial = self.stream.serial;
        let (mut lo, mut lo_us) = (self.data_at, 0i64);
        let (mut hi, mut hi_us) = (source.len, self.end_us.unwrap_or(i64::MAX).max(1));
        let mut best: Option<(u64, i64)> = None;
        // (after two guesses past the target in a row, the next halves what is left: an uneven bitrate's
        // guesses don't stall; after one, the next is interpolated again from what that one found)
        let mut past = 0;
        for _ in 0..GUESSES {
            if hi <= lo + NEAR {
                break;
            }
            let span = (hi - lo) as f64;
            let fraction = if past < 2 && hi_us > lo_us && hi_us != i64::MAX {
                // (in f64: two times of a file may be further apart than an i64 holds)
                ((us as f64 - lo_us as f64) / (hi_us as f64 - lo_us as f64)).clamp(0.0, 1.0)
            } else {
                0.5
            };
            // (a little before where it would be: a page found after the guess still lies before the target; never
            // so near either side that the search stalls)
            let guess = lo + ((span * fraction) as u64).saturating_sub(NEAR / 4).clamp(NEAR / 8, hi - lo - NEAR / 8);
            // (a page whose granule position is past what µs can count is taken as past the target, its time
            // unknown, as the end's when the file doesn't say it)
            match next_granule_page(source, guess, hi, serial)
                .map(|(at, granule, len)| (at, granule, len, self.stream.us(granule)))
            {
                Some((at, granule, len, Some(t))) if t < us => {
                    best = Some((at, granule));
                    lo = at + len;
                    lo_us = t;
                    past = 0;
                }
                Some((_, _, _, t)) => {
                    hi = guess;
                    hi_us = t.unwrap_or(i64::MAX);
                    past += 1;
                }
                None => {
                    hi = guess;
                    past += 1;
                }
            }
        }
        // (the pages on from `lo` up to the first at or past the target)
        let mut at = lo;
        while let Some((p, granule, len)) = next_granule_page(source, at, source.len, serial) {
            if self.stream.us(granule).is_none_or(|t| t >= us) {
                break;
            }
            best = Some((p, granule));
            at = p + len;
        }
        best
    }

    /// The length in samples of each of a page's packets, where known.
    fn length(&mut self, packet: &[u8]) -> Option<i64> {
        match &self.stream.lengths {
            Lengths::Codec(_) => self.lengths.as_mut()?.length(packet),
            Lengths::Opus => opus_samples(packet),
            Lengths::None => None,
        }
    }

    fn take(&mut self, p: &Page) {
        let packets = self.assembler.page(p);
        if packets.is_empty() && p.granule != -1 {
            self.previous = Some(p.granule);
        }
        let packets: Vec<Vec<u8>> = packets
            .into_iter()
            .filter(|packet| {
                let header = self.stream.is_header(packet);
                if !header {
                    self.headers_done = true;
                }
                !header && !packet.is_empty()
            })
            .collect();
        if packets.is_empty() {
            return;
        }
        let lengths: Vec<Option<i64>> = packets.iter().map(|packet| self.length(packet)).collect();
        let mut times = vec![UNKNOWN_US; packets.len()];
        if p.flags & 4 != 0 && p.granule != -1 {
            // (the last page: counted on from the page before (its granule position may end the stream before its
            // last packet does: the end's padding, dropped); the first packet after a reset gives nothing)
            // (a time past what µs can count stays unknown; a sum past an i64 ends the count)
            let mut at = self.previous.unwrap_or(0);
            for (i, n) in lengths.iter().enumerate() {
                times[i] = self.stream.us(at).unwrap_or(UNKNOWN_US);
                match n.map(|n| at.checked_add(n)) {
                    Some(Some(next)) => at = next,
                    None if i == 0 => {}
                    _ => break,
                }
            }
        } else if p.granule != -1 {
            // (counted back from the page's granule position: each packet ends where the next starts; a first page
            // whose position is less than its packets' samples starts the stream later)
            let mut end = p.granule;
            for i in (0..packets.len()).rev() {
                let Some(start) = lengths[i].and_then(|n| end.checked_sub(n)) else { break };
                end = start;
                times[i] = self.stream.us(end).unwrap_or(UNKNOWN_US);
            }
        }
        if p.granule != -1 {
            self.previous = Some(p.granule);
        }
        for (data, pts_us) in packets.into_iter().zip(times) {
            self.ready.push_back(CodedFrame { pts_us, key: true, data, t35: None });
        }
    }
}

impl Reader for OggSound {
    fn next(&mut self, source: &mut Source) -> SourceNext {
        for _ in 0..100_000 {
            if let Some(f) = self.ready.pop_front() {
                return SourceNext::Frame(f);
            }
            if self.at >= source.len {
                return SourceNext::End;
            }
            let Some(p) = page(source, self.at) else {
                match resync(source, self.at + 1) {
                    Some(next) => {
                        self.at = next;
                        self.assembler.clear();
                        continue;
                    }
                    None => return SourceNext::End,
                }
            };
            self.at += p.len;
            if p.serial == self.stream.serial {
                self.take(&p);
            }
        }
        SourceNext::Pending
    }

    fn seek(&mut self, source: &mut Source, us: i64) -> Option<i64> {
        self.ready.clear();
        self.assembler.clear();
        if let Some(l) = &mut self.lengths {
            l.reset();
        }
        // (the last page ending before the target: reading starts after it, its granule position the time of the
        // packet that starts there)
        self.previous = None;
        let Some((at, granule)) = self.page_before(source, us) else {
            self.at = 0;
            self.assembler = Assembler::default();
            return Some(0);
        };
        // (the page itself is read for its packets' lengths: what it completes is before the target)
        self.at = at;
        self.stream.us(granule)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opus_packets_say_their_length() {
        // (config 1: SILK NB 20 ms; code 0: one frame)
        assert_eq!(opus_samples(&[1 << 3]), Some(960));
        // (config 31: CELT FB 20 ms, code 3 with 3 frames)
        assert_eq!(opus_samples(&[(31 << 3) | 3, 3]), Some(2880));
        // (config 15: hybrid FB 20 ms, code 1: two frames)
        assert_eq!(opus_samples(&[(15 << 3) | 1]), Some(1920));
        assert_eq!(opus_samples(&[]), None);
    }
}
