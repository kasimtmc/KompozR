//! The system's media controls on a Linux desktop (kompoz-media-control's backend; Nucleus's
//! nucleus_media_control_linux.c): the player published as an MPRIS media player on the session bus —
//! `org.mpris.MediaPlayer2.<name>` owning `/org/mpris/MediaPlayer2` with the `org.mpris.MediaPlayer2` and
//! `org.mpris.MediaPlayer2.Player` interfaces (https://specifications.freedesktop.org/mpris-spec/latest/) — what
//! the desktop's media applet, its media keys and `playerctl` read and drive. KompozR's own D-Bus client
//! (kompoz-platform-sys's `linux::dbus`) on a thread of its own, as the tray's (kompoz-platform's status notifier);
//! Nucleus serves the same objects with GDBus.
//!
//! The state the media center reads ([`MprisState`]) is plain Rust, tested on its own: the position goes on at rate
//! 1 while playing without being told (MPRIS's `Position` is read, never signalled), up to the track's length; a
//! position told that differs from where it would be by more than 100 ms is a seek (`Seeked`), as is the next one
//! after the media center asked for a seek, however small; the track id (`mpris:trackid`) changes with the title,
//! the artist or the album, not with a duration or a cover arriving later.
//!
//! The bus name is owned replacing another owner (as GDBus's `G_BUS_NAME_OWNER_FLAGS_REPLACE`): starting waits for
//! it 10 s at most (a stalled bus never holds the UI thread longer), saying whether it was had. An invalid name (not
//! a legal well-known one) registers nothing and doesn't block.

use kompoz_platform_sys::linux::dbus::{Connection, Message, MessageType, Type, Value, errors, session_bus_address};
use kompoz_platform_sys::linux::sys;
use crate::{EventSink, MediaControlBackend, MediaControlEvent, MediaMetadata, MediaPlaybackStatus};
use std::os::fd::{AsFd, OwnedFd};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

const OBJECT_PATH: &str = "/org/mpris/MediaPlayer2";
const ROOT: &str = "org.mpris.MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
const PROPERTIES: &str = "org.freedesktop.DBus.Properties";
const INTROSPECTABLE: &str = "org.freedesktop.DBus.Introspectable";

/// How long starting waits for the bus name.
const NAME_TIMEOUT: Duration = Duration::from_secs(10);
/// A position told that differs from where it would be by more than this is a seek.
const SEEK_THRESHOLD_US: i64 = 100_000;
/// `RequestName`'s flag: take the name from its owner (the owner allowing it).
const REPLACE_EXISTING: u32 = 2;

const ROOT_XML: &str = "<interface name='org.mpris.MediaPlayer2'>\
<method name='Raise'/><method name='Quit'/>\
<property name='CanQuit' type='b' access='read'/><property name='CanRaise' type='b' access='read'/>\
<property name='HasTrackList' type='b' access='read'/><property name='Identity' type='s' access='read'/>\
<property name='DesktopEntry' type='s' access='read'/><property name='SupportedUriSchemes' type='as' access='read'/>\
<property name='SupportedMimeTypes' type='as' access='read'/></interface>";

const PLAYER_XML: &str = "<interface name='org.mpris.MediaPlayer2.Player'>\
<method name='Next'/><method name='Previous'/><method name='Pause'/><method name='PlayPause'/>\
<method name='Stop'/><method name='Play'/>\
<method name='Seek'><arg type='x' name='Offset' direction='in'/></method>\
<method name='SetPosition'><arg type='o' name='TrackId' direction='in'/><arg type='x' name='Position' direction='in'/></method>\
<method name='OpenUri'><arg type='s' name='Uri' direction='in'/></method>\
<signal name='Seeked'><arg type='x' name='Position'/></signal>\
<property name='PlaybackStatus' type='s' access='read'/><property name='Rate' type='d' access='readwrite'/>\
<property name='Metadata' type='a{sv}' access='read'/><property name='Volume' type='d' access='readwrite'/>\
<property name='Position' type='x' access='read'/><property name='MinimumRate' type='d' access='read'/>\
<property name='MaximumRate' type='d' access='read'/><property name='CanGoNext' type='b' access='read'/>\
<property name='CanGoPrevious' type='b' access='read'/><property name='CanPlay' type='b' access='read'/>\
<property name='CanPause' type='b' access='read'/><property name='CanSeek' type='b' access='read'/>\
<property name='CanControl' type='b' access='read'/></interface>";

/// The standard interfaces every object has (GDBus's): introspection, properties, peer.
const STANDARD_XML: &str = "<interface name='org.freedesktop.DBus.Introspectable'>\
<method name='Introspect'><arg type='s' name='xml_data' direction='out'/></method></interface>\
<interface name='org.freedesktop.DBus.Properties'>\
<method name='Get'><arg type='s' name='interface_name' direction='in'/><arg type='s' name='property_name' direction='in'/><arg type='v' name='value' direction='out'/></method>\
<method name='GetAll'><arg type='s' name='interface_name' direction='in'/><arg type='a{sv}' name='properties' direction='out'/></method>\
<method name='Set'><arg type='s' name='interface_name' direction='in'/><arg type='s' name='property_name' direction='in'/><arg type='v' name='value' direction='in'/></method>\
<signal name='PropertiesChanged'><arg type='s' name='interface_name'/><arg type='a{sv}' name='changed_properties'/><arg type='as' name='invalidated_properties'/></signal></interface>\
<interface name='org.freedesktop.DBus.Peer'><method name='Ping'/>\
<method name='GetMachineId'><arg type='s' name='machine_uuid' direction='out'/></method></interface>";

/// Microseconds of a monotonic clock (GLib's `g_get_monotonic_time`).
pub fn monotonic_us() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_micros() as i64
}

/// What the media center reads, as told: the track, where it stands, the player's volume and name. Each change says
/// what to signal.
#[derive(Clone, Debug, PartialEq)]
pub struct MprisState {
    pub display_name: String,
    /// The desktop entry the player's icon and name are found by (the app's id: its packages' desktop file).
    pub desktop_entry: String,
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    /// The track's length (µs), -1 when unknown.
    pub duration_us: i64,
    /// Where it stood when last told (µs), and when (the monotonic clock's µs).
    pub position_us: i64,
    pub position_updated_us: i64,
    /// The media center asked for a seek: the next position told is its result, signalled however small.
    pub seek_pending: bool,
    pub status: MediaPlaybackStatus,
    pub volume: f64,
    /// The track's number (its id's last segment): one more per new track.
    pub track_counter: u64,
}

impl Default for MprisState {
    fn default() -> MprisState {
        MprisState {
            display_name: "KompozR App".to_string(),
            desktop_entry: String::new(),
            title: None,
            artist: None,
            album: None,
            cover_url: None,
            duration_us: -1,
            position_us: 0,
            position_updated_us: 0,
            seek_pending: false,
            status: MediaPlaybackStatus::STOPPED,
            volume: 1.0,
            track_counter: 0,
        }
    }
}

/// What a change of the playing state signals.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlaybackChange {
    /// The status changed (`PropertiesChanged` of `PlaybackStatus`).
    pub status_changed: bool,
    /// A seek to there (`Seeked`), µs.
    pub seeked: Option<i64>,
}

impl MprisState {
    /// Where it stands at `now_us`: going on at rate 1 while playing, up to the track's length (never back from a
    /// position told).
    pub fn current_position(&self, now_us: i64) -> i64 {
        if self.status != MediaPlaybackStatus::PLAYING {
            return self.position_us;
        }
        let elapsed = (now_us - self.position_updated_us).max(0);
        let position = self.position_us.saturating_add(elapsed);
        if self.duration_us > 0 && position > self.duration_us {
            return self.position_us.max(self.duration_us);
        }
        position
    }

    /// The track told (each of its fields optional; a duration of 0 or less: unknown). A new track (title, artist or
    /// album different, or the first) gets a new id; a duration or a cover arriving later keeps it.
    pub fn set_metadata(&mut self, m: &MediaMetadata) {
        let same = |a: &Option<String>, b: &Option<String>| a.as_deref().unwrap_or("") == b.as_deref().unwrap_or("");
        if self.track_counter == 0
            || !same(&self.title, &m.title)
            || !same(&self.artist, &m.artist)
            || !same(&self.album, &m.album)
        {
            self.track_counter += 1;
        }
        self.title = m.title.clone();
        self.artist = m.artist.clone();
        self.album = m.album.clone();
        self.cover_url = m.cover_url.clone();
        self.duration_us = match m.duration {
            Some(d) if d > 0 => d.saturating_mul(1000),
            _ => -1,
        };
    }

    /// The playing state told at `now_us` (a position of none: unknown, kept going as it would).
    pub fn set_playback_state(
        &mut self,
        status: MediaPlaybackStatus,
        position_ms: Option<i64>,
        now_us: i64,
    ) -> PlaybackChange {
        let expected = self.current_position(now_us);
        self.position_us = expected;
        self.position_updated_us = now_us;
        let mut seeked = None;
        if let Some(ms) = position_ms.filter(|&p| p >= 0) {
            let new_position = ms.min(i64::MAX / 1000) * 1000;
            if self.seek_pending || (new_position - expected).abs() > SEEK_THRESHOLD_US {
                seeked = Some(new_position);
            }
            self.position_us = new_position;
            self.seek_pending = false;
        }
        let status_changed = status != self.status;
        self.status = status;
        PlaybackChange { status_changed, seeked }
    }

    /// The volume told, clamped; whether it changed.
    pub fn set_volume(&mut self, volume: f64) -> bool {
        let volume = volume.clamp(0.0, 1.0);
        let changed = volume != self.volume;
        self.volume = volume;
        changed
    }

    /// The track's id: an object path.
    pub fn track_id(&self) -> String {
        format!("/dev/kompozr/track/{}", self.track_counter)
    }

    /// The `Metadata` property: `a{sv}` of what is known.
    pub fn metadata(&self) -> Value {
        let mut entries = vec![(Value::str("mpris:trackid"), Value::variant(Value::path(self.track_id())))];
        if self.duration_us > 0 {
            entries.push((Value::str("mpris:length"), Value::variant(Value::Int64(self.duration_us))));
        }
        let text = |s: &Option<String>| s.as_deref().filter(|s| !s.is_empty()).map(str::to_string);
        if let Some(cover) = text(&self.cover_url) {
            entries.push((Value::str("mpris:artUrl"), Value::variant(Value::str(cover))));
        }
        if let Some(title) = text(&self.title) {
            entries.push((Value::str("xesam:title"), Value::variant(Value::str(title))));
        }
        if let Some(artist) = text(&self.artist) {
            let artists = Value::array(Type::String, vec![Value::str(artist)]);
            entries.push((Value::str("xesam:artist"), Value::variant(artists)));
        }
        if let Some(album) = text(&self.album) {
            entries.push((Value::str("xesam:album"), Value::variant(Value::str(album))));
        }
        Value::dict(Type::String, Type::Variant, entries)
    }

    fn status_text(&self) -> &'static str {
        match self.status {
            MediaPlaybackStatus::PLAYING => "Playing",
            MediaPlaybackStatus::PAUSED => "Paused",
            MediaPlaybackStatus::STOPPED => "Stopped",
        }
    }

    /// The property `name` of `interface` at `now_us`, if there is one.
    pub fn property(&self, interface: &str, name: &str, now_us: i64) -> Option<Value> {
        let empty = || Value::array(Type::String, Vec::new());
        Some(match (interface, name) {
            (ROOT, "CanQuit" | "CanRaise") => Value::Boolean(true),
            (ROOT, "HasTrackList") => Value::Boolean(false),
            (ROOT, "Identity") => Value::str(self.display_name.clone()),
            (ROOT, "DesktopEntry") => Value::str(self.desktop_entry.clone()),
            (ROOT, "SupportedUriSchemes" | "SupportedMimeTypes") => empty(),
            (PLAYER, "PlaybackStatus") => Value::str(self.status_text()),
            (PLAYER, "Metadata") => self.metadata(),
            (PLAYER, "Volume") => Value::Double(self.volume),
            (PLAYER, "Position") => Value::Int64(self.current_position(now_us)),
            (PLAYER, "Rate" | "MinimumRate" | "MaximumRate") => Value::Double(1.0),
            (PLAYER, "CanGoNext" | "CanGoPrevious" | "CanPlay" | "CanPause" | "CanSeek" | "CanControl") => {
                Value::Boolean(true)
            }
            _ => return None,
        })
    }

    /// Every property of `interface`, in the introspection's order.
    pub fn properties(&self, interface: &str, now_us: i64) -> Vec<(String, Value)> {
        let names: &[&str] = match interface {
            ROOT => &[
                "CanQuit",
                "CanRaise",
                "HasTrackList",
                "Identity",
                "DesktopEntry",
                "SupportedUriSchemes",
                "SupportedMimeTypes",
            ],
            PLAYER => &[
                "PlaybackStatus",
                "Rate",
                "Metadata",
                "Volume",
                "Position",
                "MinimumRate",
                "MaximumRate",
                "CanGoNext",
                "CanGoPrevious",
                "CanPlay",
                "CanPause",
                "CanSeek",
                "CanControl",
            ],
            _ => &[],
        };
        names.iter().filter_map(|n| Some((n.to_string(), self.property(interface, n, now_us)?))).collect()
    }
}

/// What a call to the player's object does: the event it tells the app (if any), and the answer (an error's name and
/// text, or the body).
pub fn answer_call(
    state: &mut MprisState,
    interface: &str,
    member: &str,
    args: &[Value],
    now_us: i64,
) -> (Option<MediaControlEvent>, Result<Vec<Value>, (&'static str, String)>) {
    let arg_str = |i: usize| args.get(i).map(Value::unwrap_variants).and_then(Value::as_str).unwrap_or("").to_string();
    let arg_i64 = |i: usize| args.get(i).and_then(Value::as_i64);
    match (interface, member) {
        (ROOT, "Raise") => (Some(MediaControlEvent::Raise), Ok(Vec::new())),
        (ROOT, "Quit") => (Some(MediaControlEvent::Quit), Ok(Vec::new())),
        (PLAYER, "Next") => (Some(MediaControlEvent::Next), Ok(Vec::new())),
        (PLAYER, "Previous") => (Some(MediaControlEvent::Previous), Ok(Vec::new())),
        (PLAYER, "Pause") => (Some(MediaControlEvent::Pause), Ok(Vec::new())),
        (PLAYER, "PlayPause") => (Some(MediaControlEvent::Toggle), Ok(Vec::new())),
        (PLAYER, "Stop") => (Some(MediaControlEvent::Stop), Ok(Vec::new())),
        (PLAYER, "Play") => (Some(MediaControlEvent::Play), Ok(Vec::new())),
        (PLAYER, "Seek") => match arg_i64(0) {
            Some(offset_us) => {
                state.seek_pending = true;
                (Some(MediaControlEvent::SeekBy { offset_ms: offset_us / 1000 }), Ok(Vec::new()))
            }
            None => (None, Err((errors::INVALID_ARGS, "Seek takes (x)".into()))),
        },
        (PLAYER, "SetPosition") => match arg_i64(1) {
            // (out of the track: ignored, as the spec says)
            Some(position) if position < 0 || (state.duration_us > 0 && position > state.duration_us) => {
                (None, Ok(Vec::new()))
            }
            Some(position) => {
                state.seek_pending = true;
                (Some(MediaControlEvent::SetPosition { position_ms: position / 1000 }), Ok(Vec::new()))
            }
            None => (None, Err((errors::INVALID_ARGS, "SetPosition takes (ox)".into()))),
        },
        (PLAYER, "OpenUri") => (Some(MediaControlEvent::OpenUri { uri: arg_str(0) }), Ok(Vec::new())),
        (PROPERTIES, "Get") => match state.property(&arg_str(0), &arg_str(1), now_us) {
            Some(v) => (None, Ok(vec![Value::variant(v)])),
            None => (None, Err((errors::UNKNOWN_PROPERTY, format!("Unknown property {}", arg_str(1))))),
        },
        (PROPERTIES, "GetAll") => {
            let all = state.properties(&arg_str(0), now_us);
            let entries = all.into_iter().map(|(n, v)| (Value::str(n), Value::variant(v))).collect();
            (None, Ok(vec![Value::dict(Type::String, Type::Variant, entries)]))
        }
        (PROPERTIES, "Set") => {
            let value = args.get(2).map(Value::unwrap_variants);
            match (arg_str(0).as_str(), arg_str(1).as_str(), value) {
                // (the app is told; the volume shown is what it says back)
                (PLAYER, "Volume", Some(Value::Double(v))) => {
                    (Some(MediaControlEvent::SetVolume { volume: v.clamp(0.0, 1.0) }), Ok(Vec::new()))
                }
                // (accepted, ignored: the rate is 1 only)
                (PLAYER, "Rate", Some(Value::Double(_))) => (None, Ok(Vec::new())),
                (PLAYER, "Volume" | "Rate", _) => (None, Err((errors::INVALID_ARGS, "a double is expected".into()))),
                (i, n, _) if state.property(i, n, now_us).is_some() => {
                    (None, Err((errors::PROPERTY_READ_ONLY, format!("{n} is read-only"))))
                }
                (_, n, _) => (None, Err((errors::UNKNOWN_PROPERTY, format!("Unknown property {n}")))),
            }
        }
        (INTROSPECTABLE, "Introspect") => {
            let xml = format!(
                "<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\" \
                 \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n<node>{STANDARD_XML}{ROOT_XML}{PLAYER_XML}</node>"
            );
            (None, Ok(vec![Value::str(xml)]))
        }
        _ => (None, Err((errors::UNKNOWN_METHOD, format!("Unknown method {interface}.{member}")))),
    }
}

/// Whether `name` is a legal well-known bus name (not a unique one, `:1.42`).
pub fn is_well_known_name(name: &str) -> bool {
    if name.is_empty() || name.len() > 255 || name.starts_with(':') || name.starts_with('.') {
        return false;
    }
    let elements: Vec<&str> = name.split('.').collect();
    elements.len() >= 2
        && elements.iter().all(|e| {
            !e.is_empty()
                && !e.starts_with(|c: char| c.is_ascii_digit())
                && e.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        })
}

/// What the app's calls and the bus's thread share.
struct Shared {
    state: Mutex<MprisState>,
    bus_name: Mutex<Option<String>>,
    sink: Mutex<Option<EventSink>>,
    /// Signals for the bus's thread to send.
    outbox: Mutex<Vec<Message>>,
    /// The name: 0 not yet, 1 owned, -1 not had (or the bus failed).
    ready: Mutex<i32>,
    ready_changed: Condvar,
    running: AtomicBool,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The MPRIS player of the app (kompoz-media-control's backend on Linux).
pub struct Mpris {
    shared: Arc<Shared>,
    /// The bus (none: the session bus, found as the player starts).
    address: Option<String>,
    thread: Mutex<Option<(Arc<OwnedFd>, JoinHandle<()>)>>,
}

impl Mpris {
    /// A player on the session bus (`address` none) or on the bus at `address` (a test's own).
    pub fn new(address: Option<String>) -> Mpris {
        let state = MprisState { desktop_entry: kompoz_platform_sys::system::app_id(), ..MprisState::default() };
        Mpris {
            shared: Arc::new(Shared {
                state: Mutex::new(state),
                bus_name: Mutex::new(None),
                sink: Mutex::new(None),
                outbox: Mutex::new(Vec::new()),
                ready: Mutex::new(0),
                ready_changed: Condvar::new(),
                running: AtomicBool::new(false),
            }),
            address,
            thread: Mutex::new(None),
        }
    }

    /// A signal for the bus's thread to send, if it runs (else nothing: the next start publishes the state anew).
    fn signal(&self, message: Message) {
        let thread = lock(&self.thread);
        if let Some((wake, _)) = thread.as_ref() {
            lock(&self.shared.outbox).push(message);
            let _ = sys::eventfd_write(wake.as_fd(), 1);
        }
    }

    fn properties_changed(&self, name: &str, value: Value) {
        let changed = Value::dict(Type::String, Type::Variant, vec![(Value::str(name), Value::variant(value))]);
        let invalidated = Value::array(Type::String, Vec::new());
        self.signal(Message::signal(OBJECT_PATH, PROPERTIES, "PropertiesChanged").with_body(vec![
            Value::str(PLAYER),
            changed,
            invalidated,
        ]));
    }
}

impl MediaControlBackend for Mpris {
    fn configure(&self, bus_name: &str, display_name: &str) {
        *lock(&self.shared.bus_name) = Some(bus_name.to_string());
        lock(&self.shared.state).display_name = display_name.to_string();
    }

    fn set_metadata(&self, metadata: &MediaMetadata) {
        let value = {
            let mut state = lock(&self.shared.state);
            state.set_metadata(metadata);
            state.metadata()
        };
        self.properties_changed("Metadata", value);
    }

    fn set_playback_state(&self, status: MediaPlaybackStatus, position_ms: Option<i64>) {
        let (change, text) = {
            let mut state = lock(&self.shared.state);
            let change = state.set_playback_state(status, position_ms, monotonic_us());
            (change, state.status_text())
        };
        if change.status_changed {
            self.properties_changed("PlaybackStatus", Value::str(text));
        }
        if let Some(position) = change.seeked {
            self.signal(Message::signal(OBJECT_PATH, PLAYER, "Seeked").with_body(vec![Value::Int64(position)]));
        }
    }

    fn set_volume(&self, volume: f64) {
        if lock(&self.shared.state).set_volume(volume) {
            self.properties_changed("Volume", Value::Double(volume.clamp(0.0, 1.0)));
        }
    }

    fn start(&self, events: EventSink) -> bool {
        *lock(&self.shared.sink) = Some(events);
        let mut thread = lock(&self.thread);
        if thread.is_some() && self.shared.running.load(Ordering::SeqCst) {
            return true;
        }
        if let Some((_, old)) = thread.take() {
            let _ = old.join(); // (a thread that ended: its bus failed)
        }
        let Some(bus_name) = lock(&self.shared.bus_name).clone() else { return false };
        if !is_well_known_name(&bus_name) {
            kompoz_platform_sys::system::log(&format!(
                "kompoz: '{bus_name}' is not a valid D-Bus well-known name: MPRIS registration skipped"
            ));
            return false;
        }
        let Some(address) = self.address.clone().or_else(session_bus_address) else { return false };
        let Ok(wake) = sys::eventfd() else { return false };
        let wake = Arc::new(wake);
        *lock(&self.shared.ready) = 0;
        self.shared.running.store(true, Ordering::SeqCst);
        let (shared, their_wake) = (self.shared.clone(), wake.clone());
        let spawned = std::thread::Builder::new()
            .name("kompoz-mpris".into())
            .spawn(move || run(&shared, &their_wake, &address, &bus_name));
        let Ok(handle) = spawned else {
            self.shared.running.store(false, Ordering::SeqCst);
            return false;
        };
        *thread = Some((wake, handle));
        drop(thread);
        // (until the name is had, or definitely not, 10 s at most: then the thread keeps trying in the background)
        let ready = lock(&self.shared.ready);
        let (ready, _) = self
            .shared
            .ready_changed
            .wait_timeout_while(ready, NAME_TIMEOUT, |r| *r == 0)
            .unwrap_or_else(|e| e.into_inner());
        *ready == 1
    }

    fn stop(&self) {
        self.shared.running.store(false, Ordering::SeqCst);
        if let Some((wake, thread)) = lock(&self.thread).take() {
            let _ = sys::eventfd_write(wake.as_fd(), 1);
            let _ = thread.join();
        }
        lock(&self.shared.outbox).clear();
        lock(&self.shared.state).seek_pending = false;
        *lock(&self.shared.sink) = None;
    }
}

fn set_ready(shared: &Shared, value: i32) {
    let mut ready = lock(&shared.ready);
    if *ready == 0 || value == 1 {
        *ready = value;
    }
    shared.ready_changed.notify_all();
}

/// The bus's thread: the name owned, then the player served and its signals sent until stopped (or the bus goes;
/// the name goes with the connection).
fn run(shared: &Shared, wake: &OwnedFd, address: &str, bus_name: &str) {
    let running = || shared.running.load(Ordering::SeqCst);
    let mut bus = match Connection::open(address) {
        Ok(bus) => bus,
        Err(e) => {
            kompoz_platform_sys::system::log(&format!("kompoz: MPRIS: no session bus ({e})"));
            set_ready(shared, -1);
            shared.running.store(false, Ordering::SeqCst);
            return;
        }
    };
    match bus.request_name(bus_name, REPLACE_EXISTING) {
        // (its primary owner, or already)
        Ok(1 | 4) => set_ready(shared, 1),
        // (queued: the controls appear once it is had, NameAcquired)
        Ok(_) => set_ready(shared, -1),
        Err(e) => {
            kompoz_platform_sys::system::log(&format!("kompoz: MPRIS: {bus_name} couldn't be owned ({e})"));
            set_ready(shared, -1);
            shared.running.store(false, Ordering::SeqCst);
            return;
        }
    }
    while running() {
        let signals = std::mem::take(&mut *lock(&shared.outbox));
        for s in &signals {
            if bus.send(s).is_err() {
                shared.running.store(false, Ordering::SeqCst);
                return;
            }
        }
        match bus.read(None, Some(wake.as_fd())) {
            Ok(Some(m)) if m.kind == MessageType::MethodCall => {
                if serve(shared, &mut bus, &m).is_err() {
                    break;
                }
            }
            Ok(Some(m)) if m.is_signal("org.freedesktop.DBus", "NameAcquired") => {
                if m.arg(0).and_then(Value::as_str) == Some(bus_name) {
                    set_ready(shared, 1);
                }
            }
            Ok(_) => {}
            Err(_) => break, // (the bus went away)
        }
    }
    shared.running.store(false, Ordering::SeqCst);
}

/// Answers a call to the player's object (and its parents' introspection), telling the app what it asks.
fn serve(shared: &Shared, bus: &mut Connection, call: &Message) -> Result<(), kompoz_platform_sys::linux::dbus::Error> {
    if bus.answer_peer(call)? {
        return Ok(());
    }
    let path = call.path.as_deref().unwrap_or("");
    let interface = call.interface.as_deref().unwrap_or("");
    let member = call.member.as_deref().unwrap_or("");
    if path != OBJECT_PATH {
        // (the parents of the object: introspected as GDBus's are, their child named)
        let child = match path {
            "/" => Some("org"),
            "/org" => Some("mpris"),
            "/org/mpris" => Some("MediaPlayer2"),
            _ => None,
        };
        return match child {
            Some(child) if interface == INTROSPECTABLE && member == "Introspect" => {
                let xml = format!("<node>{STANDARD_XML}<node name=\"{child}\"/></node>");
                bus.reply(call, vec![Value::str(xml)])
            }
            _ => bus.reply_error(call, errors::UNKNOWN_OBJECT, &format!("No such object path '{path}'")),
        };
    }
    let (event, answer) = {
        let mut state = lock(&shared.state);
        answer_call(&mut state, interface, member, &call.body, monotonic_us())
    };
    if let Some(event) = event {
        let sink = lock(&shared.sink).clone();
        if let Some(sink) = sink {
            sink(event);
        }
    }
    match answer {
        Ok(body) => bus.reply(call, body),
        Err((name, text)) => bus.reply_error(call, name, &text),
    }
}

/// The app's MPRIS player as its media controls (the platform as it starts).
pub fn install_media_control() {
    static MPRIS: OnceLock<Arc<Mpris>> = OnceLock::new();
    let mpris = MPRIS.get_or_init(|| Arc::new(Mpris::new(None))).clone();
    crate::set_media_control_backend(Some(mpris));
}

#[cfg(test)]
mod tests {
    //! Nucleus's position_test.c on the state alone (its clock the test's): the position going on without being
    //! told, periodic corrections not seeking, pauses keeping it, discontinuities signalled once, the media
    //! center's own seeks signalled however small, the track's length stopping it; its metadata test's track ids.
    use super::*;

    const START: i64 = 1_000_000;

    struct Clock {
        state: MprisState,
        now: i64,
        seeked: Vec<i64>,
        status_changes: usize,
    }

    impl Clock {
        fn new() -> Clock {
            Clock { state: MprisState::default(), now: START, seeked: Vec::new(), status_changes: 0 }
        }

        fn publish(&mut self, status: MediaPlaybackStatus, position_ms: i64) {
            let change = self.state.set_playback_state(status, (position_ms >= 0).then_some(position_ms), self.now);
            self.seeked.extend(change.seeked);
            self.status_changes += usize::from(change.status_changed);
        }

        fn position(&self) -> i64 {
            self.state.current_position(self.now)
        }

        fn request(&mut self, member: &str, args: &[Value]) {
            let _ = answer_call(&mut self.state, PLAYER, member, args, self.now);
        }
    }

    use MediaPlaybackStatus::{PAUSED, PLAYING, STOPPED};

    #[test]
    fn position_advances_without_publications() {
        let mut c = Clock::new();
        c.publish(PLAYING, 137);
        c.seeked.clear();
        c.now += 250_000;
        assert_eq!(c.position(), 387_000);
        c.now += 10_000_000;
        assert_eq!(c.position(), 10_387_000);
        assert!(c.seeked.is_empty());
    }

    #[test]
    fn periodic_publications_do_not_seek() {
        let mut c = Clock::new();
        c.publish(PLAYING, 0);
        for i in 1..=40 {
            c.now += 250_000;
            c.publish(PLAYING, i * 250 + i % 2);
        }
        assert_eq!(c.position(), 10_000_000);
        assert!(c.seeked.is_empty());
        assert_eq!(c.status_changes, 1);
    }

    #[test]
    fn transport_changes_preserve_position() {
        let mut c = Clock::new();
        c.publish(PLAYING, 0);
        c.now += 375_000;
        c.publish(PAUSED, -1);
        c.now += 10_000_000;
        assert_eq!(c.position(), 375_000);
        c.publish(PLAYING, -1);
        c.now += 125_000;
        assert_eq!(c.position(), 500_000);
        c.publish(PAUSED, 500);
        c.now += 250_000;
        c.publish(PLAYING, 500);
        c.now += 250_000;
        c.publish(STOPPED, -1);
        c.now += 10_000_000;
        assert_eq!(c.position(), 750_000);
        assert!(c.seeked.is_empty());
        assert_eq!(c.status_changes, 6);
    }

    #[test]
    fn discontinuities_emit_once() {
        let mut c = Clock::new();
        c.publish(PLAYING, 0);
        c.now += 250_000;
        c.publish(PLAYING, 350);
        assert!(c.seeked.is_empty());
        c.now += 250_000;
        c.publish(PLAYING, 701);
        assert_eq!(c.seeked, [701_000]);
        c.now += 250_000;
        c.publish(PLAYING, 951);
        assert_eq!(c.seeked.len(), 1);
        c.publish(PLAYING, 10);
        assert_eq!(c.seeked, [701_000, 10_000]);
        c.now += 50_000;
        assert_eq!(c.position(), 60_000);
        c.publish(PAUSED, 60);
        c.publish(PAUSED, 1000);
        assert_eq!(c.seeked, [701_000, 10_000, 1_000_000]);
    }

    #[test]
    fn explicit_seeks_below_threshold_emit_once() {
        let mut c = Clock::new();
        c.publish(PLAYING, 0);
        c.now += 250_000;
        c.request("Seek", &[Value::Int64(10_000)]);
        assert!(c.seeked.is_empty());
        c.publish(PLAYING, -1);
        c.publish(PLAYING, 260);
        assert_eq!(c.seeked, [260_000]);
        c.publish(PLAYING, 260);
        assert_eq!(c.seeked.len(), 1);

        c.request("SetPosition", &[Value::path("/track/1"), Value::Int64(270_000)]);
        c.publish(PLAYING, 270);
        assert_eq!(c.seeked, [260_000, 270_000]);
        c.state.duration_us = 1_000_000;
        c.request("SetPosition", &[Value::path("/track/1"), Value::Int64(-1)]);
        c.request("SetPosition", &[Value::path("/track/1"), Value::Int64(1_000_001)]);
        c.publish(PLAYING, 270);
        assert_eq!(c.seeked.len(), 2);
    }

    #[test]
    fn extrapolation_stops_at_track_length() {
        let mut c = Clock::new();
        c.state.duration_us = 1_000_000;
        c.publish(PLAYING, 900);
        c.seeked.clear();
        c.now += 500_000;
        assert_eq!(c.position(), 1_000_000);
        c.now += 10_000_000;
        assert_eq!(c.position(), 1_000_000);
        c.publish(PLAYING, 1000);
        assert!(c.seeked.is_empty());
        c.publish(PLAYING, 1200);
        c.now += 500_000;
        assert_eq!(c.position(), 1_200_000);
        c.state.duration_us = -1;
        c.now += 500_000;
        assert_eq!(c.position(), 2_200_000);
    }

    #[test]
    fn metadata_refreshes_keep_the_track_id() {
        let mut s = MprisState::default();
        let song = MediaMetadata {
            title: Some("Song".into()),
            artist: Some("Artist".into()),
            album: Some("Album".into()),
            duration: Some(180_000),
            ..Default::default()
        };
        s.set_metadata(&song);
        let first = s.track_id();
        s.set_metadata(&song);
        assert_eq!(s.track_id(), first);
        s.set_metadata(&MediaMetadata { duration: Some(180_001), ..song.clone() });
        assert_eq!(s.track_id(), first);
        assert_eq!(s.metadata().get("mpris:length").map(Value::unwrap_variants), Some(&Value::Int64(180_001_000)));
        s.set_metadata(&MediaMetadata { cover_url: Some("file:///tmp/cover.jpg".into()), ..song.clone() });
        assert_eq!(s.track_id(), first);
        s.set_metadata(&MediaMetadata { duration: None, ..song.clone() });
        assert_eq!(s.track_id(), first);
        for next in [
            MediaMetadata { title: Some("Next".into()), ..song.clone() },
            MediaMetadata { artist: Some("Other".into()), ..song.clone() },
            MediaMetadata { album: Some("Other".into()), ..song.clone() },
        ] {
            s.set_metadata(&song);
            let before = s.track_id();
            s.set_metadata(&next);
            assert_ne!(before, s.track_id());
        }
        s.set_metadata(&song);
        let previous = s.track_id();
        s.set_metadata(&MediaMetadata::default());
        let cleared = s.track_id();
        assert_ne!(previous, cleared);
        let blank = MediaMetadata {
            title: Some(String::new()),
            artist: Some(String::new()),
            album: Some(String::new()),
            ..Default::default()
        };
        s.set_metadata(&blank);
        assert_eq!(s.track_id(), cleared);
        s.set_metadata(&song);
        assert_ne!(s.track_id(), cleared);
    }

    #[test]
    fn volume_and_rate_set_by_the_media_center() {
        let mut s = MprisState::default();
        for v in [0.5, 0.15, 0.0, 1.0, 0.0000001, 2.0, -1.0] {
            let (event, answer) = answer_call(
                &mut s,
                PROPERTIES,
                "Set",
                &[Value::str(PLAYER), Value::str("Volume"), Value::variant(Value::Double(v))],
                0,
            );
            assert!(answer.is_ok());
            assert_eq!(event, Some(MediaControlEvent::SetVolume { volume: v.clamp(0.0, 1.0) }));
        }
        let (event, answer) = answer_call(
            &mut s,
            PROPERTIES,
            "Set",
            &[Value::str(PLAYER), Value::str("Rate"), Value::variant(Value::Double(2.0))],
            0,
        );
        assert!(event.is_none() && answer.is_ok());
        let (_, answer) = answer_call(
            &mut s,
            PROPERTIES,
            "Set",
            &[Value::str(PLAYER), Value::str("CanPlay"), Value::variant(Value::Boolean(false))],
            0,
        );
        assert_eq!(answer.unwrap_err().0, errors::PROPERTY_READ_ONLY);
    }

    #[test]
    fn bus_names_are_checked() {
        assert!(is_well_known_name("org.mpris.MediaPlayer2.dev.kompozr.showcase"));
        assert!(is_well_known_name("org.mpris.MediaPlayer2._1password"));
        assert!(!is_well_known_name("org.mpris.MediaPlayer2.Music Radio"));
        assert!(!is_well_known_name(":1.42"));
        assert!(!is_well_known_name("org..mpris"));
        assert!(!is_well_known_name("org.mpris.1player"));
        assert!(!is_well_known_name("mpris"));
        assert!(!is_well_known_name(""));
    }
}
