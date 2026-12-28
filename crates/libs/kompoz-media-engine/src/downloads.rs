//! Offline playback (Nucleus's `MediaDownloads`): a media stored on the device — a file, or an adaptive stream
//! with every variant, rendition and segment it references — which a player opening the same URI then plays from
//! the device, network or not, until it's removed. Downloads survive the app's restart.
//!
//! Each platform's own ([`set_downloads_backend`], kompoz-platform's): Android's is Media3's `DownloadManager` (HLS,
//! DASH and Smooth Streaming with their modules), read through its own cache; the desktop's ([`crate::offline`]) a
//! downloader of KompozR's into the app's data directory, a stored stream served to the engine on loopback; the web's
//! Cache Storage, played by KompozR's player from there.
//!
//! Beside Nucleus's `download` and `remove`, a download can be paused and resumed ([`MediaDownloads::pause`],
//! [`MediaDownloads::resume`]): what it stored is kept, it goes on from there. One the app quit during is paused when
//! the app starts again.

#![allow(non_snake_case)]

use kompoz_coroutines::{MutableStateFlow, StateFlow};
use kompoz_runtime::KotlinProperties;
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock, RwLock};

/// Where a [`MediaDownload`] stands (Nucleus's `DownloadState`, and `PAUSED`).
///
/// Kotlin: `DownloadState`
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[allow(clippy::upper_case_acronyms)]
pub enum DownloadState {
    /// Waiting for its turn.
    QUEUED,
    /// Being fetched.
    DOWNLOADING,
    /// Stopped by [`MediaDownloads::pause`] (or by the app quitting): what was stored is kept,
    /// [`MediaDownloads::resume`] goes on from there.
    PAUSED,
    /// Stored whole: opening its URI plays it from the device, network or not.
    COMPLETED,
    /// Stopped on an error ([`MediaDownload::error`]); [`MediaDownloads::download`] tries again.
    FAILED,
}

/// Its name, as Kotlin's enums print themselves.
impl std::fmt::Display for DownloadState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Debug::fmt(self, f)
    }
}

/// One media kept for offline playback, identified by the URI it was downloaded from (Nucleus's `MediaDownload`).
///
/// Kotlin: `MediaDownload(uri: String, state: DownloadState, bytesDownloaded: Long = 0, totalBytes: Long = -1, error: String? = null)`
#[derive(Clone, Debug, PartialEq, Eq, Hash, KotlinProperties)]
pub struct MediaDownload {
    /// The URI downloaded, the one a player opens to play it.
    pub uri: String,
    /// Where the download stands.
    pub state: DownloadState,
    /// Bytes stored so far.
    pub bytes_downloaded: i64,
    /// The size to store, -1 while unknown (a stream's until it completes).
    pub total_bytes: i64,
    /// Why it failed, none otherwise.
    pub error: Option<String>,
}

impl MediaDownload {
    /// A download of `uri` in `state`, nothing stored yet.
    pub fn new(uri: impl Into<String>, state: DownloadState) -> MediaDownload {
        MediaDownload { uri: uri.into(), state, bytes_downloaded: 0, total_bytes: -1, error: None }
    }

    /// How much of it is stored, `0..1`; none while its size is unknown.
    pub fn progress(&self) -> Option<f32> {
        (self.total_bytes > 0).then(|| (self.bytes_downloaded as f64 / self.total_bytes as f64).clamp(0.0, 1.0) as f32)
    }
}

/// A download (Kotlin's constructor).
#[kompoz_runtime::named(type)]
pub fn MediaDownload(
    uri: impl Into<String>,
    state: DownloadState,
    #[default(0)] bytes_downloaded: i64,
    #[default(-1)] total_bytes: i64,
    #[default(None)] error: Option<String>,
) -> MediaDownload {
    MediaDownload { uri: uri.into(), state, bytes_downloaded, total_bytes, error }
}

/// A platform's downloads: what [`MediaDownloads`] calls.
pub trait DownloadsBackend: Send + Sync {
    /// Every download, in progress or stored. (The backend sets it from any thread.)
    fn downloads(&self) -> StateFlow<Vec<MediaDownload>>;
    /// Starts downloading `uri` with `headers` on its requests; returns at once. Nothing when it is already stored,
    /// queued or running; a failed or paused download goes on (a failed one from where it stopped, when it can).
    fn download(&self, uri: &str, headers: &BTreeMap<String, String>);
    /// Stops `uri`'s download, keeping what it stored.
    fn pause(&self, uri: &str);
    /// Goes on with a paused (or failed) download.
    fn resume(&self, uri: &str);
    /// Stops `uri`'s download if it runs, and deletes what was stored: from its return, out of the list and never
    /// played from the device.
    fn remove(&self, uri: &str);
    /// What a desktop engine opens instead of `uri` when it is stored: a file's path, or a loopback URL serving a
    /// stored stream. (Android's and the web's engines read their stored copies themselves: none.)
    fn stored_uri(&self, uri: &str) -> Option<String> {
        let _ = uri;
        None
    }
}

static BACKEND: RwLock<Option<Arc<dyn DownloadsBackend>>> = RwLock::new(None);

/// Sets the platform's downloads (as it starts; a test's own).
pub fn set_downloads_backend(backend: Option<Arc<dyn DownloadsBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

fn backend() -> Option<Arc<dyn DownloadsBackend>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The list shown while there is no backend (headless, a platform without downloads): empty.
fn empty() -> StateFlow<Vec<MediaDownload>> {
    static EMPTY: OnceLock<MutableStateFlow<Vec<MediaDownload>>> = OnceLock::new();
    EMPTY.get_or_init(|| MutableStateFlow::new(Vec::new())).as_state_flow()
}

/// Offline playback (Nucleus's `MediaDownloads` object): [`download`](Self::download) stores a media on the device,
/// and from then on a player opening the same URI plays the stored copy, network or not, until
/// [`remove`](Self::remove). Downloads survive the app's restart.
///
/// ```ignore
/// MediaDownloads::download("https://example.org/show/master.m3u8", []);
/// let downloads = MediaDownloads::downloads().collect_as_state(); // progress, in a composition
/// // later, offline: the same URI plays the stored copy
/// playback.open_uri("https://example.org/show/master.m3u8");
/// ```
///
/// Android: Media3's `DownloadManager` (HLS, DASH and Smooth Streaming too, with their Gradle modules), read through
/// its own cache. Desktop: a downloader of KompozR's into the app's data directory (`KOMPOZ_MEDIA_DOWNLOADS_DIR`
/// overrides it), a stored stream served to the engine on loopback. Web: Cache Storage, played by KompozR's player
/// from there. Live streams can't be stored.
///
/// Kotlin: `MediaDownloads`
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MediaDownloads;

impl MediaDownloads {
    /// Every download, in progress or stored, with its progress.
    ///
    /// Kotlin: `downloads`
    pub fn downloads() -> StateFlow<Vec<MediaDownload>> {
        backend().map_or_else(empty, |b| b.downloads())
    }

    /// Starts downloading `uri` with `headers` on its requests (its playlists and segments too); returns at once.
    /// Does nothing when it is already stored or in progress; a failed download starts over.
    ///
    /// Kotlin: `download(uri: String, headers: Map<String, String> = emptyMap())`
    pub fn download(uri: impl Into<String>, headers: impl IntoIterator<Item = (String, String)>) {
        let uri = uri.into();
        let headers: BTreeMap<String, String> = headers.into_iter().collect();
        match backend() {
            Some(b) => b.download(&uri, &headers),
            None => crate::TaggedLogger::new("MediaDownloads").w(|| format!("no downloads on this platform: {uri}")),
        }
    }

    /// Stops `uri`'s download, keeping what it stored, until [`resume`](Self::resume).
    ///
    /// Kotlin: `pause(uri: String)`
    pub fn pause(uri: impl Into<String>) {
        if let Some(b) = backend() {
            b.pause(&uri.into());
        }
    }

    /// Goes on with `uri`'s paused (or failed) download from where it stopped.
    ///
    /// Kotlin: `resume(uri: String)`
    pub fn resume(uri: impl Into<String>) {
        if let Some(b) = backend() {
            b.resume(&uri.into());
        }
    }

    /// Stops `uri`'s download if it runs, and deletes what was stored. From its return (on the main thread) the
    /// download is out of the list and a player opened plays nothing stored of it, though its files may still be
    /// being deleted (Android's Media3 removes them on a thread of its own).
    ///
    /// Kotlin: `remove(uri: String)`
    pub fn remove(uri: impl Into<String>) {
        if let Some(b) = backend() {
            b.remove(&uri.into());
        }
    }

    /// The download of `uri`, if there is one.
    ///
    /// Kotlin: `downloadOf(uri: String)`
    pub fn download_of(uri: &str) -> Option<MediaDownload> {
        MediaDownloads::downloads().value().into_iter().find(|d| d.uri == uri)
    }

    /// Whether `uri` is stored whole.
    ///
    /// Kotlin: `isStored(uri: String)`
    pub fn is_stored(uri: &str) -> bool {
        MediaDownloads::download_of(uri).is_some_and(|d| d.state == DownloadState::COMPLETED)
    }
}

/// A stable id of `uri` (FNV-1a, 64 bits, in hex): where its download is stored (the desktop's directory, the web's
/// Cache Storage keys).
pub fn id_of(uri: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in uri.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// What an engine opens for `uri`: its stored copy's path or loopback URL when it is stored (the desktop's), else
/// `uri` itself.
pub fn playable_uri(uri: &str) -> String {
    backend().and_then(|b| b.stored_uri(uri)).unwrap_or_else(|| uri.to_string())
}

/// Whether `uri` is stored, by the backend's own record (what an engine asks before reading a stored copy).
pub fn stored_uri(uri: &str) -> Option<String> {
    backend().and_then(|b| b.stored_uri(uri))
}
