//! (stage 18) The web's media engine showing a picture the browser doesn't decode by KompozR's decoders
//! (`KOMPOZ_MEDIA_SOFTWARE`: the URL of a folder of the fixtures of kompoz-platform's tests/media/make-software.sh,
//! another origin's with CORS, as `cargo xtask web media-check` serves them): Theora in Ogg (which Chrome no longer
//! plays) decoded as the mode allows by default, VP9, AV1 and VP8 decoded by them where the mode prefers them, each
//! picture drawn by the renderer and read back — its colour bars, and its frame's number (a white bar at its foot 8
//! pixels wide a frame) — at its start, after an exact seek and one to the key frame, and as a thumbnail; the tracks'
//! `playable`, the statistics while it plays, the mode `OFF` leaving the browser's failure told.
//!
//! Which of the two paths decodes is the page's `KOMPOZ_WEB_VIDEO_DECODER` (`wasm`: KompozR's decoders in the module,
//! their planes drawn; `webcodecs`: the browser's WebCodecs decoder where it has one, its frames copied as an
//! element's): `cargo xtask web media-check --software` runs the steps with each, the `wasm` pass with
//! `KOMPOZ_WEB_SOUND_DECODER=wasm`: Theora's Vorbis then decoded by KompozR and played on an `AudioContext`, the
//! picture following it. (stage 18) A sound-only file (an Ogg Vorbis) KompozR plays alone where the mode prefers its
//! decoders, in a player and in an audio-only one: ready, its sound track KompozR's, the position moving, a seek.

use super::engine::{open, picture, seek, until};
use super::say;
use kompoz::media_engine::{
    ExtensionRendererMode, MediaPlaybackState, SeekMode, TrackType, create_media_playback_state,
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
fn frame_number(w: i32, h: i32, rgba: &[u8]) -> f32 {
    let y = (76 * h / 96).min(h - 1);
    let white = (0..w)
        .filter(|x| {
            let i = ((y * w + x) * 4) as usize;
            rgba.get(i..i + 3).is_some_and(|p| p.iter().map(|c| *c as u32).sum::<u32>() > 3 * 128)
        })
        .count() as f32;
    white * 160.0 / w as f32 / 8.0 - 1.0
}

/// The top's bars where they are (within a decoder's conversion of them).
fn bars(w: i32, h: i32, rgba: &[u8], what: &str) -> Result<(), String> {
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
async fn shows(p: &MediaPlaybackState, platform: &Platform, frame: f32, what: &str) -> Result<&'static str, String> {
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
    Ok(())
}

async fn fixture(
    p: &MediaPlaybackState,
    platform: &Platform,
    uri: &str,
    mime: &str,
    decoder: &str,
) -> Result<(), String> {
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
    shows(p, platform, 14.0, "an exact seek to 1450 ms").await?;
    ensure!((1440..=1460).contains(&p.position_ms()), "an exact seek to 1450 ms is at {} ms", p.position_ms());
    p.set_seek_mode(SeekMode::CLOSEST_SYNC);
    seek(p, 1450).await;
    shows(p, platform, 10.0, "a key-frame seek to 1450 ms").await?;
    ensure!((950..=1050).contains(&p.position_ms()), "a key-frame seek to 1450 ms is at {} ms", p.position_ms());
    p.set_seek_mode(SeekMode::EXACT);
    say("an exact seek to 1450 ms shows frame 14, one to the key frame frame 10");

    seek(p, 0).await;
    p.play();
    ensure!(until(5_000, || p.position_ms() > 800).await, "playing: the position at {} ms", p.position_ms());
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
    Ok(())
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
