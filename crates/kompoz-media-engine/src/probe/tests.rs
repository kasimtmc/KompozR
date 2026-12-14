//! The reader over the engines' fixtures (what they are: as ffprobe says), over files cut short and damaged, and over
//! a server that counts its requests.

use super::*;
use crate::http::{HttpResponse, MediaHttp};
use kompoz_graphics::video::ColorRange;
use kompoz_graphics::video::container::{self, Bytes};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

const FIXTURES: [&str; 18] = [
    "anamorphic.mp4",
    "av1-hdr10.mkv",
    "clip.mkv",
    "clip.mp4",
    "dv-p5.mp4",
    "dv-p81.mkv",
    "dv-p81.mp4",
    "hdr10.mp4",
    "hdr10plus.mkv",
    "hdr10plus.mp4",
    "hlg.mp4",
    "log.mkv",
    "log.mp4",
    "log.webm",
    "rotated.mp4",
    "short.mp4",
    "vp9-hdr10.webm",
    "streams/dash-sidx.mp4",
];

fn path(name: &str) -> String {
    format!("{}/../kompoz-platform/tests/media/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn bytes(name: &str) -> Vec<u8> {
    std::fs::read(path(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn known(outcome: ProbeOutcome) -> MediaProbe {
    match outcome {
        ProbeOutcome::Known(probe) => probe,
        other => panic!("{other:?}"),
    }
}

fn of(name: &str) -> MediaProbe {
    known(probe_uri(&path(name), &BTreeMap::new()))
}

fn of_bytes(data: &[u8], budget: Budget) -> MediaProbe {
    known(probe_source(&mut Bytes(data), budget))
}

#[test]
fn every_fixture_is_what_ffprobe_says() {
    use DynamicRange::*;
    let (avc, hevc, vp9) = (Some("video/avc"), Some("video/hevc"), Some("video/x-vnd.on2.vp9"));
    let hdr = Some("hvc1.2.4.L255.90");
    let p81 = DolbyVision { profile: 8, compatibility_id: 1 };
    let p5 = DolbyVision { profile: 5, compatibility_id: 0 };
    #[rustfmt::skip]
    let expected = [
        ("anamorphic.mp4", "video/mp4", 1000, (320, 180, 0), 10.0, avc, Some("avc1.42c00b"), Some(7112), 8, Sdr),
        ("av1-hdr10.mkv", "video/x-matroska", 1000, (128, 96, 0), 10.0, Some("video/av01"), Some("av01.0.00M.10"), None, 10, Hdr10),
        ("clip.mkv", "video/x-matroska", 3029, (320, 240, 0), 30.0, avc, Some("avc1.42c00d"), None, 8, Sdr),
        ("clip.mp4", "video/mp4", 3000, (320, 240, 0), 30.0, avc, Some("avc1.42c00d"), Some(19362), 8, Sdr),
        ("dv-p5.mp4", "video/mp4", 1000, (128, 96, 0), 10.0, Some("video/dolby-vision"), Some("dvh1.05.04"), Some(52744), 10, p5),
        ("dv-p81.mkv", "video/x-matroska", 1000, (128, 96, 0), 10.0, hevc, hdr, None, 10, p81),
        ("dv-p81.mp4", "video/mp4", 1000, (128, 96, 0), 10.0, hevc, hdr, Some(52824), 10, p81),
        ("hdr10.mp4", "video/mp4", 1000, (128, 96, 0), 10.0, hevc, hdr, Some(44544), 10, Hdr10),
        ("hdr10plus.mkv", "video/x-matroska", 1000, (128, 96, 0), 10.0, hevc, hdr, None, 10, Hdr10Plus),
        ("hdr10plus.mp4", "video/mp4", 1000, (128, 96, 0), 10.0, hevc, hdr, Some(48480), 10, Hdr10Plus),
        ("hlg.mp4", "video/mp4", 1000, (128, 96, 0), 10.0, hevc, hdr, Some(8592), 10, Hlg),
        ("log.mkv", "video/x-matroska", 1000, (128, 96, 0), 10.0, avc, Some("avc1.4d400a"), None, 8, Sdr),
        ("log.mp4", "video/mp4", 1000, (128, 96, 0), 10.0, avc, Some("avc1.4d400a"), Some(7440), 8, Sdr),
        ("log.webm", "video/webm", 1000, (128, 96, 0), 10.0, vp9, Some("vp09.00.10.08"), None, 8, Sdr),
        ("rotated.mp4", "video/mp4", 1000, (48, 64, 270), 30.0, avc, Some("avc1.42c00a"), Some(9200), 8, Sdr),
        ("short.mp4", "video/mp4", 1000, (160, 120, 0), 30.0, avc, Some("avc1.42c00b"), Some(107184), 8, Sdr),
        ("vp9-hdr10.webm", "video/webm", 1000, (128, 96, 0), 10.0, vp9, Some("vp09.02.10.10"), None, 10, Hdr10),
        ("streams/dash-sidx.mp4", "video/mp4", 3000, (320, 240, 0), 30.0, avc, Some("avc1.42c00d"), Some(250000), 8, Sdr),
    ];
    assert_eq!(expected.map(|e| e.0), FIXTURES);
    for (name, container, ms, (w, h, turned), fps, mime, codecs, bitrate, depth, range) in expected {
        let probe = of(name);
        assert_eq!((probe.mime_type.as_deref(), probe.duration_ms), (Some(container), Some(ms)), "{name}");
        let v = probe.video.unwrap_or_else(|| panic!("{name}: no video"));
        assert_eq!((v.width, v.height, v.rotation), (w, h, turned), "{name}");
        assert!(v.frame_rate.is_some_and(|f| (f - fps).abs() < 0.01), "{name}: {:?}", v.frame_rate);
        assert_eq!((v.mime_type.as_deref(), v.codecs.as_deref()), (mime, codecs), "{name}");
        assert_eq!((v.bitrate, v.bit_depth, v.dynamic_range), (bitrate, Some(depth), range), "{name}");
        assert_eq!(v.color.range, ColorRange::Limited, "{name}");
        let log = name.starts_with("log").then_some(LogCurve::SLog3);
        assert_eq!(v.log_curve, log, "{name}");
        let (transfer, primaries, matrix) = match range {
            Sdr if log.is_some() => (ColorTransfer::Log(LogCurve::SLog3), ColorPrimaries::Bt709, YCbCrMatrix::Bt709),
            Sdr => (ColorTransfer::Sdr, ColorPrimaries::Bt601_525, YCbCrMatrix::Bt601),
            Hlg => (ColorTransfer::Hlg, ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020),
            _ => (ColorTransfer::Pq, ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020),
        };
        assert_eq!((v.color.transfer, v.color.primaries, v.color.matrix), (transfer, primaries, matrix), "{name}");
    }
}

#[test]
fn tracks_have_their_languages_names_and_defaults() {
    let audio = |language: &str, label: Option<&str>, is_default| ProbedAudioTrack {
        mime_type: Some("audio/mp4a-latm".into()),
        channels: Some(2),
        sample_rate: Some(48_000),
        language: Some(language.into()),
        label: label.map(Into::into),
        is_default,
    };
    let text = |mime: &str, is_default| ProbedSubtitleTrack {
        mime_type: Some(mime.into()),
        language: Some("tr".into()),
        label: Some("Türkçe".into()),
        is_default,
    };
    let mp4 = of("clip.mp4");
    assert_eq!(mp4.audio_tracks, [audio("en", Some("English"), true), audio("fr", Some("Français"), false)]);
    assert_eq!(mp4.subtitle_tracks, [text("text/3gpp-tt", true)]);
    let mkv = of("clip.mkv");
    assert_eq!(mkv.audio_tracks, [audio("en", None, true), audio("fr", None, false)]);
    assert_eq!(mkv.subtitle_tracks, [text("application/x-subrip", false)]);
    assert_eq!(of("short.mp4").audio_tracks, [audio("en", None, true)]);
    assert!(of("hdr10.mp4").audio_tracks.is_empty());
}

/// `v240`'s three segments after their header: a fragmented file that doesn't say how long it lasts.
fn fragmented() -> (Vec<u8>, usize) {
    let mut file = bytes("streams/v240-init.mp4");
    let mut last = 0;
    for i in 0..3 {
        last = file.len();
        file.extend(bytes(&format!("streams/v240-{i}.m4s")));
    }
    // (the last segment's own fragment: after its styp and sidx)
    let moof = file[last..].windows(4).position(|w| w == b"moof").expect("a fragment") - 4;
    (file, last + moof)
}

#[test]
fn a_fragmented_files_length_is_found_in_its_fragments() {
    let (mut file, last) = fragmented();
    assert_eq!(of_bytes(&file, Budget::LOCAL).duration_ms, Some(3000), "walked");
    assert_eq!(of_bytes(&file, Budget::REMOTE).duration_ms, None, "a request for each fragment: not walked");
    assert_eq!(of_bytes(&bytes("streams/dash-sidx.mp4"), Budget::REMOTE).duration_ms, Some(3000), "its index says");

    // An index at its end (mfra: one tfra of one entry, then mfro): its last fragment is read alone.
    let mut tfra = Vec::new();
    for word in [0u32, 1, 0, 1, 0, last as u32] {
        tfra.extend(word.to_be_bytes());
    }
    tfra.extend([1, 1, 1]);
    let total = 8 + 8 + tfra.len() as u32 + 16;
    file.extend(total.to_be_bytes());
    file.extend(b"mfra");
    file.extend((8 + tfra.len() as u32).to_be_bytes());
    file.extend(b"tfra");
    file.extend(&tfra);
    file.extend(16u32.to_be_bytes());
    file.extend(b"mfro");
    file.extend(0u32.to_be_bytes());
    file.extend(total.to_be_bytes());
    assert_eq!(of_bytes(&file, Budget::REMOTE).duration_ms, Some(3000), "its index at the end");
}

#[test]
fn a_recording_that_doesnt_say_its_length_is_measured() {
    // (clip.mkv's Duration made Void: as a browser's MediaRecorder leaves it out)
    let mut file = bytes("clip.mkv");
    let at = file.windows(3).position(|w| w == [0x44, 0x89, 0x88]).expect("a Duration");
    file[at..at + 2].copy_from_slice(&[0xEC, 0x89]);
    for budget in [Budget::LOCAL, Budget::REMOTE] {
        let ms = of_bytes(&file, budget).duration_ms.expect("a length");
        assert!((2_900..=3_029).contains(&ms), "{ms}");
    }
}

/// Every length a file can be cut at (of the larger ones: each in their headers, then in steps).
fn cuts(len: usize) -> impl Iterator<Item = usize> {
    (0..len).filter(move |n| len < 10_000 || *n < 2_000 || n % 97 == 0 || len - n < 2_000)
}

#[test]
fn files_cut_short_anywhere_are_read_without_harm() {
    for name in FIXTURES {
        let data = bytes(name);
        for n in cuts(data.len()) {
            for budget in [Budget::LOCAL, Budget::REMOTE] {
                probe_source(&mut Bytes(&data[..n]), budget);
            }
            container::probe(&mut Bytes(&data[..n]));
        }
        assert_eq!(probe_source(&mut Bytes(&data[..7]), Budget::LOCAL), ProbeOutcome::Unreadable, "{name}");
    }
}

#[test]
fn damaged_files_are_read_without_harm() {
    // (a generator of its own: the same damage every run)
    let mut state = 0x2545_F491_4F6C_DD1Du64;
    let mut random = move || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    for name in FIXTURES {
        let data = bytes(name);
        for _ in 0..1_500 {
            let mut damaged = data.clone();
            for _ in 0..1 + random() % 4 {
                let at = random() as usize % damaged.len();
                // (lengths and counts at their largest are what overflows)
                let value = [0xFF, 0x00, 0x7F, 0x80, random() as u8][random() as usize % 5];
                let end = (at + 1 + random() as usize % 8).min(damaged.len());
                damaged[at..end].fill(value);
            }
            probe_source(&mut Bytes(&damaged), Budget::LOCAL);
            container::probe(&mut Bytes(&damaged));
        }
    }
}

#[test]
fn a_transport_stream_is_what_ffprobe_says() {
    let probe = of("streams/ts-0.ts");
    assert_eq!(probe.mime_type.as_deref(), Some("video/mp2ts"));
    // (from its first sound to its last picture)
    assert_eq!(probe.duration_ms, Some(1021));
    let v = probe.video.as_ref().unwrap();
    assert_eq!((v.width, v.height, v.frame_rate, v.bit_depth), (320, 240, Some(30.0), Some(8)));
    assert_eq!((v.mime_type.as_deref(), v.codecs.as_deref()), (Some("video/avc"), Some("avc3.42c00d")));
    let sound = ProbedAudioTrack {
        mime_type: Some("audio/mp4a-latm".into()),
        channels: Some(2),
        sample_rate: Some(48_000),
        is_default: true,
        ..ProbedAudioTrack::default()
    };
    assert_eq!(probe.audio_tracks, [sound]);
    // As a page fetches it: the same, but for its length where its end isn't known.
    let data = bytes("streams/ts-0.ts");
    let mut parts = Fetched::new(data.len() as u64, vec![(0, data.clone())]);
    assert_eq!(known(probe_source(&mut parts, Budget::REMOTE)), probe);
    let mut endless = Fetched::new(u64::MAX / 2, vec![(0, data)]);
    let cut = known(probe_source(&mut endless, Budget::REMOTE));
    assert!(lacks(&cut) && !lacks(&probe));
    assert_eq!(completed(cut, Some(probe.clone())), probe);
}

#[test]
fn what_isnt_read_here_is_left_to_the_platform() {
    let none = BTreeMap::new();
    assert_eq!(probe_uri(&path("streams/hls-ts.m3u8"), &none), ProbeOutcome::Unknown);
    assert_eq!(probe_uri("data:video/mp4;base64,AAAA", &none), ProbeOutcome::Unknown);
    assert_eq!(probe_uri(&path("missing.mp4"), &none), ProbeOutcome::Unreadable);
    assert_eq!(probe_uri(&path(""), &none), ProbeOutcome::Unreadable, "a folder");
}

#[test]
fn parts_not_fetched_yet_are_asked_for() {
    let data = bytes("short.mp4");
    for len in [data.len() as u64, u64::MAX / 2] {
        assert_eq!(fetched(&data, len), of("short.mp4"), "{len}");
    }
}

/// `data` probed as a page does: from its first bytes, then the parts missing, its length known or not.
fn fetched(data: &[u8], len: u64) -> MediaProbe {
    let mut file = Fetched::new(len, vec![(0, data[..64].to_vec())]);
    let mut rounds = 0;
    loop {
        let outcome = probe_source(&mut file, Budget::REMOTE);
        let Some(at) = file.missing() else { return known(outcome) };
        match data.get(at as usize..(at as usize).saturating_add(512).min(data.len())) {
            Some(part) if !part.is_empty() => file.add(at, part.to_vec()),
            _ => file.end_at(at),
        }
        rounds += 1;
        assert!(rounds < 20);
    }
}

/// A server of one file, with ranges or without.
struct Server {
    data: Vec<u8>,
    ranges: bool,
    requests: AtomicU64,
    sent: AtomicU64,
}

impl MediaHttp for Server {
    fn get(
        &self,
        url: &str,
        headers: &[(String, String)],
        range: Option<(u64, Option<u64>)>,
    ) -> Result<HttpResponse, String> {
        self.requests.fetch_add(1, Ordering::Relaxed);
        if !url.ends_with("/a") || headers != [("X-Key".to_string(), "1".to_string())] {
            return Ok(HttpResponse { status: 403, ..HttpResponse::default() });
        }
        let len = self.data.len();
        let (first, last) = range
            .filter(|_| self.ranges)
            .map_or((0, len), |(first, last)| (first as usize, last.map_or(len, |l| (l as usize + 1).min(len))));
        let body = self.data.get(first..last).unwrap_or(&[]).to_vec();
        self.sent.fetch_add(body.len() as u64, Ordering::Relaxed);
        let status = if self.ranges { 206 } else { 200 };
        Ok(HttpResponse { status, body, total_length: Some(len as u64), ..HttpResponse::default() })
    }
}

#[test]
fn a_url_is_read_in_few_requests() {
    // short.mp4 with 20 MB of something else between its header and its pictures' index.
    let data = bytes("short.mp4");
    let ftyp = u32::from_be_bytes(data[..4].try_into().unwrap()) as usize;
    let mut file = data[..ftyp].to_vec();
    let gap = 20_000_000u32;
    file.extend(gap.to_be_bytes());
    file.extend(b"free");
    file.resize(ftyp + gap as usize, 0);
    file.extend(&data[ftyp..]);
    let headers = BTreeMap::from([("X-Key".to_string(), "1".to_string())]);
    let server = |data: &[u8], ranges| {
        Arc::new(Server { data: data.to_vec(), ranges, requests: AtomicU64::new(0), sent: AtomicU64::new(0) })
    };
    let with_ranges = server(&file, true);
    let probe = known(probe_http(with_ranges.clone(), "http://x/a", &headers));
    assert_eq!(probe, of("short.mp4"));
    let (requests, sent) = (with_ranges.requests.load(Ordering::Relaxed), with_ranges.sent.load(Ordering::Relaxed));
    assert!(requests <= 3 && sent < 1 << 20, "{requests} requests, {sent} bytes");

    // A server without ranges: a small file whole; a large one whose header is far in is left to the platform.
    assert_eq!(known(probe_http(server(&data, false), "http://x/a", &headers)), probe);
    assert_eq!(probe_http(server(&file, false), "http://x/a", &headers), ProbeOutcome::Unknown);
    // Refused, and missing.
    assert_eq!(probe_http(server(&data, true), "http://x/a", &BTreeMap::new()), ProbeOutcome::Unreadable);
    assert_eq!(probe_http(server(&data, true), "http://x/b", &headers), ProbeOutcome::Unreadable);
}

#[test]
fn a_decoders_configuration_completes_what_is_known() {
    // The parameter sets of hdr10.mp4 and short.mp4 as a decoder is given them.
    let units = |name: &str, record: &[u8; 4], first: usize| {
        let data = bytes(name);
        let at = data.windows(4).position(|w| w == record).expect("a record") + 4;
        let n = usize::from(u16::from_be_bytes([data[at + first], data[at + first + 1]]));
        [&[0, 0, 0, 1][..], &data[at + first + 2..at + first + 2 + n]].concat()
    };
    let complete = |mime: &str, config: &[u8], colors_known| {
        let mut v = ProbedVideo { mime_type: Some(mime.into()), ..ProbedVideo::default() };
        v.complete_from(config, colors_known);
        v
    };
    // (avcC: its one SPS after 6 bytes)
    let avc = complete("video/avc", &units("short.mp4", b"avcC", 6), false);
    assert_eq!((avc.codecs.as_deref(), avc.dynamic_range), (Some("avc3.42c00b"), DynamicRange::Sdr));
    // (hvcC: 22 bytes, the count of arrays, a VPS's array; the SPS's follows it)
    let vps = units("hdr10.mp4", b"hvcC", 26).len() - 4;
    let config = units("hdr10.mp4", b"hvcC", 26 + 2 + vps + 3);
    let hevc = complete("video/hevc", &config, false);
    assert_eq!((hevc.codecs.as_deref(), hevc.bit_depth), (Some("hev1.2.4.L255.90"), Some(10)));
    assert_eq!((hevc.dynamic_range, hevc.color.primaries), (DynamicRange::Hdr10, ColorPrimaries::Bt2020));
    assert_eq!(complete("video/hevc", &config, true).dynamic_range, DynamicRange::Sdr);
    for n in 0..config.len() {
        complete("video/hevc", &config[..n], false);
        complete("video/avc", &config[..n], false);
    }
}

#[test]
fn a_dynamic_range_is_told_as_kotlin_does() {
    use kompoz_runtime::kt::KtAs;
    let dolby = DynamicRange::DolbyVision { profile: 8, compatibility_id: 1 };
    assert_eq!(dolby.to_string(), "DolbyVision(profile=8, compatibilityId=1)");
    assert_eq!(DynamicRange::Hdr10Plus.to_string(), "Hdr10Plus");
    let as_dolby: Option<DynamicRangeDolbyVision> = dolby.kt_as_safe();
    assert_eq!(as_dolby.map(|d| (d.profile(), d.compatibility_id())), Some((8, 1)));
    assert!(dolby.is_hdr() && !DynamicRange::Sdr.is_hdr());
}

#[test]
fn other_containers_are_what_ffprobe_says() {
    // (stage 19: make-containers.sh's; sw-sound.ogg is make-software.sh's)
    #[rustfmt::skip]
    let expected: [(&str, &str, i64, Option<(i32, i32, &str)>, Option<(&str, i32, i32)>); 8] = [
        ("avi.avi", "video/x-msvideo", 1600, Some((64, 48, "video/mp4v-es")), Some(("audio/mpeg", 1, 44_100))),
        ("ps.mpg", "video/mp2p", 1515, Some((64, 48, "video/mpeg2")), Some(("audio/mpeg-L2", 1, 44_100))),
        ("flv.flv", "video/x-flv", 1525, Some((64, 48, "video/x-flv")), Some(("audio/mpeg", 1, 44_100))),
        ("asf.wmv", "video/x-ms-asf", 1546, Some((64, 48, "video/x-ms-wmv")), Some(("audio/x-ms-wma", 1, 44_100))),
        ("tone.flac", "audio/flac", 1500, None, Some(("audio/flac", 1, 44_100))),
        ("tone.mp3", "audio/mpeg", 1500, None, Some(("audio/mpeg", 1, 44_100))),
        ("tone.wav", "audio/wav", 1500, None, Some(("audio/raw", 1, 8_000))),
        ("sw-sound.ogg", "audio/ogg", 2000, None, Some(("audio/vorbis", 1, 48_000))),
    ];
    for (name, container, ms, video, audio) in expected {
        let probe = of(name);
        assert_eq!((probe.mime_type.as_deref(), probe.duration_ms), (Some(container), Some(ms)), "{name}");
        let v = probe.video.as_ref().map(|v| (v.width, v.height, v.mime_type.as_deref().unwrap_or("")));
        assert_eq!(v, video, "{name}");
        // (FFmpeg's ASF says no time per frame: it writes no extended stream properties)
        if video.is_some() && name != "asf.wmv" {
            assert!(probe.video.as_ref().and_then(|v| v.frame_rate).is_some_and(|r| (r - 10.0).abs() < 0.01), "{name}");
        }
        let a = probe
            .audio_tracks
            .first()
            .map(|a| (a.mime_type.as_deref().unwrap_or(""), a.channels.unwrap_or(0), a.sample_rate.unwrap_or(0)));
        assert_eq!(a, audio, "{name}");
    }
    // Cut short anywhere, and damaged, they are read without harm.
    for name in ["avi.avi", "ps.mpg", "flv.flv", "asf.wmv"] {
        let data = bytes(name);
        for n in cuts(data.len()) {
            let _ = probe_source(&mut Bytes(&data[..n]), Budget::LOCAL);
        }
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        for _ in 0..200 {
            let mut damaged = data.clone();
            for _ in 0..8 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let at = (seed % damaged.len() as u64) as usize;
                damaged[at] = (seed >> 32) as u8;
            }
            let _ = probe_source(&mut Bytes(&damaged), Budget::LOCAL);
        }
    }
}
