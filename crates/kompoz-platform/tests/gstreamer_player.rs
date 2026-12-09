//! The media player on Linux's engine, GStreamer, for real: a fixture made here with gst-launch-1.0 (3 s of a VP8
//! test picture, two Vorbis tones in English and French, Turkish subtitles, in Matroska — nothing downloaded) played
//! by a `MediaPlaybackState` over `GstEngine` (sound into a fake sink: no sound device needed), its clock the real one
//! — readiness and metadata, frames, the position moving and holding, exact seeks, the tracks, a subtitle track's
//! cues, an audio track chosen, the end, a native loop, the speed, a playlist going on to its next item, the audio
//! effects and their level, silences skipped (media_common's checks, on a WAV made there), errors
//! (a missing file, a file that isn't media), headers on HTTP requests (a server of the test's own), a thumbnail,
//! release. The checks of Nucleus's desktop conformance suite this engine can run headless. Skipped where GStreamer
//! (with playbin3 and gst-launch-1.0) isn't installed, unless `KOMPOZ_GSTREAMER_REQUIRED=1`. One thread, in sequence.

#[cfg(target_os = "linux")]
#[path = "media_common/mod.rs"]
mod common;

#[cfg(target_os = "linux")]
mod linux {
    use kompoz_coroutines::Dispatcher;
    use kompoz_media_engine::engine::PlaybackEngine;
    use kompoz_media_engine::*;
    use kompoz_platform::linux::media_player::GstEngine;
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
        let decoder = GstEngine::new(false, None).frame_decoder().expect("frames decoded");
        let frame = decoder(&clip.display().to_string(), 1_500, &BTreeMap::new()).expect("a frame");
        assert_eq!((frame.width, frame.height), (320, 240));
        assert!(decoder("/no/such/file.mkv", 0, &BTreeMap::new()).is_none());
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
        let ranks = [ranks.as_str(), "dtsdec:NONE,avdec_dca:NONE"].into_iter().filter(|r| !r.is_empty());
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
        if !kompoz_platform::linux::media_player::gstreamer_available() {
            return skip("no GStreamer with playbin3");
        }
        let Some((clip, short)) = linux::fixtures() else {
            return skip("gst-launch-1.0 couldn't make the fixtures (gst-plugins-base and -good: vp8enc, vorbisenc)");
        };
        let dir = clip.parent().unwrap().to_path_buf();
        // (stage 17 V6a) The formats, and libcurl for the manifests read again and the downloads.
        kompoz_platform::media_streams::register_streaming_formats();
        kompoz_media_engine::http::set_media_http(Some(std::sync::Arc::new(kompoz_platform::media_streams::CurlHttp)));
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
            std::rc::Rc::new(kompoz_platform::linux::media_player::GstEngine::new(false, Some("fakeaudiosink")))
                as std::rc::Rc<dyn kompoz_media_engine::engine::PlaybackEngine>
        };
        let dts = linux::dts_fixtures(&dir);
        let tests: Vec<(&str, Box<dyn Fn()>)> = vec![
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
                                    let imports = kompoz_graphics::video::video_imports();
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
        let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
        let mut failed = 0;
        for (name, test) in &tests {
            if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
                continue;
            }
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(test)).is_err() {
                failed += 1;
                println!("FAILED {name}");
            } else {
                println!("ok     {name}");
            }
        }
        println!("\n{failed} failed");
        if failed > 0 {
            std::process::exit(1);
        }
    }
    #[cfg(not(target_os = "linux"))]
    println!("skipped: GStreamer's engine is Linux's");
}
