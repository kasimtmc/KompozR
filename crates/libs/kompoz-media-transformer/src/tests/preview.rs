//! (stage 20) The composition player's preview through the test's platform: the decoders kept across a composition
//! set anew (counted: a colour change reopens none and decodes nothing), seeks and scrubbing (key frames), a media
//! left out, the sound mixed from a seek with its gains, the pictures drawn smaller and always SDR.

use super::multitrack::{Keeping, Pic, clipped};
use super::*;
use crate::preview::Preview;
use kompoz_graphics::Rect;
use kompoz_media_effect::{Brightness, Effect};
use kompoz_media_player::VideoPlayerState;

/// A preview over the test's platform, its renderer keeping what it is given and saying what it was made for.
fn preview(max_height: i32) -> (Preview, Arc<Mutex<Recorded>>, Arc<Mutex<Vec<Pic>>>, Arc<Mutex<Vec<String>>>) {
    let recorded = Arc::new(Mutex::new(Recorded::default()));
    let platform = Arc::new(FakePlatform { recorded: recorded.clone(), slow: false, hdr_encoder: true, missing: &[] });
    let pics: Arc<Mutex<Vec<Pic>>> = Arc::default();
    let made: Arc<Mutex<Vec<String>>> = Arc::default();
    let (kept, told) = (pics.clone(), made.clone());
    let renderer: RendererFactory = Arc::new(move |w, h, hdr| {
        told.lock().unwrap().push(format!("{w}x{h} {hdr:?}"));
        Ok(Box::new(Keeping(kept.clone(), (w, h))) as Box<dyn FrameRenderer>)
    });
    (Preview::new(platform, renderer, max_height), recorded, pics, made)
}

/// A volume: what an app keeps for an item while it isn't changed (its sound then the same).
fn volume(v: f32) -> Arc<Mutex<dyn AudioProcessor>> {
    let mut mix = ChannelMixingAudioProcessor::new();
    mix.put_channel_mixing_matrix(ChannelMixingMatrix::create(1, 1).scale_by(v));
    Effects::processor(mix)
}

/// Two tracks (x at the bottom, y in a corner over it), each with an effect, and music.
fn edit(brightness: f32, corner: Rect, volume: &Arc<Mutex<dyn AudioProcessor>>, speed: f32) -> Composition {
    let x = item("x.mp4")
        .set_effects(Effects::new(vec![volume.clone()], vec![Effect::from(Brightness(brightness))]))
        .set_speed(ConstantSpeedProvider(speed))
        .build();
    let y = item("y.mp4").set_effects(Effects::new(vec![], vec![Effect::from(Brightness(0.1))])).build();
    let layout = TrackLayout::new((64, 36), vec![TrackPlacement::new(corner), TrackPlacement::full_screen()]);
    let music = EditedMediaItemSequence::Builder(vec![item("dc-music.m4a").build()]).set_is_looping(true).build();
    Composition::Builder(vec![
        EditedMediaItemSequence::new(vec![y], false),
        EditedMediaItemSequence::new(vec![x], false),
        music,
    ])
    .set_video_compositor_settings(layout)
    .build()
}

fn corner() -> Rect {
    Rect::new(0.5, 0.0, 1.0, 0.5)
}

#[test]
fn an_edit_set_again_reopens_no_decoder_and_a_colour_change_decodes_nothing() {
    let (mut p, rec, pics, _) = preview(720);
    let (full, half) = (volume(1.0), volume(0.5));
    p.set_composition(edit(0.0, corner(), &full, 1.0), 0).unwrap();
    p.draw(500_000).unwrap().expect("a picture");
    let (opens, audio_opens, decoded) = {
        let r = rec.lock().unwrap();
        (r.video_opens.clone(), r.audio_opens.clone(), r.decoded.len())
    };
    // Each media's video opened once (to probe it; that decoder then the item's), its sound once.
    assert_eq!(opens, ["y.mp4", "x.mp4"]);
    assert_eq!(audio_opens, ["y.mp4", "x.mp4", "dc-music.m4a"]);
    // A colour slider's drag: the composition set anew, the frame drawn again — no decoder opened, nothing decoded
    // or sought, the sound left playing.
    for b in [0.1, 0.2, 0.3, 0.4] {
        let seeks = rec.lock().unwrap().video_seeks.len();
        let change = p.set_composition(edit(b, corner(), &full, 1.0), 500_000).unwrap();
        assert!(!change.info && !change.sound, "the same length, size and sound");
        let drawn = p.draw(500_000).unwrap().expect("a picture");
        assert_eq!(drawn.frame.display_size, (64, 36));
        let r = rec.lock().unwrap();
        assert_eq!(r.video_opens, opens, "no decoder reopened");
        assert_eq!(r.decoded.len(), decoded, "no frame decoded again");
        assert_eq!(r.video_seeks.len(), seeks, "no seek");
    }
    // The pictures drawn: two layers each, the last with the bottom item's new effect.
    assert!(pics.lock().unwrap().iter().all(|p| p.layers.len() == 2));
    // The corner moved, the volume and the speed changed: still no decoder reopened (the speed's another time of
    // the media: decoded forward, or sought).
    let moved = Rect::new(0.0, 0.5, 0.5, 1.0);
    let change = p.set_composition(edit(0.4, moved, &full, 1.0), 500_000).unwrap();
    assert!(!change.sound, "a layer moved: the same sound");
    p.draw(500_000).unwrap().unwrap();
    let change = p.set_composition(edit(0.4, moved, &half, 1.0), 500_000).unwrap();
    assert!(change.sound, "the volume changed: mixed again");
    let change = p.set_composition(edit(0.4, moved, &half, 2.0), 500_000).unwrap();
    assert!(change.sound && !change.info, "x twice as fast: its sound mixed again, y's 2 s still the longest");
    assert_eq!(p.duration_us(), 2_000_000);
    p.draw(500_000).unwrap().unwrap();
    let r = rec.lock().unwrap();
    assert_eq!(r.video_opens, opens);
    assert_eq!(r.audio_opens, audio_opens);
}

#[test]
fn a_seek_decodes_forward_or_seeks_and_scrubbing_shows_key_frames_alone() {
    let (mut p, rec, _, _) = preview(720);
    p.set_composition(Composition::of_item(item("a.mp4").build()), 0).unwrap();
    p.draw(0).unwrap().unwrap();
    let decoded = |rec: &Arc<Mutex<Recorded>>| rec.lock().unwrap().decoded.clone();
    // A little later: decoded forward to it, no seek.
    let seeks = rec.lock().unwrap().video_seeks.len();
    p.release_layers();
    p.draw(300_000).unwrap().unwrap();
    assert_eq!(rec.lock().unwrap().video_seeks.len(), seeks);
    assert!(decoded(&rec).last().is_some_and(|t| (300_000..=340_000).contains(t)), "{:?}", decoded(&rec).last());
    // Scrubbing to 1.7 s: the key frame at or before it (1 s), that frame alone decoded.
    p.set_key_frames(true);
    p.release_layers();
    let before = decoded(&rec).len();
    p.draw(1_700_000).unwrap().unwrap();
    assert_eq!(rec.lock().unwrap().video_seeks.last(), Some(&1_700_000));
    assert_eq!(&decoded(&rec)[before..], [1_000_000]);
    // The same time again: nothing more.
    p.release_layers();
    p.draw(1_700_000).unwrap().unwrap();
    assert_eq!(decoded(&rec).len(), before + 1);
    // The scrub's end: the exact frame, decoded forward from the key frame (no seek again).
    p.set_key_frames(false);
    p.release_layers();
    let seeks = rec.lock().unwrap().video_seeks.len();
    p.draw(1_700_000).unwrap().unwrap();
    assert_eq!(rec.lock().unwrap().video_seeks.len(), seeks);
    assert!(decoded(&rec).last().is_some_and(|t| (1_700_000..=1_740_000).contains(t)));
    // Back to 0.2 s: sought (the frame shown is past it). One decoder all along.
    p.release_layers();
    p.draw(200_000).unwrap().unwrap();
    assert_eq!(rec.lock().unwrap().video_seeks.last(), Some(&200_000));
    assert_eq!(rec.lock().unwrap().video_opens, ["a.mp4"]);
    assert_eq!(p.idle_decoders(), 0);
}

#[test]
fn a_media_that_cant_be_opened_is_left_out_and_the_preview_goes_on() {
    let (mut p, rec, pics, _) = preview(720);
    // An upper layer of a file that isn't there, clipped (its place known), and one not clipped (not placed).
    let gone = clipped("/nowhere/gone.mp4", 0, 1_000).build();
    let unknown = item("broken.mp4").build();
    let layout = TrackLayout::new(
        (64, 36),
        vec![TrackPlacement::new(corner()), TrackPlacement::new(corner()), TrackPlacement::full_screen()],
    );
    let c = Composition::Builder(vec![
        EditedMediaItemSequence::new(vec![gone], false),
        EditedMediaItemSequence::new(vec![unknown], false),
        EditedMediaItemSequence::new(vec![item("a.mp4").build()], false),
    ])
    .set_video_compositor_settings(layout)
    .build();
    p.set_composition(c, 0).unwrap();
    let left: Vec<String> = p.take_left_out().into_iter().map(|l| l.uri).collect();
    assert_eq!(left, ["/nowhere/gone.mp4", "broken.mp4"]);
    p.draw(500_000).unwrap().unwrap();
    assert_eq!(pics.lock().unwrap().last().unwrap().layers.len(), 1, "a alone");
    assert_eq!(p.duration_us(), 2_000_000);
    assert!(p.take_left_out().is_empty(), "told once");
    assert_eq!(rec.lock().unwrap().video_opens, ["a.mp4"]);
}

#[test]
fn the_sound_is_mixed_from_a_seek_with_its_gains() {
    let (mut p, _, _, _) = preview(720);
    // x (0.5) faded in over its 2 s, music (0.2) looping under it.
    let fade = DefaultGainProvider::Builder(1.0).add_fade_at(0, 2_000_000, DefaultGainProvider::FADE_IN_LINEAR).build();
    let x = item("x.mp4").set_effects(Effects::new(vec![Effects::processor(GainProcessor::new(fade))], vec![])).build();
    let music = EditedMediaItemSequence::Builder(vec![item("dc-music.m4a").build()]).set_is_looping(true).build();
    let c = Composition::Builder(vec![EditedMediaItemSequence::new(vec![x], false), music]).build();
    p.set_composition(c, 0).unwrap();
    assert_eq!(p.sound_format(), Some((48_000, 2)));
    p.seek_sound(1_000_000).unwrap();
    let s = p.pull_sound(480).unwrap().unwrap();
    // Half way through the fade: 0.25, plus the music.
    let v = s[0];
    assert!((v - 0.45).abs() < 0.01, "{v}");
    assert!((s[1] - v).abs() < 1e-6, "both channels");
    // Past the composition's end: silence.
    p.seek_sound(2_000_000).unwrap();
    assert!(p.pull_sound(480).unwrap().unwrap().iter().all(|v| *v == 0.0));
}

#[test]
fn the_preview_is_drawn_smaller_and_always_sdr() {
    let (mut p, _, pics, made) = preview(18);
    // HDR10 video, its HDR kept by the export: drawn SDR here, half its size (18 high at most).
    let c = Composition::Builder(vec![EditedMediaItemSequence::new(vec![item("pq.mp4").build()], false)])
        .set_hdr_mode(Composition::HDR_MODE_KEEP_HDR)
        .build();
    p.set_composition(c, 0).unwrap();
    let drawn = p.draw(100_000).unwrap().unwrap();
    assert_eq!(p.video_size(), (64, 36));
    assert_eq!(drawn.frame.display_size, (32, 18));
    assert_eq!(made.lock().unwrap().last().map(String::as_str), Some("32x18 None"));
    let pics = pics.lock().unwrap();
    let last = pics.last().unwrap();
    assert_eq!(last.size, (64, 36), "laid out at the export's size");
}

/// What a composition player told its listener.
#[derive(Default)]
struct Told {
    dropped: Vec<(i32, i64)>,
    left_out: Vec<String>,
    errors: Vec<String>,
}

struct Telling(Rc<RefCell<Told>>);

impl CompositionPlayerListener for Telling {
    fn on_dropped_video_frames(&self, dropped_frames: i32, elapsed_ms: i64) {
        self.0.borrow_mut().dropped.push((dropped_frames, elapsed_ms));
    }
    fn on_media_left_out(&self, uri: &str, _message: &str) {
        self.0.borrow_mut().left_out.push(uri.to_string());
    }
    fn on_player_error(&self, error: &ExportException) {
        self.0.borrow_mut().errors.push(error.message.clone());
    }
}

/// A composition player over the test's platform, its dispatcher driven by the real clock; its renderer taking
/// `draw_ms` a picture.
struct Running {
    dispatcher: kompoz_coroutines::Dispatcher,
    start: std::time::Instant,
    player: CompositionPlayer,
    recorded: Arc<Mutex<Recorded>>,
    pics: Arc<Mutex<Vec<Pic>>>,
    told: Rc<RefCell<Told>>,
}

/// A renderer keeping what it is given, `draw_ms` a picture.
struct Slow(Keeping, u64);

impl FrameRenderer for Slow {
    fn imports_hardware_buffers(&self) -> bool {
        false
    }
    fn render(&mut self, picture: &Picture<'_>, layout: &YuvLayout) -> Result<Vec<u8>, String> {
        self.0.render(picture, layout)
    }
    fn render_rgba(&mut self, picture: &Picture<'_>) -> Result<Vec<u8>, String> {
        std::thread::sleep(std::time::Duration::from_millis(self.1));
        self.0.render_rgba(picture)
    }
}

impl Running {
    fn new(draw_ms: u64) -> Running {
        let dispatcher = kompoz_coroutines::Dispatcher::new();
        let recorded = Arc::new(Mutex::new(Recorded::default()));
        let platform =
            Arc::new(FakePlatform { recorded: recorded.clone(), slow: false, hdr_encoder: true, missing: &[] });
        let pics: Arc<Mutex<Vec<Pic>>> = Arc::default();
        let kept = pics.clone();
        let renderer: RendererFactory = Arc::new(move |w, h, _| {
            Ok(Box::new(Slow(Keeping(kept.clone(), (w, h)), draw_ms)) as Box<dyn FrameRenderer>)
        });
        let player = CompositionPlayer::Builder()
            .set_looper(&dispatcher)
            .set_export_platform(platform)
            .set_frame_renderer(renderer)
            .set_frame_rate(30.0)
            .build();
        let told: Rc<RefCell<Told>> = Rc::default();
        player.add_listener(Rc::new(Telling(told.clone())));
        Running { dispatcher, start: std::time::Instant::now(), player, recorded, pics, told }
    }

    /// The dispatcher run on the real clock until `done` (or 10 s: a failure).
    fn until(&self, what: &str, done: impl Fn(&Running) -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            let now = self.start.elapsed().as_nanos() as i64;
            while let Some(due) = self.dispatcher.next_deadline().filter(|&d| d <= now) {
                self.dispatcher.run_timers(due);
            }
            self.dispatcher.run_timers(now);
            self.dispatcher.run_ready();
            if done(self) {
                return;
            }
            assert!(std::time::Instant::now() < end, "never: {what}");
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn wait(&self, ms: u64) {
        let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
        self.until("", |_| std::time::Instant::now() >= end);
    }

    fn drawn(&self) -> usize {
        self.pics.lock().unwrap().len()
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.player.release();
        self.dispatcher.run_ready();
    }
}

#[test]
fn a_composition_player_plays_pauses_seeks_and_redraws_an_edit_without_reopening() {
    let r = Running::new(0);
    let full = volume(1.0);
    r.player.set_composition(edit(0.0, corner(), &full, 1.0));
    let state: &dyn VideoPlayerState = &r.player;
    // (a picture is drawn before the output is handed it, on the player's looper: waited for as well)
    let shown = |r: &Running| {
        let output = (&r.player as &dyn VideoPlayerState).playback().video_output();
        output.is_some_and(|o| o.current_video().is_some_and(|(_, f)| f.display_size == (64, 36)))
    };
    r.until("open, its first frame shown", |r| r.player.has_media() && r.drawn() > 0 && shown(r));
    assert_eq!(r.player.get_duration(), 2_000);
    assert_eq!(state.playback().video_width(), 64);
    assert!(!state.is_playing(), "opened paused, its first frame shown");
    // Played: the clock runs, pictures drawn as it goes (at 30 fps; fewer where the machine is slow, those dropped:
    // ten of the 2 s clip's 60 drawn at some point).
    state.play();
    r.until("playing past 0.5 s, 10 pictures drawn", |r| r.player.get_current_position() >= 500 && r.drawn() >= 10);
    state.pause();
    r.wait(100);
    let paused_at = r.player.get_current_position();
    let drawn = r.drawn();
    assert!(drawn >= 10, "{drawn}");
    r.wait(200);
    assert_eq!(r.player.get_current_position(), paused_at, "paused");
    assert_eq!(r.drawn(), drawn, "the paused frame kept, nothing drawn");
    // A colour slider dragged: each value the paused frame drawn again, no decoder opened, nothing decoded.
    let (opens, decoded) = {
        let rec = r.recorded.lock().unwrap();
        (rec.video_opens.clone(), rec.decoded.len())
    };
    for (k, b) in [0.1f32, 0.2, 0.3].into_iter().enumerate() {
        r.player.set_composition(edit(b, corner(), &full, 1.0));
        r.until("redrawn", |r| r.drawn() > drawn + k);
    }
    {
        let rec = r.recorded.lock().unwrap();
        assert_eq!(rec.video_opens, opens);
        assert_eq!(rec.decoded.len(), decoded);
    }
    assert_eq!(r.player.get_current_position(), paused_at, "the position kept");
    // A seek: the frame there drawn, the position there.
    r.player.seek_to_millis(1_500);
    r.until("sought", |r| r.pics.lock().unwrap().last().is_some_and(|p| p.t == 1_500_000));
    assert_eq!(r.player.get_current_position(), 1_500);
    // Scrubbing: key frames (1 s for 1.2 s), then the exact frame as it ends.
    r.player.set_scrubbing_mode_enabled(true);
    assert!(r.player.is_scrubbing_mode_enabled());
    r.player.seek_to_millis(1_200);
    r.until("scrubbed", |r| r.recorded.lock().unwrap().decoded.last() == Some(&1_000_000));
    r.player.set_scrubbing_mode_enabled(false);
    r.until("exact", |r| r.recorded.lock().unwrap().decoded.last().is_some_and(|t| *t >= 1_166_000));
    // Played to its end.
    state.play();
    r.until("ended", |r| !r.player.is_playing() && r.player.get_current_position() == 2_000);
    assert!(r.told.borrow().errors.is_empty(), "{:?}", r.told.borrow().errors);
    assert!(r.recorded.lock().unwrap().video_opens.len() <= opens.len() + 1);
}

#[test]
fn a_layer_left_out_is_told_and_a_slow_device_drops_frames_and_says_so() {
    let r = Running::new(80);
    let layout = TrackLayout::new((64, 36), vec![TrackPlacement::new(corner()), TrackPlacement::full_screen()]);
    let c = Composition::Builder(vec![
        EditedMediaItemSequence::new(vec![clipped("/nowhere/gone.mp4", 0, 1_000).build()], false),
        EditedMediaItemSequence::new(vec![item("a.mp4").build()], false),
    ])
    .set_video_compositor_settings(layout)
    .build();
    r.player.set_composition(c);
    r.until("told", |r| r.told.borrow().left_out == ["/nowhere/gone.mp4"]);
    r.until("open", |r| r.player.has_media());
    r.player.play();
    // 80 ms a picture at 30 fps: about two of three dropped, counted and told.
    r.until("dropped told", |r| !r.told.borrow().dropped.is_empty());
    let (n, ms) = r.told.borrow().dropped[0];
    assert!(n > 5 && ms >= 900, "{n} over {ms} ms");
    assert!(r.player.stats().dropped_frames >= n as i64);
    assert!(r.player.is_playing(), "the preview goes on");
    assert!(r.pics.lock().unwrap().iter().all(|p| p.layers.len() == 1));
}
