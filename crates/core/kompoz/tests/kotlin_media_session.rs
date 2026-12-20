//! (stage 17 V6b) Nucleus's audio-player, media-session and media-control in Kotlin's syntax, as an app writes them:
//! a remembered audio player's live state read, a URL played looped, a playlist from an item, pause, its volume and
//! rate, the player shown in the system's media controls (MediaSessionEffect) whose commands drive it; the desktop's
//! media center configured, told a track and a state, its events heard; a library of the player's media shown
//! (MediaLibraryEffect) and played from — over the media engine's scripted test engine, a session, a library and a
//! media-control backend of the test's own.

#![allow(non_snake_case, non_upper_case_globals)]

mod common;

use kompoz::media_control::{
    EventSink, MediaControlBackend, MediaMetadata as ControlMetadata, MediaPlaybackStatus, set_media_control_backend,
};
use kompoz::media_engine::engine::{EngineConfig, PlaybackEngine};
use kompoz::media_engine::set_playback_engine_factory;
use kompoz::media_engine::test_engine::TestEngine;
use kompoz::media_session::{
    LibraryContentStyle, LibraryItem, LibraryPlayRequest, PlatformMediaLibrary, SessionState,
    set_platform_media_library_factory, set_platform_media_session_factory,
};
use kompoz::prelude::*;
use kompoz::test::KompozTestRule;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

kompoz! {
    import plyg.kompozr.media.control.MediaControlEvent
    import plyg.kompozr.media.control.MediaControlService
    import plyg.kompozr.media.control.MediaMetadata
    import plyg.kompozr.media.control.MediaPlaybackState

    @Kompozable
    fun AudioScreen() {
        val live = rememberAudioPlayerLiveState()
        val player = live.player
        MediaSessionEffect(player.playback)
        Column {
            Text("${live.state} ${live.position}/${live.duration}", modifier = Modifier.testTag("durum"))
            Text("${live.volume} ${player.rate} ${player.loop} ${player.currentIndex}", modifier = Modifier.testTag("ayar"))
            Button(onClick = { player.play("https://example.org/ezgi.ogg", loop = true) }, modifier = Modifier.testTag("çal")) {
                Text("Çal")
            }
            Button(onClick = { player.play(listOf(MediaItem("bir.ogg", title = "Bir"), MediaItem("iki.ogg", title = "İki")), startIndex = 1) },
                   modifier = Modifier.testTag("liste")) {
                Text("Liste")
            }
            Button(onClick = { if (player.isPlaying) player.pause() else player.play() }, modifier = Modifier.testTag("duraklat")) {
                Text("Duraklat")
            }
            Button(onClick = { player.setVolume(0.5f); player.setRate(1.5f) }, modifier = Modifier.testTag("ayarla")) {
                Text("Ayarla")
            }
        }
    }

    @Kompozable
    fun LibraryScreen() {
        val player = rememberAudioPlayerLiveState().player
        val library = remember {
            LibraryItem("kök", "Müzik", browsableStyle = LibraryContentStyle.GRID, children = listOf(
                LibraryItem("albüm", "Albüm", artworkUri = "kapak.png", playableStyle = LibraryContentStyle.LIST, children = listOf(
                    LibraryItem("bir", "Bir", artist = "Sanatçı", uri = "bir.ogg"),
                    LibraryItem("iki", "İki", uri = "iki.ogg", durationMs = 2000L, groupTitle = "Yeni"),
                )),
            ))
        }
        MediaLibraryEffect(library) { request -> player.play(request.mediaItems(), startIndex = request.startIndex) }
        Text("${player.currentIndex} ${library.children[0].isBrowsable} ${library.children[0].children[1].isPlayable}",
             modifier = Modifier.testTag("sıra"))
    }

    fun mediaCenter() {
        MediaControlService.configure(MediaControlService.defaultBusName(), "Radyo")
        MediaControlService.setMetadata(MediaMetadata(title = "Şarkı", artist = "Sanatçı", duration = 180000L))
        MediaControlService.setPlaybackState(MediaPlaybackState(MediaPlaybackStatus.PLAYING, 1000L))
        MediaControlService.setVolume(0.5)
        MediaControlService.attach { event ->
            if (event == MediaControlEvent.Toggle) MediaControlService.setVolume(1.0) else MediaControlService.setVolume(0.0)
        }
    }
}

/// A session recording what it is shown, keeping its commands' receiver.
#[derive(Default)]
struct Session {
    shown: RefCell<Vec<SessionState>>,
    on_command: RefCell<Option<Rc<dyn Fn(SessionCommand)>>>,
}

impl PlatformMediaSession for Session {
    fn update(&self, state: &SessionState) {
        self.shown.borrow_mut().push(state.clone());
    }
    fn start(&self, on_command: Rc<dyn Fn(SessionCommand)>) {
        *self.on_command.borrow_mut() = Some(on_command);
    }
    fn release(&self) {
        *self.on_command.borrow_mut() = None;
    }
}

fn audio_player_shown_in_the_media_controls() {
    let engine = TestEngine::new();
    let audio_only = Rc::new(RefCell::new(Vec::new()));
    let (e, a) = (engine.clone(), audio_only.clone());
    set_playback_engine_factory(Some(Rc::new(move |config: &EngineConfig| {
        a.borrow_mut().push(config.audio_only);
        e.clone() as Rc<dyn PlaybackEngine>
    })));
    let session = Rc::new(Session::default());
    let s = session.clone();
    set_platform_media_session_factory(Some(Rc::new(move || s.clone() as Rc<dyn PlatformMediaSession>)));
    let rule = KompozTestRule::new(kompozable_lambda!(|| AudioScreen()));
    rule.on_node_with_tag("durum").assert_text_equals(&["IDLE 0/0"]);
    assert_eq!(*audio_only.borrow(), [true], "the engine asked for the sound only");

    rule.on_node_with_tag("çal").perform_click();
    rule.wait_for_idle();
    assert_eq!(engine.last().uri(), "https://example.org/ezgi.ogg");
    engine.last().ready(3_000, 0, 0);
    rule.wait_for_idle();
    rule.on_node_with_tag("durum").assert_text_equals(&["PLAYING 0/3000"]);
    rule.on_node_with_tag("ayar").assert_text_equals(&["1.0 1.0 true 0"]);
    let shown = session.shown.borrow().last().cloned().unwrap();
    assert_eq!((shown.title.as_deref(), shown.playing, shown.duration_ms), (Some("ezgi.ogg"), true, 3_000));

    // (the system's controls' pause, then the app's own button)
    let command = session.on_command.borrow().clone().unwrap();
    command(SessionCommand::Pause);
    rule.wait_for_idle();
    rule.on_node_with_tag("durum").assert_text_equals(&["PAUSED 0/3000"]);
    rule.on_node_with_tag("duraklat").perform_click();
    rule.on_node_with_tag("durum").assert_text_equals(&["PLAYING 0/3000"]);
    rule.on_node_with_tag("ayarla").perform_click();
    rule.on_node_with_tag("ayar").assert_text_equals(&["0.5 1.5 true 0"]);

    rule.on_node_with_tag("liste").perform_click();
    rule.wait_for_idle();
    assert_eq!(engine.last().uri(), "iki.ogg");
    engine.last().ready(2_000, 0, 0);
    rule.wait_for_idle();
    let shown = session.shown.borrow().last().cloned().unwrap();
    assert_eq!((shown.title.as_deref(), shown.has_previous, shown.has_next), (Some("İki"), true, false));
    command(SessionCommand::Previous);
    rule.wait_for_idle();
    assert_eq!(engine.last().uri(), "bir.ogg");
    drop(rule);
    set_platform_media_session_factory(None);
    set_playback_engine_factory(None);
}

/// A library recording the trees it is shown, keeping its play callback.
#[derive(Default)]
struct Library {
    shown: RefCell<Vec<LibraryItem>>,
    on_play: RefCell<Option<Rc<dyn Fn(LibraryPlayRequest)>>>,
}

impl PlatformMediaLibrary for Library {
    fn show(&self, root: &LibraryItem) {
        self.shown.borrow_mut().push(root.clone());
    }
    fn start(&self, on_play: Rc<dyn Fn(LibraryPlayRequest)>) {
        *self.on_play.borrow_mut() = Some(on_play);
    }
    fn release(&self) {
        *self.on_play.borrow_mut() = None;
    }
}

fn a_library_played_from_as_kotlin_writes_it() {
    let engine = TestEngine::new();
    let e = engine.clone();
    set_playback_engine_factory(Some(Rc::new(move |_: &EngineConfig| e.clone() as Rc<dyn PlaybackEngine>)));
    let library = Rc::new(Library::default());
    let l = library.clone();
    set_platform_media_library_factory(Some(Rc::new(move || l.clone() as Rc<dyn PlatformMediaLibrary>)));
    let rule = KompozTestRule::new(kompozable_lambda!(|| LibraryScreen()));
    rule.on_node_with_tag("sıra").assert_text_equals(&["-1 true true"]);
    let root = library.shown.borrow()[0].clone();
    assert_eq!((root.id.as_str(), root.browsable_style), ("kök", Some(LibraryContentStyle::GRID)));
    let album = &root.children[0];
    assert_eq!(
        (album.artwork_uri.as_deref(), album.playable_style),
        (Some("kapak.png"), Some(LibraryContentStyle::LIST))
    );
    assert_eq!((album.children[1].duration_ms, album.children[1].group_title.as_deref()), (2_000, Some("Yeni")));

    // (a browser plays "iki": the album from it on)
    let on_play = library.on_play.borrow().clone().unwrap();
    on_play(root.play_request("iki").unwrap());
    rule.wait_for_idle();
    assert_eq!(engine.last().uri(), "iki.ogg");
    rule.on_node_with_tag("sıra").assert_text_equals(&["1 true true"]);
    drop(rule);
    set_platform_media_library_factory(None);
    set_playback_engine_factory(None);
}

struct Backend(Mutex<(Vec<String>, Option<EventSink>)>);

impl MediaControlBackend for Backend {
    fn configure(&self, bus_name: &str, display_name: &str) {
        self.0.lock().unwrap().0.push(format!("configure {bus_name} {display_name}"));
    }
    fn set_metadata(&self, m: &ControlMetadata) {
        self.0.lock().unwrap().0.push(format!("metadata {:?} {:?} {:?}", m.title, m.artist, m.duration));
    }
    fn set_playback_state(&self, status: MediaPlaybackStatus, position_ms: Option<i64>) {
        self.0.lock().unwrap().0.push(format!("state {status} {position_ms:?}"));
    }
    fn set_volume(&self, volume: f64) {
        self.0.lock().unwrap().0.push(format!("volume {volume}"));
    }
    fn start(&self, events: EventSink) -> bool {
        self.0.lock().unwrap().1 = Some(events);
        true
    }
    fn stop(&self) {
        self.0.lock().unwrap().1 = None;
    }
}

fn media_center_as_kotlin_writes_it() {
    let backend = Arc::new(Backend(Mutex::new((Vec::new(), None))));
    set_media_control_backend(Some(backend.clone()));
    kompoz::media_control::set_app_identity("dev.kompozr.radyo", "Radyo");
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    rule.run_on_idle(media_center);
    assert_eq!(
        backend.0.lock().unwrap().0,
        vec![
            "configure org.mpris.MediaPlayer2.dev.kompozr.radyo Radyo".to_string(),
            "metadata Some(\"Şarkı\") Some(\"Sanatçı\") Some(180000)".into(),
            "state PLAYING Some(1000)".into(),
            "volume 0.5".into(),
        ]
    );
    let sink = backend.0.lock().unwrap().1.clone().unwrap();
    sink(kompoz::media_control::MediaControlEvent::Toggle);
    sink(kompoz::media_control::MediaControlEvent::Raise);
    let volumes = || backend.0.lock().unwrap().0.iter().filter(|c| c.starts_with("volume")).count();
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(3);
    while volumes() < 3 && std::time::Instant::now() < deadline {
        rule.wait_for_idle();
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    // (the Toggle heard as the volume 1, the other event as 0)
    assert_eq!(backend.0.lock().unwrap().0[4..], ["volume 1".to_string(), "volume 0".into()]);
    kompoz::media_control::MediaControlService::detach();
    set_media_control_backend(None);
}

fn main() {
    common::run(&[
        ("audio_player_shown_in_the_media_controls", audio_player_shown_in_the_media_controls),
        ("media_center_as_kotlin_writes_it", media_center_as_kotlin_writes_it),
        ("a_library_played_from_as_kotlin_writes_it", a_library_played_from_as_kotlin_writes_it),
    ]);
}
