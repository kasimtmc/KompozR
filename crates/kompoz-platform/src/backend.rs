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
//! - The web's page ([`web`]): the page's records of a library's kind handed to it, a turn at each of the loop's
//!   turns, and what of the page's files and storage a backend reads.
//! - The app's entry ([`set_entry_hook`]): what runs instead of the app as it starts, where a library says so
//!   (kompoz-preview's: `KOMPOZ_PREVIEW`, `KOMPOZ_PREVIEW_LIST`, `KOMPOZ_PREVIEW_RENDER`).
//! - Windows' helper window ([`windows`], on Windows): the platform's hidden window, where a library's callbacks
//!   are sent and the system's broadcasts come, and the libraries' hooks on its messages (stage 20: the storage
//!   volumes' device changes, a tray icon's callbacks).
//! - The hosts' lifecycle ([`on_lifecycle_changed`], kompoz-ui's): a library hears each host's lifecycle move, with
//!   the host's dispatcher (stage 20: kompoz-haptics stops a hidden app's player).
//! - A desktop's run-time permissions ([`set_permission_provider`], kompoz-ui's): a permission the platform asks for
//!   itself decided by a library's [`PermissionProvider`] (stage 20: the CAMERA permission, kompoz-camera's;
//!   POST_NOTIFICATIONS, kompoz-notifications'); on
//!   Android the run-time permissions are the core's own, read and asked by a library through
//!   [`permissions_backend`].
//! - macOS's Notification Center ([`macos`], on macOS; stage 20 WP4b): the app's notifications shown by
//!   kompoz-notifications through the platform's center, whose one delegate the core's tray icons' notifications share.
//! - On Android the libraries' Kotlin reaches the app through `dev.kompozr.KompozRuntime` only: its
//!   `applicationContext` and (stage 20) `activity`, the app's activity while there is one, and (WP4b)
//!   `addOpenedHandler`, where a library hears the intents that open the app (kompoz-notifications: one of its
//!   notifications clicked).

#[cfg(feature = "platform")]
pub use kompoz_ui::host::{LifecycleHook, on_lifecycle_changed};
#[cfg(feature = "platform")]
pub use kompoz_ui::permissions::{
    PermissionProvider, permission_provider, permissions_backend, set_permission_provider,
};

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

/// What the app's entry runs instead of the app, given the app's configuration: none, the app as usual; else the
/// configuration and content to run in its place (a preview's window), or the program's end at once with its exit
/// code (the previews listed or drawn). Called on the UI thread by [`App::run_content`](crate::app::App::run_content)
/// (every `App::run…`) after the libraries' register hooks ran and before any platform starts.
#[cfg(feature = "platform")]
pub type EntryHook = fn(
    &crate::app::AppConfig,
) -> Option<Result<(crate::app::AppConfig, crate::app::AppContent), std::process::ExitCode>>;

#[cfg(feature = "platform")]
static ENTRY_HOOK: RwLock<Option<EntryHook>> = RwLock::new(None);

/// Sets what the app's entry runs instead of the app ([`EntryHook`]; a library's, from its register hook:
/// kompoz-preview's previews; none: the app as usual; the last set wins). Without one, `KOMPOZ_PREVIEW…` set says
/// in the log that previews need kompoz-preview linked, and the app runs.
#[cfg(feature = "platform")]
pub fn set_entry_hook(hook: Option<EntryHook>) {
    *ENTRY_HOOK.write().unwrap_or_else(|e| e.into_inner()) = hook;
}

/// What the app's entry runs instead (the hook set; none without one).
#[cfg(feature = "platform")]
pub(crate) fn entry_hook() -> Option<EntryHook> {
    *ENTRY_HOOK.read().unwrap_or_else(|e| e.into_inner())
}

/// The web platform's hooks for a KompozR library's backend: what the page tells it, a turn of its own at each of the
/// loop's turns, the page's files. A library's JavaScript (its module, a part of the page's glue: `media.js` of
/// kompoz-media's, …) sends records of its own kinds (`record("media", …)`: a line of tab-separated fields, as the
/// platform's own), which the loop hands to the handler registered for that kind, on the UI thread, a frame then
/// looked at.
pub mod web {
    /// Where FileKit's picked files are named (`content://kompoz/picked/<n>/<name>`): what a backend opening a URI
    /// reads through [`picked_bytes`] (FileKit sets what reads them: [`set_picked_files`]).
    pub const PICKED: &str = "content://kompoz/picked/";

    /// A record's field as the page writes it decoded: `%XX` escapes (of `%`, tabs and line ends) undone.
    pub fn decoded(s: &str) -> String {
        let bytes = s.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%'
                && let Some(b) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())
            {
                out.push(b);
                i += 3;
                continue;
            }
            out.push(bytes[i]);
            i += 1;
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// What handles the page's records of a kind: their fields after the kind, decoded.
    pub type RecordHandler = fn(&[String]);

    /// What a library does at each of the loop's turns (before its frames): whether it wants an animation frame
    /// (a video playing).
    pub type TurnHook = fn() -> bool;

    static RECORDS: std::sync::RwLock<Vec<(&'static str, RecordHandler)>> = std::sync::RwLock::new(Vec::new());
    static TURNS: std::sync::RwLock<Vec<TurnHook>> = std::sync::RwLock::new(Vec::new());

    /// The page's records of `kind` handed to `handler` from now on (a library's start hook; again for a kind: the
    /// latest handler).
    pub fn on_record(kind: &'static str, handler: RecordHandler) {
        let mut records = RECORDS.write().unwrap_or_else(|e| e.into_inner());
        records.retain(|(k, _)| *k != kind);
        records.push((kind, handler));
    }

    /// `hook` run at each of the loop's turns from now on.
    pub fn on_turn(hook: TurnHook) {
        TURNS.write().unwrap_or_else(|e| e.into_inner()).push(hook);
    }

    /// A record of `kind` to its handler (the platform's loop); whether one took it.
    pub fn record(kind: &str, fields: &[String]) -> bool {
        let handler = RECORDS.read().unwrap_or_else(|e| e.into_inner()).iter().find(|(k, _)| *k == kind).map(|r| r.1);
        handler.inspect(|h| h(fields)).is_some()
    }

    /// The libraries' turns (the platform's loop): whether one wants an animation frame.
    pub fn turn() -> bool {
        let hooks = TURNS.read().unwrap_or_else(|e| e.into_inner()).clone();
        hooks.into_iter().fold(false, |wants, hook| hook() | wants)
    }

    /// What reads a picked file's bytes by its URI ([`PICKED`]'s): FileKit's store of what the page's pickers gave.
    pub type PickedFiles = fn(&str) -> Option<std::sync::Arc<[u8]>>;

    static PICKED_FILES: std::sync::RwLock<Option<PickedFiles>> = std::sync::RwLock::new(None);

    /// Sets what [`picked_bytes`] reads (kompoz-filekit's start hook; none: no picked files).
    pub fn set_picked_files(files: Option<PickedFiles>) {
        *PICKED_FILES.write().unwrap_or_else(|e| e.into_inner()) = files;
    }

    /// A file FileKit picked, by its URI ([`PICKED`]'s), while the app keeps it (none without FileKit).
    pub fn picked_bytes(uri: &str) -> Option<std::sync::Arc<[u8]>> {
        let files = *PICKED_FILES.read().unwrap_or_else(|e| e.into_inner());
        files.and_then(|files| files(uri))
    }

    /// A file handed to the page (a test runner's, or a download under its name: the app's file written where the
    /// browser saves).
    #[cfg(all(target_family = "wasm", target_os = "unknown", feature = "platform"))]
    pub fn save_file(name: &str, bytes: &[u8]) {
        crate::web::sys_file_save(name, bytes)
    }

    /// A transfer of the page's (a handle of the glue's: a paste's, a drop's, what a library's picker gave): its items,
    /// a line each (`kind\tmime\tname`).
    #[cfg(all(target_family = "wasm", target_os = "unknown", feature = "platform"))]
    pub fn transfer_items(transfer: u32) -> String {
        crate::web::sys_transfer_items(transfer)
    }

    /// Item `item` of a transfer of the page's: its bytes (a string's as UTF-8, a file's as they are).
    #[cfg(all(target_family = "wasm", target_os = "unknown", feature = "platform"))]
    pub fn transfer_data(transfer: u32, item: u32) -> Option<Vec<u8>> {
        crate::web::sys_transfer_data(transfer, item)
    }

    /// One of the app's files (an embedded asset, or one it wrote: the page's storage), by its path.
    #[cfg(all(target_family = "wasm", target_os = "unknown", feature = "platform"))]
    pub fn read_file(path: &str) -> Option<Vec<u8>> {
        crate::web::files::read(path)
    }

    /// The page's storage (localStorage, as the platform keeps the app's state): `key`'s bytes.
    #[cfg(all(target_family = "wasm", target_os = "unknown", feature = "platform"))]
    pub fn storage_get(key: &str) -> Option<Vec<u8>> {
        crate::web::sys_storage_get(key)
    }

    /// The page's storage: `key`'s bytes set.
    #[cfg(all(target_family = "wasm", target_os = "unknown", feature = "platform"))]
    pub fn storage_set(key: &str, data: &[u8]) {
        crate::web::sys_storage_set(key, data)
    }

    /// An animation frame asked for (a library's work done outside the loop's turn that changed what shows).
    #[cfg(all(target_family = "wasm", target_os = "unknown", feature = "platform"))]
    pub fn request_frame() {
        crate::web::sys_request_frame()
    }
}

/// (stage 20 WP4) The Windows platform's hidden helper window, for a KompozR library's backend: its handle while the
/// platform runs (`helper_window`: where a library's callbacks are sent — a tray icon's), and the hooks on its
/// messages (`on_message`: what a library hears there — its own callbacks, the system's broadcasts such as
/// `WM_DEVICECHANGE`). kompoz-platform-sys's (`kompoz_platform_sys::windows::helper`), so that a library reaches it
/// without depending on the core platform; the Windows platform fills it in.
#[cfg(all(windows, feature = "platform"))]
pub use kompoz_platform_sys::windows::helper as windows;

/// (stage 20 WP4b) The macOS platform's Notification Center, for kompoz-notifications' backend: UserNotifications'
/// center has one delegate for the process, which the core's tray icons' notifications (Compose Desktop's
/// `TrayState.sendNotification`) use too, so the center stays the platform's and the library shows the app's
/// notifications through it ([`notify_app`](macos::notify_app), [`cancel_app`](macos::cancel_app), their
/// permission), a button pressed or one clicked told to the handler it sets
/// ([`set_app_action_handler`](macos::set_app_action_handler)).
#[cfg(all(feature = "platform", target_os = "macos"))]
pub mod macos {
    pub use crate::macos::notifications::{
        app_notifications_enabled, cancel_app, notify_app, request_app_permission, set_app_action_handler,
    };
}
