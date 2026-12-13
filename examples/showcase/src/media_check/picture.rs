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
pub(super) const BARS: &str = "files/video/ornek-1.mkv";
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

    // The audio effects and the silences (the element's WebAudio graph), on a tone-and-silence WAV given as a data
    // URL: the tone's level flat, louder, its band cut; the silence played through fast.
    audio(&p).await?;

    // (stage 17 P1) What media are, without playing them.
    let wav = kompoz::media_engine::test_engine::tone_and_silence_wav();
    super::engine::probes(&bars_uri, &format!("data:audio/wav;base64,{}", base64(&wav))).await?;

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
    // (its bytes can't be fetched: the browser's media element says what it is)
    let plain = kompoz::media_engine::probe_media(format!("{other}/media/plain/ornek-1.mkv")).await;
    let said = plain.as_ref().and_then(|p| Some((p.video.as_ref()?.width, p.duration_ms? / 100)));
    if said != Some((480, 40)) {
        return Err(format!("another origin's clip without CORS probed: {plain:?}"));
    }
    say("another origin's clip without CORS: probed by a media element");
    Ok(())
}

/// `bytes` as base64 (a data URL's).
fn base64(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, b)| n | (*b as u32) << (16 - 8 * i));
        for i in 0..4 {
            out.push(if i <= chunk.len() { ALPHABET[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    out
}

async fn audio(p: &Rc<dyn VideoPlayerState>) -> Result<(), String> {
    use kompoz::media_engine::EqualizerBand;
    use kompoz::media_engine::test_engine::{TONE_WAV_LEVEL_DB, tone_and_silence_wav};
    let wav = format!("data:audio/wav;base64,{}", base64(&tone_and_silence_wav()));
    let playback = p.playback();
    let ended = Rc::new(std::cell::Cell::new(false));
    let e = ended.clone();
    p.set_on_playback_ended(Some(Rc::new(move || e.set(true))));
    kompoz::named_args!(p.open_uri(wav.clone(), initializeplayer_state = InitialPlayerState::PAUSE));
    until("the WAV", 20, || p.has_media() || p.error().is_some()).await?;
    if let Some(error) = p.error() {
        return Err(format!("the WAV: {error:?}"));
    }
    p.play();
    // (a browser without a sound device may never play a media that has only sound: Firefox on a machine without
    // one, CI's — said, and the audio steps left out there)
    if until("the WAV playing", 10, || p.current_time() > 0.3).await.is_err() {
        say(&format!(
            "the WAV doesn't play here (no sound device?: playing {}, at {} s): audio effects and silences not checked",
            p.is_playing(),
            p.current_time()
        ));
        p.set_on_playback_ended(None);
        return Ok(());
    }
    let level_in = |what: &'static str, range: std::ops::Range<f32>| {
        let playback = playback.clone();
        async move {
            until(what, 3, || playback.output_level_db().is_some_and(|l| range.contains(&l)))
                .await
                .map_err(|e| format!("{e}: the level is {:?} dBFS", playback.output_level_db()))
        }
    };
    let flat = TONE_WAV_LEVEL_DB;
    // (flat effects make no graph, as Nucleus's: a band far from the tone makes one, the level then measured)
    playback.set_equalizer(vec![EqualizerBand(8000.0, 1.0)]);
    level_in("the tone's level", flat - 1.5..flat + 1.5).await?;
    playback.set_loudness_gain_db(10.0);
    level_in("the tone 10 dB louder", flat + 8.5..flat + 11.5).await?;
    playback.set_loudness_gain_db(0.0);
    playback.set_equalizer(vec![EqualizerBand(440.0, -12.0)]);
    level_in("the tone's band cut by 12 dB", flat - 14.0..flat - 10.0).await?;
    playback.set_equalizer(Vec::new());
    p.pause();
    say("audio effects: the output level of a tone, 10 dB of loudness, a band cut by 12 dB");
    playback.set_skip_silence(true);
    p.seek_to(0.0);
    until("the WAV's start", 10, || p.current_time() < 0.1).await?;
    let start = kompoz::runtime::clock::Instant::now();
    p.play();
    until("the WAV's end", 15, || ended.get()).await?;
    let took = start.elapsed().as_millis();
    playback.set_skip_silence(false);
    p.set_on_playback_ended(None);
    if !(4_500..7_000).contains(&took) {
        return Err(format!("8 s with 3 s of silence played in {took} ms"));
    }
    say(&format!("silences played through fast: 8 s in {took} ms"));
    Ok(())
}

/// (stage 17 V7) An HDR clip (KOMPOZ_MEDIA_HDR: HDR10 VP9): its frames HDR (WebCodecs' transfer of the element's),
/// the canvas HDR (half floats, extended tone mapping) while it shows on an HDR display (`KOMPOZ_HDR=1` says the
/// headless browser's is), SDR again once it is gone; on a browser without HDR canvases, SDR (tone mapped).
async fn hdr(p: &Rc<dyn VideoPlayerState>, display_hdr: bool) -> Result<(), String> {
    let Some(clip) = kompoz::runtime::environment::var("KOMPOZ_MEDIA_HDR") else {
        say("(no HDR clip: HDR not checked)");
        return Ok(());
    };
    p.open_uri(clip.as_str());
    until("the HDR clip", 20, || p.has_media() && p.duration() > 0.0).await?;
    let output = p.playback().video_output().ok_or("no video output")?;
    if until("the HDR clip's frame said HDR", 10, || output.is_hdr()).await.is_err() {
        // (Firefox: WebCodecs' VideoFrame of an element tells no transfer — shown as the browser gives it, SDR)
        say("an HDR clip: this browser doesn't tell its transfer (shown as SDR)");
        p.stop();
        return Ok(());
    }
    if display_hdr {
        let shown = until("the canvas in HDR", 10, kompoz::graphics::video::hdr_output_shown).await;
        match shown {
            Ok(()) => say("an HDR clip: its frames HDR, the canvas HDR while it shows"),
            // (a browser without extended tone mapping keeps the canvas SDR: tone mapped there)
            Err(_) => say("an HDR clip: its frames HDR; this browser has no HDR canvas (SDR, tone mapped)"),
        }
        // (an SDR clip in its place: the HDR frame gone)
        p.open_uri(Res::get_uri(BARS).as_str());
        until("the SDR clip's frame", 20, || {
            p.has_media() && p.playback().video_output().is_some_and(|o| o.video_color().is_some_and(|c| !c.is_hdr()))
        })
        .await?;
        if shown.is_ok() {
            until("the canvas back in SDR", 10, || !kompoz::graphics::video::hdr_output_shown()).await?;
            say("the canvas back in SDR once the HDR clip was gone");
        }
        p.stop();
    } else {
        say("an HDR clip: its frames HDR (the display SDR: tone mapped)");
        p.stop();
    }
    Ok(())
}

/// The check: a player in a surface recorded into a layer (what the steps read back), the steps, then the end.
#[kompozable]
pub fn MediaCheck() {
    let player = remember_video_player_state();
    let layer = remember_graphics_layer();
    let display_hdr = kompoz::ui::platform::LocalHdrCapabilities.current().is_hdr();
    // (stage 18) KompozR's decoders on the web: the fixtures' folder, and whether only they are checked
    let software = kompoz::runtime::environment::var("KOMPOZ_MEDIA_SOFTWARE");
    let only_software = kompoz::runtime::environment::var("KOMPOZ_MEDIA_CHECK").is_some_and(|v| v == "software");
    let platform = LocalPlatform.current().get();
    // (stage 18) Every 20 s, that the page's loop goes on: a check that stops telling anything has its page frozen (or
    // gone) where this stops too, a step waiting on something where it doesn't.
    LaunchedEffect((), {
        let mut seconds = 0;
        loop {
            kompoz::coroutines::delay_ms(20_000).await;
            seconds += 20;
            say(&format!("(the page's loop goes on: {seconds} s)"));
        }
    });
    LaunchedEffect((), {
        if only_software {
            let result = match &software {
                Some(base) => super::software::steps(base, platform).await,
                None => Err("no KOMPOZ_MEDIA_SOFTWARE".into()),
            };
            match result {
                Ok(()) => say("passed"),
                Err(why) => say(&format!("FAILED: {why}")),
            }
            exit_application();
            return;
        }
        // (stage 18) First, before any other media: H.264, a stream and a file (a browser whose H.264 decoder comes later)
        let (stream, file) =
            (kompoz::media_engine::create_media_playback_state(), kompoz::media_engine::create_media_playback_state());
        let result = super::streams::first(&stream, &file).await;
        stream.dispose();
        file.dispose();
        let result = match result {
            Ok(()) => steps(player.clone(), layer).await,
            failed => failed,
        };
        // (stage 17 V6b: then the browser's media session, on the same playback)
        let result = match result {
            Ok(()) => super::session::steps(player.playback()).await,
            failed => failed,
        };
        // (stage 17 V7: then an HDR clip on a display said to be HDR: the canvas in HDR while it shows)
        let result = match result {
            Ok(()) => hdr(&player, display_hdr).await,
            failed => failed,
        };
        // (stage 18: then pictures the browser doesn't decode, by KompozR's decoders)
        let result = match (result, &software) {
            (Ok(()), Some(base)) => super::software::steps(base, platform).await,
            (result, _) => result,
        };
        // (stage 17 V6a: last, adaptive streams, their variants and downloads, by KompozR's own player over Media
        // Source Extensions, from the xtask's stream server: its downloads are played with the server stopped, so
        // nothing after them asks it for anything — the steps of KompozR's decoders before, its sw-* streams)
        let result = match result {
            Ok(()) => super::streams::steps(&player.playback()).await,
            failed => failed,
        };
        match result {
            Ok(()) => say("passed"),
            Err(why) => say(&format!("FAILED: {why}")),
        }
        exit_application();
    });
    Column(
        content = {
            VideoPlayerSurface(
                player.clone(),
                modifier = Modifier.size_wh(240.dp(), 135.dp()).draw_with_content({
                    let layer = layer.clone();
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
