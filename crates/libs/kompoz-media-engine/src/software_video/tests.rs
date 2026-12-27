//! KompozR's own video decoding in the player, on streams FFmpeg makes here (skipped where there is no `ffmpeg`
//! with the encoders): every container read with its times and key frames, seeks, the frames shown against a
//! clock, frames dropped when late, the engine of our own, the tracks' `playable`, the decoders' mode.

use super::demux::{Container, VideoDemuxer};
use super::presenter::{CodedSource, PresentationClock, PresenterEvent, SoftwareVideo, SourceNext};
use super::{SoftwareVideoDecoder, VideoCodec, xiph_lace, xiph_unlace};
use crate::engine::{SerialQueue, SessionEvent, SessionListener, VideoOutput};
use crate::types::{ExtensionRendererMode, SeekMode, TrackType};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 30 frames a second, a key frame every 10.
const FRAMES: usize = 30;
const FRAME_US: i64 = 33_333;

fn dir() -> PathBuf {
    let d = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../target/tmp/kompoz-software-video"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A stream FFmpeg makes (`name`, made once), or none without FFmpeg or the encoder.
fn stream(name: &str, video: &[&str], audio: bool, format: &[&str]) -> Option<PathBuf> {
    let path = dir().join(name);
    if path.exists() {
        return Some(path);
    }
    // (tests make the same stream at once: a file each)
    let tmp = dir()
        .join(format!("tmp-{}-{:?}-{name}", std::process::id(), std::thread::current().id()).replace(['(', ')'], ""));
    let mut c = Command::new("ffmpeg");
    c.args(["-hide_banner", "-loglevel", "error", "-y", "-f", "lavfi", "-i", "testsrc2=size=64x48:rate=30"]);
    if audio {
        c.args(["-f", "lavfi", "-i", "sine=frequency=440:sample_rate=48000"]);
    }
    c.args(["-frames:v", &FRAMES.to_string(), "-g", "10", "-keyint_min", "10"]);
    c.args(video);
    if audio {
        c.args(["-t", "1"]);
    }
    c.args(format);
    c.arg(&tmp);
    match c.status() {
        Ok(s) if s.success() => {
            std::fs::rename(&tmp, &path).ok()?;
            Some(path)
        }
        _ => {
            let _ = std::fs::remove_file(&tmp);
            eprintln!("  ({name}: no ffmpeg or encoder here; skipped)");
            None
        }
    }
}

const VP9: &[&str] = &["-c:v", "libvpx-vp9", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "200k"];
const VP8: &[&str] = &["-c:v", "libvpx", "-deadline", "realtime", "-cpu-used", "8", "-b:v", "200k"];
const AV1: &[&str] = &["-c:v", "libaom-av1", "-cpu-used", "8", "-usage", "realtime", "-b:v", "200k"];
const THEORA: &[&str] = &["-c:v", "libtheora", "-q:v", "5"];

/// Every stream the tests read: (file, container, codec).
fn streams() -> Vec<(PathBuf, Container, VideoCodec)> {
    let made = [
        ("vp9.webm", VP9, true, &["-c:a", "libopus"][..], Container::Matroska, VideoCodec::Vp9),
        // (a live WebM: clusters of unknown size, no cues: seeks walk the clusters)
        ("vp9-live.webm", VP9, false, &["-live", "1", "-f", "webm"][..], Container::Matroska, VideoCodec::Vp9),
        ("vp8.webm", VP8, true, &["-c:a", "libvorbis"][..], Container::Matroska, VideoCodec::Vp8),
        ("av1.webm", AV1, false, &[][..], Container::Matroska, VideoCodec::Av1),
        ("theora.mkv", THEORA, false, &[][..], Container::Matroska, VideoCodec::Theora),
        ("av1.mp4", AV1, true, &["-c:a", "aac"][..], Container::Mp4, VideoCodec::Av1),
        ("vp9.mp4", VP9, false, &[][..], Container::Mp4, VideoCodec::Vp9),
        ("vp9-frag.mp4", VP9, false, &["-movflags", "frag_keyframe+empty_moov"][..], Container::Mp4, VideoCodec::Vp9),
        ("theora.ogv", THEORA, true, &["-c:a", "libvorbis"][..], Container::Ogg, VideoCodec::Theora),
        ("vp9.ivf", VP9, false, &[][..], Container::Ivf, VideoCodec::Vp9),
        ("vp8.ivf", VP8, false, &[][..], Container::Ivf, VideoCodec::Vp8),
        ("av1.ivf", AV1, false, &[][..], Container::Ivf, VideoCodec::Av1),
    ];
    made.into_iter()
        .filter_map(|(name, v, a, f, container, codec)| Some((stream(name, v, a, f)?, container, codec)))
        .collect()
}

fn frames(d: &mut VideoDemuxer) -> Vec<(i64, bool, usize)> {
    let mut out = Vec::new();
    loop {
        match d.next() {
            SourceNext::Frame(f) => out.push((f.pts_us, f.key, f.data.len())),
            SourceNext::Pending => continue,
            SourceNext::End => return out,
        }
    }
}

fn near(a: i64, b: i64) -> bool {
    (a - b).abs() <= 1_000
}

#[test]
fn containers_give_every_frame_with_its_time_and_key_frames() {
    for (path, container, codec) in streams() {
        let mut d = VideoDemuxer::open_file(&path).unwrap_or_else(|| panic!("{}: not opened", path.display()));
        let info = d.info().clone();
        assert_eq!(info.container, container, "{}", path.display());
        let video = info.video.clone().unwrap();
        assert_eq!(video.codec, Some(codec), "{}", path.display());
        assert_eq!((video.width, video.height), (64, 48), "{}", path.display());
        // (a live file says no duration)
        let live = path.to_string_lossy().contains("live");
        assert!(
            (live && info.duration_us == 0) || (990_000..=1_100_000).contains(&info.duration_us),
            "{}: {}",
            path.display(),
            info.duration_us
        );
        let all = frames(&mut d);
        assert_eq!(all.len(), FRAMES, "{}", path.display());
        for (i, (pts, key, size)) in all.iter().enumerate() {
            assert!(near(*pts, i as i64 * FRAME_US), "{} frame {i}: {pts}", path.display());
            assert_eq!(*key, i % 10 == 0, "{} frame {i}", path.display());
            assert!(*size > 0 || codec == VideoCodec::Theora, "{} frame {i}", path.display());
        }
        // (each decodes, every frame given)
        let mut decoder = SoftwareVideoDecoder::new(codec, &video.config, video.hints, 2).unwrap();
        d.seek(0);
        let mut out = Vec::new();
        loop {
            match d.next() {
                SourceNext::Frame(f) => decoder.decode(&f.data, f.pts_us, &mut out).unwrap(),
                SourceNext::Pending => continue,
                SourceNext::End => break,
            }
        }
        decoder.drain(&mut out);
        assert_eq!(out.len(), FRAMES, "{}", path.display());
        assert!(out.windows(2).all(|w| w[0].pts_us < w[1].pts_us), "{}", path.display());
        assert_eq!(out[0].frame.display_size, (64, 48), "{}", path.display());
    }
}

/// VP9 on threads (frame-parallel: frames given a packet or two late, at the end by the drain) gives the frames one
/// thread does, each with its own packet's time, a reset with frames inside the decoder included.
#[test]
fn threaded_vp9_gives_late_frames_with_their_times() {
    use kompoz_video::VideoBuffer;
    let Some(path) = stream("vp9.ivf", VP9, false, &[]) else { return };
    let run = |threads: usize| {
        let mut d = VideoDemuxer::open_file(&path).unwrap();
        let v = d.info().video.clone().unwrap();
        let mut decoder = SoftwareVideoDecoder::new(VideoCodec::Vp9, &v.config, v.hints, threads).unwrap();
        let mut out = Vec::new();
        // (the first frames, a reset with some still inside the decoder, then the stream from its second key frame)
        for _ in 0..5 {
            let SourceNext::Frame(f) = d.next() else { panic!("no frame") };
            decoder.decode(&f.data, f.pts_us, &mut out).unwrap();
        }
        decoder.reset();
        out.clear();
        let mut started = false;
        loop {
            match d.next() {
                SourceNext::Frame(f) if started || f.key => {
                    started = true;
                    decoder.decode(&f.data, f.pts_us, &mut out).unwrap()
                }
                SourceNext::Frame(_) => {}
                SourceNext::Pending => continue,
                SourceNext::End => break,
            }
        }
        decoder.drain(&mut out);
        out.into_iter()
            .map(|f| match &f.frame.buffer {
                // (the visible samples: the rows' padding is whatever the decoder's pooled planes held)
                VideoBuffer::Planes { data, planes } => {
                    let bytes = (**data).as_ref();
                    let (w, h) = (f.frame.width as usize, f.frame.height as usize);
                    let mut visible = Vec::new();
                    for (i, p) in planes.iter().enumerate() {
                        let (pw, ph) = if i == 0 { (w, h) } else { (w.div_ceil(2), h.div_ceil(2)) };
                        for y in 0..ph {
                            visible.extend_from_slice(&bytes[p.offset + y * p.stride..][..pw]);
                        }
                    }
                    (f.pts_us, visible)
                }
                b => panic!("{b:?}"),
            })
            .collect::<Vec<_>>()
    };
    let one = run(1);
    assert_eq!(one.len(), FRAMES - 10);
    for (i, (pts, _)) in one.iter().enumerate() {
        assert!(near(*pts, (i as i64 + 10) * FRAME_US), "frame {i}: {pts}");
    }
    for threads in [2, 4] {
        assert!(run(threads) == one, "{threads} threads");
    }
}

#[test]
fn seeks_land_on_the_key_frame_before() {
    for (path, _, _) in streams() {
        let mut d = VideoDemuxer::open_file(&path).unwrap();
        for (target, key) in [(500_000, 10), (0, 0), (900_000, 20), (340_000, 10), (100_000, 0)] {
            let landed = d.seek(target);
            assert!(landed.is_some_and(|l| near(l, key * FRAME_US)), "{} to {target}: {landed:?}", path.display());
            let SourceNext::Frame(f) = d.next() else { panic!("{}: nothing after a seek", path.display()) };
            assert!(f.key && near(f.pts_us, key * FRAME_US), "{} to {target}: {} {}", path.display(), f.pts_us, f.key);
        }
    }
}

#[test]
fn tracks_say_which_are_playable() {
    let Some(path) = stream("vp9.webm", VP9, true, &["-c:a", "libopus"]) else { return };
    let d = VideoDemuxer::open_file(&path).unwrap();
    assert!(d.info().webm);
    let id = d.info().sound[0].id;
    let tracks = super::tracks_of(d.info(), Some(id));
    let video = tracks.iter().find(|t| t.r#type == TrackType::VIDEO).unwrap();
    assert!(video.playable && video.selected);
    assert_eq!(video.sample_mime_type.as_deref(), Some("video/x-vnd.on2.vp9"));
    // (Opus: KompozR's own decoder plays it, the track chosen)
    let audio = tracks.iter().find(|t| t.r#type == TrackType::AUDIO).unwrap();
    assert!(audio.playable && audio.selected);
    assert_eq!(audio.sample_mime_type.as_deref(), Some("audio/opus"));
    // (a film whose picture plays isn't refused for its sound)
    assert_eq!(crate::engine::unplayable_sound(&tracks, true), None);
}

#[test]
fn the_mode_chooses_whose_decoder() {
    use ExtensionRendererMode::*;
    assert!(!super::uses_ours(OFF, "video/x-vnd.on2.vp9", false));
    assert!(super::uses_ours(ON, "video/x-vnd.on2.vp9", false));
    assert!(!super::uses_ours(ON, "video/x-vnd.on2.vp9", true));
    assert!(super::uses_ours(PREFER, "video/av01", true));
    assert!(!super::uses_ours(PREFER, "video/avc", false));
    assert_eq!(ExtensionRendererMode::default(), ON);
}

#[test]
fn key_frames_are_told_from_the_bitstream() {
    assert!(VideoCodec::Vp8.is_key_frame(&[0x50, 0x02, 0]));
    assert!(!VideoCodec::Vp8.is_key_frame(&[0x51, 0x02, 0]));
    // (VP9 profile 0: frame marker 10, profile 00, show_existing 0, frame_type 0 / 1)
    assert!(VideoCodec::Vp9.is_key_frame(&[0b1000_0010]));
    assert!(!VideoCodec::Vp9.is_key_frame(&[0b1000_0110]));
    assert!(!VideoCodec::Vp9.is_key_frame(&[0b1000_1000]));
    // (AV1: a temporal delimiter, then a sequence header)
    assert!(VideoCodec::Av1.is_key_frame(&[0x12, 0x00, 0x0A, 0x01, 0x00]));
    assert!(!VideoCodec::Av1.is_key_frame(&[0x12, 0x00, 0x32, 0x01, 0x00]));
    assert!(VideoCodec::Theora.is_key_frame(&[0x00]));
    assert!(!VideoCodec::Theora.is_key_frame(&[0x40]));
    assert!(!VideoCodec::Theora.is_key_frame(&[0x80]));
    let laced = xiph_lace(&[&[1; 300], &[2; 3], &[3; 5]]);
    let back = xiph_unlace(&laced).unwrap();
    assert_eq!(back.iter().map(|p| p.len()).collect::<Vec<_>>(), vec![300, 3, 5]);
    assert_eq!(VideoCodec::of_mime("video/x-vp9, profile=(string)2"), Some(VideoCodec::Vp9));
    assert_eq!(VideoCodec::of_fourcc(b"AV01"), Some(VideoCodec::Av1));
}

#[test]
fn damaged_files_end_without_panicking() {
    for (path, _, _) in streams() {
        let bytes = std::fs::read(&path).unwrap();
        let mut seed = 0x2545_F491_4F6C_DD1Du64;
        for round in 0..40 {
            let mut b = bytes.clone();
            if round % 2 == 0 {
                b.truncate((seed % b.len() as u64) as usize);
            }
            for _ in 0..8 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let at = (seed % b.len().max(1) as u64) as usize;
                if let Some(x) = b.get_mut(at) {
                    *x ^= (seed >> 32) as u8;
                }
            }
            let Some(mut d) = VideoDemuxer::open_bytes(b) else { continue };
            let video = d.info().video.clone();
            let mut decoder =
                video.as_ref().and_then(|v| SoftwareVideoDecoder::new(v.codec?, &v.config, v.hints, 1).ok());
            let mut out = Vec::new();
            for _ in 0..1000 {
                match d.next() {
                    SourceNext::Frame(f) => {
                        if let Some(dec) = decoder.as_mut() {
                            let _ = dec.decode(&f.data, f.pts_us, &mut out);
                            out.clear();
                        }
                    }
                    SourceNext::Pending => {}
                    SourceNext::End => break,
                }
            }
            d.seek(400_000);
            let _ = d.next();
        }
    }
}

#[test]
fn ivf_frame_times_past_an_i64_of_us_are_no_overflow() {
    // (the weekly fuzz run's finding, run 51679848052: two frames i64::MAX µs apart, the duration (the last frame's
    // time and that step) overflowed; now the furthest time there is)
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/fuzz/far-frame-times.ivf");
    let mut d = VideoDemuxer::open_bytes(std::fs::read(path).unwrap()).expect("an IVF");
    assert_eq!(d.info().duration_us, i64::MAX);
    assert_eq!(frames(&mut d).iter().map(|f| f.0).collect::<Vec<_>>(), [0, i64::MAX]);
    // A frame whose time is past an i64 of µs (10^13 s) ends the index; times further apart than an i64 say no
    // frame rate.
    let ivf = |pts: [i64; 2]| {
        let mut b = b"DKIF\0\0\x20\0VP80\x10\0\x10\0\x01\0\0\0\x01\0\0\0\x02\0\0\0\0\0\0\0".to_vec();
        for p in pts {
            b.extend([4, 0, 0, 0]);
            b.extend(p.to_le_bytes());
            b.extend([0; 4]);
        }
        b
    };
    let mut d = VideoDemuxer::open_bytes(ivf([0, 10_000_000_000_000])).expect("an IVF");
    assert_eq!(frames(&mut d).iter().map(|f| f.0).collect::<Vec<_>>(), [0]);
    let mut d = VideoDemuxer::open_bytes(ivf([-9_000_000_000_000, 9_000_000_000_000])).expect("an IVF");
    assert_eq!(d.info().video.as_ref().and_then(|v| v.frame_rate), None);
    assert_eq!(frames(&mut d).len(), 2);
}

#[test]
fn an_mpeg_audio_header_inside_the_id3v1_tag_is_no_frame() {
    // (found fuzzing this branch: a header in a file's last 128 bytes, an ID3v1 tag's; the stream's end, where the tag
    // starts, was before its first frame, and their difference underflowed)
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../kompoz-media/tests/media/fuzz/frame-in-id3v1-tag.mp3");
    assert!(VideoDemuxer::open_bytes(std::fs::read(path).unwrap()).is_none());
    // The same frame before the tag is the stream's.
    let mut file = std::fs::read(path).unwrap()[10..].to_vec();
    file.resize(417, 0);
    file.extend(std::fs::read(path).unwrap());
    let d = VideoDemuxer::open_bytes(file).expect("an MPEG audio file");
    assert_eq!(d.info().container, Container::Mpa);
}

#[test]
fn matroska_times_past_an_i64_of_us_are_refused() {
    // Clusters at timestamps of i64::MAX and u64::MAX ticks of a millisecond: their blocks' times are past any i64 of
    // µs (the first one's tick after it overflowed), refused, read or walked to in a seek; an empty DiscardPadding
    // says nothing (it was shifted by 64 bits).
    let entry = [ebml(0xD7, &[1]), ebml(0x83, &[1]), ebml(0x86, b"V_VP8")].concat();
    let block = |ms: i16| [&[0x81u8][..], &ms.to_be_bytes(), &[0x80], &[0u8; 4]].concat();
    let group = [ebml(0xA1, &block(0)), ebml(0x75A2, &[])].concat();
    let early = [ebml(0xE7, &[0]), ebml(0xA0, &group), ebml(0xA3, &block(33))].concat();
    let later = [ebml(0xE7, &i64::MAX.to_be_bytes()), ebml(0xA3, &block(1))].concat();
    let late = [ebml(0xE7, &[0xFF; 8]), ebml(0xA3, &block(-1)), ebml(0xA0, &ebml(0xA1, &block(0)))].concat();
    let info = ebml(0x1549_A966, &ebml(0x2A_D7B1, &1_000_000u32.to_be_bytes()));
    let tracks = ebml(0x1654_AE6B, &ebml(0xAE, &entry));
    let segment =
        [info, tracks, ebml(0x1F43_B675, &early), ebml(0x1F43_B675, &later), ebml(0x1F43_B675, &late)].concat();
    let file = [ebml(0x1A45_DFA3, &ebml(0x4282, b"webm")), ebml(0x1853_8067, &segment)].concat();
    let mut d = VideoDemuxer::open_bytes(file).expect("a WebM");
    assert_eq!(frames(&mut d).iter().map(|f| f.0).collect::<Vec<_>>(), [0, 33_000]);
    d.seek(i64::MAX);
    assert!(frames(&mut d).iter().all(|f| f.0 <= 33_000));
}

/// A clock a test sets.
#[derive(Default)]
struct TestClock {
    now: AtomicI64,
    running: std::sync::atomic::AtomicBool,
}

impl PresentationClock for TestClock {
    fn now_us(&self) -> Option<i64> {
        self.running.load(Ordering::SeqCst).then(|| self.now.load(Ordering::SeqCst))
    }
    fn rate(&self) -> f64 {
        if self.running.load(Ordering::SeqCst) { 1.0 } else { 0.0 }
    }
}

fn wait_for(what: &str, mut f: impl FnMut() -> bool) {
    let start = Instant::now();
    while !f() {
        assert!(start.elapsed() < Duration::from_secs(20), "timed out waiting for {what}");
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn presenter(path: &std::path::Path) -> (SoftwareVideo, Arc<TestClock>, Arc<Mutex<Vec<PresenterEvent>>>, VideoOutput) {
    let d = VideoDemuxer::open_file(path).unwrap();
    let v = d.info().video.clone().unwrap();
    let decoder = SoftwareVideoDecoder::new(v.codec.unwrap(), &v.config, v.hints, 2).unwrap();
    let clock = Arc::new(TestClock::default());
    let events = Arc::new(Mutex::new(Vec::new()));
    let output = VideoOutput::new();
    let e = Arc::clone(&events);
    let video = SoftwareVideo::start(
        Box::new(d),
        decoder,
        output.clone(),
        clock.clone(),
        Box::new(move |event| e.lock().unwrap().push(event)),
    );
    (video, clock, events, output)
}

#[test]
fn frames_show_when_the_clock_reaches_them() {
    for (path, _, _) in streams() {
        let (video, clock, events, _) = presenter(&path);
        // (the first frame at once, before the clock runs: a paused player's picture)
        wait_for("the first frame", || video.displayed_us() == Some(0));
        // (its event told just after it's on the output: waited for, not raced)
        wait_for("the first frame's event", || {
            events.lock().unwrap().contains(&PresenterEvent::Shown { pts_us: 0, seek: 0 })
        });
        assert!(events.lock().unwrap().contains(&PresenterEvent::Size(64, 48)));
        clock.running.store(true, Ordering::SeqCst);
        for frame in [3i64, 4, 12, 13, 29] {
            let t = frame * FRAME_US + 5_000;
            clock.now.store(t, Ordering::SeqCst);
            video.wake();
            wait_for("the frame due", || video.displayed_us().is_some_and(|d| near(d, frame * FRAME_US)));
            // (never a frame ahead of the clock)
            std::thread::sleep(Duration::from_millis(15));
            assert!(near(video.displayed_us().unwrap(), frame * FRAME_US), "{} at {t}", path.display());
        }
        wait_for("the end", || events.lock().unwrap().contains(&PresenterEvent::Ended));
        let stats = video.stats();
        // (frames passed by the clock's jumps were dropped, not shown)
        assert!(stats.dropped > 0 && stats.shown >= 6, "{}: {stats:?}", path.display());
        video.release();
    }
}

/// (stage 20) The start's and each seek's first frame is background work until it is shown (what a test's idle and a
/// headless script's frames wait for); a seek waited for from the moment it is asked; nothing once released.
#[test]
fn first_frames_are_background_work_until_shown() {
    for (path, _, _) in streams() {
        let (video, _clock, events, _) = presenter(&path);
        wait_for("the first frame no longer waited for", || !video.waits_for_first_frame());
        assert_eq!(video.displayed_us(), Some(0), "{}", path.display());
        let n = video.seek(500_000, true);
        let told =
            || events.lock().unwrap().iter().any(|e| matches!(e, PresenterEvent::Shown { seek, .. } if *seek == n));
        // (from the seek asked until its frame is shown and told: no longer waited for only once it is told)
        for _ in 0..200 {
            let waits = video.waits_for_first_frame();
            assert!(waits || told(), "{}: a seek's frame not waited for before it was told", path.display());
            if !waits {
                break;
            }
            std::thread::sleep(Duration::from_micros(200));
        }
        wait_for("the seek's frame no longer waited for", || !video.waits_for_first_frame());
        assert!(told(), "{}", path.display());
        // (a seek past the end: the last frame, then no wait)
        video.seek(5_000_000, true);
        wait_for("the seek past the end", || !video.waits_for_first_frame());
        // (released with a seek asked: nothing left waited for)
        video.seek(100_000, true);
        video.release();
        assert!(!video.waits_for_first_frame(), "{}", path.display());
    }
}

#[test]
fn exact_seeks_show_the_target_frame_and_key_seeks_the_key_frame() {
    for (path, _, _) in streams() {
        let (video, clock, events, _) = presenter(&path);
        wait_for("the first frame", || video.displayed_us().is_some());
        let n = video.seek(500_000, true);
        wait_for("the seek", || {
            events.lock().unwrap().iter().any(|e| matches!(e, PresenterEvent::Shown { seek, .. } if *seek == n))
        });
        let shown = video.displayed_us().unwrap();
        assert!(near(shown, 15 * FRAME_US), "{}: exact seek showed {shown}", path.display());
        // (a time between two frames: the frame on screen then, the one before it)
        let n = video.seek(15 * FRAME_US + FRAME_US / 2, true);
        wait_for("the seek between frames", || {
            events.lock().unwrap().iter().any(|e| matches!(e, PresenterEvent::Shown { seek, .. } if *seek == n))
        });
        let shown = video.displayed_us().unwrap();
        assert!(near(shown, 15 * FRAME_US), "{}: a seek between frames showed {shown}", path.display());
        let n = video.seek(500_000, false);
        wait_for("the key seek", || {
            events.lock().unwrap().iter().any(|e| matches!(e, PresenterEvent::Shown { seek, .. } if *seek == n))
        });
        assert!(near(video.displayed_us().unwrap(), 10 * FRAME_US), "{}", path.display());
        // (then playing from there)
        clock.now.store(20 * FRAME_US + 1000, Ordering::SeqCst);
        clock.running.store(true, Ordering::SeqCst);
        video.wake();
        wait_for("frame 20", || video.displayed_us().is_some_and(|d| near(d, 20 * FRAME_US)));
        // (a seek past the end shows the last frame)
        let n = video.seek(5_000_000, true);
        wait_for("the seek past the end", || {
            events.lock().unwrap().iter().any(|e| matches!(e, PresenterEvent::Shown { seek, .. } if *seek == n))
        });
        assert!(near(video.displayed_us().unwrap(), 29 * FRAME_US), "{}", path.display());
        video.release();
    }
}

#[test]
fn far_behind_the_clock_decoding_skips_to_the_next_key_frame() {
    let Some(path) = stream("vp9.ivf", VP9, false, &[]) else { return };
    let (video, clock, _, _) = presenter(&path);
    wait_for("the first frame", || video.displayed_us().is_some());
    // (the clock a second ahead of what is decoded: the frames up to the next key frame aren't decoded)
    clock.now.store(25 * FRAME_US, Ordering::SeqCst);
    clock.running.store(true, Ordering::SeqCst);
    video.wake();
    wait_for("frame 25", || video.displayed_us().is_some_and(|d| d >= 20 * FRAME_US));
    let stats = video.stats();
    assert!(stats.decoded < FRAMES as u64 - 5, "{stats:?}");
    assert!(stats.dropped >= 5, "{stats:?}");
    video.release();
}

#[test]
fn the_engine_of_our_own_plays_seeks_and_ends() {
    use crate::engine::PlaybackEngine;
    let Some(path) = stream("vp9.webm", VP9, true, &["-c:a", "libopus"]) else { return };
    let queue = Arc::new(SerialQueue::default());
    let listener = SessionListener::new(1, Arc::clone(&queue));
    let engine = super::SoftwareEngine::new(&crate::engine::EngineConfig::default());
    let session = engine.open(path.to_str().unwrap(), listener, &Default::default());
    let events = Arc::new(Mutex::new(Vec::<SessionEvent>::new()));
    let poll = |events: &Arc<Mutex<Vec<SessionEvent>>>| {
        let waker = std::task::Waker::noop();
        while let std::task::Poll::Ready(job) = queue.poll_next(waker) {
            if let crate::engine::Job::Event { event, .. } = job {
                events.lock().unwrap().push(event);
            }
        }
    };
    let has = |events: &Arc<Mutex<Vec<SessionEvent>>>, f: &dyn Fn(&SessionEvent) -> bool| {
        poll(events);
        events.lock().unwrap().iter().any(f)
    };
    wait_for("ready", || has(&events, &|e| matches!(e, SessionEvent::Ready(_))));
    let ready = events.lock().unwrap().iter().find_map(|e| match e {
        SessionEvent::Ready(i) => Some(i.clone()),
        _ => None,
    });
    let ready = ready.unwrap();
    assert_eq!((ready.width, ready.height), (64, 48));
    assert_eq!(ready.mime_type.as_deref(), Some("video/webm"));
    assert!(ready.duration_ms >= 990 && ready.duration_ms <= 1100, "{}", ready.duration_ms);
    let tracks = events.lock().unwrap().iter().find_map(|e| match e {
        SessionEvent::Tracks(t) => Some(t.clone()),
        _ => None,
    });
    assert!(tracks.unwrap().iter().any(|t| t.r#type == TrackType::AUDIO && t.playable && t.selected));
    let output = session.video_output().unwrap();
    wait_for("a frame", || session.displayed_frame_ms() == Some(0));
    assert!(output.generation() > 0);
    session.seek_to(600);
    wait_for("the seek", || has(&events, &|e| *e == SessionEvent::SeekCompleted(600)));
    assert_eq!(session.displayed_frame_ms(), Some(600));
    assert_eq!(session.position_ms(), 600);
    session.play();
    wait_for("the end", || has(&events, &|e| *e == SessionEvent::Ended));
    // (in real time: 0.4 s of picture left)
    assert!(session.stats().rendered_frames >= 5, "{:?}", session.stats());
    session.release();
    // (opening a media whose video this mode doesn't decode fails with a codec error)
    let config = crate::engine::EngineConfig {
        extension_renderer_mode: ExtensionRendererMode::OFF,
        ..crate::engine::EngineConfig::default()
    };
    let queue2 = Arc::new(SerialQueue::default());
    let off = super::SoftwareEngine::new(&config).open(
        path.to_str().unwrap(),
        SessionListener::new(1, Arc::clone(&queue2)),
        &Default::default(),
    );
    wait_for("the error", || {
        matches!(
            queue2.poll_next(std::task::Waker::noop()),
            std::task::Poll::Ready(crate::engine::Job::Event {
                event: SessionEvent::Error(crate::engine::SessionErrorKind::Codec, _),
                ..
            })
        )
    });
    off.release();
}

/// (stage 20) A loopback HTTP client of the test's own (the platform's isn't there): a GET without a range, its
/// answer's head and its chunked body handed over as they arrive.
struct LoopbackHttp;

impl crate::http::MediaHttp for LoopbackHttp {
    fn get(
        &self,
        _: &str,
        _: &[(String, String)],
        _: Option<(u64, Option<u64>)>,
    ) -> Result<crate::http::HttpResponse, String> {
        Err("the loopback client reads streams only".into())
    }

    fn stream(
        &self,
        url: &str,
        headers: &[(String, String)],
        sink: &mut dyn crate::http::HttpBodySink,
    ) -> Result<(), String> {
        use std::io::{BufRead, Read, Write};
        let rest = url.strip_prefix("http://").ok_or("not http")?;
        let (host, path) = rest.split_once('/').ok_or("no path")?;
        let mut c = std::net::TcpStream::connect(host).map_err(|e| e.to_string())?;
        let mut request = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n");
        for (k, v) in headers {
            request += &format!("{k}: {v}\r\n");
        }
        c.write_all(format!("{request}\r\n").as_bytes()).map_err(|e| e.to_string())?;
        let mut r = std::io::BufReader::new(c);
        let mut line = String::new();
        r.read_line(&mut line).map_err(|e| e.to_string())?;
        let status: u16 = line.split(' ').nth(1).and_then(|s| s.parse().ok()).ok_or("no status")?;
        let mut fields = Vec::new();
        loop {
            line.clear();
            r.read_line(&mut line).map_err(|e| e.to_string())?;
            let Some((k, v)) = line.trim_end().split_once(':') else { break };
            fields.push((k.to_string(), v.trim().to_string()));
        }
        let head = crate::http::HttpHead::of_headers(status, &fields, None);
        if !sink.head(&head) {
            return Ok(());
        }
        loop {
            line.clear();
            r.read_line(&mut line).map_err(|e| e.to_string())?;
            let size = usize::from_str_radix(line.trim(), 16).map_err(|e| format!("{e}: {line:?}"))?;
            if size == 0 {
                return Ok(());
            }
            let mut chunk = vec![0; size + 2];
            r.read_exact(&mut chunk).map_err(|e| e.to_string())?;
            if !sink.data(&chunk[..size]) || sink.cancelled() {
                return Ok(());
            }
        }
    }
}

/// (stage 20) A live stream's fragmented MP4 (VP9 and Opus) in its parts as a live server sends them: the header —
/// `ftyp`, `moov` —, then each `moof` with its `mdat`, the `mfra` index left out (a live stream has none); none
/// without FFmpeg.
fn live_fragments() -> Option<Vec<Vec<u8>>> {
    let fragmented = ["-c:a", "libopus", "-movflags", "+frag_keyframe+empty_moov+default_base_moof"];
    let path = stream("live-vp9.mp4", VP9, true, &fragmented)?;
    let file = std::fs::read(&path).unwrap();
    let mut parts: Vec<Vec<u8>> = vec![Vec::new()];
    let mut at = 0;
    while at + 8 <= file.len() {
        let size = u32::from_be_bytes(file[at..at + 4].try_into().unwrap()) as usize;
        match &file[at + 4..at + 8] {
            b"moof" => parts.push(file[at..at + size].to_vec()),
            b"mfra" => {}
            _ => parts.last_mut().unwrap().extend_from_slice(&file[at..at + size]),
        }
        at += size;
    }
    assert!(parts.len() >= 4, "a header and fragments: {}", parts.len());
    Some(parts)
}

/// (stage 20) A live producer's server as an HTTP client of the test's own sees it: each request answered with no
/// length and no ranges, the header and the first fragment sent, then the connection held open — the producer's next
/// fragment not made yet — until the client closes it (a real client's cancel, polled as libcurl's progress callback
/// polls it); with `withheld`, nothing is sent after the head (a producer not started yet). How many requests it had,
/// and how many of their connections are open now.
struct HeldLive {
    parts: Vec<Vec<u8>>,
    withheld: std::sync::atomic::AtomicBool,
    requests: std::sync::atomic::AtomicUsize,
    open: Arc<std::sync::atomic::AtomicUsize>,
}

impl crate::http::MediaHttp for HeldLive {
    fn get(
        &self,
        _: &str,
        _: &[(String, String)],
        _: Option<(u64, Option<u64>)>,
    ) -> Result<crate::http::HttpResponse, String> {
        Err("a live stream is read as it arrives".into())
    }

    fn stream(&self, _: &str, _: &[(String, String)], sink: &mut dyn crate::http::HttpBodySink) -> Result<(), String> {
        struct Open(Arc<std::sync::atomic::AtomicUsize>);
        impl Drop for Open {
            fn drop(&mut self) {
                self.0.fetch_sub(1, Ordering::SeqCst);
            }
        }
        self.requests.fetch_add(1, Ordering::SeqCst);
        self.open.fetch_add(1, Ordering::SeqCst);
        let _open = Open(Arc::clone(&self.open));
        if !sink.head(&crate::http::HttpHead { status: 200, ..crate::http::HttpHead::default() }) {
            return Ok(());
        }
        let sent = if self.withheld.load(Ordering::SeqCst) { 0 } else { 2 };
        for part in &self.parts[..sent] {
            if !sink.data(part) {
                return Ok(());
            }
        }
        while !sink.cancelled() {
            std::thread::sleep(Duration::from_millis(2));
        }
        Ok(())
    }
}

/// (stage 20) The state's stop() of a live stream read as it arrives, through the engine of our own: its session
/// released and its connection closed at once (the producer told so: Media3's `ExoPlayer.stop()` releases the media
/// and its loading), the item kept; play() asks the server anew (Media3's `prepare()` after `stop()`), a new
/// connection, and plays. Stopped while its header is still awaited (opening), its connection closes at once too.
#[test]
fn a_stopped_live_stream_closes_its_connection_and_play_opens_a_new_one() {
    use crate::state::MediaPlaybackState;
    use crate::types::InitialPlayerState;
    let Some(parts) = live_fragments() else { return };
    let open = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let http = Arc::new(HeldLive {
        parts,
        withheld: Default::default(),
        requests: Default::default(),
        open: Arc::clone(&open),
    });
    let client = Arc::clone(&http);
    let engine = super::SoftwareEngine::with_opener(
        &crate::engine::EngineConfig::default(),
        Arc::new(move |uri: &str, headers: &std::collections::BTreeMap<String, String>| {
            super::session::open_uri_with(Some(Arc::clone(&client) as Arc<dyn crate::http::MediaHttp>), uri, headers)
        }),
    );
    let dispatcher = kompoz_coroutines::Dispatcher::new();
    let player = MediaPlaybackState::with_engine(std::rc::Rc::new(engine), &dispatcher);
    let settle = |what: &str, f: &dyn Fn() -> bool| {
        wait_for(what, || {
            dispatcher.run_ready();
            assert!(player.error().is_none(), "{:?}", player.error());
            f()
        })
    };
    kompoz_runtime::named_args!(
        player.open_uri("http://phone.local/live.mp4", initializeplayer_state = InitialPlayerState::PLAY)
    );
    settle("ready and playing", &|| player.has_media() && player.is_playing());
    assert!(!player.is_seekable());
    assert_eq!((http.requests.load(Ordering::SeqCst), open.load(Ordering::SeqCst)), (1, 1));
    let stopped = Instant::now();
    player.stop();
    settle("the connection closed", &|| open.load(Ordering::SeqCst) == 0);
    assert!(stopped.elapsed() < Duration::from_secs(2), "{:?}", stopped.elapsed());
    assert!(player.has_media() && !player.is_playing() && !player.is_loading());
    assert_eq!((player.position_ms(), player.current_index()), (0, 0));
    assert_eq!(http.requests.load(Ordering::SeqCst), 1, "nothing asked of the server until play()");
    player.play();
    settle("opened anew and playing", &|| player.has_media() && player.is_playing());
    assert_eq!((http.requests.load(Ordering::SeqCst), open.load(Ordering::SeqCst)), (2, 1));
    // (opened again, its header not sent yet: stopped while it waits for it)
    http.withheld.store(true, Ordering::SeqCst);
    kompoz_runtime::named_args!(
        player.open_uri("http://phone.local/live.mp4?start_ms=0", initializeplayer_state = InitialPlayerState::PLAY)
    );
    settle("asked anew", &|| http.requests.load(Ordering::SeqCst) == 3 && open.load(Ordering::SeqCst) == 1);
    assert!(player.is_loading());
    player.stop();
    settle("the waiting connection closed", &|| open.load(Ordering::SeqCst) == 0);
    assert!(!player.is_loading() && !player.has_media() && player.error().is_none());
    player.dispose();
    settle("its connection closed with the player", &|| open.load(Ordering::SeqCst) == 0);
}

/// (stage 20) A live stream served as one progressive fragmented MP4 (CMAF's: a `moov` of empty sample tables and
/// `trex` defaults, then `moof` + `mdat` pairs) over plain HTTP — sent in chunks, no `Content-Length`, no byte
/// ranges, its fragments a while apart, its end where the connection closes —, as a desktop shrunk live by another
/// app is: the engine of our own plays its picture and its sound as the fragments arrive, before the stream ends,
/// reads it on that one connection with no `Range` header, tells no duration and that it can't be sought in
/// (Media3's TIME_UNSET and isCurrentMediaItemSeekable false), ends as the connection closes; a seek (here, a replay
/// after the end) asks the server for it anew from its start (Media3's restart of an unseekable media), and a
/// session released while it waits for bytes that don't come is released at once.
#[test]
fn a_progressive_fragmented_mp4_plays_as_its_fragments_arrive() {
    use crate::engine::PlaybackEngine;
    use std::io::{Read, Write};
    let Some(parts) = live_fragments() else { return };
    let server_socket = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/live.mp4?start_ms=0", server_socket.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::<String>::new()));
    let (go, gate) = std::sync::mpsc::channel::<()>();
    let server = {
        let (requests, parts) = (Arc::clone(&requests), parts.clone());
        std::thread::spawn(move || {
            for n in 0..3 {
                let (mut c, _) = server_socket.accept().unwrap();
                let mut request = Vec::new();
                let mut byte = [0u8; 1];
                while !request.ends_with(b"\r\n\r\n") && c.read(&mut byte).unwrap() == 1 {
                    request.push(byte[0]);
                }
                requests.lock().unwrap().push(String::from_utf8_lossy(&request).into_owned());
                let answer = "HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nTransfer-Encoding: chunked\r\n\
                              Cache-Control: no-store\r\n\r\n";
                let _ = c.write_all(answer.as_bytes());
                let mut send = |data: &[u8]| {
                    let _ = c.write_all(format!("{:x}\r\n", data.len()).as_bytes());
                    let _ = c.write_all(data);
                    let _ = c.write_all(b"\r\n");
                    let _ = c.flush();
                };
                // (the header and the first fragment; the rest once the test saw them play, a while apart)
                send(&parts[0]);
                send(&parts[1]);
                if n != 1 {
                    gate.recv().unwrap();
                }
                if n == 2 {
                    // (the third session's stream: nothing more, the session released meanwhile)
                    continue;
                }
                for part in &parts[2..] {
                    std::thread::sleep(Duration::from_millis(150));
                    send(part);
                }
                let _ = c.write_all(b"0\r\n\r\n");
            }
        })
    };
    let engine = super::SoftwareEngine::with_opener(
        &crate::engine::EngineConfig::default(),
        Arc::new(|uri: &str, headers: &std::collections::BTreeMap<String, String>| {
            super::session::open_uri_with(Some(Arc::new(LoopbackHttp)), uri, headers)
        }),
    );
    let queue = Arc::new(SerialQueue::default());
    let session = engine.open(&url, SessionListener::new(1, Arc::clone(&queue)), &Default::default());
    let events = Arc::new(Mutex::new(Vec::<SessionEvent>::new()));
    let poll = |queue: &SerialQueue, events: &Arc<Mutex<Vec<SessionEvent>>>| {
        while let std::task::Poll::Ready(job) = queue.poll_next(std::task::Waker::noop()) {
            if let crate::engine::Job::Event { event, .. } = job {
                if let SessionEvent::Error(kind, why) = &event {
                    panic!("{kind:?}: {why}");
                }
                events.lock().unwrap().push(event);
            }
        }
    };
    let has = |events: &Arc<Mutex<Vec<SessionEvent>>>, f: &dyn Fn(&SessionEvent) -> bool| {
        poll(&queue, events);
        events.lock().unwrap().iter().any(f)
    };
    wait_for("ready", || has(&events, &|e| matches!(e, SessionEvent::Ready(_))));
    let ready = events.lock().unwrap().iter().find_map(|e| match e {
        SessionEvent::Ready(i) => Some(i.clone()),
        _ => None,
    });
    let ready = ready.unwrap();
    // (no duration — Media3's C.TIME_UNSET —, not seekable, its picture and its sound)
    assert_eq!((ready.duration_ms, ready.seekable), (0, false));
    assert_eq!((ready.width, ready.height, ready.has_audio), (64, 48, true));
    assert_eq!(ready.mime_type.as_deref(), Some("video/mp4"));
    session.play();
    // (the first fragment's pictures shown and its sound heard while the rest isn't sent yet)
    wait_for("the first fragment's pictures", || session.displayed_frame_ms().is_some_and(|ms| ms >= 200));
    wait_for("the first fragment's sound", || session.position_ms() >= 200);
    assert!(session.stats().rendered_frames >= 5, "{:?}", session.stats());
    assert!(!has(&events, &|e| *e == SessionEvent::Ended), "not ended before the stream is");
    go.send(()).unwrap();
    wait_for("the end, as the connection closes", || has(&events, &|e| *e == SessionEvent::Ended));
    assert!(session.stats().rendered_frames >= 25, "{:?}", session.stats());
    {
        let requests = requests.lock().unwrap();
        // (one connection for the picture and the sound, no range asked for)
        assert_eq!(requests.len(), 1, "{requests:?}");
        assert!(requests[0].starts_with("GET /live.mp4?start_ms=0 "), "{}", requests[0]);
        assert!(!requests[0].to_ascii_lowercase().contains("range:"), "{}", requests[0]);
    }
    // (a seek — a replay from the end — asks the server anew, from the start)
    session.seek_to(500);
    wait_for("the restart", || has(&events, &|e| *e == SessionEvent::SeekCompleted(0)));
    session.play();
    wait_for("its pictures again", || session.displayed_frame_ms().is_some_and(|ms| ms >= 100));
    assert_eq!(requests.lock().unwrap().len(), 2);
    assert!(!requests.lock().unwrap()[1].to_ascii_lowercase().contains("range:"));
    session.release();
    // (released while its reads wait for bytes that don't come: at once)
    let queue3 = Arc::new(SerialQueue::default());
    let third = engine.open(&url, SessionListener::new(1, Arc::clone(&queue3)), &Default::default());
    let events3 = Arc::new(Mutex::new(Vec::<SessionEvent>::new()));
    wait_for("the third session ready", || {
        poll(&queue3, &events3);
        events3.lock().unwrap().iter().any(|e| matches!(e, SessionEvent::Ready(_)))
    });
    third.play();
    wait_for("its first fragment played out", || third.displayed_frame_ms().is_some_and(|ms| ms >= 200));
    std::thread::sleep(Duration::from_millis(300));
    let released = Instant::now();
    third.release();
    assert!(released.elapsed() < Duration::from_secs(2), "{:?}", released.elapsed());
    go.send(()).unwrap();
    server.join().unwrap();
}

/// What the engine of our own can't open fails with ExoPlayer's kind of error, as its opener says it: a missing file
/// and a folder the source's (IO_FILE_NOT_FOUND); an http(s) URL with no HTTP client (no network: this test process
/// sets none) the network's (IO_NETWORK_CONNECTION_FAILED); an opener's own kind passed on.
#[test]
fn what_the_engine_of_our_own_cant_open_fails_with_exoplayers_kind() {
    use crate::engine::{PlaybackEngine, SessionErrorKind};
    let error_of = |engine: &super::SoftwareEngine, uri: &str| {
        let queue = Arc::new(SerialQueue::default());
        let session = engine.open(uri, SessionListener::new(1, Arc::clone(&queue)), &Default::default());
        let mut error = None;
        wait_for("the error", || {
            if let std::task::Poll::Ready(crate::engine::Job::Event { event: SessionEvent::Error(kind, why), .. }) =
                queue.poll_next(std::task::Waker::noop())
            {
                error = Some((kind, why));
            }
            error.is_some()
        });
        session.release();
        error.unwrap()
    };
    let engine = super::SoftwareEngine::new(&crate::engine::EngineConfig::default());
    let missing = std::env::temp_dir().join(format!("kompoz-software-missing-{}.webm", std::process::id()));
    let (kind, why) = error_of(&engine, missing.to_str().unwrap());
    assert_eq!((kind, why.contains("no such file")), (SessionErrorKind::Source, true), "{why}");
    let (kind, why) = error_of(&engine, std::env::temp_dir().to_str().unwrap());
    assert_eq!((kind, why.contains("a folder")), (SessionErrorKind::Source, true), "{why}");
    let (kind, why) = error_of(&engine, "http://127.0.0.1:9/clip.webm");
    assert_eq!((kind, why.contains("127.0.0.1:9")), (SessionErrorKind::Network, true), "{why}");
    let refusing = super::SoftwareEngine::with_opener(
        &crate::engine::EngineConfig::default(),
        Arc::new(|uri: &str, _: &std::collections::BTreeMap<String, String>| {
            Err((SessionErrorKind::Network, format!("{uri}: timed out")))
        }),
    );
    let (kind, why) = error_of(&refusing, "blob:clip");
    assert_eq!((kind, why.as_str()), (SessionErrorKind::Network, "blob:clip: timed out"));
}

#[test]
fn thumbnails_are_decoded_at_their_time() {
    let Some(path) = stream("av1.mp4", AV1, true, &["-c:a", "aac"]) else { return };
    let frame = super::decode_frame(Box::new(std::fs::File::open(&path).unwrap()), 500_000, SeekMode::EXACT).unwrap();
    assert_eq!((frame.width, frame.height), (64, 48));
    assert_eq!(frame.rgba.len(), 64 * 48 * 4);
}

/// (stage 20) A thumbnail of the key frame nearest its time ([`SeekMode::CLOSEST_SYNC`]) is that key frame, the
/// one before or the one after, in every container: the frame an exact thumbnail at the key frame's time is.
#[test]
fn closest_sync_thumbnails_are_the_nearest_key_frame() {
    let decode = |path: &PathBuf, us: i64, mode: SeekMode| {
        super::decode_frame(Box::new(std::fs::File::open(path).unwrap()), us, mode)
            .unwrap_or_else(|| panic!("{} at {us}: no frame", path.display()))
    };
    for (path, _, _) in streams() {
        let mut d = VideoDemuxer::open_file(&path).unwrap();
        // (key frames at frames 0, 10 and 20: 0, 333 and 667 ms)
        for (target, key) in [(100_000, 0), (340_000, 10), (420_000, 10), (600_000, 20), (900_000, 20), (0, 0)] {
            let found = super::session::nearest_key_frame(&mut d, target);
            assert!(found.is_some_and(|k| near(k, key * FRAME_US)), "{} near {target}: {found:?}", path.display());
            let synced = decode(&path, target, SeekMode::CLOSEST_SYNC);
            let exact = decode(&path, found.unwrap(), SeekMode::EXACT);
            assert_eq!((synced.width, synced.height), (64, 48), "{}", path.display());
            assert!(synced.rgba == exact.rgba, "{} near {target}: the key frame's picture", path.display());
        }
        // (testsrc2 moves: frame 18's picture isn't the key frame 20's it lands on)
        let off = decode(&path, 600_000, SeekMode::EXACT);
        assert!(off.rgba != decode(&path, 600_000, SeekMode::CLOSEST_SYNC).rgba, "{}", path.display());
    }
}

// ---- (stage 18) dynamic HDR metadata and Dolby Vision on KompozR's decoders ----

/// A Matroska element of `id` (an 8-byte size).
fn ebml(id: u32, body: &[u8]) -> Vec<u8> {
    let mut out: Vec<u8> = id.to_be_bytes().into_iter().skip_while(|b| *b == 0).collect();
    out.extend((0x0100_0000_0000_0000u64 | body.len() as u64).to_be_bytes());
    out.extend_from_slice(body);
    out
}

/// A WebM/Matroska file of one video track (`codec_id`, its `private` data, a block addition mapping holding
/// `dolby_vision`'s record) whose frames are BlockGroups at 30 fps, each with a T.35 BlockAdditional (BlockAddID 4)
/// where it has one.
fn matroska_of(
    codec_id: &str,
    private: &[u8],
    dolby_vision: Option<&[u8]>,
    frames: &[(bool, Vec<u8>, Option<Vec<u8>>)],
) -> Vec<u8> {
    let mut entry = [ebml(0xD7, &[1]), ebml(0x83, &[1]), ebml(0x86, codec_id.as_bytes())].concat();
    if !private.is_empty() {
        entry.extend(ebml(0x63A2, private));
    }
    entry.extend(ebml(0xE0, &[ebml(0xB0, &[64]), ebml(0xBA, &[48])].concat()));
    if let Some(record) = dolby_vision {
        let mapping = [ebml(0x41F0, &[5]), ebml(0x41E7, b"dvvC"), ebml(0x41ED, record)].concat();
        entry.extend(ebml(0x41E4, &mapping));
    }
    let mut cluster = ebml(0xE7, &[0]);
    for (i, (key, data, t35)) in frames.iter().enumerate() {
        let ms = (i as i64 * FRAME_US / 1000) as i16;
        let mut block = vec![0x81];
        block.extend(ms.to_be_bytes());
        block.push(0);
        block.extend_from_slice(data);
        let mut group = ebml(0xA1, &block);
        if !key {
            group.extend(ebml(0xFB, &[0xDF]));
        }
        if let Some(t35) = t35 {
            group.extend(ebml(0x75A1, &ebml(0xA6, &[ebml(0xEE, &[4]), ebml(0xA5, t35)].concat())));
        }
        cluster.extend(ebml(0xA0, &group));
    }
    let info = ebml(0x1549_A966, &ebml(0x2A_D7B1, &1_000_000u32.to_be_bytes()));
    let segment = [info, ebml(0x1654_AE6B, &ebml(0xAE, &entry)), ebml(0x1F43_B675, &cluster)].concat();
    [ebml(0x1A45_DFA3, &ebml(0x4282, b"webm")), ebml(0x1853_8067, &segment)].concat()
}

/// Every coded frame of a file: key flag and data.
fn coded(path: &std::path::Path) -> Vec<(bool, Vec<u8>)> {
    let mut d = VideoDemuxer::open_file(path).unwrap();
    let mut out = Vec::new();
    loop {
        match d.next() {
            SourceNext::Frame(f) => out.push((f.key, f.data)),
            SourceNext::Pending => continue,
            SourceNext::End => return out,
        }
    }
}

/// Every frame a file decodes to, read by our demuxer and decoded as the presenter does (each coded frame with what
/// is carried beside it).
fn decoded(bytes: Vec<u8>) -> Result<Vec<super::DecodedFrame>, String> {
    let mut d = VideoDemuxer::open_bytes(bytes).expect("opened");
    let video = d.info().video.clone().expect("a video track");
    let mut decoder = SoftwareVideoDecoder::new(video.codec.unwrap(), &video.config, video.hints, 2)?;
    let mut out = Vec::new();
    loop {
        match d.next() {
            SourceNext::Frame(f) => decoder.decode_coded(&f, &mut out)?,
            SourceNext::Pending => continue,
            SourceNext::End => break,
        }
    }
    decoder.drain(&mut out);
    Ok(out)
}

#[test]
fn hdr10_plus_beside_vp9_frames_reaches_each_frame() {
    use kompoz_video::dynamic::craft::hdr10plus_payload;
    let Some(vp9) = stream("vp9.ivf", VP9, false, &[]) else { return };
    // (WebM's HDR10+: frames 0-14 maxscl 800 cd/m², 15-29 400; frame 7 carries none: it keeps none)
    let frames: Vec<_> = coded(&vp9)
        .into_iter()
        .enumerate()
        .map(|(i, (key, data))| {
            let t35 = (i != 7).then(|| hdr10plus_payload(if i < 15 { [8000, 6000, 4000] } else { [4000, 3000, 2000] }));
            (key, data, t35)
        })
        .collect();
    let out = decoded(matroska_of("V_VP9", &[], None, &frames)).unwrap();
    assert_eq!(out.len(), FRAMES);
    for (i, f) in out.iter().enumerate() {
        let peak = f.frame.dynamic_hdr.map(|d| d.scene_peak_nits);
        let wanted = match i {
            7 => None,
            _ if i < 15 => Some(800.0),
            _ => Some(400.0),
        };
        assert_eq!(peak, wanted, "frame {i}");
    }
}

/// (stage 18) KompozR's container index reads the BlockAdditional beside each frame itself — what GStreamer's,
/// Media Foundation's and Media3's demuxers drop, given to KompozR's decoder with the frame there: each frame its own
/// (frame 7 none, whatever its transfer), not the one before's (what the platforms' decoders' frames get).
#[test]
fn the_container_index_reads_each_frame_s_block_additional() {
    use kompoz_video::Hdr10PlusIndex;
    use kompoz_video::dynamic::craft::hdr10plus_payload;
    let Some(vp9) = stream("vp9.ivf", VP9, false, &[]) else { return };
    let frames: Vec<_> = coded(&vp9)
        .into_iter()
        .enumerate()
        .map(|(i, (key, data))| {
            let t35 = (i != 7).then(|| hdr10plus_payload(if i < 15 { [8000, 6000, 4000] } else { [4000, 3000, 2000] }));
            (key, data, t35)
        })
        .collect();
    let path = std::env::temp_dir().join(format!("kompoz-additions-{}.webm", std::process::id()));
    std::fs::write(&path, matroska_of("V_VP9", &[], None, &frames)).unwrap();
    let mut index = Hdr10PlusIndex::open_file(&path).expect("an index");
    let _ = std::fs::remove_file(&path);
    for i in 0..FRAMES {
        let wanted = match i {
            7 => None,
            _ if i < 15 => Some(800.0),
            _ => Some(400.0),
        };
        assert_eq!(index.exact(i as i64 * FRAME_US).map(|d| d.scene_peak_nits), wanted, "frame {i}");
    }
    assert_eq!(index.at(7 * FRAME_US).map(|d| d.scene_peak_nits), Some(800.0), "the one before's");
}

#[test]
fn dolby_vision_profile_10_plays_its_base_with_its_level_1() {
    use kompoz_video::dynamic::craft::{dolby_vision_obu, dolby_vision_rpu_bytes};
    use kompoz_video::{ColorPrimaries, ColorTransfer, YCbCrMatrix};
    let Some(av1) = stream("av1.ivf", AV1, false, &[]) else { return };
    // (each temporal unit's RPU after its temporal delimiter: level 1 max 3079 (1000 cd/m²) then 2000 (82 cd/m²))
    let frames: Vec<_> = coded(&av1)
        .into_iter()
        .enumerate()
        .map(|(i, (key, data))| {
            let rpu = dolby_vision_rpu_bytes((0, if i < 15 { 3079 } else { 2000 }, 1000), 1, false);
            assert_eq!(&data[..2], &[0x12, 0x00], "a temporal delimiter first");
            let tu = [&data[..2], &dolby_vision_obu(&rpu), &data[2..]].concat();
            (key, tu, None)
        })
        .collect();
    let record = |compatibility: u8| {
        let bits: u16 = (10 << 9) | (4 << 3) | 4 | 1;
        vec![1, 0, (bits >> 8) as u8, bits as u8, compatibility << 4]
    };
    let av1c = |path: &std::path::Path| VideoDemuxer::open_file(path).unwrap().info().video.clone().unwrap().config;
    let config = av1c(&av1);
    // 10.1: its base layer is HDR10 (PQ, BT.2020) whatever the AV1 stream says, each frame's peak its RPU's.
    let out = decoded(matroska_of("V_AV1", &config, Some(&record(1)), &frames)).unwrap();
    assert_eq!(out.len(), FRAMES);
    for (i, f) in out.iter().enumerate() {
        let c = f.frame.color;
        assert_eq!(
            (c.transfer, c.primaries, c.matrix),
            (ColorTransfer::Pq, ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020)
        );
        let peak = f.frame.dynamic_hdr.map(|d| d.scene_peak_nits).unwrap_or_default();
        let wanted = if i < 15 { 1000.6 } else { 82.1 };
        assert!((peak - wanted).abs() < 0.5, "frame {i}: {peak}");
    }
    // 10.4: HLG's base.
    let out = decoded(matroska_of("V_AV1", &config, Some(&record(4)), &frames)).unwrap();
    assert_eq!(out[0].frame.color.transfer, ColorTransfer::Hlg);
    // 10.0: IPT, refused (never shown in wrong colours).
    let refused = decoded(matroska_of("V_AV1", &config, Some(&record(0)), &frames)).err().unwrap_or_default();
    assert!(refused.contains("Dolby Vision"), "{refused}");
}

/// (stage 18) A long Ogg Theora file with its Vorbis sound (3 min, a key frame every 2 s) opened and sought near its
/// end reads only its start, its end and a few places near the target (an interpolated bisection over its pages, to
/// the target's page and to the key frame it names; no index of every page): what lets the web's decoding worker read
/// it by ranges. Each seek lands on the key frame before its target, as decoding from the start would find it.
#[test]
fn ogg_theora_is_sought_without_being_read_whole() {
    use kompoz_video::container::ByteSource;
    use std::collections::HashSet;
    struct Counting(std::fs::File, Arc<Mutex<HashSet<u64>>>);
    impl ByteSource for Counting {
        fn len(&self) -> u64 {
            self.0.len()
        }
        fn read_at(&mut self, at: u64, buf: &mut [u8]) -> usize {
            let n = self.0.read_at(at, buf);
            let mut t = self.1.lock().unwrap();
            for block in at / 4096..(at + n as u64).div_ceil(4096) {
                t.insert(block);
            }
            n
        }
    }
    let path = dir().join("long-theora.ogv");
    if !path.exists() {
        let tmp = dir().join(format!("tmp-{}-long-theora.ogv", std::process::id()));
        let made = Command::new("ffmpeg")
            .args(["-hide_banner", "-loglevel", "error", "-y"])
            .args(["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=15:duration=180"])
            .args(["-f", "lavfi", "-i", "anoisesrc=d=180:c=pink:r=48000:a=0.2"])
            .args(["-c:v", "libtheora", "-q:v", "6", "-g", "30", "-c:a", "libvorbis", "-q:a", "4"])
            .arg(&tmp)
            .status();
        if !made.is_ok_and(|s| s.success()) || std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            eprintln!("  (long-theora.ogv: no ffmpeg or encoder here; skipped)");
            return;
        }
    }
    let size = std::fs::metadata(&path).unwrap().len();
    // (where each key frame is, decoding from the start)
    let keys: Vec<i64> =
        frames(&mut VideoDemuxer::open_file(&path).unwrap()).into_iter().filter(|f| f.1).map(|f| f.0).collect();
    let touched = Arc::new(Mutex::new(HashSet::new()));
    let file = Counting(std::fs::File::open(&path).unwrap(), touched.clone());
    let mut d = VideoDemuxer::open(Box::new(file)).expect("opened");
    let duration = d.info().duration_us;
    assert!((duration - 180_000_000).abs() < 100_000, "{duration} µs");
    let opened = touched.lock().unwrap().len() as u64 * 4096;
    for target in [150_500_000i64, 171_000_000, 3_300_000] {
        let want = keys.iter().rev().find(|&&k| k <= target).copied().unwrap_or(0);
        let landed = d.seek(target);
        assert!(landed.is_some_and(|l| near(l, want)), "to {target}: {landed:?}, not {want}");
        let SourceNext::Frame(f) = d.next() else { panic!("nothing after a seek to {target}") };
        assert!(f.key && near(f.pts_us, want), "to {target}: {} (key {}), not {want}", f.pts_us, f.key);
    }
    let read = touched.lock().unwrap().len() as u64 * 4096;
    assert!(read * 10 < size, "{read} of its {size} bytes read (opening: {opened})");
    eprintln!("  long-theora.ogv: {size} bytes; opened reading {opened}, three seeks then {read} in all");
}

/// (stage 18) A stream's layout read from its headers alone: every VP9 and AV1 layout of kompoz-gpu's fixtures
/// (tests/video: their names say it), as their decoders give their frames.
#[test]
fn stream_layouts_are_read_from_headers() {
    use super::{StreamLayout, stream_layout};
    let videos = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kompoz-video/tests/video");
    let mut checked = 0;
    for entry in std::fs::read_dir(&videos).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_stem().unwrap().to_str().unwrap().to_string();
        if path.extension().is_none_or(|e| e != "ivf") {
            continue;
        }
        let codec = if name.starts_with("av1") { VideoCodec::Av1 } else { VideoCodec::Vp9 };
        let data = std::fs::read(&path).unwrap();
        // (an IVF file's first frame: after its header and the frame's own 12 bytes)
        let at = u16::from_le_bytes([data[6], data[7]]) as usize;
        let size = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        let frame = &data[at + 12..at + 12 + size];
        let part = |i: usize| name.split('-').nth(i).unwrap_or("");
        let bit_depth = if part(2).starts_with("12") {
            12
        } else if part(2).starts_with("10") {
            10
        } else {
            8
        };
        let (rgb, monochrome) = (part(1) == "gbr", part(1) == "gray");
        let chroma_shift = match part(1) {
            "422" => (1, 0),
            "440" => (0, 1),
            "444" | "gbr" => (0, 0),
            _ => (1, 1),
        };
        let want = StreamLayout { bit_depth, chroma_shift, monochrome, rgb };
        assert_eq!(stream_layout(codec, &[], frame), Some(want), "{name}");
        checked += 1;
    }
    assert!(checked >= 30, "{checked} streams");
    assert_eq!(stream_layout(VideoCodec::Vp9, &[], &[0x86, 0]), None, "an inter frame says nothing");
}

/// (stage 18) A stream's colours read from its headers alone are those KompozR's decoder shows its frames in: every
/// AV1, VP9 and Theora layout of kompoz-gpu's fixtures (tests/video: BT.709 and BT.601 matrices, limited and full
/// range, left, top-left and centred chroma, PQ and HLG, G, B, R planes), with what the container says.
#[test]
fn stream_colours_are_read_from_headers() {
    use super::demux::VideoDemuxer;
    use super::stream_color;
    let videos = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kompoz-video/tests/video");
    let mut checked = 0;
    for entry in std::fs::read_dir(&videos).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_none_or(|e| e != "ivf" && e != "ogv") {
            continue;
        }
        let mut d = VideoDemuxer::open_file(&path).unwrap();
        let video = d.info().video.clone().expect("a video track");
        let key = loop {
            match d.next() {
                SourceNext::Frame(f) if f.key => break f.data,
                SourceNext::Frame(_) | SourceNext::Pending => continue,
                SourceNext::End => panic!("{}: no key frame", path.display()),
            }
        };
        let codec = video.codec.unwrap();
        let read = stream_color(codec, &video.config, &key, &video.hints, video.height)
            .unwrap_or_else(|| panic!("{}: its colours read", path.display()));
        let shown = decoded(std::fs::read(&path).unwrap()).unwrap().remove(0).frame.color;
        assert_eq!(read, shown, "{}", path.display());
        checked += 1;
    }
    assert!(checked >= 30, "{checked} streams");
}
