//! (stage 18) KompozR's own decoders inside Media Foundation's media engine, for real: the video decoder transform
//! (AV1, VP9, VP8) and the sound one (Opus, Vorbis, FLAC, MPEG audio) as each player's `ExtensionRendererMode`
//! says, and the files Media Foundation reads no picture of (IVF) played by KompozR's own engine. Which decoder
//! played is told by `kompoz_decoders_opened` / `kompoz_sound_decoders_opened` (as GStreamer's test does on Linux);
//! whether Windows has a decoder of its own (a Store extension, the GPU's) is what OFF says: its track playable.

use super::common::{self, PAUSE};
use kompoz_media::windows::player::{
    MfEngine, kompoz_decoders_opened, kompoz_engines_opened, kompoz_sound_decoders_opened,
};
use kompoz_media_engine::engine::{EngineConfig, PlaybackEngine};
use kompoz_media_engine::{
    ExtensionRendererMode, MediaItem, MediaTrack, SeekMode, TrackType, VideoBuffer, VideoOutput, VideoPixelFormat,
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
    // (KompozR's decoder transform inside the media engine, or its own engine playing the whole file: IVF, and Ogg)
    let ours = || kompoz_decoders_opened() + kompoz_engines_opened();
    let before = ours();
    let t = common::Player::new(engine(mode));
    t.open(&clip.display().to_string(), PAUSE);
    t.until(Duration::from_secs(20), |p| p.error().is_some() || (p.has_media() && video_track(p).is_some()));
    // (a picture shown or refused: the topology resolves as the first frame is asked for)
    let output = t.player.video_output();
    t.until(Duration::from_secs(5), |p| p.error().is_some() || output.as_ref().is_some_and(|o| o.generation() > 0));
    let ok = t.player.error().is_none();
    let playable = ok && video_track(&t.player).is_some_and(|v| v.playable);
    (ok, playable, ours() > before, t)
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
        // (stage 18) An OFF and an ON player opened while the PREFER one lives (ours registered): Windows' decoder
        // for them where Windows has one — the topology isn't sent to ours.
        for mode in [ExtensionRendererMode::OFF, ExtensionRendererMode::ON] {
            let (ok, playable, ours, t) = open(mode, &path);
            println!("  {clip}: {mode:?} beside PREFER: {:?}, KompozR's {ours}", t.player.error());
            if windows_has {
                assert!(ok && playable && !ours, "{clip}: {mode:?} beside PREFER: Windows' ({:?})", t.player.error());
            } else {
                assert_eq!(ok && playable, mode == ExtensionRendererMode::ON, "{clip}: {mode:?} beside PREFER");
            }
        }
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

/// The picture of frame `frame` (at `ms`), shown after an exact seek there: `None` where it doesn't come.
fn picture_at(t: &common::Player, output: &VideoOutput, ms: i64, frame: i64) -> Option<(i32, i32, Vec<u8>)> {
    t.player.seek_to_millis(ms);
    let picture = RefCell::new(None);
    t.until(Duration::from_secs(5), |_| {
        if let Some(f) = common::take_gpu_frame(output) {
            let (w, h, rgba) = common::picture_of(&f).expect("the frame read");
            if frame_number(w as usize, &rgba) == frame {
                *picture.borrow_mut() = Some((w, h, rgba));
            }
        }
        picture.borrow().is_some()
    });
    picture.into_inner()
}

/// AV1, VP9 and VP8 played by Windows' own decoders (OFF: a Store extension's, the GPU's) inside the media engine,
/// where this Windows has them: the first frame paused, exact seeks to the frame there, key-frame seeks, the end on
/// the clock; and their colours — the bars and the black of a frame — as KompozR's decoder shows the same frame
/// (PREFER), within what the media engine's conversion rounds by.
pub fn windows_decoders_play_and_seek() {
    common::start_gpu();
    for clip in ["sw-vp9.webm", "sw-vp8.webm", "sw-av1.mkv"] {
        let path = common::fixtures().join(clip);
        let (ok, windows_has, ours, t) = open(ExtensionRendererMode::OFF, &path);
        assert!(!ours, "{clip}: OFF never takes KompozR's");
        if !windows_has {
            println!("  {clip}: no decoder of Windows' own here ({:?}): left out", t.player.error());
            continue;
        }
        let p = &t.player;
        assert!(ok, "{clip}: {:?}", p.error());
        assert_eq!((p.video_width(), p.video_height()), (160, 96), "{clip}");
        let output = p.video_output().expect("a video output");
        let (first, format) = shown_frame(&t, &output, Duration::from_secs(5), 0);
        assert_eq!(first, Some(0), "{clip}: the first frame");
        assert_ne!(format, Some(VideoPixelFormat::I420), "{clip}: Windows' frames (the engine's conversion)");
        for (ms, frame) in [(1_250, 12), (450, 4), (1_900, 19), (0, 0)] {
            p.seek_to_millis(ms);
            let (shown, _) = shown_frame(&t, &output, Duration::from_secs(5), frame);
            assert_eq!(shown, Some(frame), "{clip}: an exact seek to {ms} ms shows frame {frame}");
        }
        p.set_seek_mode(SeekMode::CLOSEST_SYNC);
        p.seek_to_millis(1_300);
        t.wait(Duration::from_millis(800));
        assert_eq!(p.position_ms(), 1_000, "{clip}: a key-frame seek to 1.3 s lands on the key frame at 1 s");
        let (shown, _) = shown_frame(&t, &output, Duration::from_secs(5), 10);
        assert_eq!(shown, Some(10), "{clip}: the key frame shows");
        p.set_seek_mode(SeekMode::EXACT);
        // The colours: frame 5 as Windows' decoder and the engine show it, and as KompozR's decoder does.
        let windows = picture_at(&t, &output, 500, 5).unwrap_or_else(|| panic!("{clip}: OFF's frame 5"));
        let (_, _, _, prefer) = open(ExtensionRendererMode::PREFER, &path);
        let prefer_output = prefer.player.video_output().expect("a video output");
        let kompoz = picture_at(&prefer, &prefer_output, 500, 5).unwrap_or_else(|| panic!("{clip}: PREFER's frame 5"));
        assert_eq!((windows.0, windows.1), (kompoz.0, kompoz.1), "{clip}: the same size");
        // (the middles of the white bar, of the black under the bars, of the frame's white bar and of the black beside
        // it: away from edges, where chroma's filters differ. Grey whatever the matrix: the clips say none, and a
        // matrix guessed — BT.709 by Media Foundation, BT.601 by KompozR for a picture this small — changes the
        // coloured bars, which are printed. every_layout_shows_as_ffmpeg_converts_it checks colours where the
        // container says them.)
        let grey = [(20, 24), (80, 56), (20, 76), (150, 90)];
        let bars = [(60, 24), (100, 24), (140, 24)];
        let at = |rgba: &[u8], (x, y): (usize, usize)| -> [u8; 3] {
            let i = (y * 160 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2]]
        };
        let worst = grey
            .iter()
            .map(|&s| (0..3).map(|c| (at(&windows.2, s)[c] as i32 - at(&kompoz.2, s)[c] as i32).abs()).max().unwrap())
            .max()
            .unwrap();
        println!(
            "  {clip}: frame 5's white and black by Windows' decoder {:?}, by KompozR's {:?} (off by {worst} at most); \
             its yellow, green and red bars {:?} and {:?}",
            grey.map(|s| at(&windows.2, s)),
            grey.map(|s| at(&kompoz.2, s)),
            bars.map(|s| at(&windows.2, s)),
            bars.map(|s| at(&kompoz.2, s))
        );
        assert!(worst <= 6, "{clip}: Windows' decoder's whites and blacks are KompozR's (off by {worst})");
        drop(prefer);
        let ended = Rc::new(Cell::new(false));
        let e = ended.clone();
        p.set_on_playback_ended(Some(Rc::new(move || e.set(true))));
        p.seek_to_millis(1_000);
        let started = Instant::now();
        p.play();
        assert!(t.until(Duration::from_secs(10), |_| ended.get()), "{clip}: ends");
        assert!(started.elapsed() > Duration::from_millis(700), "{clip}: played on the clock");
        assert_eq!(p.error(), None, "{clip}");
    }
}

/// HDR10 VP9 and AV1 decoded by KompozR's decoder inside the media engine (PREFER): their frames come as decoded
/// (10-bit planes in memory, PQ, BT.2020, HDR10's metadata) and show each quadrant tone mapped as the
/// specifications say — as Windows' decoders' do through the media engine's raw frames.
pub fn kompoz_hdr_frames_come_as_decoded() {
    let before = kompoz_decoders_opened();
    common::hdr_media_comes_to_the_gpu_as_decoded(
        engine(ExtensionRendererMode::PREFER),
        &common::HdrExpect {
            clips: vec!["vp9-hdr10.webm", "av1-hdr10.mkv"],
            buffer: |f| matches!(f.buffer, VideoBuffer::Planes { .. }) && f.format == VideoPixelFormat::I010,
            engine: "Media Foundation (KompozR's decoders)",
        },
    );
    assert!(kompoz_decoders_opened() >= before + 2, "KompozR's decoder decoded both");
}

/// Thumbnails (the engine's frame decoder) in every mode: AV1, VP9 and VP8 at their time (the frame there, or — stage
/// 20 — the key frame nearest, by KompozR's decoder or Windows'), and HDR — HEVC, VP9 and AV1 HDR10, HLG — tone mapped
/// for an SDR picture as the player shows it (each quadrant within a few codes of the specifications' colour), never
/// the bare PQ / HLG codes made RGB. A thumbnail comes exactly where a decoder is: KompozR's (AV1, VP9, VP8) but under OFF, and Windows' own
/// where the system has one — HEVC's is a Store extension, on most PCs but not on a bare Windows (CI's), where the
/// HEVC clips have no thumbnail in any mode.
pub fn thumbnails_are_the_frames_shown() {
    common::start_gpu();
    let clips = ["sw-vp9.webm", "sw-vp8.webm", "sw-av1.mkv"];
    let hdr_clips = ["hdr10.mp4", "hlg.mp4", "vp9-hdr10.webm", "av1-hdr10.mkv"];
    // (whether Windows itself decodes a clip: an OFF player plays it)
    let windows: Vec<&str> = clips
        .iter()
        .chain(&hdr_clips)
        .copied()
        .filter(|clip| {
            let (_, playable, ours, t) = open(ExtensionRendererMode::OFF, &common::fixtures().join(clip));
            assert!(!ours, "{clip}: OFF never takes KompozR's");
            println!("  {clip}: Windows' own decoder: {playable} ({:?})", t.player.error());
            playable
        })
        .collect();
    // (KompozR's decoders: AV1, VP9 and VP8, not HEVC)
    let has_decoder = |clip: &str, mode: ExtensionRendererMode| {
        (!clip.ends_with(".mp4") && mode != ExtensionRendererMode::OFF) || windows.contains(&clip)
    };
    for mode in [ExtensionRendererMode::PREFER, ExtensionRendererMode::ON, ExtensionRendererMode::OFF] {
        let decoder = engine(mode).frame_decoder().expect("frames decoded");
        for clip in clips {
            let path = common::fixtures().join(clip).display().to_string();
            let frame = decoder(&path, 1_250, SeekMode::EXACT, &Default::default());
            assert_eq!(frame.is_some(), has_decoder(clip, mode), "{clip}: {mode:?}: a thumbnail where a decoder is");
            let Some(frame) = frame else {
                println!("  {clip}: {mode:?}: no thumbnail (no decoder in this mode)");
                continue;
            };
            assert_eq!((frame.width, frame.height), (160, 96), "{clip}: {mode:?}");
            assert_eq!(frame_number(160, &frame.rgba), 12, "{clip}: {mode:?}: the frame at 1.25 s");
            // (stage 20) The key frame nearest (frames 0 and 10 are), by the same decoder.
            for (ms, want) in [(1_250, 10), (700, 10), (300, 0)] {
                let key = decoder(&path, ms, SeekMode::CLOSEST_SYNC, &Default::default()).expect("a key frame");
                assert_eq!(frame_number(160, &key.rgba), want, "{clip}: {mode:?}: the key frame nearest {ms} ms");
            }
        }
        let pq = [[509, 512, 512], [573, 512, 512], [723, 512, 512], [567, 477, 537]];
        let hlg = [[283, 512, 512], [502, 512, 512], [721, 512, 512], [706, 438, 566]];
        for clip in hdr_clips {
            let path = common::fixtures().join(clip).display().to_string();
            let frame = decoder(&path, 500, SeekMode::EXACT, &Default::default());
            assert_eq!(frame.is_some(), has_decoder(clip, mode), "{clip}: {mode:?}: a thumbnail where a decoder is");
            let Some(frame) = frame else {
                println!("  {clip}: {mode:?}: no thumbnail (no decoder in this mode)");
                continue;
            };
            assert_eq!((frame.width, frame.height), (128, 96), "{clip}: {mode:?}");
            let is_hlg = clip.starts_with("hlg");
            let color = kompoz_media_engine::VideoColor::from_h273(9, if is_hlg { 18 } else { 16 }, 9, false, 96);
            let want = common::expected_quadrants(if is_hlg { hlg } else { pq }, color);
            let shown: Vec<[u8; 3]> = [(32, 24), (96, 24), (32, 72), (96, 72)]
                .iter()
                .map(|&(x, y)| {
                    let i = (y * 128 + x) * 4;
                    [frame.rgba[i], frame.rgba[i + 1], frame.rgba[i + 2]]
                })
                .collect();
            println!(
                "  {clip}: {mode:?}: thumbnail quadrants {shown:?}, want {:?}",
                want.iter().map(|w| [w[0], w[1], w[2]]).collect::<Vec<_>>()
            );
            for (q, got) in shown.iter().enumerate() {
                let off = (0..3).map(|c| (got[c] as i32 - want[q][c] as i32).abs()).max().unwrap();
                assert!(off <= 3, "{clip}: {mode:?}: quadrant {q} shows {got:?}, want {:?}", &want[q][..3]);
            }
        }
    }
}

/// How a picture differs from what it should be: the largest difference of a channel, where, and the mean.
fn difference(w: i32, h: i32, got: &[u8], want: impl Fn(i32, i32) -> [u8; 3]) -> (i32, (i32, i32), f64) {
    let (mut worst, mut at, mut total) = (0, (0, 0), 0i64);
    for y in 0..h {
        for x in 0..w {
            let (i, v) = (((y * w + x) * 4) as usize, want(x, y));
            for c in 0..3 {
                let d = (got[i + c] as i32 - v[c] as i32).abs();
                total += d as i64;
                if d > worst {
                    (worst, at) = (d, (x, y));
                }
            }
        }
    }
    (worst, at, total as f64 / (w * h * 3).max(1) as f64)
}

/// (stage 18) Every layout of the pixel formats' fixtures (kompoz-gpu's tests/video: AV1 and VP9 4:2:0, 4:2:2,
/// 4:4:0, 4:4:4 at 8, 10 and 12 bits, G, B, R planes, luma alone, an odd size, PQ and HLG; Theora's three) played in
/// the media engine — the IVFs in Matroska (made with FFmpeg, or found in `KOMPOZ_TEST_PIXFMT_DIR`), Theora's Ogg
/// as it is — in each mode: PREFER and ON must play every one (ON with KompozR's decoder where Windows' decodes the
/// layout wrong; PREFER with KompozR's every one); OFF plays what Windows' decoders take. The first frame paused is
/// compared with FFmpeg's own conversion of it (SDR; HDR's with the CPU's model of the renderer, which tests/gpu
/// checks against FFmpeg's; Theora's, whose Ogg says no primaries, with KompozR's decoder's picture of it): every frame
/// converted by KompozR — its own decoders', and Windows' decoders' as they decoded them (the video effect's, its
/// visible part, the stream's colours; never the media engine's conversion) — drawn by this machine's GPU within a few
/// codes of 255 (as tests/gpu allows); the picture's size exact (no edge lost or added on the odd one). Only what
/// Windows' decoder itself loses under OFF is told, not failed: a layout it gives in fewer bits or less chroma than
/// the stream has (VP9's 4:2:2, 4:4:0, 4:4:4 and 12 bits, Theora's 4:2:2 and 4:4:4 as 4:2:0...), or no frame at all
/// (AV1's 4:2:2 now and then: tried again).
pub fn every_layout_shows_as_ffmpeg_converts_it(dir: &Path) {
    common::start_gpu();
    let videos = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kompoz-video/tests/video");
    let out = std::env::var_os("KOMPOZ_TEST_PIXFMT_DIR").map(PathBuf::from).unwrap_or_else(|| dir.join("pixfmt"));
    let _ = std::fs::create_dir_all(&out);
    let mut names: Vec<String> = std::fs::read_dir(&videos)
        .expect("kompoz-gpu's tests/video")
        .filter_map(|e| e.ok()?.path().file_name()?.to_str()?.strip_suffix(".gbr16").map(str::to_string))
        .collect();
    names.sort();
    // (each stream's colours as make.sh made it — "make <name> <codec> <pix_fmt> <matrix> <range> <primaries>
    // <transfer> <siting> <size>" —, told by the container as a muxer of the encoder's output tells them: VP9's
    // bitstream has no primaries, transfer or siting, IVF no colours at all)
    let make = std::fs::read_to_string(videos.join("make.sh")).expect("tests/video/make.sh");
    let tags = |name: &str| -> Option<Vec<String>> {
        let line = make.lines().find(|l| l.split_whitespace().take(2).eq(["make", name]))?;
        let f: Vec<&str> = line.split_whitespace().collect();
        let (matrix, range, primaries, transfer, siting) = (f[4], f[5], f[6], f[7], f[8]);
        // (the identity matrix: FFmpeg's option names it "rgb", its pixel formats "gbr")
        let matrix = if matrix == "gbr" { "rgb" } else { matrix };
        Some(
            [
                ("-colorspace", matrix),
                ("-color_range", range),
                ("-color_primaries", primaries),
                ("-color_trc", transfer),
                ("-chroma_sample_location", siting),
            ]
            .iter()
            .flat_map(|(k, v)| [k.to_string(), v.to_string()])
            .collect(),
        )
    };
    let mut failures = Vec::new();
    // (what Windows' own decoders lose, decoding into a format of less: told, not failed — KompozR's are the fix)
    let mut windows_limits = Vec::new();
    let mut checked = 0;
    for name in &names {
        let source = if name.starts_with("theora") {
            videos.join(format!("{name}.ogv"))
        } else {
            let mkv = out.join(format!("{name}.mkv"));
            let ivf = videos.join(format!("{name}.ivf")).display().to_string();
            let mut args = vec!["-i".to_string(), ivf, "-c".into(), "copy".into()];
            args.extend(tags(name).unwrap_or_else(|| panic!("{name}: not in make.sh")));
            if !made(&mkv, &[], &args.iter().map(String::as_str).collect::<Vec<_>>()) {
                println!("  {name}: no FFmpeg to put it in Matroska: left out");
                continue;
            }
            mkv
        };
        let reference = std::fs::read(videos.join(format!("{name}.gbr16"))).expect("the reference");
        let sdr = !(name.contains("-pq-") || name.contains("-hlg-"));
        // (stage 18) whether Windows' decoders decode the layout right — 4:2:0 at 8 or 10 bits, AV1's 8-bit luma
        // alone, Theora's 4:2:0 —: ON has KompozR's decode the others
        let windows_layout = name == "theora-420"
            || ["-420-8", "-420-10", "-pq-10", "-hlg-10"].iter().any(|l| name.contains(l))
            || name == "av1-gray-8";
        // (the stream's layout, as its name says: chroma's subsampling, luma alone, bits)
        let chroma = if name.contains("-422") {
            (1, 0)
        } else if name.contains("-440") {
            (0, 1)
        } else if name.contains("-444") || name.contains("-gbr") || name.contains("-gray") {
            (0, 0)
        } else {
            (1, 1)
        };
        let bits = if name.contains("-12") {
            12
        } else if name.contains("-10") {
            10
        } else {
            8
        };
        // (stage 18) Theora: an Ogg says no primaries, nor does Theora's header here (its colour space unspecified) —
        // FFmpeg's reference is of BT.709's, as make.sh tagged the stream; KompozR shows a stream that doesn't say them
        // in its height's (BT.601's here), as it shows every such stream: Windows' decoder's frames are compared with
        // KompozR's own decoder's picture of it (PREFER's, drawn; tests/gpu checks that decoder against FFmpeg's, the
        // primaries told), KompozR's with the CPU's model of the renderer
        let theora = name.starts_with("theora");
        let mut kompozr_picture: Option<Vec<u8>> = None;
        for mode in [ExtensionRendererMode::PREFER, ExtensionRendererMode::ON, ExtensionRendererMode::OFF] {
            // (stage 18) Windows' AV1 decoder now and then gives a layout it doesn't decode right no frame at all
            // (4:2:2: drained, the stream ended without output — the media engine without the video effect has none
            // either): under OFF, told and tried again
            let flaky = mode == ExtensionRendererMode::OFF && !windows_layout;
            let mut played = None;
            for attempt in 1..=3 {
                let (ok, playable, ours, t) = open(mode, &source);
                if !(ok && playable) {
                    println!("  {name}: {mode:?}: not played ({:?}, playable {playable})", t.player.error());
                    if mode != ExtensionRendererMode::OFF {
                        failures.push(format!("{name}: {mode:?} doesn't play it ({:?})", t.player.error()));
                    }
                    break;
                }
                let output = t.player.video_output().expect("a video output");
                if let Some(frame) = common::next_gpu_frame(&t, &output, Duration::from_secs(5), |_| true) {
                    played = Some((ours, frame, t));
                    break;
                }
                if !flaky || attempt == 3 {
                    failures.push(format!("{name}: {mode:?}: no frame"));
                    break;
                }
                windows_limits.push(format!("{name}: {mode:?}: Windows' decoder gave no frame (attempt {attempt})"));
            }
            let Some((ours, frame, _t)) = played else { continue };
            let (w, h) = frame.display_size;
            if reference.len() != (w * h * 6) as usize {
                failures.push(format!("{name}: {mode:?}: {w} x {h}, a reference of {} bytes", reference.len()));
                continue;
            }
            let ffmpeg = |x: i32, y: i32| -> [u8; 3] {
                let sample = |plane: i32| {
                    let i = ((plane * h + y) * w + x) as usize * 2;
                    let v = u16::from_le_bytes([reference[i], reference[i + 1]]) as f64 / 65535.0;
                    (v.clamp(0.0, 1.0) * 255.0).round() as u8
                };
                [sample(2), sample(0), sample(1)]
            };
            // (converted by KompozR: a frame as decoded, Y'CbCr — not the media engine's RGB)
            let kompoz = frame.format.is_ycbcr();
            let in_memory = matches!(frame.buffer, VideoBuffer::Planes { .. });
            let (_, _, model) = common::picture_of(&frame).expect("the frame read");
            let Some((_, _, drawn)) = common::gpu_picture_of(&frame) else {
                failures.push(format!("{name}: {mode:?}: no GPU to draw it"));
                continue;
            };
            let filtered8 = frame.format.sample_bytes() == 1 && frame.format.chroma_shift() != (0, 0);
            let pixel = |p: &[u8], x: i32, y: i32| {
                let i = ((y * w + x) * 4) as usize;
                [p[i], p[i + 1], p[i + 2]]
            };
            if theora && ours && kompozr_picture.is_none() {
                kompozr_picture = Some(drawn.clone());
            }
            // What the frame is compared with: FFmpeg's conversion (SDR), else the CPU's model of the renderer;
            // Theora's, KompozR's decoder's picture of it (Windows' decoder's frames) or the model (KompozR's).
            let compared = if theora && !ours { kompozr_picture.as_deref() } else { None };
            let want = |x: i32, y: i32| match compared {
                Some(p) => pixel(p, x, y),
                None if sdr && !theora => ffmpeg(x, y),
                None => pixel(&model, x, y),
            };
            let (worst, at, mean) = difference(w, h, &drawn, want);
            let (model_worst, _, model_mean) = difference(w, h, &drawn, |x, y| pixel(&model, x, y));
            println!(
                "  {name}: {mode:?} ({}, {:?} {w} x {h}): {} off by {worst} at most ({at:?}), {mean:.3} on average; \
                 the GPU from the CPU's model by {model_worst}, {model_mean:.3}",
                if ours {
                    "KompozR's decoder"
                } else if in_memory {
                    "decoded, in memory"
                } else {
                    "decoded, a texture"
                },
                frame.format,
                if compared.is_some() {
                    "KompozR's decoder's"
                } else if sdr && !theora {
                    "FFmpeg's"
                } else {
                    "the model's"
                },
            );
            checked += 1;
            // (luma alone, BT.601's weights: what the decoder gave, whatever its chroma — KompozR's conversion of a
            // right decode is within a code and a half of it)
            let luma_off = sdr.then(|| {
                let y = |p: [u8; 3]| 0.299 * p[0] as f64 + 0.587 * p[1] as f64 + 0.114 * p[2] as f64;
                let (mut most, mut total) = (0f64, 0f64);
                for py in 0..h {
                    for px in 0..w {
                        let d = (y(pixel(&drawn, px, py)) - y(want(px, py))).abs();
                        most = most.max(d);
                        total += d;
                    }
                }
                println!("    its luma off by {most:.1} at most, {:.3} on average", total / (w * h) as f64);
                most
            });
            if !kompoz {
                failures.push(format!("{name}: {mode:?}: the media engine's conversion shown ({:?})", frame.format));
                continue;
            }
            if !ours {
                // (stage 18) a layout Windows' decoders take but don't decode right: only OFF has them decode it
                if !windows_layout && mode != ExtensionRendererMode::OFF {
                    failures.push(format!("{name}: {mode:?}: Windows' decoder, which doesn't decode the layout"));
                }
                // (PREFER: KompozR's decoders first, every one of these theirs)
                if mode == ExtensionRendererMode::PREFER {
                    failures.push(format!("{name}: PREFER: Windows' decoder"));
                }
                // (what it lost itself: a format of fewer bits or less chroma than the stream's, or other samples than
                // the stream's — its luma off by more than KompozR's conversion of a right decode is; else as any)
                let monochrome = name.contains("-gray");
                let lost = frame.format.code_scale().0 < bits
                    || (!monochrome && frame.format.chroma_shift() != chroma)
                    || (monochrome && !frame.format.is_monochrome());
                let differs = luma_off.is_some_and(|l| l > 2.0);
                if lost || differs {
                    let how = if lost { "as" } else { "decoded otherwise, as" };
                    let luma = luma_off.unwrap_or(0.0);
                    windows_limits.push(format!(
                        "{name}: {mode:?}: Windows' decoder gives it {how} {:?}: off by {worst}, {mean:.1} on average, its \
                         luma by {luma:.1}",
                        frame.format
                    ));
                    continue;
                }
            }
            let (allowed, allowed_mean) = match (sdr, filtered8) {
                (true, true) => (4, 0.75),
                (true, false) => (2, 0.75),
                (false, _) => (if filtered8 { 3 } else { 1 }, 0.5),
            };
            if worst > allowed || mean > allowed_mean {
                failures.push(format!(
                    "{name}: {mode:?}: off by {worst} at {at:?} ({:?}, want {:?}), {mean:.3} on average",
                    pixel(&drawn, at.0, at.1),
                    want(at.0, at.1)
                ));
            }
            if model_worst > if filtered8 { 3 } else { 1 } || model_mean > 0.5 {
                failures.push(format!("{name}: {mode:?}: the GPU off the CPU's model by {model_worst}"));
            }
        }
    }
    println!("  {checked} pictures checked; what Windows' own decoders lose ({}):", windows_limits.len());
    for limit in &windows_limits {
        println!("    {limit}");
    }
    assert!(failures.is_empty(), "{} failed:\n{}", failures.len(), failures.join("\n"));
}
