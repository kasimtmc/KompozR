//! (stage 17 V6a) Adaptive streams and offline downloads, after the engine's steps (Android) or the picture's (the
//! web): the stream fixtures (kompoz-platform's tests/media/streams/: HLS with fMP4 and with TS, DASH with a template
//! and with a sidx, Smooth Streaming; H.264/AAC, 3 s) served by `cargo xtask android media-check` or `cargo xtask web
//! media-check` (`KOMPOZ_MEDIA_STREAMS` or a file `kompoz-media-streams`: its URL; it refuses a request without the
//! header `X-Kompoz-Check: v2` and answers each a little late, so that a download runs long enough to be paused).
//!
//! - Each manifest opens and plays to its end: on Android by Media3's HLS, DASH and Smooth Streaming modules (the
//!   app's Gradle modules), on the web by KompozR's own player over Media Source Extensions.
//! - An HLS and a DASH stream's video variants listed (160×120 and 320×240, with their bitrates), the small one chosen
//!   and then on screen, the choice cleared: the adaptive choice again.
//! - (stage 17 V6d) An HLS and a DASH stream of variants of three shapes (ar.*: 16:9 anamorphic, 4:3, 16:9): listed at
//!   the sizes they are shown, each chosen reported at its own shape.
//! - HLS, DASH and Smooth Streaming downloaded (`MediaDownloads`: Media3's DownloadManager on Android, Cache Storage
//!   on the web; the headers on every request): progress seen, paused with what it stored kept, resumed to completed. Then the server stopped (a request
//!   of its own): a stream not stored fails, each stored one plays to its end from the device; removed, it is gone and
//!   fails too.

use super::engine::{open, option, seek, until};
use super::say;
use kompoz::media_engine::{DownloadState, MediaDownloads, MediaPlaybackState, TrackType};
use std::cell::Cell;
use std::rc::Rc;

macro_rules! ensure {
    ($cond:expr, $($why:tt)+) => {
        if !$cond {
            return Err(format!($($why)+));
        }
    };
}

/// The streams the check plays, as the server names them.
const STREAMS: [&str; 5] = ["hls-master.m3u8", "hls-ts.m3u8", "dash.mpd", "dash-sidx.mpd", "smooth.ism/Manifest"];
/// Those it downloads (one of each format), each under a URL of its own (the server's `~…` copies): HLS and DASH share
/// their segments' files, which Media3 would store once for both (its cache is keyed by URL).
const DOWNLOADS: [&str; 3] = ["~hls/hls-master.m3u8", "~dash/dash.mpd", "~smooth/smooth.ism/Manifest"];

fn headers() -> Vec<(String, String)> {
    vec![("X-Kompoz-Check".into(), "v2".into())]
}

/// (stage 18) H.264 as the page's first media (the web's check runs this before anything else), opened at once: the
/// stream server's HLS stream (KompozR's stream player) and an MP4 file (`KOMPOZ_MEDIA_ORIGIN`'s `ornek-1.mp4`, the
/// browser's element). Each plays, in a browser whose H.264 decoder comes after the page did (a fresh Firefox
/// profile's OpenH264 plugin, installed some 20 s after the browser started: until then it plays no H.264).
pub async fn first(stream: &MediaPlaybackState, file: &MediaPlaybackState) -> Result<(), String> {
    let Some(server) = option("KOMPOZ_MEDIA_STREAMS", "kompoz-media-streams", true) else {
        return Ok(());
    };
    let stream_url = format!("{server}/hls-master.m3u8");
    let Some(other) = kompoz::runtime::environment::var("KOMPOZ_MEDIA_ORIGIN") else {
        return Ok(());
    };
    let file_url = format!("{other}/media/cors/ornek-1.mp4");
    let start = kompoz::runtime::clock::current_time_millis();
    for (p, url, headers) in [(stream, &stream_url, headers()), (file, &file_url, Vec::new())] {
        p.clear_error();
        kompoz::named_args!(p.open_uri_with_headers(
            url,
            headers,
            initializeplayer_state = kompoz::media_engine::InitialPlayerState::PAUSE
        ));
    }
    let ready = |p: &MediaPlaybackState| p.error().is_some() || (p.has_media() && !p.is_loading());
    until(90_000, || ready(stream) && ready(file)).await;
    for (p, url) in [(stream, &stream_url), (file, &file_url)] {
        ensure!(p.error().is_none(), "{url} as the first media: {:?}", p.error());
        ensure!(p.has_media(), "{url} as the first media: not ready in 90 s");
    }
    let ready_ms = kompoz::runtime::clock::current_time_millis() - start;
    for (p, url) in [(stream, &stream_url), (file, &file_url)] {
        let ended = Rc::new(Cell::new(0));
        let e = ended.clone();
        let before = p.on_playback_ended();
        p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
        p.play();
        let over = until(12_000, || ended.get() > 0 || p.error().is_some()).await;
        p.pause();
        p.set_on_playback_ended(before);
        ensure!(p.error().is_none(), "{url} as the first media: {:?}", p.error());
        ensure!(over, "{url} as the first media didn't end (at {} ms)", p.position_ms());
        ensure!(p.stats().rendered_frames > 0, "{url} as the first media: no frame shown ({:?})", p.stats());
    }
    say(&format!(
        "H.264 as the page's first media ({stream_url}, {file_url}): both ready in {ready_ms} ms, each played to its \
         end, its frames shown"
    ));
    Ok(())
}

pub async fn steps(p: &MediaPlaybackState) -> Result<(), String> {
    let Some(server) = option("KOMPOZ_MEDIA_STREAMS", "kompoz-media-streams", true) else {
        say("no stream server: adaptive streams and downloads not checked");
        return Ok(());
    };
    // The ends counted here, the engine's own callback still called.
    let ended = Rc::new(Cell::new(0));
    let before = p.on_playback_ended();
    let (e, b) = (ended.clone(), before.clone());
    p.set_on_playback_ended(Some(Rc::new(move || {
        e.set(e.get() + 1);
        if let Some(f) = &b {
            f();
        }
    })));
    let result = checked(p, &server, &ended).await;
    p.set_on_playback_ended(before);
    result
}

/// Opens `url` (with the header) and plays it from its start to its end.
async fn plays_to_its_end(p: &MediaPlaybackState, url: &str, ended: &Cell<i32>) -> Result<(), String> {
    open(p, url, headers()).await?;
    let duration = p.duration_ms();
    ensure!((2_800..=3_300).contains(&duration), "{url}: its length is {duration} ms");
    let ends = ended.get();
    p.play();
    let over = until(12_000, || ended.get() > ends || p.error().is_some()).await;
    p.pause();
    ensure!(p.error().is_none(), "{url}: {:?}", p.error());
    ensure!(over, "{url} didn't end (at {} of {duration} ms)", p.position_ms());
    Ok(())
}

async fn checked(p: &MediaPlaybackState, server: &str, ended: &Cell<i32>) -> Result<(), String> {
    for name in STREAMS {
        plays_to_its_end(p, &format!("{server}/{name}"), ended).await?;
        say(&format!("{name} played to its end"));
    }

    for name in ["hls-master.m3u8", "dash.mpd"] {
        variants(p, &format!("{server}/{name}")).await?;
        say(&format!("{name}: its variants listed, the 160×120 one chosen and shown, then adaptive again"));
    }

    // (stage 17 V6d) Variants of three shapes, one of them anamorphic: each shown at its own shape.
    for name in ["ar.m3u8", "ar.mpd"] {
        shapes(p, &format!("{server}/{name}")).await?;
        say(&format!("{name}: variants of three shapes (16:9 anamorphic, 4:3, 16:9), each chosen shown at its own"));
    }

    // Downloads: progress, a pause keeping what was stored, resumed to the end.
    for name in DOWNLOADS {
        downloaded(&format!("{server}/{name}")).await?;
    }

    // The server stopped: what isn't stored fails; what is plays from the device.
    stop_server(server)?;
    kompoz::coroutines::delay_ms(1_000).await;
    let refused = open(p, &format!("{server}/hls-ts.m3u8"), headers()).await;
    ensure!(refused.is_err(), "the server still answers after it stopped");
    for name in DOWNLOADS {
        plays_to_its_end(p, &format!("{server}/{name}"), ended).await.map_err(|e| format!("stored: {e}"))?;
        say(&format!("{name} stored: played to its end with the server stopped"));
    }

    // Removed: no longer playable without the server from the moment `remove` returned (opened at once: on Android,
    // Media3 still lists it stored while its thread removes it, and its cache keeps the files until then), and out of
    // the list.
    for name in DOWNLOADS {
        let url = format!("{server}/{name}");
        MediaDownloads::remove(url.as_str());
        let gone = open(p, &url, headers()).await;
        ensure!(gone.is_err(), "{name} still plays after it was removed");
        ensure!(until(5_000, || MediaDownloads::download_of(&url).is_none()).await, "{name} wasn't removed");
    }
    p.clear_error();
    say("downloads removed: gone from the list, not playable offline");
    Ok(())
}

/// The video variants of `url`: listed with their sizes and bitrates; the 160×120 one chosen plays; cleared, the
/// adaptive choice (the 320×240 one on this fast server) again.
async fn variants(p: &MediaPlaybackState, url: &str) -> Result<(), String> {
    open(p, url, headers()).await?;
    let video = |p: &MediaPlaybackState| -> Vec<_> {
        p.tracks().into_iter().filter(|t| t.r#type == TrackType::VIDEO).collect()
    };
    ensure!(until(3_000, || video(p).len() == 2).await, "{url}: video tracks {:?}", p.tracks());
    let mut sizes: Vec<_> = video(p).iter().map(|t| (t.width, t.height)).collect();
    sizes.sort();
    ensure!(sizes == [(160, 120), (320, 240)], "{url}: the variants' sizes {sizes:?}");
    ensure!(video(p).iter().all(|t| t.bitrate > 0), "{url}: a variant without its bitrate: {:?}", video(p));
    let small = video(p).into_iter().find(|t| t.width == 160).ok_or("no 160×120 variant")?;
    p.select_track(&small);
    p.play();
    let shown = until(6_000, || {
        p.video_width() == 160 && video(p).iter().any(|t| t.width == 160 && t.selected) && p.position_ms() > 300
    })
    .await;
    p.pause();
    ensure!(shown, "{url}: the chosen variant isn't shown: {}×{}, {:?}", p.video_width(), p.video_height(), video(p));
    // Back to ExoPlayer's choice: from the start, the larger variant as the bandwidth allows — on screen, or (what was
    // buffered of the chosen one played first: a seek within the buffer keeps it) the one ExoPlayer now reads.
    p.clear_track_selection(TrackType::VIDEO);
    seek(p, 0).await;
    p.play();
    let adaptive = until(8_000, || {
        p.video_width() == 320 || video(p).iter().any(|t| t.width == 320 && t.selected) || p.error().is_some()
    })
    .await;
    p.pause();
    ensure!(p.error().is_none(), "{url}: {:?}", p.error());
    ensure!(adaptive, "{url}: cleared, still {}×{} ({:?})", p.video_width(), p.video_height(), video(p));
    Ok(())
}

/// The variants of kompoz-platform's tests/media/streams/ar.* (made by make-aspect.sh: 240×180 of pixels 4:3 wide,
/// 240×180, 320×180, by rising bitrates): listed at the sizes they are shown (320×180, 240×180, 320×180); each chosen,
/// the video's size as the player reports it (what an app lays its surface out by) is that variant's shape — the
/// anamorphic one 16:9, never its stored 4:3, and none another variant's.
async fn shapes(p: &MediaPlaybackState, url: &str) -> Result<(), String> {
    open(p, url, headers()).await?;
    let video = |p: &MediaPlaybackState| -> Vec<_> {
        let mut v: Vec<_> = p.tracks().into_iter().filter(|t| t.r#type == TrackType::VIDEO).collect();
        v.sort_by_key(|t| t.bitrate);
        v
    };
    ensure!(until(3_000, || video(p).len() == 3).await, "{url}: video tracks {:?}", p.tracks());
    let sizes: Vec<_> = video(p).iter().map(|t| (t.width, t.height)).collect();
    ensure!(sizes == [(320, 180), (240, 180), (320, 180)], "{url}: the variants' shown sizes {sizes:?}");
    let same_shape = |(w, h): (i32, i32), (ew, eh): (i32, i32)| {
        w > 0 && h > 0 && ((w as f64 / h as f64) / (ew as f64 / eh as f64) - 1.0).abs() < 0.02
    };
    for (i, shape) in [(320, 180), (240, 180), (320, 180)].into_iter().enumerate() {
        // (each from a stream opened anew, chosen before it plays: what is shown is the choice's, not what an earlier
        // choice buffered)
        if i > 0 {
            open(p, url, headers()).await?;
            ensure!(until(3_000, || video(p).len() == 3).await, "{url}: video tracks {:?}", p.tracks());
        }
        let chosen = video(p)[i].clone();
        p.select_track(&chosen);
        p.play();
        // (10 s: a browser's MSE switches at the next segment it fetches, a loaded CI runner's late)
        let shown = until(10_000, || {
            same_shape((p.video_width(), p.video_height()), shape)
                && video(p).iter().any(|t| t.id == chosen.id && t.selected)
                && p.position_ms() > 1_200
        })
        .await;
        p.pause();
        ensure!(p.error().is_none(), "{url}: {:?}", p.error());
        ensure!(
            shown && same_shape((p.video_width(), p.video_height()), shape),
            "{url}: variant {} ({}×{}) shown {}×{} at {} ms: {:?}",
            chosen.id,
            shape.0,
            shape.1,
            p.video_width(),
            p.video_height(),
            p.position_ms(),
            video(p)
        );
    }
    p.clear_track_selection(TrackType::VIDEO);
    Ok(())
}

/// `url` downloaded: its progress seen, paused keeping what it stored, resumed until it completes.
async fn downloaded(url: &str) -> Result<(), String> {
    // (a copy left by an earlier run would complete at once)
    MediaDownloads::remove(url);
    until(5_000, || MediaDownloads::download_of(url).is_none()).await;
    MediaDownloads::download(url, headers());
    let state = || MediaDownloads::download_of(url);
    let started =
        until(10_000, || state().is_some_and(|d| d.state == DownloadState::DOWNLOADING && d.bytes_downloaded > 0))
            .await;
    ensure!(started, "{url}: no progress: {:?}", state());
    MediaDownloads::pause(url);
    ensure!(
        until(5_000, || state().is_some_and(|d| d.state == DownloadState::PAUSED)).await,
        "{url}: not paused: {:?}",
        state()
    );
    let kept = state().map_or(0, |d| d.bytes_downloaded);
    kompoz::coroutines::delay_ms(800).await;
    let still = state().ok_or("the paused download is gone")?;
    ensure!(
        still.state == DownloadState::PAUSED && still.bytes_downloaded >= kept && kept > 0,
        "{url}: paused with {kept} bytes, then {still:?}"
    );
    MediaDownloads::resume(url);
    let seen = std::cell::RefCell::new(vec![kept]);
    let completed = until(30_000, || {
        let d = state();
        if let Some(d) = &d
            && seen.borrow().last() != Some(&d.bytes_downloaded)
        {
            seen.borrow_mut().push(d.bytes_downloaded);
        }
        d.is_some_and(|d| matches!(d.state, DownloadState::COMPLETED | DownloadState::FAILED))
    })
    .await;
    let done = state().ok_or("the download is gone")?;
    ensure!(completed && done.state == DownloadState::COMPLETED, "{url}: {done:?}");
    ensure!(
        done.bytes_downloaded > kept && done.total_bytes == done.bytes_downloaded && done.progress() == Some(1.0),
        "{url}: completed with {done:?} (paused at {kept} bytes)"
    );
    ensure!(MediaDownloads::is_stored(url), "{url}: completed but not stored");
    say(&format!(
        "{url}: downloaded, paused at {kept} bytes kept, resumed to {} bytes (progress {:?})",
        done.bytes_downloaded,
        seen.borrow()
    ));
    Ok(())
}

/// The server asked to stop (`GET /__stop`): from then on nothing answers on its port. (The web has no sockets: the
/// page's request, a player of its own asked to open it — what it says of it doesn't matter.)
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
fn stop_server(server: &str) -> Result<(), String> {
    let stop = kompoz::media_engine::create_media_playback_state();
    kompoz::named_args!(stop.open_uri_with_headers(format!("{server}/__stop"), headers()));
    // (kept until the page ends: a player let go of would release its element before the request went)
    std::mem::forget(stop);
    say("the stream server asked to stop");
    Ok(())
}

/// The server asked to stop (`GET /__stop`, its own request): from then on nothing answers on its port.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn stop_server(server: &str) -> Result<(), String> {
    use std::io::{Read, Write};
    let address = server.strip_prefix("http://").ok_or("the stream server isn't http://")?;
    let mut s = std::net::TcpStream::connect(address).map_err(|e| format!("the stream server: {e}"))?;
    write!(s, "GET /__stop HTTP/1.1\r\nHost: {address}\r\nX-Kompoz-Check: v2\r\nConnection: close\r\n\r\n")
        .map_err(|e| e.to_string())?;
    let mut answer = Vec::new();
    let _ = s.read_to_end(&mut answer);
    ensure!(answer.starts_with(b"HTTP/1.1 200"), "the stream server didn't stop: {}", String::from_utf8_lossy(&answer));
    say("the stream server stopped");
    Ok(())
}
