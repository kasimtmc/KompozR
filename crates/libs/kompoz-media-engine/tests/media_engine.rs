//! Nucleus's media-engine tests on the scripted test engine: PlayerContractTest and PlaylistContractTest (the player
//! contract and the playlist rules, by their names), VideoPlayerErrorTest and VideoMetadataTest. Each runs on a
//! dispatcher of its own, its clock driven as kotlinx-coroutines-test's runTest drives Nucleus's: `run_current` is
//! `runCurrent()`, `advance_time_by` is `advanceTimeBy()`.

use kompoz_coroutines::Dispatcher;
use kompoz_media_engine::engine::{MediaInfo, PlaybackEngine, SessionErrorKind};
use kompoz_media_engine::test_engine::{TestEngine, TestSession};
use kompoz_media_engine::*;
use kompoz_runtime::kt::KtAs;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

struct Contract {
    dispatcher: Dispatcher,
    engine: Rc<TestEngine>,
    player: MediaPlaybackState,
    trace: Rc<RefCell<Vec<PlayerTrace>>>,
}

impl Contract {
    fn run_current(&self) {
        self.dispatcher.run_ready();
    }

    /// Moves the clock `ms` on through every timer due meanwhile, each at its own time (as a test scheduler does: a
    /// ticker's delay counts from the tick before it, not from where the clock ends).
    fn advance_time_by(&self, ms: i64) {
        let target = self.dispatcher.now() + ms * 1_000_000;
        while let Some(due) = self.dispatcher.next_deadline().filter(|&d| d <= target) {
            self.dispatcher.run_timers(due);
        }
        self.dispatcher.run_timers(target);
    }

    fn last(&self) -> Rc<TestSession> {
        self.engine.last()
    }

    fn open_ready(&self, initial: InitialPlayerState, duration_ms: i64) -> Rc<TestSession> {
        open(&self.player, "file:///clip.mp4", initial);
        self.run_current();
        self.last().ready(duration_ms, 320, 240);
        self.run_current();
        self.last()
    }

    /// Plays `session` close enough to its end that the next item gets prepared.
    fn near_end(&self, session: &TestSession, duration_ms: i64) {
        session.set_position_ms(duration_ms - PRELOAD_MS + 1);
        self.advance_time_by(POSITION_TICK_MS + 1);
        self.run_current();
    }

    fn trace(&self) -> Vec<PlayerTrace> {
        self.trace.borrow().clone()
    }
}

fn contract(f: impl FnOnce(&Contract)) {
    let dispatcher = Dispatcher::new();
    let engine = TestEngine::with_assets(&[("intro.mp4", "asset:///intro.mp4")]);
    let player = MediaPlaybackState::with_engine(engine.clone() as Rc<dyn PlaybackEngine>, &dispatcher);
    let trace = Rc::new(RefCell::new(Vec::new()));
    let c = Contract { dispatcher, engine, player, trace };
    f(&c);
    c.player.dispose();
    c.run_current();
    for s in c.engine.sessions() {
        assert!(!s.used_after_release(), "{} was told something after its release: {:?}", s.uri(), s.commands());
    }
}

/// A contract whose trace is recorded.
fn traced(f: impl FnOnce(&Contract)) {
    contract(|c| {
        let trace = c.trace.clone();
        c.player.set_trace_observer(Some(Rc::new(move |t| trace.borrow_mut().push(t))));
        f(c);
    });
}

fn counter() -> (Rc<Cell<i32>>, Rc<dyn Fn()>) {
    let n = Rc::new(Cell::new(0));
    let m = n.clone();
    (n, Rc::new(move || m.set(m.get() + 1)))
}

const PLAY: InitialPlayerState = InitialPlayerState::PLAY;
const PAUSE: InitialPlayerState = InitialPlayerState::PAUSE;

/// Kotlin's `openUri(uri, initial)`.
fn open(p: &MediaPlaybackState, uri: &str, initial: InitialPlayerState) {
    kompoz_runtime::named_args!(p.open_uri(uri, initializeplayer_state = initial));
}

/// Kotlin's `setPlaylist(items, start, initial)`.
fn playlist(p: &MediaPlaybackState, items: Vec<MediaItem>, start: i32, initial: InitialPlayerState) {
    kompoz_runtime::named_args!(p.set_playlist(items, start_index = start, initializeplayer_state = initial));
}

/// Kotlin's `VideoMetadata(title, duration, …)` with every field.
#[allow(clippy::too_many_arguments)]
fn meta(
    title: Option<String>,
    duration: Option<i64>,
    width: Option<i32>,
    height: Option<i32>,
    bitrate: Option<i64>,
    frame_rate: Option<f32>,
    mime_type: Option<String>,
    audio_channels: Option<i32>,
    audio_sample_rate: Option<i32>,
) -> VideoMetadata {
    kompoz_runtime::named_args!(VideoMetadata(
        title = title,
        duration = duration,
        width = width,
        height = height,
        bitrate = bitrate,
        frame_rate = frame_rate,
        mime_type = mime_type,
        audio_channels = audio_channels,
        audio_sample_rate = audio_sample_rate
    ))
}

// ---- PlayerContractTest ----

fn open_reports_loading_at_once_then_media_when_ready() {
    contract(|c| {
        let p = &c.player;
        open(p, "file:///clip.mp4", PLAY);
        assert!(p.is_loading(), "loading as soon as open_uri returns");
        assert!(!p.has_media());
        assert!(!p.is_playing());
        c.run_current();
        assert_eq!(c.last().uri(), "file:///clip.mp4");
        c.last().ready(4_500, 640, 360);
        c.run_current();
        assert!(p.has_media());
        assert!(!p.is_loading());
        assert!(p.is_playing());
        assert_eq!(p.duration(), 4.5);
        assert_eq!(p.duration_text(), "00:04");
        assert_eq!(p.metadata().width(), Some(640));
        assert_eq!((p.video_width(), p.video_height()), (640, 360));
        assert_eq!(c.last().commands(), ["volume:1.0", "rate:1.0", "play"]);
    });
}

fn open_paused_does_not_play() {
    contract(|c| {
        let s = c.open_ready(PAUSE, 10_000);
        assert!(c.player.has_media());
        assert!(!c.player.is_playing());
        assert!(!s.commands().contains(&"play".to_string()));
    });
}

fn a_failed_open_reports_its_category() {
    contract(|c| {
        let p = &c.player;
        open(p, "missing.mp4", PLAY);
        c.run_current();
        c.last().listener().on_error(SessionErrorKind::Source, "no such file");
        c.run_current();
        assert!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })));
        assert!(!p.is_loading());
        assert!(!p.has_media());
        assert!(!p.is_playing());
        assert!(c.last().released(), "a failed session is released");
    });
}

fn an_engine_that_throws_on_open_is_an_unknown_error() {
    contract(|c| {
        c.engine.panic_on_open(Some("boom"));
        open(&c.player, "x.mp4", PLAY);
        c.run_current();
        assert_eq!(c.player.error(), Some(VideoPlayerError::UnknownError { message: "boom".into() }));
        assert!(!c.player.is_loading());
        c.engine.panic_on_open(None);
    });
}

fn events_of_a_replaced_session_are_ignored() {
    contract(|c| {
        let p = &c.player;
        open(p, "a.mp4", PLAY);
        c.run_current();
        let first = c.last();
        open(p, "b.mp4", PLAY);
        c.run_current();
        assert!(first.released(), "opening again releases the previous session");
        first.listener().on_ready(MediaInfo::new(1, 0, 0));
        first.listener().on_error(SessionErrorKind::Network, "late");
        c.run_current();
        assert!(p.is_loading(), "the stale session moved nothing");
        assert_eq!(p.error(), None);
        c.last().ready_default();
        c.run_current();
        assert!(p.has_media());
    });
}

fn open_clears_the_previous_error() {
    contract(|c| {
        let p = &c.player;
        open(p, "a.mp4", PLAY);
        c.run_current();
        c.last().listener().on_error(SessionErrorKind::Codec, "nope");
        c.run_current();
        assert!(matches!(p.error(), Some(VideoPlayerError::CodecError { .. })));
        open(p, "b.mp4", PLAY);
        assert_eq!(p.error(), None);
    });
}

fn play_before_ready_plays_once_ready() {
    contract(|c| {
        let p = &c.player;
        open(p, "a.mp4", PAUSE);
        p.play();
        assert!(!p.is_playing(), "nothing plays before the media is there");
        c.run_current();
        c.last().ready_default();
        c.run_current();
        assert!(p.is_playing());
        assert!(c.last().commands().contains(&"play".to_string()));
    });
}

fn play_and_pause_update_the_state_synchronously() {
    contract(|c| {
        let s = c.open_ready(PLAY, 10_000);
        c.player.pause();
        assert!(!c.player.is_playing());
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "pause");
        c.player.play();
        assert!(c.player.is_playing());
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "play");
    });
}

fn a_storm_of_calls_collapses_to_the_last_intent() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        let before = s.commands().len();
        for i in 0..500 {
            p.set_volume(i as f32 / 500.0);
            p.seek_to(i as f32);
            if i % 2 == 0 {
                p.pause();
            } else {
                p.play();
            }
        }
        p.pause();
        p.set_volume(0.3);
        p.seek_to(700.0);
        c.run_current();
        let issued: Vec<String> = s.commands()[before..].to_vec();
        assert_eq!(issued, ["volume:0.3", "pause", "seek:7000"], "only the difference reaches the engine");
        assert!(!p.is_playing());
    });
}

fn volume_is_clamped_applied_and_kept_across_sources() {
    contract(|c| {
        let p = &c.player;
        p.set_volume(3.0);
        assert_eq!(p.volume(), 1.0);
        p.set_volume(-1.0);
        assert_eq!(p.volume(), 0.0);
        p.set_volume(0.25);
        let s = c.open_ready(PLAY, 10_000);
        assert_eq!(s.commands()[0], "volume:0.25");
        p.set_volume(0.5);
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "volume:0.5");
        let s2 = c.open_ready(PLAY, 10_000);
        assert_eq!(s2.commands()[0], "volume:0.5");
    });
}

fn the_preferred_audio_device_reaches_the_engine_and_is_kept_across_sources() {
    contract(|c| {
        let p = &c.player;
        let dac = kompoz_audio::AudioDeviceInfo::output("alsa_output.usb-dac", "USB DAC", 11);
        p.set_preferred_audio_device(Some(dac.clone()));
        let s = c.open_ready(PLAY, 10_000);
        assert!(s.commands().contains(&"audioDevice:alsa_output.usb-dac".to_string()), "{:?}", s.commands());
        assert!(p.is_audio_device_routed());
        assert_eq!(p.preferred_audio_device(), Some(dac));
        p.set_preferred_audio_device(None);
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "audioDevice:default");
        assert!(!p.is_audio_device_routed());
        let s2 = c.open_ready(PLAY, 10_000);
        assert!(!s2.commands().iter().any(|c| c.starts_with("audioDevice:")), "the default: nothing to tell");
    });
}

fn speed_is_clamped_to_the_supported_range() {
    contract(|c| {
        let p = &c.player;
        p.set_playback_speed(10.0);
        assert_eq!(p.playback_speed(), MAX_PLAYBACK_SPEED);
        p.set_playback_speed(0.0);
        assert_eq!(p.playback_speed(), MIN_PLAYBACK_SPEED);
        let s = c.open_ready(PLAY, 10_000);
        assert!(s.commands().contains(&"rate:0.25".to_string()));
    });
}

fn audio_effects_reach_the_engine_clamped_and_only_when_changed() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        // The first reconcile tells the session the effects as they are (flat), then only their changes.
        assert_eq!(s.audio_effects_calls(), [(0.0, vec![])]);
        p.set_loudness_gain_db(30.0);
        assert_eq!(p.loudness_gain_db(), MAX_LOUDNESS_GAIN_DB);
        p.set_equalizer(vec![EqualizerBand(60.0, -40.0), EqualizerBand(1000.0, 4.5)]);
        assert_eq!(p.equalizer(), [EqualizerBand(60.0, -MAX_EQUALIZER_GAIN_DB), EqualizerBand(1000.0, 4.5)]);
        p.set_loudness_gain_db(-3.0);
        assert_eq!(p.loudness_gain_db(), 0.0);
        c.run_current();
        let bands = vec![EqualizerBand(60.0, -15.0), EqualizerBand(1000.0, 4.5)];
        assert_eq!(s.audio_effects_calls().last(), Some(&(0.0, bands.clone())));
        let told = s.audio_effects_calls().len();
        p.set_equalizer(bands.clone());
        c.run_current();
        assert_eq!(s.audio_effects_calls().len(), told, "the same effects aren't told again");
        // Kept across opens: the next session is told them at once.
        p.set_loudness_gain_db(6.0);
        let s2 = c.open_ready(PLAY, 10_000);
        assert_eq!(s2.audio_effects_calls(), [(6.0, bands)]);
    });
}

fn skip_silence_reaches_the_engine_and_is_kept_across_opens() {
    contract(|c| {
        let p = &c.player;
        assert!(!p.skip_silence());
        let s = c.open_ready(PLAY, 10_000);
        assert_eq!(s.skip_silence_calls(), [false]);
        p.set_skip_silence(true);
        assert!(p.skip_silence());
        c.run_current();
        p.set_skip_silence(true);
        c.run_current();
        assert_eq!(s.skip_silence_calls(), [false, true]);
        let s2 = c.open_ready(PLAY, 10_000);
        assert_eq!(s2.skip_silence_calls(), [true]);
    });
}

fn the_output_level_is_the_sessions_measure() {
    contract(|c| {
        let p = &c.player;
        assert_eq!(p.output_level_db(), None, "no session, no level");
        let s = c.open_ready(PLAY, 10_000);
        assert_eq!(p.output_level_db(), None, "an engine that can't measure");
        s.set_output_level_db(Some(-12.5));
        assert_eq!(p.output_level_db(), Some(-12.5));
    });
}

fn seek_moves_the_slider_at_once_and_holds_position_until_the_engine_lands() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        p.seek_to(500.0);
        assert_eq!(p.slider_pos(), 500.0);
        assert_eq!(p.current_time(), 5.0);
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "seek:5000");
        s.set_position_ms(1_000); // (the engine hasn't moved yet)
        c.advance_time_by(POSITION_TICK_MS * 3);
        c.run_current();
        assert_eq!(p.slider_pos(), 500.0, "no jump back while the seek is pending");
        s.listener().on_seek_completed(4_967); // (landed a frame early)
        c.run_current();
        assert_eq!(p.current_time(), 5.0, "the position after a seek is the one asked for");
        s.set_position_ms(5_100);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert_eq!(p.slider_pos(), 510.0);
    });
}

fn one_completion_ends_a_burst_of_seeks() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        p.seek_to(100.0);
        c.run_current();
        p.seek_to(800.0);
        c.run_current();
        assert_eq!(s.commands().iter().filter(|c| c.starts_with("seek")).count(), 2);
        s.listener().on_seek_completed(8_000); // (the engine coalesced both)
        s.set_position_ms(8_300);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert_eq!(p.slider_pos(), 830.0, "the position moves again");
    });
}

fn an_older_seek_landing_never_overwrites_a_newer_one() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PAUSE, 10_000);
        p.seek_to(900.0);
        c.run_current(); // (the seek to 9 s applied)
        p.seek_to(100.0); // (the user moved on; not applied yet)
        s.listener().on_seek_completed(9_000); // (the old one lands first)
        c.run_current();
        assert_eq!(p.current_time(), 1.0, "the newer target holds");
        s.listener().on_seek_completed(1_000);
        c.run_current();
        assert_eq!(p.current_time(), 1.0);
        assert_eq!(s.commands().last().unwrap(), "seek:1000");
    });
}

fn an_unanswered_seek_stops_holding_the_position_back() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        p.seek_to(500.0);
        c.run_current();
        s.set_position_ms(6_000);
        c.advance_time_by(POSITION_TICK_MS * 10);
        c.run_current();
        assert_eq!(p.slider_pos(), 500.0, "held while the seek may still land");
        c.advance_time_by(POSITION_TICK_MS * 25);
        c.run_current();
        assert_eq!(p.slider_pos(), 600.0, "released after 3 s without an answer");
    });
}

fn a_slider_seek_lands_on_the_nearest_millisecond() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 60_000);
        p.seek_to((0.5 / 60.0 * 1000.0) as f32); // (an f32 product truncated gives 499)
        assert_eq!(p.current_time(), 0.5, "the position is the target at once");
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "seek:500", "the start of frame 15 at 30 fps, not frame 14");
        s.listener().on_seek_completed(500);
        c.run_current();
        assert_eq!(p.current_time(), 0.5, "and doesn't move when the seek completes");
    });
}

fn seek_is_clamped_and_ignored_without_media() {
    contract(|c| {
        let p = &c.player;
        p.seek_to(300.0);
        assert_eq!(p.slider_pos(), 0.0, "no media, no seek");
        let s = c.open_ready(PLAY, 10_000);
        p.seek_to(5_000.0);
        c.run_current();
        assert_eq!(p.slider_pos(), 1000.0);
        assert_eq!(s.commands().last().unwrap(), "seek:10000");
    });
}

fn a_paused_position_never_moves() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        s.set_position_ms(2_000);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        p.pause();
        c.run_current();
        s.set_position_ms(2_040); // (the engine settles a frame later)
        c.advance_time_by(POSITION_TICK_MS * 3);
        c.run_current();
        assert_eq!(p.current_time(), 2.04, "the settled position");
        s.set_position_ms(2_500); // (an engine's clock drifting while paused)
        c.advance_time_by(POSITION_TICK_MS * 20);
        c.run_current();
        assert_eq!(p.current_time(), 2.04, "then nothing moves while paused");
    });
}

fn paused_the_position_is_the_frame_on_screen() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        s.set_position_ms(2_050); // (the audio clock)
        s.set_displayed_frame_ms(Some(2_034)); // (frame 61 is what the user sees)
        p.pause();
        c.run_current();
        c.advance_time_by(POSITION_TICK_MS * 3);
        c.run_current();
        assert_eq!(p.current_time(), 2.034);
    });
}

fn a_paused_seek_reports_its_target_exactly() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PAUSE, 6_000);
        p.seek_to(2_500.0 / 6.0);
        c.run_current();
        s.listener().on_seek_completed(2_466);
        s.set_position_ms(2_466);
        c.advance_time_by(POSITION_TICK_MS * 10);
        c.run_current();
        assert!((p.current_time() - 2.5).abs() <= 0.0005, "{}", p.current_time());
    });
}

fn the_trace_records_every_discrete_change_once() {
    traced(|c| {
        let s = c.open_ready(PLAY, 10_000);
        s.listener().on_ended();
        c.run_current();
        let states: Vec<String> = c
            .trace()
            .iter()
            .map(|t| match t {
                PlayerTrace::State { has_media, is_loading, is_playing, .. } => {
                    format!("{has_media}/{is_loading}/{is_playing}")
                }
                other => other.to_string(),
            })
            .collect();
        assert_eq!(states, ["false/true/false", "true/false/true", "true/false/false", "Ended"]);
    });
}

fn the_end_stops_once_and_calls_back_once() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        let (ended, on_ended) = counter();
        p.set_on_playback_ended(Some(on_ended));
        s.listener().on_ended();
        s.listener().on_ended();
        c.run_current();
        assert_eq!(ended.get(), 1);
        assert!(!p.is_playing());
        assert_eq!(p.slider_pos(), 1000.0);
        assert_eq!(p.current_time(), p.duration());
        assert_eq!(s.commands().last().unwrap(), "pause");
    });
}

fn play_after_the_end_starts_over() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        s.listener().on_ended();
        c.run_current();
        p.play();
        c.run_current();
        let commands = s.commands();
        assert_eq!(commands[commands.len() - 2..], ["seek:0", "play"]);
        assert!(p.is_playing());
        assert_eq!(p.slider_pos(), 0.0);
    });
}

fn looping_restarts_and_calls_on_restart() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        p.set_loop(true);
        let (restarts, on_restart) = counter();
        let (ended, on_ended) = counter();
        p.set_on_restart(Some(on_restart));
        p.set_on_playback_ended(Some(on_ended));
        s.listener().on_ended();
        c.run_current();
        assert_eq!(restarts.get(), 1);
        assert_eq!(ended.get(), 0);
        assert!(p.is_playing());
        let commands = s.commands();
        assert_eq!(commands[commands.len() - 2..], ["seek:0", "play"]);
    });
}

fn a_native_loop_is_delegated_and_reported_the_same_way() {
    contract(|c| {
        let p = &c.player;
        open(p, "a.mp4", PLAY);
        c.run_current();
        let s = c.last();
        s.set_loops_natively(true);
        s.ready_default();
        c.run_current();
        let (restarts, on_restart) = counter();
        p.set_on_restart(Some(on_restart));
        p.set_loop(true);
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "looping:true");
        s.set_position_ms(9_900);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        s.listener().on_looped();
        c.run_current();
        assert_eq!(restarts.get(), 1);
        assert_eq!(p.current_time(), 0.0);
        assert!(p.is_playing());
        assert!(!s.commands().iter().any(|c| c.starts_with("seek")), "no seek: the engine loops itself");
        p.set_loop(false);
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "looping:false");
    });
}

fn stop_rewinds_pauses_and_keeps_the_media() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        p.seek_to(400.0);
        p.stop();
        assert!(!p.is_playing());
        assert_eq!(p.slider_pos(), 0.0);
        assert!(p.has_media());
        c.run_current();
        let commands = s.commands();
        assert_eq!(commands[commands.len() - 2..], ["pause", "seek:0"]);
    });
}

/// (stage 20) A media that can't be sought in (a live stream served as one progressive file) has no start to go back
/// to: stop() releases its session — its connection closed —, as Media3's `ExoPlayer.stop()`, the item and the
/// playlist kept; play() opens it anew (Media3's `prepare()`), a new session, from its start.
fn stop_releases_an_unseekable_media_and_play_opens_it_anew() {
    traced(|c| {
        let p = &c.player;
        let live = MediaInfo { seekable: false, ..MediaInfo::new(0, 320, 240) };
        open(p, "http://phone.local/live.mp4", PLAY);
        c.run_current();
        let first = c.last();
        first.listener().on_ready(live.clone());
        c.run_current();
        assert!(p.is_playing() && !p.is_seekable());
        first.set_position_ms(42_000);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert_eq!(p.current_time(), 42.0);
        p.stop();
        // (what is read says so at once)
        assert!(!p.is_playing());
        assert_eq!((p.current_time(), p.slider_pos()), (0.0, 0.0));
        assert!(p.has_media() && !p.is_loading());
        assert!(!first.released(), "released on the serialized queue");
        c.run_current();
        assert!(first.released(), "{:?}", first.commands());
        assert!(!first.commands().iter().any(|c| c.starts_with("seek")), "{:?}", first.commands());
        assert_eq!(c.engine.sessions().len(), 1, "nothing opened until play()");
        assert_eq!((p.current_index(), p.playlist().len()), (0, 1));
        assert!(p.has_media() && !p.is_playing() && !p.is_loading() && p.error().is_none());
        assert!(p.tracks().is_empty());
        assert_eq!(
            c.trace().last(),
            Some(&PlayerTrace::State { has_media: true, is_loading: false, is_playing: false, error: None })
        );
        // (the released session's events are none of the state's; the position stays at 0)
        let (ended, on_ended) = counter();
        p.set_on_playback_ended(Some(on_ended));
        first.listener().on_buffering(true);
        first.listener().on_ended();
        c.advance_time_by(POSITION_TICK_MS * 3);
        c.run_current();
        assert_eq!((ended.get(), p.current_time(), p.is_loading()), (0, 0.0, false));
        // (a seek has nowhere to go; pause and stop again change nothing)
        p.seek_to_millis(1_000);
        p.pause();
        p.stop();
        c.run_current();
        assert_eq!((c.engine.sessions().len(), p.current_time()), (1, 0.0));
        p.play();
        assert!(p.is_loading() && !p.has_media() && !p.is_playing(), "opening anew");
        c.run_current();
        let second = c.last();
        assert_eq!(c.engine.sessions().len(), 2);
        assert_eq!(second.uri(), "http://phone.local/live.mp4");
        second.listener().on_ready(live);
        c.run_current();
        assert!(p.has_media() && p.is_playing() && !p.is_loading());
        assert_eq!(second.commands().last().unwrap(), "play");
        assert!(!second.commands().iter().any(|c| c.starts_with("seek")), "{:?}", second.commands());
        assert_eq!(p.current_index(), 0);
    });
}

/// (stage 20) stop() while a media is still opening (its seekability not known yet) releases it too; play() opens it
/// anew, and any other open (next, a new playlist) forgets the stop.
fn stop_while_opening_releases_it_and_play_opens_it_anew() {
    contract(|c| {
        let p = &c.player;
        open(p, "http://phone.local/live.mp4", PLAY);
        // (stopped before the queue even opened it)
        p.stop();
        assert!(!p.is_loading() && !p.has_media() && !p.is_playing());
        c.run_current();
        let first = c.last();
        assert!(first.released());
        first.ready(0, 320, 240);
        c.run_current();
        assert!(!p.has_media() && !p.is_loading(), "the released session's ready is ignored");
        p.play();
        c.run_current();
        let second = c.last();
        assert_eq!(c.engine.sessions().len(), 2);
        second.ready(10_000, 320, 240);
        c.run_current();
        assert!(p.has_media() && p.is_playing());
        // (once ready, a seekable media keeps its session on stop: paused at its start)
        p.stop();
        c.run_current();
        assert!(!second.released());
        let commands = second.commands();
        assert_eq!(commands[commands.len() - 2..], ["pause", "seek:0"]);
        // (another open after a releasing stop opens what it asks for, once)
        playlist(p, vec![MediaItem::new("http://phone.local/a.mp4"), MediaItem::new("file:///b.mp4")], 0, PLAY);
        c.run_current();
        p.stop();
        c.run_current();
        p.next();
        c.run_current();
        assert_eq!(c.last().uri(), "file:///b.mp4");
        assert_eq!(c.engine.sessions().len(), 4);
        c.last().ready(10_000, 320, 240);
        c.run_current();
        // (stopped, it opens paused, as next() after any stop does)
        assert!(p.has_media() && !p.is_playing());
        assert_eq!(p.current_index(), 1);
    });
}

fn restart_after_the_end_plays_from_the_start() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        s.listener().on_ended();
        c.run_current();
        p.restart();
        c.run_current();
        assert!(p.is_playing());
        assert_eq!(s.commands().last().unwrap(), "play");
        assert!(s.commands().contains(&"seek:0".to_string()));
    });
}

fn a_pause_by_the_engine_is_reflected_and_stays() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        s.listener().on_paused_by_engine();
        c.run_current();
        assert!(!p.is_playing());
        p.play();
        c.run_current();
        assert!(p.is_playing());
        assert_eq!(s.commands().last().unwrap(), "play");
    });
}

fn buffering_is_loading() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        s.listener().on_buffering(true);
        c.run_current();
        assert!(p.is_loading());
        assert!(p.is_playing(), "buffering doesn't pause");
        s.listener().on_buffering(false);
        c.run_current();
        assert!(!p.is_loading());
    });
}

fn position_is_published_while_playing_but_not_while_dragging() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 20_000);
        s.set_position_ms(5_000);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert_eq!(p.slider_pos(), 250.0);
        assert_eq!(p.position_text(), "00:05");
        p.seek_start(900.0);
        s.set_position_ms(6_000);
        c.advance_time_by(POSITION_TICK_MS * 2);
        c.run_current();
        assert_eq!(p.slider_pos(), 900.0, "a drag owns the slider");
        p.seek_finished();
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "seek:18000");
        assert!(!p.user_dragging());
    });
}

fn an_unbounded_stream_keeps_the_slider_at_zero_and_ignores_seeks() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 0);
        s.set_position_ms(42_000);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert_eq!(p.slider_pos(), 0.0);
        assert_eq!(p.current_time(), 42.0);
        p.seek_to(500.0);
        p.seek_to_millis(10_000);
        // (ignored at once too: neither the slider nor the position moves)
        assert_eq!(p.slider_pos(), 0.0);
        assert_eq!(p.current_time(), 42.0);
        c.run_current();
        assert!(!s.commands().iter().any(|c| c.starts_with("seek")));
    });
}

fn a_live_stream_seeks_within_its_window() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 0);
        s.set_seekable_ms(Some(0..=6_000));
        s.set_position_ms(5_000);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert!(p.is_live());
        assert_eq!((p.seekable_start_ms(), p.seekable_end_ms()), (0, 6_000));
        p.seek_to_millis(1_200);
        assert_eq!(p.position_ms(), 1_200);
        assert_eq!(p.slider_pos(), 200.0);
        c.run_current();
        assert!(s.commands().contains(&"seek:1200".to_string()), "{:?}", s.commands());
        p.seek_to(500.0);
        c.run_current();
        assert!(s.commands().contains(&"seek:3000".to_string()), "the slider spans the window: {:?}", s.commands());
        p.seek_to_millis(60_000);
        c.run_current();
        assert!(s.commands().contains(&"seek:6000".to_string()), "clamped to the live edge: {:?}", s.commands());
    });
}

fn an_error_during_playback_drops_the_media() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        s.listener().on_error(SessionErrorKind::Network, "connection reset");
        c.run_current();
        assert!(matches!(p.error(), Some(VideoPlayerError::NetworkError { .. })));
        assert!(!p.has_media());
        assert!(!p.is_playing());
        assert!(s.released());
        p.clear_error();
        assert_eq!(p.error(), None);
    });
}

fn video_size_changes_update_the_video_size() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        s.listener().on_video_size(1080, 1920);
        c.run_current();
        assert_eq!((p.video_width(), p.video_height()), (1080, 1920));
        assert_eq!(p.metadata().height(), Some(1920));
    });
}

/// (stage 20) A media changed as it plays (an edit previewed): its length and size follow, its position kept,
/// clamped to a shorter length.
fn a_media_changed_while_open_keeps_its_position() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PAUSE, 10_000);
        p.seek_to_millis(4_000);
        c.run_current();
        s.listener().on_seek_completed(4_000);
        c.run_current();
        s.listener().on_media_info_changed(MediaInfo::new(12_000, 1280, 720));
        c.run_current();
        assert_eq!(p.duration_ms(), 12_000);
        assert_eq!((p.video_width(), p.video_height()), (1280, 720));
        assert_eq!(p.position_ms(), 4_000);
        assert!(p.has_media() && !p.is_playing());
        s.listener().on_media_info_changed(MediaInfo::new(3_000, 1280, 720));
        c.run_current();
        assert_eq!(p.duration_ms(), 3_000);
        assert_eq!(p.position_ms(), 3_000);
        assert!((p.slider_pos() - 1000.0).abs() < 1e-3, "{}", p.slider_pos());
    });
}

fn audio_only_media_has_no_video_size() {
    contract(|c| {
        let p = &c.player;
        open(p, "a.m4a", PLAY);
        c.run_current();
        c.last().listener().on_ready(MediaInfo::new(1_000, 0, 0));
        c.run_current();
        assert!(p.has_media());
        assert_eq!(p.metadata().width(), None);
        assert_eq!((p.video_width(), p.video_height()), (0, 0));
    });
}

fn dispose_releases_once_and_silences_everything() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        let (ended, on_ended) = counter();
        p.set_on_playback_ended(Some(on_ended));
        p.dispose();
        p.dispose();
        assert!(!p.is_playing());
        c.run_current();
        assert!(s.released());
        p.play();
        p.seek_to(100.0);
        open(p, "again.mp4", PLAY);
        s.listener().on_ended();
        c.run_current();
        assert_eq!(ended.get(), 0);
        assert_eq!(c.engine.sessions().len(), 1, "no open after dispose");
    });
}

fn commands_queued_before_dispose_never_reach_a_released_session() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        p.pause();
        p.seek_to(10.0);
        p.dispose();
        c.run_current();
        assert!(s.released());
        assert!(!s.used_after_release());
    });
}

fn assets_resolve_through_the_engine() {
    contract(|c| {
        let p = &c.player;
        kompoz_runtime::named_args!(p.open_asset("intro.mp4", initializeplayer_state = PLAY));
        c.run_current();
        assert_eq!(c.last().uri(), "asset:///intro.mp4");
        let missing = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            kompoz_runtime::named_args!(p.open_asset("missing.mp4", initializeplayer_state = PLAY))
        }));
        assert!(missing.is_err(), "unsupported: it panics as Nucleus throws");
    });
}

fn millisecond_seeks_land_exactly_and_clamp() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        p.seek_to_millis(1_234);
        assert_eq!(p.position_ms(), 1_234);
        c.run_current();
        assert!(s.commands().contains(&"seek:1234".to_string()), "{:?}", s.commands());
        s.listener().on_seek_completed(1_200);
        c.run_current();
        assert_eq!(p.position_ms(), 1_234);
        p.seek_to_millis(i64::MAX);
        c.run_current();
        assert!(s.commands().contains(&format!("seek:{}", p.duration_ms())), "{:?}", s.commands());
    });
}

/// (KompozR's own) Tracks and cues reach the state; a selection goes to the engine; clearing the text track clears
/// the cues at once; a key-frame seek's position is where it landed.
fn tracks_cues_and_key_frame_seeks() {
    contract(|c| {
        let p = &c.player;
        let s = c.open_ready(PLAY, 10_000);
        let audio =
            MediaTrack { language: Some("en".into()), selected: true, ..MediaTrack::new("a:0", TrackType::AUDIO) };
        let text = MediaTrack { language: Some("tr".into()), ..MediaTrack::new("t:0", TrackType::TEXT) };
        s.listener().on_tracks(vec![audio.clone(), text.clone()]);
        s.listener().on_cues(vec!["Merhaba".into()]);
        c.run_current();
        assert_eq!(p.tracks(), [audio, text.clone()]);
        assert_eq!(p.cues(), ["Merhaba"]);
        p.select_track(&text);
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "select:t:0");
        // (a track the device can't play is never asked for)
        p.select_track(&MediaTrack { playable: false, ..MediaTrack::new("a:1", TrackType::AUDIO) });
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "select:t:0");
        p.clear_track_selection(TrackType::TEXT);
        assert!(p.cues().is_empty());
        c.run_current();
        assert_eq!(s.commands().last().unwrap(), "clear:TEXT");
        s.set_seeks_to_key_frames(true);
        p.set_seek_mode(SeekMode::CLOSEST_SYNC);
        p.seek_to_millis(4_200);
        c.run_current();
        s.listener().on_seek_completed(4_000);
        c.run_current();
        assert_eq!(p.position_ms(), 4_000, "a key-frame seek lands on the key frame");
    });
}

/// (KompozR's own) An engine's tracks come before its ready (ExoPlayer's onTracksChanged before STATE_READY): a UI
/// that reads them as the media gets ready sees them, whichever way the engine reports the two — one after the
/// other from its thread, or together.
fn the_tracks_are_known_as_the_media_gets_ready() {
    let audio = MediaTrack { language: Some("en".into()), selected: true, ..MediaTrack::new("a:0", TrackType::AUDIO) };
    let text = MediaTrack { language: Some("tr".into()), ..MediaTrack::new("t:0", TrackType::TEXT) };
    let tracks = vec![audio, text];
    for together in [false, true] {
        contract(|c| {
            let p = &c.player;
            // What a UI reading the tracks as the state turns ready (the trace's first state with the media) sees.
            let seen = Rc::new(RefCell::new(None));
            let (reader, record) = (p.clone(), seen.clone());
            p.set_trace_observer(Some(Rc::new(move |t| {
                if let PlayerTrace::State { has_media: true, .. } = t
                    && record.borrow().is_none()
                {
                    *record.borrow_mut() = Some(reader.tracks());
                }
            })));
            open(p, "file:///clip.mp4", PLAY);
            c.run_current();
            let s = c.last();
            let info = MediaInfo::new(10_000, 320, 240);
            if together {
                s.listener().on_tracks_and_ready(tracks.clone(), info);
            } else {
                s.listener().on_tracks(tracks.clone());
                s.listener().on_ready(info);
            }
            c.run_current();
            assert!(p.has_media());
            assert_eq!(seen.borrow().as_ref(), Some(&tracks), "ready knows its tracks (together: {together})");
            assert_eq!(p.tracks(), tracks);
            p.set_trace_observer(None);
        });
    }
}

// ---- PlaylistContractTest ----

fn items() -> Vec<MediaItem> {
    vec![MediaItem::new("a.mp4"), MediaItem::new("b.mp4"), MediaItem::new("c.mp4")]
}

fn the_next_item_is_prepared_ahead_and_swapped_in_without_loading() {
    traced(|c| {
        let p = &c.player;
        playlist(p, items(), 0, PLAY);
        c.run_current();
        let a = c.last();
        a.ready_default();
        c.run_current();
        c.near_end(&a, 10_000);
        assert_eq!(c.engine.sessions().len(), 2, "the next item is opened ahead");
        let b = c.last();
        assert_eq!(b.uri(), "b.mp4");
        assert!(!b.commands().contains(&"play".to_string()), "prepared paused");
        b.ready(4_000, 320, 240);
        c.run_current();
        c.trace.borrow_mut().clear();
        a.listener().on_ended();
        c.run_current();
        assert!(a.released());
        assert_eq!(p.current_index(), 1);
        assert!(p.is_playing() && p.has_media() && !p.is_loading());
        assert_eq!(p.duration(), 4.0);
        assert_eq!(p.current_time(), 0.0);
        assert!(b.commands().contains(&"play".to_string()));
        assert_eq!(c.trace(), [PlayerTrace::ItemChanged { index: 1 }], "no loading state in between");
    });
}

/// The tracks a prepared item told while it waited are its own once it plays, and the previous item's go (an engine
/// tells them once, as the media opens: GStreamer's doesn't tell them again when its session comes in).
fn a_swapped_in_item_has_its_own_tracks() {
    contract(|c| {
        let p = &c.player;
        playlist(p, items(), 0, PLAY);
        c.run_current();
        let a = c.last();
        a.ready_default();
        let two = vec![
            MediaTrack { language: Some("en".into()), selected: true, ..MediaTrack::new("a:0", TrackType::AUDIO) },
            MediaTrack { language: Some("fr".into()), ..MediaTrack::new("a:1", TrackType::AUDIO) },
        ];
        a.listener().on_tracks(two.clone());
        c.run_current();
        assert_eq!(p.tracks(), two);
        c.near_end(&a, 10_000);
        let b = c.last();
        let one = vec![MediaTrack { selected: true, ..MediaTrack::new("a:0", TrackType::AUDIO) }];
        b.listener().on_tracks(one.clone());
        b.ready(4_000, 320, 240);
        c.run_current();
        assert_eq!(p.tracks(), two, "the prepared item's tracks wait for its turn");
        a.listener().on_ended();
        c.run_current();
        assert_eq!(p.current_index(), 1);
        assert_eq!(p.tracks(), one);
    });
}

fn an_unprepared_next_item_opens_at_the_end() {
    traced(|c| {
        let p = &c.player;
        playlist(p, items(), 0, PLAY);
        c.run_current();
        c.last().ready_default();
        c.run_current();
        c.last().listener().on_ended();
        c.run_current();
        assert_eq!(p.current_index(), 1);
        assert_eq!(c.last().uri(), "b.mp4");
        assert!(p.is_loading());
        c.last().ready_default();
        c.run_current();
        assert!(p.is_playing());
        assert!(c.trace().contains(&PlayerTrace::ItemChanged { index: 1 }));
        assert!(!c.trace().contains(&PlayerTrace::Ended));
    });
}

fn the_end_of_the_last_item_ends_the_playlist_once() {
    traced(|c| {
        let p = &c.player;
        let (ended, on_ended) = counter();
        p.set_on_playback_ended(Some(on_ended));
        playlist(p, items(), 2, PLAY);
        c.run_current();
        c.last().ready_default();
        c.run_current();
        c.last().listener().on_ended();
        c.run_current();
        assert_eq!(p.current_index(), 2);
        assert!(!p.is_playing());
        assert_eq!(c.trace().iter().filter(|t| **t == PlayerTrace::Ended).count(), 1);
        c.run_current();
        assert_eq!(ended.get(), 1);
    });
}

fn repeat_all_goes_back_to_the_first_item() {
    traced(|c| {
        let p = &c.player;
        p.set_repeat_mode(RepeatMode::ALL);
        playlist(p, items(), 2, PLAY);
        c.run_current();
        c.last().ready_default();
        c.run_current();
        c.last().listener().on_ended();
        c.run_current();
        assert_eq!(p.current_index(), 0);
        assert_eq!(c.last().uri(), "a.mp4");
        assert!(c.trace().contains(&PlayerTrace::ItemChanged { index: 0 }));
    });
}

fn repeat_one_loops_the_item() {
    contract(|c| {
        let p = &c.player;
        playlist(p, items(), 0, PLAY);
        p.set_repeat_mode(RepeatMode::ONE);
        assert!(p.r#loop());
        c.run_current();
        let a = c.last();
        a.ready_default();
        c.run_current();
        c.near_end(&a, 10_000);
        assert_eq!(c.engine.sessions().len(), 1, "no next item to prepare while looping");
        a.listener().on_ended();
        c.run_current();
        assert_eq!(p.current_index(), 0);
        assert!(!a.released());
    });
}

fn next_previous_and_skip_to_navigate() {
    contract(|c| {
        let p = &c.player;
        playlist(p, items(), 0, PAUSE);
        c.run_current();
        c.last().ready_default();
        c.run_current();
        p.next();
        assert_eq!(p.current_index(), 1);
        assert!(p.is_loading(), "the next item loads at once");
        c.run_current();
        assert_eq!(c.last().uri(), "b.mp4");
        c.last().ready_default();
        c.run_current();
        assert!(!p.is_playing(), "keeps paused");
        p.skip_to(2);
        c.run_current();
        c.last().ready_default();
        c.run_current();
        assert!(!p.has_next());
        p.next();
        c.run_current();
        assert_eq!(p.current_index(), 2, "no next item: nothing");
        p.previous();
        c.run_current();
        assert_eq!(p.current_index(), 1, "within the first seconds: the previous item");
    });
}

fn previous_after_the_first_seconds_restarts_the_item() {
    contract(|c| {
        let p = &c.player;
        playlist(p, items(), 1, PLAY);
        c.run_current();
        let b = c.last();
        b.ready_default();
        c.run_current();
        b.set_position_ms(5_000);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        p.previous();
        assert_eq!(p.current_index(), 1);
        assert_eq!(p.position_ms(), 0);
        c.run_current();
        assert!(b.commands().contains(&"seek:0".to_string()));
    });
}

fn shuffle_plays_every_item_once_per_pass() {
    contract(|c| {
        let p = &c.player;
        let many: Vec<MediaItem> = (0..6).map(|i| MediaItem::new(format!("{i}.mp4"))).collect();
        p.set_shuffle(true);
        playlist(p, many.clone(), 3, PLAY);
        c.run_current();
        let mut seen = vec![p.current_index()];
        for _ in 0..many.len() - 1 {
            c.last().ready_default();
            c.run_current();
            c.last().listener().on_ended();
            c.run_current();
            seen.push(p.current_index());
        }
        assert_eq!(seen[0], 3);
        let mut sorted = seen.clone();
        sorted.sort();
        assert_eq!(sorted, (0..6).collect::<Vec<_>>());
        assert!(!p.has_next());
    });
}

fn a_next_item_that_fails_while_prepared_reports_its_error_at_its_turn() {
    contract(|c| {
        let p = &c.player;
        playlist(p, items(), 0, PLAY);
        c.run_current();
        let a = c.last();
        a.ready_default();
        c.run_current();
        c.near_end(&a, 10_000);
        c.last().listener().on_error(SessionErrorKind::Source, "gone");
        c.run_current();
        assert!(p.is_playing() && p.error().is_none(), "the current item is unaffected");
        a.listener().on_ended();
        c.run_current();
        assert_eq!(p.current_index(), 1);
        c.last().listener().on_error(SessionErrorKind::Source, "gone");
        c.run_current();
        assert!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })));
        p.next();
        c.run_current();
        assert_eq!(p.current_index(), 2, "next() recovers");
        assert_eq!(p.error(), None);
    });
}

fn an_engine_that_queues_continues_into_the_next_item_in_its_own_session() {
    traced(|c| {
        let p = &c.player;
        playlist(p, items(), 0, PLAY);
        c.run_current();
        let a = c.last();
        a.set_queues_next(true);
        a.ready_default();
        c.run_current();
        c.near_end(&a, 10_000);
        assert_eq!(c.engine.sessions().len(), 1, "no second session");
        assert!(a.commands().contains(&"queue:b.mp4".to_string()));
        c.trace.borrow_mut().clear();
        a.listener().on_item_transition(MediaInfo::new(4_000, 320, 240));
        c.run_current();
        assert_eq!(p.current_index(), 1);
        assert_eq!(p.duration(), 4.0);
        assert_eq!(p.current_time(), 0.0);
        assert!(p.is_playing() && p.has_media() && !p.is_loading());
        assert!(!a.released());
        assert_eq!(c.trace(), [PlayerTrace::ItemChanged { index: 1 }]);
        p.set_shuffle(true);
        c.run_current();
        c.near_end(&a, 4_000);
        p.set_repeat_mode(RepeatMode::ALL);
        c.run_current();
        assert!(a.commands().contains(&"clearNext".to_string()), "a queued item the playlist no longer follows");
    });
}

/// (stage 21) An engine that overlaps two items itself is told the crossfade, and the next item is queued in its
/// session that much earlier.
fn an_engine_that_crossfades_is_told_and_queues_the_next_item_earlier() {
    contract(|c| {
        let p = &c.player;
        p.set_crossfade(Some(MediaCrossfade { duration_ms: 2_000, curve: CrossfadeCurve::LINEAR }));
        assert_eq!(p.crossfade().map(|f| f.duration_ms), Some(2_000));
        playlist(p, items(), 0, PLAY);
        c.run_current();
        let a = c.last();
        a.set_queues_next(true);
        a.set_crossfades(true);
        a.ready_default();
        c.run_current();
        assert!(a.commands().contains(&"crossfade:2000:LINEAR".to_string()), "{:?}", a.commands());
        a.set_position_ms(10_000 - PRELOAD_MS - 2_000 + 1);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert!(a.commands().contains(&"queue:b.mp4".to_string()), "{:?}", a.commands());
        assert_eq!(c.engine.sessions().len(), 1, "no second session");
        // (none: off again, told as no crossfade)
        p.set_crossfade(Some(MediaCrossfade { duration_ms: 0, curve: CrossfadeCurve::LINEAR }));
        assert_eq!(p.crossfade(), None, "an overlap of nothing is no crossfade");
    });
}

/// (stage 21) An engine that can't overlap two items: the player plays the next one in a session of its own over the
/// current one's last part, their volumes along the curve, the item changing as it starts.
fn the_player_crossfades_two_sessions_where_the_engine_cannot() {
    traced(|c| {
        let p = &c.player;
        p.set_crossfade(Some(MediaCrossfade { duration_ms: 1_000, curve: CrossfadeCurve::LINEAR }));
        playlist(p, items(), 0, PLAY);
        c.run_current();
        let a = c.last();
        a.set_queues_next(true);
        a.ready_default();
        c.run_current();
        a.set_position_ms(10_000 - PRELOAD_MS - 1_000 + 1);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert!(!a.commands().iter().any(|x| x.starts_with("queue:")), "not queued: {:?}", a.commands());
        let b = c.last();
        assert_eq!(b.uri(), "b.mp4");
        b.ready_default();
        c.run_current();
        assert!(!b.commands().contains(&"play".to_string()), "prepared paused: {:?}", b.commands());
        c.trace.borrow_mut().clear();
        a.set_position_ms(9_000);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert_eq!(p.current_index(), 1, "the item changes as the next one starts");
        assert_eq!(c.trace(), [PlayerTrace::ItemChanged { index: 1 }]);
        assert!(!a.released(), "the ending item plays on");
        assert!(b.commands().contains(&"play".to_string()), "{:?}", b.commands());
        assert!(b.commands().contains(&"volume:0.0".to_string()), "{:?}", b.commands());
        a.set_position_ms(9_500);
        c.advance_time_by(40);
        c.run_current();
        assert_eq!(a.commands().last().map(String::as_str), Some("volume:0.5"), "{:?}", a.commands());
        assert_eq!(b.commands().last().map(String::as_str), Some("volume:0.5"), "{:?}", b.commands());
        p.pause();
        c.run_current();
        assert!(a.commands().ends_with(&["pause".to_string()]), "both paused: {:?}", a.commands());
        p.play();
        c.run_current();
        a.set_position_ms(10_000);
        c.advance_time_by(40);
        c.run_current();
        assert!(a.released(), "released at the overlap's end");
        assert_eq!(b.commands().last().map(String::as_str), Some("volume:1.0"), "{:?}", b.commands());
        assert!(!b.released());
    });
}

/// (stage 21) The preferred output device goes on with a gapless playlist: the next item queued in the session plays on
/// it, and a device chosen mid-playlist moves the session without dropping what was queued.
fn a_queued_next_item_plays_on_the_preferred_device_and_a_new_device_keeps_it_queued() {
    contract(|c| {
        let p = &c.player;
        let dac = kompoz_audio::AudioDeviceInfo::output("alsa_output.usb-dac", "USB DAC", 11);
        let speakers = kompoz_audio::AudioDeviceInfo::output("alsa_output.speakers", "Speakers", 2);
        p.set_preferred_audio_device(Some(dac));
        playlist(p, items(), 0, PLAY);
        c.run_current();
        let a = c.last();
        a.set_queues_next(true);
        a.ready_default();
        c.run_current();
        assert!(a.commands().contains(&"audioDevice:alsa_output.usb-dac".to_string()), "{:?}", a.commands());
        c.near_end(&a, 10_000);
        assert!(a.commands().contains(&"queue:b.mp4".to_string()), "{:?}", a.commands());
        p.set_preferred_audio_device(Some(speakers));
        c.run_current();
        assert_eq!(a.commands().last().map(String::as_str), Some("audioDevice:alsa_output.speakers"));
        assert!(!a.commands().contains(&"clearNext".to_string()), "still queued: {:?}", a.commands());
        a.listener().on_item_transition(MediaInfo::new(4_000, 320, 240));
        c.run_current();
        assert_eq!(p.current_index(), 1);
        assert_eq!(c.engine.sessions().len(), 1, "the next item in the same session, on its device");
        assert!(p.is_audio_device_routed());
    });
}

/// (stage 21) The player's own crossfade: the next item's session opens on the preferred device, and a device chosen
/// during the overlap moves both items.
fn a_crossfade_of_the_players_own_plays_both_items_on_the_preferred_device() {
    contract(|c| {
        let p = &c.player;
        let dac = kompoz_audio::AudioDeviceInfo::output("alsa_output.usb-dac", "USB DAC", 11);
        let speakers = kompoz_audio::AudioDeviceInfo::output("alsa_output.speakers", "Speakers", 2);
        p.set_preferred_audio_device(Some(dac));
        p.set_crossfade(Some(MediaCrossfade { duration_ms: 1_000, curve: CrossfadeCurve::LINEAR }));
        playlist(p, items(), 0, PLAY);
        c.run_current();
        let a = c.last();
        a.ready_default();
        c.run_current();
        a.set_position_ms(10_000 - PRELOAD_MS - 1_000 + 1);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        let b = c.last();
        assert_eq!(b.uri(), "b.mp4");
        assert!(b.commands().contains(&"audioDevice:alsa_output.usb-dac".to_string()), "{:?}", b.commands());
        b.ready_default();
        c.run_current();
        a.set_position_ms(9_000);
        c.advance_time_by(POSITION_TICK_MS + 1);
        c.run_current();
        assert_eq!(p.current_index(), 1, "the overlap under way");
        assert!(!a.released());
        p.set_preferred_audio_device(Some(speakers));
        c.run_current();
        let moved = "audioDevice:alsa_output.speakers".to_string();
        assert!(a.commands().contains(&moved), "the item fading out moves: {:?}", a.commands());
        assert!(b.commands().contains(&moved), "the item fading in moves: {:?}", b.commands());
    });
}

fn open_uri_is_a_one_item_playlist() {
    contract(|c| {
        let p = &c.player;
        open(p, "x.mp4", PLAY);
        assert_eq!(p.playlist(), [MediaItem::new("x.mp4")]);
        assert_eq!(p.current_index(), 0);
        assert!(!p.has_next());
    });
}

/// (KompozR's own) `on_item_changed` is called with the new index; headers go with the item's open.
fn item_changes_are_called_back_and_headers_reach_the_engine() {
    contract(|c| {
        let p = &c.player;
        let changed = Rc::new(RefCell::new(Vec::new()));
        let log = changed.clone();
        p.set_on_item_changed(Some(Rc::new(move |i| log.borrow_mut().push(i))));
        let headers: std::collections::BTreeMap<String, String> =
            [("Authorization".to_string(), "Bearer x".to_string())].into();
        kompoz_runtime::named_args!(p.open_uri_with_headers(
            "https://example.org/a.mp4",
            headers.clone(),
            initializeplayer_state = PLAY
        ));
        c.run_current();
        assert_eq!(c.last().headers(), headers);
        playlist(p, items(), 0, PLAY);
        c.run_current();
        c.last().ready_default();
        c.run_current();
        c.last().listener().on_ended();
        c.run_current();
        assert_eq!(*changed.borrow(), [1]);
    });
}

// ---- VideoPlayerErrorTest ----

fn video_player_errors() {
    let codec = VideoPlayerError::CodecError { message: "Unsupported codec".into() };
    assert_eq!(codec.message(), "Unsupported codec");
    let as_codec: Option<VideoPlayerErrorCodecError> = codec.kt_as_safe();
    assert_eq!(as_codec.map(|e| e.message()).as_deref(), Some("Unsupported codec"));
    let network: Option<VideoPlayerErrorNetworkError> = codec.kt_as_safe();
    assert!(network.is_none());
    assert_eq!(VideoPlayerError::NetworkError { message: "Connection timeout".into() }.message(), "Connection timeout");
    assert_eq!(VideoPlayerError::SourceError { message: "File not found".into() }.message(), "File not found");
    assert_eq!(VideoPlayerError::UnknownError { message: "Unexpected error".into() }.message(), "Unexpected error");
    let same = |m: &str| VideoPlayerError::CodecError { message: m.into() };
    assert_eq!(same("Same error"), same("Same error"));
    assert_ne!(same("Same error"), same("Different error"));
    assert_ne!(same("Same error"), VideoPlayerError::NetworkError { message: "Same error".into() });
    let all = [
        VideoPlayerError::CodecError { message: "Codec error".into() },
        VideoPlayerError::NetworkError { message: "Network error".into() },
        VideoPlayerError::SourceError { message: "Source error".into() },
        VideoPlayerError::UnknownError { message: "Unknown error".into() },
    ];
    for (i, a) in all.iter().enumerate() {
        for (j, b) in all.iter().enumerate() {
            assert_eq!(i == j, a == b, "{a} vs {b}");
        }
    }
    assert_eq!(all[0].to_string(), "CodecError(message=Codec error)");
}

// ---- VideoMetadataTest ----

fn video_metadata() {
    assert!(VideoMetadata::default().is_all_null(), "new metadata knows nothing");
    let partial = meta(Some("Test Video".into()), Some(60_000), Some(1920), Some(1080), None, None, None, None, None);
    assert!(!partial.is_all_null());
    assert_eq!(partial.title().as_deref(), Some("Test Video"));
    assert_eq!(partial.duration(), Some(60_000));
    assert_eq!((partial.width(), partial.height()), (Some(1920), Some(1080)));
    assert_eq!((partial.bitrate(), partial.frame_rate(), partial.mime_type()), (None, None, None));
    assert_eq!((partial.audio_channels(), partial.audio_sample_rate()), (None, None));
    let full = meta(
        Some("Complete Test Video".into()),
        Some(120_000),
        Some(3840),
        Some(2160),
        Some(5_000_000),
        Some(30.0),
        Some("video/mp4".into()),
        Some(2),
        Some(48_000),
    );
    assert!(!full.is_all_null());
    assert_eq!(full.frame_rate(), Some(30.0));
    assert_eq!(full.mime_type().as_deref(), Some("video/mp4"));
    assert_eq!((full.audio_channels(), full.audio_sample_rate()), (Some(2), Some(48_000)));
    let m = |title: &str| meta(Some(title.into()), Some(300_000), Some(1280), Some(720), None, None, None, None, None);
    assert_eq!(m("Equality Test"), m("Equality Test"), "equal fields: equal");
    assert_ne!(m("Equality Test"), m("Different Title"));
    let original =
        meta(Some("Original Video".into()), Some(180_000), Some(1920), Some(1080), None, None, None, None, None);
    let copy =
        kompoz_runtime::named_args!(original.copy(title = Some("Modified Video".into()), bitrate = Some(3_000_000)));
    assert_eq!(copy.title().as_deref(), Some("Modified Video"));
    assert_eq!(copy.duration(), original.duration());
    assert_eq!((copy.width(), copy.height()), (original.width(), original.height()));
    assert_eq!(copy.bitrate(), Some(3_000_000));
    assert_eq!(original.title().as_deref(), Some("Original Video"), "the original is unchanged");
    assert_eq!(original.bitrate(), None);
    assert!(original.to_string().starts_with("VideoMetadata(title=Original Video, duration=180000"));
}

/// (KompozR's own) Without a platform engine, media play on the clock (stage 19: `clocked`): a file there plays, one
/// that isn't fails with a source error; an http(s) URL it wasn't given fails as on a device offline (it fetches
/// nothing: ExoPlayer's connection failure, the network's error); a test engine installed is what
/// `create_media_playback_state` opens through.
fn the_platforms_engine_or_the_clock() {
    let dispatcher = Dispatcher::new();
    dispatcher.make_main();
    set_playback_engine_factory(None);
    let p = kompoz_runtime::named_args!(create_media_playback_state());
    open(&p, "a.mp4", PLAY);
    dispatcher.run_ready();
    assert!(matches!(p.error(), Some(VideoPlayerError::SourceError { .. })), "{:?}", p.error());
    open(&p, "http://127.0.0.1:9/clip.mkv", PLAY);
    dispatcher.run_ready();
    assert!(
        matches!(p.error(), Some(VideoPlayerError::NetworkError { ref message }) if message.contains("127.0.0.1:9")),
        "a URL: {:?}",
        p.error()
    );
    p.dispose();
    let p = kompoz_runtime::named_args!(create_media_playback_state());
    open(&p, &format!("{}/../kompoz-media/tests/media/tone.flac", env!("CARGO_MANIFEST_DIR")), PLAY);
    dispatcher.run_ready();
    assert!(p.error().is_none() && p.has_media() && p.duration_ms() == 1500, "{:?}", p.error());
    assert_eq!(p.video_width(), 0, "a sound");
    p.dispose();
    let engine = TestEngine::new();
    engine.install();
    let p = kompoz_runtime::named_args!(create_media_playback_state(audio_only = true));
    open(&p, "b.mp4", PLAY);
    dispatcher.run_ready();
    assert_eq!(engine.last().uri(), "b.mp4");
    p.clear_cache();
    assert_eq!(engine.cache_cleared(), 1);
    p.dispose();
    dispatcher.run_ready();
    set_playback_engine_factory(None);
}

fn main() {
    kompoz_runtime::set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("open_reports_loading_at_once_then_media_when_ready", open_reports_loading_at_once_then_media_when_ready),
        ("open_paused_does_not_play", open_paused_does_not_play),
        ("a_failed_open_reports_its_category", a_failed_open_reports_its_category),
        ("an_engine_that_throws_on_open_is_an_unknown_error", an_engine_that_throws_on_open_is_an_unknown_error),
        ("events_of_a_replaced_session_are_ignored", events_of_a_replaced_session_are_ignored),
        ("open_clears_the_previous_error", open_clears_the_previous_error),
        ("play_before_ready_plays_once_ready", play_before_ready_plays_once_ready),
        ("play_and_pause_update_the_state_synchronously", play_and_pause_update_the_state_synchronously),
        ("a_storm_of_calls_collapses_to_the_last_intent", a_storm_of_calls_collapses_to_the_last_intent),
        ("volume_is_clamped_applied_and_kept_across_sources", volume_is_clamped_applied_and_kept_across_sources),
        (
            "the_preferred_audio_device_reaches_the_engine_and_is_kept_across_sources",
            the_preferred_audio_device_reaches_the_engine_and_is_kept_across_sources,
        ),
        ("speed_is_clamped_to_the_supported_range", speed_is_clamped_to_the_supported_range),
        (
            "audio_effects_reach_the_engine_clamped_and_only_when_changed",
            audio_effects_reach_the_engine_clamped_and_only_when_changed,
        ),
        (
            "skip_silence_reaches_the_engine_and_is_kept_across_opens",
            skip_silence_reaches_the_engine_and_is_kept_across_opens,
        ),
        ("the_output_level_is_the_sessions_measure", the_output_level_is_the_sessions_measure),
        (
            "seek_moves_the_slider_at_once_and_holds_position_until_the_engine_lands",
            seek_moves_the_slider_at_once_and_holds_position_until_the_engine_lands,
        ),
        ("one_completion_ends_a_burst_of_seeks", one_completion_ends_a_burst_of_seeks),
        ("an_older_seek_landing_never_overwrites_a_newer_one", an_older_seek_landing_never_overwrites_a_newer_one),
        ("an_unanswered_seek_stops_holding_the_position_back", an_unanswered_seek_stops_holding_the_position_back),
        ("a_slider_seek_lands_on_the_nearest_millisecond", a_slider_seek_lands_on_the_nearest_millisecond),
        ("seek_is_clamped_and_ignored_without_media", seek_is_clamped_and_ignored_without_media),
        ("a_paused_position_never_moves", a_paused_position_never_moves),
        ("paused_the_position_is_the_frame_on_screen", paused_the_position_is_the_frame_on_screen),
        ("a_paused_seek_reports_its_target_exactly", a_paused_seek_reports_its_target_exactly),
        ("the_trace_records_every_discrete_change_once", the_trace_records_every_discrete_change_once),
        ("the_end_stops_once_and_calls_back_once", the_end_stops_once_and_calls_back_once),
        ("play_after_the_end_starts_over", play_after_the_end_starts_over),
        ("looping_restarts_and_calls_on_restart", looping_restarts_and_calls_on_restart),
        ("a_native_loop_is_delegated_and_reported_the_same_way", a_native_loop_is_delegated_and_reported_the_same_way),
        ("stop_rewinds_pauses_and_keeps_the_media", stop_rewinds_pauses_and_keeps_the_media),
        (
            "stop_releases_an_unseekable_media_and_play_opens_it_anew",
            stop_releases_an_unseekable_media_and_play_opens_it_anew,
        ),
        (
            "stop_while_opening_releases_it_and_play_opens_it_anew",
            stop_while_opening_releases_it_and_play_opens_it_anew,
        ),
        ("restart_after_the_end_plays_from_the_start", restart_after_the_end_plays_from_the_start),
        ("a_pause_by_the_engine_is_reflected_and_stays", a_pause_by_the_engine_is_reflected_and_stays),
        ("buffering_is_loading", buffering_is_loading),
        (
            "position_is_published_while_playing_but_not_while_dragging",
            position_is_published_while_playing_but_not_while_dragging,
        ),
        (
            "an_unbounded_stream_keeps_the_slider_at_zero_and_ignores_seeks",
            an_unbounded_stream_keeps_the_slider_at_zero_and_ignores_seeks,
        ),
        ("a_live_stream_seeks_within_its_window", a_live_stream_seeks_within_its_window),
        ("an_error_during_playback_drops_the_media", an_error_during_playback_drops_the_media),
        ("video_size_changes_update_the_video_size", video_size_changes_update_the_video_size),
        ("a_media_changed_while_open_keeps_its_position", a_media_changed_while_open_keeps_its_position),
        ("audio_only_media_has_no_video_size", audio_only_media_has_no_video_size),
        ("dispose_releases_once_and_silences_everything", dispose_releases_once_and_silences_everything),
        (
            "commands_queued_before_dispose_never_reach_a_released_session",
            commands_queued_before_dispose_never_reach_a_released_session,
        ),
        ("assets_resolve_through_the_engine", assets_resolve_through_the_engine),
        ("millisecond_seeks_land_exactly_and_clamp", millisecond_seeks_land_exactly_and_clamp),
        ("tracks_cues_and_key_frame_seeks", tracks_cues_and_key_frame_seeks),
        ("the_tracks_are_known_as_the_media_gets_ready", the_tracks_are_known_as_the_media_gets_ready),
        (
            "the_next_item_is_prepared_ahead_and_swapped_in_without_loading",
            the_next_item_is_prepared_ahead_and_swapped_in_without_loading,
        ),
        ("a_swapped_in_item_has_its_own_tracks", a_swapped_in_item_has_its_own_tracks),
        ("an_unprepared_next_item_opens_at_the_end", an_unprepared_next_item_opens_at_the_end),
        ("the_end_of_the_last_item_ends_the_playlist_once", the_end_of_the_last_item_ends_the_playlist_once),
        ("repeat_all_goes_back_to_the_first_item", repeat_all_goes_back_to_the_first_item),
        ("repeat_one_loops_the_item", repeat_one_loops_the_item),
        ("next_previous_and_skip_to_navigate", next_previous_and_skip_to_navigate),
        ("previous_after_the_first_seconds_restarts_the_item", previous_after_the_first_seconds_restarts_the_item),
        ("shuffle_plays_every_item_once_per_pass", shuffle_plays_every_item_once_per_pass),
        (
            "a_next_item_that_fails_while_prepared_reports_its_error_at_its_turn",
            a_next_item_that_fails_while_prepared_reports_its_error_at_its_turn,
        ),
        (
            "an_engine_that_queues_continues_into_the_next_item_in_its_own_session",
            an_engine_that_queues_continues_into_the_next_item_in_its_own_session,
        ),
        (
            "an_engine_that_crossfades_is_told_and_queues_the_next_item_earlier",
            an_engine_that_crossfades_is_told_and_queues_the_next_item_earlier,
        ),
        (
            "the_player_crossfades_two_sessions_where_the_engine_cannot",
            the_player_crossfades_two_sessions_where_the_engine_cannot,
        ),
        (
            "a_queued_next_item_plays_on_the_preferred_device_and_a_new_device_keeps_it_queued",
            a_queued_next_item_plays_on_the_preferred_device_and_a_new_device_keeps_it_queued,
        ),
        (
            "a_crossfade_of_the_players_own_plays_both_items_on_the_preferred_device",
            a_crossfade_of_the_players_own_plays_both_items_on_the_preferred_device,
        ),
        ("open_uri_is_a_one_item_playlist", open_uri_is_a_one_item_playlist),
        (
            "item_changes_are_called_back_and_headers_reach_the_engine",
            item_changes_are_called_back_and_headers_reach_the_engine,
        ),
        ("video_player_errors", video_player_errors),
        ("video_metadata", video_metadata),
        ("the_platforms_engine_or_the_clock", the_platforms_engine_or_the_clock),
    ];
    kompoz_test_runner::run(tests);
}
