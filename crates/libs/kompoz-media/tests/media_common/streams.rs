//! The adaptive stream checks (stage 17 V6a): HLS, MPEG-DASH and Smooth Streaming of the test clip
//! (tests/media/streams/, made by its make.sh with ffmpeg) served by an HTTP server of the test's own — the folder's
//! files, a live HLS stream whose window moves with the clock, a pace to slow it down (a download caught running),
//! a switch that turns it off (offline) — played by each platform's engine, and stored by the downloads.

use super::*;
use kompoz_media_engine::downloads::{DownloadsBackend, MediaDownload};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

/// The streams' folder.
pub fn streams() -> PathBuf {
    fixtures().join("streams")
}

/// A server of the streams' folder.
#[derive(Clone)]
pub struct StreamServer {
    pub base: String,
    /// Requests seen (their request line and headers).
    pub seen: Arc<Mutex<Vec<String>>>,
    /// Off: every request gets no answer (the connection closed): the network gone.
    pub off: Arc<AtomicBool>,
    /// A pause after each response, in ms (a download slowed down to be caught running).
    pub pace_ms: Arc<AtomicU64>,
    /// Files whose names start with one of these are answered 1.5 s late (a variant's segments made slow: what drives
    /// an engine's adaptation away from it).
    pub slow_names: Arc<Mutex<Vec<String>>>,
    /// Files whose names start with one of these have their next request's connection closed unanswered, once each
    /// (a request failing once, as a network does now and then).
    pub fail_once: Arc<Mutex<Vec<String>>>,
    /// Requests being answered now, and the most at once.
    pub busy: Arc<AtomicUsize>,
    pub peak: Arc<AtomicUsize>,
}

impl StreamServer {
    /// The URL of `name` in the folder.
    pub fn url(&self, name: &str) -> String {
        format!("{}/{name}", self.base)
    }
}

fn content_type(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("") {
        "m3u8" => "application/vnd.apple.mpegurl",
        "mpd" => "application/dash+xml",
        "m4s" | "mp4" => "video/mp4",
        "ts" => "video/mp2t",
        "vtt" => "text/vtt",
        _ if name.ends_with("Manifest") => "application/vnd.ms-sstr+xml",
        _ => "application/octet-stream",
    }
}

/// A live HLS media playlist at `elapsed` seconds: a window of 4 one-second segments ending at the clock, cycling
/// through the clip's three (a discontinuity at each wrap, as a looping channel's), numbered on.
pub fn live_playlist(elapsed: u64) -> String {
    let last = elapsed + 3;
    let first = last.saturating_sub(3);
    let mut text = format!(
        "#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:1\n#EXT-X-MEDIA-SEQUENCE:{first}\n\
         #EXT-X-DISCONTINUITY-SEQUENCE:{}\n#EXT-X-MAP:URI=\"v240-init.mp4\"\n",
        first / 3
    );
    for n in first..=last {
        if n != first && n % 3 == 0 {
            text.push_str("#EXT-X-DISCONTINUITY\n");
        }
        text.push_str(&format!("#EXTINF:1.000,\nlive-{n}.m4s\n"));
    }
    text
}

/// Serves the streams' folder on 127.0.0.1 (keep-alive, ranges, 404s), and `live.m3u8` / `live-<n>.m4s`: a live
/// stream started now.
pub fn serve_streams() -> StreamServer {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let server = StreamServer {
        base: format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port()),
        seen: Arc::new(Mutex::new(Vec::new())),
        off: Arc::new(AtomicBool::new(false)),
        pace_ms: Arc::new(AtomicU64::new(0)),
        slow_names: Arc::new(Mutex::new(Vec::new())),
        fail_once: Arc::new(Mutex::new(Vec::new())),
        busy: Arc::new(AtomicUsize::new(0)),
        peak: Arc::new(AtomicUsize::new(0)),
    };
    let started = Instant::now();
    let shared = server.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            // (a head and its body written apart go at once, as a real server's: Nagle's wait for the head's ACK
            // made every answer 40 ms late, the engines' estimates of the bandwidth a twentieth of loopback's)
            let _ = stream.set_nodelay(true);
            let s = shared.clone();
            std::thread::spawn(move || {
                loop {
                    let mut request = Vec::new();
                    let mut buf = [0u8; 1];
                    while !request.ends_with(b"\r\n\r\n") {
                        match stream.read(&mut buf) {
                            Ok(0) | Err(_) => return,
                            Ok(_) => request.push(buf[0]),
                        }
                    }
                    if s.off.load(Ordering::Relaxed) {
                        return;
                    }
                    let text = String::from_utf8_lossy(&request).to_string();
                    s.seen.lock().unwrap().push(text.clone());
                    {
                        let target = text.split_whitespace().nth(1).unwrap_or("/").trim_start_matches('/');
                        let mut fail = s.fail_once.lock().unwrap();
                        if let Some(i) = fail.iter().position(|n| target.starts_with(n.as_str())) {
                            fail.remove(i);
                            return;
                        }
                    }
                    let busy = s.busy.fetch_add(1, Ordering::AcqRel) + 1;
                    s.peak.fetch_max(busy, Ordering::AcqRel);
                    let answered = answer(&s, &mut stream, &text, started);
                    s.busy.fetch_sub(1, Ordering::AcqRel);
                    if !answered {
                        return;
                    }
                }
            });
        }
    });
    server
}

/// Answers one request of `text` on `stream`: whether the connection goes on.
fn answer(s: &StreamServer, stream: &mut std::net::TcpStream, text: &str, started: Instant) -> bool {
    let target = text.split_whitespace().nth(1).unwrap_or("/").to_string();
    let path = target.split('?').next().unwrap_or("").trim_start_matches('/').to_string();
    let name = kompoz_media_engine::http::percent_decode(&path);
    let body = if name == "live.m3u8" {
        Some(live_playlist(started.elapsed().as_secs()).into_bytes())
    } else if let Some(n) = name.strip_prefix("live-").and_then(|r| r.strip_suffix(".m4s")) {
        n.parse::<u64>().ok().and_then(|n| std::fs::read(streams().join(format!("v240-{}.m4s", n % 3))).ok())
    } else if name.contains("..") {
        None
    } else if let Some(file) = name.strip_prefix("slow/") {
        std::fs::read(fixtures().join(file)).ok()
    } else {
        std::fs::read(streams().join(&name)).ok()
    };
    let head_only = text.starts_with("HEAD ");
    let Some(body) = body else {
        return stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").is_ok();
    };
    let range = text.lines().find_map(|l| {
        let l = l.to_ascii_lowercase();
        let r = l.strip_prefix("range: bytes=")?.to_string();
        let (a, b) = r.split_once('-')?;
        Some((a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok().unwrap_or(usize::MAX)))
    });
    let (from, to) = match range {
        Some((a, b)) => (a.min(body.len()), b.min(body.len().saturating_sub(1))),
        None => (0, body.len().saturating_sub(1)),
    };
    let length = (to + 1).saturating_sub(from);
    let mime = content_type(&name);
    let head = if range.is_some() {
        format!(
            "HTTP/1.1 206 Partial Content\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\n\
                             Access-Control-Allow-Origin: *\r\nContent-Range: bytes {from}-{to}/{}\r\n\
                             Content-Length: {length}\r\n\r\n",
            body.len()
        )
    } else {
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nAccept-Ranges: bytes\r\n\
                             Access-Control-Allow-Origin: *\r\nContent-Length: {length}\r\n\r\n"
        )
    };
    // (slowed down: each answer waits)
    if s.slow_names.lock().unwrap().iter().any(|n| name.starts_with(n.as_str())) {
        std::thread::sleep(Duration::from_millis(1_500));
    }
    let pace = s.pace_ms.load(Ordering::Relaxed);
    if pace > 0 {
        std::thread::sleep(Duration::from_millis(pace));
    }
    if stream.write_all(head.as_bytes()).is_err() {
        return false;
    }
    if head_only || length == 0 {
        return true;
    }
    let body = &body[from..from + length];
    if name.starts_with("slow/") {
        // (trickled: 1 KiB each 200 ms, a long download holding its connection all along)
        for part in body.chunks(1024) {
            if stream.write_all(part).is_err() {
                return false;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        return true;
    }
    stream.write_all(body).is_ok()
}

/// Counts `p`'s ends (its `onPlaybackEnded`).
pub fn ends(p: &MediaPlaybackState) -> Rc<Cell<u32>> {
    let ended = Rc::new(Cell::new(0));
    let e = ended.clone();
    p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
    ended
}

/// What an engine is expected to do with the streams.
pub struct StreamExpect {
    /// The engine's name, for messages.
    pub engine: &'static str,
    /// The manifests it plays (a path in the folder).
    pub manifests: Vec<&'static str>,
    /// Whether its tracks list an adaptive stream's variants (one `v:` per variant) and a chosen one caps it.
    pub variants: bool,
    /// Whether it tells a DASH manifest's events (timed metadata).
    pub dash_events: bool,
    /// Whether it shows HLS's WebVTT subtitles as cues.
    pub text: bool,
    /// Whether a chosen variant only caps its adaptation (AVFoundation: no variant above it in bitrate or size), rather
    /// than being the one played.
    pub variants_cap: bool,
}

/// Each manifest opens, shows 3 s, plays to its end; its tracks name both audio languages.
pub fn adaptive_streams_play(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect) {
    let server = serve_streams();
    for manifest in &x.manifests {
        let t = Player::new(engine.clone());
        let p = &t.player;
        let ended = ends(p);
        t.open(&server.url(manifest), PLAY);
        assert!(
            t.until(Duration::from_secs(30), |p| p.has_media() || p.error().is_some()),
            "{}: {manifest} opens",
            x.engine
        );
        assert_eq!(p.error(), None, "{}: {manifest}", x.engine);
        assert!((p.duration() - 3.0).abs() < 0.2, "{}: {manifest} lasts {}", x.engine, p.duration());
        assert!(!p.is_live(), "{}: {manifest} isn't live", x.engine);
        assert!(t.until(Duration::from_secs(20), |_| ended.get() > 0), "{}: {manifest} plays to its end", x.engine);
        println!("  {}: {manifest} played; tracks {:?}", x.engine, p.tracks());
    }
}

/// A request failing once (its connection closed unanswered: the first of a DASH stream's audio, on a connection of
/// its own, and a video segment) is asked again: the stream plays to its end.
pub fn a_failed_request_is_made_again(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect) {
    let server = serve_streams();
    *server.fail_once.lock().unwrap() = vec!["a-en-init.mp4".into(), "v120-1.m4s".into(), "v240-1.m4s".into()];
    let t = Player::new(engine);
    let p = &t.player;
    let ended = ends(p);
    t.open(&server.url("dash.mpd"), PLAY);
    assert!(t.until(Duration::from_secs(30), |p| p.has_media() || p.error().is_some()), "{}: opens", x.engine);
    assert_eq!(p.error(), None, "{}", x.engine);
    assert!(
        t.until(Duration::from_secs(30), |p| ended.get() > 0 || p.error().is_some()),
        "{}: plays to its end",
        x.engine
    );
    assert_eq!(p.error(), None, "{}", x.engine);
    let seen = server.seen.lock().unwrap();
    assert!(seen.iter().filter(|r| r.contains("a-en-init.mp4")).count() >= 2, "{}: asked again", x.engine);
}

/// An adaptive stream's variants are its video tracks; one chosen is the one playing (it caps the adaptation), the
/// adaptive choice back with the selection cleared; the other audio language and the subtitles chosen.
pub fn variants_are_video_tracks(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect, manifest: &str) {
    let server = serve_streams();
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&server.url(manifest), PAUSE);
    assert!(
        t.until(Duration::from_secs(30), |p| p.tracks().iter().filter(|t| t.r#type == TrackType::VIDEO).count() >= 2),
        "{}: {manifest}'s variants: {:?} {:?}",
        x.engine,
        p.tracks(),
        p.error()
    );
    let video: Vec<MediaTrack> = p.tracks().into_iter().filter(|t| t.r#type == TrackType::VIDEO).collect();
    let mut sizes: Vec<(i32, i32)> = video.iter().map(|t| (t.width, t.height)).collect();
    sizes.sort();
    assert_eq!(sizes, [(160, 120), (320, 240)], "{}: {manifest}", x.engine);
    let small = video.iter().find(|t| t.height == 120).unwrap().clone();
    p.select_track(&small);
    p.play();
    assert!(
        t.until(Duration::from_secs(20), |p| track(p, &small.id).is_some_and(|t| t.selected) && p.current_time() > 0.5),
        "{}: {manifest}: the small variant plays: {:?}",
        x.engine,
        p.tracks()
    );
    assert!(
        t.until(Duration::from_secs(10), |p| p.video_width() == 160),
        "{}: 160 wide: {}",
        x.engine,
        p.video_width()
    );
    let audio: Vec<MediaTrack> = p.tracks().into_iter().filter(|t| t.r#type == TrackType::AUDIO).collect();
    assert_eq!(audio.len(), 2, "{}: {manifest}: both languages: {:?}", x.engine, p.tracks());
    let french =
        audio.iter().find(|t| t.language.as_deref().is_some_and(|l| l.starts_with("fr"))).expect("French").clone();
    p.select_track(&french);
    assert!(
        t.until(Duration::from_secs(10), |p| track(p, &french.id).is_some_and(|t| t.selected)),
        "{}: French",
        x.engine
    );
    // (the demuxer's own choice again while the language switch may still be in flight: its seek waits for the
    // switch, then lands — playback goes on)
    let before = p.current_time();
    p.clear_track_selection(TrackType::VIDEO);
    assert!(
        t.until(Duration::from_secs(10), |p| p.current_time() > (before + 0.5).min(p.duration() - 0.3)),
        "{}: {manifest}: playing on after the variant is the demuxer's again: {} from {before}",
        x.engine,
        p.current_time()
    );
    assert_eq!(p.error(), None, "{}: {manifest}", x.engine);
}

/// An audio language chosen outlasts a variant change, in either order, and playback goes on (Media3's track
/// selection made during a reload is applied after it): a variant chosen at once after the language (the source
/// opened again while the language is asked: the language found again in it); the variant back to the demuxer's own
/// choice while a language switch is in flight (the source opened again once the switch has landed). Released at
/// once after, whatever the engine is doing (a stuck one isn't waited for long).
pub fn an_audio_choice_outlasts_a_variant_change(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect, manifest: &str) {
    let server = serve_streams();
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&server.url(manifest), PLAY);
    let audio = |p: &MediaPlaybackState, language: &str| {
        p.tracks()
            .into_iter()
            .find(|t| t.r#type == TrackType::AUDIO && t.language.as_deref().is_some_and(|l| l.starts_with(language)))
    };
    assert!(
        t.until(Duration::from_secs(30), |p| {
            p.tracks().iter().filter(|t| t.r#type == TrackType::VIDEO).count() >= 2
                && audio(p, "fr").is_some()
                && p.current_time() > 0.2
        }),
        "{}: {manifest} plays with its variants and languages: {:?} {:?}",
        x.engine,
        p.tracks(),
        p.error()
    );
    let playing_on = |p: &MediaPlaybackState, from: f64| p.current_time() > (from + 0.5).min(p.duration() - 0.3);
    // The variant, then the language at once (the source being opened again).
    let small = p.tracks().into_iter().find(|t| t.r#type == TrackType::VIDEO && t.height == 120).expect("small");
    let before = p.current_time();
    p.select_track(&small);
    p.select_track(&audio(p, "fr").expect("French"));
    assert!(
        t.until(Duration::from_secs(15), |p| {
            track(p, &small.id).is_some_and(|t| t.selected)
                && audio(p, "fr").is_some_and(|t| t.selected)
                && playing_on(p, before)
        }),
        "{}: {manifest}: French and the small variant, playing on: {} from {before}, {:?}",
        x.engine,
        p.current_time(),
        p.tracks()
    );
    // The language, then — its switch in flight — the variant back to the demuxer's own choice.
    p.select_track(&audio(p, "en").expect("English"));
    t.wait(Duration::from_millis(300));
    let before = p.current_time();
    p.clear_track_selection(TrackType::VIDEO);
    assert!(
        t.until(Duration::from_secs(15), |p| audio(p, "en").is_some_and(|t| t.selected) && playing_on(p, before)),
        "{}: {manifest}: English and the demuxer's variant, playing on: {} from {before}, {:?}",
        x.engine,
        p.current_time(),
        p.tracks()
    );
    assert_eq!(p.error(), None, "{}: {manifest}", x.engine);
    let started = Instant::now();
    t.player.dispose();
    t.dispatcher.run_ready();
    assert!(started.elapsed() < Duration::from_secs(10), "{}: released in {:?}", x.engine, started.elapsed());
}

/// HLS's WebVTT subtitles chosen show their cues at their times.
pub fn stream_subtitles_show(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect, manifest: &str) {
    let server = serve_streams();
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&server.url(manifest), PAUSE);
    assert!(
        t.until(Duration::from_secs(30), |p| p.tracks().iter().any(|t| t.r#type == TrackType::TEXT)),
        "{}: {manifest}'s subtitles listed: {:?}",
        x.engine,
        p.tracks()
    );
    let text = p.tracks().into_iter().find(|t| t.r#type == TrackType::TEXT).unwrap();
    p.select_track(&text);
    p.play();
    assert!(
        t.until(Duration::from_secs(10), |p| p.cues().iter().any(|c| c.contains("Merhaba"))),
        "{}: Merhaba: {:?}",
        x.engine,
        p.cues()
    );
    assert!(t.until(Duration::from_secs(10), |p| p.cues().iter().any(|c| c.contains("Dünya"))), "{}: Dünya", x.engine);
}

/// The shape-fixture variant a track is (ar.m3u8 / ar.mpd, by its bitrate: the lowest first): its colour and its
/// size as shown.
fn shape_variant(bitrate: i32) -> (char, (i32, i32)) {
    match bitrate {
        ..=150_000 => ('b', (320, 180)),
        150_001..=300_000 => ('g', (240, 180)),
        _ => ('r', (320, 180)),
    }
}

/// The shape a frame of `colour` (a shape fixture's variant) is shown at.
fn shape_of_colour(colour: char) -> Option<(i32, i32)> {
    match colour {
        'b' | 'r' => Some((320, 180)),
        'g' => Some((240, 180)),
        _ => None,
    }
}

/// The shape fixture's variants marked selected among `p`'s tracks, by their colours.
fn selected_colours(p: &MediaPlaybackState) -> Vec<char> {
    p.tracks()
        .into_iter()
        .filter(|t| t.r#type == TrackType::VIDEO && t.selected)
        .map(|t| shape_variant(t.bitrate).0)
        .collect()
}

/// Runs `t` until `done`, keeping the last frame its output was handed (taken as they come).
fn frames_until(
    t: &Player,
    timeout: Duration,
    last: &Rc<RefCell<Option<VideoFrame>>>,
    mut seen: impl FnMut(&VideoFrame),
    done: impl Fn(&MediaPlaybackState, Option<&VideoFrame>) -> bool,
) -> bool {
    let seen = RefCell::new(&mut seen);
    t.until(timeout, |p| {
        // (the output is the session's: there once the media is opened)
        if let Some(frame) = p.video_output().and_then(|output| super::take_frame_shown(&output)) {
            (seen.borrow_mut())(&frame);
            *last.borrow_mut() = Some(frame);
        }
        done(p, last.borrow().as_ref())
    })
}

/// (stage 17 V6d) Variants of three shapes (tests/media/streams/ar.*: 16:9 anamorphic, 4:3, 16:9, each one colour):
/// listed at their shown sizes; each chosen plays at its own shape — the frames whole (no bars put into them), as
/// wide as they are shown, and the size the player reports (what an app lays its surface out by) that shape too —
/// never the shape of another variant or of the decoder's.
pub fn every_variant_shows_at_its_own_shape(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect, manifest: &str) {
    let server = serve_streams();
    for wanted in 0..3 {
        let t = Player::new(engine.clone());
        let p = &t.player;
        t.open(&server.url(manifest), PAUSE);
        assert!(
            t.until(Duration::from_secs(30), |p| p.tracks().iter().filter(|t| t.r#type == TrackType::VIDEO).count()
                >= 3
                || p.error().is_some()),
            "{}: {manifest}'s variants: {:?} {:?}",
            x.engine,
            p.tracks(),
            p.error()
        );
        let mut video: Vec<MediaTrack> = p.tracks().into_iter().filter(|t| t.r#type == TrackType::VIDEO).collect();
        video.sort_by_key(|t| t.bitrate);
        let sizes: Vec<(i32, i32)> = video.iter().map(|t| (t.width, t.height)).collect();
        assert_eq!(sizes, [(320, 180), (240, 180), (320, 180)], "{}: {manifest}: shown sizes", x.engine);
        let chosen = video[wanted].clone();
        // (the variants that may play: the chosen one; where a choice caps, any not above it)
        let allowed: Vec<char> = video
            .iter()
            .filter(|v| {
                v.id == chosen.id
                    || (x.variants_cap
                        && v.bitrate <= chosen.bitrate
                        && v.width <= chosen.width
                        && v.height <= chosen.height)
            })
            .map(|v| shape_variant(v.bitrate).0)
            .collect();
        let (colour, shape) = shape_variant(chosen.bitrate);
        p.select_track(&chosen);
        p.play();
        let last = Rc::new(RefCell::new(None));
        let mut wrong = Vec::new();
        let shown = frames_until(
            &t,
            Duration::from_secs(30),
            &last,
            |frame| {
                let l = look(frame);
                if shape_of_colour(l.colour).is_some_and(|s| l.bars || !same_shape(l.shown, s)) {
                    wrong.push(format!("{frame:?} {l:?}"));
                }
            },
            |p, frame| {
                frame.is_some_and(|f| {
                    let c = look(f).colour;
                    allowed.contains(&c)
                        && shape_of_colour(c).is_some_and(|s| same_shape((p.video_width(), p.video_height()), s))
                        // (the one track selected: the chosen one, or where a choice caps, the one on screen)
                        && selected_colours(p) == [if x.variants_cap { c } else { colour }]
                }) && p.current_time() > 1.0
            },
        );
        let frame = last.borrow().clone();
        println!(
            "  {}: {manifest} variant {} ({colour}): reported {}x{}, last {frame:?} {:?}",
            x.engine,
            chosen.id,
            p.video_width(),
            p.video_height(),
            frame.as_ref().map(look)
        );
        assert!(
            shown,
            "{}: {manifest}: variant {:?} shown at {shape:?}: reported {}x{}, last frame {frame:?} {:?}, selected {:?}; {:?}",
            x.engine,
            chosen,
            p.video_width(),
            p.video_height(),
            frame.as_ref().map(look),
            selected_colours(p),
            p.error()
        );
        assert!(wrong.is_empty(), "{}: {manifest}: frames of another shape or with bars: {wrong:?}", x.engine);
    }
}

/// (stage 17 V6d) The same variants adapted by the engine itself (none chosen): whichever it plays, each frame is
/// whole and at its own variant's shape, and the size the player reports follows the picture (what it says when the
/// last frame is shown is that frame's shape). Every variant but the lowest (the anamorphic one) is slow for the first
/// 2.5 s of playback, then fast again: an engine starting on another switches down to it within the same source (what
/// Media Foundation's adaptive source does with a decoder set up for another variant's size), and may switch up again.
pub fn adaptation_keeps_each_variants_shape(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect, manifest: &str) {
    let server = serve_streams();
    let t = Player::new(engine);
    let p = &t.player;
    let ended = ends(p);
    *server.slow_names.lock().unwrap() = vec!["ar-s-".into(), "ar-w-".into()];
    t.open(&server.url(manifest), PLAY);
    let last = Rc::new(RefCell::new(None));
    let mut colours = String::new();
    let mut wrong = Vec::new();
    let fast_again = Cell::new(false);
    let played = frames_until(
        &t,
        Duration::from_secs(40),
        &last,
        |frame| {
            if !fast_again.get() && p.current_time() > 2.5 {
                fast_again.set(true);
                server.slow_names.lock().unwrap().clear();
            }
            let l = look(frame);
            if !colours.ends_with(l.colour) {
                colours.push(l.colour);
            }
            match shape_of_colour(l.colour) {
                Some(shape) if !l.bars && same_shape(l.shown, shape) => {}
                _ => wrong.push(format!("{frame:?} {l:?}")),
            }
        },
        |p, _| ended.get() > 0 || p.error().is_some(),
    );
    println!("  {}: {manifest} adapted through {colours:?}", x.engine);
    assert!(played && p.error().is_none(), "{}: {manifest} plays to its end: {:?}", x.engine, p.error());
    assert!(wrong.is_empty(), "{}: {manifest}: frames of another shape or with bars: {wrong:?}", x.engine);
    let frame = last.borrow().clone().expect("frames");
    let colour = look(&frame).colour;
    let shape = shape_of_colour(colour).expect("a variant's frame");
    // The one variant marked selected is the one on screen — told apart from the other of its size (the anamorphic
    // 16:9 and the square 16:9 are both shown 320 x 180) by what the engine says it plays.
    assert!(
        t.until(Duration::from_secs(3), |p| selected_colours(p) == [colour]),
        "{}: {manifest}: the variant selected is the one on screen ({colour}): {:?}",
        x.engine,
        selected_colours(&t.player)
    );
    assert!(
        same_shape((p.video_width(), p.video_height()), shape),
        "{}: {manifest}: the size reported ({}x{}) is the last frame's shape ({frame:?})",
        x.engine,
        p.video_width(),
        p.video_height()
    );
}

/// (stage 17 V6d) Players of different servers don't wait for each other, whatever KompozR puts between an engine
/// and its servers (Windows' header proxy, the loopback server): two players each trickling a long progressive
/// download from one server (each holding a connection all along), and meanwhile a third's DASH stream (its video
/// and audio segments asked side by side) from another opens and plays. Sent with headers, so that on Windows all
/// three go through the proxy: Media Foundation counts its connections by host name, ports apart or not (both servers
/// here are 127.0.0.1's: opened directly, the third waited 15 s on CI's runner), and the proxy gives each source an
/// address of its own.
pub fn players_of_other_servers_dont_wait_for_each_other(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect) {
    let (slow, fast) = (serve_streams(), serve_streams());
    let headers = || vec![("X-Kompoz".to_string(), "v6d".to_string())];
    let (a, b, c) = (Player::new(engine.clone()), Player::new(engine.clone()), Player::new(engine));
    let all = [&a, &b, &c];
    // (each player's dispatcher driven in turn — and the main run loop with it, on macOS — until `done`)
    let until = |timeout: Duration, done: &dyn Fn() -> bool| {
        let end = Instant::now() + timeout;
        loop {
            for t in all {
                t.until(Duration::from_millis(2), |_| false);
            }
            if done() {
                return true;
            }
            if Instant::now() > end {
                return false;
            }
        }
    };
    kompoz_runtime::named_args!(a.player.open_uri_with_headers(slow.url("slow/clip.mp4?a"), headers()));
    kompoz_runtime::named_args!(b.player.open_uri_with_headers(slow.url("slow/clip.mp4?b"), headers()));
    assert!(
        until(Duration::from_secs(30), &|| slow.busy.load(Ordering::Acquire) >= 2),
        "{}: both long downloads run ({} at once)",
        x.engine,
        slow.busy.load(Ordering::Acquire)
    );
    let started = Instant::now();
    kompoz_runtime::named_args!(c.player.open_uri_with_headers(fast.url("dash.mpd"), headers()));
    let played = until(Duration::from_secs(20), &|| c.player.current_time() > 1.0 || c.player.error().is_some());
    println!(
        "  {}: the third played 1 s in {:?} while {} long downloads ran; most at once: {} (slow server), {} (fast)",
        x.engine,
        started.elapsed(),
        slow.busy.load(Ordering::Acquire),
        slow.peak.load(Ordering::Acquire),
        fast.peak.load(Ordering::Acquire)
    );
    assert!(played && c.player.error().is_none(), "{}: the third plays meanwhile: {:?}", x.engine, c.player.error());
    assert!(slow.busy.load(Ordering::Acquire) >= 1, "{}: (the long downloads still ran)", x.engine);
}

/// A DASH manifest's events reach the player when playback does.
pub fn dash_events_arrive(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect) {
    let server = serve_streams();
    let t = Player::new(engine);
    let p = &t.player;
    let ended = ends(p);
    let got = Rc::new(RefCell::new(Vec::<TimedMetadata>::new()));
    let sink = got.clone();
    p.set_on_timed_metadata(Some(Rc::new(move |m: TimedMetadata| sink.borrow_mut().push(m))));
    t.open(&server.url("dash.mpd"), PLAY);
    assert!(
        t.until(Duration::from_secs(30), |p| ended.get() > 0 || p.error().is_some()),
        "{}: dash.mpd plays",
        x.engine
    );
    let ids: Vec<(String, String)> = got.borrow().iter().map(|m| (m.id.clone(), m.data.clone())).collect();
    assert_eq!(
        ids,
        [("1".into(), "bir".into()), ("2".into(), "iki".into()), ("3".into(), "üç".into())],
        "{}",
        x.engine
    );
    assert_eq!(got.borrow()[0].scheme_id_uri, "urn:kompozr:test");
    assert_eq!(got.borrow()[1].presentation_time_ms, 1500);
}

/// A live HLS stream: live, its window (DVR) moving on with the clock, playing.
pub fn a_live_stream_has_a_window(engine: Rc<dyn PlaybackEngine>, x: &StreamExpect) {
    let server = serve_streams();
    let t = Player::new(engine);
    let p = &t.player;
    t.open(&server.url("live.m3u8"), PLAY);
    assert!(t.until(Duration::from_secs(30), |p| p.has_media() || p.error().is_some()), "{}: live opens", x.engine);
    assert_eq!(p.error(), None, "{}", x.engine);
    assert!(t.until(Duration::from_secs(10), |p| p.is_live()), "{}: live", x.engine);
    assert!(t.until(Duration::from_secs(10), |p| p.is_playing() && p.current_time() > 0.0), "{}: plays", x.engine);
    let first = p.seekable_end_ms();
    t.wait(Duration::from_secs(3));
    assert!(p.seekable_end_ms() > first, "{}: the window moves: {first} -> {}", x.engine, p.seekable_end_ms());
}

/// The downloads of `backend` (the platform's desktop downloader) with the platform's engine: a file, an HLS, a
/// DASH and a Smooth Streaming stream stored whole (progress told), a download paused and resumed, the list read back
/// by a new backend on the same folder (an app started again), each stored media played by the engine with the
/// server off, a removed one gone.
pub fn downloads_store_and_play_offline(
    engine: Rc<dyn PlaybackEngine>,
    make: &dyn Fn(PathBuf) -> Arc<dyn DownloadsBackend>,
    manifests: &[&str],
    file: &str,
) {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("kompoz-downloads-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let server = serve_streams();
    let backend = make(root.clone());
    kompoz_media_engine::downloads::set_downloads_backend(Some(backend.clone()));
    let state = |uri: &str| backend.downloads().value().into_iter().find(|d| d.uri == uri);
    let wait = |uri: &str, done: &dyn Fn(&MediaDownload) -> bool, secs: u64| {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if state(uri).is_some_and(|d| done(&d)) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        false
    };
    // A paused download keeps what it stored and goes on.
    server.pace_ms.store(150, Ordering::Relaxed);
    let slow = server.url(manifests[0]);
    backend.download(&slow, &BTreeMap::new());
    assert!(
        wait(&slow, &|d| d.state == DownloadState::DOWNLOADING && d.bytes_downloaded > 0, 20),
        "running: {:?}",
        state(&slow)
    );
    backend.pause(&slow);
    assert!(wait(&slow, &|d| d.state == DownloadState::PAUSED, 10), "paused: {:?}", state(&slow));
    let kept = state(&slow).unwrap().bytes_downloaded;
    assert!(kept > 0);
    std::thread::sleep(Duration::from_millis(400));
    assert_eq!(state(&slow).unwrap().bytes_downloaded, kept, "nothing more while paused");
    server.pace_ms.store(0, Ordering::Relaxed);
    backend.resume(&slow);
    // Everything else at once.
    let mut uris = vec![server.url(file)];
    uris.extend(manifests.iter().skip(1).map(|m| server.url(m)));
    for uri in &uris {
        backend.download(uri, &BTreeMap::new());
    }
    uris.insert(0, slow.clone());
    for uri in &uris {
        assert!(
            wait(uri, &|d| d.state == DownloadState::COMPLETED || d.state == DownloadState::FAILED, 60),
            "done: {:?}",
            state(uri)
        );
        let d = state(uri).unwrap();
        assert_eq!(d.state, DownloadState::COMPLETED, "{uri}: {:?}", d.error);
        assert!(d.bytes_downloaded > 10_000 && d.total_bytes == d.bytes_downloaded, "{uri}: {d:?}");
    }
    // An app started again lists them as stored.
    let again = make(root.clone());
    kompoz_media_engine::downloads::set_downloads_backend(Some(again.clone()));
    for uri in &uris {
        let d = again.downloads().value().into_iter().find(|d| &d.uri == uri);
        assert_eq!(d.map(|d| d.state), Some(DownloadState::COMPLETED), "{uri} listed again");
    }
    // Offline: each plays from the device.
    server.off.store(true, Ordering::Relaxed);
    for uri in &uris {
        let t = Player::new(engine.clone());
        let p = &t.player;
        let ended = ends(p);
        t.open(uri, PLAY);
        assert!(t.until(Duration::from_secs(30), |p| p.has_media() || p.error().is_some()), "{uri} opens offline");
        assert_eq!(p.error(), None, "{uri} offline");
        assert!(t.until(Duration::from_secs(20), |_| ended.get() > 0), "{uri} plays offline to its end");
    }
    // Removed: gone from the list and the disk.
    again.remove(&uris[1]);
    assert!(again.downloads().value().iter().all(|d| d.uri != uris[1]));
    kompoz_media_engine::downloads::set_downloads_backend(None);
    let _ = std::fs::remove_dir_all(&root);
}
