//! What the system's media center is told and what it asks (Nucleus's MediaMetadata, MediaPlaybackStatus,
//! MediaPlaybackState and MediaControlEvent).

#![allow(non_snake_case)]

use std::fmt;

/// What a command of the system's media controls asks of the app (Nucleus's sealed `MediaControlEvent`).
///
/// Kotlin: `MediaControlEvent`
#[derive(Clone, Debug, PartialEq)]
pub enum MediaControlEvent {
    /// Start playback.
    ///
    /// Kotlin: `MediaControlEvent.Play`
    Play,
    /// Pause playback.
    ///
    /// Kotlin: `MediaControlEvent.Pause`
    Pause,
    /// Play or pause, whichever it is not doing.
    ///
    /// Kotlin: `MediaControlEvent.Toggle`
    Toggle,
    /// Skip to the next track.
    ///
    /// Kotlin: `MediaControlEvent.Next`
    Next,
    /// Skip to the previous track.
    ///
    /// Kotlin: `MediaControlEvent.Previous`
    Previous,
    /// Stop playback.
    ///
    /// Kotlin: `MediaControlEvent.Stop`
    Stop,
    /// Seek by `offset_ms` from where it stands (negative: backward).
    ///
    /// Kotlin: `MediaControlEvent.SeekBy(offsetMs: Long)`
    SeekBy { offset_ms: i64 },
    /// Seek to `position_ms` (absolute).
    ///
    /// Kotlin: `MediaControlEvent.SetPosition(positionMs: Long)`
    SetPosition { position_ms: i64 },
    /// Set the volume, `0.0..=1.0`.
    ///
    /// Kotlin: `MediaControlEvent.SetVolume(volume: Double)`
    SetVolume { volume: f64 },
    /// Open `uri`.
    ///
    /// Kotlin: `MediaControlEvent.OpenUri(uri: String)`
    OpenUri { uri: String },
    /// Bring the player's UI to the front.
    ///
    /// Kotlin: `MediaControlEvent.Raise`
    Raise,
    /// Quit the player.
    ///
    /// Kotlin: `MediaControlEvent.Quit`
    Quit,
}

impl MediaControlEvent {
    /// A `SeekBy`'s offset (Kotlin's `event.offsetMs` after `is SeekBy`); 0 for the others.
    pub fn offset_ms(&self) -> i64 {
        if let MediaControlEvent::SeekBy { offset_ms } = self { *offset_ms } else { 0 }
    }

    /// A `SetPosition`'s position; 0 for the others.
    pub fn position_ms(&self) -> i64 {
        if let MediaControlEvent::SetPosition { position_ms } = self { *position_ms } else { 0 }
    }

    /// A `SetVolume`'s volume; 0 for the others.
    pub fn volume(&self) -> f64 {
        if let MediaControlEvent::SetVolume { volume } = self { *volume } else { 0.0 }
    }

    /// An `OpenUri`'s URI; empty for the others.
    pub fn uri(&self) -> String {
        if let MediaControlEvent::OpenUri { uri } = self { uri.clone() } else { String::new() }
    }
}

impl fmt::Display for MediaControlEvent {
    /// Kotlin's `toString`: `Play`, `SeekBy(offsetMs=-1500)`, …
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MediaControlEvent::SeekBy { offset_ms } => write!(f, "SeekBy(offsetMs={offset_ms})"),
            MediaControlEvent::SetPosition { position_ms } => write!(f, "SetPosition(positionMs={position_ms})"),
            MediaControlEvent::SetVolume { volume } => write!(f, "SetVolume(volume={volume:?})"),
            MediaControlEvent::OpenUri { uri } => write!(f, "OpenUri(uri={uri})"),
            other => fmt::Debug::fmt(other, f),
        }
    }
}

/// What plays, for the system's media center (Nucleus's `MediaMetadata`): each field optional. On Linux (MPRIS) a
/// local cover is a `file://` URI; Windows takes a bare path too.
///
/// Kotlin: `MediaMetadata`
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, kompoz_runtime::KotlinProperties)]
pub struct MediaMetadata {
    /// The track's title.
    pub title: Option<String>,
    /// The artist's name.
    pub artist: Option<String>,
    /// The album's name.
    pub album: Option<String>,
    /// Where the cover art is (a URL).
    pub cover_url: Option<String>,
    /// The track's duration in milliseconds.
    pub duration: Option<i64>,
}

/// Kotlin's constructor: `MediaMetadata(title = "Song", artist = "A", duration = 180_000L)`.
///
/// Kotlin: `MediaMetadata(title: String? = null, artist: String? = null, album: String? = null, coverUrl: String? = null, duration: Long? = null)`
#[kompoz_runtime::named(type)]
pub fn MediaMetadata(
    #[default(None)] title: Option<String>,
    #[default(None)] artist: Option<String>,
    #[default(None)] album: Option<String>,
    #[default(None)] cover_url: Option<String>,
    #[default(None)] duration: Option<i64>,
) -> MediaMetadata {
    MediaMetadata { title, artist, album, cover_url, duration }
}

/// Whether the player plays (Nucleus's `MediaPlaybackStatus`; its ordinal is what the backends are told).
///
/// Kotlin: `MediaPlaybackStatus`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum MediaPlaybackStatus {
    #[default]
    STOPPED,
    PAUSED,
    PLAYING,
}

impl MediaPlaybackStatus {
    /// Its entries, in order (Kotlin's `entries`).
    pub fn entries() -> Vec<MediaPlaybackStatus> {
        vec![MediaPlaybackStatus::STOPPED, MediaPlaybackStatus::PAUSED, MediaPlaybackStatus::PLAYING]
    }

    /// Its place in [`entries`](Self::entries) (Kotlin's `ordinal`).
    pub fn ordinal(self) -> i32 {
        self as i32
    }
}

impl fmt::Display for MediaPlaybackStatus {
    /// Kotlin's `toString` of an enum entry: its name.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Whether the player plays and where it stands (Nucleus's `MediaPlaybackState`; not the media engine's playback
/// of that name: this is what the media center is told).
///
/// Kotlin: `MediaPlaybackState`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, kompoz_runtime::KotlinProperties)]
pub struct MediaPlaybackState {
    pub status: MediaPlaybackStatus,
    /// Where it stands, in milliseconds; none when not known.
    pub position_ms: Option<i64>,
}

/// Kotlin's constructor: `MediaPlaybackState(MediaPlaybackStatus.PLAYING, 12_000L)`.
///
/// Kotlin: `MediaPlaybackState(status: MediaPlaybackStatus, positionMs: Long? = null)`
#[kompoz_runtime::named(type)]
pub fn MediaPlaybackState(
    status: MediaPlaybackStatus,
    #[default(None)] position_ms: Option<i64>,
) -> MediaPlaybackState {
    MediaPlaybackState { status, position_ms }
}
