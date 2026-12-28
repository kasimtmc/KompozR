//! A check of the platform's media engine (`KOMPOZ_MEDIA_CHECK=1`, or a file `kompoz-media-check` in the app's files
//! on Android: `cargo xtask android media-check`), the showcase's bundled clips played by a `MediaPlaybackState` as
//! an app's would be — ready with their size and length, a frame of the picture, the audio tracks and one chosen,
//! the position moving, an exact seek landing on its frame, the speed with the pitch, a native loop, a playlist going
//! on gaplessly into its next clip, the end, a thumbnail, the statistics, errors by kind (a missing file, a refused
//! connection); with a fixture (`KOMPOZ_MEDIA_FIXTURE` or a file `kompoz-media-fixture.mkv`: VP8 with a key frame
//! every 500 ms and Turkish SubRip subtitles, as the xtask makes it with ffmpeg) its subtitle cues and a key-frame
//! seek; with a server (`KOMPOZ_MEDIA_SERVER` or a file `kompoz-media-server`: its URL, the xtask's, which refuses
//! any request without the header `X-Kompoz-Check: v2`) the headers on every HTTP request; the audio effects (the
//! output level of a tone flat, louder, a band cut) and silences skipped, on a WAV written then. Each step logged
//! ("kompoz: media check: …"), then "passed" or "FAILED", and the app quits.
//!
//! (stage 17 V8) On Android, `KOMPOZ_MEDIA_ENGINE` (or a file `kompoz-media-engine`: `mediacodec` or `exoplayer`)
//! picks the engine the check runs (`cargo xtask android media-check --engine mediacodec`): KompozR's own MediaCodec
//! engine runs the same steps, and a few of its own — a media opened from a file descriptor (an "open with"), the
//! speed with the pitch kept (its own time stretching) — while adaptive streams and downloads stay ExoPlayer's.

use super::say;
use crate::Res;
use kompoz::coroutines::delay_ms;
use kompoz::media_engine::test_engine::{self, TONE_WAV_LEVEL_DB};
use kompoz::media_engine::{
    AndroidEngine, EqualizerBand, InitialPlayerState, MediaItem, MediaPlaybackState, RepeatMode, SeekMode, TrackType,
    VideoPlayerError, create_media_playback_state, default_android_engine, set_default_android_engine,
};
use kompoz::prelude::*;
use kompoz::video::VideoBitmap;
use std::cell::Cell;
use std::rc::Rc;
// (the runtime's clock: std's has none on the web, where the stream steps run too)
use kompoz::runtime::clock::Instant;
use std::time::Duration;

/// An option of the check: its variable's value, else its file's (relative: the app's files on Android), if any.
pub(super) fn option(variable: &str, file: &str, content: bool) -> Option<String> {
    if let Some(v) = kompoz::runtime::environment::var(variable).filter(|v| !v.is_empty()) {
        return Some(v);
    }
    let path = std::path::Path::new(file);
    if !path.exists() {
        return None;
    }
    if content {
        std::fs::read_to_string(path).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
    } else {
        std::fs::canonicalize(path).ok().map(|p| p.to_string_lossy().into_owned())
    }
}

/// Until `done`, at most `ms` milliseconds; whether it was done.
pub(super) async fn until(ms: u64, done: impl Fn() -> bool) -> bool {
    let start = Instant::now();
    loop {
        if done() {
            return true;
        }
        if start.elapsed() > Duration::from_millis(ms) {
            return false;
        }
        delay_ms(20).await;
    }
}

macro_rules! ensure {
    ($cond:expr, $($why:tt)+) => {
        if !$cond {
            return Err(format!($($why)+));
        }
    };
}

/// The check: the engine's steps, then the verdict and the app's end.
#[kompozable]
pub fn MediaCheck() {
    // (stage 17 V8) The engine asked for, for every state made from now on.
    let player = remember({
        if let Some(engine) = option("KOMPOZ_MEDIA_ENGINE", "kompoz-media-engine", true) {
            let engine = if engine == "mediacodec" { AndroidEngine::MediaCodec } else { AndroidEngine::ExoPlayer };
            set_default_android_engine(engine);
        }
        Rc::new(create_media_playback_state())
    });
    // (what reads a decoder's frame back: the app's own renderer, which imports it as it would draw it)
    let platform = LocalPlatform.current().get();
    // (stage 17 V7) A frame shown in the window (the HDR step's), drawn again as `tick` changes.
    let shown =
        remember(Shown { bitmap: Default::default(), tick: mutable_state_of(0u64), native: Rc::new(Cell::new(0)) });
    let display_hdr = kompoz::ui::platform::LocalHdrCapabilities.current().is_hdr();
    LaunchedEffect((), {
        match steps(&player, platform, &shown, display_hdr).await {
            Ok(()) => say("passed"),
            Err(why) => say(&format!("FAILED: {why}")),
        }
        player.dispose();
        exit_application();
    });
    Text("KompozR media check");
    let drawn = shown.clone();
    Box(modifier = Modifier.fill_max_size().draw_behind(move |d| {
        let _ = drawn.tick.get();
        if let Some(image) = drawn.bitmap.borrow().as_ref() {
            let all = Rect::new(0.0, 0.0, image.width() as f32, image.height() as f32);
            d.draw_image_rect(
                image,
                IntOffset::Zero,
                IntSize::new(image.width(), image.height()),
                IntOffset::Zero,
                IntSize::new(all.width() as i32, all.height() as i32),
            );
        }
    }));
    // (stage 17 V7) Android: a SurfaceView of the system's (an AndroidExternalSurface), for the native layer's step.
    if cfg!(target_os = "android") {
        use kompoz::foundation::external_surface::AndroidExternalSurface;
        let native = shown.native.clone();
        AndroidExternalSurface(
            modifier = Modifier.size_wh(160.dp(), 90.dp()),
            on_init = |scope| {
                let native = native.clone();
                scope.on_surface(move |_, surface, _, _| {
                    let native = native.clone();
                    async move {
                        native.set(surface.java_surface() as usize);
                        let gone = native.clone();
                        surface.on_destroyed(move |_| gone.set(0));
                    }
                });
            },
        );
    }
}

/// A frame the check shows in its window.
#[derive(Clone)]
pub(super) struct Shown {
    bitmap: Rc<std::cell::RefCell<Option<kompoz::graphics::ImageBitmap>>>,
    tick: MutableState<u64>,
    /// Android's external surface (its `android.view.Surface`), 0 while there is none.
    native: Rc<Cell<usize>>,
}

impl Shown {
    /// Shows `frame` (none: nothing).
    fn show(&self, frame: Option<std::sync::Arc<kompoz::media_engine::GpuVideoFrame>>) {
        use kompoz::graphics::{ImageBitmap, ImageBitmapConfig, colorspace::ColorSpaces};
        *self.bitmap.borrow_mut() = frame.map(|frame| {
            let (w, h) = frame.display_size;
            let bitmap = ImageBitmap::new(w, h, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
            bitmap.show_video_frame(frame);
            bitmap
        });
        self.tick.set(self.tick.get() + 1);
    }
}

/// Opens `uri` paused (with `headers`), until it is ready or failed.
pub(super) async fn open(p: &MediaPlaybackState, uri: &str, headers: Vec<(String, String)>) -> Result<(), String> {
    p.clear_error();
    kompoz::named_args!(p.open_uri_with_headers(uri, headers, initializeplayer_state = InitialPlayerState::PAUSE));
    until(10_000, || p.error().is_some() || (p.has_media() && !p.is_loading())).await;
    match p.error() {
        Some(e) => Err(format!("{uri}: {e:?}")),
        None if p.has_media() => Ok(()),
        None => Err(format!("{uri}: not ready in 10 s")),
    }
}

/// How far the position goes once a player plays, not just past a seek's landing (ExoPlayer moves it a few
/// milliseconds there and holds it while a Bluetooth output starts).
const PLAYING_MS: i64 = 100;

/// Played from 500 ms at the speed set, then paused and back at 1×: how much media went by in how long once it
/// played, and how long it took to play. The start isn't counted: a sound output's own start goes first
/// (Bluetooth headphones' takes about half a second, through which ExoPlayer holds the position — a few
/// milliseconds past the seek's — until the sound comes out), so the speed is measured once the position went
/// [`PLAYING_MS`] on; 2 s without that fails the step as a stall rather than a slow speed.
async fn twice_as_fast(p: &MediaPlaybackState) -> Result<(i64, i64, i64), String> {
    seek(p, 500).await;
    let (from, asked) = (p.position_ms(), Instant::now());
    p.play();
    let playing = until(2_000, || p.position_ms() >= from + PLAYING_MS).await;
    let started = asked.elapsed().as_millis() as i64;
    if !playing {
        p.pause();
        p.set_playback_speed(1.0);
        return Err(format!("at 2×, the position went from {from} to {} ms in {started} ms", p.position_ms()));
    }
    let (at, start) = (p.position_ms(), Instant::now());
    delay_ms(1200).await;
    let (moved, took) = (p.position_ms() - at, start.elapsed().as_millis() as i64);
    p.pause();
    p.set_playback_speed(1.0);
    Ok((moved, took, started))
}

/// Seeks to `ms`, paused, and waits for the seek to finish (the position settled).
pub(super) async fn seek(p: &MediaPlaybackState, ms: i64) {
    p.seek_to_millis(ms);
    delay_ms(300).await;
    until(3_000, || !p.is_loading()).await;
    delay_ms(300).await;
}

/// The frame `output` was handed last as RGBA at the size it is shown at (stage 17 V7): a decoder's frame drawn by
/// the app's renderer and read back (its buffer imported as for the screen), one in memory as it is.
pub(super) async fn picture(
    platform: &Rc<dyn kompoz::ui::platform::PlatformCallbacks>,
    output: &kompoz::media_engine::VideoOutput,
) -> Option<(i32, i32, Vec<u8>, &'static str)> {
    use kompoz::graphics::{FilterQuality, ImageBitmap, ImageBitmapConfig, Rect, Size, colorspace::ColorSpaces};
    use kompoz::media_engine::{OutputChange, VideoBuffer};
    let frame = match output.take_change()? {
        OutputChange::Frame(f) => return Some((f.width, f.height, f.rgba, "RGBA in memory")),
        OutputChange::Video(frame) => frame,
        OutputChange::Cleared => return None,
    };
    let kind = match frame.buffer {
        VideoBuffer::Planes { .. } => "planes in memory",
        VideoBuffer::DmaBuf { .. } => "dmabuf",
        VideoBuffer::AndroidHardwareBuffer { .. } => "AHardwareBuffer",
        VideoBuffer::D3D11Texture { .. } => "D3D11 texture",
        VideoBuffer::IoSurface { .. } => "IOSurface",
        VideoBuffer::Web { .. } => "the page's element",
        VideoBuffer::Cuda { .. } => "CUDA memory",
    };
    let (w, h) = frame.display_size;
    let bitmap = ImageBitmap::new(w, h, ImageBitmapConfig::Argb8888, false, &ColorSpaces::Srgb);
    bitmap.show_video_frame(frame);
    let got: Rc<std::cell::RefCell<Option<Option<ImageBitmap>>>> = Rc::default();
    let g = got.clone();
    let all = Rect::new(0.0, 0.0, w as f32, h as f32);
    platform.render_image_async(
        Size::new(w as f32, h as f32),
        &move |c| c.draw_image(&bitmap, all, all, 1.0, FilterQuality::None),
        Box::new(move |image| *g.borrow_mut() = Some(image)),
    );
    until(5_000, || got.borrow().is_some()).await;
    let image = got.borrow_mut().take().flatten()?;
    Some((image.width(), image.height(), image.pixels().to_vec(), kind))
}

/// (stage 17 P1) `probe_media`: the bundled `clip` (an asset, a blob of the page's), a `wav` (KompozR's own reader
/// doesn't know it: the platform's extractor or a session says), a file descriptor on Android, the servers' clips with
/// their headers (an MPEG-TS file too, where the platform reads one), the advanced-colour fixtures; none for what
/// can't be read.
pub(super) async fn probes(clip: &str, wav: &str) -> Result<(), String> {
    use kompoz::media_engine::{DynamicRange, LogCurve, MediaProbe, probe_media};
    use kompoz::runtime::kt::KtMap;
    let is_clip = |probe: Option<MediaProbe>, what: &str| -> Result<(), String> {
        let probe = probe.ok_or(format!("{what}: not probed"))?;
        let video = probe.video.as_ref().ok_or(format!("{what}: no video: {probe:?}"))?;
        let languages: Vec<_> = probe.audio_tracks.iter().map(|t| t.language.as_deref().unwrap_or("")).collect();
        ensure!(
            (video.width, video.height) == (480, 270)
                && probe.duration_ms.is_some_and(|ms| (3900..=4100).contains(&ms))
                && languages == ["en", "fr"]
                && probe.subtitle_tracks.len() == 1,
            "{what}: {probe:?}"
        );
        Ok(())
    };
    is_clip(probe_media(clip).await, "the bundled clip's probe")?;
    #[cfg(target_os = "android")]
    if let Some(fixture) = option("KOMPOZ_MEDIA_FIXTURE", "kompoz-media-fixture.mkv", false) {
        use std::os::fd::AsRawFd;
        let file = std::fs::File::open(&fixture).map_err(|e| format!("{fixture}: {e}"))?;
        let probe = probe_media(format!("fd:{}", file.as_raw_fd())).await;
        let said = probe.as_ref().and_then(|p| Some((p.video.as_ref()?.width, p.subtitle_tracks.len())));
        ensure!(said == Some((320, 1)), "a descriptor's probe: {probe:?}");
    }
    let sound = probe_media(wav).await.ok_or("the WAV: not probed")?;
    ensure!(
        sound.video.is_none()
            && sound.duration_ms.is_some_and(|ms| (7900..=8100).contains(&ms))
            && sound.audio_tracks.len() == 1,
        "the WAV's probe: {sound:?}"
    );
    let header: KtMap<String, String> = [("X-Kompoz-Check".to_string(), "v2".to_string())].into_iter().collect();
    if let Some(server) = option("KOMPOZ_MEDIA_STREAMS", "kompoz-media-streams", true) {
        let dash = kompoz::named_args!(probe_media(format!("{server}/dash-sidx.mp4"), headers = header.clone())).await;
        ensure!(dash.as_ref().is_some_and(|p| p.duration_ms == Some(3000)), "a fragmented MP4's probe: {dash:?}");
        let refused = probe_media(format!("{server}/dash-sidx.mp4")).await;
        ensure!(refused.is_none(), "without its header: {refused:?}");
        // (browsers play none)
        if cfg!(target_os = "android") {
            let ts = kompoz::named_args!(probe_media(format!("{server}/ts-0.ts"), headers = header)).await;
            let video = ts.as_ref().and_then(|p| p.video.as_ref());
            let said = video.map(|v| (v.width, v.height, v.mime_type.as_deref(), v.bit_depth));
            ensure!(said == Some((320, 240, Some("video/avc"), Some(8))), "an MPEG-TS file's probe: {ts:?}");
        }
    }
    if let Some(base) = option("KOMPOZ_MEDIA_ADVANCED", "kompoz-media-advanced", true) {
        for (name, range, log) in [
            ("log.webm", DynamicRange::Sdr, Some(LogCurve::SLog3)),
            ("dv-p5.mp4", DynamicRange::DolbyVision { profile: 5, compatibility_id: 0 }, None),
            ("hdr10plus.mp4", DynamicRange::Hdr10Plus, None),
        ] {
            let probe = probe_media(format!("{base}{name}")).await;
            let said = probe.as_ref().and_then(|p| p.video.as_ref()).map(|v| (v.dynamic_range, v.log_curve));
            ensure!(said == Some((range, log)), "{name}'s probe: {probe:?}");
        }
    }
    let missing = probe_media("/kompoz-media-check/missing.mkv").await;
    ensure!(missing.is_none(), "a missing file's probe: {missing:?}");
    say("media probed without playing them");
    Ok(())
}

async fn steps(
    p: &MediaPlaybackState,
    platform: Rc<dyn kompoz::ui::platform::PlatformCallbacks>,
    shown: &Shown,
    display_hdr: bool,
) -> Result<(), String> {
    // (stage 17 V8) Which engine runs: KompozR's own MediaCodec engine has steps of its own.
    let mediacodec = cfg!(target_os = "android") && default_android_engine() == AndroidEngine::MediaCodec;
    say(if mediacodec { "engine: MediaCodec (KompozR's own)" } else { "engine: the platform's default" });
    // (stage 18) KompozR's own decoders in the engine, where the xtask gave their fixtures.
    if let Some(base) = option("KOMPOZ_MEDIA_OWN", "kompoz-media-own", true) {
        super::own::steps(&base, &platform, mediacodec).await?;
    }
    let clip1 = Res::get_uri(format!("files/video/ornek-1.{}", crate::clip_extension()));
    let clip2 = Res::get_uri(format!("files/video/ornek-2.{}", crate::clip_extension()));
    let ended = Rc::new(Cell::new(0));
    let changed = Rc::new(Cell::new(-1));
    let (e, c) = (ended.clone(), changed.clone());
    p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
    p.set_on_item_changed(Some(Rc::new(move |index| c.set(index))));

    // Ready: its length and its picture's size.
    open(p, &clip1, Vec::new()).await?;
    ensure!((3900..=4100).contains(&p.duration_ms()), "the first clip's length: {} ms", p.duration_ms());
    ensure!((p.video_width(), p.video_height()) == (480, 270), "its size: {}x{}", p.video_width(), p.video_height());
    say(&format!("ready: {} ms, {}x{}", p.duration_ms(), p.video_width(), p.video_height()));

    // A frame of the picture (the paused player's first): the colour bars, of its size.
    let output = p.video_output().ok_or("no video output")?;
    ensure!(until(5_000, || output.generation() > 0).await, "no frame in 5 s");
    let (width, height, rgba, kind) = picture(&platform, &output).await.ok_or("a frame published, then gone")?;
    // (stage 17 V7) Android: the decoder's own buffer where the renderer imports them, imported indeed.
    if cfg!(target_os = "android") && kompoz::video::video_imports().android_hardware_buffers {
        ensure!(kind == "AHardwareBuffer", "the renderer imports hardware buffers, but the frame came as {kind}");
        ensure!(!kompoz::video::import_failed(), "the renderer couldn't import the decoder's buffer");
    }
    ensure!((width, height) == (480, 270), "the frame's size: {width}x{height}");
    let row = &rgba[(height as usize / 2) * width as usize * 4..][..width as usize * 4];
    let mut colours: Vec<&[u8]> = row.as_chunks::<4>().0.iter().map(|px| &px[..3]).collect();
    colours.sort();
    colours.dedup_by(|a, b| a.iter().zip(b.iter()).all(|(x, y)| x.abs_diff(*y) < 24));
    ensure!(colours.len() >= 5, "the frame isn't the colour bars: {} colours in its middle row", colours.len());
    // (the bars themselves: a decoder's buffer read through the wrong conversion still has five colours. The emulator's
    // driver reads its decoders' chroma in the wrong layout: of its buffers only white is right there.)
    let emulator =
        std::process::Command::new("getprop").arg("ro.boot.qemu").output().is_ok_and(|o| o.stdout.starts_with(b"1"));
    for (name, x, want) in [
        ("white", 30, [253, 253, 253]),
        ("yellow", 100, [250, 252, 0]),
        ("green", 240, [0, 252, 0]),
        ("red", 400, [252, 0, 0]),
    ]
    .into_iter()
    .take(if emulator && kind == "AHardwareBuffer" { 1 } else { 4 })
    {
        let px = &rgba[(60 * width as usize + x) * 4..][..3];
        let off = (0..3).map(|c| (px[c] as i32 - want[c]).abs()).max().unwrap_or(0);
        ensure!(off <= 80, "the {name} bar is {px:?}, not {want:?}");
    }
    say(&format!("a frame: {width}x{height} ({kind}), the colour bars ({} colours in its middle row)", colours.len()));

    // The audio tracks (English and French), the French one chosen.
    let audio = |p: &MediaPlaybackState| -> Vec<_> {
        p.tracks().into_iter().filter(|t| t.r#type == TrackType::AUDIO).collect()
    };
    ensure!(until(3_000, || audio(p).len() == 2).await, "audio tracks: {:?}", p.tracks());
    let french = audio(p).into_iter().find(|t| t.language.as_deref() == Some("fr")).ok_or("no French track")?;
    p.select_track(&french);
    let chosen = until(3_000, || audio(p).iter().any(|t| t.language.as_deref() == Some("fr") && t.selected)).await;
    ensure!(chosen, "the French track wasn't chosen: {:?}", audio(p));
    say("the French audio track chosen");

    // Playing: the position moves, frames are shown.
    p.play();
    ensure!(until(5_000, || p.position_ms() > 700).await, "the position didn't move: {} ms", p.position_ms());
    ensure!(p.is_playing(), "not playing");
    p.pause();
    let stats = p.stats();
    ensure!(stats.rendered_frames > 5, "frames shown: {stats:?}");
    say(&format!("playing: {stats:?}"));

    // An exact seek: the frame containing the position, the position the one asked for.
    p.set_seek_mode(SeekMode::EXACT);
    seek(p, 2000).await;
    ensure!((1999..=2034).contains(&p.position_ms()), "an exact seek to 2000 ms is at {} ms", p.position_ms());
    say(&format!("an exact seek: {} ms", p.position_ms()));

    // The speed, the pitch with it: twice as fast.
    p.set_preserves_pitch(false);
    p.set_playback_speed(2.0);
    let (moved, took, started) = twice_as_fast(p).await?;
    p.set_preserves_pitch(true);
    ensure!(moved * 10 > took * 15, "at 2×, {moved} ms of media in {took} ms (started after {started} ms)");
    say(&format!("at 2×: {moved} ms of media in {took} ms (started after {started} ms)"));

    // (stage 17 V8) The speed with the pitch kept (the MediaCodec engine's own time stretching): the position moves
    // as fast, the sound goes on.
    if mediacodec {
        p.set_preserves_pitch(true);
        p.set_playback_speed(2.0);
        let (moved, took, started) = twice_as_fast(p).await?;
        ensure!(moved * 10 > took * 15, "at 2× with the pitch kept, {moved} ms of media in {took} ms");
        say(&format!("at 2× with the pitch kept: {moved} ms of media in {took} ms (started after {started} ms)"));
    }

    // A native loop: past the end, back to the start, still playing, never ended.
    p.set_repeat_mode(RepeatMode::ONE);
    seek(p, 3300).await;
    p.play();
    let near_end = Rc::new(Cell::new(false));
    let n = near_end.clone();
    let looped = until(6_000, || {
        let at = p.position_ms();
        if at > 3500 {
            n.set(true);
        }
        n.get() && at < 1500 && p.is_playing()
    })
    .await;
    p.pause();
    p.set_repeat_mode(RepeatMode::OFF);
    ensure!(looped && ended.get() == 0, "no loop (near the end: {}, ended {})", near_end.get(), ended.get());
    say("looped");

    // A playlist: the second clip gaplessly after the first, then the end.
    kompoz::named_args!(p.set_playlist(
        vec![MediaItem::new(clip1.clone()), MediaItem::new(clip2.clone())],
        start_index = 0,
        initializeplayer_state = InitialPlayerState::PAUSE
    ));
    ensure!(until(10_000, || p.has_media() && !p.is_loading()).await, "the playlist isn't ready");
    seek(p, 3300).await;
    p.play();
    ensure!(until(6_000, || changed.get() == 1 && p.current_index() == 1).await, "no next item: {}", changed.get());
    ensure!(until(3_000, || audio(p).len() == 1).await, "the second clip's tracks: {:?}", p.tracks());
    say(&format!("the playlist's next item: {} ms", p.duration_ms()));
    ensure!(until(7_000, || ended.get() > 0).await, "no end");
    ensure!(!p.is_playing(), "playing after the end");
    say("ended");

    // A thumbnail, apart from the player.
    let thumbnail = kompoz::named_args!(kompoz::media_player::load_video_thumbnail(clip1.clone(), 1000)).await;
    let thumbnail = thumbnail.ok_or("no thumbnail")?;
    ensure!(
        (thumbnail.width(), thumbnail.height()) == (320, 180),
        "the thumbnail: {}x{}",
        thumbnail.width(),
        thumbnail.height()
    );
    say("a thumbnail: 320x180");

    // Errors by kind.
    let missing = open(p, "/kompoz-media-check/missing.mkv", Vec::new()).await;
    ensure!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })), "a missing file: {missing:?}");
    let refused = open(p, "http://127.0.0.1:9/clip.mkv", Vec::new()).await;
    ensure!(matches!(p.error(), Some(VideoPlayerError::NetworkError { .. })), "a refused connection: {refused:?}");
    say("errors: a missing file is the source's, a refused connection the network's");

    // The fixture: subtitle cues, a key-frame seek.
    if let Some(fixture) = option("KOMPOZ_MEDIA_FIXTURE", "kompoz-media-fixture.mkv", false) {
        open(p, &fixture, Vec::new()).await?;
        let text = |p: &MediaPlaybackState| p.tracks().into_iter().find(|t| t.r#type == TrackType::TEXT);
        ensure!(until(3_000, || text(p).is_some()).await, "no subtitle track: {:?}", p.tracks());
        let subtitles = text(p).ok_or("no subtitle track")?;
        ensure!(subtitles.language.as_deref() == Some("tr"), "the subtitles' language: {subtitles:?}");
        p.select_track(&subtitles);
        seek(p, 300).await;
        p.play();
        let shown = until(4_000, || p.cues().iter().any(|c| c.contains("Merhaba"))).await;
        p.pause();
        ensure!(shown, "no cue: {:?}", p.cues());
        p.clear_track_selection(TrackType::TEXT);
        ensure!(until(2_000, || p.cues().is_empty()).await, "cues after the subtitles were turned off");
        say("subtitle cues");
        p.set_seek_mode(SeekMode::CLOSEST_SYNC);
        seek(p, 1300).await;
        let at = p.position_ms();
        p.set_seek_mode(SeekMode::EXACT);
        ensure!(at % 500 <= 34 || at % 500 >= 466, "a key-frame seek to 1300 ms is at {at} ms");
        say(&format!("a key-frame seek: {at} ms"));
    } else {
        say("no fixture: subtitle cues and key-frame seeks not checked");
    }

    // (stage 17 V8) A media given as a file descriptor (what an "open with" from another app passes: `fd:N`).
    #[cfg(unix)]
    if mediacodec && let Some(fixture) = option("KOMPOZ_MEDIA_FIXTURE", "kompoz-media-fixture.mkv", false) {
        use std::os::fd::AsRawFd;
        let file = std::fs::File::open(&fixture).map_err(|e| format!("{fixture}: {e}"))?;
        let opened = open(p, &format!("fd:{}", file.as_raw_fd()), Vec::new()).await;
        // (ours closed: the engine reads a duplicate of its own)
        drop(file);
        opened?;
        ensure!((2900..=3100).contains(&p.duration_ms()), "the fixture by its descriptor: {} ms", p.duration_ms());
        p.play();
        ensure!(until(5_000, || p.position_ms() > 700).await, "by its descriptor the position didn't move");
        p.pause();
        say("a media opened from a file descriptor");
    }

    // The server: the headers on every request (it refuses a request without them).
    if let Some(server) = option("KOMPOZ_MEDIA_SERVER", "kompoz-media-server", true) {
        let url = format!("{server}/clip.mkv");
        open(p, &url, vec![("X-Kompoz-Check".into(), "v2".into())]).await?;
        p.play();
        ensure!(until(5_000, || p.position_ms() > 1000).await, "over HTTP the position didn't move");
        seek(p, 2500).await;
        p.pause();
        ensure!(p.error().is_none(), "over HTTP: {:?}", p.error());
        let refused = open(p, &url, Vec::new()).await;
        ensure!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })), "without the header: {refused:?}");
        say("headers on every HTTP request");
    } else {
        say("no server: HTTP headers not checked");
    }

    // (stage 20) A live stream served as one fragmented MP4 (H.264 and AAC) in chunks, with no length and no ranges,
    // each fragment sent as its time comes (the xtask's live server, which fails the check for a request with a
    // range): it plays as it arrives, its duration unknown and not seekable (Media3's isCurrentMediaItemSeekable
    // false), and ends where the server closes it.
    if let Some(live) = option("KOMPOZ_MEDIA_LIVE", "kompoz-media-live", true) {
        let url = format!("{live}/live.mp4?start_ms=0");
        open(p, &url, vec![("X-Kompoz-Check".into(), "v2".into())]).await?;
        ensure!(p.duration_ms() <= 0, "the live stream's duration: {} ms", p.duration_ms());
        ensure!(!p.is_seekable(), "the live stream is seekable");
        ensure!(until(3_000, || audio(p).len() == 1).await, "the live stream's sound track: {:?}", p.tracks());
        let ended_before = ended.get();
        let rendered_before = p.stats().rendered_frames;
        p.play();
        ensure!(
            until(5_000, || p.position_ms() > 1000).await,
            "live, the position didn't move: {} ms",
            p.position_ms()
        );
        let rendered = p.stats().rendered_frames - rendered_before;
        ensure!(rendered > 10, "live, frames shown: {rendered}");
        // (a seek leaves it where it is: it isn't seekable)
        let at = p.position_ms();
        p.seek_to_millis(0);
        ensure!(p.position_ms() >= at, "live, a seek moved it to {} ms from {at} ms", p.position_ms());
        ensure!(until(10_000, || ended.get() > ended_before).await, "live, no end where the server closed it");
        ensure!(p.error().is_none(), "live: {:?}", p.error());
        say(&format!(
            "a live fragmented MP4 played as it arrived: {rendered} frames, no duration, not seekable, ended"
        ));
    } else {
        say("no live server: a live fragmented MP4 not checked");
    }

    // (stage 17 P1) What media are, without playing them.
    let wav = kompoz::runtime::environment::temp_dir().join("kompoz-media-check-probe.wav");
    std::fs::write(&wav, test_engine::tone_and_silence_wav()).map_err(|e| format!("the WAV: {e}"))?;
    probes(&clip1, &wav.to_string_lossy()).await?;

    // (stage 17 V6a) Adaptive streams, their variants and offline downloads, from the xtask's stream server (ExoPlayer's
    // alone on Android: the MediaCodec engine plays progressive media).
    if mediacodec {
        // (stage 20) Asked of the MediaCodec engine, an adaptive stream fails at once with a source error saying it is
        // ExoPlayer's (nothing read: the manifest's name tells it).
        let hls = "http://127.0.0.1:9/kompoz-media-check/master.m3u8";
        let refused = open(p, hls, Vec::new()).await;
        ensure!(
            matches!(p.error(), Some(VideoPlayerError::SourceError { ref message }) if message.contains("ExoPlayer")),
            "an HLS stream on the MediaCodec engine: {refused:?}"
        );
        say(
            "the MediaCodec engine: an HLS stream refused, saying it is ExoPlayer's; streams and downloads not checked",
        );
    } else {
        super::streams::steps(p).await?;
    }

    // The audio effects and the silences, on a tone-and-silence WAV written here: the level flat, louder, a band cut;
    // the silence skipped.
    let wav = kompoz::runtime::environment::temp_dir().join("kompoz-media-check-tone.wav");
    std::fs::write(&wav, test_engine::tone_and_silence_wav()).map_err(|e| format!("the WAV: {e}"))?;
    let wav = wav.to_string_lossy().into_owned();
    open(p, &wav, Vec::new()).await?;
    p.play();
    let level_in = |range: std::ops::Range<f32>| {
        let p = p.clone();
        async move { until(3_000, || p.output_level_db().is_some_and(|l| range.contains(&l))).await }
    };
    let flat = TONE_WAV_LEVEL_DB;
    ensure!(level_in(flat - 1.5..flat + 1.5).await, "the tone's level: {:?} dBFS", p.output_level_db());
    say(&format!("the output level: {:.1} dBFS", p.output_level_db().unwrap_or(f32::NAN)));
    p.set_loudness_gain_db(10.0);
    ensure!(level_in(flat + 8.5..flat + 11.5).await, "10 dB louder: {:?} dBFS", p.output_level_db());
    p.set_loudness_gain_db(0.0);
    p.set_equalizer(vec![EqualizerBand(440.0, -12.0)]);
    ensure!(level_in(flat - 14.0..flat - 10.0).await, "the tone's band cut: {:?} dBFS", p.output_level_db());
    p.set_equalizer(Vec::new());
    p.pause();
    say("audio effects: 10 dB of loudness, a band cut by 12 dB");
    p.set_skip_silence(true);
    seek(p, 0).await;
    let (start, ends) = (Instant::now(), ended.get());
    p.play();
    ensure!(until(12_000, || ended.get() > ends).await, "the WAV didn't end");
    let took = start.elapsed().as_millis();
    p.set_skip_silence(false);
    ensure!((4_500..6_500).contains(&took), "8 s with 3 s of silence played in {took} ms");
    say(&format!("silences skipped: 8 s played in {took} ms"));
    // (stage 17 V7) Android's native layer (media3's SurfaceView way): decoding into the system's surface, no frames
    // come to the output; told none again, they come again.
    if cfg!(target_os = "android") {
        use kompoz::media_engine::NativeVideoSurface;
        ensure!(until(5_000, || shown.native.get() != 0).await, "no external surface in 5 s");
        open(p, &clip1, Vec::new()).await?;
        let surface = NativeVideoSurface::Android { surface: shown.native.get() };
        ensure!(p.set_native_video_surface(Some(surface)), "the session can't decode into a native surface");
        let output = p.video_output().ok_or("no video output")?;
        p.play();
        delay_ms(500).await;
        let before = output.generation();
        ensure!(until(5_000, || p.position_ms() > 1500).await, "into the native surface the position didn't move");
        ensure!(p.error().is_none(), "into the native surface: {:?}", p.error());
        let during = output.generation();
        p.set_native_video_surface(None);
        ensure!(
            until(5_000, || output.generation() > during + 3).await,
            "no frames to the output after the native surface"
        );
        p.pause();
        ensure!(
            during <= before + 1,
            "frames came to the output while decoding into the native surface: {before} -> {during}"
        );
        say("the native layer: decoded into the system's surface, then frames to the output again");
    }

    // (stage 17 V7) An HDR clip (HDR10): its frames HDR, the window shown in HDR while one shows where the display is
    // HDR (the web's check says it is: KOMPOZ_HDR=1), in SDR again once it is gone.
    if let Some(clip) = option("KOMPOZ_MEDIA_HDR", "kompoz-media-hdr", true) {
        use kompoz::media_engine::OutputChange;
        open(p, &clip, Vec::new()).await?;
        let output = p.video_output().ok_or("no video output")?;
        ensure!(until(5_000, || output.generation() > 0).await, "no frame of the HDR clip in 5 s");
        let frame = match output.take_change() {
            Some(OutputChange::Video(frame)) => frame,
            other => {
                return Err(format!("the HDR clip's frame: {}", if other.is_some() { "in memory" } else { "none" }));
            }
        };
        ensure!(frame.is_hdr(), "the HDR clip's frame isn't HDR: {:?}", frame.color);
        shown.show(Some(frame));
        if display_hdr {
            let on = until(5_000, kompoz::video::hdr_output_shown).await;
            ensure!(on, "an HDR frame shown on an HDR display, the window not in HDR");
            say("an HDR frame shown in HDR");
        } else {
            say("an HDR frame (the display SDR: shown tone mapped)");
        }
        shown.show(None);
        p.stop();
        if display_hdr {
            // (the window back in SDR once the HDR content has been gone a while: 2 s)
            let off = until(6_000, || !kompoz::video::hdr_output_shown()).await;
            ensure!(off, "the window still in HDR with no HDR content");
            say("back in SDR");
        }
    } else {
        say("no HDR clip: HDR not checked");
    }

    // (stage 17 V9) What the container says of the colours (make-advanced.sh's fixtures): a camera's log named in its
    // metadata, its frames through a colour transform; Dolby Vision profile 5 refused where the platform has no Dolby
    // Vision decoder; each frame's HDR10+ (not on the web: browsers give none).
    if let Some(base) = option("KOMPOZ_MEDIA_ADVANCED", "kompoz-media-advanced", true) {
        use kompoz::media_engine::{ColorTransform, LogCurve, LogView, OutputChange};
        open(p, &format!("{base}log.webm"), Vec::new()).await?;
        ensure!(
            until(5_000, || p.detected_log_curve() == Some(LogCurve::SLog3)).await,
            "log.webm: S-Log3 not detected ({:?})",
            p.detected_log_curve()
        );
        let output = p.video_output().ok_or("no video output")?;
        p.set_color_transform(ColorTransform::ToDisplay { curve: None, view: LogView::Sdr });
        let graded = until(5_000, || matches!(output.take_change(), Some(OutputChange::Video(f)) if f.lut().is_some()));
        ensure!(graded.await, "log.webm: no frame through the colour transform");
        p.set_color_transform(ColorTransform::None);
        say("log footage: S-Log3 detected, its frames through the colour transform");
        p.stop();
        match open(p, &format!("{base}dv-p5.mp4"), Vec::new()).await {
            Err(why) if why.contains("Dolby Vision") => say("Dolby Vision profile 5 without a decoder: refused"),
            // (a browser that plays no HEVC refuses it itself, before its head is read)
            Err(why) if cfg!(target_family = "wasm") => say(&format!("Dolby Vision profile 5: refused ({why})")),
            Err(why) => return Err(format!("Dolby Vision profile 5: {why}")),
            Ok(()) => say("Dolby Vision profile 5: played by the platform's Dolby Vision decoder"),
        }
        p.stop();
        #[cfg(not(target_family = "wasm"))]
        {
            if let Err(why) = open(p, &format!("{base}hdr10plus.mp4"), Vec::new()).await {
                // (a decoder's failure as it opens: told below)
                ensure!(matches!(p.error(), Some(VideoPlayerError::CodecError { .. })), "hdr10plus.mp4: {why}");
            }
            let output = p.video_output(); // (none after an error)
            ensure!(output.is_some() || p.error().is_some(), "hdr10plus.mp4: no video output");
            let peak = std::rc::Rc::new(Cell::new(None));
            let seen = peak.clone();
            let found = until(5_000, move || {
                if let Some(OutputChange::Video(f)) = output.as_ref().and_then(|o| o.take_change()) {
                    seen.set(f.dynamic_hdr.map(|d| d.scene_peak_nits));
                }
                seen.get().is_some() || p.error().is_some()
            });
            ensure!(found.await, "hdr10plus.mp4: no frame with its HDR10+, nor an error");
            if let Some(why) = p.error() {
                // (the emulator's HEVC decoder fails on the 10-bit clip, and the player must say so; a phone's plays it)
                ensure!(emulator && matches!(why, VideoPlayerError::CodecError { .. }), "hdr10plus.mp4: {why:?}");
                say(&format!("HDR10+: not checked, the emulator's HEVC decoder fails on the clip ({why:?})"));
            } else {
                ensure!(peak.get() == Some(800.0), "hdr10plus.mp4: the first scene's peak {:?}", peak.get());
                say("HDR10+: the scene's peak on its frames");
            }
            p.stop();
        }
    } else {
        say("no advanced-colour clips: log, Dolby Vision and HDR10+ not checked");
    }

    // (stage 17 V6b) The system's media session of the same playback.
    super::session::steps(p.clone()).await
}
