//! The media player on Linux's engine, GStreamer, for real: a fixture made here with gst-launch-1.0 (3 s of a VP8
//! test picture, two Vorbis tones in English and French, Turkish subtitles, in Matroska — nothing downloaded) played
//! by a `MediaPlaybackState` over `GstEngine` (sound into a fake sink: no sound device needed), its clock the real one
//! — readiness and metadata, frames, the position moving and holding, exact seeks, the tracks, a subtitle track's
//! cues, an audio track chosen, the end, a native loop, the speed, a playlist going on to its next item, the audio
//! effects and their level, silences skipped (media_common's checks, on a WAV made there), errors
//! (a missing file, a file that isn't media), headers on HTTP requests (a server of the test's own), a thumbnail,
//! release. The checks of Nucleus's desktop conformance suite this engine can run headless. Skipped where GStreamer
//! (with playbin3 and gst-launch-1.0) isn't installed, unless `KOMPOZ_GSTREAMER_REQUIRED=1`. One thread, in sequence.

// (stage 20) KompozR's own decoders, as an app that added them links them.
kompoz_media_codec::link_codecs!(
    kompoz_media_codec_av1,
    kompoz_media_codec_vpx,
    kompoz_media_codec_theora,
    kompoz_media_codec_opus,
    kompoz_media_codec_vorbis,
    kompoz_media_codec_flac,
    kompoz_media_codec_mp3,
    kompoz_media_codec_alac,
    kompoz_media_codec_wavpack,
    kompoz_media_codec_ape,
    kompoz_media_codec_dsd,
);

#[cfg(target_os = "linux")]
#[path = "media_common/mod.rs"]
mod common;

#[cfg(target_os = "linux")]
mod linux {
    use super::common;
    use kompoz_coroutines::Dispatcher;
    use kompoz_media::linux::player::GstEngine;
    use kompoz_media_engine::engine::{PlaybackEngine, VideoOutput};
    use kompoz_media_engine::*;
    use std::cell::{Cell, RefCell};
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::path::{Path, PathBuf};
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    const PLAY: InitialPlayerState = InitialPlayerState::PLAY;
    const PAUSE: InitialPlayerState = InitialPlayerState::PAUSE;

    /// The fixtures, made once into the test's temporary directory: `clip.mkv` (as above) and `short.mkv` (1 s of a
    /// picture and a tone, a playlist's second item).
    pub fn fixtures() -> Option<(PathBuf, PathBuf)> {
        let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("kompoz-gstreamer-fixtures");
        std::fs::create_dir_all(&dir).ok()?;
        let (clip, short) = (dir.join("clip.mkv"), dir.join("short.mkv"));
        if clip.is_file() && short.is_file() {
            return Some((clip, short));
        }
        let srt = dir.join("subs.srt");
        std::fs::write(&srt, "1\n00:00:00,500 --> 00:00:01,500\nMerhaba\n\n2\n00:00:02,000 --> 00:00:02,800\nDünya\n")
            .ok()?;
        let launch = |args: String| {
            std::process::Command::new("gst-launch-1.0")
                .args(["-q", "-e"])
                .args(args.split(' '))
                .status()
                .is_ok_and(|s| s.success())
        };
        let video = "videotestsrc num-buffers=90 pattern=smpte ! video/x-raw,width=320,height=240,framerate=30/1 ! \
                     vp8enc deadline=1 keyframe-max-dist=15 ! m.";
        let tone = |freq: u32, buffers: u32, language: &str| {
            format!(
                "audiotestsrc num-buffers={buffers} freq={freq} ! audio/x-raw,rate=48000,channels=2 ! audioconvert ! \
                 vorbisenc ! taginject tags=language-code={language} ! m."
            )
        };
        let made = launch(format!(
            "matroskamux name=m ! filesink location={} {video} {} {} filesrc location={} ! subparse ! \
             taginject tags=language-code=tr ! m.",
            clip.display(),
            tone(440, 141, "en"),
            tone(880, 141, "fr"),
            srt.display()
        )) && launch(format!(
            "matroskamux name=m ! filesink location={} videotestsrc num-buffers=30 pattern=ball ! \
             video/x-raw,width=160,height=120,framerate=30/1 ! vp8enc deadline=1 ! m. {}",
            short.display(),
            tone(660, 47, "en")
        ));
        if !made {
            let _ = std::fs::remove_file(&clip);
            let _ = std::fs::remove_file(&short);
            return None;
        }
        Some((clip, short))
    }

    /// A player over GStreamer, its dispatcher driven by the real clock.
    struct Player {
        dispatcher: Dispatcher,
        start: Instant,
        player: MediaPlaybackState,
    }

    impl Player {
        fn new() -> Player {
            let dispatcher = Dispatcher::new();
            let engine = Rc::new(GstEngine::new(false, Some("fakeaudiosink"))) as Rc<dyn PlaybackEngine>;
            let player = MediaPlaybackState::with_engine(engine, &dispatcher);
            Player { dispatcher, start: Instant::now(), player }
        }

        /// Runs the dispatcher on the real clock until `done` or `timeout`; whether it was done.
        fn until(&self, timeout: Duration, done: impl Fn(&MediaPlaybackState) -> bool) -> bool {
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
                std::thread::sleep(Duration::from_millis(5));
            }
        }

        fn wait(&self, time: Duration) {
            self.until(time, |_| false);
        }

        fn open(&self, uri: &str, initial: InitialPlayerState) {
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

    fn track(p: &MediaPlaybackState, id: &str) -> Option<MediaTrack> {
        p.tracks().into_iter().find(|t| t.id == id)
    }

    pub fn a_media_plays_seeks_and_shows_its_tracks(clip: &Path) {
        let t = Player::new();
        let p = &t.player;
        t.open(&clip.display().to_string(), PAUSE);
        assert!(p.is_loading());
        assert!(t.until(Duration::from_secs(15), |p| p.has_media() || p.error().is_some()), "opens");
        assert_eq!(p.error(), None);
        assert!((p.duration() - 3.0).abs() < 0.1, "duration {}", p.duration());
        assert_eq!((p.video_width(), p.video_height()), (320, 240));
        assert_eq!(p.metadata().mime_type().as_deref(), Some("video/x-matroska"));
        assert_eq!(p.metadata().audio_channels(), Some(2));
        assert_eq!(p.metadata().audio_sample_rate(), Some(48_000));
        assert!(!p.is_playing(), "opened paused");
        assert!(t.until(Duration::from_secs(5), |p| p.tracks().len() >= 4), "tracks {:?}", p.tracks());
        let en = track(p, "a:0").expect("the English audio");
        assert_eq!(en.language.as_deref(), Some("en"));
        assert_eq!(track(p, "a:1").and_then(|t| t.language).as_deref(), Some("fr"));
        let subtitles = track(p, "t:0").expect("the subtitles");
        assert_eq!(subtitles.language.as_deref(), Some("tr"));
        assert!(track(p, "v:0").is_some_and(|v| v.width == 320 && v.selected));
        // Their codecs, as Android names them (GStreamer's caps).
        let codec = |id: &str| track(p, id).and_then(|t| t.sample_mime_type);
        assert_eq!(codec("v:0").as_deref(), Some("video/x-vnd.on2.vp8"));
        assert_eq!((codec("a:0").as_deref(), codec("a:1").as_deref()), (Some("audio/vorbis"), Some("audio/vorbis")));
        assert!(p.tracks().iter().all(|t| t.playable), "decoders for all: {:?}", p.tracks());

        // A frame is shown while paused: the first, the test picture's (SMPTE bars: not black).
        let output = p.video_output().expect("a video output");
        assert!(t.until(Duration::from_secs(5), |_| output.generation() > 0), "a frame");
        let (w, h, rgba) = crate::common::take_picture(&output).expect("the frame");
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

        // An exact seek lands where it was asked; the frame there shows.
        p.seek_to_millis(2_000);
        assert_eq!(p.position_ms(), 2_000);
        t.wait(Duration::from_millis(600));
        assert_eq!(p.position_ms(), 2_000, "the position after a seek is the one asked for");
        assert!(
            t.until(Duration::from_secs(3), |_| crate::common::take_gpu_frame(&output).is_some()),
            "the frame at 2 s shows"
        );

        // The subtitles: none until their track is chosen, then the cue showing at the position as it plays; paused,
        // the cue of the frame on screen.
        assert!(p.cues().is_empty());
        p.select_track(&subtitles);
        // (GStreamer's default selection read them already: the cue of the paused frame at 2 s, at once)
        assert!(t.until(Duration::from_secs(3), |p| p.cues() == ["Dünya"]), "chosen while paused: {:?}", p.cues());
        p.seek_to_millis(0);
        p.play();
        assert!(t.until(Duration::from_secs(5), |p| p.cues() == ["Merhaba"]), "a cue from 0.5 s: {:?}", p.cues());
        assert!(t.until(Duration::from_secs(5), |p| p.cues() == ["Dünya"]), "a cue from 2 s: {:?}", p.cues());
        p.pause();
        p.seek_to_millis(1_000);
        assert!(t.until(Duration::from_secs(5), |p| p.cues() == ["Merhaba"]), "paused at 1 s: {:?}", p.cues());
        assert!(t.until(Duration::from_secs(3), |p| track(p, "t:0").is_some_and(|t| t.selected)));
        p.clear_track_selection(TrackType::TEXT);
        assert!(p.cues().is_empty());

        // Another audio track.
        let fr = track(p, "a:1").unwrap();
        p.select_track(&fr);
        assert!(
            t.until(Duration::from_secs(5), |p| track(p, "a:1").is_some_and(|t| t.selected)),
            "French selected: {:?}",
            p.tracks()
        );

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

        // Twice the speed: the position moves about twice as fast.
        p.seek_to_millis(0);
        p.set_playback_speed(2.0);
        t.wait(Duration::from_millis(400));
        let from = p.current_time();
        t.wait(Duration::from_millis(500));
        let moved = p.current_time() - from;
        assert!(moved > 0.7, "twice the speed moved {moved} s in 0.5 s");
        assert_eq!(p.error(), None);
    }

    pub fn a_playlist_goes_on_to_its_next_item(clip: &Path, short: &Path) {
        let t = Player::new();
        let p = &t.player;
        let changed = Rc::new(RefCell::new(Vec::new()));
        let c = changed.clone();
        p.set_on_item_changed(Some(Rc::new(move |i| c.borrow_mut().push(i))));
        let items = vec![MediaItem::new(short.display().to_string()), MediaItem::new(clip.display().to_string())];
        kompoz_runtime::named_args!(p.set_playlist(items, start_index = 0, initializeplayer_state = PLAY));
        assert!(t.until(Duration::from_secs(15), |p| p.has_media()), "the first item opens");
        assert_eq!((p.video_width(), p.video_height()), (160, 120));
        assert!(t.until(Duration::from_secs(10), |p| p.current_index() == 1 && p.has_media()), "the second plays");
        assert_eq!(*changed.borrow(), [1]);
        assert_eq!((p.video_width(), p.video_height()), (320, 240));
        assert!(p.is_playing());
        p.previous();
        assert!(t.until(Duration::from_secs(10), |p| p.current_index() == 0 && p.has_media()));
    }

    pub fn errors_fall_in_their_kinds(dir: &Path) {
        let t = Player::new();
        let p = &t.player;
        t.open("/no/such/file.mp4", PLAY);
        assert!(t.until(Duration::from_secs(10), |p| p.error().is_some()), "an error");
        assert_eq!(p.error(), Some(VideoPlayerError::SourceError { message: "No such file".into() }));
        assert!(!p.has_media() && !p.is_loading());
        let garbage = dir.join("garbage.mp4");
        std::fs::write(&garbage, b"this is no video at all, only words".repeat(100)).unwrap();
        t.open(&garbage.display().to_string(), PLAY);
        assert!(t.until(Duration::from_secs(10), |p| p.error().is_some()), "an error");
        // (an unrecognised source is the source's fault, not a codec's: Nucleus's contract)
        assert!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })), "text, not media: {:?}", p.error());
    }

    /// DTS fixtures made with gst-libav's encoder (none where it isn't: the check is left out): `dts.mka`, 3 s of a
    /// tone alone; `film-dts.mkv`, a VP8 picture with that sound. (This test's GStreamer has no DTS decoder: main.)
    pub fn dts_fixtures(dir: &Path) -> Option<(PathBuf, PathBuf)> {
        let (sound, film) = (dir.join("dts.mka"), dir.join("film-dts.mkv"));
        if sound.is_file() && film.is_file() {
            return Some((sound, film));
        }
        let tone = "audiotestsrc num-buffers=141 freq=440 ! audio/x-raw,rate=48000,channels=2 ! audioconvert ! \
                    avenc_dca strict=experimental ! m.";
        let launch = |args: String| {
            std::process::Command::new("gst-launch-1.0")
                .args(["-q", "-e"])
                .args(args.split(' ').filter(|a| !a.is_empty()))
                .status()
                .is_ok_and(|s| s.success())
        };
        let made = launch(format!("matroskamux name=m ! filesink location={} {tone}", sound.display()))
            && launch(format!(
                "matroskamux name=m ! filesink location={} videotestsrc num-buffers=90 ! \
                 video/x-raw,width=320,height=240,framerate=30/1 ! vp8enc deadline=1 ! m. {tone}",
                film.display()
            ));
        if !made {
            let _ = std::fs::remove_file(&sound);
            let _ = std::fs::remove_file(&film);
            return None;
        }
        Some((sound, film))
    }

    /// (stage 18) Sound no decoder takes, as on a phone without a DTS decoder: a film plays, its sound track listed
    /// as not playable (selecting it changes nothing); a media of that sound alone fails with the codec's error,
    /// "format not supported" naming it — what both Android engines do.
    pub fn sound_no_decoder_takes(sound: &Path, film: &Path) {
        let t = Player::new();
        let p = &t.player;
        t.open(&film.display().to_string(), PAUSE);
        assert!(t.until(Duration::from_secs(15), |p| p.has_media() || p.error().is_some()), "opens");
        assert_eq!(p.error(), None, "the film plays");
        assert!(t.until(Duration::from_secs(5), |p| track(p, "a:0").is_some()), "tracks {:?}", p.tracks());
        let dts = track(p, "a:0").unwrap();
        assert_eq!((dts.sample_mime_type.as_deref(), dts.playable), (Some("audio/vnd.dts"), false), "{dts:?}");
        assert!(
            track(p, "v:0").is_some_and(|v| v.playable && v.sample_mime_type.as_deref() == Some("video/x-vnd.on2.vp8"))
        );
        p.play();
        assert!(t.until(Duration::from_secs(5), |p| p.current_time() > 0.3), "the picture plays");
        p.select_track(&dts);
        t.wait(Duration::from_millis(300));
        assert_eq!(p.error(), None);
        assert!(p.is_playing());

        t.open(&sound.display().to_string(), PLAY);
        assert!(t.until(Duration::from_secs(15), |p| p.error().is_some() || p.has_media()), "fails");
        match p.error() {
            Some(VideoPlayerError::CodecError { message }) => {
                assert!(message.starts_with("format not supported") && message.contains("audio/vnd.dts"), "{message}")
            }
            other => panic!("the codec's error, not {other:?}"),
        }
        assert!(!p.has_media() && !p.is_playing());
    }

    /// A tiny HTTP/1.1 server on 127.0.0.1 serving `file` (ranges answered), the headers of its requests kept.
    fn serve(file: PathBuf, seen: Arc<Mutex<Vec<String>>>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let base = format!("http://127.0.0.1:{}/clip.mkv", listener.local_addr().unwrap().port());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let (file, seen) = (file.clone(), seen.clone());
                std::thread::spawn(move || {
                    let mut request = Vec::new();
                    let mut buf = [0u8; 4096];
                    while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                        match stream.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(n) => request.extend_from_slice(&buf[..n]),
                        }
                    }
                    let text = String::from_utf8_lossy(&request).to_string();
                    seen.lock().unwrap().push(text.clone());
                    let body = std::fs::read(&file).unwrap();
                    let range = text.lines().find_map(|l| {
                        let l = l.to_ascii_lowercase();
                        l.strip_prefix("range: bytes=").and_then(|r| r.split('-').next()?.trim().parse::<usize>().ok())
                    });
                    let from = range.unwrap_or(0).min(body.len());
                    let head = if range.is_some() {
                        format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Type: video/x-matroska\r\nAccept-Ranges: bytes\r\n\
                             Content-Range: bytes {from}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len() - 1,
                            body.len(),
                            body.len() - from
                        )
                    } else {
                        format!(
                            "HTTP/1.1 200 OK\r\nContent-Type: video/x-matroska\r\nAccept-Ranges: bytes\r\n\
                             Content-Length: {}\r\nConnection: close\r\n\r\n",
                            body.len()
                        )
                    };
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body[from..]);
                });
            }
        });
        base
    }

    pub fn headers_go_with_http_requests(clip: &Path) {
        let seen = Arc::new(Mutex::new(Vec::new()));
        let url = serve(clip.to_path_buf(), seen.clone());
        let t = Player::new();
        let p = &t.player;
        let headers: BTreeMap<String, String> =
            [("X-Kompoz".to_string(), "evet".to_string()), ("User-Agent".to_string(), "KompozR-test".to_string())]
                .into();
        kompoz_runtime::named_args!(p.open_uri_with_headers(url, headers, initializeplayer_state = PAUSE));
        assert!(t.until(Duration::from_secs(15), |p| p.has_media() || p.error().is_some()), "opens over HTTP");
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

    pub fn a_thumbnail_is_the_frame_at_its_time(clip: &Path) {
        const EXACT: SeekMode = SeekMode::EXACT;
        const SYNC: SeekMode = SeekMode::CLOSEST_SYNC;
        let decoder = GstEngine::new(false, None).frame_decoder().expect("frames decoded");
        let frame = decoder(&clip.display().to_string(), 1_500, EXACT, &BTreeMap::new()).expect("a frame");
        assert_eq!((frame.width, frame.height), (320, 240));
        assert!(decoder("/no/such/file.mkv", 0, EXACT, &BTreeMap::new()).is_none());
        let fixture = |name: &str| common::fixtures().join(name).display().to_string();
        // (stage 20) The colour bars (H.264, a key frame every 0.5 s): its first frame and one in the middle, either
        // way, a light bar at the top left; a phone's upright clip turned as shown.
        for (ms, mode) in [(0, EXACT), (0, SYNC), (1_400, EXACT), (1_400, SYNC)] {
            let frame = decoder(&fixture("clip.mp4"), ms, mode, &BTreeMap::new()).expect("a frame of the bars");
            assert_eq!((frame.width, frame.height, frame.pixel_aspect_ratio), (320, 240, 1.0), "{ms} {mode:?}");
            assert!(frame.rgba.chunks(4).take(10).all(|px| px[0] > 150 && px[3] == 255), "{ms} {mode:?}");
        }
        for mode in [EXACT, SYNC] {
            let turned = decoder(&fixture("rotated.mp4"), 0, mode, &BTreeMap::new()).expect("a frame");
            assert_eq!((turned.width, turned.height), (48, 64), "turned as shown ({mode:?})");
        }
        // The frame containing the time, or the key frame nearest it (a key frame every 10 frames, 10 fps: frames 0
        // and 10), told by the picture's frame number — GStreamer's decoders or KompozR's, whichever it takes.
        for name in ["sw-vp9.webm", "sw-vp8.webm", "sw-av1.mkv", "sw-theora.ogv"] {
            for (ms, mode, want) in [
                (1_250, EXACT, 12),
                (1_250, SYNC, 10),
                (700, EXACT, 7),
                (700, SYNC, 10),
                (300, SYNC, 0),
                (1_900, SYNC, 10),
            ] {
                let frame = decoder(&fixture(name), ms, mode, &BTreeMap::new());
                let frame = frame.unwrap_or_else(|| panic!("{name} at {ms} ({mode:?}): no frame"));
                assert_eq!((frame.width, frame.height), (160, 96), "{name}");
                assert_eq!(frame_number(160, &frame.rgba), want, "{name} at {ms} ({mode:?})");
            }
        }
    }

    // ---- (stage 18) KompozR's decoders as GStreamer elements ----

    use kompoz_media::linux::player::{kompoz_decoders_opened, kompoz_sound_decoders_opened};

    pub fn engine(mode: ExtensionRendererMode) -> Rc<dyn PlaybackEngine> {
        Rc::new(GstEngine::new(false, Some("fakeaudiosink")).with_mode(mode))
    }

    /// The frame a picture of tests/media/make-software.sh's fixtures is (a white bar 8 × (n + 1) wide on frame n,
    /// rows 64 to 87).
    fn frame_number(w: usize, rgba: &[u8]) -> i64 {
        let white = (0..w).take_while(|&x| rgba[(76 * w + x) * 4] > 160).count() as i64;
        (white + 4) / 8 - 1
    }

    /// The number of the next frame handed to the output (within `timeout`) that is `want`.
    fn shown_frame(t: &common::Player, output: &VideoOutput, timeout: Duration, want: i64) -> Option<i64> {
        let last = Cell::new(None);
        t.until(timeout, |_| {
            if let Some((w, _, rgba)) = common::take_picture(output) {
                last.set(Some(frame_number(w as usize, &rgba)));
            }
            last.get() == Some(want)
        });
        last.get()
    }

    /// AV1, VP9, VP8 and Theora played by KompozR's decoders inside GStreamer's pipeline (PREFER): the picture's
    /// size, the video track playable, the frames shown, exact seeks to the frame there (forwards and back), the end
    /// reached as the pipeline's clock says.
    pub fn kompoz_decoders_play_and_seek() {
        for clip in ["sw-vp9.webm", "sw-vp8.webm", "sw-av1.mkv", "sw-theora.ogv"] {
            let before = kompoz_decoders_opened();
            let t = common::Player::new(engine(ExtensionRendererMode::PREFER));
            let p = &t.player;
            t.open(&common::fixtures().join(clip).display().to_string(), PAUSE);
            assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "{clip}: opens");
            assert_eq!(p.error(), None, "{clip}");
            assert!(kompoz_decoders_opened() > before, "{clip}: KompozR's decoder decodes it");
            assert_eq!((p.video_width(), p.video_height()), (160, 96), "{clip}");
            let video: Vec<MediaTrack> = p.tracks().into_iter().filter(|t| t.r#type == TrackType::VIDEO).collect();
            assert!(video.len() == 1 && video[0].playable, "{clip}: {video:?}");
            let output = p.video_output().expect("a video output");
            assert_eq!(shown_frame(&t, &output, Duration::from_secs(5), 0), Some(0), "{clip}: the first frame");
            for (ms, frame) in [(1_250, 12), (450, 4), (1_900, 19)] {
                p.seek_to_millis(ms);
                assert_eq!(
                    shown_frame(&t, &output, Duration::from_secs(5), frame),
                    Some(frame),
                    "{clip}: an exact seek to {ms} ms shows frame {frame}"
                );
            }
            p.seek_to_millis(0);
            let ended = Rc::new(Cell::new(0));
            let e = ended.clone();
            p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
            let started = Instant::now();
            p.play();
            assert!(t.until(Duration::from_secs(10), |_| ended.get() == 1), "{clip}: ends");
            let took = started.elapsed();
            assert!(
                took > Duration::from_millis(1_500),
                "{clip}: played on the clock, not as fast as it decodes: {took:?}"
            );
            assert!(p.stats().rendered_frames >= 15, "{clip}: {:?}", p.stats());
        }
    }

    /// The session's mode picks the decoder: with GStreamer's Theora decoders ranked out (`main`), ON plays
    /// sw-theora.ogv by KompozR's (its track playable), OFF doesn't (a codec error, as for any stream no decoder
    /// takes; no picture); ON leaves VP9 to GStreamer's own, which has one.
    pub fn the_mode_chooses_the_decoder() {
        let theora = common::fixtures().join("sw-theora.ogv").display().to_string();
        let open = |mode, clip: &str| {
            let before = kompoz_decoders_opened();
            let t = common::Player::new(engine(mode));
            t.open(clip, PAUSE);
            let done = t.until(Duration::from_secs(20), |p| {
                p.error().is_some() || (p.has_media() && p.tracks().iter().any(|t| t.r#type == TrackType::VIDEO))
            });
            let video = t.player.tracks().into_iter().find(|t| t.r#type == TrackType::VIDEO);
            // (a stream no decoder takes fails the media as a codec error: GStreamer's way, whatever the mode)
            let codec_error = matches!(t.player.error(), Some(VideoPlayerError::CodecError { .. }));
            let playable = if codec_error { Some(false) } else { video.map(|v| v.playable) };
            (done, playable, kompoz_decoders_opened() > before, t)
        };
        let (done, playable, ours, _t) = open(ExtensionRendererMode::ON, &theora);
        assert!(done && playable == Some(true) && ours, "ON, no other Theora decoder: ours ({playable:?}, {ours})");
        let (done, playable, ours, t) = open(ExtensionRendererMode::OFF, &theora);
        assert!(done && playable == Some(false) && !ours, "OFF: none ({playable:?}, {ours})");
        t.wait(Duration::from_millis(500));
        assert!(t.player.video_output().is_none_or(|o| common::take_picture(&o).is_none()), "OFF: no picture");
        let vp9 = common::fixtures().join("sw-vp9.webm").display().to_string();
        let (done, playable, ours, _t) = open(ExtensionRendererMode::ON, &vp9);
        assert!(done && playable == Some(true) && !ours, "ON with GStreamer's VP9 decoder: its own ({ours})");
    }

    /// The planar formats (4:2:0, 4:2:2, 4:4:4 at 8, 10, 12 bits; G'B'R'; grey) reach the GPU as their decoder gave
    /// them (no conversion): GStreamer's own (ON; frames in memory: VA-API's are left out) and KompozR's (PREFER), the
    /// picture's colour as made. Fixtures made with the local FFmpeg (libvpx-vp9, libaom), skipped without it.
    pub fn planar_formats_come_to_the_gpu_as_decoded(dir: &Path) {
        use kompoz_media_engine::VideoPixelFormat as F;
        let dir = dir.join("formats");
        let _ = std::fs::create_dir_all(&dir);
        let cases: [(&str, &str, &str, F); 16] = [
            ("libvpx-vp9", "yuv420p", "webm", F::I420),
            ("libvpx-vp9", "yuv422p", "webm", F::I422),
            ("libvpx-vp9", "yuv444p", "webm", F::I444),
            ("libvpx-vp9", "yuv440p", "webm", F::I440),
            ("libvpx-vp9", "yuv420p10le", "webm", F::I010),
            ("libvpx-vp9", "yuv422p10le", "webm", F::I210),
            ("libvpx-vp9", "yuv444p10le", "webm", F::I410),
            ("libvpx-vp9", "yuv420p12le", "webm", F::I012),
            ("libvpx-vp9", "yuv422p12le", "webm", F::I212),
            ("libvpx-vp9", "yuv444p12le", "webm", F::I412),
            ("libvpx-vp9", "gbrp", "webm", F::I444),
            ("libvpx-vp9", "gbrp10le", "webm", F::I410),
            ("libvpx-vp9", "gbrp12le", "webm", F::I412),
            ("libaom-av1", "gray", "mkv", F::Gray8),
            ("libaom-av1", "gray10le", "mkv", F::Gray10),
            ("libaom-av1", "gray12le", "mkv", F::Gray12),
        ];
        start_gpu_quietly();
        for (encoder, pix, ext, want) in cases {
            let file = dir.join(format!("{pix}.{ext}"));
            if !file.is_file() {
                let (colour, extra): (&str, &[&str]) = if pix.starts_with("gray") {
                    ("gray", &["-cpu-used", "8"])
                } else {
                    ("red", &["-deadline", "realtime"])
                };
                let made = std::process::Command::new("ffmpeg")
                    .args(["-v", "error", "-y", "-f", "lavfi", "-i"])
                    .arg(format!("color=c={colour}:s=64x48:r=10:d=0.5"))
                    .args(["-pix_fmt", pix, "-c:v", encoder, "-b:v", "200k"])
                    .args(extra)
                    .arg(&file)
                    .status()
                    .is_ok_and(|s| s.success());
                if !made {
                    println!("  (FFmpeg couldn't make {pix} with {encoder}: left out)");
                    continue;
                }
            }
            for mode in [ExtensionRendererMode::PREFER, ExtensionRendererMode::ON] {
                let t = common::Player::new(engine(mode));
                let p = &t.player;
                t.open(&file.display().to_string(), PAUSE);
                assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "{pix}: opens");
                if mode == ExtensionRendererMode::ON && p.error().is_some() {
                    println!("  ({pix}: GStreamer's decoder refuses it: {:?})", p.error());
                    continue;
                }
                assert_eq!(p.error(), None, "{pix} {mode:?}");
                let output = p.video_output().expect("a video output");
                let frame = RefCell::new(None);
                t.until(Duration::from_secs(5), |_| {
                    let mut f = frame.borrow_mut();
                    *f = f.take().or_else(|| common::take_gpu_frame(&output));
                    f.is_some()
                });
                let frame = frame.into_inner().unwrap_or_else(|| panic!("{pix} {mode:?}: a frame"));
                if !matches!(frame.buffer, kompoz_media_engine::VideoBuffer::Planes { .. }) {
                    println!("  ({pix} {mode:?}: decoded by the GPU: {:?})", frame.format);
                    continue;
                }
                println!("  {pix} {mode:?}: {:?} {:?}", frame.format, frame.color.matrix);
                // (GStreamer's AV1 decoder gives grey above 8 bits as 4:2:0: its choice, also taken as it is)
                // (stage 18: KompozR's 4:4:0 and 12-bit grey reach the GPU as decoded, through its meta; GStreamer's
                // VP9 decoder gives 4:4:0 as 4:4:4)
                let want = match (mode, want) {
                    (ExtensionRendererMode::ON, F::I440) => F::I444,
                    _ => want,
                };
                if mode == ExtensionRendererMode::PREFER || encoder == "libvpx-vp9" || pix == "gray" {
                    assert_eq!(frame.format, want, "{pix} {mode:?}: as decoded");
                }
                if pix.starts_with("gbr") {
                    assert_eq!(frame.color.matrix, kompoz_media_engine::YCbCrMatrix::Identity, "{pix}: G'B'R'");
                }
                let (w, h, rgba) = common::picture_of(&frame).expect("the picture");
                assert_eq!((w, h), (64, 48), "{pix}");
                let px = &rgba[(24 * 64 + 32) * 4..][..3];
                let (r, g, b) = (px[0] as i32, px[1] as i32, px[2] as i32);
                if pix.starts_with("gray") {
                    assert!(
                        (r - g).abs() < 8 && (g - b).abs() < 8 && (100..160).contains(&g),
                        "{pix} {mode:?}: grey {px:?}"
                    );
                } else {
                    assert!(r > 200 && g < 50 && b < 50, "{pix} {mode:?}: red {px:?}");
                }
            }
        }
    }

    /// HDR10's static metadata the container has (FFmpeg keeps hdr10.mp4's in Matroska) reaches the frames of
    /// KompozR's decoders, through the caps they give.
    pub fn hdr10_metadata_reaches_kompoz_decoders_frames(dir: &Path) {
        for (encoder, file) in [("libaom-av1", "av1-mastering.mkv"), ("libvpx-vp9", "vp9-mastering.webm")] {
            let file = dir.join(file);
            if !file.is_file() {
                let made = std::process::Command::new("ffmpeg")
                    .args(["-v", "error", "-y", "-i"])
                    .arg(common::fixtures().join("hdr10.mp4"))
                    .args(["-frames:v", "3", "-pix_fmt", "yuv420p10le", "-c:v", encoder, "-cpu-used", "8"])
                    .arg(&file)
                    .status()
                    .is_ok_and(|s| s.success());
                if !made {
                    println!("  (FFmpeg couldn't make {}: left out)", file.display());
                    continue;
                }
            }
            let t = common::Player::new(engine(ExtensionRendererMode::PREFER));
            let p = &t.player;
            t.open(&file.display().to_string(), PAUSE);
            assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "{file:?}: opens");
            assert_eq!(p.error(), None);
            let output = p.video_output().expect("a video output");
            let frame = RefCell::new(None);
            t.until(Duration::from_secs(5), |_| {
                let mut f = frame.borrow_mut();
                *f = f.take().or_else(|| common::take_gpu_frame(&output));
                f.is_some()
            });
            let frame = frame.into_inner().expect("a frame");
            let hdr = frame.color.hdr.unwrap_or_else(|| panic!("{file:?}: HDR10's metadata: {:?}", frame.color));
            assert_eq!((hdr.max_content_light_level, hdr.max_frame_average_light_level), (1000.0, 400.0), "{hdr:?}");
            assert!((hdr.max_mastering_luminance - 1000.0).abs() < 1.0, "{hdr:?}");
            assert!((hdr.green.0 - 0.265).abs() < 0.001 && (hdr.white.1 - 0.329).abs() < 0.001, "{hdr:?}");
        }
    }

    /// The first frame a file shows paused under `mode` (none where it can't be made or opened).
    fn first_frame(file: &Path, mode: ExtensionRendererMode) -> Arc<GpuVideoFrame> {
        let t = common::Player::new(engine(mode));
        let p = &t.player;
        t.open(&file.display().to_string(), PAUSE);
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "{file:?}: opens");
        assert_eq!(p.error(), None, "{file:?}");
        let output = p.video_output().expect("a video output");
        let frame = RefCell::new(None);
        t.until(Duration::from_secs(5), |_| {
            let mut f = frame.borrow_mut();
            *f = f.take().or_else(|| common::take_gpu_frame(&output));
            f.is_some()
        });
        frame.into_inner().unwrap_or_else(|| panic!("{file:?}: a frame"))
    }

    /// (stage 18) Opus, Vorbis, FLAC and MPEG audio (Layers II and III) decoded by KompozR's sound decoders inside
    /// GStreamer's pipeline (PREFER) from every container that carries them: ready at the file's length, the sound
    /// track playable, heard (the output's level of the tone), a seek, the end reached on the clock. Then the mode:
    /// ON takes KompozR's for Opus (GStreamer's ranked out in `main`) and leaves Vorbis to GStreamer's own; OFF leaves
    /// Opus undecoded (its track not playable). Files made with the local FFmpeg (each skipped without its encoder).
    pub fn kompoz_sound_decoders_play_and_seek(dir: &Path) {
        let dir = dir.join("sound");
        let _ = std::fs::create_dir_all(&dir);
        let tone = "sine=f=440:d=2:r=48000";
        let cases: [(&str, &[&str]); 12] = [
            ("opus.opus", &["-c:a", "libopus"]),
            ("opus.webm", &["-c:a", "libopus"]),
            ("opus.mp4", &["-c:a", "libopus"]),
            ("vorbis.ogg", &["-c:a", "libvorbis"]),
            ("vorbis.webm", &["-c:a", "libvorbis"]),
            ("flac.flac", &["-c:a", "flac"]),
            ("flac.oga", &["-c:a", "flac"]),
            ("flac.mka", &["-c:a", "flac"]),
            ("flac.mp4", &["-c:a", "flac"]),
            ("mp3.mp3", &["-c:a", "libmp3lame"]),
            ("mp3.mka", &["-c:a", "libmp3lame"]),
            ("mp2.mp2", &["-c:a", "mp2"]),
        ];
        let play = |mode, file: &Path| {
            let before = kompoz_sound_decoders_opened();
            let t = common::Player::new(engine(mode));
            t.open(&file.display().to_string(), PAUSE);
            let done = t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some());
            let sound = t.player.tracks().into_iter().find(|t| t.r#type == TrackType::AUDIO);
            (done, sound.is_some_and(|s| s.playable), kompoz_sound_decoders_opened() > before, t)
        };
        for (name, args) in cases {
            let file = dir.join(name);
            if !ffmpeg_made(&file, tone, args) {
                println!("{name}: not made (no encoder): left out");
                continue;
            }
            let (done, playable, ours, t) = play(ExtensionRendererMode::PREFER, &file);
            let p = &t.player;
            assert!(done, "{name}: opens");
            assert_eq!(p.error(), None, "{name}");
            assert!(ours && playable, "{name}: KompozR's decoder decodes it ({ours}), its track playable ({playable})");
            assert!((1_900..=2_150).contains(&p.duration_ms()), "{name}: {} ms", p.duration_ms());
            p.play();
            let heard = t.until(Duration::from_secs(3), |p| p.output_level_db().is_some_and(|l| l > -40.0));
            assert!(heard, "{name}: the tone heard ({:?})", p.output_level_db());
            p.seek_to_millis(1_500);
            let ended = Rc::new(Cell::new(false));
            let e = ended.clone();
            p.set_on_playback_ended(Some(Rc::new(move || e.set(true))));
            assert!(t.until(Duration::from_secs(5), |_| ended.get()), "{name}: ends after a seek to 1.5 s");
            assert_eq!(p.error(), None, "{name}");
        }
        let opus = dir.join("opus.opus");
        if opus.is_file() {
            let (done, playable, ours, _t) = play(ExtensionRendererMode::ON, &opus);
            assert!(done && playable && ours, "ON, no other Opus decoder: ours ({playable}, {ours})");
            let (_, playable, ours, _t) = play(ExtensionRendererMode::OFF, &opus);
            assert!(!playable && !ours, "OFF: none ({playable}, {ours})");
        }
        let vorbis = dir.join("vorbis.ogg");
        if vorbis.is_file() {
            let (done, playable, ours, _t) = play(ExtensionRendererMode::ON, &vorbis);
            assert!(done && playable && !ours, "ON with GStreamer's Vorbis decoder: its own ({ours})");
        }
    }

    /// FFmpeg makes `file` (once) from a lavfi source and these arguments; false where it can't.
    fn ffmpeg_made(file: &Path, source: &str, args: &[&str]) -> bool {
        file.is_file()
            || std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", source])
                .args(args)
                .arg(file)
                .status()
                .is_ok_and(|s| s.success())
    }

    /// (stage 21) A gapless playlist on GStreamer: a sweep cut into three files at samples no codec's frame lines up
    /// with, each encoded by FFmpeg (LAME's header in the MP3s, an edit list in the MP4s, Ogg's pre-skip and last
    /// granule), queued in one playbin3 and played into a file of raw samples: lossless ones give each item's own
    /// samples, one after the other, nothing between them; lossy ones are GStreamer's own trimming (Vorbis and AAC
    /// within a sample of each item's length; MP3's LAME header not read by mpegaudioparse, so its delay and padding
    /// are heard: see docs/limits.md). The lossy counts are checked against what GStreamer does.
    pub fn a_gapless_playlist_plays_back_to_back(dir: &Path) {
        let sweep = "aevalsrc=0.4*sin(2*PI*(200+150*t)*t):s=44100:d=3";
        let cuts = [0u64, 37_777, 89_011, 132_300];
        let decode = |file: &Path| -> Option<Vec<f32>> {
            let out = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-i"])
                .arg(file)
                .args(["-f", "f32le", "-ac", "1", "-"])
                .output()
                .ok()?;
            out.status.success().then(|| out.stdout.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect())
        };
        let mut failures = Vec::new();
        for (extension, args, lossless) in [
            ("flac", &["-c:a", "flac"][..], true),
            ("wav", &["-c:a", "pcm_s16le"][..], true),
            ("mp3", &["-c:a", "libmp3lame", "-b:a", "192k"][..], false),
            ("ogg", &["-c:a", "libvorbis", "-q:a", "6"][..], false),
            ("m4a", &["-c:a", "aac", "-b:a", "192k"][..], false),
        ] {
            let parts: Vec<PathBuf> = (0..3).map(|i| dir.join(format!("gapless-{i}.{extension}"))).collect();
            let made = parts.iter().enumerate().all(|(i, part)| {
                let trim = format!("atrim=start_sample={}:end_sample={},asetpts=PTS-STARTPTS", cuts[i], cuts[i + 1]);
                let mut all = vec!["-af", trim.as_str()];
                all.extend_from_slice(args);
                ffmpeg_made(part, sweep, &all)
            });
            let Some(decoded) = made.then(|| parts.iter().map(|p| decode(p)).collect::<Option<Vec<_>>>()).flatten()
            else {
                eprintln!("  ({extension}: no ffmpeg or its encoder here; skipped)");
                continue;
            };
            let heard = dir.join(format!("gapless-heard-{extension}.f32"));
            let _ = std::fs::remove_file(&heard);
            let sink = format!(
                "audioconvert ! audio/x-raw,format=F32LE,channels=1 ! filesink append=true location={}",
                heard.display()
            );
            let t = common::Player::new(Rc::new(GstEngine::new(true, Some(&sink))) as Rc<dyn PlaybackEngine>);
            let p = &t.player;
            let items = parts.iter().map(|f| MediaItem::new(f.display().to_string())).collect::<Vec<_>>();
            let changed = Rc::new(Cell::new(0));
            let c = changed.clone();
            p.set_on_item_changed(Some(Rc::new(move |_| c.set(c.get() + 1))));
            let ended = Rc::new(Cell::new(false));
            let e = ended.clone();
            p.set_on_playback_ended(Some(Rc::new(move || e.set(true))));
            kompoz_runtime::named_args!(p.set_playlist(
                items,
                start_index = 0,
                initializeplayer_state = InitialPlayerState::PLAY
            ));
            assert!(t.until(Duration::from_secs(30), |p| ended.get() || p.error().is_some()), "{extension}: the end");
            assert_eq!(p.error(), None, "{extension}");
            p.dispose();
            t.wait(Duration::from_millis(300));
            // (the samples written, raw floats)
            let bytes = std::fs::read(&heard).unwrap_or_default();
            let samples: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect();
            let whole: Vec<f32> = decoded.concat();
            let n = samples.len();
            let diff = samples.iter().zip(&whole).map(|(a, b)| (a - b).abs()).fold(0f32, f32::max);
            let corr = {
                let (mut ab, mut aa, mut bb) = (0f64, 0f64, 0f64);
                for (x, y) in samples.iter().zip(&whole) {
                    ab += f64::from(*x) * f64::from(*y);
                    aa += f64::from(*x).powi(2);
                    bb += f64::from(*y).powi(2);
                }
                ab / (aa * bb).sqrt().max(1e-30)
            };
            eprintln!(
                "  {extension}: {n} samples (the items' {}), {} item changes, max difference {diff:.2e}, correlation \
                 {corr:.6}",
                whole.len(),
                changed.get()
            );
            // (each item's frames whole: at most its last frame's padding and its codec's delay more than its sound)
            let source = 132_300usize;
            let ok = changed.get() == 2
                && if lossless { n == whole.len() && diff < 1e-6 } else { n >= source && n <= source + 3 * 2 * 1152 };
            if !ok {
                failures.push(format!(
                    "{extension}: {n} of {} samples, {} changes, {diff}, {corr}",
                    whole.len(),
                    changed.get()
                ));
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// `pactl` on the test's own sound server; its output.
    fn pactl(args: &[&str]) -> String {
        let out = std::process::Command::new("pactl").args(args).output().expect("pactl");
        assert!(out.status.success(), "pactl {args:?}: {}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    }

    /// The sink the test's one playing stream plays to.
    fn sink_of_stream() -> Option<String> {
        let inputs = pactl(&["list", "short", "sink-inputs"]);
        let index = inputs.lines().next()?.split_whitespace().nth(1)?.to_string();
        pactl(&["list", "short", "sinks"])
            .lines()
            .find(|l| l.split_whitespace().next() == Some(index.as_str()))
            .and_then(|l| l.split_whitespace().nth(1).map(str::to_string))
    }

    /// (stage 21) A gapless playlist on the output device chosen: GStreamer's own pulsesink (no sink given) plays the
    /// first item and the next ones playbin3 goes on into on the device preferred, and a device chosen mid-playlist
    /// moves the stream, the next item still joined. Only against a sound server of the test's own
    /// (`KOMPOZ_PRIVATE_PULSE=1`: a private PipeWire and its pulse server, whose null sinks the test makes and takes
    /// away) — never the desktop's.
    pub fn a_gapless_playlist_plays_on_the_chosen_device(dir: &Path) {
        if std::env::var_os("KOMPOZ_PRIVATE_PULSE").is_none_or(|v| v != "1") {
            println!("  (no sound server of the test's own (KOMPOZ_PRIVATE_PULSE=1): left out)");
            return;
        }
        kompoz_audio::set_audio_devices_backend(kompoz_audio::device::platform_audio_devices());
        let module = |name: &str| {
            pactl(&[
                "load-module",
                "module-null-sink",
                &format!("sink_name={name}"),
                &format!("sink_properties=device.description={name}"),
            ])
        };
        let modules = [module("kompoz_gapless_a"), module("kompoz_gapless_b")];
        pactl(&["set-default-sink", "kompoz_gapless_a"]);
        let devices = kompoz_audio::AudioManager::default();
        let find = |address: &str| {
            let start = Instant::now();
            loop {
                let list = devices.get_devices(kompoz_audio::AudioManager::GET_DEVICES_OUTPUTS);
                if let Some(d) = list.into_iter().find(|d| d.address() == address) {
                    return d;
                }
                assert!(start.elapsed() < Duration::from_secs(5), "{address} listed");
                std::thread::sleep(Duration::from_millis(20));
            }
        };
        let (a, b) = (find("kompoz_gapless_a"), find("kompoz_gapless_b"));
        // (three items of 1.2 s of a quiet tone, 44.1 kHz WAV)
        let parts: Vec<PathBuf> = (0..3)
            .map(|i| {
                let path = dir.join(format!("routed-{i}.wav"));
                let samples: Vec<i16> =
                    (0..52_920).map(|n| ((n as f32 * (0.02 + i as f32 * 0.01)).sin() * 300.0) as i16).collect();
                let data = (samples.len() * 2) as u32;
                let mut bytes = Vec::new();
                bytes.extend_from_slice(b"RIFF");
                bytes.extend_from_slice(&(36 + data).to_le_bytes());
                bytes.extend_from_slice(b"WAVEfmt ");
                for v in [16u32, 1 | (1 << 16), 44_100, 88_200, 2 | (16 << 16)] {
                    bytes.extend_from_slice(&v.to_le_bytes());
                }
                bytes.extend_from_slice(b"data");
                bytes.extend_from_slice(&data.to_le_bytes());
                samples.iter().for_each(|s| bytes.extend_from_slice(&s.to_le_bytes()));
                std::fs::write(&path, bytes).unwrap();
                path
            })
            .collect();
        let t = common::Player::new(Rc::new(GstEngine::new(true, None)) as Rc<dyn PlaybackEngine>);
        let p = &t.player;
        let changed = Rc::new(Cell::new(0));
        let c = changed.clone();
        p.set_on_item_changed(Some(Rc::new(move |_| c.set(c.get() + 1))));
        let ended = Rc::new(Cell::new(false));
        let e = ended.clone();
        p.set_on_playback_ended(Some(Rc::new(move || e.set(true))));
        p.set_preferred_audio_device(Some(b.clone()));
        let items = parts.iter().map(|f| MediaItem::new(f.display().to_string())).collect::<Vec<_>>();
        kompoz_runtime::named_args!(p.set_playlist(items, start_index = 0, initializeplayer_state = PLAY));
        let on = |sink: &str| sink_of_stream().as_deref() == Some(sink);
        assert!(t.until(Duration::from_secs(10), |p| p.is_playing() && on("kompoz_gapless_b")), "the first item on b");
        assert!(p.is_audio_device_routed());
        assert!(t.until(Duration::from_secs(10), |_| changed.get() >= 1), "the second item");
        // (asked of the server as it plays: the stream listed again, as it goes on into the next item)
        let still = |sink: &str| t.until(Duration::from_secs(3), |_| on(sink));
        assert!(still("kompoz_gapless_b"), "the item joined plays on the device chosen: {:?}", sink_of_stream());
        // (another device chosen while the second plays: the stream moves, the third still joins it)
        p.set_preferred_audio_device(Some(a.clone()));
        assert!(t.until(Duration::from_secs(5), |_| on("kompoz_gapless_a")), "moved to a: {:?}", sink_of_stream());
        assert!(t.until(Duration::from_secs(10), |_| changed.get() >= 2), "the third item");
        assert!(still("kompoz_gapless_a"), "the third item on a: {:?}", sink_of_stream());
        assert!(t.until(Duration::from_secs(10), |p| ended.get() || p.error().is_some()), "the end");
        assert_eq!(p.error(), None);
        assert_eq!(changed.get(), 2, "both joins told");
        p.dispose();
        t.wait(Duration::from_millis(200));
        for m in modules {
            pactl(&["unload-module", &m]);
        }
    }

    /// (stage 18) KompozR's decoders' frames are shown in their own colours where GStreamer has no name for them
    /// (its colorimetry: unknown): YCgCo, ICtCp, SMPTE ST 2085, the chromaticity-derived matrices, SMPTE 240M with
    /// film primaries and BT.1361's curve — their colours carried beside the buffers in KompozR's meta. A lossless
    /// YCgCo picture's codes come back as H.273's equations make them R'G'B'.
    pub fn kompoz_decoders_frames_keep_their_own_colours(dir: &Path) {
        use kompoz_media_engine::{ColorPrimaries as P, ColorTransfer as T, SdrCurve, YCbCrMatrix as M};
        let dir = dir.join("colours");
        let _ = std::fs::create_dir_all(&dir);
        start_gpu_quietly();
        let cases: [(&str, &str, &str, M, P, T); 6] = [
            ("ycgco", "yuv444p", "colorspace=ycgco:color_primaries=bt709:color_trc=bt709", M::YCgCo, P::Bt709, T::Sdr),
            (
                "ictcp",
                "yuv420p10le",
                "colorspace=ictcp:color_primaries=bt2020:color_trc=smpte2084",
                M::ICtCp,
                P::Bt2020,
                T::Pq,
            ),
            (
                "st2085",
                "yuv420p10le",
                "colorspace=smpte2085:color_primaries=bt2020:color_trc=smpte2084",
                M::St2085,
                P::Bt2020,
                T::Pq,
            ),
            (
                "derived",
                "yuv420p",
                "colorspace=chroma-derived-nc:color_primaries=film:color_trc=bt709",
                M::ChromaticityDerived,
                P::Film,
                T::Sdr,
            ),
            (
                "derived-cl",
                "yuv420p",
                "colorspace=chroma-derived-c:color_primaries=film:color_trc=bt709",
                M::ChromaticityDerivedConstant,
                P::Film,
                T::Sdr,
            ),
            (
                "240m-film-1361",
                "yuv420p",
                "colorspace=smpte240m:color_primaries=film:color_trc=bt1361e",
                M::Smpte240,
                P::Film,
                T::Curve(SdrCurve::Bt1361),
            ),
        ];
        for (name, pix, tags, matrix, primaries, transfer) in cases {
            let file = dir.join(format!("{name}.mkv"));
            let source = format!(
                "nullsrc=s=64x48:r=10:d=0.5,format={pix},geq=lum='126*{s}':cb='150*{s}':cr='100*{s}',setparams={tags}:range=tv",
                s = if pix.contains("10le") { 4 } else { 1 }
            );
            let made = ffmpeg_made(
                &file,
                &source,
                &["-c:v", "libaom-av1", "-cpu-used", "8", "-aom-params", "lossless=1", "-pix_fmt", pix],
            );
            if !made {
                println!("  (FFmpeg couldn't make {name}: left out)");
                continue;
            }
            let frame = first_frame(&file, ExtensionRendererMode::PREFER);
            let c = frame.color;
            println!("  {name}: {:?} {:?} {:?}", c.matrix, c.primaries, c.transfer);
            assert_eq!((c.matrix, c.primaries, c.transfer), (matrix, primaries, transfer), "{name}: {c:?}");
            if name == "ycgco" {
                // (H.273, limited range: Y' 126, Cg 150, Co 100 → R'G'B' (0.274, 0.603, 0.530))
                let (_, _, rgba) = common::picture_of(&frame).expect("the picture");
                let px = &rgba[(24 * 64 + 32) * 4..][..3];
                let want = [0.27397f32, 0.60274, 0.52968].map(|v| (v * 255.0).round() as i32);
                for i in 0..3 {
                    assert!((px[i] as i32 - want[i]).abs() <= 2, "ycgco: {px:?}, want {want:?}");
                }
            }
        }
    }

    /// An IVF file's frames: its header and each frame's data.
    fn ivf_frames(file: &Path) -> (Vec<u8>, Vec<Vec<u8>>) {
        let bytes = std::fs::read(file).expect("the IVF file");
        let mut frames = Vec::new();
        let mut at = 32;
        while at + 12 <= bytes.len() {
            let size = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
            frames.push(bytes[at + 12..at + 12 + size].to_vec());
            at += 12 + size;
        }
        (bytes[..32].to_vec(), frames)
    }

    /// (stage 18) The dynamic HDR metadata of KompozR's decoders' frames reaches the renderer through GStreamer: an
    /// AV1 stream whose temporal units carry HDR10+ T.35 messages (frames 0-4 maxscl 800 cd/m², 5-9 400), tagged
    /// SDR (so the container's own HDR10+ index, which only PQ frames take, can't be what gives it).
    pub fn dynamic_metadata_reaches_kompoz_decoders_frames(dir: &Path) {
        use kompoz_video::dynamic::craft::hdr10plus_payload;
        let ivf = dir.join("av1-plain.ivf");
        if !ffmpeg_made(&ivf, "testsrc2=s=64x48:r=10:d=1", &["-c:v", "libaom-av1", "-cpu-used", "8", "-g", "5"]) {
            println!("  (FFmpeg couldn't make an AV1 stream: left out)");
            return;
        }
        let (header, frames) = ivf_frames(&ivf);
        let mut crafted = header;
        for (i, tu) in frames.iter().enumerate() {
            let t35 = hdr10plus_payload(if i < 5 { [8000, 6000, 4000] } else { [4000, 3000, 2000] });
            // (a metadata OBU of type 4 after the temporal delimiter, its trailing bits)
            let mut obu = vec![(5 << 3) | 2, (t35.len() + 2) as u8, 4];
            obu.extend_from_slice(&t35);
            obu.push(0x80);
            let unit = [&tu[..2], &obu[..], &tu[2..]].concat();
            crafted.extend((unit.len() as u32).to_le_bytes());
            crafted.extend((i as u64).to_le_bytes());
            crafted.extend(unit);
        }
        let crafted_ivf = dir.join("av1-hdr10plus.ivf");
        std::fs::write(&crafted_ivf, crafted).unwrap();
        let file = dir.join("av1-hdr10plus.mkv");
        let made = std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y", "-i"])
            .arg(&crafted_ivf)
            .args(["-c", "copy"])
            .arg(&file)
            .status()
            .is_ok_and(|s| s.success());
        assert!(made, "FFmpeg remuxes the crafted stream");
        let t = common::Player::new(engine(ExtensionRendererMode::PREFER));
        let p = &t.player;
        t.open(&file.display().to_string(), PAUSE);
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
        assert_eq!(p.error(), None);
        let output = p.video_output().expect("a video output");
        let peak = |f: &GpuVideoFrame| f.dynamic_hdr.map(|d| d.scene_peak_nits);
        let first = common::next_gpu_frame(&t, &output, Duration::from_secs(5), |_| true).expect("a frame");
        assert_eq!(peak(&first), Some(800.0), "the first scene's peak: {:?}", first.dynamic_hdr);
        assert_eq!(first.color.transfer, ColorTransfer::Sdr);
        p.seek_to_millis(700);
        let later = common::next_gpu_frame(&t, &output, Duration::from_secs(5), |f| peak(f) == Some(400.0));
        assert!(later.is_some(), "the second scene's peak after a seek");
    }

    /// (stage 18) VP9's HDR10+ in WebM's BlockAdditional (frames 0-4 maxscl 800 cd/m², 5-9 400, frame 3 none), which
    /// matroskademux drops, reaches each frame of KompozR's decoder from KompozR's container index of the file: SDR
    /// frames too, and frame 3 without (not the one before's).
    pub fn webm_hdr10_plus_reaches_each_frame_beside_matroskademux(dir: &Path) {
        use kompoz_video::dynamic::craft::hdr10plus_payload;
        let ivf = dir.join("vp9-plain.ivf");
        if !ffmpeg_made(&ivf, "testsrc2=s=64x48:r=10:d=1", &["-c:v", "libvpx-vp9", "-g", "5", "-deadline", "realtime"])
        {
            println!("  (FFmpeg couldn't make a VP9 stream: left out)");
            return;
        }
        let (_, frames) = ivf_frames(&ivf);
        let ebml = |id: u32, body: &[u8]| {
            let mut out: Vec<u8> = id.to_be_bytes().into_iter().skip_while(|&b| b == 0).collect();
            out.push(0x01);
            out.extend(&(body.len() as u64).to_be_bytes()[1..]);
            out.extend_from_slice(body);
            out
        };
        let mut cluster = ebml(0xE7, &[0]);
        for (i, frame) in frames.iter().enumerate() {
            let mut block = vec![0x81];
            block.extend((i as i16 * 100).to_be_bytes());
            block.push(0);
            block.extend_from_slice(frame);
            let mut group = ebml(0xA1, &block);
            if i % 5 != 0 {
                group.extend(ebml(0xFB, &[0x9C]));
            }
            if i != 3 {
                let t35 = hdr10plus_payload(if i < 5 { [8000, 6000, 4000] } else { [4000, 3000, 2000] });
                group.extend(ebml(0x75A1, &ebml(0xA6, &[ebml(0xEE, &[4]), ebml(0xA5, &t35)].concat())));
            }
            cluster.extend(ebml(0xA0, &group));
        }
        let video = ebml(0xE0, &[ebml(0xB0, &[64]), ebml(0xBA, &[48])].concat());
        let entry = [ebml(0xD7, &[1]), ebml(0x73C5, &[1]), ebml(0x83, &[1]), ebml(0x86, b"V_VP9"), video].concat();
        let info = [ebml(0x2A_D7B1, &1_000_000u32.to_be_bytes()), ebml(0x4489, &1000f64.to_be_bytes())].concat();
        let segment =
            [ebml(0x1549_A966, &info), ebml(0x1654_AE6B, &ebml(0xAE, &entry)), ebml(0x1F43_B675, &cluster)].concat();
        let header =
            [ebml(0x4286, &[1]), ebml(0x42F7, &[1]), ebml(0x4282, b"webm"), ebml(0x4287, &[4]), ebml(0x4285, &[2])]
                .concat();
        let file = dir.join("vp9-hdr10plus.webm");
        std::fs::write(&file, [ebml(0x1A45_DFA3, &header), ebml(0x1853_8067, &segment)].concat()).unwrap();
        let t = common::Player::new(engine(ExtensionRendererMode::PREFER));
        let p = &t.player;
        t.open(&file.display().to_string(), PAUSE);
        assert!(t.until(Duration::from_secs(20), |p| p.has_media() || p.error().is_some()), "opens");
        assert_eq!(p.error(), None);
        let output = p.video_output().expect("a video output");
        let peak = |f: &GpuVideoFrame| f.dynamic_hdr.map(|d| d.scene_peak_nits);
        let first = common::next_gpu_frame(&t, &output, Duration::from_secs(5), |_| true).expect("a frame");
        assert_eq!(peak(&first), Some(800.0), "the first frame's: {:?}", first.dynamic_hdr);
        assert_eq!(first.color.transfer, ColorTransfer::Sdr);
        p.seek_to_millis(300);
        let none = common::next_gpu_frame(&t, &output, Duration::from_secs(5), |f| peak(f).is_none());
        assert!(none.is_some(), "frame 3 has none");
        p.seek_to_millis(700);
        let later = common::next_gpu_frame(&t, &output, Duration::from_secs(5), |f| peak(f) == Some(400.0));
        assert!(later.is_some(), "the second scene's peak after a seek");
    }

    /// The GPU for pictures read back (none: frames in memory are read on the CPU anyway).
    fn start_gpu_quietly() {
        let _ = common::start_gpu();
    }

    pub fn released_sessions_stop_at_once(clip: &Path) {
        // (many opens in a row: each previous session released as the next opens, and the last disposed of)
        let t = Player::new();
        for _ in 0..5 {
            t.open(&clip.display().to_string(), PLAY);
            t.wait(Duration::from_millis(60));
        }
        assert!(t.until(Duration::from_secs(10), |p| p.has_media() && p.is_playing()), "the last plays");
        let started = Instant::now();
        t.player.dispose();
        t.dispatcher.run_ready();
        assert!(started.elapsed() < Duration::from_secs(3), "released in {:?}", started.elapsed());
    }
}

fn main() {
    #[cfg(target_os = "linux")]
    {
        kompoz_runtime::set_ui_thread();
        // (stage 18) No DTS decoder, as on most phones: GStreamer reads this as it starts, before anything else runs
        let ranks = std::env::var("GST_PLUGIN_FEATURE_RANK").unwrap_or_default();
        // (stage 18) Nor a Theora one (the_mode_chooses_the_decoder: KompozR's in its place)
        // (stage 18) Nor an Opus one (kompoz_sound_decoders_play_and_seek: KompozR's in its place)
        let ranks = [
            ranks.as_str(),
            "dtsdec:NONE,avdec_dca:NONE,theoradec:NONE,avdec_theora:NONE,opusdec:NONE,avdec_opus:NONE",
        ]
        .into_iter()
        .filter(|r| !r.is_empty());
        // SAFETY: the process's only thread yet.
        unsafe { std::env::set_var("GST_PLUGIN_FEATURE_RANK", ranks.collect::<Vec<_>>().join(",")) };
        let required = std::env::var("KOMPOZ_GSTREAMER_REQUIRED").is_ok_and(|v| v == "1");
        let skip = |why: &str| {
            if required {
                eprintln!("GStreamer is required (KOMPOZ_GSTREAMER_REQUIRED=1): {why}");
                std::process::exit(1);
            }
            println!("skipped: {why}");
        };
        if !kompoz_media::linux::player::gstreamer_available() {
            return skip("no GStreamer with playbin3");
        }
        let Some((clip, short)) = linux::fixtures() else {
            return skip("gst-launch-1.0 couldn't make the fixtures (gst-plugins-base and -good: vp8enc, vorbisenc)");
        };
        let dir = clip.parent().unwrap().to_path_buf();
        // (stage 17 V6a) The formats, and libcurl for the manifests read again and the downloads.
        common::register_streaming_formats();
        kompoz_media_engine::http::set_media_http(Some(std::sync::Arc::new(kompoz_media::downloads::PlatformHttp)));
        let stream_expect = || common::streams::StreamExpect {
            engine: "GStreamer",
            manifests: vec!["hls-master.m3u8", "hls-ts.m3u8", "dash.mpd", "dash-sidx.mpd", "smooth.ism/Manifest"],
            variants: true,
            dash_events: true,
            text: true,
            variants_cap: false,
        };
        use common::streams;
        // (the sound into a fake sink that keeps time, as a device would)
        let fake_sound = || {
            std::rc::Rc::new(kompoz_media::linux::player::GstEngine::new(false, Some("fakeaudiosink")))
                as std::rc::Rc<dyn kompoz_media_engine::engine::PlaybackEngine>
        };
        let dts = linux::dts_fixtures(&dir);
        let formats_dir = dir.clone();
        let tests: Vec<(&str, Box<dyn Fn()>)> = vec![
            // (stage 18) KompozR's decoders inside GStreamer's pipeline.
            ("kompoz_decoders_play_and_seek", Box::new(linux::kompoz_decoders_play_and_seek)),
            ("the_mode_chooses_the_decoder", Box::new(linux::the_mode_chooses_the_decoder)),
            (
                "kompoz_sound_decoders_play_and_seek",
                Box::new({
                    let dir = dir.clone();
                    move || linux::kompoz_sound_decoders_play_and_seek(&dir)
                }),
            ),
            (
                "a_gapless_playlist_plays_back_to_back",
                Box::new({
                    let dir = dir.clone();
                    move || linux::a_gapless_playlist_plays_back_to_back(&dir)
                }),
            ),
            (
                "a_gapless_playlist_plays_on_the_chosen_device",
                Box::new({
                    let dir = dir.clone();
                    move || linux::a_gapless_playlist_plays_on_the_chosen_device(&dir)
                }),
            ),
            (
                "planar_formats_come_to_the_gpu_as_decoded",
                Box::new(move || linux::planar_formats_come_to_the_gpu_as_decoded(&formats_dir)),
            ),
            (
                "kompoz_decoders_frames_keep_their_own_colours",
                Box::new({
                    let dir = dir.clone();
                    move || linux::kompoz_decoders_frames_keep_their_own_colours(&dir)
                }),
            ),
            (
                "webm_hdr10_plus_reaches_each_frame_beside_matroskademux",
                Box::new({
                    let dir = dir.clone();
                    move || linux::webm_hdr10_plus_reaches_each_frame_beside_matroskademux(&dir)
                }),
            ),
            (
                "dynamic_metadata_reaches_kompoz_decoders_frames",
                Box::new({
                    let dir = dir.clone();
                    move || linux::dynamic_metadata_reaches_kompoz_decoders_frames(&dir)
                }),
            ),
            (
                "hdr10_metadata_reaches_kompoz_decoders_frames",
                Box::new({
                    let dir = dir.clone();
                    move || linux::hdr10_metadata_reaches_kompoz_decoders_frames(&dir)
                }),
            ),
            (
                "hdr_media_comes_to_the_gpu_from_kompoz_decoders",
                Box::new(move || {
                    common::hdr_media_comes_to_the_gpu_as_decoded(
                        linux::engine(kompoz_media_engine::ExtensionRendererMode::PREFER),
                        &common::HdrExpect {
                            clips: vec!["vp9-hdr10.webm", "av1-hdr10.mkv"],
                            buffer: |frame| matches!(frame.buffer, kompoz_media_engine::VideoBuffer::Planes { .. }),
                            engine: "GStreamer with KompozR's decoders",
                        },
                    )
                }),
            ),
            (
                "sound_no_decoder_takes",
                Box::new(move || match &dts {
                    Some((sound, film)) => linux::sound_no_decoder_takes(sound, film),
                    None => println!("  (no avenc_dca to make the DTS fixtures: left out)"),
                }),
            ),
            (
                "a_media_plays_seeks_and_shows_its_tracks",
                Box::new({
                    let clip = clip.clone();
                    move || linux::a_media_plays_seeks_and_shows_its_tracks(&clip)
                }),
            ),
            (
                "a_playlist_goes_on_to_its_next_item",
                Box::new({
                    let (clip, short) = (clip.clone(), short.clone());
                    move || linux::a_playlist_goes_on_to_its_next_item(&clip, &short)
                }),
            ),
            (
                "errors_fall_in_their_kinds",
                Box::new({
                    let dir = dir.clone();
                    move || linux::errors_fall_in_their_kinds(&dir)
                }),
            ),
            (
                "headers_go_with_http_requests",
                Box::new({
                    let clip = clip.clone();
                    move || linux::headers_go_with_http_requests(&clip)
                }),
            ),
            (
                "a_thumbnail_is_the_frame_at_its_time",
                Box::new({
                    let clip = clip.clone();
                    move || linux::a_thumbnail_is_the_frame_at_its_time(&clip)
                }),
            ),
            (
                "a_media_is_probed_without_playing_it",
                Box::new({
                    let dir = dir.clone();
                    move || {
                        common::a_media_is_probed_without_playing_it(
                            fake_sound(),
                            &dir,
                            &common::ProbeExpect { engine: "GStreamer", ts: true, sound_alone: true },
                        )
                    }
                }),
            ),
            ("released_sessions_stop_at_once", Box::new(move || linux::released_sessions_stop_at_once(&clip))),
            // (stage 20) The player's tap, what a spectrum analyses: the sound heard at the heard clock
            (
                "the_audio_tap_holds_the_sound_heard",
                Box::new({
                    let dir = dir.clone();
                    move || common::the_audio_tap_holds_the_sound_heard(fake_sound(), &dir)
                }),
            ),
            (
                "audio_effects_change_the_sound_and_its_level",
                Box::new({
                    let dir = dir.clone();
                    move || common::audio_effects_change_the_sound_and_its_level(fake_sound(), &dir)
                }),
            ),
            ("silences_are_skipped", Box::new(move || common::silences_are_skipped(fake_sound(), &dir))),
            // (stage 17 V7) The stream's orientation tag turns its frames on the GPU (no videoflip any more).
            ("a_turned_picture_shows_upright", Box::new(move || common::a_turned_picture_shows_upright(fake_sound()))),
            // (stage 17 V9) Log, Dolby Vision and HDR10+ as the container says (GStreamer has no Dolby Vision
            // decoder: 8.1 as its HDR10 base, 5 refused).
            (
                "advanced_colour_comes_from_the_container",
                Box::new(move || {
                    common::advanced_colour_comes_from_the_container(
                        fake_sound(),
                        &common::AdvancedExpect { engine: "GStreamer", dolby_vision_decoder: false, matroska: true },
                    )
                }),
            ),
            // (stage 17 V7) HDR media to the GPU: a VA-API decoder's dmabufs where the renderer's GPU is the
            // decoder's, else the software decoders' planes in memory; never RGBA.
            (
                "hdr_media_comes_to_the_gpu_as_decoded",
                Box::new(move || {
                    common::hdr_media_comes_to_the_gpu_as_decoded(
                        fake_sound(),
                        &common::HdrExpect {
                            clips: vec!["hdr10.mp4", "hlg.mp4", "vp9-hdr10.webm", "av1-hdr10.mkv"],
                            buffer: |frame| match frame.buffer {
                                kompoz_media_engine::VideoBuffer::DmaBuf { .. } => true,
                                // (Frames in memory: where VA-API isn't on the renderer's GPU, or can't decode it.)
                                kompoz_media_engine::VideoBuffer::Planes { .. } => {
                                    let imports = kompoz_video::video_imports();
                                    println!("  (in memory: the renderer's GPU {:?})", imports.drm_render_node);
                                    true
                                }
                                _ => false,
                            },
                            engine: "GStreamer",
                        },
                    )
                }),
            ),
            // (stage 17 V6a) Adaptive streams (the fixtures of tests/media/streams/, served by the test): GStreamer's
            // demuxers play them; the variants, events and live window are KompozR's; the downloads stored and played
            // offline.
            ("adaptive_streams_play", Box::new(move || streams::adaptive_streams_play(fake_sound(), &stream_expect()))),
            (
                "a_failed_request_is_made_again",
                Box::new(move || streams::a_failed_request_is_made_again(fake_sound(), &stream_expect())),
            ),
            // (stage 17 V6d) Pictures' shapes: an anamorphic clip, and variants of three shapes chosen and adapted.
            (
                "an_anamorphic_picture_is_shown_as_wide_as_its_pixels_say",
                Box::new(move || common::an_anamorphic_picture_is_shown_as_wide_as_its_pixels_say(fake_sound())),
            ),
            (
                "hls_variants_show_at_their_own_shapes",
                Box::new(move || {
                    streams::every_variant_shows_at_its_own_shape(fake_sound(), &stream_expect(), "ar.m3u8")
                }),
            ),
            (
                "dash_variants_show_at_their_own_shapes",
                Box::new(move || {
                    streams::every_variant_shows_at_its_own_shape(fake_sound(), &stream_expect(), "ar.mpd")
                }),
            ),
            (
                "hls_adaptation_keeps_each_variants_shape",
                Box::new(move || {
                    streams::adaptation_keeps_each_variants_shape(fake_sound(), &stream_expect(), "ar.m3u8")
                }),
            ),
            (
                "dash_adaptation_keeps_each_variants_shape",
                Box::new(move || {
                    streams::adaptation_keeps_each_variants_shape(fake_sound(), &stream_expect(), "ar.mpd")
                }),
            ),
            (
                "players_of_other_servers_dont_wait_for_each_other",
                Box::new(move || {
                    streams::players_of_other_servers_dont_wait_for_each_other(fake_sound(), &stream_expect())
                }),
            ),
            (
                "hls_variants_are_video_tracks",
                Box::new(move || streams::variants_are_video_tracks(fake_sound(), &stream_expect(), "hls-master.m3u8")),
            ),
            (
                "dash_variants_are_video_tracks",
                Box::new(move || streams::variants_are_video_tracks(fake_sound(), &stream_expect(), "dash.mpd")),
            ),
            (
                "hls_subtitles_show",
                Box::new(move || streams::stream_subtitles_show(fake_sound(), &stream_expect(), "hls-master.m3u8")),
            ),
            ("dash_events_arrive", Box::new(move || streams::dash_events_arrive(fake_sound(), &stream_expect()))),
            (
                "a_live_stream_has_a_window",
                Box::new(move || streams::a_live_stream_has_a_window(fake_sound(), &stream_expect())),
            ),
            (
                "downloads_store_and_play_offline",
                Box::new(move || {
                    streams::downloads_store_and_play_offline(
                        fake_sound(),
                        &|root| std::sync::Arc::new(kompoz_media_engine::offline::FileDownloads::new(root)),
                        &["hls-master.m3u8", "dash.mpd", "smooth.ism/Manifest"],
                        "dash-sidx.mp4",
                    )
                }),
            ),
        ];
        let mut run = kompoz_test_runner::Runner::new().start();
        for (name, test) in &tests {
            run.test(name, test);
        }
        run.finish().exit_if_failed();
    }
    #[cfg(not(target_os = "linux"))]
    println!("skipped: GStreamer's engine is Linux's");
}
