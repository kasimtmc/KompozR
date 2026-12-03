//! The web's media check (see the module's doc): `cargo xtask web media-check [--firefox]` runs it in a headless
//! browser, its server adding what the steps need (the clip behind a header, another origin with and without CORS).
//!
//! The picture is checked where it is drawn: the surface recorded into a graphics layer read back as pixels (on the
//! web, the GPU's copy of the `<video>`'s frame, drawn by the renderer as any content), its SMPTE bars where they
//! must be; against a thumbnail of the same moment (another path: a canvas's).

use super::say;
use crate::Res;
use kompoz::media_engine::RepeatMode;
use kompoz::prelude::*;
use kompoz::ui::draw::{GraphicsLayer, remember_graphics_layer};
use std::rc::Rc;

/// The bundled clips: SMPTE bars (with noise moving at their foot), a ball bouncing on black; 480 × 270, 4 s, VP8
/// and Vorbis in Matroska (what browsers and GStreamer both play).
const BARS: &str = "files/video/ornek-1.mkv";
const BALL: &str = "files/video/ornek-2.mkv";
const SUBTITLES: &str = "files/video/ornek-2.en.vtt";

/// Waits (50 ms at a time, `seconds` at most) for `done`.
async fn until(what: &str, seconds: u64, done: impl Fn() -> bool) -> Result<(), String> {
    for _ in 0..seconds * 20 {
        if done() {
            return Ok(());
        }
        delay_ms(50).await;
    }
    Err(format!("timed out waiting for {what}"))
}

/// The surface as drawn, read back (a few frames after what changed, so that it is drawn).
async fn shot(layer: &GraphicsLayer) -> Result<ImageBitmap, String> {
    delay_ms(250).await;
    layer.to_image_bitmap().await.ok_or_else(|| "the surface couldn't be read back".to_string())
}

/// The colour at (`fx`, `fy`) of a bitmap's width and height.
fn color_at(b: &ImageBitmap, fx: f32, fy: f32) -> [i32; 3] {
    let (x, y) =
        (((b.width() as f32 * fx) as i32).min(b.width() - 1), ((b.height() as f32 * fy) as i32).min(b.height() - 1));
    let p = b.pixels();
    let i = (y * b.width() + x) as usize * 4;
    [p[i] as i32, p[i + 1] as i32, p[i + 2] as i32]
}

/// The SMPTE bars where they must be (white, yellow, green, red, in a 480 × 270 picture filling the bitmap), each
/// within a decoder's conversion of it (a browser's YUV to RGB is not GStreamer's: its green 63, 251, 0).
fn bars(b: &ImageBitmap, what: &str) -> Result<(), String> {
    let want = [
        ("white", 30.0 / 480.0, [253, 253, 253]),
        ("yellow", 100.0 / 480.0, [250, 252, 0]),
        ("green", 240.0 / 480.0, [0, 252, 0]),
        ("red", 400.0 / 480.0, [252, 0, 0]),
    ];
    for (name, fx, color) in want {
        let got = color_at(b, fx, 60.0 / 270.0);
        if (0..3).any(|c| (got[c] - color[c]).abs() > 80) {
            return Err(format!("{what}: the {name} bar is {got:?}, not {color:?} ({}x{})", b.width(), b.height()));
        }
    }
    Ok(())
}

/// How many pixels of two bitmaps of a size differ by more than a little.
fn differing(a: &ImageBitmap, b: &ImageBitmap) -> usize {
    let (p, q) = (a.pixels(), b.pixels());
    p.chunks(4).zip(q.chunks(4)).filter(|(x, y)| (0..3).any(|c| (x[c] as i32 - y[c] as i32).abs() > 24)).count()
}

async fn wait_error(p: &Rc<dyn VideoPlayerState>, what: &str) -> Result<VideoPlayerError, String> {
    until(what, 20, || p.error().is_some()).await?;
    let error = p.error().expect("an error");
    p.clear_error();
    Ok(error)
}

async fn steps(p: Rc<dyn VideoPlayerState>, layer: GraphicsLayer) -> Result<(), String> {
    let (bars_uri, ball_uri) = (Res::get_uri(BARS), Res::get_uri(BALL));
    if cfg!(target_family = "wasm") && !bars_uri.starts_with("blob:") {
        return Err(format!("a bundled clip's URI on the web is {bars_uri}, not a blob URL of its bytes"));
    }
    say(&format!("the bundled clips' URIs ({})", bars_uri.split(':').next().unwrap_or("")));

    // A playlist of the two, paused at the start.
    kompoz::named_args!(p.set_playlist(
        vec![MediaItem::new(bars_uri.clone()), MediaItem::new(ball_uri.clone())],
        initializeplayer_state = InitialPlayerState::PAUSE
    ));
    until("the first clip", 20, || p.has_media() && p.duration() > 0.0).await?;
    if !(3.9..4.2).contains(&p.duration()) || (p.aspect_ratio() - 16.0 / 9.0).abs() > 0.01 || p.is_playing() {
        return Err(format!(
            "the first clip: {} s, {} wide a unit high, playing {}",
            p.duration(),
            p.aspect_ratio(),
            p.is_playing()
        ));
    }
    say("a playlist's first clip open, paused: its duration and its size");
    let first = shot(&layer).await?;
    bars(&first, "the first frame")?;
    say("its first frame drawn as content (its bars where they are)");

    // Exact seeks, paused: the frame of the time, the position the one asked for.
    p.seek_to(250.0); // (a quarter of the slider's 0..1000: 1 s)
    until("the seek", 10, || (p.current_time() - 1.0).abs() < 0.05).await?;
    let sought = shot(&layer).await?;
    bars(&sought, "the frame at 1 s")?;
    let thumbnail = kompoz::named_args!(load_video_thumbnail(bars_uri.clone(), 1_000, max_size = 160)).await;
    let thumbnail = thumbnail.ok_or("no thumbnail of the clip")?;
    if (thumbnail.width(), thumbnail.height()) != (160, 90) {
        return Err(format!("the thumbnail is {}x{}, not 160x90", thumbnail.width(), thumbnail.height()));
    }
    bars(&thumbnail, "the thumbnail at 1 s")?;
    say("a paused seek to 1 s: its frame, and a thumbnail of that moment");

    // Playing: the position moves, frames change, the browser counts them.
    p.set_playback_speed(1.5);
    p.play();
    until("playing", 10, || p.is_playing() && p.current_time() > 1.6).await?;
    let a = shot(&layer).await?;
    delay_ms(300).await;
    let b = shot(&layer).await?;
    if differing(&a, &b) == 0 {
        return Err("the picture doesn't change while it plays".into());
    }
    if p.playback_speed() != 1.5 {
        return Err(format!("the speed is {}", p.playback_speed()));
    }
    let stats = p.stats();
    if stats.rendered_frames <= 0 && cfg!(target_family = "wasm") {
        return Err(format!("no frame counted as shown: {stats:?}"));
    }
    say(&format!("playing at 1.5×: the position moves, the picture changes ({stats:?})"));

    // The end of the first: the playlist goes on to the second.
    until("the second clip", 15, || p.current_index() == 1 && p.has_media() && p.is_playing()).await?;
    p.pause();
    p.set_playback_speed(1.0);
    p.seek_to(250.0);
    until("the second clip's seek", 10, || (p.current_time() - 1.0).abs() < 0.05).await?;
    let ball = shot(&layer).await?;
    let dark = ball.pixels().chunks(4).filter(|px| px[0] < 40 && px[1] < 40 && px[2] < 40).count();
    let all = (ball.width() * ball.height()) as usize;
    if dark * 10 < all * 7 || dark == all {
        return Err(format!("the ball's clip: {dark} of {all} pixels dark"));
    }
    say("the playlist went on to the second clip (a ball on black)");

    // Its WebVTT subtitles, fetched as the platform fetches (a blob URL's on the web).
    let cues = WebVttParser.load_from_url(&Res::get_uri(SUBTITLES)).await;
    if cues.cues.len() != 2 || cues.cues[0].text != "A bouncing ball" {
        return Err(format!("the subtitles read: {:?}", cues.cues));
    }
    say("its WebVTT subtitles read");

    // Repeat one: the clip loops (the engine's own loop), staying the one playing.
    p.set_repeat_mode(RepeatMode::ONE);
    p.seek_to(900.0);
    until("the seek near the end", 10, || p.current_time() > 3.4).await?;
    p.play();
    until("the loop", 15, || p.is_playing() && p.current_time() < 1.0).await?;
    if p.current_index() != 1 {
        return Err(format!("looping went to item {}", p.current_index()));
    }
    p.set_repeat_mode(RepeatMode::OFF);
    p.pause();
    say("repeat one: it loops");

    // Errors by kind: a file the server doesn't have, a server that isn't there.
    p.open_uri("/no-such-clip.mkv");
    let missing = wait_error(&p, "the missing file's error").await?;
    if !matches!(missing, VideoPlayerError::SourceError { .. }) {
        return Err(format!("a missing file: {missing:?}"));
    }
    p.open_uri("http://127.0.0.1:1/clip.mkv");
    let refused = wait_error(&p, "the refused connection's error").await?;
    if !matches!(refused, VideoPlayerError::NetworkError { .. }) {
        return Err(format!("a server that isn't there: {refused:?}"));
    }
    say("errors by kind: a missing file the source's, a server not there the network's");

    // What the web check's server adds (the page's own origin at /media/, another one at KOMPOZ_MEDIA_ORIGIN).
    let Some(other) = kompoz::runtime::environment::var("KOMPOZ_MEDIA_ORIGIN") else {
        say("(no server of the check's: the headers and CORS steps skipped)");
        return Ok(());
    };
    let token = ("X-Kompoz-Token".to_string(), "media-check".to_string());
    p.open_uri("/media/auth/ornek-1.mkv");
    let refused = wait_error(&p, "the clip asked for without its header").await?;
    if !matches!(refused, VideoPlayerError::SourceError { .. }) {
        return Err(format!("without its header: {refused:?}"));
    }
    kompoz::named_args!(p.open_uri_with_headers(
        "/media/auth/ornek-1.mkv",
        [token.clone()],
        initializeplayer_state = InitialPlayerState::PAUSE
    ));
    until("the clip asked for with its header", 20, || p.has_media() && p.duration() > 3.9).await?;
    bars(&shot(&layer).await?, "the clip fetched with its header")?;
    say("a header sent: the clip a server keeps behind it plays");
    kompoz::named_args!(
        p.open_uri(format!("{other}/media/cors/ornek-1.mkv"), initializeplayer_state = InitialPlayerState::PAUSE)
    );
    until("another origin's clip", 20, || p.has_media() && p.duration() > 3.9).await?;
    bars(&shot(&layer).await?, "another origin's clip served with CORS")?;
    say("another origin's clip, served with CORS: played and drawn");
    kompoz::named_args!(
        p.open_uri(format!("{other}/media/plain/ornek-1.mkv"), initializeplayer_state = InitialPlayerState::PAUSE)
    );
    until("another origin's clip without CORS", 20, || p.has_media() && p.duration() > 3.9).await?;
    say("another origin's clip without CORS: it plays (its picture the browser's alone)");
    Ok(())
}

/// The check: a player in a surface recorded into a layer (what the steps read back), the steps, then the end.
#[kompozable]
pub fn MediaCheck() {
    let player = remember_video_player_state();
    let layer = remember_graphics_layer();
    let (p, l) = (player.clone(), layer.clone());
    LaunchedEffect((), async move {
        let result = steps(p.clone(), l).await;
        // (stage 17 V6b: then the browser's media session, on the same playback)
        let result = match result {
            Ok(()) => super::session::steps(p.playback()).await,
            failed => failed,
        };
        match result {
            Ok(()) => say("passed"),
            Err(why) => say(&format!("FAILED: {why}")),
        }
        exit_application();
    });
    let recorded = layer.clone();
    Column(
        content = move || {
            VideoPlayerSurface(
                player.clone(),
                modifier = Modifier.size_wh(240.dp(), 135.dp()).draw_with_content({
                    let layer = recorded.clone();
                    move |scope| {
                        let s = scope.size();
                        let size = IntSize::new(s.width.round() as i32, s.height.round() as i32);
                        scope.record_with(&layer, size, |inner| inner.draw_content());
                        scope.draw_layer(&layer);
                    }
                }),
            );
        },
    );
}
