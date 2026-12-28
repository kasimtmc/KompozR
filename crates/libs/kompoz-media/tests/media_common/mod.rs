//! What the tests of the platforms' own media engines share (Media Foundation's on Windows, AVFoundation's on
//! macOS): a `MediaPlaybackState` over the engine, its dispatcher driven by the real clock, the bundled fixtures, an
//! HTTP server of the test's own, and the checks of Nucleus's desktop conformance suite each engine runs for real.
//!
//! The fixtures (tests/media/, nothing downloaded) were made with FFmpeg 9.1:
//! - `clip.mp4`: 3 s of SMPTE bars, 320 × 240 at 30 fps (H.264, a key frame every 15), two AAC tones (440 Hz
//!   "eng" titled English, the default; 880 Hz "fra"), Turkish subtitles (3GPP timed text) "Merhaba" 0.5–1.5 s and
//!   "Dünya" 2.0–2.8 s;
//!   `ffmpeg -f lavfi -i smptebars=size=320x240:rate=30:duration=3 -f lavfi -i sine=frequency=440:sample_rate=48000:duration=3
//!   -f lavfi -i sine=frequency=880:sample_rate=48000:duration=3 -i subs.srt -map 0:v -map 1:a -map 2:a -map 3:s
//!   -c:v libx264 -profile:v baseline -pix_fmt yuv420p -g 15 -keyint_min 15 -sc_threshold 0 -crf 30 -c:a aac -ac 2
//!   -b:a 48k -c:s mov_text -metadata:s:a:0 language=eng … -movflags +faststart clip.mp4`;
//! - `clip.mkv`: the same streams in Matroska, the subtitles as SubRip (what Windows' Matroska source reads);
//! - `short.mp4`: 1 s of a 160 × 120 test picture and a 660 Hz tone (a playlist's other item);
//! - `rotated.mp4`: 1 s of 64 × 48 bars stored with a display matrix turning them a quarter (shown 48 × 64);
//! - (stage 17 V7) `hdr10.mp4`, `hlg.mp4`, `vp9-hdr10.webm`, `av1-hdr10.mkv`: 10-bit HDR quadrants of exact codes
//!   (tests/media/make-hdr.sh says how they were made, and what they are).

#![allow(dead_code)]

use kompoz_coroutines::Dispatcher;
use kompoz_media_engine::engine::PlaybackEngine;
use kompoz_media_engine::*;
use kompoz_video::VideoBitmap;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const PLAY: InitialPlayerState = InitialPlayerState::PLAY;
pub const PAUSE: InitialPlayerState = InitialPlayerState::PAUSE;

/// HLS, DASH and Smooth Streaming registered (what linking their libraries does in an app).
pub fn register_streaming_formats() {
    use kompoz_media_engine::streaming::register_streaming_format;
    register_streaming_format(kompoz_media_hls::format());
    register_streaming_format(kompoz_media_dash::format());
    register_streaming_format(kompoz_media_smoothstreaming::format());
}

/// The bundled fixtures' folder.
pub fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests").join("media")
}

/// What an engine's media is expected to show of the fixtures.
pub struct Expect {
    /// The clip played (with subtitles the engine reads).
    pub clip: PathBuf,
    /// Its MIME type as the engine reports it.
    pub mime: &'static str,
    /// The engine's name, for messages.
    pub engine: &'static str,
}

/// A player over an engine, its dispatcher driven by the real clock.
pub struct Player {
    pub dispatcher: Dispatcher,
    start: Instant,
    pub player: MediaPlaybackState,
}

impl Player {
    pub fn new(engine: Rc<dyn PlaybackEngine>) -> Player {
        let dispatcher = Dispatcher::new();
        let player = MediaPlaybackState::with_engine(engine, &dispatcher);
        Player { dispatcher, start: Instant::now(), player }
    }

    /// Runs the dispatcher on the real clock until `done` or `timeout`; whether it was done.
    pub fn until(&self, timeout: Duration, done: impl Fn(&MediaPlaybackState) -> bool) -> bool {
        let end = Instant::now() + timeout;
        loop {
            let now = self.start.elapsed().as_nanos() as i64;
            while let Some(due) = self.dispatcher.next_deadline().filter(|&d| d <= now) {
                self.dispatcher.run_timers(due);
            }
            self.dispatcher.run_timers(now);
            if done(&self.player) {
                return true;
            }
            if Instant::now() >= end {
                return false;
            }
            // The main thread's run loop runs meanwhile on macOS, as an app's does (AVFoundation changes its players'
            // states on the main queue).
            #[cfg(target_os = "macos")]
            if kompoz_platform_sys::macos::sys::run_main_loop(Duration::from_millis(5)) {
                continue;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    pub fn wait(&self, time: Duration) {
        self.until(time, |_| false);
    }

    pub fn open(&self, uri: &str, initial: InitialPlayerState) {
        let p = &self.player;
        kompoz_runtime::named_args!(p.open_uri(uri, initializeplayer_state = initial));
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.player.dispose();
        self.dispatcher.run_ready();
    }
}

pub fn track(p: &MediaPlaybackState, id: &str) -> Option<MediaTrack> {
    p.tracks().into_iter().find(|t| t.id == id)
}

fn tracks_of(p: &MediaPlaybackState, r#type: TrackType) -> Vec<MediaTrack> {
    p.tracks().into_iter().filter(|t| t.r#type == r#type).collect()
}

/// Readiness and metadata, a paused first frame, the position moving and holding, exact seeks, the tracks, a
/// subtitle track's cues, another audio track, the end once, a native loop, twice the speed.
pub fn a_media_plays_seeks_and_shows_its_tracks(engine: Rc<dyn PlaybackEngine>, x: &Expect) {
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&x.clip.display().to_string(), PAUSE);
    assert!(p.is_loading());
    assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
    assert_eq!(p.error(), None);
    assert!((p.duration() - 3.0).abs() < 0.1, "duration {}", p.duration());
    assert_eq!((p.video_width(), p.video_height()), (320, 240));
    assert_eq!(p.metadata().mime_type().as_deref(), Some(x.mime));
    assert_eq!(p.metadata().audio_channels(), Some(2));
    assert_eq!(p.metadata().audio_sample_rate(), Some(48_000));
    assert!(!p.is_playing(), "opened paused");
    assert!(t.until(Duration::from_secs(10), |p| p.tracks().len() >= 4), "{}: tracks {:?}", x.engine, p.tracks());
    let audio = tracks_of(p, TrackType::AUDIO);
    assert_eq!(audio.len(), 2, "two audio tracks: {audio:?}");
    let (en, fr) = (audio[0].clone(), audio[1].clone());
    assert!(en.language.as_deref().is_some_and(|l| l.starts_with("en")), "{en:?}");
    assert!(fr.language.as_deref().is_some_and(|l| l.starts_with("fr")), "{fr:?}");
    assert!(en.selected && !fr.selected, "the default plays: {audio:?}");
    let text = tracks_of(p, TrackType::TEXT);
    assert_eq!(text.len(), 1, "the subtitles: {text:?}");
    let subtitles = text[0].clone();
    assert!(subtitles.language.as_deref().is_some_and(|l| l.starts_with("tr")), "{subtitles:?}");
    assert!(!subtitles.selected, "no subtitles until chosen");
    assert!(tracks_of(p, TrackType::VIDEO).iter().any(|v| v.width == 320 && v.height == 240 && v.selected));
    // Each track's codec, as Android names them (H.264, AAC: both fixtures' codecs).
    let codecs = |kind| tracks_of(p, kind).into_iter().map(|t| t.sample_mime_type).collect::<Vec<_>>();
    let named = |mime: &str| Some(mime.to_string());
    assert!(codecs(TrackType::VIDEO).iter().all(|m| *m == named("video/avc")), "{}: {:?}", x.engine, p.tracks());
    assert_eq!(codecs(TrackType::AUDIO), [named("audio/mp4a-latm"), named("audio/mp4a-latm")], "{}", x.engine);

    // A frame is shown while paused: the first, the bars' (light at the top left).
    let output = p.video_output().expect("a video output");
    assert!(t.until(Duration::from_secs(5), |_| output.generation() > 0), "a frame");
    let (w, h, rgba) = take_picture(&output).expect("the frame");
    assert_eq!((w, h, rgba.len()), (320, 240, 320 * 240 * 4));
    assert!(rgba.chunks(4).take(10).all(|px| px[0] > 150 && px[3] == 255), "a light bar at the top left");

    // Playing moves the position; pausing holds it.
    p.play();
    assert!(p.is_playing());
    assert!(t.until(Duration::from_secs(5), |p| p.current_time() > 0.4), "plays ({})", p.current_time());
    p.pause();
    t.wait(Duration::from_millis(400));
    let held = p.current_time();
    t.wait(Duration::from_millis(400));
    assert!((p.current_time() - held).abs() < 0.001, "paused holds ({held} → {})", p.current_time());
    assert!(p.stats().rendered_frames > 0);
    assert!(p.stats().buffered_ahead_ms > 0, "a local file is buffered ahead: {:?}", p.stats());

    // An exact seek lands where it was asked; the frame there shows.
    p.seek_to_millis(2_000);
    assert_eq!(p.position_ms(), 2_000);
    t.wait(Duration::from_millis(800));
    assert_eq!(p.position_ms(), 2_000, "the position after a seek is the one asked for");
    assert!(t.until(Duration::from_secs(3), |_| take_gpu_frame(&output).is_some()), "the frame at 2 s shows");

    // The subtitles: none until their track is chosen, then the cue showing at the position as it plays; paused,
    // the cue of the frame on screen.
    assert!(p.cues().is_empty());
    p.select_track(&subtitles);
    p.seek_to_millis(0);
    p.play();
    assert!(t.until(Duration::from_secs(5), |p| p.cues() == ["Merhaba"]), "a cue from 0.5 s: {:?}", p.cues());
    assert!(t.until(Duration::from_secs(5), |p| p.cues() == ["Dünya"]), "a cue from 2 s: {:?}", p.cues());
    p.pause();
    p.seek_to_millis(1_000);
    assert!(t.until(Duration::from_secs(5), |p| p.cues() == ["Merhaba"]), "paused at 1 s: {:?}", p.cues());
    let text_id = subtitles.id.clone();
    assert!(t.until(Duration::from_secs(3), |p| track(p, &text_id).is_some_and(|t| t.selected)));
    p.clear_track_selection(TrackType::TEXT);
    assert!(p.cues().is_empty());

    // Another audio track.
    p.select_track(&fr);
    let fr_id = fr.id.clone();
    assert!(
        t.until(Duration::from_secs(5), |p| track(p, &fr_id).is_some_and(|t| t.selected)),
        "French selected: {:?}",
        p.tracks()
    );
    p.clear_track_selection(TrackType::AUDIO);
    let en_id = en.id.clone();
    assert!(t.until(Duration::from_secs(5), |p| track(p, &en_id).is_some_and(|t| t.selected)), "back to English");

    // To the end, once.
    let ended = Rc::new(Cell::new(0));
    let e = ended.clone();
    p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
    p.seek_to_millis(2_500);
    p.play();
    assert!(t.until(Duration::from_secs(6), |_| ended.get() == 1), "ends");
    assert!(!p.is_playing());
    assert_eq!(p.slider_pos(), 1000.0);
    t.wait(Duration::from_millis(300));
    assert_eq!(ended.get(), 1, "once");

    // A native loop: restarts without ending, still playing.
    let restarts = Rc::new(Cell::new(0));
    let r = restarts.clone();
    p.set_on_restart(Some(Rc::new(move || r.set(r.get() + 1))));
    p.set_loop(true);
    p.seek_to_millis(2_600);
    p.play();
    assert!(t.until(Duration::from_secs(6), |_| restarts.get() >= 1), "loops");
    assert!(p.is_playing());
    assert_eq!(ended.get(), 1, "a loop isn't an end");
    assert!(t.until(Duration::from_secs(3), |p| p.current_time() > 0.2 && p.current_time() < 2.0));
    p.set_loop(false);

    // Twice the speed: the position moves about twice as fast (the rate kept across a play: Media Foundation's
    // Play() would put it back to 1 otherwise).
    p.seek_to_millis(0);
    p.set_playback_speed(2.0);
    p.pause();
    p.play();
    t.wait(Duration::from_millis(400));
    let from = p.current_time();
    t.wait(Duration::from_millis(500));
    let moved = p.current_time() - from;
    assert!(moved > 0.7, "twice the speed moved {moved} s in 0.5 s");
    assert_eq!(p.error(), None);
}

/// Seeks to the closest key frame land on one (a key frame every 0.5 s in the clip).
pub fn closest_sync_seeks_land_on_key_frames(engine: Rc<dyn PlaybackEngine>, x: &Expect) {
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&x.clip.display().to_string(), PAUSE);
    assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
    assert_eq!(p.error(), None);
    p.set_seek_mode(SeekMode::CLOSEST_SYNC);
    p.seek_to_millis(1_100);
    t.wait(Duration::from_millis(1_000));
    let landed = p.position_ms();
    assert!(landed == 1_000 || landed == 1_500, "a key frame near 1.1 s: {landed}");
    p.set_seek_mode(SeekMode::EXACT);
    p.seek_to_millis(1_100);
    t.wait(Duration::from_millis(1_000));
    assert_eq!(p.position_ms(), 1_100);
}

/// A picture stored turned is shown turned as its display matrix says.
pub fn a_turned_picture_shows_upright(engine: Rc<dyn PlaybackEngine>) {
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&fixtures().join("rotated.mp4").display().to_string(), PAUSE);
    assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
    assert_eq!(p.error(), None);
    assert_eq!((p.video_width(), p.video_height()), (48, 64), "shown a quarter turned");
    let output = p.video_output().expect("a video output");
    assert!(t.until(Duration::from_secs(5), |_| output.generation() > 0), "a frame");
    let (w, h, _) = take_picture(&output).expect("the frame");
    assert_eq!((w, h), (48, 64));
}

/// What a frame of the picture-shape fixtures (one colour edge to edge) shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// Its colour at the middle: 'b'lue, 'g'reen, 'r'ed, '?' otherwise.
    pub colour: char,
    /// Whether an edge isn't that colour (bars put into the picture: a letterbox or pillarbox).
    pub bars: bool,
    /// Its size as shown (its pixels' aspect ratio applied).
    pub shown: (i32, i32),
}

fn colour_of(px: &[u8]) -> char {
    let (r, g, b) = (px[0] as i32, px[1] as i32, px[2] as i32);
    if b > r + 80 && b > g + 80 {
        'b'
    } else if g > r + 80 && g > b + 80 {
        'g'
    } else if r > g + 80 && r > b + 80 {
        'r'
    } else {
        '?'
    }
}

/// A frame's look: its middle's colour, its edges' (2 pixels in, at the middle of each side), its shape as shown.
pub fn look(frame: &VideoFrame) -> Look {
    let (w, h) = (frame.width as usize, frame.height as usize);
    let at = |x: usize, y: usize| colour_of(&frame.rgba[(y * w + x) * 4..][..4]);
    let colour = if w > 4 && h > 4 { at(w / 2, h / 2) } else { '?' };
    let edges =
        if w > 4 && h > 4 { [at(2, h / 2), at(w - 3, h / 2), at(w / 2, 2), at(w / 2, h - 3)] } else { ['?'; 4] };
    Look { colour, bars: edges.iter().any(|&e| e != colour), shown: (frame.display_width(), frame.height) }
}

/// Whether `size` has the shape of `expected` (within 2 %: what a decoder's rounding of an odd size leaves).
pub fn same_shape(size: (i32, i32), expected: (i32, i32)) -> bool {
    size.0 > 0 && size.1 > 0 && {
        let (a, b) = (size.0 as f64 / size.1 as f64, expected.0 as f64 / expected.1 as f64);
        (a / b - 1.0).abs() < 0.02
    }
}

/// An anamorphic picture (anamorphic.mp4: 240 × 180 stored, its pixels 4:3 wide) is reported, handed and
/// thumbnailed at the shape it is shown at, 16:9 (320 × 180), never as it is stored (4:3); its frames whole, no bars
/// put into them.
pub fn an_anamorphic_picture_is_shown_as_wide_as_its_pixels_say(engine: Rc<dyn PlaybackEngine>) {
    let clip = fixtures().join("anamorphic.mp4").display().to_string();
    let t = Player::new(engine.clone());
    let p = &t.player;
    t.open(&clip, PAUSE);
    assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
    assert_eq!(p.error(), None);
    let output = p.video_output().expect("a video output");
    let frame = Rc::new(RefCell::new(None));
    let f = frame.clone();
    assert!(
        t.until(Duration::from_secs(5), |_| {
            if let Some(next) = take_frame_shown(&output) {
                *f.borrow_mut() = Some(next);
            }
            f.borrow().is_some()
        }),
        "a frame"
    );
    let frame = frame.borrow().clone().unwrap();
    let seen = look(&frame);
    println!("  anamorphic.mp4: reported {}x{}, {frame:?}, {seen:?}", p.video_width(), p.video_height());
    assert!(same_shape((p.video_width(), p.video_height()), (320, 180)), "reported 16:9: {:?}", p.video_width());
    assert_eq!((seen.colour, seen.bars), ('b', false), "the whole picture, no bars: {frame:?}");
    assert!(same_shape(seen.shown, (320, 180)), "handed 16:9: {frame:?}");
    let decoder = engine.frame_decoder().expect("frames decoded");
    let thumbnail = decoder(&clip, 500, SeekMode::EXACT, &BTreeMap::new()).expect("a thumbnail's frame");
    let seen = look(&thumbnail);
    println!("  anamorphic.mp4's thumbnail: {thumbnail:?}, {seen:?}");
    assert_eq!((seen.colour, seen.bars), ('b', false), "the thumbnail's whole picture: {thumbnail:?}");
    assert!(same_shape(seen.shown, (320, 180)), "a 16:9 thumbnail: {thumbnail:?}");
}

pub fn a_playlist_goes_on_to_its_next_item(engine: Rc<dyn PlaybackEngine>, x: &Expect) {
    let t = Player::new(engine);
    let p = &t.player;
    let changed = Rc::new(RefCell::new(Vec::new()));
    let c = changed.clone();
    p.set_on_item_changed(Some(Rc::new(move |i| c.borrow_mut().push(i))));
    let short = fixtures().join("short.mp4");
    let items = vec![MediaItem::new(short.display().to_string()), MediaItem::new(x.clip.display().to_string())];
    kompoz_runtime::named_args!(p.set_playlist(items, start_index = 0, initializeplayer_state = PLAY));
    assert!(t.until(Duration::from_secs(20), |p| p.has_media()), "the first item opens");
    assert_eq!((p.video_width(), p.video_height()), (160, 120));
    assert!(t.until(Duration::from_secs(15), |p| p.current_index() == 1 && p.has_media()), "the second plays");
    assert_eq!(*changed.borrow(), [1]);
    assert_eq!((p.video_width(), p.video_height()), (320, 240));
    assert!(p.is_playing());
    p.previous();
    assert!(t.until(Duration::from_secs(15), |p| p.current_index() == 0 && p.has_media()));
}

pub fn errors_fall_in_their_kinds(engine: Rc<dyn PlaybackEngine>, dir: &Path) {
    let t = Player::new(engine);
    let p = &t.player;
    let missing = dir.join("no-such-file.mp4");
    t.open(&missing.display().to_string(), PLAY);
    assert!(t.until(Duration::from_secs(10), |p| p.error().is_some()), "an error");
    assert!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })), "{:?}", p.error());
    assert!(!p.has_media() && !p.is_loading());
    let garbage = dir.join("garbage.mp4");
    std::fs::write(&garbage, b"this is no video at all, only words".repeat(100)).unwrap();
    t.open(&garbage.display().to_string(), PLAY);
    assert!(t.until(Duration::from_secs(15), |p| p.error().is_some()), "an error");
    // (an unrecognised source is the source's fault, not a codec's: Nucleus's contract)
    assert!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })), "text, not media: {:?}", p.error());
    // A server answering 404: the source's fault, not the network's.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let url = serve(dir.join("nothing-here.mp4"), seen);
    t.open(&url, PLAY);
    assert!(t.until(Duration::from_secs(30), |p| p.error().is_some()), "an error");
    assert!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })), "404: {:?}", p.error());
}

/// A tiny HTTP/1.1 server on 127.0.0.1 serving `file` (ranges answered; 404 when it doesn't exist), the headers of
/// its requests kept.
pub fn serve(file: PathBuf, seen: Arc<Mutex<Vec<String>>>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let name = file.file_name().unwrap().to_string_lossy().to_string();
    let base = format!("http://127.0.0.1:{}/{name}", listener.local_addr().unwrap().port());
    let mime = if name.ends_with(".mkv") { "video/x-matroska" } else { "video/mp4" };
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (file, seen) = (file.clone(), seen.clone());
            std::thread::spawn(move || {
                // (keep-alive: several requests on one connection, as AVFoundation and Media Foundation send them)
                loop {
                    let mut request = Vec::new();
                    let mut buf = [0u8; 1];
                    while !request.ends_with(b"\r\n\r\n") {
                        match stream.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(_) => request.push(buf[0]),
                        }
                    }
                    let text = String::from_utf8_lossy(&request).to_string();
                    seen.lock().unwrap().push(text.clone());
                    let head_only = text.starts_with("HEAD ");
                    let Ok(body) = std::fs::read(&file) else {
                        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                        continue;
                    };
                    let range = text.lines().find_map(|l| {
                        let l = l.to_ascii_lowercase();
                        let r = l.strip_prefix("range: bytes=")?.to_string();
                        let (a, b) = r.split_once('-')?;
                        let from = a.trim().parse::<usize>().ok()?;
                        let to = b.trim().parse::<usize>().ok().unwrap_or(usize::MAX);
                        Some((from, to))
                    });
                    let (from, to) = match range {
                        Some((a, b)) => (a.min(body.len()), b.min(body.len().saturating_sub(1))),
                        None => (0, body.len().saturating_sub(1)),
                    };
                    let length = (to + 1).saturating_sub(from);
                    let head = if range.is_some() {
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\n\
                             Content-Range: bytes {from}-{to}/{}\r\nContent-Length: {length}\r\n\r\n",
                            body.len()
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\n\
                             Content-Length: {length}\r\n\r\n"
                        )
                    };
                    if stream.write_all(head.as_bytes()).is_err() {
                        return;
                    }
                    if !head_only && stream.write_all(&body[from..from + length]).is_err() {
                        return;
                    }
                }
            });
        }
    });
    base
}

pub fn headers_go_with_http_requests(engine: Rc<dyn PlaybackEngine>, x: &Expect) {
    let seen = Arc::new(Mutex::new(Vec::new()));
    let url = serve(x.clip.clone(), seen.clone());
    let t = Player::new(engine);
    let p = &t.player;
    let headers: BTreeMap<String, String> =
        [("X-Kompoz".to_string(), "evet".to_string()), ("User-Agent".to_string(), "KompozR-test".to_string())].into();
    kompoz_runtime::named_args!(p.open_uri_with_headers(url, headers, initializeplayer_state = PAUSE));
    assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens over HTTP");
    assert_eq!(p.error(), None);
    assert!((p.duration() - 3.0).abs() < 0.1, "duration {}", p.duration());
    let requests = seen.lock().unwrap().clone();
    assert!(!requests.is_empty());
    for r in &requests {
        let lower = r.to_ascii_lowercase();
        assert!(lower.contains("x-kompoz: evet"), "the header on every request: {r}");
        assert!(lower.contains("user-agent: kompozr-test"), "the user agent: {r}");
    }
}

pub fn a_thumbnail_is_the_frame_at_its_time(engine: Rc<dyn PlaybackEngine>, x: &Expect) {
    const EXACT: SeekMode = SeekMode::EXACT;
    const SYNC: SeekMode = SeekMode::CLOSEST_SYNC;
    let decoder = engine.frame_decoder().expect("frames decoded");
    let fixture = |name: &str| fixtures().join(name).display().to_string();
    // (stage 20) Either way, a frame of the bars: the one containing the time, or the key frame nearest it (one
    // every 0.5 s).
    for (ms, mode) in [(1_500, EXACT), (0, SYNC), (1_400, SYNC)] {
        let frame = decoder(&x.clip.display().to_string(), ms, mode, &BTreeMap::new()).expect("a frame");
        assert_eq!((frame.width, frame.height), (320, 240), "{ms} {mode:?}");
        assert_eq!(frame.rgba.len(), 320 * 240 * 4);
        assert!(
            frame.rgba.chunks(4).take(10).all(|px| px[0] > 150 && px[3] == 255),
            "a light bar at the top left ({ms} {mode:?})"
        );
    }
    for mode in [EXACT, SYNC] {
        let turned = decoder(&fixture("rotated.mp4"), 0, mode, &BTreeMap::new()).expect("a frame");
        assert_eq!((turned.width, turned.height), (48, 64), "turned as shown ({mode:?})");
    }
    assert!(decoder(&fixture("no-such-file.mp4"), 0, EXACT, &BTreeMap::new()).is_none());
    // (stage 20) The key frame nearest the time (sw-vp9.webm: 10 fps, a key frame every 10 frames; a white bar
    // 8 × (n + 1) wide on frame n, rows 64 to 87), by whichever decoder the engine takes for it.
    let frame_number = |rgba: &[u8]| {
        let white = (0..160).take_while(|&x| rgba[(76 * 160 + x) * 4] > 160).count() as i64;
        (white + 4) / 8 - 1
    };
    for (ms, mode, want) in [(1_250, EXACT, 12), (1_250, SYNC, 10), (700, SYNC, 10), (300, SYNC, 0)] {
        let frame = decoder(&fixture("sw-vp9.webm"), ms, mode, &BTreeMap::new()).expect("a frame of sw-vp9.webm");
        assert_eq!((frame.width, frame.height), (160, 96));
        assert_eq!(frame_number(&frame.rgba), want, "sw-vp9.webm at {ms} ({mode:?})");
    }
}

/// What `probe_media` is expected to find with an engine.
pub struct ProbeExpect {
    /// The engine's name, for messages.
    pub engine: &'static str,
    /// Whether it opens an MPEG-TS file.
    pub ts: bool,
    /// Whether it opens a media of sound alone without a sound device (else none may be found, where there is none).
    pub sound_alone: bool,
}

/// A server that ignores ranges: `file`, then nothing but zeros up to a gigabyte, its `Content-Length`; how much of it
/// was sent.
fn serve_without_ranges(file: &Path) -> (String, Arc<std::sync::atomic::AtomicUsize>) {
    const LENGTH: usize = 1 << 30;
    let body = std::fs::read(file).expect("the fixture");
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!("http://127.0.0.1:{}/whole", listener.local_addr().unwrap().port());
    let sent = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let counted = sent.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let (body, sent) = (body.clone(), counted.clone());
            std::thread::spawn(move || {
                let (mut request, mut byte) = (Vec::new(), [0u8; 1]);
                while !request.ends_with(b"\r\n\r\n") {
                    match stream.read(&mut byte) {
                        Ok(0) | Err(_) => return,
                        Ok(_) => request.push(byte[0]),
                    }
                }
                let head = format!("HTTP/1.1 200 OK\r\nContent-Type: video/mp4\r\nContent-Length: {LENGTH}\r\n\r\n");
                if stream.write_all(head.as_bytes()).is_err() || stream.write_all(&body).is_err() {
                    return;
                }
                let (zeros, mut left) = (vec![0u8; 64 * 1024], LENGTH - body.len());
                while left > 0 && stream.write_all(&zeros[..left.min(zeros.len())]).is_ok() {
                    sent.fetch_add(left.min(zeros.len()), std::sync::atomic::Ordering::Relaxed);
                    left -= left.min(zeros.len());
                }
            });
        }
    });
    (url, sent)
}

/// `probe_media` as an app calls it, over `engine` and the platform's HTTP client: files and URLs (their headers sent,
/// few requests) by KompozR's own reader, an MPEG-TS file and a WAV by a session of the engine's, none for what can't
/// be read.
pub fn a_media_is_probed_without_playing_it(engine: Rc<dyn PlaybackEngine>, dir: &Path, x: &ProbeExpect) {
    let made = engine.clone();
    set_playback_engine_factory(Some(Rc::new(move |_| made.clone())));
    let t = Player::new(engine);
    let scope = kompoz_coroutines::CoroutineScope::new(&t.dispatcher);
    let probe = |uri: &str, headers: &[(&str, &str)]| {
        let found: Rc<RefCell<Option<Option<MediaProbe>>>> = Rc::default();
        let (f, uri) = (found.clone(), uri.to_string());
        let headers: kompoz_runtime::kt::KtMap<String, String> =
            headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let started = Instant::now();
        let asked = uri.clone();
        scope.launch(async move {
            let probe = kompoz_runtime::named_args!(probe_media(uri, headers = headers)).await;
            *f.borrow_mut() = Some(probe);
        });
        assert!(t.until(Duration::from_secs(40), |_| found.borrow().is_some()), "{}: {asked} is probed", x.engine);
        println!("  {asked}: {:?}", started.elapsed());
        found.take().flatten()
    };
    let file = |name: &str| fixtures().join(name).display().to_string();

    let clip = probe(&file("clip.mp4"), &[]).expect("clip.mp4");
    assert_eq!((clip.duration_ms, clip.mime_type.as_deref()), (Some(3000), Some("video/mp4")));
    let video = clip.video.clone().expect("a video");
    assert_eq!((video.width, video.height, video.frame_rate), (320, 240, Some(30.0)));
    assert_eq!((clip.audio_tracks.len(), clip.subtitle_tracks.len()), (2, 1));
    let turned = probe(&file("rotated.mp4"), &[]).and_then(|p| p.video).expect("rotated.mp4");
    assert_eq!((turned.width, turned.height, turned.rotation), (48, 64, 270));
    let plus = probe(&file("hdr10plus.mkv"), &[]).and_then(|p| p.video).expect("hdr10plus.mkv");
    assert_eq!(plus.dynamic_range, DynamicRange::Hdr10Plus);

    // Over HTTP: the same, its headers on every request, the file not asked for over and over.
    let seen = Arc::new(Mutex::new(Vec::new()));
    let url = serve(fixtures().join("clip.mp4"), seen.clone());
    assert_eq!(probe(&url, &[("X-Kompoz", "evet")]), Some(clip.clone()));
    let requests = seen.lock().unwrap().clone();
    assert!((1..=2).contains(&requests.len()), "{requests:?}");
    assert!(requests.iter().all(|r| r.to_ascii_lowercase().contains("x-kompoz: evet")), "{requests:?}");
    // A server without ranges: its first bytes are enough, the rest of the gigabyte isn't read.
    let (url, sent) = serve_without_ranges(&fixtures().join("clip.mp4"));
    assert_eq!(probe(&url, &[]), Some(clip));
    let sent = sent.load(std::sync::atomic::Ordering::Relaxed);
    assert!(sent < 64 << 20, "{sent} bytes sent");

    // What KompozR doesn't read itself: a session of the engine's, never played.
    if x.ts {
        let ts = probe(&file("streams/ts-0.ts"), &[]).expect("an MPEG-TS file");
        let video = ts.video.expect("its video");
        assert_eq!((video.width, video.height, video.dynamic_range), (320, 240, DynamicRange::Sdr));
        assert_eq!(ts.audio_tracks.len(), 1, "{:?}", ts.audio_tracks);
        assert!(ts.duration_ms.is_none_or(|ms| (800..=1_300).contains(&ms)), "{:?}", ts.duration_ms);
    }
    match probe(&silences_wav(dir).display().to_string(), &[]) {
        Some(wav) => {
            assert!(wav.video.is_none());
            assert!(wav.duration_ms.is_some_and(|ms| (7_900..=8_100).contains(&ms)), "{:?}", wav.duration_ms);
            assert_eq!(wav.audio_tracks.len(), 1, "{:?}", wav.audio_tracks);
            // (its codec as the engine's session names it)
            assert_eq!(wav.audio_tracks[0].mime_type.as_deref(), Some("audio/raw"), "{}", x.engine);
        }
        None => assert!(!x.sound_alone, "{}: the WAV", x.engine),
    }

    assert_eq!(probe(&file("no-such-file.mp4"), &[]), None);
    let text = dir.join("not-a-media.mp4");
    std::fs::write(&text, "this is not a media").expect("a file");
    assert_eq!(probe(&text.display().to_string(), &[]), None);
    let missing = serve(dir.join("missing.mp4"), Arc::default());
    assert_eq!(probe(&missing, &[]), None);
    set_playback_engine_factory(None);
}

pub fn released_sessions_stop_at_once(engine: Rc<dyn PlaybackEngine>, x: &Expect) {
    // (many opens in a row: each previous session released as the next opens, and the last disposed of)
    let t = Player::new(engine);
    for _ in 0..5 {
        t.open(&x.clip.display().to_string(), PLAY);
        t.wait(Duration::from_millis(60));
    }
    assert!(t.until(Duration::from_secs(15), |p| p.has_media() && p.is_playing()), "the last plays");
    let started = Instant::now();
    t.player.dispose();
    t.dispatcher.run_ready();
    assert!(started.elapsed() < Duration::from_secs(3), "released in {:?}", started.elapsed());
}

/// kompoz-media-engine's tone-and-silence WAV (4 s of a tone, 3 s of silence, 1 s of the tone) written into `dir`.
pub fn silences_wav(dir: &Path) -> PathBuf {
    let path = dir.join("silences.wav");
    std::fs::write(&path, kompoz_media_engine::test_engine::tone_and_silence_wav()).expect("the WAV fixture");
    path
}

/// Whether the engine said there is no sound device to play a media of sound alone on (CI's Windows runner has
/// none): said, and the check left there (the engine's own effect is checked apart from playback where it can be).
fn no_sound_device(p: &MediaPlaybackState) -> bool {
    let none = p.error().is_some_and(|e| format!("{e:?}").contains("no sound device"));
    if none {
        println!("(no sound device here: a media of sound alone can't play; the check left out)");
    }
    none
}

/// The audio effects as they are heard (Nucleus's `loudnessGainDb`, `equalizer`) and measured (`outputLevelDb`): the
/// tone's level flat, raised by the loudness gain, cut by a band at its frequency; the silence's.
pub fn audio_effects_change_the_sound_and_its_level(engine: Rc<dyn PlaybackEngine>, dir: &Path) {
    let wav = silences_wav(dir);
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&wav.display().to_string(), PLAY);
    assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
    if no_sound_device(p) {
        return;
    }
    assert_eq!(p.error(), None);
    let level_in = |what: &str, range: std::ops::Range<f32>| {
        let ok = t.until(Duration::from_secs(3), |p| p.output_level_db().is_some_and(|l| range.contains(&l)));
        assert!(ok, "{what}: the level {:?} (at {} s) isn't in {range:?}", p.output_level_db(), p.current_time());
    };
    level_in("flat", -16.5..-13.5);
    p.set_loudness_gain_db(10.0);
    level_in("10 dB louder", -6.5..-3.5);
    p.set_loudness_gain_db(0.0);
    p.set_equalizer(vec![EqualizerBand(440.0, -12.0)]);
    level_in("the tone's band cut by 12 dB", -29.0..-25.0);
    p.set_equalizer(vec![EqualizerBand(3000.0, 12.0)]);
    level_in("a band far from the tone", -16.5..-13.0);
    p.set_equalizer(Vec::new());
    assert!(
        t.until(Duration::from_secs(6), |p| p.output_level_db().is_some_and(|l| l < -60.0)),
        "the silence's level: {:?}",
        p.output_level_db()
    );
    assert_eq!(p.error(), None);
}

/// (stage 20) The player's tap (what kompoz-audio-spectrum analyses): nothing heard until it is observed; then the
/// sound heard at the engine's heard clock — the fixture's 440 Hz tone at its level while the position is in the
/// tone, silence once it is in the silence after a seek; nothing once it is let go.
pub fn the_audio_tap_holds_the_sound_heard(engine: Rc<dyn PlaybackEngine>, dir: &Path) {
    let wav = silences_wav(dir);
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&wav.display().to_string(), PLAY);
    assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
    if no_sound_device(p) {
        return;
    }
    assert_eq!(p.error(), None);
    let window = RefCell::new(vec![0.0f32; 2048]);
    t.wait(Duration::from_millis(300));
    assert_eq!(p.heard_audio(&mut window.borrow_mut()), None, "not observed: nothing kept");
    let observer = p.audio_tap().observe();
    // (the frequency by the zero crossings, the RMS level in dBFS)
    let measure = |w: &[f32], rate: u32| {
        let crossings = w.windows(2).filter(|s| (s[0] < 0.0) != (s[1] < 0.0)).count();
        let hz = crossings as f32 / 2.0 / (w.len() as f32 / rate as f32);
        let rms = (w.iter().map(|s| s * s).sum::<f32>() / w.len() as f32).sqrt();
        (hz, 20.0 * rms.max(1e-9).log10())
    };
    let tone = |p: &MediaPlaybackState| {
        let mut w = window.borrow_mut();
        p.heard_audio(&mut w).is_some_and(|rate| {
            let (hz, db) = measure(&w, rate);
            (hz - 440.0).abs() < 15.0 && (db - test_engine::TONE_WAV_LEVEL_DB).abs() < 1.5
        })
    };
    let heard_tone = t.until(Duration::from_secs(3), |p| p.current_time() > 0.6 && tone(p));
    let rate = p.heard_audio(&mut window.borrow_mut());
    let measured = measure(&window.borrow(), rate.unwrap_or(1));
    assert!(heard_tone, "the tone heard (rate {rate:?}: {measured:?} at {} s)", p.current_time());
    // In the silence (5 s): silence heard.
    p.seek_to_millis(5_000);
    let silent = |p: &MediaPlaybackState| {
        let mut w = window.borrow_mut();
        p.current_time() > 5.2 && p.heard_audio(&mut w).is_some_and(|_| w.iter().all(|s| s.abs() < 1e-3))
    };
    assert!(t.until(Duration::from_secs(4), silent), "the silence heard at {} s", p.current_time());
    drop(observer);
    assert_eq!(p.heard_audio(&mut window.borrow_mut()), None, "let go: nothing kept");
    assert_eq!(p.error(), None);
}

/// `skipSilence`: the silence of the fixture is skipped (its 3 s pass in less than 2), the tones play as they are,
/// the tone after it heard.
pub fn silences_are_skipped(engine: Rc<dyn PlaybackEngine>, dir: &Path) {
    let wav = silences_wav(dir);
    let t = Player::new(engine);
    let p = &t.player;
    let ended = Rc::new(Cell::new(0));
    let e = ended.clone();
    p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
    p.set_skip_silence(true);
    t.open(&wav.display().to_string(), PAUSE);
    assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
    if no_sound_device(p) {
        return;
    }
    assert_eq!(p.error(), None);
    assert!((p.duration() - 8.0).abs() < 0.1, "duration {}", p.duration());
    let started = Instant::now();
    p.play();
    let heard_after = Rc::new(Cell::new(false));
    let h = heard_after.clone();
    // When playback reached the silence (4 s) and left it (7 s): what the skipping does, apart from how long the
    // engine takes to start (AVFoundation's 0.2–0.4 s on CI's runner were counted against an 8 s budget).
    let (into, out_of) = (Rc::new(Cell::new(None)), Rc::new(Cell::new(None)));
    let (i, o) = (into.clone(), out_of.clone());
    // (the furthest position seen and when: what a playback that doesn't end got to)
    let furthest = Rc::new(Cell::new((0.0f64, Duration::ZERO)));
    let f = furthest.clone();
    // (ended at least once: a second end between two looks is told as such below, not waited out as no end)
    let did_end = t.until(Duration::from_secs(12), |p| {
        let at = p.current_time();
        if at > f.get().0 {
            f.set((at, started.elapsed()));
        }
        if at >= 4.0 && i.get().is_none() {
            i.set(Some(Instant::now()));
        }
        if at >= 7.0 && o.get().is_none() {
            o.set(Some(Instant::now()));
        }
        if at > 7.1 && p.output_level_db().is_some_and(|l| l > -20.0) {
            h.set(true);
        }
        ended.get() >= 1
    });
    let (at, when) = furthest.get();
    assert!(
        did_end,
        "ends: not in 12 s; furthest at {at:.2} s ({when:?} in), now at {:.2} s, playing {}, into the silence {:?}, \
         out of it {:?}, error {:?}",
        p.current_time(),
        p.is_playing(),
        into.get().map(|i| i - started),
        out_of.get().map(|o| o - started),
        p.error(),
    );
    assert_eq!(ended.get(), 1, "the end told once");
    let took = started.elapsed();
    let (Some(into), Some(out_of)) = (into.get(), out_of.get()) else { panic!("played through the silence") };
    let silence = out_of - into;
    // (jumped over where the engine sees ahead, played 4× faster where it doesn't: AVFoundation's tap; the end of
    // it kept plays as it is)
    assert!(silence < Duration::from_millis(2_000), "3 s of silence played in {silence:?}");
    assert!(took > Duration::from_millis(4_500), "the tones play: {took:?}");
    assert!(heard_after.get(), "the tone after the silence is heard");
    assert_eq!(p.error(), None);
}

/// Runs `tests` (filtered by the command line's words), printing each one's outcome; exits 1 if one failed.
pub fn run(tests: Vec<(&str, Box<dyn Fn()>)>) {
    let mut run = kompoz_test_runner::Runner::new().start();
    for (name, test) in &tests {
        run.test(name, test);
    }
    run.finish().exit_if_failed();
}

pub mod streams;

// ---- Frames on the GPU (stage 17 V7) -----------------------------------------------------------------------------

/// A GPU on this machine (the platform's own backend, drawing only into textures) and a renderer on it, made once:
/// what reads a decoder's frame that isn't in memory; it says what it imports (`set_video_imports`), as a window's
/// renderer does, so the engines ask their decoders for those buffers. None where there is no GPU.
fn gpu() -> Option<Rc<RefCell<kompoz_gpu::Renderer>>> {
    // (Never dropped: a device let go of in a thread-local's destructor as the process exits runs into the system's
    // loader lock on Windows — the test process never ended.)
    thread_local! {
        static GPU: std::mem::ManuallyDrop<Option<Rc<RefCell<kompoz_gpu::Renderer>>>> = std::mem::ManuallyDrop::new({
            let device = kompoz_gpu::device::create(kompoz_gpu::device::NATIVE_BACKEND, Default::default()).ok();
            device.and_then(kompoz_gpu::Renderer::new).map(|r| {
                kompoz_video::set_video_imports(kompoz_video::VideoImports {
                    dmabuf_formats: r.device().dmabuf_formats(),
                    drm_render_node: r.device().drm_render_node(),
                    d3d11_adapter_luid: r.device().d3d11_adapter_luid(),
                    android_hardware_buffers: r.device().imports_hardware_buffers(),
                    cuda_device_uuid: r.device().cuda_device_uuid(),
                });
                Rc::new(RefCell::new(r))
            })
        });
    }
    GPU.with(|g| (**g).clone())
}

/// What the renderer's GPU imports said to the engines (before a session opens: what its decoders are asked for).
pub fn start_gpu() -> bool {
    gpu().is_some()
}

/// A frame as RGBA at its display size, for an SDR target: in memory on the CPU (as the GPU makes it); else drawn by
/// the GPU (its buffer imported) and read back.
pub fn picture_of(frame: &Arc<GpuVideoFrame>) -> Option<(i32, i32, Vec<u8>)> {
    use kompoz_video::cpu;
    if let Some(p) = cpu::to_rgba(frame, cpu::SdrTarget::default()) {
        return Some(p);
    }
    gpu_picture_of(frame)
}

/// (stage 18) A frame as RGBA at its display size for an SDR target, drawn by this machine's GPU (its planes or
/// buffer imported, as a window's renderer shows it) and read back, whatever buffer it comes in. None where there is
/// no GPU.
pub fn gpu_picture_of(frame: &Arc<GpuVideoFrame>) -> Option<(i32, i32, Vec<u8>)> {
    gpu_draw(frame, true).map(|(w, h, rgba)| (w, h, rgba.unwrap_or_default()))
}

/// (stage 20) A frame drawn by the GPU as [`gpu_picture_of`] draws it, read back only if `read` (else only drawn, as
/// a window draws it: what a measurement of the drawing's cost wants).
pub fn gpu_draw(frame: &Arc<GpuVideoFrame>, read: bool) -> Option<(i32, i32, Option<Vec<u8>>)> {
    let renderer = gpu()?;
    let mut r = renderer.borrow_mut();
    let (w, h) = frame.display_size;
    let bitmap = kompoz_graphics::ImageBitmap::new(
        w,
        h,
        kompoz_graphics::ImageBitmapConfig::Argb8888,
        false,
        &kompoz_graphics::colorspace::ColorSpaces::Srgb,
    );
    bitmap.show_video_frame(frame.clone());
    use kompoz_gpu::device::{ClearColor, Format, IRect, TextureUsage};
    use kompoz_ui::graphics_context::GraphicsContext;
    r.device_mut().begin_frame();
    let target =
        r.device_mut().create_texture(w, h, Format::Rgba8, TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET)?;
    r.begin_target(target.id(), Some(ClearColor::new(0.0, 0.0, 0.0, 1.0)));
    let all = kompoz_graphics::Rect::new(0.0, 0.0, w as f32, h as f32);
    r.draw_image(&bitmap, all, all, 1.0, kompoz_graphics::FilterQuality::None);
    r.end_target();
    r.flush();
    let rgba = read.then(|| r.device_mut().read_pixels(target.id(), IRect::new(0, 0, w, h)));
    r.device_mut().end_frame(false);
    r.end_frame();
    Some((w, h, rgba))
}

/// The decoder's frame the output was handed last (none yet, or no picture), taken.
pub fn take_gpu_frame(output: &VideoOutput) -> Option<Arc<GpuVideoFrame>> {
    match output.take_change()? {
        OutputChange::Video(frame) => Some(frame),
        OutputChange::Frame(_) => panic!("a frame copied to RGBA in memory: the engine's frames are the GPU's"),
        OutputChange::Cleared => None,
    }
}

/// The frame the output was handed last as a picture in memory at the size it is shown at (its pixels square: a
/// decoder's frame read as [`picture_of`] reads it).
pub fn take_frame_shown(output: &VideoOutput) -> Option<VideoFrame> {
    let frame = take_gpu_frame(output)?;
    let (w, h, rgba) = picture_of(&frame).expect("the frame read (in memory, or by this machine's GPU)");
    Some(VideoFrame::new(w, h, rgba))
}

/// The picture of the frame the output was handed last, as [`picture_of`] reads it.
pub fn take_picture(output: &VideoOutput) -> Option<(i32, i32, Vec<u8>)> {
    let frame = take_gpu_frame(output)?;
    Some(picture_of(&frame).expect("the frame read (in memory, or by this machine's GPU)"))
}

/// What a 128 x 96 HDR fixture's quadrants (tests/media/make-hdr.sh) look like on an SDR display: its exact codes as
/// a frame in memory, made RGBA as the GPU makes it — what the decoded frame must show.
pub fn expected_quadrants(codes: [[u16; 3]; 4], color: VideoColor) -> Vec<[u8; 4]> {
    let (w, h) = (128usize, 96usize);
    let mut data = vec![0u8; w * h * 2 + w * (h / 2) * 2];
    for y in 0..h {
        for x in 0..w {
            let q = usize::from(x >= 64) + 2 * usize::from(y >= 48);
            data[(y * w + x) * 2..][..2].copy_from_slice(&(codes[q][0] << 6).to_le_bytes());
        }
    }
    for y in 0..h / 2 {
        for x in 0..w / 2 {
            let q = usize::from(x >= 32) + 2 * usize::from(y >= 24);
            let at = w * h * 2 + y * w * 2 + x * 4;
            data[at..at + 2].copy_from_slice(&(codes[q][1] << 6).to_le_bytes());
            data[at + 2..at + 4].copy_from_slice(&(codes[q][2] << 6).to_le_bytes());
        }
    }
    let planes = vec![
        kompoz_video::PlaneLayout { offset: 0, stride: w * 2 },
        kompoz_video::PlaneLayout { offset: w * h * 2, stride: w * 2 },
    ];
    let frame = GpuVideoFrame::from_planes(w as i32, h as i32, VideoPixelFormat::P010, color, data, planes);
    let (_, _, rgba) = kompoz_video::cpu::to_rgba(&frame, kompoz_video::cpu::SdrTarget::default()).unwrap();
    [(32, 24), (96, 24), (32, 72), (96, 72)]
        .iter()
        .map(|&(x, y)| {
            let i = (y * w + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
        })
        .collect()
}

/// What an engine is expected to do with the HDR fixtures.
pub struct HdrExpect {
    /// The fixtures it plays (of tests/media/make-hdr.sh's: hdr10.mp4, hlg.mp4, vp9-hdr10.webm, av1-hdr10.mkv).
    pub clips: Vec<&'static str>,
    /// The buffer its frames come in (the zero-copy path), named as `VideoBuffer`'s Debug says it ("DmaBuf",
    /// "IoSurface", "D3D11Texture", "AHardwareBuffer"); "Planes" where the decoder gives them in memory.
    pub buffer: fn(&GpuVideoFrame) -> bool,
    pub engine: &'static str,
}

/// HDR media comes to the renderer as the decoder gave it — the engine's zero-copy buffer (never RGBA in memory),
/// 10 bits, its transfer (PQ, HLG), BT.2020 and HDR10's metadata told — and shows its picture: each quadrant's color
/// tone mapped for an SDR display as the specifications say (BT.2100's PQ and HLG, BT.2390's EETF, BT.2020 made
/// BT.709's).
pub fn hdr_media_comes_to_the_gpu_as_decoded(engine: Rc<dyn PlaybackEngine>, x: &HdrExpect) {
    start_gpu();
    let pq_codes = [[509, 512, 512], [573, 512, 512], [723, 512, 512], [567, 477, 537]];
    let hlg_codes = [[283, 512, 512], [502, 512, 512], [721, 512, 512], [706, 438, 566]];
    for clip in &x.clips {
        let t = Player::new(engine.clone());
        let p = &t.player;
        t.open(&fixtures().join(clip).display().to_string(), PAUSE);
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "{clip}: opens");
        if let Some(VideoPlayerError::CodecError { message }) = p.error() {
            // (The system has no decoder of this codec — GStreamer without an AV1 one of rank — : nothing to show.)
            println!("  ({}: no decoder for {clip} here: {message})", x.engine);
            continue;
        }
        assert_eq!(p.error(), None, "{clip}");
        let output = p.video_output().expect("a video output");
        let frame = RefCell::new(None);
        assert!(
            t.until(Duration::from_secs(5), |_| {
                let mut f = frame.borrow_mut();
                *f = f.take().or_else(|| take_gpu_frame(&output));
                f.is_some()
            }),
            "{}: {clip}: a frame for the GPU",
            x.engine
        );
        let frame: Arc<GpuVideoFrame> = frame.into_inner().unwrap();
        println!("  {clip}: {frame:?} {:?}", frame.color);
        assert!((x.buffer)(&frame), "{}: {clip}: its frames come as {:?}", x.engine, frame.buffer);
        assert_eq!(frame.display_size, (128, 96), "{clip}");
        assert!(output.is_hdr(), "{clip}: the output says the video is HDR");
        let hlg = clip.starts_with("hlg");
        if frame.color.transfer == ColorTransfer::Linear {
            // (Windows' engine: scRGB half floats, the decoder's video processor having made the light.)
            assert_eq!((frame.format, frame.color.primaries), (VideoPixelFormat::Rgba16f, ColorPrimaries::Bt709));
        } else {
            assert_eq!(frame.color.transfer, if hlg { ColorTransfer::Hlg } else { ColorTransfer::Pq }, "{clip}");
            assert_eq!((frame.color.primaries, frame.color.matrix), (ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020));
            if *clip == "hdr10.mp4" {
                let hdr = frame.color.hdr.expect("HDR10's metadata");
                assert_eq!(hdr.max_content_light_level, 1000.0, "MaxCLL");
                assert!((hdr.max_mastering_luminance - 1000.0).abs() < 1.0, "mastering peak: {hdr:?}");
            }
        }
        let (w, h, rgba) = picture_of(&frame).expect("the frame read");
        assert_eq!((w, h), (128, 96));
        let color = VideoColor::from_h273(9, if hlg { 18 } else { 16 }, 9, false, 96);
        let color = VideoColor { hdr: frame.color.hdr, ..color };
        let want = expected_quadrants(if hlg { hlg_codes } else { pq_codes }, color);
        let shown: Vec<&[u8]> = [(32, 24), (96, 24), (32, 72), (96, 72)]
            .iter()
            .map(|&(px, py)| &rgba[(py * 128 + px) * 4..][..3])
            .collect();
        println!("  {clip}: quadrants {shown:?}, want {:?}", want.iter().map(|w| &w[..3]).collect::<Vec<_>>());
        for (q, got) in shown.iter().enumerate() {
            let off = (0..3).map(|c| (got[c] as i32 - want[q][c] as i32).abs()).max().unwrap();
            assert!(off <= 3, "{}: {clip}: quadrant {q} shows {got:?}, want {:?}", x.engine, &want[q][..3]);
        }
    }
}

/// What an engine is expected to do with the advanced-colour fixtures (tests/media/make-advanced.sh).
pub struct AdvancedExpect {
    pub engine: &'static str,
    /// Whether the platform decodes Dolby Vision itself (AVFoundation): profile 5 played, colours as it decodes.
    pub dolby_vision_decoder: bool,
    /// Whether it plays Matroska (AVFoundation doesn't).
    pub matroska: bool,
}

/// The next frame for the GPU the output is handed within `timeout` that is as `want` says.
pub fn next_gpu_frame(
    t: &Player,
    output: &VideoOutput,
    timeout: Duration,
    want: impl Fn(&GpuVideoFrame) -> bool,
) -> Option<Arc<GpuVideoFrame>> {
    let frame = RefCell::new(None);
    t.until(timeout, |_| {
        if let Some(f) = take_gpu_frame(output)
            && want(&f)
        {
            *frame.borrow_mut() = Some(f);
        }
        frame.borrow().is_some()
    });
    frame.into_inner()
}

/// (stage 17 V9) What the container says of the colours reaches the frames on every engine: a camera's log named in
/// its metadata (MP4 and Matroska) is the frames' transfer and `detected_log_curve`, made viewable by the colour
/// transform (the frame shown changes); Dolby Vision 8.1 plays (as its HDR10 base where there is no Dolby Vision
/// decoder), profile 5 without a decoder is a clear codec error; HDR10+ reaches each frame (its scene's peak: 800
/// cd/m² for frames 0-4, 400 after).
pub fn advanced_colour_comes_from_the_container(engine: Rc<dyn PlaybackEngine>, x: &AdvancedExpect) {
    start_gpu();
    let open = |clip: &str| {
        let t = Player::new(engine.clone());
        t.open(&fixtures().join(clip).display().to_string(), PAUSE);
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "{clip}: opens");
        t
    };
    // (a system without an HEVC decoder — Windows without its extension — : nothing to show of HEVC clips)
    let no_hevc_decoder = |p: &MediaPlaybackState, clip: &str| match p.error() {
        Some(VideoPlayerError::CodecError { message }) if !message.contains("Dolby Vision") => {
            println!("  ({}: no decoder for {clip} here: {message})", x.engine);
            true
        }
        _ => false,
    };
    let clips = |name: &str| {
        let mut c = vec![format!("{name}.mp4")];
        if x.matroska {
            c.push(format!("{name}.mkv"));
        }
        c
    };
    for clip in clips("log") {
        let t = open(&clip);
        let p = &t.player;
        assert_eq!(p.error(), None, "{}: {clip}", x.engine);
        let output = p.video_output().expect("a video output");
        let frame = next_gpu_frame(&t, &output, Duration::from_secs(5), |_| true).expect("a frame");
        assert_eq!(frame.color.transfer, ColorTransfer::Log(LogCurve::SLog3), "{}: {clip}", x.engine);
        assert_eq!(p.detected_log_curve(), Some(LogCurve::SLog3), "{}: {clip}", x.engine);
        let (_, _, as_log) = picture_of(&frame).expect("the frame read");
        p.set_color_transform(ColorTransform::ToDisplay { curve: None, view: LogView::Sdr });
        let viewable = next_gpu_frame(&t, &output, Duration::from_secs(5), |f| f.lut().is_some())
            .expect("the frame shown again through the transform");
        let (_, _, shown) = picture_of(&viewable).expect("the frame read");
        let changed = (0..as_log.len()).map(|i| (as_log[i] as i32 - shown[i] as i32).abs()).max().unwrap_or(0);
        println!("  {clip}: log {:?} -> viewable {:?} (largest change {changed})", &as_log[..4], &shown[..4]);
        assert!(changed >= 10, "{}: {clip}: the transform changes the picture", x.engine);
    }
    for clip in clips("dv-p81") {
        let t = open(&clip);
        let p = &t.player;
        if no_hevc_decoder(p, &clip) {
            continue;
        }
        assert_eq!(p.error(), None, "{}: {clip}: Dolby Vision 8.1 plays", x.engine);
        let output = p.video_output().expect("a video output");
        let frame = next_gpu_frame(&t, &output, Duration::from_secs(5), |_| true).expect("a frame");
        println!("  {clip}: {:?}", frame.color);
        if !x.dolby_vision_decoder && frame.color.transfer != ColorTransfer::Linear {
            assert_eq!(
                (frame.color.transfer, frame.color.primaries),
                (ColorTransfer::Pq, ColorPrimaries::Bt2020),
                "{}: {clip}: its HDR10 base layer's colours",
                x.engine
            );
        }
    }
    {
        let t = open("dv-p5.mp4");
        match t.player.error() {
            Some(VideoPlayerError::CodecError { message }) => {
                println!("  dv-p5.mp4: {message}");
                assert!(message.contains("Dolby Vision"), "{}: {message}", x.engine);
            }
            other => assert!(
                x.dolby_vision_decoder,
                "{}: Dolby Vision profile 5 without a decoder is refused, not played ({other:?})",
                x.engine
            ),
        }
    }
    for clip in clips("hdr10plus") {
        let t = open(&clip);
        let p = &t.player;
        if no_hevc_decoder(p, &clip) {
            continue;
        }
        assert_eq!(p.error(), None, "{}: {clip}", x.engine);
        let output = p.video_output().expect("a video output");
        let frame = next_gpu_frame(&t, &output, Duration::from_secs(5), |_| true).expect("a frame");
        let peak = |f: &GpuVideoFrame| f.dynamic_hdr.map(|d| d.scene_peak_nits);
        let first = if peak(&frame).is_some() {
            frame
        } else {
            // (the index is made on a thread of its own: a later frame, the same scene)
            p.seek_to_millis(100);
            next_gpu_frame(&t, &output, Duration::from_secs(5), |f| peak(f).is_some()).expect("HDR10+ on a frame")
        };
        assert_eq!(peak(&first), Some(800.0), "{}: {clip}: the first scene's peak", x.engine);
        p.seek_to_millis(700);
        let later = next_gpu_frame(&t, &output, Duration::from_secs(5), |f| peak(f) == Some(400.0));
        assert!(later.is_some(), "{}: {clip}: the second scene's peak after a seek", x.engine);
    }
}
