//! (stage 18) The web's media engine showing a picture the browser doesn't decode by KompozR's decoders
//! (`KOMPOZ_MEDIA_SOFTWARE`: the URL of a folder of the fixtures of kompoz-platform's tests/media/make-software.sh,
//! another origin's with CORS, as `cargo xtask web media-check` serves them): Theora in Ogg (which Chrome no longer
//! plays) decoded as the mode allows by default, VP9, AV1 and VP8 decoded by them where the mode prefers them, each
//! picture drawn by the renderer and read back — its colour bars, and its frame's number (a white bar at its foot 8
//! pixels wide a frame) — at its start, after an exact seek and one to the key frame, and as a thumbnail; the tracks'
//! `playable`, the statistics while it plays, the mode `OFF` leaving the browser's failure told.
//!
//! The decoding worker's steps (each where its variable says where): `KOMPOZ_MEDIA_STREAMS`, the stream server's
//! `sw-hls.m3u8` (VP9) and `sw-dash.mpd` (AV1) played through KompozR's pipeline (the mode preferring it: its
//! segments fed to the worker, the sound the element's buffer's), their frames checked as the files' are;
//! `KOMPOZ_MEDIA_HDR`, the HDR10 VP9 clip's frames drawn with their colours (PQ, BT.2020: WebCodecs' too, copied as
//! planes); `KOMPOZ_MEDIA_ONCE`, a Theora clip the server sends once, downloaded (`MediaDownloads`) then played from
//! its stored copy; `KOMPOZ_MEDIA_BIG`, a large 1080p VP9 clip read by ranges (its start, then a seek near its end:
//! the xtask checks what the server sent) and played while the page's thread is measured (the time between turns of
//! a coroutine's: the decoding is the worker's); `KOMPOZ_MEDIA_BIG_SOUND`, a large sound-only file (ten minutes of
//! Ogg Vorbis) KompozR plays alone, decoded in the worker as it reads the file by ranges: a seek near its end, the
//! sound playing on from there while the page's thread is measured; `KOMPOZ_MEDIA_BIG_OGV`, a large Ogg Theora file
//! with its Vorbis sound (two minutes of 640 × 360) read by ranges as the others are (no index of every page): a seek
//! to the key frame near its end, playing on from there while the page's thread is measured.
//!
//! Which of the two paths decodes is the page's `KOMPOZ_WEB_VIDEO_DECODER` (`wasm`: KompozR's decoders in the module,
//! their planes drawn; `webcodecs`: the browser's WebCodecs decoder where it has one, its frames copied as an
//! element's): `cargo xtask web media-check --software` runs the steps with each, the `wasm` pass with
//! `KOMPOZ_WEB_SOUND_DECODER=wasm`: Theora's Vorbis then decoded by KompozR and played on an `AudioContext`, the
//! picture following it. (stage 18) A sound-only file (an Ogg Vorbis) KompozR plays alone where the mode prefers its
//! decoders, in a player and in an audio-only one: ready, its sound track KompozR's, the position moving, a seek (its
//! sound decoded in the decoding worker: the xtask checks the log says so).

use super::engine::{open, picture, seek, until};
use super::say;
use kompoz::coroutines::delay_ms;
use kompoz::media_engine::{
    DownloadState, ExtensionRendererMode, MediaDownloads, MediaPlaybackState, SeekMode, TrackType,
    create_media_playback_state,
};
use std::rc::Rc;

/// What reads a frame back: the app's renderer.
pub type Platform = Rc<dyn kompoz::ui::platform::PlatformCallbacks>;

macro_rules! ensure {
    ($cond:expr, $($why:tt)+) => {
        if !$cond {
            return Err(format!($($why)+));
        }
    };
}

/// The fixtures: 160 × 96, 10 frames a second for 2 s, a key frame every 10; white, yellow, green and red bars on
/// the top half; at the foot (rows 64 to 87) a white bar 8 × (n + 1) pixels wide on frame n.
const FIXTURES: [(&str, &str); 4] = [
    ("sw-theora.ogv", "video/theora"),
    ("sw-vp9.webm", "video/x-vnd.on2.vp9"),
    ("sw-av1.mkv", "video/av01"),
    ("sw-vp8.webm", "video/x-vnd.on2.vp8"),
];

/// The frame number a picture (RGBA, `w` × `h`) shows: its foot's white bar's width in eighths of the width of 160.
/// The bar is in the luma alone (white on black, both without colour), so it is read from the luma the pixel's
/// colour gives back (BT.601's weights: any chroma cancels out in them, up to clipping): a decoder's buffer whose
/// chroma is read in the wrong layout (the emulator's driver reads its decoders' so) turns the foot's black into
/// bright colours — magenta (201, 0, 237), as bright in its sum as white — and its luma stays dark.
pub(super) fn frame_number(w: i32, h: i32, rgba: &[u8]) -> f32 {
    let y = (76 * h / 96).min(h - 1);
    let white = (0..w)
        .filter(|x| {
            let i = ((y * w + x) * 4) as usize;
            rgba.get(i..i + 3).is_some_and(|p| 299 * p[0] as u32 + 587 * p[1] as u32 + 114 * p[2] as u32 > 128 * 1000)
        })
        .count() as f32;
    white * 160.0 / w as f32 / 8.0 - 1.0
}

/// The top's bars where they are (within a decoder's conversion of them).
pub(super) fn bars(w: i32, h: i32, rgba: &[u8], what: &str) -> Result<(), String> {
    let want = [
        ("white", 20, [235, 235, 235]),
        ("yellow", 60, [235, 235, 16]),
        ("green", 100, [16, 235, 16]),
        ("red", 140, [235, 16, 16]),
    ];
    for (name, x, color) in want {
        let (x, y) = (x * w / 160, 24 * h / 96);
        let i = ((y * w + x) * 4) as usize;
        let got = [rgba[i] as i32, rgba[i + 1] as i32, rgba[i + 2] as i32];
        ensure!((0..3).all(|c| (got[c] - color[c]).abs() < 72), "{what}: the {name} bar is {got:?}, not {color:?}");
    }
    Ok(())
}

/// The picture on the output now (read back as drawn): its frame number checked to be `frame`, its bars; what holds
/// it.
pub(super) async fn shows(
    p: &MediaPlaybackState,
    platform: &Platform,
    frame: f32,
    what: &str,
) -> Result<&'static str, String> {
    let output = p.video_output().ok_or("no video output")?;
    let (w, h, rgba, kind) =
        picture(platform, &output).await.ok_or_else(|| format!("{what}: no picture on the output"))?;
    ensure!((w, h) == (160, 96), "{what}: the picture is {w}x{h}");
    bars(w, h, &rgba, what)?;
    let n = frame_number(w, h, &rgba);
    let right = (n - frame).abs() < 0.5;
    ensure!(right, "{what}: frame {n:.1} shown, not {frame}");
    Ok(kind)
}

/// The steps, on the fixtures at `base` (a folder's URL, ending in `/`).
pub async fn steps(base: &str, platform: Platform) -> Result<(), String> {
    let decoder = kompoz::runtime::environment::var("KOMPOZ_WEB_VIDEO_DECODER").unwrap_or_default();
    say(&format!("KompozR's decoders on the web (KOMPOZ_WEB_VIDEO_DECODER={decoder:?})"));
    for (i, (name, mime)) in FIXTURES.iter().enumerate() {
        // (Theora as an app's player plays by default: the browser doesn't; the others where the mode prefers ours)
        let mode = if i == 0 { ExtensionRendererMode::ON } else { ExtensionRendererMode::PREFER };
        let p = kompoz::named_args!(create_media_playback_state(extension_renderer_mode = mode));
        let result = fixture(&p, &platform, &format!("{base}{name}"), mime, &decoder).await;
        p.dispose();
        result.map_err(|e| format!("{name}: {e}"))?;
    }
    // (stage 18: a sound-only file played by KompozR alone, in a player and in an audio-only one)
    for audio_only in [false, true] {
        let p = kompoz::named_args!(create_media_playback_state(
            audio_only = audio_only,
            extension_renderer_mode = ExtensionRendererMode::PREFER
        ));
        let result = sound_alone(&p, &format!("{base}sw-sound.ogg")).await;
        p.dispose();
        result.map_err(|e| format!("sw-sound.ogg (audio only: {audio_only}): {e}"))?;
    }
    // (VP9 by default: the browser plays it, its element shows it)
    let p = create_media_playback_state();
    open(&p, &format!("{base}sw-vp9.webm"), Vec::new()).await?;
    let ours = p.tracks().iter().any(|t| t.sample_mime_type.as_deref() == Some("video/x-vnd.on2.vp9"));
    ensure!(!ours, "VP9 the browser plays decoded by KompozR by default: {:?}", p.tracks());
    p.dispose();
    say("VP9 by default: the browser's element plays it");
    // (OFF: Theora not decoded, the browser's failure told)
    let p = kompoz::named_args!(create_media_playback_state(extension_renderer_mode = ExtensionRendererMode::OFF));
    let failed = open(&p, &format!("{base}sw-theora.ogv"), Vec::new()).await;
    let shown = p.tracks().iter().any(|t| t.sample_mime_type.as_deref() == Some("video/theora"));
    p.dispose();
    match failed {
        Err(e) => say(&format!("Theora with the mode OFF: not decoded ({e})")),
        Ok(()) => {
            ensure!(!shown, "Theora decoded by KompozR with the mode OFF");
            say("Theora with the mode OFF: not decoded by KompozR (the browser plays what it can of it)");
        }
    }
    worker_steps(&platform, &decoder).await
}

/// A player whose mode prefers KompozR's decoders.
fn preferring() -> MediaPlaybackState {
    kompoz::named_args!(create_media_playback_state(extension_renderer_mode = ExtensionRendererMode::PREFER))
}

/// The decoding worker's steps (see the module's comment), each where its variable is set.
async fn worker_steps(platform: &Platform, decoder: &str) -> Result<(), String> {
    let var = kompoz::runtime::environment::var;
    if let Some(server) = var("KOMPOZ_MEDIA_STREAMS") {
        for name in ["sw-hls.m3u8", "sw-dash.mpd"] {
            let p = preferring();
            let result = stream(&p, platform, &format!("{server}/{name}")).await;
            p.dispose();
            result.map_err(|e| format!("{name}: {e}"))?;
        }
    }
    if let Some(clip) = var("KOMPOZ_MEDIA_HDR") {
        let p = preferring();
        let result = hdr(&p, platform, &clip, decoder).await;
        p.dispose();
        result.map_err(|e| format!("the HDR10 clip: {e}"))?;
    }
    if let Some(once) = var("KOMPOZ_MEDIA_ONCE") {
        let p = create_media_playback_state();
        let result = offline(&p, platform, &once).await;
        p.dispose();
        MediaDownloads::remove(once.as_str());
        result.map_err(|e| format!("the stored download: {e}"))?;
    }
    if let Some(big) = var("KOMPOZ_MEDIA_BIG") {
        let p = preferring();
        let result = large(&p, &big).await;
        p.dispose();
        result.map_err(|e| format!("the large clip: {e}"))?;
    }
    if let Some(big) = var("KOMPOZ_MEDIA_BIG_OGV") {
        let p = preferring();
        let result = large_ogv(&p, &big).await;
        p.dispose();
        result.map_err(|e| format!("the large Ogg Theora file: {e}"))?;
    }
    if let Some(big) = var("KOMPOZ_MEDIA_BIG_SOUND") {
        let p = preferring();
        let result = large_sound(&p, &big).await;
        p.dispose();
        result.map_err(|e| format!("the large sound: {e}"))?;
    }
    Ok(())
}

/// The longest time between turns of a coroutine's (every 10 ms) for `ms`, and the 95th percentile's, and the turns:
/// how free the page's thread is.
async fn page_thread(ms: i64) -> (i64, i64, u32) {
    let now = kompoz::runtime::clock::current_time_millis;
    let (start, mut last, mut longest, mut turns) = (now(), now(), 0i64, 0u32);
    let mut gaps = Vec::new();
    while now() - start < ms {
        delay_ms(10).await;
        let t = now();
        longest = longest.max(t - last);
        gaps.push(t - last);
        last = t;
        turns += 1;
    }
    gaps.sort();
    (gaps.get(gaps.len() * 95 / 100).copied().unwrap_or(0), longest, turns)
}

/// (stage 18) The large Ogg Theora file (two minutes of 640 × 360 with Vorbis, a key frame every 2 s): its start and a
/// seek to the key frame before 1:50 read by ranges (the xtask checks what was sent: less than half of it), playing on
/// from there with the page's thread free.
async fn large_ogv(p: &MediaPlaybackState, url: &str) -> Result<(), String> {
    open(p, url, Vec::new()).await?;
    ensure!(until(15_000, || p.stats().rendered_frames > 0).await, "no frame shown: {:?}", p.stats());
    ensure!((p.video_width(), p.video_height()) == (640, 360), "{}x{}", p.video_width(), p.video_height());
    ensure!((119_000..=121_000).contains(&p.duration_ms()), "its duration: {} ms", p.duration_ms());
    p.set_seek_mode(SeekMode::CLOSEST_SYNC);
    seek(p, 110_000).await;
    ensure!(
        until(15_000, || (107_900..=110_100).contains(&p.position_ms())).await,
        "the key-frame seek to 1:50 is at {} ms",
        p.position_ms()
    );
    p.set_seek_mode(SeekMode::EXACT);
    let before = p.stats();
    p.play();
    let (p95, longest, turns) = page_thread(3_000).await;
    let at = p.position_ms();
    p.pause();
    let shown = p.stats().rendered_frames - before.rendered_frames;
    ensure!(shown > 0 && at > 109_000, "playing: {shown} frames shown, the position at {at} ms");
    ensure!(p95 <= 100, "the page's thread: {turns} turns in 3 s, 95% within {p95} ms, the longest {longest} ms");
    say(&format!(
        "the large Ogg Theora file (640x360, 2 min): read by ranges, a key-frame seek to 1:50; playing 3 s to {at} ms, \
         {shown} frames shown; the page's thread: {turns} turns, 95% within {p95} ms, the longest {longest} ms"
    ));
    Ok(())
}

/// (stage 18) The large sound-only file (ten minutes of Ogg Vorbis): KompozR's alone, a seek to 9:30 read by ranges
/// (the xtask checks what was sent: less than half of it), playing on from there with the page's thread free (its decoding the worker's).
async fn large_sound(p: &MediaPlaybackState, url: &str) -> Result<(), String> {
    open(p, url, Vec::new()).await?;
    ensure!((599_000..=601_000).contains(&p.duration_ms()), "ready: {} ms", p.duration_ms());
    let tracks = p.tracks();
    let ours = tracks.iter().any(|t| {
        t.r#type == TrackType::AUDIO
            && t.playable
            && t.selected
            && t.sample_mime_type.as_deref() == Some("audio/vorbis")
    });
    ensure!(ours, "its sound track isn't KompozR's: {tracks:?}");
    p.set_seek_mode(SeekMode::EXACT);
    seek(p, 570_000).await;
    ensure!(
        until(10_000, || (569_900..=570_100).contains(&p.position_ms())).await,
        "the seek to 9:30 is at {} ms",
        p.position_ms()
    );
    p.play();
    let (p95, longest, turns) = page_thread(4_000).await;
    let at = p.position_ms();
    p.pause();
    ensure!(at > 572_000, "playing 4 s from 9:30: the position at {at} ms");
    ensure!(p95 <= 100, "the page's thread: {turns} turns in 4 s, 95% within {p95} ms, the longest {longest} ms");
    say(&format!(
        "the large sound (10 min of Ogg Vorbis): KompozR's alone, read by ranges, a seek to 9:30; playing 4 s to \
         {at} ms; the page's thread: {turns} turns, 95% within {p95} ms, the longest {longest} ms"
    ));
    Ok(())
}

/// An adaptive stream of the fixtures' pictures through KompozR's pipeline: its frames, an exact seek, playing.
async fn stream(p: &MediaPlaybackState, platform: &Platform, url: &str) -> Result<(), String> {
    // (the stream server answers only the check's requests)
    open(p, url, vec![("X-Kompoz-Check".into(), "v2".into())]).await?;
    ensure!(
        until(8_000, || p.stats().rendered_frames > 0 && p.video_width() == 160).await,
        "no frame shown ({}x{}): {:?}",
        p.video_width(),
        p.video_height(),
        p.stats()
    );
    let kind = shows(p, platform, 0.0, "the stream's first frame").await?;
    p.set_seek_mode(SeekMode::EXACT);
    seek(p, 1450).await;
    ensure!(until(3_000, || (1440..=1460).contains(&p.position_ms())).await, "the seek: at {} ms", p.position_ms());
    shows(p, platform, 14.0, "the stream's exact seek to 1450 ms").await?;
    seek(p, 0).await;
    p.play();
    ensure!(
        until(5_000, || p.position_ms() > 800).await,
        "playing: the position at {} ms ({:?})",
        p.position_ms(),
        p.error()
    );
    ensure!(
        until(3_000, || p.stats().rendered_frames > 5).await,
        "playing: {:?} at {} ms ({:?})",
        p.stats(),
        p.position_ms(),
        p.error()
    );
    p.pause();
    say(&format!(
        "{url}: through KompozR's pipeline (frame 0 {kind}, an exact seek frame 14, playing: {:?})",
        p.stats()
    ));
    Ok(())
}

/// The HDR10 VP9 clip: its frames drawn with their colours (PQ, BT.2020), the path's frames as planes.
async fn hdr(p: &MediaPlaybackState, platform: &Platform, clip: &str, decoder: &str) -> Result<(), String> {
    open(p, clip, Vec::new()).await?;
    ensure!(until(8_000, || p.stats().rendered_frames > 0).await, "no frame shown: {:?}", p.stats());
    let output = p.video_output().ok_or("no video output")?;
    use kompoz::graphics::video::{ColorPrimaries, ColorTransfer};
    // (the element's frames may show while it is decided: KompozR's then)
    until(5_000, || {
        output.video_color().is_some_and(|c| c.transfer == ColorTransfer::Pq && c.primaries == ColorPrimaries::Bt2020)
    })
    .await;
    let color = output.video_color().ok_or("no colours")?;
    ensure!(
        color.transfer == ColorTransfer::Pq && color.primaries == ColorPrimaries::Bt2020,
        "its frames' colours: {color:?}"
    );
    let (_, _, _, kind) = picture(platform, &output).await.unwrap_or((0, 0, Vec::new(), "none"));
    ensure!(
        kind == "planes in memory" || kind == "none",
        "an HDR frame of {decoder:?} is {kind}, not planes (its colours read)"
    );
    say(&format!(
        "the HDR10 clip ({decoder}): its frames PQ, BT.2020{} ({kind})",
        if color.hdr.is_some() { ", with their HDR metadata" } else { "" }
    ));
    Ok(())
}

/// A Theora clip the server sends once: downloaded, then played (decoded by KompozR) from its stored copy.
async fn offline(p: &MediaPlaybackState, platform: &Platform, url: &str) -> Result<(), String> {
    MediaDownloads::remove(url);
    until(5_000, || MediaDownloads::download_of(url).is_none()).await;
    MediaDownloads::download(url, Vec::new());
    let state = || MediaDownloads::download_of(url).map(|d| d.state);
    until(20_000, || matches!(state(), Some(DownloadState::COMPLETED | DownloadState::FAILED))).await;
    ensure!(state() == Some(DownloadState::COMPLETED), "downloaded: {:?}", MediaDownloads::download_of(url));
    open(p, url, Vec::new()).await?;
    ensure!(until(8_000, || p.stats().rendered_frames > 0).await, "no frame shown: {:?}", p.stats());
    shows(p, platform, 0.0, "the stored copy's first frame").await?;
    p.set_seek_mode(SeekMode::EXACT);
    seek(p, 1450).await;
    shows(p, platform, 14.0, "the stored copy's exact seek to 1450 ms").await?;
    say("a stored download (its server gone): played offline, decoded by KompozR (frame 0, an exact seek frame 14)");
    Ok(())
}

/// The large 1080p clip: its start and a seek near its end read by ranges (the xtask checks what was sent), and the
/// page's thread free while it plays (the longest time between turns of a coroutine's).
async fn large(p: &MediaPlaybackState, url: &str) -> Result<(), String> {
    open(p, url, Vec::new()).await?;
    ensure!(until(15_000, || p.stats().rendered_frames > 0).await, "no frame shown: {:?}", p.stats());
    ensure!((p.video_width(), p.video_height()) == (1920, 1080), "{}x{}", p.video_width(), p.video_height());
    p.set_seek_mode(SeekMode::CLOSEST_SYNC);
    seek(p, 35_000).await;
    ensure!(
        until(15_000, || (34_900..=35_100).contains(&p.position_ms())).await,
        "the seek to 35 s is at {} ms",
        p.position_ms()
    );
    p.set_seek_mode(SeekMode::EXACT);
    let before = p.stats();
    p.play();
    let (p95, longest, turns) = page_thread(4_000).await;
    p.pause();
    let stats = p.stats();
    let shown = stats.rendered_frames - before.rendered_frames;
    ensure!(shown > 0, "playing: no frame shown ({stats:?})");
    ensure!(p95 <= 100, "the page's thread: {turns} turns in 4 s, 95% within {p95} ms, the longest {longest} ms");
    say(&format!(
        "the large clip (1080p): read by ranges, a seek to 35 s; playing 4 s, {shown} frames shown, {} dropped; the \
         page's thread: {turns} turns, 95% within {p95} ms, the longest {longest} ms",
        stats.dropped_frames - before.dropped_frames
    ));
    Ok(())
}

/// A fixture's checks (see [`FIXTURES`]): ready, its video track, frame 0, exact and key-frame seeks, playing, a
/// thumbnail; what held its first frame.
pub(super) async fn fixture(
    p: &MediaPlaybackState,
    platform: &Platform,
    uri: &str,
    mime: &str,
    decoder: &str,
) -> Result<&'static str, String> {
    open(p, uri, Vec::new()).await?;
    ensure!(
        (1900..=2100).contains(&p.duration_ms()) && (p.video_width(), p.video_height()) == (160, 96),
        "ready: {} ms, {}x{}",
        p.duration_ms(),
        p.video_width(),
        p.video_height()
    );
    let tracks = p.tracks();
    let video = tracks.iter().find(|t| t.r#type == TrackType::VIDEO).ok_or_else(|| format!("tracks: {tracks:?}"))?;
    ensure!(
        video.playable && video.selected && video.sample_mime_type.as_deref() == Some(mime),
        "its video track: {video:?}"
    );
    let sound: Vec<_> = tracks.iter().filter(|t| t.r#type == TrackType::AUDIO).map(|t| t.playable).collect();
    // (KompozR's sound asked for: the Ogg's Vorbis, its track playable and chosen)
    let own_sound = kompoz::runtime::environment::var("KOMPOZ_WEB_SOUND_DECODER").as_deref() == Some("wasm");
    if own_sound && mime == "video/theora" {
        let chosen = tracks.iter().any(|t| t.r#type == TrackType::AUDIO && t.playable && t.selected);
        ensure!(chosen, "KompozR's sound asked for: its sound tracks {sound:?}");
    }
    // (the first frame shown paused)
    ensure!(until(5_000, || p.stats().rendered_frames > 0).await, "no frame shown: {:?}", p.stats());
    let kind = shows(p, platform, 0.0, "the first frame").await?;
    // (the path asked for: KompozR's planes, or WebCodecs' frames — the page's — where the browser decodes it)
    let theora = mime == "video/theora";
    match decoder {
        "wasm" => ensure!(kind == "planes in memory", "KompozR's decoder asked for, the frame is {kind}"),
        "webcodecs" if !theora => {
            ensure!(kind == "the page's element", "WebCodecs asked for, the frame is {kind}")
        }
        _ => {}
    }
    say(&format!("{uri}: ready, its video track playable ({mime}), sound tracks playable {sound:?}; frame 0 ({kind})"));

    p.set_seek_mode(SeekMode::EXACT);
    seek(p, 1450).await;
    // (Media3's renderers — its decoders' and KompozR's alike — skip the frames before an exact seek's position:
    // ExoPlayer shows the first frame at or after it, frame 15; the other engines the frame containing it)
    let exact = if decoder == "exoplayer" && mime != "video/theora" { 15.0 } else { 14.0 };
    shows(p, platform, exact, "an exact seek to 1450 ms").await?;
    ensure!((1440..=1460).contains(&p.position_ms()), "an exact seek to 1450 ms is at {} ms", p.position_ms());
    p.set_seek_mode(SeekMode::CLOSEST_SYNC);
    seek(p, 1450).await;
    shows(p, platform, 10.0, "a key-frame seek to 1450 ms").await?;
    ensure!((950..=1050).contains(&p.position_ms()), "a key-frame seek to 1450 ms is at {} ms", p.position_ms());
    p.set_seek_mode(SeekMode::EXACT);
    say("an exact seek to 1450 ms shows frame 14, one to the key frame frame 10");

    seek(p, 0).await;
    p.play();
    ensure!(
        until(5_000, || p.position_ms() > 800).await,
        "playing: the position at {} ms ({:?})",
        p.position_ms(),
        p.error()
    );
    p.pause();
    let stats = p.stats();
    ensure!(stats.rendered_frames > 3, "playing: {stats:?}");
    say(&format!("playing: the position moves, frames shown ({stats:?})"));

    let thumbnail =
        kompoz::named_args!(kompoz::media_player::load_video_thumbnail(uri.to_string(), 1450, max_size = 80))
            .await
            .ok_or("no thumbnail")?;
    let (w, h) = (thumbnail.width(), thumbnail.height());
    ensure!((w, h) == (80, 48), "the thumbnail is {w}x{h}");
    let n = frame_number(w, h, &thumbnail.pixels());
    let right = (n - 14.0).abs() < 1.0;
    ensure!(right, "the thumbnail at 1450 ms shows frame {n:.1}");
    say(&format!("a thumbnail at 1450 ms: {w}x{h}, frame 14"));
    Ok(kind)
}

/// (stage 18) A sound-only file (2 s of Vorbis) played by KompozR alone: ready, its track KompozR's (named by KompozR's
/// demuxer: `audio/vorbis`), playable and chosen, the position moving as it plays, an exact seek.
async fn sound_alone(p: &MediaPlaybackState, uri: &str) -> Result<(), String> {
    open(p, uri, Vec::new()).await?;
    ensure!((1900..=2100).contains(&p.duration_ms()), "ready: {} ms", p.duration_ms());
    let tracks = p.tracks();
    let ours = tracks.iter().any(|t| {
        t.r#type == TrackType::AUDIO
            && t.playable
            && t.selected
            && t.sample_mime_type.as_deref() == Some("audio/vorbis")
    });
    ensure!(ours, "its sound track isn't KompozR's: {tracks:?}");
    p.play();
    ensure!(until(5_000, || p.position_ms() > 500).await, "playing: the position at {} ms", p.position_ms());
    p.pause();
    p.set_seek_mode(SeekMode::EXACT);
    seek(p, 1200).await;
    ensure!((1190..=1210).contains(&p.position_ms()), "a seek to 1200 ms is at {} ms", p.position_ms());
    say(&format!("{uri}: KompozR plays it alone (its track audio/vorbis), the position moves, a seek lands"));
    Ok(())
}
