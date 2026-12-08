//! MPEG transport streams (ISO 13818-1; Blu-ray's with 4 bytes before each packet, DVB's with 16 after it): the packets,
//! the tables that say what a file carries, what the first of its streams' data says of them, and one sound track's
//! frames.

use super::frames::{Coding, Framer, Header, Unit, adts_config, dts_without_core};
use super::{DTS_EXPRESS, Step, bisect};
use crate::probe::bcp47;
use kompoz_graphics::video::container::ByteSource;

/// A packet, as every layout has it.
const PACKET: usize = 188;
/// What is read at once.
const CHUNK: usize = 64 * 1024;
/// Times are counted in 33 bits of 90 kHz ticks.
const CLOCK: i64 = 1 << 33;
/// The most programmes looked for, and streams of one.
const MAX_PROGRAMMES: usize = 256;
const MAX_STREAMS: usize = 256;
/// How much of a picture's data is kept: what comes before the picture itself.
const PICTURE_HEAD: usize = 64 * 1024;

/// Ticks from `zero` to `time`, whose count may have started again between them (up to 6.6 hours before it, 19.9 after).
pub fn since(zero: i64, time: i64) -> i64 {
    let ticks = time.wrapping_sub(zero).rem_euclid(CLOCK);
    if ticks >= CLOCK - (1 << 31) { ticks - CLOCK } else { ticks }
}

/// Ticks in µs, as MediaExtractor rounds them.
pub fn micros(ticks: i64) -> i64 {
    ticks * 100 / 9
}

/// How a file's packets lie.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// From one packet to the next: 188, 192 or 204 bytes.
    stride: usize,
    /// The first one.
    start: u64,
}

/// How the packets of a file starting with `head` lie (a kilobyte of it tells), none if it has none.
pub fn layout(head: &[u8]) -> Option<Layout> {
    [PACKET, 192, 204].into_iter().find_map(|stride| {
        let start = (0..stride.min(head.len())).find(|&start| {
            let mut syncs = head[start..].iter().step_by(stride).take(5);
            let there = syncs.len();
            there >= 3 && syncs.all(|b| *b == 0x47)
        })?;
        Some(Layout { stride, start: start as u64 })
    })
}

/// A packet's header, and its data.
struct Packet<'a> {
    pid: u16,
    /// Something (a table, a PES packet) starts in it.
    starts: bool,
    counter: u8,
    data: &'a [u8],
}

/// The packet in `b` (none without data, damaged or scrambled).
fn packet(b: &[u8; PACKET]) -> Option<Packet<'_>> {
    if b[0] != 0x47 || b[1] & 0x80 != 0 || b[3] & 0xD0 != 0x10 {
        return None;
    }
    let at = if b[3] & 0x20 != 0 { 5 + usize::from(b[4]) } else { 4 };
    let data = b.get(at..).filter(|d| !d.is_empty())?;
    Some(Packet { pid: u16::from_be_bytes([b[1] & 0x1f, b[2]]), starts: b[1] & 0x40 != 0, counter: b[3] & 15, data })
}

/// A PES packet's start: its time, and where its data starts.
fn pes(b: &[u8]) -> Option<(Option<i64>, usize)> {
    if b.len() < 9 || b[..3] != [0, 0, 1] || b[6] & 0xC0 != 0x80 {
        return None;
    }
    let time = (b[7] & 0x80 != 0).then(|| b.get(9..14)).flatten().map(|t| {
        let t = |i: usize| i64::from(t[i]);
        ((t(0) >> 1 & 7) << 30) | (t(1) << 22) | ((t(2) >> 1) << 15) | (t(3) << 7) | (t(4) >> 1)
    });
    Some((time, (9 + usize::from(b[8])).min(b.len())))
}

/// The packets of a file one after another, found again where bytes between them were lost.
pub struct Packets {
    layout: Layout,
    /// Where the next one is looked for.
    at: u64,
    chunk: Vec<u8>,
    chunk_at: u64,
}

impl Packets {
    pub fn new(layout: Layout, at: u64) -> Packets {
        Packets { layout, at, chunk: Vec::new(), chunk_at: 0 }
    }

    fn move_to(&mut self, at: u64) {
        self.at = at;
    }

    /// The bytes from `at` on that are in memory, at least `want` unless the file ends.
    fn bytes(&mut self, source: &mut dyn ByteSource, want: usize) -> &[u8] {
        let have =
            |c: &Packets| c.at.checked_sub(c.chunk_at).filter(|n| *n <= c.chunk.len() as u64).map(|n| n as usize);
        if have(self).is_none_or(|from| self.chunk.len() - from < want) {
            self.chunk.resize(CHUNK, 0);
            let n = source.read_at(self.at, &mut self.chunk).min(CHUNK);
            self.chunk.truncate(n);
            self.chunk_at = self.at;
        }
        &self.chunk[(self.at - self.chunk_at) as usize..]
    }

    /// The next packet and where it is (empty where a stretch of the file has none); none at the end.
    fn next(&mut self, source: &mut dyn ByteSource) -> Option<(u64, [u8; PACKET])> {
        let stride = self.layout.stride;
        let mut b = self.bytes(source, PACKET);
        if b.len() < PACKET {
            return None;
        }
        if b[0] != 0x47 {
            // (two packets in a row, or the file's last)
            b = self.bytes(source, 2 * stride + 1);
            let last = b.len().checked_sub(PACKET)?;
            let found = (1..=last).find(|&i| b[i] == 0x47 && b.get(i + stride).is_none_or(|n| *n == 0x47));
            self.at += found.unwrap_or(last + 1) as u64;
            return Some((self.at, [0; PACKET]));
        }
        let out = b[..PACKET].try_into().ok()?;
        let at = self.at;
        self.at += stride as u64;
        Some((at, out))
    }
}

/// A table's sections, put together from packets.
#[derive(Default)]
struct Sections(Vec<u8>);

impl Sections {
    fn push(&mut self, p: &Packet, found: &mut dyn FnMut(&[u8])) {
        let mut data = p.data;
        if p.starts {
            // (what ends the section before, then a new one)
            let pointer = usize::from(data[0]);
            let Some((before, after)) = data.get(1..).and_then(|d| d.split_at_checked(pointer)) else {
                return self.0.clear();
            };
            if !self.0.is_empty() {
                self.0.extend_from_slice(before);
                self.whole(found);
            }
            self.0.clear();
            data = after;
        } else if self.0.is_empty() {
            return;
        }
        self.0.extend_from_slice(data);
        self.whole(found);
    }

    /// The sections that are all there, taken out.
    fn whole(&mut self, found: &mut dyn FnMut(&[u8])) {
        while self.0.len() >= 3 {
            let size = 3 + (usize::from(self.0[1] & 15) << 8 | usize::from(self.0[2]));
            if self.0[0] == 0xFF {
                // (filling)
                self.0.clear();
            }
            if self.0.len() < size {
                return;
            }
            found(&self.0[..size]);
            self.0.drain(..size);
        }
    }
}

/// A section's number (a stream's, a programme's) and its body, its checksum left out, if it is table `id` and in use.
fn table(section: &[u8], id: u8) -> Option<(u16, &[u8])> {
    let body = section.get(8..section.len().checked_sub(4)?)?;
    (section[0] == id && section[5] & 1 == 1).then(|| (u16::from_be_bytes([section[3], section[4]]), body))
}

fn descriptors(data: &[u8]) -> impl Iterator<Item = (u8, &[u8])> {
    let mut rest = data;
    std::iter::from_fn(move || {
        let (&tag, &size) = (rest.first()?, rest.get(1)?);
        let body = rest.get(2..2 + usize::from(size))?;
        rest = &rest[2 + body.len()..];
        Some((tag, body))
    })
}

/// What kind of data a stream is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Video,
    Audio,
    Text,
}

/// A stream of the programme a file plays.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub pid: u16,
    pub kind: Kind,
    /// Its codec's MIME type, where it has one.
    pub mime: Option<&'static str>,
    pub coding: Option<Coding>,
    pub language: Option<String>,
    /// Dolby Vision's configuration, as MP4's `dvcC` has it.
    pub dolby_vision: Option<Vec<u8>>,
    /// Its type means other things too: it is this if its data says so.
    unsure: bool,
    /// Sound's first frame, and the configuration its decoder needs.
    pub header: Option<Header>,
    pub config: Vec<u8>,
    /// The first time it says.
    pub first: Option<i64>,
}

/// The stream of type `kind` the map describes with `info` (`bluray`: the map says it is Blu-ray's).
fn stream(kind: u8, pid: u16, info: &[u8], bluray: bool) -> Option<Stream> {
    use Coding::{Aac, Ac3, Dts, Mpeg};
    use Kind::{Audio, Text, Video};
    let has = |tag: u8| descriptors(info).any(|d| d.0 == tag);
    // (DVB's extension descriptor: its own tag first)
    let extended = |tag: u8| descriptors(info).any(|d| d.0 == 0x7F && d.1.first() == Some(&tag));
    let registered = descriptors(info).filter(|d| d.0 == 0x05).find_map(|d| d.1.first_chunk::<4>());
    let bluray = bluray || registered == Some(b"HDMV");
    // (the number of a teletext page for subtitles: kinds 2 and 5)
    let teletext = descriptors(info)
        .filter(|d| d.0 == 0x56)
        .find_map(|d| d.1.as_chunks::<5>().0.iter().find(|p| matches!(p[3] >> 3, 2 | 5)).map(|p| &p[..3]));
    let mut unsure = false;
    let (kind, mime, coding) = match (kind, registered) {
        (0x01, _) => (Video, Some("video/mpeg"), None),
        (0x02, _) => (Video, Some("video/mpeg2"), None),
        (0x80, _) if !bluray => {
            unsure = true;
            (Video, Some("video/mpeg2"), None)
        }
        (0x10, _) => (Video, Some("video/mp4v-es"), None),
        (0x1B, _) => (Video, Some("video/avc"), None),
        (0x24, _) | (0x06, Some(b"HEVC")) => (Video, Some("video/hevc"), None),
        (0x33, _) => (Video, Some("video/vvc"), None),
        (0x06, Some(b"AV01")) => (Video, Some("video/av01"), None),
        (0xEA, _) | (0x06, Some(b"VC-1")) => (Video, Some("video/wvc1"), None),
        (0x03 | 0x04, _) => (Audio, Some("audio/mpeg"), Some(Mpeg)),
        (0x0F, _) => (Audio, Some("audio/mp4a-latm"), Some(Aac)),
        (0x11, _) => (Audio, Some("audio/mp4a-latm"), None),
        (0x80, _) => (Audio, Some("audio/raw"), None),
        (0x2D | 0x2E, _) => (Audio, Some("audio/mhm1"), None),
        // (registered as something else: that)
        (_, Some(b"AC-3")) => (Audio, Some("audio/ac3"), Some(Ac3)),
        (_, Some(b"EAC3")) => (Audio, Some("audio/eac3"), Some(Ac3)),
        (_, Some(b"DTS1" | b"DTS2" | b"DTS3")) => (Audio, Some("audio/vnd.dts"), Some(Dts)),
        (_, Some(b"DTSH")) => (Audio, Some("audio/vnd.dts.hd"), Some(Dts)),
        (_, Some(b"AC-4")) => (Audio, Some("audio/ac4"), None),
        (_, Some(b"Opus")) => (Audio, Some("audio/opus"), None),
        (0x81, _) => (Audio, Some("audio/ac3"), Some(Ac3)),
        (0x84 | 0xA1, _) if bluray => (Audio, Some("audio/eac3"), Some(Ac3)),
        (0x87, _) => (Audio, Some("audio/eac3"), Some(Ac3)),
        (0x82, _) => {
            // (American cable's subtitles are of this type as well, and DTS is written without a registration)
            unsure = !bluray;
            (Audio, Some("audio/vnd.dts"), Some(Dts))
        }
        (0x8A, _) => (Audio, Some("audio/vnd.dts"), Some(Dts)),
        (0x85 | 0x86 | 0xA2, _) if bluray => (Audio, Some("audio/vnd.dts.hd"), Some(Dts)),
        (0x88, _) => (Audio, Some("audio/vnd.dts.hd"), Some(Dts)),
        (0x83, _) if bluray => (Audio, Some("audio/true-hd"), None),
        (0x90, _) if bluray => (Text, Some("application/pgs"), None),
        (0x06, _) if has(0x6A) => (Audio, Some("audio/ac3"), Some(Ac3)),
        (0x06, _) if has(0x7A) => (Audio, Some("audio/eac3"), Some(Ac3)),
        (0x06, _) if has(0x7B) => (Audio, Some("audio/vnd.dts"), Some(Dts)),
        (0x06, _) if extended(0x0E) => (Audio, Some("audio/vnd.dts.hd"), Some(Dts)),
        (0x06, _) if extended(0x15) => (Audio, Some("audio/ac4"), None),
        (0x06, _) if has(0x7C) => (Audio, Some("audio/mp4a-latm"), Some(Aac)),
        (0x06, _) if has(0x59) => (Text, Some("application/dvbsubs"), None),
        (0x06, _) if teletext.is_some() => (Text, None, None),
        _ => return None,
    };
    let language = descriptors(info).find(|d| matches!(d.0, 0x0A | 0x59)).and_then(|d| d.1.get(..3)).or(teletext);
    let language = language.and_then(|l| std::str::from_utf8(l).ok()).and_then(bcp47);
    // (Dolby Vision's descriptor is laid out as `dvcC` is, but for the base layer's PID where that is another stream)
    let dolby_vision = descriptors(info).find(|d| d.0 == 0xB0 && d.1.len() >= 5).map(|(_, d)| {
        let compatibility = if d[3] & 1 == 1 { d[4] } else { d.get(6).copied().unwrap_or(0) };
        vec![d[0], d[1], d[2], d[3], compatibility]
    });
    let (header, config, first) = (None, Vec::new(), None);
    Some(Stream { pid, kind, mime, coding, language, dolby_vision, unsure, header, config, first })
}

/// A programme's streams, as its map lists them.
fn programme(map: &[u8], bluray: bool) -> Option<Vec<Stream>> {
    let size = |at: usize| Some(usize::from(u16::from_be_bytes([map.get(at)? & 15, *map.get(at + 1)?])));
    let info = map.get(4..4 + size(2)?)?;
    let bluray = bluray || descriptors(info).any(|d| d.0 == 0x05 && d.1.starts_with(b"HDMV"));
    let mut at = 4 + info.len();
    let mut out: Vec<Stream> = Vec::new();
    while out.len() < MAX_STREAMS
        && let Some(entry) = map.get(at..at + 5)
        && let Some(info) = size(at + 3).and_then(|n| map.get(at + 5..at + 5 + n))
    {
        let pid = u16::from_be_bytes([entry[1] & 0x1f, entry[2]]);
        if out.iter().all(|s| s.pid != pid) {
            out.extend(stream(entry[0], pid, info, bluray));
        }
        at += 5 + info.len();
    }
    Some(out)
}

/// The streams of the programme a file plays: its first with a picture, else its first with sound.
fn streams(source: &mut dyn ByteSource, layout: Layout, limit: u64) -> Option<Vec<Stream>> {
    let mut packets = Packets::new(layout, layout.start);
    let mut directory = Sections::default();
    // (each programme's map: its PID, its sections, its streams once known)
    let mut maps: Vec<(u16, u16, Sections, Option<Vec<Stream>>)> = Vec::new();
    let plays = |s: &Option<Vec<Stream>>, kind: Kind| s.iter().flatten().any(|s| s.kind == kind);
    while let Some((at, bytes)) = packets.next(source).filter(|p| p.0 < limit) {
        let Some(p) = packet(&bytes) else { continue };
        if p.pid == 0 && maps.is_empty() {
            directory.push(&p, &mut |section| {
                let Some((_, body)) = table(section, 0) else { return };
                for e in body.as_chunks::<4>().0.iter().take(MAX_PROGRAMMES) {
                    let number = u16::from_be_bytes([e[0], e[1]]);
                    // (0: the network's own table)
                    if number != 0 {
                        maps.push((number, u16::from_be_bytes([e[2] & 0x1f, e[3]]), Sections::default(), None));
                    }
                }
            });
            continue;
        }
        let mut changed = false;
        for (number, _, sections, streams) in maps.iter_mut().filter(|m| m.1 == p.pid && m.3.is_none()) {
            sections.push(&p, &mut |section| {
                if let Some((_, body)) = table(section, 2).filter(|t| t.0 == *number) {
                    *streams = programme(body, layout.stride == 192);
                    changed = true;
                }
            });
        }
        // (the first that isn't known yet may still be the one)
        let known = maps.iter().take_while(|m| m.3.is_some()).position(|m| plays(&m.3, Kind::Video));
        if changed && (known.is_some() || maps.iter().all(|m| m.3.is_some())) {
            break;
        }
        // (a map that doesn't come doesn't hold up the others for long)
        if at > limit / 4 && maps.iter().any(|m| plays(&m.3, Kind::Video)) {
            break;
        }
    }
    let of = |kind: Kind| maps.iter().position(|m| plays(&m.3, kind));
    let chosen = of(Kind::Video).or_else(|| of(Kind::Audio))?;
    maps.swap_remove(chosen).3
}

/// Whether a stream's packet goes on from the last one with data: false after a gap; none for a repeated one.
fn follows(last: &mut Option<u8>, counter: u8) -> Option<bool> {
    match last.replace(counter) {
        Some(l) if l == counter => None,
        Some(l) => Some((l + 1) & 15 == counter),
        None => Some(true),
    }
}

/// What the start of a file says.
pub struct Scan {
    pub layout: Layout,
    pub streams: Vec<Stream>,
    /// When its first pictures are shown, in coding order.
    pub pictures: Vec<i64>,
}

/// Reads the start of a file, no further than `limit`: its streams, its sound's first frames and, until `picture` says
/// it has seen enough of their starts, its pictures, `pictures` of their times at least.
pub fn scan(
    source: &mut dyn ByteSource,
    limit: u64,
    pictures: usize,
    picture: &mut dyn FnMut(&Stream, &[u8]) -> bool,
) -> Option<Scan> {
    let mut head = [0; 5 * 204];
    let n = source.read_at(0, &mut head).min(head.len());
    let layout = layout(&head[..n])?;
    let mut streams = streams(source, layout, limit)?;
    let mut sounds: Vec<Option<Framer>> = streams.iter().map(|s| s.coding.map(Framer::new)).collect();
    let mut counters = vec![None; streams.len()];
    // (the picture a player shows; a second stream is Dolby Vision's enhancement or another view)
    let video = streams.iter().position(|s| s.kind == Kind::Video);
    let (mut times, mut seen, mut data) = (Vec::new(), video.is_none(), Vec::new());
    let mut packets = Packets::new(layout, layout.start);
    loop {
        let next = packets.next(source).filter(|p| p.0 < limit);
        let end = next.is_none();
        let p = next.as_ref().and_then(|n| packet(&n.1));
        let i = p.as_ref().and_then(|p| streams.iter().position(|s| s.pid == p.pid));
        if end || (i == video && p.as_ref().is_some_and(|p| p.starts)) {
            // (a picture is whole)
            if let Some(v) = video.filter(|_| !seen && !data.is_empty()) {
                seen = picture(&streams[v], &data);
            }
            data.clear();
        }
        if let (Some(p), Some(i)) = (p, i)
            && let Some(goes_on) = follows(&mut counters[i], p.counter)
        {
            let (mut time, mut from) = (None, 0);
            if p.starts {
                (time, from) = pes(p.data).unwrap_or((None, p.data.len()));
                streams[i].first = streams[i].first.or(time);
            }
            if let Some(framer) = sounds[i].as_mut().filter(|_| streams[i].header.is_none()) {
                if !goes_on {
                    framer.clear();
                }
                framer.push(&p.data[from..], time);
            } else if Some(i) == video {
                times.extend(time);
                if !seen && data.len() < PICTURE_HEAD {
                    data.extend_from_slice(&p.data[from..]);
                }
            }
        }
        let mut waiting = !seen || (video.is_some() && times.len() < pictures);
        for (stream, framer) in streams.iter_mut().zip(&mut sounds).filter(|s| s.0.header.is_none()) {
            let Some(framer) = framer else { continue };
            if let Some(unit) = framer.next(end) {
                describe(stream, &unit);
            } else {
                waiting = true;
            }
        }
        if end || !waiting {
            break;
        }
    }
    streams.retain(|s| !s.unsure || s.header.is_some() || (s.kind == Kind::Video && s.first.is_some()));
    Some(Scan { layout, streams, pictures: times })
}

/// What a stream's first frame says of it.
fn describe(stream: &mut Stream, unit: &Unit) {
    let h = unit.header;
    stream.header = Some(h);
    stream.mime = match stream.coding {
        Some(Coding::Ac3) => Some(if h.extended { "audio/eac3" } else { "audio/ac3" }),
        Some(Coding::Dts) if dts_without_core(&unit.start) => Some(DTS_EXPRESS),
        Some(Coding::Dts) if h.extended => Some("audio/vnd.dts.hd"),
        Some(Coding::Dts) => Some("audio/vnd.dts"),
        Some(Coding::Mpeg) => Some(["audio/mpeg-L1", "audio/mpeg-L2", "audio/mpeg"][usize::from(h.layer - 1).min(2)]),
        _ => stream.mime,
    };
    if stream.coding == Some(Coding::Aac) {
        stream.config = adts_config(&unit.start).unwrap_or_default();
    }
}

/// The last time each of `pids` says in the last `tail` bytes of a file, in ticks from `zero`.
pub fn last_times(source: &mut dyn ByteSource, layout: Layout, pids: &[u16], zero: i64, tail: u64) -> Vec<Option<i64>> {
    let mut packets = Packets::new(layout, source.len().saturating_sub(tail).max(layout.start));
    let mut out = vec![None; pids.len()];
    while let Some((_, bytes)) = packets.next(source) {
        let Some(p) = packet(&bytes).filter(|p| p.starts) else { continue };
        if let Some(i) = pids.iter().position(|pid| *pid == p.pid)
            && let Some((Some(time), _)) = pes(p.data)
        {
            out[i] = out[i].max(Some(since(zero, time)));
        }
    }
    out
}

/// Which of the file's times a player's clock starts at, going by a sample it gave at `time_us`: the picture of the
/// stream `video`, else a frame of one of the sound streams `sounds`, looked for in the first `limit` bytes.
pub fn zero_by_sample(
    source: &mut dyn ByteSource,
    layout: Layout,
    (video, sounds): (Option<u16>, &[(u16, Coding)]),
    (time_us, sample): (i64, &[u8]),
    limit: u64,
) -> Option<i64> {
    let zero = |time: i64| time - (time_us * 9 + 50) / 100;
    let mut packets = Packets::new(layout, layout.start);
    let mut counter = None;
    let mut framers: Vec<(u16, Framer)> = sounds.iter().map(|s| (s.0, Framer::new(s.1))).collect();
    // (its middle: a picture's slices are the same bytes in the file, what separates them may be written otherwise)
    let size = (sample.len() / 2).clamp(1, 48);
    let middle = &sample[(sample.len() - size.min(sample.len())) / 2..][..size.min(sample.len())];
    if middle.len() < 8 {
        return None;
    }
    let (mut picture, mut time) = (Vec::new(), None);
    let holds = |picture: &[u8]| picture.windows(middle.len()).any(|w| w == middle);
    loop {
        let next = packets.next(source).filter(|p| p.0 < limit);
        let end = next.is_none();
        let p = next.as_ref().and_then(|n| packet(&n.1));
        let of_video = p.as_ref().is_some_and(|p| Some(p.pid) == video);
        if end || (of_video && p.as_ref().is_some_and(|p| p.starts)) {
            if let Some(time) = time.filter(|_| holds(&picture)) {
                return Some(zero(time));
            }
            (picture, time) = (Vec::new(), None);
        }
        if end {
            return None;
        }
        let Some(p) = p else { continue };
        let start = if p.starts { pes(p.data).unwrap_or((None, p.data.len())) } else { (None, 0) };
        if of_video {
            if follows(&mut counter, p.counter).is_some() {
                time = time.or(start.0);
                picture.extend_from_slice(&p.data[start.1..]);
            }
        } else if video.is_none()
            && let Some((_, framer)) = framers.iter_mut().find(|f| f.0 == p.pid)
        {
            framer.push(&p.data[start.1..], start.0);
            while let Some(unit) = framer.next(false) {
                // (with its header in the stream or without)
                let same = |b: &[u8]| b.len() >= 8 && sample.len() >= 8 && b.iter().zip(sample).all(|(a, b)| a == b);
                if let Some(time) = unit.time.filter(|_| same(&unit.start) || same(&unit.data)) {
                    return Some(zero(time));
                }
            }
        }
    }
}

/// One sound stream's frames.
pub struct TsSound {
    packets: Packets,
    pid: u16,
    framer: Framer,
    counter: Option<u8>,
    zero: i64,
    ended: bool,
}

impl TsSound {
    /// The stream `pid`, its times counted from `zero`.
    pub fn new(layout: Layout, pid: u16, coding: Coding, zero: i64) -> TsSound {
        let packets = Packets::new(layout, layout.start);
        TsSound { packets, pid, framer: Framer::new(coding), counter: None, zero, ended: false }
    }

    /// To a place some way before `target_us`.
    pub fn seek(&mut self, source: &mut dyn ByteSource, target_us: i64) {
        self.framer.clear();
        (self.counter, self.ended) = (None, false);
        let start = self.packets.layout.start;
        let (pid, zero, layout) = (self.pid, self.zero, self.packets.layout);
        // (the next time the stream says from a place on)
        let at = bisect(start, source.len(), target_us, |from, until| {
            let mut packets = Packets::new(layout, from);
            while let Some((at, bytes)) = packets.next(source).filter(|p| p.0 < until) {
                if let Some(p) = packet(&bytes).filter(|p| p.pid == pid && p.starts)
                    && let Some((Some(time), _)) = pes(p.data)
                {
                    return Some((micros(since(zero, time)), at));
                }
            }
            None
        });
        self.packets.move_to(at);
    }

    /// The next frame, after a bounded part of the file.
    pub fn step(&mut self, source: &mut dyn ByteSource, limit: u64) -> Step {
        let until = self.packets.at.saturating_add(limit);
        loop {
            if let Some(unit) = self.framer.next(self.ended) {
                // (before the stream says a time, nobody knows when it is heard)
                let Some(time) = unit.time else { continue };
                let duration_us = unit.header.duration_us() as i64;
                return Step::Sample { time_us: micros(since(self.zero, time)), duration_us, data: unit.data };
            }
            if self.ended {
                return Step::End;
            }
            if self.packets.at >= until {
                return Step::Pending;
            }
            let Some((_, bytes)) = self.packets.next(source) else {
                self.ended = true;
                continue;
            };
            let Some(p) = packet(&bytes).filter(|p| p.pid == self.pid) else { continue };
            match follows(&mut self.counter, p.counter) {
                Some(true) => {}
                Some(false) => self.framer.clear(),
                None => continue,
            }
            let (time, from) = if p.starts { pes(p.data).unwrap_or((None, p.data.len())) } else { (None, 0) };
            self.framer.push(&p.data[from..], time);
        }
    }
}
