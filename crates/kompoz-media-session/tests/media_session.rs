//! Nucleus's media-session over the scripted test engine and a session of the test's own: what the system's controls
//! are shown as the playback changes (the item, its title's fallbacks, whole seconds, next and previous), their
//! commands driving the playback, MediaSessionEffect bound while composed and released as it leaves, a closed
//! binding showing nothing more; the desktop's session over a media-control backend of the test's (the identity
//! first, metadata told once per change, the playing state each time, the commands mapped, the rest left out).

#![allow(non_snake_case)]

use kompoz_media_control::{
    EventSink, MediaControlBackend, MediaControlEvent, MediaMetadata, MediaPlaybackStatus, set_app_identity,
    set_media_control_backend,
};
use kompoz_media_engine::test_engine::TestEngine;
use kompoz_media_engine::{
    InitialPlayerState, MediaItem, MediaPlaybackState, POSITION_TICK_MS, create_media_playback_state,
    set_playback_engine_factory,
};
use kompoz_media_session::*;
use kompoz_runtime::*;
use kompoz_test::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A session that records what it is shown and keeps its command callback (the test acts as the system's controls).
#[derive(Default)]
struct FakeSession {
    shown: RefCell<Vec<SessionState>>,
    on_command: RefCell<Option<Rc<dyn Fn(SessionCommand)>>>,
    starts: RefCell<i32>,
    releases: RefCell<i32>,
}

impl FakeSession {
    fn last(&self) -> SessionState {
        self.shown.borrow().last().cloned().expect("something was shown")
    }

    fn command(&self, c: SessionCommand) {
        let f = self.on_command.borrow().clone().expect("started");
        f(c);
    }
}

impl PlatformMediaSession for FakeSession {
    fn update(&self, state: &SessionState) {
        self.shown.borrow_mut().push(state.clone());
    }
    fn start(&self, on_command: Rc<dyn Fn(SessionCommand)>) {
        *self.starts.borrow_mut() += 1;
        *self.on_command.borrow_mut() = Some(on_command);
    }
    fn release(&self) {
        *self.releases.borrow_mut() += 1;
        *self.on_command.borrow_mut() = None;
    }
}

struct Bound {
    rule: KompozTestRule,
    engine: Rc<TestEngine>,
    session: Rc<FakeSession>,
    playback: Rc<RefCell<Option<MediaPlaybackState>>>,
    composed: MutableState<bool>,
}

impl Bound {
    fn playback(&self) -> MediaPlaybackState {
        self.playback.borrow().clone().unwrap()
    }
}

/// A playback of the test engine bound by MediaSessionEffect (while `composed`) to the test's session.
fn bound() -> Bound {
    let engine = TestEngine::new();
    engine.install();
    let session = Rc::new(FakeSession::default());
    let s = session.clone();
    set_platform_media_session_factory(Some(Rc::new(move || s.clone() as Rc<dyn PlatformMediaSession>)));
    let playback: Rc<RefCell<Option<MediaPlaybackState>>> = Rc::default();
    let composed = mutable_state_of(true);
    let (p, c) = (playback.clone(), composed.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        let state = remember(create_media_playback_state);
        *p.borrow_mut() = Some(state.clone());
        if c.get() {
            MediaSessionEffect(state);
        }
    }));
    rule.wait_for_idle();
    Bound { rule, engine, session, playback, composed }
}

fn finish(b: Bound) {
    b.playback().dispose();
    drop(b.rule);
    set_platform_media_session_factory(None);
    set_playback_engine_factory(None);
}

fn items() -> Vec<MediaItem> {
    vec![
        MediaItem {
            title: Some("Bir".into()),
            artist: Some("Sanatçı".into()),
            artwork_uri: Some("https://example.org/kapak.png".into()),
            ..MediaItem::new("https://example.org/a.mp3")
        },
        MediaItem::new("https://example.org/muzik/iki.ogg?token=42"),
        MediaItem { title: Some("Üç".into()), ..MediaItem::new("/music/uc.flac") },
    ]
}

fn the_controls_are_shown_what_plays() {
    let b = bound();
    assert_eq!(*b.session.starts.borrow(), 1);
    // (nothing open: what a new playback is)
    assert_eq!(b.session.last(), SessionState::default());

    let p = b.playback();
    kompoz_runtime::named_args!(p.set_playlist(
        items(),
        start_index = 0,
        initializeplayer_state = InitialPlayerState::PLAY
    ));
    b.rule.wait_for_idle();
    b.engine.last().ready(10_000, 0, 0);
    b.rule.wait_for_idle();
    let shown = b.session.last();
    assert_eq!(shown.title.as_deref(), Some("Bir"));
    assert_eq!(shown.artist.as_deref(), Some("Sanatçı"));
    assert_eq!(shown.artwork_uri.as_deref(), Some("https://example.org/kapak.png"));
    assert!(shown.playing);
    assert_eq!(shown.duration_ms, 10_000);
    assert!(shown.has_next && !shown.has_previous);

    // (the position in whole seconds: 1.5 s shows 1 s, and 1.9 s changes nothing)
    b.engine.last().set_position_ms(1_500);
    b.rule.advance_time_by(POSITION_TICK_MS + 1);
    b.rule.wait_for_idle();
    assert_eq!(b.session.last().position_ms, 1_000);
    let count = b.session.shown.borrow().len();
    b.engine.last().set_position_ms(1_900);
    b.rule.advance_time_by(POSITION_TICK_MS + 1);
    b.rule.wait_for_idle();
    assert_eq!(b.session.shown.borrow().len(), count, "the same second: nothing new shown");

    // (an item without a title: the URI's last segment without its query)
    p.skip_to(1);
    b.rule.wait_for_idle();
    b.engine.last().ready(5_000, 0, 0);
    b.rule.wait_for_idle();
    let shown = b.session.last();
    assert_eq!(shown.title.as_deref(), Some("iki.ogg"));
    assert_eq!(shown.artist, None);
    assert!(shown.has_next && shown.has_previous);

    p.skip_to(2);
    b.rule.wait_for_idle();
    b.engine.last().ready(5_000, 0, 0);
    b.rule.wait_for_idle();
    let shown = b.session.last();
    assert_eq!(shown.title.as_deref(), Some("Üç"));
    assert!(!shown.has_next && shown.has_previous);

    p.pause();
    b.rule.wait_for_idle();
    assert!(!b.session.last().playing);
    finish(b);
}

fn the_controls_commands_drive_the_playback() {
    let b = bound();
    let p = b.playback();
    kompoz_runtime::named_args!(p.set_playlist(
        items(),
        start_index = 0,
        initializeplayer_state = InitialPlayerState::PAUSE
    ));
    b.rule.wait_for_idle();
    b.engine.last().ready(10_000, 0, 0);
    b.rule.wait_for_idle();
    assert!(!p.is_playing());

    b.session.command(SessionCommand::Play);
    assert!(p.is_playing());
    b.session.command(SessionCommand::Pause);
    assert!(!p.is_playing());
    b.session.command(SessionCommand::Toggle);
    assert!(p.is_playing());
    b.session.command(SessionCommand::Toggle);
    assert!(!p.is_playing());

    b.session.command(SessionCommand::SeekTo { position_ms: 4_000 });
    b.rule.wait_for_idle();
    assert_eq!(p.position_ms(), 4_000);
    b.session.command(SessionCommand::SeekBy { offset_ms: -1_500 });
    b.rule.wait_for_idle();
    assert_eq!(p.position_ms(), 2_500);
    b.session.command(SessionCommand::SeekBy { offset_ms: 2_000 });
    b.rule.wait_for_idle();
    assert_eq!(p.position_ms(), 4_500);

    b.session.command(SessionCommand::Next);
    b.rule.wait_for_idle();
    assert_eq!(p.current_index(), 1);
    b.session.command(SessionCommand::Previous);
    b.rule.wait_for_idle();
    assert_eq!(p.current_index(), 0);

    b.session.command(SessionCommand::Play);
    b.session.command(SessionCommand::Stop);
    b.rule.wait_for_idle();
    assert!(!p.is_playing());
    assert_eq!(p.position_ms(), 0);
    finish(b);
}

fn the_effect_binds_while_composed() {
    let b = bound();
    assert_eq!((*b.session.starts.borrow(), *b.session.releases.borrow()), (1, 0));
    b.composed.set(false);
    b.rule.wait_for_idle();
    assert_eq!(*b.session.releases.borrow(), 1);
    // (unbound: what the playback does is shown no more)
    let count = b.session.shown.borrow().len();
    let p = b.playback();
    p.open_uri("https://example.org/a.mp3");
    b.rule.wait_for_idle();
    b.engine.last().ready(1_000, 0, 0);
    b.rule.wait_for_idle();
    assert_eq!(b.session.shown.borrow().len(), count);
    finish(b);
}

fn a_closed_binding_shows_nothing_more() {
    let b = bound();
    let p = b.playback();
    let other = Rc::new(FakeSession::default());
    let binding = b.rule.run_on_idle(|| MediaSessionBinding::new(p.clone(), other.clone()));
    b.rule.wait_for_idle();
    assert_eq!(other.shown.borrow().len(), 1);
    binding.close();
    assert_eq!(*other.releases.borrow(), 1);
    p.open_uri("https://example.org/a.mp3");
    b.rule.wait_for_idle();
    assert_eq!(other.shown.borrow().len(), 1);
    finish(b);
}

/// (stage 19) The active session: the latest open binding's playback, the one before it again as it closes; its
/// state read and commands sent as the system's controls do (what the desktop's picture-in-picture window follows).
fn the_active_session_is_the_latest_binding() {
    let b = bound();
    let p = b.playback();
    let active = active_media_session().expect("the effect's binding is open");
    kompoz_runtime::named_args!(p.set_playlist(
        items(),
        start_index = 0,
        initializeplayer_state = InitialPlayerState::PAUSE
    ));
    b.rule.wait_for_idle();
    b.engine.last().ready(10_000, 0, 0);
    b.rule.wait_for_idle();
    assert!(!active.is_playing() && active.has_next() && !active.has_previous());
    active.send(SessionCommand::Play);
    assert!(p.is_playing() && active.is_playing());
    active.send(SessionCommand::Next);
    b.rule.wait_for_idle();
    assert_eq!(p.current_index(), 1);
    assert!(active.has_previous());
    assert_eq!(active.state(), state_of(&p));
    active.send(SessionCommand::Pause);
    assert!(!p.is_playing());

    // A later binding is the active one; closed, the effect's again.
    let other = b.rule.run_on_idle(create_media_playback_state);
    let binding = b.rule.run_on_idle(|| MediaSessionBinding::new(other.clone(), Rc::new(FakeSession::default())));
    let later = active_media_session().expect("open");
    later.send(SessionCommand::Toggle);
    assert!(!p.is_playing(), "the later binding's playback was sent the command, not the first's");
    binding.close();
    binding.close();
    assert_eq!(active_media_session(), Some(active.clone()));
    other.dispose();

    // The effect gone: none.
    b.composed.set(false);
    b.rule.wait_for_idle();
    assert_eq!(active_media_session(), None);
    finish(b);
}

fn state_of_reads_the_playback() {
    let b = bound();
    let p = b.playback();
    assert_eq!(state_of(&p), SessionState::default());
    p.open_uri("file:///music/ses.wav");
    b.rule.wait_for_idle();
    assert_eq!(state_of(&p).title.as_deref(), Some("ses.wav"));
    finish(b);
}

// ---- The desktop's session ----

#[derive(Default)]
struct Calls {
    calls: Vec<String>,
    sink: Option<EventSink>,
}

struct Backend(Mutex<Calls>);

impl Backend {
    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().calls.clone()
    }
    fn push(&self, c: String) {
        self.0.lock().unwrap().calls.push(c);
    }
}

impl MediaControlBackend for Backend {
    fn configure(&self, bus_name: &str, display_name: &str) {
        self.push(format!("configure {bus_name} {display_name}"));
    }
    fn set_metadata(&self, m: &MediaMetadata) {
        self.push(format!("metadata {:?} {:?} {:?} {:?}", m.title, m.artist, m.cover_url, m.duration));
    }
    fn set_playback_state(&self, status: MediaPlaybackStatus, position_ms: Option<i64>) {
        self.push(format!("state {status} {position_ms:?}"));
    }
    fn set_volume(&self, volume: f64) {
        self.push(format!("volume {volume}"));
    }
    fn start(&self, events: EventSink) -> bool {
        self.push("start".into());
        self.0.lock().unwrap().sink = Some(events);
        true
    }
    fn stop(&self) {
        self.push("stop".into());
        self.0.lock().unwrap().sink = None;
    }
}

fn the_desktop_session_is_the_media_center() {
    let rule = KompozTestRule::new(kompozable_lambda!(|| {}));
    // (no backend: nothing registers)
    set_media_control_backend(None);
    let session = DesktopMediaSession::new();
    rule.run_on_idle(|| session.start(Rc::new(|_| {})));

    let backend = Arc::new(Backend(Mutex::new(Calls::default())));
    set_media_control_backend(Some(backend.clone()));
    set_app_identity("dev.kompozr.showcase", "KompozR Vitrin");
    let heard: Rc<RefCell<Vec<SessionCommand>>> = Rc::default();
    let h = heard.clone();
    let session = DesktopMediaSession::new();
    rule.run_on_idle(|| session.start(Rc::new(move |c| h.borrow_mut().push(c))));
    let state = SessionState {
        title: Some("Şarkı".into()),
        artist: Some("Sanatçı".into()),
        artwork_uri: Some("file:///tmp/kapak.png".into()),
        playing: true,
        position_ms: 3_000,
        duration_ms: 180_000,
        has_next: true,
        has_previous: false,
    };
    session.update(&state);
    session.update(&SessionState { position_ms: 4_000, ..state.clone() });
    session.update(&SessionState { playing: false, duration_ms: 0, ..state.clone() });
    assert_eq!(
        backend.calls(),
        vec![
            "configure org.mpris.MediaPlayer2.dev.kompozr.showcase KompozR Vitrin".to_string(),
            "start".into(),
            "metadata Some(\"Şarkı\") Some(\"Sanatçı\") Some(\"file:///tmp/kapak.png\") Some(180000)".into(),
            "state PLAYING Some(3000)".into(),
            "state PLAYING Some(4000)".into(),
            "metadata Some(\"Şarkı\") Some(\"Sanatçı\") Some(\"file:///tmp/kapak.png\") None".into(),
            "state PAUSED Some(3000)".into(),
        ]
    );

    let sink = backend.0.lock().unwrap().sink.clone().unwrap();
    for e in [
        MediaControlEvent::Play,
        MediaControlEvent::Pause,
        MediaControlEvent::Toggle,
        MediaControlEvent::Stop,
        MediaControlEvent::Next,
        MediaControlEvent::Previous,
        MediaControlEvent::SetPosition { position_ms: 2_500 },
        MediaControlEvent::SeekBy { offset_ms: -10_000 },
        // (left to the app: not a session's command)
        MediaControlEvent::SetVolume { volume: 0.5 },
        MediaControlEvent::OpenUri { uri: "file:///a.mp3".into() },
        MediaControlEvent::Raise,
        MediaControlEvent::Quit,
    ] {
        sink(e);
    }
    let deadline = std::time::Instant::now() + Duration::from_secs(3);
    while heard.borrow().len() < 8 && std::time::Instant::now() < deadline {
        rule.wait_for_idle();
        std::thread::sleep(Duration::from_millis(5));
    }
    rule.wait_for_idle();
    assert_eq!(
        *heard.borrow(),
        vec![
            SessionCommand::Play,
            SessionCommand::Pause,
            SessionCommand::Toggle,
            SessionCommand::Stop,
            SessionCommand::Next,
            SessionCommand::Previous,
            SessionCommand::SeekTo { position_ms: 2_500 },
            SessionCommand::SeekBy { offset_ms: -10_000 },
        ]
    );
    session.release();
    assert_eq!(backend.calls().last().map(String::as_str), Some("stop"));
    set_media_control_backend(None);
}

/// A library that records what it is shown and keeps its play callback (the test acts as the system's browsers).
#[derive(Default)]
struct FakeLibrary {
    shown: RefCell<Vec<LibraryItem>>,
    on_play: RefCell<Option<Rc<dyn Fn(LibraryPlayRequest)>>>,
    releases: RefCell<i32>,
}

impl PlatformMediaLibrary for FakeLibrary {
    fn show(&self, root: &LibraryItem) {
        self.shown.borrow_mut().push(root.clone());
    }
    fn start(&self, on_play: Rc<dyn Fn(LibraryPlayRequest)>) {
        *self.on_play.borrow_mut() = Some(on_play);
    }
    fn release(&self) {
        *self.releases.borrow_mut() += 1;
        *self.on_play.borrow_mut() = None;
    }
}

fn albums(second: &str) -> LibraryItem {
    LibraryItem {
        browsable_style: Some(LibraryContentStyle::GRID),
        ..LibraryItem::folder(
            "kök",
            "Müzik",
            vec![LibraryItem::folder(
                "albüm",
                "Albüm",
                vec![LibraryItem::playable("bir", "Bir", "bir.ogg"), LibraryItem::playable("iki", second, "iki.ogg")],
            )],
        )
    }
}

fn the_library_effect_shows_the_tree_while_composed() {
    let library = Rc::new(FakeLibrary::default());
    let l = library.clone();
    set_platform_media_library_factory(Some(Rc::new(move || l.clone() as Rc<dyn PlatformMediaLibrary>)));
    let composed = mutable_state_of(true);
    let second = mutable_state_of("İki".to_string());
    let played: Rc<RefCell<Vec<(String, i32)>>> = Rc::default();
    let (c, s, p) = (composed.clone(), second.clone(), played.clone());
    let rule = KompozTestRule::new(kompozable_lambda!(move || {
        if c.get() {
            // (a new callback at every composition: the one given last gets the requests)
            let (p, tag) = (p.clone(), s.get());
            MediaLibraryEffect(albums(&s.get()), move |r: LibraryPlayRequest| {
                p.borrow_mut().push((format!("{tag}:{}", r.item().unwrap().id), r.start_index))
            });
        }
    }));
    rule.wait_for_idle();
    assert_eq!(*library.shown.borrow(), [albums("İki")], "shown once as it enters");

    let on_play = library.on_play.borrow().clone().expect("started");
    on_play(albums("İki").play_request("iki").unwrap());
    assert_eq!(*played.borrow(), [("İki:iki".to_string(), 1)]);

    // (a new tree: shown again, not started again; the newer callback heard)
    second.set("Üç".into());
    rule.wait_for_idle();
    assert_eq!(library.shown.borrow().len(), 2);
    assert_eq!(library.shown.borrow()[1], albums("Üç"));
    assert_eq!(*library.releases.borrow(), 0);
    on_play(albums("Üç").play_request("bir").unwrap());
    assert_eq!(played.borrow()[1], ("Üç:bir".to_string(), 0));
    assert_eq!(albums("Üç").play_request("bir").unwrap().media_items()[1].title.as_deref(), Some("Üç"));

    composed.set(false);
    rule.wait_for_idle();
    assert_eq!(*library.releases.borrow(), 1, "released as it leaves");
    assert!(library.on_play.borrow().is_none());
    drop(rule);
    set_platform_media_library_factory(None);
}

fn a_library_binding_shows_each_tree_once() {
    let library = Rc::new(FakeLibrary::default());
    let binding = MediaLibraryBinding::new(albums("İki"), Rc::new(|_| {}), library.clone());
    binding.update(albums("İki"));
    binding.update(albums("Üç"));
    assert_eq!(library.shown.borrow().len(), 2);
    binding.close();
    binding.close();
    binding.update(albums("Dört"));
    assert_eq!((library.shown.borrow().len(), *library.releases.borrow()), (2, 1));
    // (nothing browses an app's media where the platform has no library)
    let none = platform_media_library();
    none.show(&albums("İki"));
    none.release();
}

fn main() {
    set_ui_thread();
    let tests: &[(&str, fn())] = &[
        ("the_library_effect_shows_the_tree_while_composed", the_library_effect_shows_the_tree_while_composed),
        ("a_library_binding_shows_each_tree_once", a_library_binding_shows_each_tree_once),
        ("the_controls_are_shown_what_plays", the_controls_are_shown_what_plays),
        ("the_controls_commands_drive_the_playback", the_controls_commands_drive_the_playback),
        ("the_effect_binds_while_composed", the_effect_binds_while_composed),
        ("a_closed_binding_shows_nothing_more", a_closed_binding_shows_nothing_more),
        ("the_active_session_is_the_latest_binding", the_active_session_is_the_latest_binding),
        ("state_of_reads_the_playback", state_of_reads_the_playback),
        ("the_desktop_session_is_the_media_center", the_desktop_session_is_the_media_center),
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
