//! Nucleus's AudioPlayer over the scripted test engine: the engine asked for the sound only, its states (idle,
//! buffering, playing, paused), a URL played with and without loop, a playlist and its controls, volume and rate
//! clamped, the error listener, the optional reads, rememberAudioPlayerLiveState read and released with its
//! composition.

#![allow(non_snake_case)]

use kompoz_audio_player::*;
use kompoz_media_engine::engine::{EngineConfig, PlaybackEngine, SessionErrorKind};
use kompoz_media_engine::test_engine::TestEngine;
use kompoz_media_engine::{MediaItem, RepeatMode, VideoPlayerError, set_playback_engine_factory};
use kompoz_runtime::*;
use kompoz_test::*;
use std::cell::RefCell;
use std::rc::Rc;

/// The test engine as the platform's, the configurations it was asked for recorded.
fn engine() -> (Rc<TestEngine>, Rc<RefCell<Vec<EngineConfig>>>) {
    let engine = TestEngine::new();
    let configs: Rc<RefCell<Vec<EngineConfig>>> = Rc::default();
    let (e, c) = (engine.clone(), configs.clone());
    set_playback_engine_factory(Some(Rc::new(move |config: &EngineConfig| {
        c.borrow_mut().push(*config);
        e.clone() as Rc<dyn PlaybackEngine>
    })));
    (engine, configs)
}

fn with_player(f: impl FnOnce(&KompozTestRule, &Rc<TestEngine>, &AudioPlayer)) {
    let (engine, configs) = engine();
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    let player = rule.run_on_idle(|| kompoz_runtime::named_args!(AudioPlayer()));
    assert!(configs.borrow().iter().all(|c| c.audio_only), "the engine is asked for the sound only");
    f(&rule, &engine, &player);
    player.release();
    rule.wait_for_idle();
    drop(rule);
    set_playback_engine_factory(None);
}

fn a_new_player_is_idle() {
    with_player(|_, _, p| {
        assert_eq!(p.state(), AudioPlayerState::IDLE);
        assert!(!p.is_playing());
        assert_eq!(p.position_ms(), 0);
        assert_eq!(p.duration_ms(), 0);
        assert_eq!(p.current_position(), None);
        assert_eq!(p.current_duration(), None);
        assert_eq!(p.error(), None);
        assert_eq!(p.volume(), 1.0);
        assert_eq!(p.rate(), 1.0);
        assert!(!p.r#loop());
        assert_eq!(p.current_index(), -1);
        assert!(p.playlist().is_empty());
    });
}

fn a_url_plays_buffering_then_playing() {
    with_player(|rule, engine, p| {
        kompoz_runtime::named_args!(p.play_url("https://example.org/track.mp3", r#loop = true));
        assert_eq!(p.state(), AudioPlayerState::BUFFERING);
        assert!(p.r#loop());
        rule.wait_for_idle();
        engine.last().ready(180_000, 0, 0);
        rule.wait_for_idle();
        assert_eq!(p.state(), AudioPlayerState::PLAYING);
        assert_eq!(p.current_player_state(), AudioPlayerState::PLAYING);
        assert_eq!(p.current_duration(), Some(180_000));
        assert_eq!(p.current_position(), Some(0));
        assert_eq!(p.playlist().len(), 1);
        assert_eq!(p.current_index(), 0);
        p.pause();
        assert_eq!(p.state(), AudioPlayerState::PAUSED);
        p.seek_to(90_000);
        rule.wait_for_idle();
        assert_eq!(p.position_ms(), 90_000);
        p.play();
        assert_eq!(p.state(), AudioPlayerState::PLAYING);
        p.stop();
        rule.wait_for_idle();
        assert_eq!(p.state(), AudioPlayerState::PAUSED);
        assert_eq!(p.position_ms(), 0);
        // (a URL without loop: the loop off again)
        kompoz_runtime::named_args!(p.play_url("https://example.org/other.mp3"));
        assert!(!p.r#loop());
    });
}

fn a_playlist_and_its_controls() {
    with_player(|rule, engine, p| {
        let changed: Rc<RefCell<Vec<i32>>> = Rc::default();
        let c = changed.clone();
        p.set_on_item_changed(Some(Rc::new(move |i| c.borrow_mut().push(i))));
        let items: Vec<MediaItem> = ["a.mp3", "b.mp3", "c.mp3"].iter().map(|u| MediaItem::new(*u)).collect();
        kompoz_runtime::named_args!(p.play_items(items, start_index = 1));
        rule.wait_for_idle();
        engine.last().ready(1_000, 0, 0);
        rule.wait_for_idle();
        assert_eq!(p.current_index(), 1);
        assert_eq!(engine.last().uri(), "b.mp3");
        p.next();
        rule.wait_for_idle();
        assert_eq!(p.current_index(), 2);
        p.previous();
        rule.wait_for_idle();
        assert_eq!(p.current_index(), 1);
        p.skip_to(0);
        rule.wait_for_idle();
        assert_eq!(p.current_index(), 0);
        p.set_repeat_mode(RepeatMode::ALL);
        assert_eq!(p.repeat_mode(), RepeatMode::ALL);
        p.set_shuffle(true);
        assert!(p.shuffle());
        assert!(!p.is_live());
        assert!(p.on_item_changed().is_some());
    });
}

fn volume_and_rate_are_clamped() {
    with_player(|_, _, p| {
        p.set_volume(0.25);
        assert_eq!(p.volume(), 0.25);
        assert_eq!(p.current_volume(), 0.25);
        p.set_volume(3.0);
        assert_eq!(p.volume(), 1.0);
        p.set_volume(-1.0);
        assert_eq!(p.volume(), 0.0);
        p.set_rate(1.5);
        assert_eq!(p.rate(), 1.5);
        p.set_rate(10.0);
        assert_eq!(p.rate(), 2.0);
        p.set_rate(0.0);
        assert_eq!(p.rate(), 0.25);
        p.set_loop(true);
        assert!(p.r#loop());
    });
}

fn failures_reach_the_error_listener() {
    with_player(|rule, engine, p| {
        let heard: Rc<RefCell<Vec<Option<String>>>> = Rc::default();
        let h = heard.clone();
        p.set_on_error_listener(Some(Rc::new(move |m: Option<String>| h.borrow_mut().push(m))));
        kompoz_runtime::named_args!(p.play_url("missing.mp3"));
        rule.wait_for_idle();
        engine.last().listener().on_error(SessionErrorKind::Source, "No such file");
        rule.wait_for_idle();
        assert_eq!(*heard.borrow(), vec![Some("No such file".to_string())]);
        assert_eq!(p.error(), Some(VideoPlayerError::SourceError { message: "No such file".into() }));
        assert_eq!(p.state(), AudioPlayerState::IDLE);
        // (none stops)
        p.set_on_error_listener(None);
        kompoz_runtime::named_args!(p.play_url("missing2.mp3"));
        rule.wait_for_idle();
        engine.last().listener().on_error(SessionErrorKind::Network, "offline");
        rule.wait_for_idle();
        assert_eq!(heard.borrow().len(), 1);
    });
}

fn the_live_state_is_read_and_released_with_its_composition() {
    let (engine, configs) = engine();
    let shown: Rc<RefCell<Option<ComposeAudioPlayerLiveState>>> = Rc::default();
    let composed = mutable_state_of(true);
    let (s, c) = (shown.clone(), composed.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if c.get() {
            let live = remember_audio_player_live_state();
            *s.borrow_mut() = Some(live);
        }
    }));
    rule.wait_for_idle();
    let live = shown.borrow().clone().unwrap();
    assert_eq!(live.state, AudioPlayerState::IDLE);
    assert!(configs.borrow().iter().all(|c| c.audio_only));
    kompoz_runtime::named_args!(live.player.play_url("https://example.org/a.mp3"));
    rule.wait_for_idle();
    engine.last().ready(2_000, 0, 0);
    rule.wait_for_idle();
    let now = shown.borrow().clone().unwrap();
    assert_eq!(now.state, AudioPlayerState::PLAYING, "recomposed as it plays");
    assert_eq!(now.duration, 2_000);
    assert_eq!(now.player, live.player, "the same player remembered");
    composed.set(false);
    rule.wait_for_idle();
    assert!(engine.last().released(), "released as the composition goes");
    drop(rule);
    set_playback_engine_factory(None);
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("a_new_player_is_idle", a_new_player_is_idle),
        ("a_url_plays_buffering_then_playing", a_url_plays_buffering_then_playing),
        ("a_playlist_and_its_controls", a_playlist_and_its_controls),
        ("volume_and_rate_are_clamped", volume_and_rate_are_clamped),
        ("failures_reach_the_error_listener", failures_reach_the_error_listener),
        (
            "the_live_state_is_read_and_released_with_its_composition",
            the_live_state_is_read_and_released_with_its_composition,
        ),
    ];
    let filters: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with('-')).collect();
    let mut failed = 0;
    for (name, test) in tests {
        if !filters.is_empty() && !filters.iter().any(|f| name.contains(f.as_str())) {
            continue;
        }
        match std::panic::catch_unwind(test) {
            Ok(()) => println!("test {name} ... ok"),
            Err(_) => {
                println!("test {name} ... FAILED");
                failed += 1;
            }
        }
    }
    if failed > 0 {
        std::process::exit(1);
    }
}
