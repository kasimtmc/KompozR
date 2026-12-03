//! Nucleus's MediaControlTest over a backend of the test's own: the models keep their optional fields, the events
//! carry their payloads, the service's calls are safe without a backend, the MPRIS name's suffix is made legal, a
//! backend's events (told from another thread, as a D-Bus thread or SMTC's tells them) reach the listener typed, on
//! the UI thread, the latest listener only, nothing after `detach`; what the service tells the backend (the default
//! identity, the volume clamped, a negative position as unknown).

use kompoz_coroutines::Dispatcher;
use kompoz_media_control::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// What the test's backend was told, and the sink it was given.
#[derive(Default)]
struct Recorded {
    calls: Vec<String>,
    sink: Option<EventSink>,
}

struct FakeBackend(Mutex<Recorded>);

impl FakeBackend {
    fn calls(&self) -> Vec<String> {
        self.0.lock().unwrap().calls.clone()
    }

    fn sink(&self) -> Option<EventSink> {
        self.0.lock().unwrap().sink.clone()
    }

    fn call(&self, c: String) {
        self.0.lock().unwrap().calls.push(c);
    }
}

impl MediaControlBackend for FakeBackend {
    fn configure(&self, bus_name: &str, display_name: &str) {
        self.call(format!("configure {bus_name} {display_name}"));
    }
    fn set_metadata(&self, m: &MediaMetadata) {
        self.call(format!("metadata {:?} {:?} {:?} {:?} {:?}", m.title, m.artist, m.album, m.cover_url, m.duration));
    }
    fn set_playback_state(&self, status: MediaPlaybackStatus, position_ms: Option<i64>) {
        self.call(format!("state {status} {position_ms:?}"));
    }
    fn set_volume(&self, volume: f64) {
        self.call(format!("volume {volume}"));
    }
    fn start(&self, events: EventSink) -> bool {
        self.call("start".into());
        self.0.lock().unwrap().sink = Some(events);
        true
    }
    fn stop(&self) {
        self.call("stop".into());
        self.0.lock().unwrap().sink = None;
    }
}

fn metadata_and_playback_state_models_keep_optional_fields() {
    let empty = MediaMetadata::default();
    assert_eq!(empty.title, None);
    assert_eq!(empty.duration, None);
    let metadata = MediaMetadata {
        title: Some("Song".into()),
        artist: Some("Artist".into()),
        album: Some("Album".into()),
        cover_url: Some("file:///tmp/cover.jpg".into()),
        duration: Some(180_000),
    };
    assert_eq!(metadata.title.as_deref(), Some("Song"));
    assert_eq!(metadata.duration, Some(180_000));

    let playing = MediaPlaybackState { status: MediaPlaybackStatus::PLAYING, position_ms: Some(12_000) };
    assert_eq!(playing.status, MediaPlaybackStatus::PLAYING);
    assert_eq!(playing.position_ms, Some(12_000));
    let stopped = MediaPlaybackState { status: MediaPlaybackStatus::STOPPED, position_ms: None };
    assert_eq!(stopped.position_ms, None);
    assert_eq!(MediaPlaybackStatus::entries().len(), 3);
    assert_eq!(MediaPlaybackStatus::PLAYING.ordinal(), 2);
}

fn control_events_expose_seek_volume_and_uri_payloads() {
    assert_eq!(MediaControlEvent::SeekBy { offset_ms: -1500 }.offset_ms(), -1500);
    assert_eq!(MediaControlEvent::SetPosition { position_ms: 2500 }.position_ms(), 2500);
    assert_eq!(MediaControlEvent::SetVolume { volume: 0.4 }.volume(), 0.4);
    let uri = MediaControlEvent::OpenUri { uri: "https://example.com/track".into() };
    assert_eq!(uri.uri(), "https://example.com/track");
    assert_eq!(MediaControlEvent::SeekBy { offset_ms: 5 }.to_string(), "SeekBy(offsetMs=5)");
    assert_eq!(MediaControlEvent::Raise.to_string(), "Raise");
}

fn service_calls_are_safe_without_a_backend() {
    set_media_control_backend(None);
    assert!(!MediaControlService::is_available());
    MediaControlService::configure("org.mpris.MediaPlayer2.test".into(), "Test Player".into());
    let song = MediaMetadata {
        title: Some("Song".into()),
        artist: Some("A".into()),
        album: Some("B".into()),
        duration: Some(1000),
        ..Default::default()
    };
    MediaControlService::set_metadata(&song);
    MediaControlService::set_metadata(&MediaMetadata::default());
    for (status, position) in [
        (MediaPlaybackStatus::PLAYING, Some(10)),
        (MediaPlaybackStatus::PAUSED, None),
        (MediaPlaybackStatus::STOPPED, None),
    ] {
        MediaControlService::set_playback_state(&MediaPlaybackState { status, position_ms: position });
    }
    for v in [0.5, 1.5, -2.0] {
        MediaControlService::set_volume(v);
    }
    MediaControlService::attach(|_| {});
    MediaControlService::detach();
}

fn mpris_suffix_sanitization_produces_legal_dbus_names() {
    let s = MediaControlService::sanitize_mpris_suffix;
    assert_eq!(s("Music Radio"), "Music_Radio");
    assert_eq!(s("dev.kdroid.musicradio"), "dev.kdroid.musicradio");
    assert_eq!(s("1password"), "_1password");
    assert_eq!(s("my-app"), "my-app");
    // (Kotlin's `é` is one UTF-16 unit: one `_`, as Rust's one char)
    assert_eq!(s("café app"), "caf__app");
    assert_eq!(s(".a..b."), "a.b");
    assert_eq!(s(""), "KompozRApp");
    assert_eq!(s("..."), "KompozRApp");
    assert_eq!(s(&"a".repeat(300)).len(), 200);
}

fn the_default_identity_is_the_apps() {
    let backend = Arc::new(FakeBackend(Mutex::new(Recorded::default())));
    set_media_control_backend(Some(backend.clone()));
    set_app_identity("dev.kompozr.café radio", "Radyo");
    assert_eq!(MediaControlService::default_bus_name(), "org.mpris.MediaPlayer2.dev.kompozr.caf__radio");
    MediaControlService::configure(
        MediaControlService::default_bus_name(),
        MediaControlService::default_display_name(),
    );
    MediaControlService::set_volume(1.5);
    MediaControlService::set_volume(-2.0);
    MediaControlService::set_playback_state(&MediaPlaybackState {
        status: MediaPlaybackStatus::PAUSED,
        position_ms: Some(-1),
    });
    assert_eq!(
        backend.calls(),
        vec![
            "configure org.mpris.MediaPlayer2.dev.kompozr.caf__radio Radyo".to_string(),
            "volume 1".into(),
            "volume 0".into(),
            "state PAUSED None".into(),
        ]
    );
    set_media_control_backend(None);
}

/// Runs `dispatcher` until `done` (events come from another thread: the dispatcher is woken by them).
fn run_until(dispatcher: &Dispatcher, done: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        dispatcher.run_ready();
        if done() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    false
}

fn backend_events_reach_the_listener_typed_on_the_ui_thread() {
    let dispatcher = Dispatcher::new();
    dispatcher.make_main();
    let backend = Arc::new(FakeBackend(Mutex::new(Recorded::default())));
    set_media_control_backend(Some(backend.clone()));
    assert!(MediaControlService::is_available());

    let ui = std::thread::current().id();
    let received: Rc<RefCell<Vec<MediaControlEvent>>> = Rc::new(RefCell::new(Vec::new()));
    let first: Rc<RefCell<Vec<MediaControlEvent>>> = Rc::new(RefCell::new(Vec::new()));
    let f = first.clone();
    MediaControlService::attach(move |e| f.borrow_mut().push(e));
    // (a later listener replaces the first)
    let r = received.clone();
    MediaControlService::attach(move |e| {
        assert_eq!(std::thread::current().id(), ui, "delivered on the UI thread");
        r.borrow_mut().push(e);
    });
    let sink = backend.sink().expect("the backend was started");
    let all = vec![
        MediaControlEvent::Play,
        MediaControlEvent::Pause,
        MediaControlEvent::Toggle,
        MediaControlEvent::Next,
        MediaControlEvent::Previous,
        MediaControlEvent::Stop,
        MediaControlEvent::SeekBy { offset_ms: 5000 },
        MediaControlEvent::SetPosition { position_ms: 2500 },
        MediaControlEvent::SetVolume { volume: 0.25 },
        MediaControlEvent::OpenUri { uri: "file:///tmp/a.mp3".into() },
        MediaControlEvent::Raise,
        MediaControlEvent::Quit,
    ];
    let sent = all.clone();
    std::thread::spawn(move || {
        for e in sent {
            sink(e);
        }
    })
    .join()
    .unwrap();
    assert!(run_until(&dispatcher, || received.borrow().len() == all.len()), "{:?}", received.borrow());
    assert_eq!(*received.borrow(), all);
    assert!(first.borrow().is_empty(), "the replaced listener heard nothing");

    // (after detach nothing more)
    let sink = backend.sink().unwrap();
    MediaControlService::detach();
    sink(MediaControlEvent::Play);
    dispatcher.run_ready();
    std::thread::sleep(Duration::from_millis(50));
    dispatcher.run_ready();
    assert_eq!(received.borrow().len(), all.len());
    assert_eq!(backend.calls(), vec!["start".to_string(), "start".into(), "stop".into()]);
    set_media_control_backend(None);
}

fn main() {
    let tests: &[(&str, fn())] = &[
        (
            "metadata_and_playback_state_models_keep_optional_fields",
            metadata_and_playback_state_models_keep_optional_fields,
        ),
        ("control_events_expose_seek_volume_and_uri_payloads", control_events_expose_seek_volume_and_uri_payloads),
        ("service_calls_are_safe_without_a_backend", service_calls_are_safe_without_a_backend),
        ("mpris_suffix_sanitization_produces_legal_dbus_names", mpris_suffix_sanitization_produces_legal_dbus_names),
        ("the_default_identity_is_the_apps", the_default_identity_is_the_apps),
        (
            "backend_events_reach_the_listener_typed_on_the_ui_thread",
            backend_events_reach_the_listener_typed_on_the_ui_thread,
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
