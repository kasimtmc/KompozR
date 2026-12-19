//! What the KompozR libraries' platform backends (the media engines of kompoz-media, the media session's, the
//! WebView's engines …) need of the core platform beyond kompoz-platform-sys's plain FFI helpers: what the platform
//! knows of its windows and displays, and the hooks through which a library's backend takes part in what the core
//! draws. Public and documented, versioned with the rest of KompozR; the core names no library here — a library
//! reads and sets these, the platforms fill them in.
//!
//! - The display: [`display_peak`] (the peak luminance of the display the app's window is on, as the platform last
//!   read it), [`display_hdr`] (whether it shows HDR, and its HDR/SDR headroom, where the platform tells that
//!   instead: Android).
//! - The app's active media: [`active_media`] (what the core's own media controls — the desktop's picture-in-picture
//!   window's — show and drive), its provider set by the media session's library
//!   ([`set_active_media_provider`]: kompoz-media-session's latest open binding); none without one.

use std::rc::Rc;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};

/// The peak luminance of the display the app's window is on (cd/m²), as the platform last read it; none where it
/// shows SDR (or the platform can't tell). Native video layers tone map their frames to it.
pub fn display_peak() -> Option<f32> {
    let bits = DISPLAY_PEAK.load(Ordering::Relaxed);
    (bits != 0).then(|| f32::from_bits(bits))
}

/// Sets what [`display_peak`] says (the platform, as it reads its window's display).
pub fn set_display_peak(peak: Option<f32>) {
    DISPLAY_PEAK.store(peak.filter(|p| *p > 0.0).map_or(0, f32::to_bits), Ordering::Relaxed);
}

static DISPLAY_PEAK: AtomicU32 = AtomicU32::new(0);

/// Whether the display the app's window is on shows HDR and its HDR/SDR ratio (the headroom over SDR white: 1 in
/// SDR), as the platform read them last (Android's `Display.getHdrCapabilities`, `getHdrSdrRatio`); SDR and 1 before.
pub fn display_hdr() -> (bool, f32) {
    (DISPLAY_HDR.load(Ordering::Relaxed), f32::from_bits(DISPLAY_HEADROOM.load(Ordering::Relaxed)))
}

/// Sets what [`display_hdr`] says (the platform, as it reads its window's display; the headroom at least 1).
pub fn set_display_hdr(hdr: bool, headroom: f32) {
    DISPLAY_HDR.store(hdr, Ordering::Relaxed);
    DISPLAY_HEADROOM.store(headroom.max(1.0).to_bits(), Ordering::Relaxed);
}

static DISPLAY_HDR: AtomicBool = AtomicBool::new(false);
static DISPLAY_HEADROOM: AtomicU32 = AtomicU32::new(0x3f80_0000);

/// What the core's media controls show of the app's active media: whether it plays, has a previous and a next item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ActiveMediaState {
    /// Whether it plays (the play/pause button's icon).
    pub playing: bool,
    /// Whether it has a previous item.
    pub has_previous: bool,
    /// Whether it has a next item.
    pub has_next: bool,
}

/// A command the core's media controls send the app's active media.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCommand {
    /// The previous item.
    Previous,
    /// Play.
    Play,
    /// Pause.
    Pause,
    /// The next item.
    Next,
}

/// The app's active media as its provider gives it (on the UI thread): its state — read in a composition, what it
/// reads followed as it changes — and where its commands go.
#[derive(Clone)]
pub struct ActiveMedia {
    /// What it shows now.
    pub state: ActiveMediaState,
    /// Sends it a command.
    pub send: Rc<dyn Fn(MediaCommand)>,
}

impl std::fmt::Debug for ActiveMedia {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ActiveMedia").field("state", &self.state).finish_non_exhaustive()
    }
}

/// What gives the app's active media (a library's: kompoz-media-session's).
pub type ActiveMediaProvider = fn() -> Option<ActiveMedia>;

static ACTIVE_MEDIA: RwLock<Option<ActiveMediaProvider>> = RwLock::new(None);

/// Sets what gives the app's active media (none: no media session; the last set wins).
pub fn set_active_media_provider(provider: Option<ActiveMediaProvider>) {
    *ACTIVE_MEDIA.write().unwrap_or_else(|e| e.into_inner()) = provider;
}

/// The app's active media, if a provider is set and gives one (on the UI thread).
pub fn active_media() -> Option<ActiveMedia> {
    let provider = *ACTIVE_MEDIA.read().unwrap_or_else(|e| e.into_inner());
    provider.and_then(|provider| provider())
}
