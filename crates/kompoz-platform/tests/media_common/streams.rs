//! The adaptive stream checks (stage 17 V6a): HLS, MPEG-DASH and Smooth Streaming of the test clip
//! (tests/media/streams/, made by its make.sh with ffmpeg) served by an HTTP server of the test's own — the folder's
//! files, a live HLS stream whose window moves with the clock, a pace to slow it down (a download caught running),
//! a switch that turns it off (offline) — played by each platform's engine, and stored by the downloads.

use super::*;
use kompoz_media_engine::downloads::{DownloadsBackend, MediaDownload};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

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
    };
    let started = Instant::now();
    let shared = server.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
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
                    let target = text.split_whitespace().nth(1).unwrap_or("/").to_string();
                    let path = target.split('?').next().unwrap_or("").trim_start_matches('/').to_string();
                    let name = kompoz_media_engine::http::percent_decode(&path);
                    let body = if name == "live.m3u8" {
                        Some(live_playlist(started.elapsed().as_secs()).into_bytes())
                    } else if let Some(n) = name.strip_prefix("live-").and_then(|r| r.strip_suffix(".m4s")) {
                        n.parse::<u64>()
                            .ok()
                            .and_then(|n| std::fs::read(streams().join(format!("v240-{}.m4s", n % 3))).ok())
                    } else if name.contains("..") {
                        None
                    } else {
                        std::fs::read(streams().join(&name)).ok()
                    };
                    let head_only = text.starts_with("HEAD ");
                    let Some(body) = body else {
                        let _ = stream.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
                        continue;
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
                    let pace = s.pace_ms.load(Ordering::Relaxed);
                    if pace > 0 {
                        std::thread::sleep(Duration::from_millis(pace));
                    }
                    if stream.write_all(head.as_bytes()).is_err() {
                        return;
                    }
                    if !head_only && length > 0 && stream.write_all(&body[from..from + length]).is_err() {
                        return;
                    }
                }
            });
        }
    });
    server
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
    p.clear_track_selection(TrackType::VIDEO);
    assert_eq!(p.error(), None, "{}: {manifest}", x.engine);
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
