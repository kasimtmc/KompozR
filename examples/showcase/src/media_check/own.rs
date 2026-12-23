//! (stage 18) KompozR's own decoders in Android's engines (`KOMPOZ_MEDIA_OWN`, or a file `kompoz-media-own` in the
//! app's files: the folder of the fixtures `cargo xtask android media-check` makes and pushes), on the engine the
//! check runs (ExoPlayer: `KompozVideoRenderer` / `KompozAudioRenderer`; the MediaCodec engine: its software video
//! and its own sound), as each player's `ExtensionRendererMode` asks.
//!
//! - The pictures (make-software.sh's frame-numbered 160 × 96 clips, and the xtask's: Theora in Matroska, VP9
//!   profile 2 and 10-bit AV1): with `PREFER` decoded by KompozR (the frame's planes in memory), ready, frame 0, an
//!   exact and a key-frame seek, playing, a thumbnail; with `ON` Theora still KompozR's, the others the device's
//!   where it has a decoder of their profile and depth; with `OFF` Theora not decoded.
//! - Playing on KompozR's decoders (Theora with its Vorbis): seeks forward, back and near the end landing on their
//!   frames, a pause holding its frame, 2× with and without the pitch, a loop, the end; a playlist going on into
//!   its next clip (VP9, then AV1); a change of sound tracks (Vorbis, Opus) playing and paused.
//! - The sounds (Opus, Vorbis, FLAC, MP3, MP2: a 440 Hz tone): with `PREFER` KompozR's, their level the device
//!   decoder's (`OFF`), 10 dB of loudness, an exact seek; an Opus with a silence in it skipped.
//!
//! Which decoder ran is told by the engines' log ("KompozR's … decoder (ExoPlayer)" or "(MediaCodec engine)"); each
//! step logs first, numbered, what it expects ("own #<n>: <file> <mode>: expect KompozR's" / "the device's" /
//! "either"), on this thread before its player is made, and the xtask holds each step's decoders to it (the number
//! tells it a step whose line its log lost, whose decoders would otherwise be the step before's).

use super::engine::{open, picture, seek, until};
use super::say;
use super::software::{Platform, fixture, frame_number, shows};
use kompoz::coroutines::delay_ms;
use kompoz::media_engine::{
    ExtensionRendererMode, InitialPlayerState, MediaItem, MediaPlaybackState, RepeatMode, SeekMode, TrackType,
    VideoPlayerError, create_media_playback_state,
};
use kompoz::runtime::clock::Instant;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

macro_rules! ensure {
    ($cond:expr, $($why:tt)+) => {
        {
            let held: bool = $cond;
            if !held {
                return Err(format!($($why)+));
            }
        }
    };
}

/// The pictures: their names, their tracks' MIME types, whether the device decodes them (`ON`: its decoder chosen).
const PICTURES: [(&str, &str, Device); 7] = [
    ("sw-theora.ogv", "video/theora", Device::Never),
    ("sw-theora.mkv", "video/theora", Device::Never),
    ("sw-vp9.webm", "video/x-vnd.on2.vp9", Device::Has),
    ("sw-vp8.webm", "video/x-vnd.on2.vp8", Device::Has),
    ("sw-av1.mkv", "video/av01", Device::Has),
    ("sw-vp9-p2.webm", "video/x-vnd.on2.vp9", Device::IfProfile),
    ("sw-av1-10.mkv", "video/av01", Device::IfProfile),
];

/// The sounds: 6 s of a 440 Hz tone each.
const SOUNDS: [(&str, Device); 5] = [
    ("sw-tone.ogg", Device::Has),
    ("sw-tone.opus", Device::Has),
    ("sw-tone.flac", Device::Has),
    ("sw-tone.mp3", Device::Has),
    ("sw-tone.mp2", Device::IfProfile),
];

/// Whether the device has a decoder of a fixture.
#[derive(Clone, Copy, PartialEq)]
enum Device {
    Never,
    Has,
    /// Some devices (its profile, depth or layer).
    IfProfile,
}

/// What a frame in KompozR's decoders' output is.
const OURS: &str = "planes in memory";

fn mode_name(mode: ExtensionRendererMode) -> &'static str {
    match mode {
        ExtensionRendererMode::OFF => "OFF",
        ExtensionRendererMode::ON => "ON",
        ExtensionRendererMode::PREFER => "PREFER",
    }
}

/// Logs a step's file, mode and the decoder it expects (the xtask holds the engine's log to it): `Some(true)`
/// KompozR's, `Some(false)` the device's, none either.
fn expect(name: &str, mode: ExtensionRendererMode, ours: Option<bool>) {
    let what = match ours {
        Some(true) => "KompozR's",
        Some(false) => "the device's",
        None => "either",
    };
    let n = STEP.fetch_add(1, Ordering::Relaxed) + 1;
    say(&format!("own #{n}: {name} {}: expect {what}", mode_name(mode)));
}

/// The steps logged so far (numbered from 1 on each run of [`steps`]).
static STEP: AtomicUsize = AtomicUsize::new(0);

fn player(mode: ExtensionRendererMode) -> MediaPlaybackState {
    kompoz::named_args!(create_media_playback_state(extension_renderer_mode = mode))
}

/// The steps, on the fixtures in `base` (a folder, ending in `/`).
pub async fn steps(base: &str, platform: &Platform, mediacodec: bool) -> Result<(), String> {
    say(&format!("KompozR's own decoders in the {} engine", if mediacodec { "MediaCodec" } else { "ExoPlayer" }));
    STEP.store(0, Ordering::Relaxed);
    pictures(base, platform, mediacodec).await?;
    playing(base, platform).await?;
    sounds(base).await?;
    say("own: done");
    Ok(())
}

/// The pictures in each mode.
async fn pictures(base: &str, platform: &Platform, mediacodec: bool) -> Result<(), String> {
    for (name, mime, device) in PICTURES {
        let uri = format!("{base}{name}");
        // PREFER: KompozR's, every check of the web's.
        expect(name, ExtensionRendererMode::PREFER, Some(true));
        let p = player(ExtensionRendererMode::PREFER);
        let kind = fixture(&p, platform, &uri, mime, if mediacodec { "mediacodec" } else { "exoplayer" }).await;
        p.dispose();
        let kind = kind.map_err(|e| format!("{name} (PREFER): {e}"))?;
        ensure!(kind == OURS, "{name} (PREFER): the frame is {kind}, not KompozR's");

        // ON: KompozR's where the device has none.
        let ours = match device {
            Device::Never => Some(true),
            Device::Has => Some(false),
            Device::IfProfile => None,
        };
        expect(name, ExtensionRendererMode::ON, ours);
        let p = player(ExtensionRendererMode::ON);
        let kind = first_frame(&p, platform, &uri).await;
        // (where the device decodes it: the frame its exact seek shows, as the engine's own rule says)
        let device_frame = match &kind {
            Ok(k) if frames_tell() => *k != OURS,
            Ok(_) => ours == Some(false),
            Err(_) => false,
        };
        let exact = match &kind {
            Ok(_) if device_frame => {
                p.set_seek_mode(SeekMode::EXACT);
                seek(&p, 1450).await;
                frame_now(&p, platform).await.ok()
            }
            _ => None,
        };
        p.dispose();
        let kind = kind.map_err(|e| format!("{name} (ON): {e}"))?;
        if let Some(n) = exact {
            say(&format!("{name} with ON, the device's decoder: an exact seek to 1450 ms shows frame {n:.0}"));
        }
        match ours {
            Some(true) => ensure!(kind == OURS, "{name} (ON): the frame is {kind}, not KompozR's"),
            Some(false) if frames_tell() => ensure!(kind != OURS, "{name} (ON): KompozR's decoder, the device has one"),
            _ => {}
        }
        let by = match (frames_tell(), kind == OURS) {
            (false, _) => "the decoder the engine's log names (the device's frames come through memory here too)",
            (true, true) => "KompozR",
            (true, false) => "the device",
        };
        say(&format!("{name} with ON: decoded by {by}"));

        // OFF: never KompozR's.
        expect(name, ExtensionRendererMode::OFF, Some(false));
        let p = player(ExtensionRendererMode::OFF);
        let opened = open(&p, &uri, Vec::new()).await;
        let video = p.tracks().into_iter().find(|t| t.r#type == TrackType::VIDEO);
        let result = match (device, opened) {
            // (Theora: the MediaCodec engine's codec error; ExoPlayer's track not playable, or the same error)
            (Device::Never, Err(why)) => {
                ensure!(
                    matches!(p.error(), Some(VideoPlayerError::CodecError { .. })),
                    "{name} (OFF): {why} (not a codec error)"
                );
                Ok(format!("a codec error ({why})"))
            }
            (Device::Never, Ok(())) => {
                ensure!(
                    video.as_ref().is_none_or(|v| !v.playable),
                    "{name} (OFF): its video track playable: {video:?}"
                );
                ensure!(
                    p.video_output().is_none_or(|o| o.generation() == 0 || p.stats().rendered_frames == 0),
                    "{name} (OFF): a frame shown"
                );
                Ok("its video track not playable".to_string())
            }
            (Device::IfProfile, Err(why)) if !mediacodec || p.error().is_some() => Ok(format!("not played ({why})")),
            (_, Err(why)) => Err(format!("{name} (OFF): {why}")),
            (_, Ok(())) => match first_frame(&p, platform, &uri).await {
                Ok(kind) if kind != OURS || !frames_tell() => Ok(format!("the device's ({kind})")),
                Ok(_) => Err(format!("{name} (OFF): KompozR's decoder")),
                Err(why) if device == Device::IfProfile => Ok(format!("not played ({why})")),
                Err(why) => Err(format!("{name} (OFF): {why}")),
            },
        };
        p.dispose();
        say(&format!("{name} with OFF: {}", result?));
    }
    Ok(())
}

/// Whether a frame's buffer tells whose decoder made it: KompozR's decoders hand their planes in memory, the device's
/// hand hardware buffers where the app's renderer imports them — and their planes in memory too where it doesn't
/// (the emulator's MediaCodec engine run: its driver misreads the decoders' buffers). There each step's decoder is
/// held to the engine's log alone (the xtask reads the decoders it names, as it does everywhere).
fn frames_tell() -> bool {
    !cfg!(target_os = "android") || kompoz::video::video_imports().android_hardware_buffers
}

/// Opens `uri` and reads its first frame back: what held it.
async fn first_frame(p: &MediaPlaybackState, platform: &Platform, uri: &str) -> Result<&'static str, String> {
    open(p, uri, Vec::new()).await?;
    let output = p.video_output().ok_or("no video output")?;
    ensure!(until(5_000, || output.generation() > 0).await, "no frame in 5 s");
    let (w, h, rgba, kind) = picture(platform, &output).await.ok_or("a frame published, then gone")?;
    ensure!((w, h) == (160, 96), "the frame is {w}x{h}");
    let n = frame_number(w, h, &rgba);
    if n.abs() >= 0.5 {
        // (the foot's row as read, what the number was counted from)
        let y = (76 * h / 96) as usize;
        let at = |x: usize| (y * w as usize + x) * 4;
        let row: Vec<[u8; 3]> = (0..64).step_by(4).map(|x| [rgba[at(x)], rgba[at(x) + 1], rgba[at(x) + 2]]).collect();
        return Err(format!("the first frame shows frame {n:.1} ({kind}; its foot's row from x 0 by 4: {row:?})"));
    }
    Ok(kind)
}

/// Playing on KompozR's decoders.
async fn playing(base: &str, platform: &Platform) -> Result<(), String> {
    let mode = ExtensionRendererMode::PREFER;
    expect("sw-theora.ogv", mode, Some(true));
    let p = player(mode);
    let result = theora(&p, platform, &format!("{base}sw-theora.ogv")).await;
    p.dispose();
    result.map_err(|e| format!("sw-theora.ogv: {e}"))?;

    // (an audio-only player of the Ogg: its Vorbis, which only KompozR's demuxer reads beside Theora)
    expect("sw-theora.ogv (audio only)", ExtensionRendererMode::ON, Some(true));
    let p = kompoz::named_args!(create_media_playback_state(audio_only = true));
    let result = async {
        open(&p, &format!("{base}sw-theora.ogv"), Vec::new()).await?;
        let sound = p.tracks().into_iter().any(|t| t.r#type == TrackType::AUDIO && t.playable && t.selected);
        ensure!(sound, "no sound track played: {:?}", p.tracks());
        p.play();
        ensure!(until(3_000, || p.position_ms() > 600).await, "the position at {} ms", p.position_ms());
        ensure!(p.output_level_db().is_some_and(|l| l > -40.0), "no sound heard: {:?} dBFS", p.output_level_db());
        p.pause();
        say("sw-theora.ogv in an audio-only player: its Vorbis plays");
        Ok(())
    }
    .await;
    p.dispose();
    result.map_err(|e: String| format!("sw-theora.ogv (audio only): {e}"))?;

    expect("sw-vp9.webm + sw-av1.mkv", mode, Some(true));
    let p = player(mode);
    let result = playlist(&p, platform, base).await;
    p.dispose();
    result.map_err(|e| format!("the playlist: {e}"))?;

    expect("sw-vp9-hdr10plus.webm", mode, Some(true));
    let p = player(mode);
    let result = hdr10_plus(&p, &format!("{base}sw-vp9-hdr10plus.webm")).await;
    p.dispose();
    result.map_err(|e| format!("sw-vp9-hdr10plus.webm: {e}"))?;

    expect("sw-tracks.mkv", mode, Some(true));
    let p = player(mode);
    let result = tracks(&p, &format!("{base}sw-tracks.mkv")).await;
    p.dispose();
    result.map_err(|e| format!("sw-tracks.mkv: {e}"))
}

/// The frame shown now (its number).
async fn frame_now(p: &MediaPlaybackState, platform: &Platform) -> Result<f32, String> {
    let output = p.video_output().ok_or("no video output")?;
    let (w, h, rgba, _) = picture(platform, &output).await.ok_or("no picture on the output")?;
    Ok(frame_number(w, h, &rgba))
}

/// Theora with its Vorbis (both KompozR's): seeks, a pause, the speed, a loop, the end.
async fn theora(p: &MediaPlaybackState, platform: &Platform, uri: &str) -> Result<(), String> {
    let ended = Rc::new(Cell::new(0));
    let e = ended.clone();
    p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
    open(p, uri, Vec::new()).await?;
    let sound = p.tracks().into_iter().any(|t| t.r#type == TrackType::AUDIO && t.playable && t.selected);
    ensure!(sound, "its sound track isn't played: {:?}", p.tracks());
    let output = p.video_output().ok_or("no video output")?;
    ensure!(until(5_000, || output.generation() > 0).await, "no frame in 5 s");
    p.set_seek_mode(SeekMode::EXACT);
    for (ms, frame, what) in [(1450, 14.0, "forward"), (350, 3.0, "back"), (1950, 19.0, "near the end")] {
        seek(p, ms).await;
        shows(p, platform, frame, &format!("an exact seek {what} to {ms} ms")).await?;
    }
    p.set_seek_mode(SeekMode::CLOSEST_SYNC);
    seek(p, 1950).await;
    shows(p, platform, 10.0, "a key-frame seek to 1950 ms").await?;
    seek(p, 400).await;
    shows(p, platform, 0.0, "a key-frame seek back to 400 ms").await?;
    p.set_seek_mode(SeekMode::EXACT);
    say("Theora with its Vorbis: exact seeks forward, back and near the end, key-frame seeks, each on its frame");

    // A pause holds its frame.
    seek(p, 0).await;
    p.play();
    ensure!(until(3_000, || p.position_ms() > 600).await, "playing: the position at {} ms", p.position_ms());
    p.pause();
    delay_ms(300).await;
    let (at, frame) = (p.position_ms(), frame_now(p, platform).await?);
    delay_ms(700).await;
    // (held: no other frame handed to the output since, or the same one again)
    let later = p.position_ms();
    let frame_later = frame_now(p, platform).await.unwrap_or(frame);
    ensure!(
        at == later && (frame - frame_later).abs() < 0.5,
        "paused: {at} ms frame {frame} -> {later} ms {frame_later}"
    );
    ensure!(((at as f32 / 100.0) - frame).abs() < 1.6, "paused at {at} ms showing frame {frame}");
    say(&format!("paused at {at} ms: frame {frame:.0} held"));

    // 2×, the pitch with it and kept.
    for preserves in [false, true] {
        p.set_preserves_pitch(preserves);
        p.set_playback_speed(2.0);
        seek(p, 0).await;
        p.play();
        // (measured once playing: the clip is 2 s, the sound's start no part of it)
        delay_ms(250).await;
        let (from, start) = (p.position_ms(), Instant::now());
        delay_ms(500).await;
        let (moved, took) = (p.position_ms() - from, start.elapsed().as_millis() as i64);
        p.pause();
        p.set_playback_speed(1.0);
        ensure!(moved * 10 > took * 15, "at 2× (the pitch kept: {preserves}), {moved} ms of media in {took} ms");
        ensure!(p.stats().rendered_frames > 0, "at 2×: no frame shown");
        say(&format!("at 2× (the pitch kept: {preserves}): {moved} ms of media in {took} ms"));
    }
    p.set_preserves_pitch(true);

    // A loop, then the end.
    p.set_repeat_mode(RepeatMode::ONE);
    seek(p, 1400).await;
    p.play();
    let near_end = Rc::new(Cell::new(false));
    let n = near_end.clone();
    let looped = until(5_000, || {
        let at = p.position_ms();
        if at > 1700 {
            n.set(true);
        }
        n.get() && at < 1000 && p.is_playing()
    })
    .await;
    p.pause();
    p.set_repeat_mode(RepeatMode::OFF);
    ensure!(looped && ended.get() == 0, "no loop (near the end: {}, ended {})", near_end.get(), ended.get());
    let frame = frame_now(p, platform).await?;
    ensure!(frame < 10.5, "after the loop frame {frame} shown at {} ms", p.position_ms());
    say(&format!("looped: frame {frame:.0} at {} ms", p.position_ms()));
    seek(p, 1500).await;
    p.play();
    ensure!(until(4_000, || ended.get() > 0).await, "no end");
    ensure!(!p.is_playing(), "playing after the end");
    let frame = frame_now(p, platform).await?;
    ensure!(frame > 17.5, "at the end frame {frame} shown");
    say(&format!("ended on frame {frame:.0}"));
    Ok(())
}

/// A playlist of two clips KompozR decodes (VP9, then AV1): the second after the first, its frames KompozR's.
async fn playlist(p: &MediaPlaybackState, platform: &Platform, base: &str) -> Result<(), String> {
    let changed = Rc::new(Cell::new(-1));
    let c = changed.clone();
    p.set_on_item_changed(Some(Rc::new(move |index| c.set(index))));
    let ended = Rc::new(Cell::new(0));
    let e = ended.clone();
    p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
    kompoz::named_args!(p.set_playlist(
        vec![MediaItem::new(format!("{base}sw-vp9.webm")), MediaItem::new(format!("{base}sw-av1.mkv"))],
        start_index = 0,
        initializeplayer_state = InitialPlayerState::PAUSE
    ));
    ensure!(until(10_000, || p.has_media() && !p.is_loading()).await, "not ready: {:?}", p.error());
    p.set_seek_mode(SeekMode::EXACT);
    seek(p, 1500).await;
    // (frames handed to the outputs: the first item's from here, all of the next's — each item has its own)
    let first = p.video_output().ok_or("no video output")?;
    let before = first.generation();
    p.play();
    ensure!(until(4_000, || changed.get() == 1 && p.current_index() == 1).await, "no next item: {}", changed.get());
    ensure!(until(3_000, || p.position_ms() > 600).await, "the next item: the position at {} ms", p.position_ms());
    p.pause();
    let output = p.video_output().ok_or("no video output of the next item")?;
    let shown = first.generation() - before + output.generation();
    let (w, h, rgba, kind) = picture(platform, &output).await.ok_or("no picture of the next item")?;
    let (n, at) = (frame_number(w, h, &rgba), p.position_ms());
    ensure!(kind == OURS, "the next item's frame is {kind}, not KompozR's");
    ensure!(
        (4.5..=14.5).contains(&n) && ((at as f32 / 100.0) - n).abs() < 2.0,
        "the next item at {at} ms shows frame {n}"
    );
    ensure!(shown >= 8, "{shown} frames shown over the change");
    p.play();
    ensure!(until(4_000, || ended.get() > 0).await, "the playlist didn't end");
    say(&format!("a playlist: VP9 then AV1 (frame {n:.0} at its {at} ms), {shown} frames over the change, ended"));
    Ok(())
}

/// VP9 with HDR10+ in WebM's BlockAdditional (make-advanced.sh's HDR10+ clip's: its first scene's peak 800 nits),
/// decoded by KompozR: its frames carry it.
async fn hdr10_plus(p: &MediaPlaybackState, uri: &str) -> Result<(), String> {
    use kompoz::media_engine::OutputChange;
    open(p, uri, Vec::new()).await?;
    let output = p.video_output().ok_or("no video output")?;
    p.play();
    let peak = Rc::new(Cell::new(None));
    // (the frames taken until then: the position, whether HDR, their peak — said if the peak is wrong)
    let frames = Rc::new(std::cell::RefCell::new(Vec::new()));
    let (seen, taken, q) = (peak.clone(), frames.clone(), p.clone());
    let found = until(5_000, move || {
        if let Some(OutputChange::Video(f)) = output.take_change() {
            taken.borrow_mut().push((q.position_ms(), f.is_hdr(), f.dynamic_hdr.map(|d| d.scene_peak_nits)));
            ensure_hdr(&f, &seen);
        }
        seen.get().is_some()
    })
    .await;
    p.pause();
    ensure!(found, "no frame with its HDR10+: {:?}", frames.borrow());
    ensure!(
        peak.get() == Some(800.0),
        "the first scene's peak {:?} (the frames taken, position, HDR, peak: {:?}; {:?})",
        peak.get(),
        frames.borrow(),
        p.stats()
    );
    say("VP9 HDR10+ (WebM BlockAdditional): the scene's peak on KompozR's frames");
    Ok(())
}

fn ensure_hdr(f: &kompoz::media_engine::GpuVideoFrame, seen: &Cell<Option<f32>>) {
    if f.is_hdr() {
        seen.set(f.dynamic_hdr.map(|d| d.scene_peak_nits));
    }
}

/// A picture with two sound tracks KompozR decodes (Vorbis in English, Opus in French): each chosen, playing and
/// paused, the position moving.
async fn tracks(p: &MediaPlaybackState, uri: &str) -> Result<(), String> {
    open(p, uri, Vec::new()).await?;
    let audio = |p: &MediaPlaybackState| -> Vec<_> {
        p.tracks().into_iter().filter(|t| t.r#type == TrackType::AUDIO).collect()
    };
    ensure!(until(3_000, || audio(p).len() == 2).await, "its sound tracks: {:?}", p.tracks());
    ensure!(audio(p).iter().all(|t| t.playable), "its sound tracks: {:?}", audio(p));
    let chosen = |p: &MediaPlaybackState, language: &str| {
        audio(p).iter().any(|t| t.language.as_deref() == Some(language) && t.selected)
    };
    p.play();
    ensure!(until(3_000, || p.position_ms() > 300).await, "not playing: {} ms", p.position_ms());
    for (language, playing) in [("fr", true), ("en", false), ("fr", false), ("en", true)] {
        if !playing {
            p.pause();
        } else {
            p.play();
        }
        let track = audio(p).into_iter().find(|t| t.language.as_deref() == Some(language));
        p.select_track(&track.ok_or(format!("no {language} track"))?);
        ensure!(until(3_000, || chosen(p, language)).await, "{language} not chosen: {:?}", audio(p));
        if playing {
            let from = p.position_ms();
            ensure!(
                until(2_000, || p.position_ms() > from + 300 || p.position_ms() < from).await,
                "after choosing {language}, the position stays at {} ms",
                p.position_ms()
            );
        }
        ensure!(p.error().is_none(), "after choosing {language}: {:?}", p.error());
    }
    p.pause();
    say("sound tracks changed (Vorbis, Opus) playing and paused");
    Ok(())
}

/// The sounds.
async fn sounds(base: &str) -> Result<(), String> {
    for (name, device) in SOUNDS {
        let uri = format!("{base}{name}");
        let mut levels = Vec::new();
        for mode in [ExtensionRendererMode::PREFER, ExtensionRendererMode::ON, ExtensionRendererMode::OFF] {
            let ours = match (mode, device) {
                (ExtensionRendererMode::PREFER, _) => Some(true),
                (_, Device::IfProfile) => None,
                (ExtensionRendererMode::ON, Device::Never) => Some(true),
                _ => Some(false),
            };
            expect(name, mode, ours);
            let p = player(mode);
            let result = sound(&p, &uri, mode == ExtensionRendererMode::PREFER).await;
            p.dispose();
            match result {
                Ok(level) => levels.push((mode, level)),
                // (OFF on a sound the device can't decode: not playable, the player says so)
                Err(why) if mode == ExtensionRendererMode::OFF && device != Device::Has => {
                    say(&format!("{name} with OFF: not played ({why})"))
                }
                Err(why) => return Err(format!("{name} ({}): {why}", mode_name(mode))),
            }
        }
        let ours = levels[0].1;
        for (mode, level) in &levels[1..] {
            ensure!(
                (level - ours).abs() < 1.5,
                "{name}: KompozR's level {ours:.1} dBFS, {:.1} dBFS with {}",
                level,
                mode_name(*mode)
            );
        }
        say(&format!(
            "{name}: levels {}",
            levels.iter().map(|(m, l)| format!("{} {l:.1}", mode_name(*m))).collect::<Vec<_>>().join(", ")
        ));
    }
    // Silences skipped on KompozR's decoder (an Opus of 2 s of tone, 3 s of silence, 3 s of tone).
    expect("sw-gap.opus", ExtensionRendererMode::PREFER, Some(true));
    let p = player(ExtensionRendererMode::PREFER);
    let result = async {
        let ended = Rc::new(Cell::new(0));
        let e = ended.clone();
        p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
        open(&p, &format!("{base}sw-gap.opus"), Vec::new()).await?;
        p.set_skip_silence(true);
        let start = Instant::now();
        p.play();
        ensure!(until(12_000, || ended.get() > 0).await, "it didn't end");
        let took = start.elapsed().as_millis();
        ensure!((4_500..6_500).contains(&took), "8 s with 3 s of silence played in {took} ms");
        say(&format!("sw-gap.opus: silences skipped, 8 s played in {took} ms"));
        Ok(())
    }
    .await;
    p.dispose();
    result.map_err(|e: String| format!("sw-gap.opus: {e}"))
}

/// A sound: ready, one track playable and chosen, its level as it plays; with `more`, 10 dB of loudness and an exact
/// seek too. Its level (dBFS).
async fn sound(p: &MediaPlaybackState, uri: &str, more: bool) -> Result<f32, String> {
    open(p, uri, Vec::new()).await?;
    ensure!((5800..=6300).contains(&p.duration_ms()), "ready: {} ms", p.duration_ms());
    let tracks = p.tracks();
    let chosen = tracks.iter().any(|t| t.r#type == TrackType::AUDIO && t.playable && t.selected);
    ensure!(chosen, "no sound track played: {tracks:?}");
    p.play();
    ensure!(until(3_000, || p.position_ms() > 400).await, "playing: the position at {} ms", p.position_ms());
    // (the level settled: two readings a quarter of a second apart within half a decibel)
    let mut level = None;
    for _ in 0..20 {
        let a = p.output_level_db();
        delay_ms(250).await;
        let b = p.output_level_db();
        if let (Some(a), Some(b)) = (a, b)
            && (a - b).abs() < 0.5
            && b > -60.0
        {
            level = Some(b);
            break;
        }
    }
    let level = level.ok_or_else(|| format!("no steady level: {:?} dBFS", p.output_level_db()))?;
    if more {
        p.set_loudness_gain_db(10.0);
        let louder = until(3_000, || p.output_level_db().is_some_and(|l| (l - level - 10.0).abs() < 1.5)).await;
        ensure!(louder, "10 dB louder: {:?} dBFS from {level:.1}", p.output_level_db());
        p.set_loudness_gain_db(0.0);
        p.pause();
        p.set_seek_mode(SeekMode::EXACT);
        seek(p, 4200).await;
        ensure!((4190..=4210).contains(&p.position_ms()), "a seek to 4200 ms is at {} ms", p.position_ms());
        p.play();
        ensure!(until(2_000, || p.position_ms() > 4500).await, "after the seek: {} ms", p.position_ms());
        say(&format!("{uri}: KompozR's, {level:.1} dBFS, 10 dB louder, a seek to 4200 ms"));
    }
    p.pause();
    Ok(level)
}
