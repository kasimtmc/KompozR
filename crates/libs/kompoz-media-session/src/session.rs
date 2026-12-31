//! What the system's media controls show and send (Nucleus's SessionState, SessionCommand), the platform's session
//! contract (PlatformMediaSession) and which one the platform has (platformMediaSession).

#![allow(non_snake_case)]

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

/// What the system's media controls show: the item playing and where it stands (Nucleus's `SessionState`).
///
/// Kotlin: `SessionState`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, kompoz_runtime::KotlinProperties)]
pub struct SessionState {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub artwork_uri: Option<String>,
    pub playing: bool,
    pub position_ms: i64,
    pub duration_ms: i64,
    pub has_next: bool,
    pub has_previous: bool,
}

/// Kotlin's constructor.
///
/// Kotlin: `SessionState(title: String?, artist: String?, artworkUri: String?, playing: Boolean, positionMs: Long, durationMs: Long, hasNext: Boolean, hasPrevious: Boolean)`
#[allow(clippy::too_many_arguments)]
#[kompoz_runtime::named(type)]
pub fn SessionState(
    title: Option<String>,
    artist: Option<String>,
    artwork_uri: Option<String>,
    playing: bool,
    position_ms: i64,
    duration_ms: i64,
    has_next: bool,
    has_previous: bool,
) -> SessionState {
    SessionState { title, artist, artwork_uri, playing, position_ms, duration_ms, has_next, has_previous }
}

/// A command of the system's media controls (media keys, the notification, the lock screen, a headset): Nucleus's
/// sealed `SessionCommand`.
///
/// Kotlin: `SessionCommand`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SessionCommand {
    /// Play.
    ///
    /// Kotlin: `SessionCommand.Play`
    Play,
    /// Pause.
    ///
    /// Kotlin: `SessionCommand.Pause`
    Pause,
    /// Play or pause, whichever it is not doing.
    ///
    /// Kotlin: `SessionCommand.Toggle`
    Toggle,
    /// Pause and go back to the start.
    ///
    /// Kotlin: `SessionCommand.Stop`
    Stop,
    /// The next item.
    ///
    /// Kotlin: `SessionCommand.Next`
    Next,
    /// The previous item, or the start of the current one.
    ///
    /// Kotlin: `SessionCommand.Previous`
    Previous,
    /// Seek to `position_ms`.
    ///
    /// Kotlin: `SessionCommand.SeekTo(positionMs: Long)`
    SeekTo { position_ms: i64 },
    /// Seek by `offset_ms` from where it stands (negative: back).
    ///
    /// Kotlin: `SessionCommand.SeekBy(offsetMs: Long)`
    SeekBy { offset_ms: i64 },
}

impl fmt::Display for SessionCommand {
    /// Kotlin's `toString`: `Play`, `SeekTo(positionMs=1000)`, …
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SessionCommand::SeekTo { position_ms } => write!(f, "SeekTo(positionMs={position_ms})"),
            SessionCommand::SeekBy { offset_ms } => write!(f, "SeekBy(offsetMs={offset_ms})"),
            other => fmt::Debug::fmt(other, f),
        }
    }
}

/// `SessionCommand.SeekTo` as Kotlin's `is` / `as` give it.
///
/// Kotlin: `SessionCommand.SeekTo`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionCommandSeekTo {
    pub position_ms: i64,
}

/// `SessionCommand.SeekBy` as Kotlin's `is` / `as` give it.
///
/// Kotlin: `SessionCommand.SeekBy`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionCommandSeekBy {
    pub offset_ms: i64,
}

/// Kotlin's `command is SessionCommand.SeekTo`.
impl kompoz_runtime::kt::KtAs<SessionCommandSeekTo> for SessionCommand {
    fn kt_as_safe(&self) -> Option<SessionCommandSeekTo> {
        if let SessionCommand::SeekTo { position_ms } = self {
            Some(SessionCommandSeekTo { position_ms: *position_ms })
        } else {
            None
        }
    }
}

/// Kotlin's `command is SessionCommand.SeekBy`.
impl kompoz_runtime::kt::KtAs<SessionCommandSeekBy> for SessionCommand {
    fn kt_as_safe(&self) -> Option<SessionCommandSeekBy> {
        if let SessionCommand::SeekBy { offset_ms } = self {
            Some(SessionCommandSeekBy { offset_ms: *offset_ms })
        } else {
            None
        }
    }
}

/// The system's media session of one player (Nucleus's `PlatformMediaSession`): the platform's own — the desktop's
/// media center through kompoz-media-control, Android's `MediaSession`, the web's `navigator.mediaSession`. It shows
/// a [`SessionState`] and sends [`SessionCommand`]s. Called on the UI thread.
///
/// Kotlin: `PlatformMediaSession`
pub trait PlatformMediaSession {
    /// Shows `state`; called on every change.
    fn update(&self, state: &SessionState);
    /// Starts sending the platform's commands to `on_command` (on the UI thread).
    fn start(&self, on_command: Rc<dyn Fn(SessionCommand)>);
    /// Unregisters the session; nothing is sent afterwards.
    fn release(&self);
}

/// The platform's session maker (this library's own for Android and the web).
pub type PlatformMediaSessionFactory = Rc<dyn Fn() -> Rc<dyn PlatformMediaSession>>;

kompoz_runtime::tls::thread_local! {
    static FACTORY: RefCell<Option<PlatformMediaSessionFactory>> = const { RefCell::new(None) };
}

/// Sets the platform's session maker on the UI thread (the platform as it starts; a test's own); none: the
/// desktop's ([`DesktopMediaSession`](crate::DesktopMediaSession), over kompoz-media-control).
pub fn set_platform_media_session_factory(factory: Option<PlatformMediaSessionFactory>) {
    FACTORY.with(|f| *f.borrow_mut() = factory);
}

/// (stage 21) Whether the platform shows a media session: a session's of the platform's own set (Android's — Media3's
/// or the framework's —, the web's), else the desktop's media center where it has one (kompoz-media-control's
/// service: an MPRIS bus on Linux, SMTC, Now Playing). False: [`platform_media_session`]'s shows nothing.
///
/// Kotlin: `isMediaSessionAvailable(): Boolean`
pub fn is_media_session_available() -> bool {
    FACTORY.with(|f| f.borrow().is_some()) || crate::desktop::available()
}

/// The platform's media session (Nucleus's `platformMediaSession()`): one per app where the platform has a single
/// one (the desktop's media center, the browser's), the latest binding's.
///
/// Kotlin: `platformMediaSession(): PlatformMediaSession`
pub fn platform_media_session() -> Rc<dyn PlatformMediaSession> {
    match FACTORY.with(|f| f.borrow().clone()) {
        Some(make) => make(),
        None => Rc::new(crate::DesktopMediaSession::new()),
    }
}
