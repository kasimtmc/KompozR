//! (stage 18) KompozR's own decoders inside Media Foundation's media engine, for real: the video decoder transform
//! (AV1, VP9, VP8) and the sound one (Opus, Vorbis, FLAC, MPEG audio) as each player's `ExtensionRendererMode`
//! says, and the files Media Foundation reads no picture of (IVF) played by KompozR's own engine. Which decoder
//! played is told by `kompoz_decoders_opened` / `kompoz_sound_decoders_opened` (as GStreamer's test does on Linux);
//! whether Windows has a decoder of its own (a Store extension, the GPU's) is what OFF says: its track playable.

use super::common::{self, PAUSE};
use kompoz_media_engine::engine::{EngineConfig, PlaybackEngine};
use kompoz_media_engine::{
    ExtensionRendererMode, MediaItem, MediaTrack, SeekMode, TrackType, VideoBuffer, VideoOutput, VideoPixelFormat,
};
use kompoz_platform::windows::media_player::{
    MfEngine, kompoz_decoders_opened, kompoz_engines_opened, kompoz_sound_decoders_opened,
};

/// How many times KompozR decoded a sound: its transform inside Media Foundation, or its own engine playing the
/// whole file (an Ogg Media Foundation reads no source of).
fn sound_ours() -> u64 {
    kompoz_sound_decoders_opened() + kompoz_engines_opened()
}
use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

pub fn engine(mode: ExtensionRendererMode) -> Rc<dyn PlaybackEngine> {
    Rc::new(MfEngine::with_config(&EngineConfig { extension_renderer_mode: mode, ..EngineConfig::default() }))
}

fn audio_engine(mode: ExtensionRendererMode) -> Rc<dyn PlaybackEngine> {
    Rc::new(MfEngine::with_config(&EngineConfig {
        extension_renderer_mode: mode,
        audio_only: true,
        ..EngineConfig::default()
    }))
}

/// The frame a picture of tests/media/make-software.sh's fixtures is (a white bar 8 × (n + 1) wide on frame n,
/// rows 64 to 87).
fn frame_number(w: usize, rgba: &[u8]) -> i64 {
    let white = (0..w).take_while(|&x| rgba[(76 * w + x) * 4] > 160).count() as i64;
    (white + 4) / 8 - 1
}

/// The number of the next frame handed to the output (within `timeout`) that is `want`; the last one's format.
fn shown_frame(
    t: &common::Player,
    output: &VideoOutput,
    timeout: Duration,
    want: i64,
) -> (Option<i64>, Option<VideoPixelFormat>) {
    let (last, format) = (Cell::new(None), Cell::new(None));
    t.until(timeout, |_| {
        if let Some(f) = common::take_gpu_frame(output) {
            format.set(Some(f.format));
            let (w, _, rgba) = common::picture_of(&f).expect("the frame read");
            last.set(Some(frame_number(w as usize, &rgba)));
        }
        last.get() == Some(want)
    });
    (last.get(), format.get())
}

fn video_track(p: &kompoz_media_engine::MediaPlaybackState) -> Option<MediaTrack> {
    p.tracks().into_iter().find(|t| t.r#type == TrackType::VIDEO)
}

/// What a mode does with a clip: whether it opened without an error, its video track playable, KompozR's decoder
/// taking it, and the player (kept alive by the caller).
fn open(mode: ExtensionRendererMode, clip: &Path) -> (bool, bool, bool, common::Player) {
    let before = kompoz_decoders_opened();
    let t = common::Player::new(engine(mode));
    t.open(&clip.display().to_string(), PAUSE);
    t.until(Duration::from_secs(20), |p| p.error().is_some() || (p.has_media() && video_track(p).is_some()));
    // (a picture shown or refused: the topology resolves as the first frame is asked for)
    let output = t.player.video_output();
    t.until(Duration::from_secs(5), |p| p.error().is_some() || output.as_ref().is_some_and(|o| o.generation() > 0));
    let ok = t.player.error().is_none();
    let playable = ok && video_track(&t.player).is_some_and(|v| v.playable);
    (ok, playable, kompoz_decoders_opened() > before, t)
}

/// AV1, VP9 and VP8 played by KompozR's decoder transform inside the media engine (PREFER, whatever Windows has):
/// its decoder takes the stream, the session shows its frames as decoded (planar 4:2:0, not the engine's RGB),
/// the video track playable; the first frame paused, exact seeks to the frame there (forwards and back), key-frame
/// seeks, twice the speed with and without the pitch kept, a native loop going round, the end reached on the clock.
pub fn kompoz_decoders_play_and_seek() {
    common::start_gpu();
    for clip in ["sw-vp9.webm", "sw-vp8.webm", "sw-av1.mkv"] {
        let (ok, playable, ours, t) = open(ExtensionRendererMode::PREFER, &common::fixtures().join(clip));
        let p = &t.player;
        assert!(ok, "{clip}: {:?}", p.error());
        assert!(ours, "{clip}: KompozR's decoder decodes it");
        assert!(playable, "{clip}: {:?}", p.tracks());
        assert_eq!((p.video_width(), p.video_height()), (160, 96), "{clip}");
        let output = p.video_output().expect("a video output");
        let (first, format) = shown_frame(&t, &output, Duration::from_secs(5), 0);
        assert_eq!(first, Some(0), "{clip}: the first frame");
        assert_eq!(format, Some(VideoPixelFormat::I420), "{clip}: KompozR's frame as decoded");
        for (ms, frame) in [(1_250, 12), (450, 4), (1_900, 19)] {
            p.seek_to_millis(ms);
            let (shown, _) = shown_frame(&t, &output, Duration::from_secs(5), frame);
            assert_eq!(shown, Some(frame), "{clip}: an exact seek to {ms} ms shows frame {frame}");
        }
        // Key-frame seeks (a key frame every 10 frames: 0 and 1 s).
        p.set_seek_mode(SeekMode::CLOSEST_SYNC);
        p.seek_to_millis(1_300);
        t.wait(Duration::from_millis(800));
        assert_eq!(p.position_ms(), 1_000, "{clip}: a key-frame seek to 1.3 s lands on the key frame at 1 s");
        let (shown, _) = shown_frame(&t, &output, Duration::from_secs(5), 10);
        assert_eq!(shown, Some(10), "{clip}: the key frame shows");
        p.set_seek_mode(SeekMode::EXACT);
        // Twice the speed (pitch kept, then not): the clip's second second played in about half a second.
        for pitch in [true, false] {
            p.seek_to_millis(0);
            p.set_preserves_pitch(pitch);
            p.set_playback_speed(2.0);
            t.wait(Duration::from_millis(300));
            let start = Instant::now();
            p.play();
            assert!(t.until(Duration::from_secs(5), |p| p.current_time() >= 1.5), "{clip}: plays at 2x");
            let took = start.elapsed();
            p.pause();
            assert!(
                took < Duration::from_millis(1_300),
                "{clip}: 1.5 s of media at twice the speed (pitch {pitch}) took {took:?}"
            );
            p.set_playback_speed(1.0);
        }
        // A native loop: the end goes back to the start (no end told), then the end once looping is off.
        let ended = Rc::new(Cell::new(0));
        let e = ended.clone();
        p.set_on_playback_ended(Some(Rc::new(move || e.set(e.get() + 1))));
        p.set_loop(true);
        p.seek_to_millis(1_500);
        p.play();
        let wrapped = Cell::new(false);
        t.until(Duration::from_secs(5), |p| {
            if p.current_time() < 0.5 {
                wrapped.set(true);
            }
            wrapped.get()
        });
        assert!(wrapped.get() && ended.get() == 0, "{clip}: looped ({}, ended {})", wrapped.get(), ended.get());
        p.set_loop(false);
        let started = Instant::now();
        assert!(t.until(Duration::from_secs(10), |_| ended.get() == 1), "{clip}: ends");
        assert!(started.elapsed() > Duration::from_millis(1_000), "{clip}: played on the clock");
        assert!(p.stats().rendered_frames >= 15, "{clip}: {:?}", p.stats());
        assert_eq!(p.error(), None, "{clip}");
    }
}

/// The mode picks the decoder, per player: OFF never takes ours (its track playable only where Windows has a decoder
/// of its own), ON takes ours exactly where Windows has none, PREFER always; a PREFER player and an OFF one open at
/// once each get their own (the PREFER one's frames KompozR's, planar).
pub fn the_mode_chooses_the_decoder() {
    common::start_gpu();
    for clip in ["sw-vp9.webm", "sw-vp8.webm", "sw-av1.mkv"] {
        let path = common::fixtures().join(clip);
        let (ok_off, windows_has, ours_off, _off) = open(ExtensionRendererMode::OFF, &path);
        assert!(!ours_off, "{clip}: OFF never takes KompozR's");
        assert!(ok_off == windows_has || !ok_off, "{clip}: OFF fails only where Windows has no decoder");
        let (ok, playable, ours, _on) = open(ExtensionRendererMode::ON, &path);
        assert!(ok && playable, "{clip}: ON plays it");
        assert_eq!(
            ours, !windows_has,
            "{clip}: ON takes KompozR's where Windows has none (Windows' own: {windows_has})"
        );
        println!(
            "  {clip}: Windows' own decoder: {windows_has}; ON plays it by {}",
            if ours { "KompozR's" } else { "Windows'" }
        );
        // Both at once: a PREFER player beside the OFF one still open.
        let (ok, playable, ours, prefer) = open(ExtensionRendererMode::PREFER, &path);
        assert!(ok && playable && ours, "{clip}: PREFER beside OFF: KompozR's ({ok}, {playable}, {ours})");
        let output = prefer.player.video_output().expect("a video output");
        prefer.player.seek_to_millis(500);
        let (shown, format) = shown_frame(&prefer, &output, Duration::from_secs(5), 5);
        assert_eq!((shown, format), (Some(5), Some(VideoPixelFormat::I420)), "{clip}: PREFER's frames");
        if windows_has {
            let off = &_off;
            let output = off.player.video_output().expect("a video output");
            off.player.seek_to_millis(500);
            let frame = RefCell::new(None);
            off.until(Duration::from_secs(5), |_| {
                let mut f = frame.borrow_mut();
                *f = f.take().or_else(|| common::take_gpu_frame(&output));
                f.is_some()
            });
            let frame = frame.into_inner().unwrap_or_else(|| panic!("{clip}: OFF's frame"));
            println!("  {clip}: OFF's frame (Windows' decoder): {frame:?}");
            assert_ne!(frame.format, VideoPixelFormat::I420, "{clip}: OFF's frames are Windows' (the engine's RGB)");
        }
    }
}

/// A picture played by KompozR's own engine where Media Foundation reads no such file (IVF): the frames, an exact
/// seek, the end; its picture planar as decoded.
pub fn ivf_plays_on_kompoz_engine(dir: &Path) {
    common::start_gpu();
    let ivf = dir.join("sw-vp9.ivf");
    if !made(&ivf, &[], &["-i", &common::fixtures().join("sw-vp9.webm").display().to_string(), "-c", "copy"]) {
        println!("  (no FFmpeg to make sw-vp9.ivf: left out)");
        return;
    }
    let (ok, playable, _, t) = open(ExtensionRendererMode::ON, &ivf);
    let p = &t.player;
    assert!(ok && playable, "sw-vp9.ivf: {:?} {:?}", p.error(), p.tracks());
    assert_eq!((p.video_width(), p.video_height()), (160, 96));
    let output = p.video_output().expect("a video output");
    assert_eq!(shown_frame(&t, &output, Duration::from_secs(5), 0).0, Some(0), "the first frame");
    p.seek_to_millis(1_250);
    assert_eq!(shown_frame(&t, &output, Duration::from_secs(5), 12).0, Some(12), "an exact seek");
    let ended = Rc::new(Cell::new(false));
    let e = ended.clone();
    p.set_on_playback_ended(Some(Rc::new(move || e.set(true))));
    p.play();
    assert!(t.until(Duration::from_secs(5), |_| ended.get()), "ends");
    // OFF: KompozR's engine isn't used either (no decoder of Windows' reads IVF: an error).
    let (ok, _, _, _t) = open(ExtensionRendererMode::OFF, &ivf);
    assert!(!ok, "OFF: IVF isn't played");
}

/// `file` made by FFmpeg (once) from these inputs and output arguments; false where it can't be (no FFmpeg). A file
/// already there (a folder made elsewhere: `KOMPOZ_TEST_SOUND_DIR`) is taken as it is.
fn made(file: &Path, lavfi: &[&str], args: &[&str]) -> bool {
    file.is_file()
        || std::process::Command::new("ffmpeg")
            .args(["-v", "error", "-y"])
            .args(lavfi.iter().flat_map(|s| ["-f", "lavfi", "-i", s]))
            .args(args)
            .arg(file)
            .status()
            .is_ok_and(|s| s.success())
}

/// The sound files' folder: `KOMPOZ_TEST_SOUND_DIR` (made elsewhere: a Windows without FFmpeg) or `dir/sound`.
fn sound_dir(dir: &Path) -> PathBuf {
    std::env::var_os("KOMPOZ_TEST_SOUND_DIR").map(PathBuf::from).unwrap_or_else(|| dir.join("sound"))
}

/// Opus, Vorbis, FLAC and MPEG audio (Layers II and III) decoded by KompozR (PREFER): its sound transform in every
/// container Media Foundation reads them in, its own engine in the Oggs Media Foundation reads no source of: ready at the file's length, the track playable, the tone heard (the
/// output's level), a seek, the end; in an audio-only player too. Then the mode: OFF never takes ours, ON exactly
/// where Windows has no decoder of its own (OFF's track not playable). Files made with FFmpeg (2 s of 440 Hz),
/// each left out where it can't be made, or where Media Foundation reads no such container.
pub fn kompoz_sound_decoders_play_and_seek(dir: &Path) {
    let dir = sound_dir(dir);
    let _ = std::fs::create_dir_all(&dir);
    let tone = "sine=f=440:d=2:r=48000";
    let cases: [(&str, &[&str]); 12] = [
        ("opus.opus", &["-c:a", "libopus"]),
        ("opus.webm", &["-c:a", "libopus"]),
        ("opus.mp4", &["-c:a", "libopus"]),
        ("vorbis.ogg", &["-c:a", "libvorbis"]),
        ("vorbis.webm", &["-c:a", "libvorbis"]),
        ("vorbis.mka", &["-c:a", "libvorbis"]),
        ("flac.flac", &["-c:a", "flac"]),
        ("flac.mka", &["-c:a", "flac"]),
        ("flac.mp4", &["-c:a", "flac", "-strict", "-2"]),
        ("mp3.mp3", &["-c:a", "libmp3lame"]),
        ("mp3.mka", &["-c:a", "libmp3lame"]),
        ("mp2.mp2", &["-c:a", "mp2"]),
    ];
    let play = |mode, file: &Path, audio_only: bool| {
        let before = sound_ours();
        let t = common::Player::new(if audio_only { audio_engine(mode) } else { engine(mode) });
        t.open(&file.display().to_string(), PAUSE);
        t.until(Duration::from_secs(20), |p| {
            p.error().is_some() || (p.has_media() && p.tracks().iter().any(|t| t.r#type == TrackType::AUDIO))
        });
        let sound = t.player.tracks().into_iter().find(|t| t.r#type == TrackType::AUDIO);
        let playable = t.player.error().is_none() && sound.as_ref().is_some_and(|s| s.playable);
        println!(
            "  {}: {mode:?} (audio only {audio_only}): error {:?}, sound track {:?}, KompozR's {}",
            file.display(),
            t.player.error(),
            sound.map(|s| (s.sample_mime_type, s.playable)),
            sound_ours() - before
        );
        (playable, sound_ours() > before, t)
    };
    for (name, args) in cases {
        let file = dir.join(name);
        if !made(&file, &[tone], args) {
            println!("  {name}: not made (no FFmpeg or encoder): left out");
            continue;
        }
        // (a source that decodes the sound itself — Windows' Ogg source with the Web Media Extensions — hands the
        // media engine PCM: no decoder step for KompozR's to take, under PREFER either)
        let (_, _, probe) = play(ExtensionRendererMode::PREFER, &file, false);
        let pcm = probe
            .player
            .tracks()
            .iter()
            .any(|t| t.r#type == TrackType::AUDIO && t.sample_mime_type.as_deref() == Some("audio/raw"));
        drop(probe);
        let ours_expected = !pcm;
        println!("  {name}: the source hands over PCM: {pcm}; KompozR's expected under PREFER: {ours_expected}");
        for audio_only in [false, true] {
            let before = sound_ours();
            let (playable, _, t) = play(ExtensionRendererMode::PREFER, &file, audio_only);
            let p = &t.player;
            assert_eq!(p.error(), None, "{name}");
            assert!(playable, "{name}: its track playable ({:?})", p.tracks());
            assert!((1_900..=2_150).contains(&p.duration_ms()), "{name}: {} ms", p.duration_ms());
            p.play();
            let heard = t.until(Duration::from_secs(3), |p| p.output_level_db().is_some_and(|l| l > -40.0));
            assert!(heard, "{name}: the tone heard ({:?})", p.output_level_db());
            // (the transform is made as the topology resolves: once the sound plays)
            let opened = sound_ours();
            p.seek_to_millis(1_500);
            let ended = Rc::new(Cell::new(false));
            let e = ended.clone();
            p.set_on_playback_ended(Some(Rc::new(move || e.set(true))));
            assert!(t.until(Duration::from_secs(5), |_| ended.get()), "{name}: ends after a seek to 1.5 s");
            assert_eq!(p.error(), None, "{name}");
            assert_eq!(opened > before, ours_expected, "{name}: KompozR's decoder (audio only {audio_only})");
        }
        let before = sound_ours();
        let (_, _, t) = play(ExtensionRendererMode::PREFER, &file, false);
        t.player.play();
        t.until(Duration::from_secs(3), |p| p.output_level_db().is_some_and(|l| l > -40.0));
        assert_eq!(sound_ours() > before, ours_expected, "{name}: PREFER takes KompozR's decoder");
        drop(t);
        let before = sound_ours();
        let (windows_has, _, t) = play(ExtensionRendererMode::OFF, &file, false);
        t.player.play();
        t.wait(Duration::from_millis(500));
        assert_eq!(sound_ours(), before, "{name}: OFF never takes KompozR's");
        drop(t);
        let (playable, _, t) = play(ExtensionRendererMode::ON, &file, false);
        t.player.play();
        t.until(Duration::from_secs(3), |p| p.output_level_db().is_some_and(|l| l > -40.0));
        let ours_on = sound_ours() > before;
        assert!(playable, "{name}: ON plays it");
        assert_eq!(ours_on, !windows_has, "{name}: ON takes KompozR's where Windows has none ({windows_has})");
        println!("  {name}: Windows' own decoder: {windows_has}");
    }
}

/// A playlist of KompozR-decoded items goes on from one to the next (no gap the item change waits for: the second
/// plays within a moment of the first's end), and back.
pub fn a_playlist_of_kompoz_decoded_items_goes_on() {
    common::start_gpu();
    let t = common::Player::new(engine(ExtensionRendererMode::PREFER));
    let p = &t.player;
    let changed = Rc::new(RefCell::new(Vec::new()));
    let c = changed.clone();
    p.set_on_item_changed(Some(Rc::new(move |i| c.borrow_mut().push(i))));
    let items = ["sw-vp9.webm", "sw-av1.mkv"]
        .map(|c| MediaItem::new(common::fixtures().join(c).display().to_string()))
        .to_vec();
    kompoz_runtime::named_args!(p.set_playlist(items, start_index = 0, initializeplayer_state = common::PLAY));
    assert!(t.until(Duration::from_secs(20), |p| p.has_media()), "the first item opens");
    let start = Instant::now();
    assert!(t.until(Duration::from_secs(15), |p| p.current_index() == 1 && p.has_media() && p.current_time() > 0.2));
    let took = start.elapsed();
    assert!(took < Duration::from_millis(3_500), "the second item plays right after the first: {took:?}");
    assert_eq!(*changed.borrow(), [1]);
    let output = p.video_output().expect("a video output");
    let frame = RefCell::new(None);
    t.until(Duration::from_secs(5), |_| {
        let mut f = frame.borrow_mut();
        *f = f.take().or_else(|| common::take_gpu_frame(&output));
        f.is_some()
    });
    let frame = frame.into_inner().expect("the second item's frame");
    assert!(matches!(frame.buffer, VideoBuffer::Planes { .. }), "{frame:?}");
}
