//! Files made here (their frames' headers real, their sound filling), read back: every frame at its time, from the start
//! and after seeks; then cut short and damaged.

use super::frames::{Framer, Unit, adts_config, header};
use super::*;
use crate::probe::{ProbeOutcome, probe_source};
use kompoz_graphics::video::container::Bytes;

/// A frame of `n`: its header, then bytes that tell it from others (none that start a frame).
fn filled(header: &[u8], size: usize, n: usize) -> Vec<u8> {
    let mut f = header.to_vec();
    let mut state = n as u32 * 2 + 1;
    f.resize_with(size, || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 26) as u8 | 0x80
    });
    f
}

/// AC-3, 48 kHz, 64 kbit/s, 5.1: 256 bytes, 32 ms.
fn ac3(n: usize) -> Vec<u8> {
    filled(&[0x0B, 0x77, 0, 0, 0x08, 0x40, 0b1110_0001, 0x80], 256, n)
}

/// E-AC-3, 48 kHz, six blocks, `size` bytes: 5.1, or a dependent substream adding two channels.
fn eac3(n: usize, size: usize, dependent: bool) -> Vec<u8> {
    let words = size / 2 - 1;
    let kind = if dependent { 0x40 } else { 0 };
    let start = [0x0B, 0x77, kind | (words >> 8) as u8, words as u8, 0b0011_1111, 0x80];
    // (the version's last bits are above; the level, no compression; a map with the pair behind)
    let rest = if dependent { [0b0001_0000, 0b0010_0000, 0, 0] } else { [0; 4] };
    filled(&[&start[..], &rest].concat(), size, n)
}

/// DTS's core, 48 kHz, 5.1: 512 samples, `size` bytes.
fn dts(n: usize, size: usize) -> Vec<u8> {
    // FTYPE 1, SHORT 31, CPF 0, NBLKS 15, FSIZE, AMODE 9, SFREQ 13, RATE 15, ten flags, LFF 2.
    let fields = [(1, 1), (31, 5), (0, 1), (15, 7), (size - 1, 14), (9, 6), (13, 4), (15, 5), (0, 10), (2, 2), (0, 1)];
    let bits = fields.iter().fold(0u64, |v, (x, n)| (v << n) | *x as u64);
    let bits = (bits << 8).to_be_bytes();
    filled(&[&[0x7F, 0xFE, 0x80, 0x01][..], &bits[..7]].concat(), size, n)
}

/// A DTS-HD extension substream of `size` bytes that says it lasts 512 samples at 48 kHz.
fn dts_extension(n: usize, size: usize) -> Vec<u8> {
    // User 0, index 0, short sizes, header 16, size, static fields: 48 kHz, 512 samples.
    let fields = [(0, 8), (0, 2), (0, 1), (15, 8), (size - 1, 16), (1, 1), (2, 2), (0, 3), (0, 7)];
    let bits = fields.iter().fold(0u64, |v, (x, n)| (v << n) | *x as u64);
    filled(&[&[0x64, 0x58, 0x20, 0x25][..], &(bits << 16).to_be_bytes()[..6]].concat(), size, n)
}

/// AAC-LC in ADTS, 48 kHz, stereo.
fn adts(n: usize) -> Vec<u8> {
    let size = 200;
    let start = [0xFF, 0xF1, 0x4C, 0x80 | (size >> 11) as u8, (size >> 3) as u8, ((size & 7) << 5) as u8, 0];
    filled(&start, size, n)
}

/// MPEG-1 layer 2, 48 kHz, 64 kbit/s, stereo: 192 bytes.
fn mp2(n: usize) -> Vec<u8> {
    filled(&[0xFF, 0xFD, 0x44, 0], 192, n)
}

#[test]
fn headers_say_what_the_frames_are() {
    let told = |coding, b: &[u8]| header(coding, b).map(|h| (h.size, h.samples, h.rate, h.channels, h.joins)).unwrap();
    assert_eq!(told(Coding::Ac3, &ac3(0)), (256, 1536, 48_000, 6, false));
    assert_eq!(told(Coding::Ac3, &eac3(0, 320, false)), (320, 1536, 48_000, 6, false));
    assert_eq!(told(Coding::Ac3, &eac3(0, 64, true)), (64, 1536, 48_000, 2, true));
    assert_eq!(told(Coding::Dts, &dts(0, 1006)), (1006, 512, 48_000, 6, false));
    assert_eq!(told(Coding::Dts, &dts_extension(0, 100)), (100, 512, 48_000, 0, false));
    assert_eq!(told(Coding::Aac, &adts(0)), (200, 1024, 48_000, 2, false));
    assert_eq!(told(Coding::Mpeg, &mp2(0)), (192, 1152, 48_000, 2, false));
    // 44.1 kHz AC-3 of 32 kbit/s: 69 or 70 words; MPEG-1 layer 3 of 128 kbit/s: 417 bytes; MPEG-2's at 22.05 kHz.
    assert_eq!(header(Coding::Ac3, &[0x0B, 0x77, 0, 0, 0x41, 0x40, 0x40, 0]).map(|h| h.size), Some(140));
    assert_eq!(header(Coding::Mpeg, &[0xFF, 0xFB, 0x90, 0]).map(|h| (h.size, h.samples)), Some((417, 1152)));
    let low = header(Coding::Mpeg, &[0xFF, 0xF3, 0x80, 0xC0]).map(|h| (h.size, h.samples, h.rate, h.channels));
    assert_eq!(low, Some((208, 576, 22_050, 1)));
    assert_eq!(adts_config(&adts(0)), Some(vec![0x11, 0x90]));
    let hd = [dts(0, 1006), dts_extension(0, 100)].concat();
    assert_eq!((dts_core(&hd), dts_core(&hd[..900]), dts_core(&hd[1006..])), (Some(1006), None, None));
}

fn framed(coding: Coding, stream: &[u8], piece: usize) -> Vec<Unit> {
    let mut framer = Framer::new(coding);
    let mut out = Vec::new();
    for (i, data) in stream.chunks(piece).enumerate() {
        framer.push(data, (i == 0).then_some(9_000));
        out.extend(std::iter::from_fn(|| framer.next(false)));
    }
    out.extend(std::iter::from_fn(|| framer.next(true)));
    out
}

#[test]
fn a_stream_is_taken_apart_wherever_it_is_cut() {
    for piece in [1, 7, 184, 5000] {
        // E-AC-3 with a dependent substream each; a DTS core with its extension; extensions alone.
        let of = |n: usize| [eac3(n, 320, false), eac3(n, 64, true)].concat();
        let units = framed(Coding::Ac3, &(0..5).flat_map(of).collect::<Vec<u8>>(), piece);
        assert_eq!(units.iter().map(|u| u.data.clone()).collect::<Vec<_>>(), (0..5).map(of).collect::<Vec<_>>());
        assert_eq!(units[4].time, Some(9_000 + 4 * 2_880));
        assert_eq!((units[0].header.channels, units[0].header.extended), (8, true));
        let of = |n: usize| [dts(n, 1006), dts_extension(n, 100)].concat();
        let units = framed(Coding::Dts, &(0..5).flat_map(of).collect::<Vec<u8>>(), piece);
        assert_eq!(units.iter().map(|u| u.data.clone()).collect::<Vec<_>>(), (0..5).map(of).collect::<Vec<_>>());
        assert_eq!((units[4].time, units[4].header.extended), (Some(9_000 + 4 * 960), true));
        let alone = (0..5).flat_map(|n| dts_extension(n, 100)).collect::<Vec<u8>>();
        assert_eq!(framed(Coding::Dts, &alone, piece).len(), 5);
        // Something else first, and a frame's start in the middle of it.
        let lost = [&[1, 2, 3][..], &ac3(0)[..20], &[0; 300], &ac3(1), &ac3(2)].concat();
        let units = framed(Coding::Ac3, &lost, piece);
        assert_eq!(units.iter().map(|u| u.data.clone()).collect::<Vec<_>>(), [ac3(1), ac3(2)]);
    }
}

/// A transport stream being written.
struct Ts {
    out: Vec<u8>,
    bluray: bool,
    counters: std::collections::BTreeMap<u16, u8>,
}

impl Ts {
    fn new(bluray: bool) -> Ts {
        Ts { out: Vec::new(), bluray, counters: Default::default() }
    }

    fn packets(&mut self, pid: u16, data: &[u8]) {
        for (i, part) in data.chunks(184).enumerate() {
            let counter = self.counters.entry(pid).or_insert(15);
            *counter = (*counter + 1) & 15;
            if self.bluray {
                self.out.extend([0x12, 0x34, 0x56, 0x78]);
            }
            let start = if i == 0 { 0x40 } else { 0 };
            let filling = 184 - part.len();
            let control = if filling > 0 { 0x30 } else { 0x10 } | *counter;
            self.out.extend([0x47, start | (pid >> 8) as u8, pid as u8, control]);
            if filling > 0 {
                self.out.push(filling as u8 - 1);
                self.out.extend((1..filling).map(|i| if i == 1 { 0 } else { 0xFF }));
            }
            self.out.extend(part);
        }
    }

    fn section(&mut self, pid: u16, table: u8, number: u16, body: &[u8]) {
        let size = (body.len() + 9) as u16;
        let mut s = vec![0, table, 0xB0 | (size >> 8) as u8, size as u8];
        s.extend(number.to_be_bytes());
        s.extend([0xC1, 0, 0]);
        s.extend(body);
        s.extend([0; 4]);
        self.packets(pid, &s);
    }

    /// The tables of a programme with `streams`: type, PID, descriptors.
    fn tables(&mut self, streams: &[(u8, u16, &[u8])]) {
        self.section(0, 0, 1, &[0, 0, 0xE0, 0x10, 0, 1, 0xF0, 0]);
        let mut map = vec![0xE1, 0, 0xF0, 0];
        for (kind, pid, info) in streams {
            map.extend([*kind, 0xE0 | (pid >> 8) as u8, *pid as u8, 0xF0, info.len() as u8]);
            map.extend(*info);
        }
        self.section(0x1000, 2, 1, &map);
    }

    fn pes(&mut self, pid: u16, time: i64, data: &[u8]) {
        let t = time.rem_euclid(1 << 33);
        let b = |shift: i64| (t >> shift) as u8;
        let mut p = vec![0, 0, 1, 0xBD, 0, 0, 0x80, 0x80, 5];
        p.extend([0x21 | (b(29) & 0x0E), b(22), b(14) | 1, b(7), (b(0) << 1) | 1]);
        p.extend(data);
        self.packets(pid, &p);
    }
}

/// MPEG-2's sequence header and extension: 720 × 576, 16:9, 25 a second; then a picture told from others.
fn picture(n: usize) -> Vec<u8> {
    let mut p = vec![0, 0, 1, 0xB3, 0x2D, 0x02, 0x40, 0x33, 0xFF, 0xFF, 0xE0, 0x18];
    p.extend([0, 0, 1, 0xB5, 0x14, 0x8A, 0, 1, 0, 0]);
    p.extend([0, 0, 1, 0]);
    filled(&p, 3000, n)
}

const AC3_PID: u16 = 0x101;
const DTS_PID: u16 = 0x102;
const AAC_PID: u16 = 0x103;
/// 20 s from a time whose count starts again after two seconds, the sound 50 ms after the picture.
const FIRST: i64 = (1 << 33) - 180_000;
const SOUND: i64 = FIRST + 4_500;

/// A film with three sound tracks, DTS written as ffmpeg does (type 0x82, not registered).
fn film(bluray: bool) -> Vec<u8> {
    let mut ts = Ts::new(bluray);
    let (mut a, mut d, mut c) = (0, 0, 0);
    for n in 0..500i64 {
        if n % 25 == 0 {
            ts.tables(&[
                (0x02, 0x100, &[]),
                (0x81, AC3_PID, b"\x05\x04AC-3\x0A\x04tur\0"),
                (0x82, DTS_PID, b"\x0A\x04eng\0"),
                (0x0F, AAC_PID, &[]),
            ]);
        }
        ts.pes(0x100, FIRST + n * 3_600, &picture(n as usize));
        // (a PES packet holds two AC-3 frames; DTS's five are cut in the middle of one)
        while a * 2_880 < (n + 1) * 3_600 {
            ts.pes(AC3_PID, SOUND + a * 2_880, &[ac3(a as usize), ac3(a as usize + 1)].concat());
            a += 2;
        }
        while d * 960 < (n + 1) * 3_600 {
            let frames: Vec<u8> = (d..d + 5).flat_map(|i| dts(i as usize, 1006)).collect();
            ts.pes(DTS_PID, SOUND + d * 960, &frames);
            d += 5;
        }
        while c * 1_920 < (n + 1) * 3_600 {
            ts.pes(AAC_PID, SOUND + c * 1_920, &adts(c as usize));
            c += 1;
        }
    }
    ts.out
}

/// Every sample from here on.
fn samples<S: ByteSource>(reader: &mut SoundReader<S>) -> Vec<SoundSample> {
    let mut out = Vec::new();
    for _ in 0..1_000_000 {
        match reader.sample() {
            SoundNext::Sample(s) => out.push(s.clone()),
            SoundNext::Pending => continue,
            SoundNext::End => return out,
        }
        reader.advance();
    }
    panic!("it never ends");
}

/// `index` read from the start is `frame`s `ticks` (of 90 kHz) apart from `start_us` on; a seek gives those heard then.
fn reads(
    file: &[u8],
    sound: &ContainerSound,
    index: usize,
    start_us: i64,
    ticks: i64,
    frame: &dyn Fn(usize) -> Vec<u8>,
) {
    let zero = sound.clock_zero(&mut Bytes(file), true, None);
    let mut reader = SoundReader::new(Bytes(file), sound, index, zero).expect("a track that can be read");
    let all = samples(&mut reader);
    assert!(all.len() as i64 * ticks >= 90_000 * 19, "{} frames", all.len());
    for (n, s) in all.iter().enumerate() {
        let at = start_us + n as i64 * ticks * 100 / 9;
        assert!((s.time_us - at).abs() <= 1_000, "frame {n} at {} µs, not {at}", s.time_us);
        assert_eq!(s.data, frame(n), "frame {n}");
    }
    let lasts = ticks * 100 / 9;
    for target in [10_000_000, 1_234_567, 19_000_000, 5_000_001, 500_000, 0] {
        reader.seek(target);
        let from = samples(&mut reader);
        assert_eq!(from[..], all[all.len() - from.len()..], "from {target}");
        // (the one heard then is there, and no more before it than warms a decoder up)
        let first = from[0].time_us;
        assert!(first <= target.max(start_us) && first + lasts >= target - WARM_UP_US - 1_000, "{first} for {target}");
    }
    reader.seek(60_000_000);
    assert!(samples(&mut reader).is_empty());
}

#[test]
fn a_transport_streams_sound_is_listed_and_read() {
    for bluray in [false, true] {
        let file = film(bluray);
        let sound = container_sound(&mut Bytes(&file), Budget::LOCAL).expect("its tracks");
        assert_eq!(sound.container(), SoundContainer::MpegTs);
        let told = |t: &SoundTrack| {
            let a = &t.track;
            (t.id as u16, a.mime_type.clone().unwrap(), a.channels, a.sample_rate, a.language.clone())
        };
        let language = |l: &str| Some(l.to_string());
        assert_eq!(
            sound.tracks.iter().map(told).collect::<Vec<_>>(),
            [
                (AC3_PID, "audio/ac3".into(), Some(6), Some(48_000), language("tr")),
                (DTS_PID, "audio/vnd.dts".into(), Some(6), Some(48_000), language("en")),
                (AAC_PID, "audio/mp4a-latm".into(), Some(2), Some(48_000), None),
            ]
        );
        assert_eq!(sound.tracks[2].config, [0x11, 0x90]);
        reads(&file, &sound, 0, 50_000, 2_880, &ac3);
        reads(&file, &sound, 1, 50_000, 960, &|n| dts(n, 1006));
        reads(&file, &sound, 2, 50_000, 1_920, &|n| adts(n)[7..].to_vec());
    }
}

#[test]
fn a_players_clock_is_found_by_its_first_sample() {
    let file = film(false);
    let sound = container_sound(&mut Bytes(&file), Budget::LOCAL).unwrap();
    // (an extractor that counts from the sound, and gives the fourth picture first)
    let zero = |video, at: i64, sample: &[u8]| sound.clock_zero(&mut Bytes(&file), video, Some((at, sample)));
    assert_eq!(zero(true, 70_000, &picture(3)), FIRST + 4_500);
    // Sound alone: with its header or without.
    assert_eq!(zero(false, 0, &ac3(3)), SOUND + 3 * 2_880);
    assert_eq!(zero(false, 0, &adts(2)[7..]), SOUND + 2 * 1_920);
    // What the file hasn't: its first picture's time.
    assert_eq!((zero(true, 0, &[9; 500]), zero(true, 0, &[]), zero(false, 0, &[1])), (FIRST, FIRST, FIRST));
}

#[test]
fn a_transport_stream_is_probed() {
    for bluray in [false, true] {
        let ProbeOutcome::Known(probe) = probe_source(&mut Bytes(&film(bluray)), Budget::LOCAL) else {
            panic!("not known")
        };
        let mimes: Vec<_> = probe.audio_tracks.iter().filter_map(|t| t.mime_type.as_deref()).collect();
        assert_eq!(mimes, ["audio/ac3", "audio/vnd.dts", "audio/mp4a-latm"]);
        let v = probe.video.unwrap();
        assert_eq!((v.width, v.height, v.mime_type.as_deref()), (1024, 576, Some("video/mpeg2")));
        assert_eq!((v.frame_rate, v.bit_depth), (Some(25.0), Some(8)));
        assert!((20_000..20_200).contains(&probe.duration_ms.unwrap()), "{:?}", probe.duration_ms);
    }
}

/// What a programme's map with one stream of `kind` says it is, its data `frames`.
fn one(bluray: bool, kind: u8, info: &[u8], frames: &[u8]) -> Option<String> {
    let mut ts = Ts::new(bluray);
    ts.tables(&[(0x02, 0x100, &[]), (kind, 0x200, info)]);
    for n in 0..4 {
        ts.pes(0x100, n * 3_600, &picture(0));
        ts.pes(0x200, n * 3_600, frames);
    }
    let sound = container_sound(&mut Bytes(&ts.out), Budget::LOCAL)?;
    sound.tracks.first()?.track.mime_type.clone()
}

#[test]
fn streams_are_told_by_their_types_descriptors_and_data() {
    let (core, hd) = (dts(0, 1006), [dts(0, 1006), dts_extension(0, 100)].concat());
    let (plain, plus) = (ac3(0), eac3(0, 320, false));
    let cases: [(bool, u8, &[u8], &[u8], Option<&str>); 18] = [
        (false, 0x81, b"", &plain, Some("audio/ac3")),
        (false, 0x06, b"\x6A\x01\0", &plain, Some("audio/ac3")),
        (false, 0x06, b"\x05\x04AC-3", &plain, Some("audio/ac3")),
        (false, 0x87, b"", &plus, Some("audio/eac3")),
        (false, 0x06, b"\x7A\x01\0", &plus, Some("audio/eac3")),
        (false, 0x06, b"\x05\x04EAC3", &plus, Some("audio/eac3")),
        (true, 0x84, b"", &plus, Some("audio/eac3")),
        (false, 0x84, b"", &plus, None),
        (false, 0x82, b"", &core, Some("audio/vnd.dts")),
        // (subtitles of American cable)
        (false, 0x82, b"", &[0xC6; 500], None),
        (false, 0x8A, b"", &core, Some("audio/vnd.dts")),
        (false, 0x06, b"\x05\x04DTS2", &core, Some("audio/vnd.dts")),
        (false, 0x06, b"\x7B\x05\0\0\0\0\0", &core, Some("audio/vnd.dts")),
        (true, 0x86, b"", &hd, Some("audio/vnd.dts.hd")),
        (false, 0x06, b"\x7F\x02\x0E\0", &hd, Some("audio/vnd.dts.hd")),
        // (cues for advertisements)
        (false, 0x86, b"", &[0xFC; 100], None),
        (true, 0x83, b"", &[0; 100], Some("audio/true-hd")),
        (false, 0x04, b"", &[mp2(0), mp2(1)].concat(), Some("audio/mpeg-L2")),
    ];
    for (bluray, kind, info, frames, mime) in cases {
        assert_eq!(one(bluray, kind, info, frames).as_deref(), mime, "{bluray} {kind:#x} {info:?}");
    }
}

/// An EBML element, its size in eight bytes.
fn element(id: u32, body: &[u8]) -> Vec<u8> {
    let id = id.to_be_bytes();
    let mut out = id[id.iter().position(|b| *b != 0).unwrap()..].to_vec();
    out.extend(((1u64 << 56) | body.len() as u64).to_be_bytes());
    out.extend(body);
    out
}

/// A 20 s Matroska film: AC-3 whose sync word is left out of each frame, DTS eight frames a block (`lacing` 1 Xiph's,
/// 2 equal, 3 EBML's), big pictures between them; with an index or without.
fn matroska(lacing: u8, cues: bool) -> Vec<u8> {
    let number = |id, n: u8| element(id, &[n]);
    let stripped = element(
        0x6D80,
        &element(0x6240, &element(0x5034, &[number(0x4254, 3), element(0x4255, &[0x0B, 0x77])].concat())),
    );
    let sound = |n: u8, codec: &[u8], language: &[u8], more: &[u8]| {
        let audio = element(0xE1, &[number(0x9F, 6), element(0xB5, &48_000f32.to_be_bytes())].concat());
        let track = [number(0xD7, n), number(0x83, 2), element(0x86, codec), element(0x22_B59C, language), audio];
        element(0xAE, &[&track.concat(), more].concat())
    };
    let tracks = [
        element(0xAE, &[number(0xD7, 1), number(0x83, 1), element(0x86, b"V_MPEG2")].concat()),
        sound(2, b"A_AC3", b"tur", &stripped),
        sound(3, b"A_DTS", b"eng", &[]),
    ];
    let mut segment = [element(0x1549_A966, &[]), element(0x1654_AE6B, &tracks.concat())].concat();
    let header = element(0x1A45_DFA3, &[]);
    let block = |track: u8, ms: i64, lacing: u8, data: &[u8]| {
        [&[0x80 | track][..], &(ms as i16).to_be_bytes(), &[lacing << 1], data].concat()
    };
    let (mut a, mut d, mut index) = (0i64, 0i64, Vec::new());
    for second in 0..20i64 {
        let start = second * 1000;
        let mut cluster = element(0xE7, &(start as u16).to_be_bytes());
        for n in 0..5 {
            cluster.extend(element(0xA3, &block(1, n * 200, 0, &[0x55; 50_000])));
            while a * 32 < start + (n + 1) * 200 {
                cluster.extend(element(0xA3, &block(2, a * 32 - start, 0, &ac3(a as usize)[2..])));
                a += 1;
            }
            while d * 32 < (start + (n + 1) * 200) * 3 {
                let sizes = match lacing {
                    1 => [255, 255, 255, 241].repeat(7),
                    2 => Vec::new(),
                    // (1006, then no difference)
                    _ => [&[0x43, 0xEE][..], &[0xBF; 6]].concat(),
                };
                let frames: Vec<u8> = (d..d + 8).flat_map(|i| dts(i as usize, 1006)).collect();
                let data = [&[7][..], &sizes, &frames].concat();
                // (a frame lasts 32/3 ms)
                let group = element(0xA1, &block(3, d * 32 / 3 - start, lacing, &data));
                cluster.extend(element(0xA0, &group));
                d += 8;
            }
        }
        let place = [number(0xF7, 1), element(0xF1, &(segment.len() as u32).to_be_bytes())].concat();
        index.extend(element(0xBB, &[element(0xB3, &(start as u16).to_be_bytes()), element(0xB7, &place)].concat()));
        segment.extend(element(0x1F43_B675, &cluster));
    }
    if cues {
        // (the index's place is told before the clusters: every place after it moves by the seek head's size)
        let seek = |at: u32| {
            let seek = [element(0x53AB, &0x1C53_BB6Bu32.to_be_bytes()), element(0x53AC, &at.to_be_bytes())].concat();
            element(0x114D_9B74, &element(0x4DBB, &seek))
        };
        let moved = seek(0).len() as u32;
        let at = moved + segment.len() as u32;
        for i in 0..20 {
            let p = index.len() / 20 * (i + 1) - 4;
            let place = u32::from_be_bytes(index[p..p + 4].try_into().unwrap()) + moved;
            index[p..p + 4].copy_from_slice(&place.to_be_bytes());
        }
        segment = [seek(at), segment, element(0x1C53_BB6B, &index)].concat();
    }
    [header, element(0x1853_8067, &segment)].concat()
}

#[test]
fn a_matroska_files_sound_is_listed_and_read() {
    for (lacing, cues) in [(1, true), (2, false), (3, true), (3, false)] {
        let file = matroska(lacing, cues);
        let sound = container_sound(&mut Bytes(&file), Budget::LOCAL).expect("its tracks");
        let told: Vec<_> = sound.tracks.iter().map(|t| (t.id, t.track.mime_type.as_deref(), t.coding)).collect();
        assert_eq!(told, [(2, Some("audio/ac3"), Some(Coding::Ac3)), (3, Some("audio/vnd.dts"), Some(Coding::Dts))]);
        assert!(matches!(sound.place, Place::Matroska(m) if m.cues.is_some() == cues));
        reads(&file, &sound, 0, 0, 2_880, &ac3);
        reads(&file, &sound, 1, 0, 960, &|n| dts(n, 1006));
    }
}

#[test]
fn mp4_tells_dts_from_aac_by_its_object_type() {
    // clip.mp4's two AAC tracks, the first one's object type (after its ES and decoder descriptors' starts) made DTS's.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-platform/tests/media/clip.mp4");
    let mut file = std::fs::read(path).unwrap();
    let esds = file.windows(4).position(|w| w == b"esds").unwrap();
    let at = esds + file[esds..].windows(2).position(|w| w == [0x40, 0x15]).unwrap();
    file[at] = 0xA9;
    let sound = container_sound(&mut Bytes(&file), Budget::LOCAL).unwrap();
    let told: Vec<_> = sound.tracks.iter().map(|t| t.track.mime_type.as_deref()).collect();
    assert_eq!(told, [Some("audio/vnd.dts"), Some("audio/mp4a-latm")]);
    assert_eq!(sound.container(), SoundContainer::Mp4);
    assert!(sound.tracks[0].id != 0 && SoundReader::new(Bytes(&file), &sound, 0, 0).is_none());
}

/// Everything a file can be asked, in bounded time.
fn read_everything(file: &[u8]) {
    for budget in [Budget::LOCAL, Budget::REMOTE] {
        probe_source(&mut Bytes(file), budget);
    }
    let Some(sound) = container_sound(&mut Bytes(file), Budget::LOCAL) else { return };
    sound.clock_zero(&mut Bytes(file), true, Some((0, &picture(1))));
    sound.clock_zero(&mut Bytes(file), false, Some((0, &ac3(1))));
    for i in 0..sound.tracks.len().min(4) {
        if let Some(mut reader) = SoundReader::new(Bytes(file), &sound, i, 0) {
            samples(&mut reader);
            reader.seek(1_000_000);
            samples(&mut reader);
        }
    }
}

#[test]
fn files_cut_short_and_damaged_are_read_without_harm() {
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state as usize
    };
    // (their first part: a whole film takes long to read thousands of times)
    let files = [film(false), film(true), matroska(1, true), matroska(3, false)].map(|f| f[..150_000].to_vec());
    for file in files {
        for n in (0..2_000).chain((2_000..file.len()).step_by(4_999)) {
            read_everything(&file[..n]);
        }
        for _ in 0..200 {
            let mut damaged = file.clone();
            for _ in 0..1 + random() % 6 {
                // (half of it in the headers)
                let within = if random() % 2 == 0 { 1_500 } else { damaged.len() };
                let at = random() % within;
                let end = (at + 1 + random() % 8).min(damaged.len());
                damaged[at..end].fill([0xFF, 0x00, 0x7F, 0x80, random() as u8][random() % 5]);
            }
            read_everything(&damaged);
        }
    }
}
