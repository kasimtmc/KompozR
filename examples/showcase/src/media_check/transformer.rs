//! (stage 18) A check of the media transformer on a device (`KOMPOZ_TRANSFORMER_CHECK=<file>`, or a file
//! `kompoz-transformer-check` in the app's files on Android): its lines, each an export or a preview, run one after
//! another, each step logged ("kompoz: media check: transformer: …"), then "passed" or "FAILED", and the app quits.
//! What the exports wrote is the caller's to verify (ffprobe and ffmpeg on the computer: codecs, colours, durations,
//! sound, pictures); the check says what the transformer said — its result, its fallbacks, its progress — and
//! whether a cancelled export's file is gone.
//!
//! A line is words `key=value` (paths relative to the app's files; `#` starts a comment):
//! - `out=<file>`: an export to that MP4 — `in=<media>`, `clip=<start ms>-<end ms>`, `speed=<x>`, `lut=<.cube>`,
//!   `gray`, `rotate=<degrees>`, `height=<px>` (Presentation), `text=<caption>` (a TextOverlay, `_` for spaces),
//!   `music=<media>` (a second sequence, looping, its video removed), `hdr=keep|tonemap|mediacodec|sdr`,
//!   `mime=avc|hevc`, `no-hdr-encoder` (the platform's export side asked as if the device had no HEVC Main 10
//!   encoder: the fallback to SDR), `cancel=<ms>` (cancelled then: its file must be gone); (stage 20) `from=<ms>`
//!   (the clip's start alone: begun from the key frame before it), `fragments=<ms>` (fragmented MP4 in fragments of
//!   that, `InAppFragmentedMp4Muxer`), `stream=<file>` (the same pieces to an app's stream too, written to that file:
//!   their count and when the first fragment came logged).
//! - `preview=<seconds>`: `in=<media>` played in a VideoPlayerSurface (texture) by `engine=exoplayer|mediacodec`,
//!   the effects above set on it (`setVideoEffects`) once it plays, shown for that long ("preview: showing" logged
//!   for a screenshot).

use super::engine::until;
use super::say;
use kompoz::coroutines::delay_ms;
use kompoz::media_effect::{
    Effect, HslAdjustment, OverlayEffect, Presentation, ScaleAndRotateTransformation, SingleColorLut,
    StaticOverlaySettings, TextOverlay,
};
use kompoz::media_engine::export::{
    AudioDecoder, ExportPlatform, MediaSink, SinkSettings, VideoDecoder, export_platform,
};
use kompoz::media_engine::{AndroidEngine, InitialPlayerState, set_default_android_engine};
use kompoz::media_player::{VideoPlayerState, create_video_player_state};
use kompoz::media_transformer::{
    ClippingConfiguration, Composition, ConstantSpeedProvider, EditedMediaItem, EditedMediaItemSequence, Effects,
    ExportResult, HdrMode, InAppFragmentedMp4Muxer, ListenerFns, MediaItem, ProgressHolder, ProgressState, Transformer,
};
use kompoz::prelude::*;
use kompoz::runtime::clock::Instant;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;

const FILE: &str = "kompoz-transformer-check";

/// The check's lines, if it was asked for.
pub fn lines() -> Option<String> {
    let path = kompoz::runtime::environment::var("KOMPOZ_TRANSFORMER_CHECK")
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| FILE.to_string());
    std::fs::read_to_string(path).ok()
}

/// Whether the check was asked for.
pub fn asked() -> bool {
    kompoz::runtime::environment::var("KOMPOZ_TRANSFORMER_CHECK").is_some_and(|v| !v.is_empty())
        || std::path::Path::new(FILE).exists()
}

fn log(what: &str) {
    say(&format!("transformer: {what}"));
}

/// A path of the app's files made absolute (what the platform's sources open).
fn path(p: &str) -> String {
    let p = std::path::Path::new(p);
    if p.is_absolute() {
        return p.to_string_lossy().into_owned();
    }
    std::env::current_dir().map(|d| d.join(p)).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().into_owned()
}

/// The player a preview shows (none between previews), and a state its change sets for the composition to read.
#[derive(Clone)]
struct Slot {
    state: Rc<RefCell<Option<Rc<dyn VideoPlayerState>>>>,
    tick: MutableState<u64>,
}

impl Slot {
    fn show(&self, state: Option<Rc<dyn VideoPlayerState>>) {
        *self.state.borrow_mut() = state;
        self.tick.set(self.tick.get() + 1);
    }
}

/// The check: its lines one after another, then the verdict and the app's end.
#[kompozable]
pub fn TransformerCheck() {
    let player: Slot = remember(Slot { state: Rc::default(), tick: mutable_state_of(0) });
    LaunchedEffect((), {
        let text = lines().unwrap_or_default();
        let mut failed = Vec::new();
        for (n, line) in text.lines().enumerate() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            let words: BTreeMap<String, String> = line
                .split_whitespace()
                .map(|w| match w.split_once('=') {
                    Some((k, v)) => (k.to_string(), v.to_string()),
                    None => (w.to_string(), String::new()),
                })
                .collect();
            log(&format!("line {}: {line}", n + 1));
            let outcome =
                if words.contains_key("preview") { preview(&player, &words).await } else { export(&words).await };
            if let Err(why) = outcome {
                log(&format!("line {} FAILED: {why}", n + 1));
                failed.push(n + 1);
            }
        }
        if failed.is_empty() {
            say("passed");
        } else {
            say(&format!("FAILED: lines {failed:?}"));
        }
        exit_application();
    });
    Text("KompozR transformer check");
    let _ = player.tick.get();
    let shown = player.state.borrow().clone();
    if let Some(state) = shown {
        VideoPlayerSurface(player_state = state, modifier = Modifier.fill_max_size().background(Color::Black));
    }
}

/// The video effects the words ask for, in order: colours, turn, size, caption.
fn effects(words: &BTreeMap<String, String>) -> Result<Vec<Effect>, String> {
    let mut list: Vec<Effect> = Vec::new();
    if let Some(lut) = words.get("lut") {
        list.push(SingleColorLut::create_from_cube_file(path(lut))?.into());
    }
    if words.contains_key("gray") {
        list.push(HslAdjustment::Builder().adjust_saturation(-100.0).build().into());
    }
    if let Some(r) = words.get("rotate") {
        let degrees = r.parse::<f32>().map_err(|e| format!("rotate: {e}"))?;
        list.push(ScaleAndRotateTransformation::Builder().set_rotation_degrees(degrees).build().into());
    }
    if let Some(h) = words.get("height") {
        list.push(Presentation::create_for_height(h.parse().map_err(|e| format!("height: {e}"))?).into());
    }
    if let Some(t) = words.get("text") {
        let settings = StaticOverlaySettings::Builder().set_background_frame_anchor(0.0, -0.7).build();
        let overlay = TextOverlay::create_static_text_overlay(t.replace('_', " "), settings);
        list.push(OverlayEffect::new(vec![overlay.into()]).into());
    }
    Ok(list)
}

/// The composition the words ask for.
fn composition(words: &BTreeMap<String, String>) -> Result<Composition, String> {
    let input = words.get("in").ok_or("no in=")?;
    let mut clipping = ClippingConfiguration::Builder();
    if let Some(from) = words.get("from") {
        clipping = clipping.set_start_position_ms(from.parse().map_err(|e| format!("from: {e}"))?);
    }
    if let Some(c) = words.get("clip") {
        let (a, b) = c.split_once('-').ok_or("clip=<start>-<end>")?;
        clipping = clipping
            .set_start_position_ms(a.parse().map_err(|e| format!("clip: {e}"))?)
            .set_end_position_ms(b.parse().map_err(|e| format!("clip: {e}"))?);
    }
    let media = MediaItem::Builder().set_uri(path(input)).set_clipping_configuration(clipping.build()).build();
    let mut item = EditedMediaItem::Builder(media).set_effects(Effects::new(vec![], effects(words)?));
    if let Some(s) = words.get("speed") {
        item = item.set_speed(ConstantSpeedProvider(s.parse().map_err(|e| format!("speed: {e}"))?));
    }
    let mut sequences = vec![EditedMediaItemSequence::new(vec![item.build()], false)];
    if let Some(m) = words.get("music") {
        let music = EditedMediaItem::Builder(MediaItem::from_uri(path(m))).set_remove_video(true).build();
        sequences.push(EditedMediaItemSequence::Builder(vec![music]).set_is_looping(true).build());
    }
    let hdr = match words.get("hdr").map(String::as_str) {
        None | Some("keep") => HdrMode::KeepHdr,
        Some("tonemap") => HdrMode::ToneMapHdrToSdrUsingOpenGl,
        Some("mediacodec") => HdrMode::ToneMapHdrToSdrUsingMediaCodec,
        Some("sdr") => HdrMode::ExperimentalForceInterpretHdrAsSdr,
        Some(other) => return Err(format!("hdr={other}?")),
    };
    Ok(Composition::Builder(sequences).set_hdr_mode(hdr).build())
}

/// The platform's export side, as on a device without an HEVC Main 10 encoder.
struct NoHdrEncoder(Arc<dyn ExportPlatform>);

impl ExportPlatform for NoHdrEncoder {
    fn open_video(&self, uri: &str, hardware: bool) -> Result<Option<Box<dyn VideoDecoder>>, String> {
        self.0.open_video(uri, hardware)
    }
    fn open_audio(&self, uri: &str) -> Result<Option<Box<dyn AudioDecoder>>, String> {
        self.0.open_audio(uri)
    }
    fn can_encode(&self, mime: &str, hdr: bool) -> bool {
        !hdr && self.0.can_encode(mime, false)
    }
    fn create_sink(&self, settings: &SinkSettings) -> Result<Box<dyn MediaSink>, String> {
        self.0.create_sink(settings)
    }
}

/// (stage 20) The app's stream of a fragmented export: a file, its pieces counted (how many, their bytes, when the
/// first fragment came, in ms from the start).
struct CountedStream {
    file: std::fs::File,
    pieces: Arc<std::sync::Mutex<(usize, u64, Option<u128>)>>,
    start: Instant,
}

impl std::io::Write for CountedStream {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        let n = std::io::Write::write(&mut self.file, buf)?;
        let mut p = self.pieces.lock().unwrap_or_else(|e| e.into_inner());
        p.0 += 1;
        p.1 += n as u64;
        if p.2.is_none() && buf.get(4..8) == Some(b"moof") {
            p.2 = Some(self.start.elapsed().as_millis());
        }
        Ok(n)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        std::io::Write::flush(&mut self.file)
    }
}

type Ended = Rc<RefCell<Option<Result<ExportResult, String>>>>;

/// An export as the words ask, to its end (or its cancel): what the transformer said, logged.
async fn export(words: &BTreeMap<String, String>) -> Result<(), String> {
    let out = path(words.get("out").ok_or("no out=")?);
    let composition = composition(words)?;
    let ended: Ended = Rc::default();
    let fallbacks: Rc<RefCell<Vec<String>>> = Rc::default();
    let (e1, e2, f) = (ended.clone(), ended.clone(), fallbacks.clone());
    let listener = ListenerFns {
        on_completed: Some(Box::new(move |_, r| *e1.borrow_mut() = Some(Ok(r.clone())))),
        on_error: Some(Box::new(move |_, _, e| *e2.borrow_mut() = Some(Err(e.to_string())))),
        on_fallback_applied: Some(Box::new(move |_, reason| f.borrow_mut().push(reason.to_string()))),
    };
    let mut builder = Transformer::Builder().add_listener(Rc::new(listener));
    if let Some(ms) = words.get("fragments") {
        let ms = ms.parse().map_err(|e| format!("fragments: {e}"))?;
        builder = builder.set_muxer_factory(InAppFragmentedMp4Muxer::Factory(ms));
    }
    match words.get("mime").map(String::as_str) {
        Some("hevc") => builder = builder.set_video_mime_type("video/hevc"),
        Some("avc") => builder = builder.set_video_mime_type("video/avc"),
        _ => {}
    }
    if words.contains_key("no-hdr-encoder") {
        let platform = export_platform().ok_or("no export platform")?;
        builder = builder.set_export_platform(Arc::new(NoHdrEncoder(platform)));
    }
    let transformer = builder.build();
    let _ = std::fs::remove_file(&out);
    let cancel_ms = words.get("cancel").map(|c| c.parse::<u64>().map_err(|e| format!("cancel: {e}"))).transpose()?;
    let start = Instant::now();
    // (stage 20) `stream=<file>`: the same pieces written to a stream too, each counted as it comes
    let pieces: Arc<std::sync::Mutex<(usize, u64, Option<u128>)>> = Arc::default();
    match words.get("stream") {
        Some(s) => {
            let file = std::fs::File::create(path(s)).map_err(|e| format!("stream: {e}"))?;
            let stream = CountedStream { file, pieces: pieces.clone(), start };
            transformer.start_to_file_and_stream(composition, out.clone(), stream);
        }
        None => transformer.start(composition, out.clone()),
    }
    // Its progress as it goes (every 100 ms): first and last values, whether it only went up.
    let mut seen: Vec<i32> = Vec::new();
    let mut holder = ProgressHolder::default();
    loop {
        if ended.borrow().is_some() {
            break;
        }
        if let Some(ms) = cancel_ms
            && start.elapsed().as_millis() as u64 >= ms
        {
            transformer.cancel();
            log(&format!("cancelled at {} ms, progress {:?}", ms, seen.last()));
            break;
        }
        if start.elapsed().as_secs() > 600 {
            return Err("no end in 10 minutes".into());
        }
        if transformer.get_progress(&mut holder) == ProgressState::Available && seen.last() != Some(&holder.progress) {
            seen.push(holder.progress);
        }
        delay_ms(100).await;
    }
    let rising = seen.windows(2).all(|w| w[0] <= w[1]);
    log(&format!(
        "progress: {} values, {:?} .. {:?}, rising {rising}: {seen:?}",
        seen.len(),
        seen.first(),
        seen.last()
    ));
    for reason in fallbacks.borrow().iter() {
        log(&format!("fallback: {reason}"));
    }
    if cancel_ms.is_some() {
        // (the export's thread stops at its next frame and deletes the file)
        let gone = until(10_000, || !std::path::Path::new(&out).exists()).await;
        delay_ms(1_000).await;
        let gone = gone && !std::path::Path::new(&out).exists();
        log(&format!("cancel: the file {}", if gone { "is gone" } else { "is STILL THERE" }));
        if ended.borrow().is_some() {
            return Err("a listener heard of a cancelled export".into());
        }
        return if gone { Ok(()) } else { Err("the cancelled export's file is still there".into()) };
    }
    let result = ended.borrow_mut().take().ok_or("no end")?;
    let r = result?;
    if words.contains_key("stream") {
        let (count, bytes, first_fragment_ms) = *pieces.lock().unwrap_or_else(|e| e.into_inner());
        log(&format!(
            "stream: {count} pieces, {bytes} bytes, the first fragment at {first_fragment_ms:?} ms (the end at {} ms)",
            start.elapsed().as_millis()
        ));
    }
    log(&format!(
        "completed in {} ms: {} x {} {:?} ({:?}), {} frames, {} ms, {} bytes, audio {:?} {} Hz {} ch ({:?}), hdr {:?}",
        start.elapsed().as_millis(),
        r.width,
        r.height,
        r.video_mime_type,
        r.video_encoder_name,
        r.video_frame_count,
        r.duration_ms,
        r.file_size_bytes,
        r.audio_mime_type,
        r.sample_rate,
        r.channel_count,
        r.audio_encoder_name,
        r.hdr_transfer
    ));
    Ok(())
}

/// A preview as the words ask: the media played with the effects set on it, shown for a while.
async fn preview(slot: &Slot, words: &BTreeMap<String, String>) -> Result<(), String> {
    let secs: u64 = words.get("preview").and_then(|s| s.parse().ok()).unwrap_or(10);
    match words.get("engine").map(String::as_str) {
        Some("mediacodec") => set_default_android_engine(AndroidEngine::MediaCodec),
        Some("exoplayer") => set_default_android_engine(AndroidEngine::ExoPlayer),
        _ => {}
    }
    let state = kompoz::named_args!(create_video_player_state());
    slot.show(Some(state.clone()));
    let uri = path(words.get("in").ok_or("no in=")?);
    kompoz::named_args!(state.open_uri(uri.clone(), initializeplayer_state = InitialPlayerState::PLAY));
    let p = state.playback();
    let ready = until(10_000, || p.error().is_some() || (p.has_media() && !p.is_loading() && p.is_playing())).await;
    let outcome = match p.error() {
        Some(e) => Err(format!("{uri}: {e:?}")),
        None if !ready => Err(format!("{uri}: not playing in 10 s")),
        None => {
            delay_ms(1_000).await;
            let list = effects(words)?;
            let n = list.len();
            state.set_video_effects(list);
            delay_ms(1_500).await;
            log(&format!(
                "preview: showing {uri} ({} x {}) with {n} effects, playing {}, for {secs} s",
                p.video_width(),
                p.video_height(),
                p.is_playing()
            ));
            delay_ms(secs * 1000).await;
            log(&format!("preview: done, effects kept {}", state.video_effects().effects().len()));
            Ok(())
        }
    };
    slot.show(None);
    state.dispose();
    outcome
}
