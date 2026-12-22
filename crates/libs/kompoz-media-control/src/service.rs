//! The service (Nucleus's `MediaControlService` object) and the backend contract a platform implements.

use crate::model::{MediaControlEvent, MediaMetadata, MediaPlaybackState, MediaPlaybackStatus};
use crate::queue::UiQueue;
use kompoz_coroutines::Dispatcher;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, RwLock};

/// Where a backend tells what the system's controls asked: any thread (a D-Bus thread, SMTC's, the main queue).
pub type EventSink = Arc<dyn Fn(MediaControlEvent) + Send + Sync>;

/// A platform's media center (kompoz-platform's: MPRIS on Linux, SMTC on Windows, Now Playing on macOS), called from
/// any thread. The calls mirror Nucleus's native bridges'.
pub trait MediaControlBackend: Send + Sync {
    /// The player's identity: `bus_name` (Linux: the MPRIS name it owns, `org.mpris.MediaPlayer2.<app>`), and its
    /// name as the media center shows it.
    fn configure(&self, bus_name: &str, display_name: &str);
    /// What plays (none of a field: not known).
    fn set_metadata(&self, metadata: &MediaMetadata);
    /// Whether it plays, and where it stands (none: not known; the position kept as it goes).
    fn set_playback_state(&self, status: MediaPlaybackStatus, position_ms: Option<i64>);
    /// The player's volume, `0.0..=1.0` (where the media center has one: MPRIS).
    fn set_volume(&self, volume: f64);
    /// Registers with the media center, its commands told to `events` from now on (a later call's sink replaces an
    /// earlier one's); whether it registered. Never blocks for long (Linux waits for its bus name 10 s at most).
    fn start(&self, events: EventSink) -> bool;
    /// Unregisters; nothing is told afterwards.
    fn stop(&self);
}

static BACKEND: RwLock<Option<Arc<dyn MediaControlBackend>>> = RwLock::new(None);

struct Identity {
    id: String,
    name: String,
}

static IDENTITY: RwLock<Option<Identity>> = RwLock::new(None);

/// Sets the platform's media center (the platform as it starts; a test's own); none: there is none here.
pub fn set_media_control_backend(backend: Option<Arc<dyn MediaControlBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The app's id and name (the platform's, as it starts: `App::id`, `App::new`'s title — this library's start hook
/// sets them, kompoz_platform_sys::library): what
/// [`MediaControlService::configure`]'s defaults are made of (Nucleus's `NucleusApp.appId` and `appName`).
pub fn set_app_identity(id: impl Into<String>, name: impl Into<String>) {
    *IDENTITY.write().unwrap_or_else(|e| e.into_inner()) = Some(Identity { id: id.into(), name: name.into() });
}

fn backend() -> Option<Arc<dyn MediaControlBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The listener [`MediaControlService::attach`] set (the UI thread's): its callback, and the queue its events come
/// through.
struct Listener {
    callback: Rc<RefCell<Rc<dyn Fn(MediaControlEvent)>>>,
    queue: UiQueue<MediaControlEvent>,
}

kompoz_runtime::tls::thread_local! {
    static LISTENER: RefCell<Option<Listener>> = const { RefCell::new(None) };
}

/// "org.mpris.MediaPlayer2." and a suffix stay under D-Bus's 255 characters of a name.
const MAX_MPRIS_SUFFIX_LENGTH: usize = 200;

/// The system's media controls of the desktop (Nucleus's `MediaControlService` object): what plays shown in the
/// media center — Linux's MPRIS (`org.mpris.MediaPlayer2.<name>` on the session bus: the desktop's media applet,
/// media keys, `playerctl`), Windows' System Media Transport Controls (the volume flyout, the lock screen, media
/// keys), macOS's Now Playing (Control Center, the Touch Bar, media keys) — and its commands heard
/// ([`attach`](Self::attach)), delivered on the UI thread.
///
/// ```ignore
/// MediaControlService::configure(MediaControlService::default_bus_name(), "Radio".into());
/// MediaControlService::attach(|event| match event { MediaControlEvent::Toggle => player.toggle(), _ => {} });
/// MediaControlService::set_metadata(&MediaMetadata { title: Some("Song".into()), ..Default::default() });
/// MediaControlService::set_playback_state(&MediaPlaybackState { status: MediaPlaybackStatus::PLAYING, position_ms: Some(0) });
/// ```
///
/// Android and the web have no such service (their media session is kompoz-media-session's): there
/// [`is_available`](Self::is_available) is false and every call does nothing.
///
/// Kotlin: `MediaControlService`
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MediaControlService;

impl MediaControlService {
    /// Whether the platform has a media center the app reaches (its backend is there).
    pub fn is_available() -> bool {
        backend().is_some()
    }

    /// The player's identity. Linux: `dbus_name` is the MPRIS name it owns (by default
    /// `org.mpris.MediaPlayer2.<the app's id>`, made a legal D-Bus name by
    /// [`sanitize_mpris_suffix`](Self::sanitize_mpris_suffix)); an explicit one is used as it is, and one that isn't a
    /// legal well-known name makes [`attach`](Self::attach) register nothing (without blocking). `display_name`: the
    /// name the media center shows (by default the app's). Windows: the app's AppUserModelID (its id) is the identity,
    /// its Start Menu shortcut given it. macOS: the app's bundle is (nothing to do).
    ///
    /// Kotlin: `configure(dbusName: String = MediaControlService.defaultBusName(), displayName: String = MediaControlService.defaultDisplayName())`
    pub fn configure(dbus_name: String, display_name: String) {
        if let Some(b) = backend() {
            b.configure(&dbus_name, &display_name);
        }
    }
    /// The MPRIS name [`configure`](Self::configure) owns by default: `org.mpris.MediaPlayer2.` and the app's id made
    /// legal.
    pub fn default_bus_name() -> String {
        let id = IDENTITY.read().unwrap_or_else(|e| e.into_inner()).as_ref().map(|i| i.id.clone()).unwrap_or_default();
        format!("org.mpris.MediaPlayer2.{}", MediaControlService::sanitize_mpris_suffix(&id))
    }

    /// The name the media center shows by default: the app's, else "KompozR App".
    pub fn default_display_name() -> String {
        IDENTITY
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
            .map(|i| i.name.clone())
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "KompozR App".to_string())
    }

    /// What plays: call it as the track changes. On Linux the title, artist and album are the track (MPRIS's track
    /// id changes with them, not with a duration or a cover arriving later); two tracks alike in those three can't
    /// be told apart.
    pub fn set_metadata(metadata: &MediaMetadata) {
        if let Some(b) = backend() {
            b.set_metadata(metadata);
        }
    }

    /// Whether it plays and where: call it on play, pause, stop, seeks, and now and then to correct the position. On
    /// Linux the position goes on at rate 1 while playing without more calls; a correction differing from where it
    /// would be by more than 100 ms is told as a seek (`Seeked`), as is the next one after the media center asked
    /// for a seek, however small.
    pub fn set_playback_state(state: &MediaPlaybackState) {
        if let Some(b) = backend() {
            b.set_playback_state(state.status, state.position_ms.filter(|&p| p >= 0));
        }
    }

    /// The player's volume as the media center shows it, `0.0..=1.0` (clamped). Nothing on macOS and Windows (no
    /// app's volume there).
    pub fn set_volume(volume: f64) {
        if let Some(b) = backend() {
            b.set_volume(volume.clamp(0.0, 1.0));
        }
    }

    /// Hears the media center's commands from now on, `callback` called with each on the UI thread (this one, by its
    /// host's dispatcher: safe to change the app's state). One listener at a time: a later call's replaces it.
    ///
    /// The commands each platform sends: Linux (MPRIS) Play, Pause, Toggle, Next, Previous, Stop, SeekBy,
    /// SetPosition, SetVolume, OpenUri, Raise, Quit; macOS Play, Pause, Toggle, Next, Previous, Stop, SetPosition;
    /// Windows Play, Pause, Next, Previous, Stop, SeekBy (fast forward and rewind: 10 s), SetPosition.
    ///
    /// Kotlin: `attach(callback: (MediaControlEvent) -> Unit)`
    pub fn attach(callback: impl Fn(MediaControlEvent) + 'static) {
        let callback: Rc<dyn Fn(MediaControlEvent)> = Rc::new(callback);
        let sender = LISTENER.with(|l| {
            let mut l = l.borrow_mut();
            if let Some(listener) = l.as_ref() {
                *listener.callback.borrow_mut() = callback;
                return listener.queue.sender();
            }
            let slot = Rc::new(RefCell::new(callback));
            let reader = slot.clone();
            let queue = UiQueue::start(Dispatcher::try_main().as_ref(), move |event| {
                let callback = reader.borrow().clone();
                callback(event);
            });
            let sender = queue.sender();
            *l = Some(Listener { callback: slot, queue });
            sender
        });
        if let Some(b) = backend() {
            b.start(Arc::new(move |event| {
                sender.send(event);
            }));
        }
    }

    /// Stops hearing the media center's commands and unregisters from it: nothing is delivered afterwards.
    pub fn detach() {
        if let Some(b) = backend() {
            b.stop();
        }
        if let Some(listener) = LISTENER.with(|l| l.borrow_mut().take()) {
            listener.queue.close();
        }
    }

    /// A legal D-Bus name's suffix of an app's id (Nucleus's `sanitizeMprisSuffix`): within each dot-separated
    /// element, what D-Bus doesn't allow (a space, `é`) becomes `_`, an element starting with a digit gets a `_`
    /// before it, empty elements go; 200 characters at most; "KompozRApp" when nothing is left.
    pub fn sanitize_mpris_suffix(app_id: &str) -> String {
        let cleaned: Vec<String> = app_id
            .split('.')
            .filter(|e| !e.is_empty())
            .map(|element| {
                let cleaned: String = element
                    .chars()
                    .map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' })
                    .collect();
                if cleaned.starts_with(|c: char| c.is_ascii_digit()) { format!("_{cleaned}") } else { cleaned }
            })
            .collect();
        let joined = cleaned.join(".");
        let taken: String = joined.chars().take(MAX_MPRIS_SUFFIX_LENGTH).collect();
        let trimmed = taken.trim_end_matches('.');
        if trimmed.is_empty() { "KompozRApp".to_string() } else { trimmed.to_string() }
    }
}
