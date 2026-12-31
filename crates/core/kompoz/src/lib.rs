//! KompozR — a cross-platform application framework for Rust with Jetpack Compose's runtime, Material 3, navigation,
//! lifecycle and tooling — under one name: its crates as modules (`kompoz::runtime`, `kompoz::ui`, …), a [`prelude`]
//! for what an app writes with, and Kotlin's syntax: [`kompoz!`] (Kotlin declarations in a Rust source) and
//! [`kompoz_file!`] (a `.kr` file's).
//!
//! ```ignore
//! use kompoz::prelude::*;
//!
//! kompoz! {
//!     @Kompozable
//!     fun Greeting() {}
//! }
//!
//! fn main() -> std::process::ExitCode {
//!     App::new("Hello").run(Greeting)
//! }
//! ```
//!
//! What `#[kompozable]` and the Kotlin syntax generate names the crates through this one when a crate depends on it
//! (`::kompoz::runtime::…`), so it is the only dependency an app needs. `kompoz::test` (the headless test rule) is
//! behind the `test` feature, for a crate's tests.
//!
//! The Kotlin syntax translates Kotlin as Compose apps write it: composables, classes (data, enum, sealed, open and
//! abstract, inner, generic), interfaces and objects, companions, extension functions and properties, delegates,
//! overloads, operators, exceptions, suspending functions, jumps out of lambdas (what differs from Kotlin, and why:
//! kompoz-kotlin's `codegen` docs). The declarations of a crate's other `kompoz!` blocks and `.kr` files are seen as
//! a package's are. Exceptions and jumps out of lambdas unwind: keep `panic = "unwind"` (Rust's default). For the
//! editor: `kompoz-lsp`, the language server (VS Code and CLion/RustRover plugins under `editors/`, Kate through
//! `kompoz-lsp --kate`).

// (the macros name this crate `::kompoz` in it too)
extern crate self as kompoz;

// (stage 20 WP-IDX) The markers of the libraries the features gate, which the Kotlin syntax's output calls; the
// prelude's placeholders of the names of libraries whose feature is off (as generated: rustfmt leaves it)
#[rustfmt::skip]
mod libraries;
#[doc(hidden)]
pub use libraries::__unavailable;

pub use kompoz_animation as animation;
#[cfg(feature = "resources")]
pub use kompoz_animation_graphics as animation_graphics;
pub use kompoz_coroutines as coroutines;
pub use kompoz_foundation as foundation;
pub use kompoz_gpu as gpu;
pub use kompoz_graphics as graphics;
// (stage 13: androidx.lifecycle)
pub use kompoz_lifecycle as lifecycle;
// (stage 16 C1: mikepenz's multiplatform-markdown-renderer and its CommonMark/GFM parser; Compose Rich Editor)
#[cfg(feature = "markdown")]
pub use kompoz_markdown as markdown;
#[cfg(feature = "icons")]
pub use kompoz_material_icons_core as material_icons_core;
#[cfg(feature = "richtext")]
pub use kompoz_richtext as richtext;
// (stage 16 C1: dokar3's ChipTextField and compose-sonner, eygraber's compose-placeholder, valentinilk's
// compose-shimmer, Compose Unstyled)
#[cfg(feature = "chiptextfield")]
pub use kompoz_chiptextfield as chiptextfield;
#[cfg(feature = "placeholder")]
pub use kompoz_placeholder as placeholder;
#[cfg(feature = "shimmer")]
pub use kompoz_shimmer as shimmer;
#[cfg(feature = "sonner")]
pub use kompoz_sonner as sonner;
#[cfg(feature = "unstyled")]
pub use kompoz_unstyled as unstyled;
// (stage 16 C2: Calvin-LL's Reorderable, Compose Multiplatform's SplitPane, JetBrains Jewel's LazyTree,
// compose-data-table)
#[cfg(feature = "datatable")]
pub use kompoz_datatable as datatable;
// Charts (Vico's, com.patrykandpatrick.vico; its Fill and Insets are VicoFill and VicoInsets in the prelude)
#[cfg(feature = "jewel")]
pub use kompoz_jewel as jewel;
#[cfg(feature = "reorderable")]
pub use kompoz_reorderable as reorderable;
#[cfg(feature = "splitpane")]
pub use kompoz_splitpane as splitpane;
#[cfg(feature = "vico")]
pub use kompoz_vico as vico;
// (stage 16 C2: saket's telephoto (zoomable), compose-ratingbar, KotStep, compose-fluent-ui's BreadcrumbBar,
// skydoves' colorpicker-compose)
#[cfg(feature = "colorpicker")]
pub use kompoz_colorpicker as colorpicker;
#[cfg(feature = "fluent")]
pub use kompoz_fluent as fluent;
#[cfg(feature = "kotstep")]
pub use kompoz_kotstep as kotstep;
#[cfg(feature = "ratingbar")]
pub use kompoz_ratingbar as ratingbar;
#[cfg(feature = "zoomable")]
pub use kompoz_zoomable as zoomable;
// (stage 19: alexzhirkevich's qrose: QR code painters; QrScanner)
#[cfg(feature = "qr")]
pub use kompoz_qr as qr;
// (stage 19 WP-N: smooth scaling, KompozR's own)
#[cfg(feature = "scaling")]
pub use kompoz_scaling as scaling;
// (stage 19: KompozR's own motion components: animated indicators, slider thumbs, marked tracks)
#[cfg(feature = "motion")]
pub use kompoz_motion as motion;
// (WP4b: icons)
#[cfg(any(
    feature = "icons-filled",
    feature = "icons-outlined",
    feature = "icons-rounded",
    feature = "icons-sharp",
    feature = "icons-twotone"
))]
pub use kompoz_material_icons_extended as material_icons_extended;
#[cfg(feature = "material-ripple")]
pub use kompoz_material_ripple as material_ripple;
#[cfg(feature = "material3")]
pub use kompoz_material3 as material3;
// (stage 16 M3: material3 1.6's own ripple node, androidx.compose.material3.ripple)
#[cfg(feature = "material3")]
pub use kompoz_material3_ripple as material3_ripple;
// (WP8: adaptive)
#[cfg(feature = "material3-adaptive")]
pub use kompoz_material3_adaptive as material3_adaptive;
#[cfg(feature = "material3-adaptive")]
pub use kompoz_material3_adaptive_navigation_suite as material3_adaptive_navigation_suite;
// (stage 13: androidx.navigation and Navigation 3)
#[cfg(feature = "navigation")]
pub use kompoz_navigation as navigation;
// (stage 13 WP4: Navigation 3 — androidx.navigation3.runtime, .scene, .ui and lifecycle-viewmodel-navigation3)
#[cfg(feature = "navigation3")]
pub use kompoz_navigation3 as navigation3;
// (stage 13: androidx.navigationevent and androidx.navigationevent.compose)
pub use kompoz_navigationevent as navigationevent;
pub use kompoz_platform as platform;
// (stage 15 A0: an app's entry on Android, JNI_OnLoad for its library: `kompoz::android_app!(App::new(…), Content)`)
pub use kompoz_platform::android_app;
// (stage 13 WP-R: Compose Multiplatform's resources; Coil's AsyncImage)
#[cfg(feature = "coil")]
pub use kompoz_coil as coil;
#[cfg(feature = "resources")]
pub use kompoz_resources as resources;
pub use kompoz_runtime as runtime;
/// Kotlin's standard library as the Kotlin syntax needs it (`kompoz_runtime::kt`).
pub use kompoz_runtime::kt;
#[cfg(feature = "test")]
pub use kompoz_test as test;
pub use kompoz_text as text;
/// KompozR's UI core (kompoz-ui), and at their old paths the system services that left it for KompozR libraries of
/// their own (stage 20 WP4: `kompoz::ui::secret_store` is kompoz-secrets, …).
pub mod ui {
    /// (stage 20 WP4) The authentication prompt: the KompozR library kompoz-authentication
    /// ([`crate::authentication`]).
    #[cfg(feature = "authentication")]
    pub use kompoz_authentication as authentication;
    /// (stage 20 WP4) The cameras: the KompozR library kompoz-camera ([`crate::camera`]).
    #[cfg(feature = "camera")]
    pub use kompoz_camera as camera;
    /// (stage 20 WP3) The system's file dialogs: the KompozR library kompoz-filekit's ([`crate::filekit`]).
    #[cfg(feature = "filekit")]
    pub use kompoz_filekit::file_dialog;
    /// (stage 20 WP4) Folders watched: the KompozR library kompoz-folder-watch ([`crate::folder_watch`]).
    #[cfg(feature = "folder-watch")]
    pub use kompoz_folder_watch as folder_watch;
    /// (stage 20 WP4) The haptics engine: the KompozR library kompoz-haptics ([`crate::haptics`]).
    #[cfg(feature = "haptics")]
    pub use kompoz_haptics as haptics;
    /// (stage 20 WP4b) The app's notifications and long jobs: the KompozR library kompoz-notifications
    /// ([`crate::notifications`]; WP4c: the data a notification carries too).
    #[cfg(feature = "notifications")]
    pub use kompoz_notifications as notifications;
    /// (stage 20 WP4) The system's secret store: the KompozR library kompoz-secrets ([`crate::secrets`]).
    #[cfg(feature = "secrets")]
    pub use kompoz_secrets as secret_store;
    /// (stage 20 WP4) The storage volumes: the KompozR library kompoz-storage-volumes ([`crate::storage_volumes`]).
    #[cfg(feature = "storage-volumes")]
    pub use kompoz_storage_volumes as storage_volumes;
    pub use kompoz_ui::*;
    /// kompoz-ui's windows (`kompoz::ui::window`), and at their old paths (stage 20 WP4c) the tray icons — the KompozR
    /// library kompoz-tray ([`crate::tray`]) — and the data a notification carries (kompoz-notifications').
    pub mod window {
        #[cfg(feature = "notifications")]
        pub use kompoz_notifications::{Notification, NotificationType, remember_notification};
        /// (stage 20 WP4c) The KompozR library kompoz-tray ([`crate::tray`]).
        #[cfg(feature = "tray")]
        pub use kompoz_tray as tray;
        #[cfg(feature = "tray")]
        pub use kompoz_tray::{
            NoTrayAction, Tray, TrayAction, TrayRequest, TrayState, is_tray_supported, remember_tray_state,
        };
        pub use kompoz_ui::window::*;
    }
}
// (stage 16: KevinnZou's compose-webview-multiplatform: WebView, its state and navigator, the JS bridge, cookies)
#[cfg(feature = "webview")]
pub use kompoz_webview as webview;
// (stage 16: vinceglb's FileKit: the system's file dialogs, PlatformFile)
#[cfg(feature = "filekit")]
pub use kompoz_filekit as filekit;
// (stage 20: files' MIME types — Android's MimeTypeMap, URLConnection's guesses by name and by bytes —, a file type's
// Material icon, a huge text or code file viewed, PDF pages rendered)
#[cfg(feature = "file-icons")]
pub use kompoz_file_icons as file_icons;
#[cfg(feature = "mime")]
pub use kompoz_mime as mime;
#[cfg(feature = "pdf")]
pub use kompoz_pdf as pdf;
#[cfg(feature = "textviewer")]
pub use kompoz_textviewer as textviewer;
// (stage 20: a music file's tags read and written — FLAC, MP3, MP4, Ogg Vorbis and Opus, WAV, AIFF)
#[cfg(feature = "audio-tags")]
pub use kompoz_audio_tags as audio_tags;
// (stage 20: the spectrum of the sound a player plays — bands, level, beats, FFT, waveform — frame by frame)
#[cfg(feature = "audio-spectrum")]
pub use kompoz_audio_spectrum as audio_spectrum;
// (stage 20: hyphenation patterns, what Hyphens.Auto hyphenates with where the platform has none)
#[cfg(feature = "hyphenation-patterns")]
pub use kompoz_hyphenation_patterns as hyphenation_patterns;
// (stage 17: Nucleus's media-engine — playback without UI, the engine contract — and media-player — the video player)
#[cfg(feature = "media")]
pub use kompoz_media_engine as media_engine;
#[cfg(feature = "media")]
pub use kompoz_media_player as media_player;
// (stage 20, the media-codecs unit: the codecs' contract — the codec libraries a program has, one added explicitly —
// and the engine's own decoders, each codec family a codec library its feature adds)
#[cfg(feature = "media")]
pub use kompoz_media_codec as media_codec;
#[cfg(feature = "media-codecs-av1")]
pub use kompoz_media_codec_av1 as media_codec_av1;
#[cfg(feature = "media-codecs-flac")]
pub use kompoz_media_codec_flac as media_codec_flac;
#[cfg(feature = "media-codecs-mp3")]
pub use kompoz_media_codec_mp3 as media_codec_mp3;
// (stage 21: ALAC, WavPack, Monkey's Audio, DSD)
#[cfg(feature = "media-codecs-alac")]
pub use kompoz_media_codec_alac as media_codec_alac;
#[cfg(feature = "media-codecs-ape")]
pub use kompoz_media_codec_ape as media_codec_ape;
#[cfg(feature = "media-codecs-dsd")]
pub use kompoz_media_codec_dsd as media_codec_dsd;
#[cfg(feature = "media-codecs-opus")]
pub use kompoz_media_codec_opus as media_codec_opus;
#[cfg(feature = "media-codecs-theora")]
pub use kompoz_media_codec_theora as media_codec_theora;
#[cfg(feature = "media-codecs-vorbis")]
pub use kompoz_media_codec_vorbis as media_codec_vorbis;
#[cfg(feature = "media-codecs-vpx")]
pub use kompoz_media_codec_vpx as media_codec_vpx;
#[cfg(feature = "media-codecs-wavpack")]
pub use kompoz_media_codec_wavpack as media_codec_wavpack;
// (stage 18: Media3's Transformer — editing and exporting video to MP4 — and its effects, a player's too)
#[cfg(feature = "media")]
pub use kompoz_media_effect as media_effect;
#[cfg(feature = "media")]
pub use kompoz_media_transformer as media_transformer;
// (stage 19: mpv in the window — libmpv loaded at run time, its render API or its own window — as an alternative to
// KompozR's own media engine)
#[cfg(feature = "mpv")]
pub use kompoz_mpv as mpv;
// (stage 17 V6b: Nucleus's media-control — the desktop's media center: MPRIS, SMTC, Now Playing —, media-session — a
// playback shown in the system's media controls — and audio-player)
#[cfg(feature = "media")]
pub use kompoz_audio_player as audio_player;
#[cfg(feature = "media-control")]
pub use kompoz_media_control as media_control;
#[cfg(feature = "media-control")]
pub use kompoz_media_session as media_session;
// (stage 17 V6a: Nucleus's streaming modules — HLS, MPEG-DASH, Smooth Streaming: their manifests read, stored for
// offline playback; the platforms register them with the media engine)
#[cfg(feature = "media-streaming")]
pub use kompoz_media_dash as media_dash;
#[cfg(feature = "media-streaming")]
pub use kompoz_media_hls as media_hls;
#[cfg(feature = "media-streaming")]
pub use kompoz_media_smoothstreaming as media_smoothstreaming;
// (stage 20 U4: decoded video frames and their drawing on the GPU, out of the core)
#[cfg(feature = "video")]
pub use kompoz_video as video;
// (stage 20 WP2: the platforms' media engines, out of the core)
#[cfg(feature = "media")]
pub use kompoz_media as media;
// (stage 20: Media3's ExoPlayer, Android's engine where the app adds it, out of kompoz-media)
#[cfg(feature = "media-exoplayer")]
pub use kompoz_media_exoplayer as media_exoplayer;
// (stage 20 WP4: the system services, each a KompozR library carrying its platforms' backends: the secret store)
#[cfg(feature = "secrets")]
pub use kompoz_secrets as secrets;
// (the app's settings and data kept in files: Jetpack DataStore)
#[cfg(feature = "datastore")]
pub use kompoz_datastore as datastore;
// (JSON: kotlinx.serialization.json's elements)
#[cfg(feature = "json")]
pub use kompoz_json as json;
/// (stage 20 K1) What the Kotlin syntax's enum classes and `@Serializable` sealed classes derive for the typed JSON:
/// kompoz-json's `Serializable` with the `json` feature, nothing without it.
#[cfg(feature = "json")]
#[doc(hidden)]
pub use kompoz_json::Serializable as __KotlinSerializable;
#[cfg(not(feature = "json"))]
#[doc(hidden)]
pub use kompoz_macros::NoSerializable as __KotlinSerializable;
/// (stage 20) What the Kotlin syntax writes of a `@Serializable` class for the typed JSON (its `Serializable`, the
/// hidden class of what kotlinx writes): the items given with the `json` feature, nothing without it.
#[cfg(feature = "json")]
#[doc(hidden)]
#[macro_export]
macro_rules! __kotlin_json {
    ($($item:item)*) => {
        $($item)*
    };
}
#[cfg(not(feature = "json"))]
#[doc(hidden)]
#[macro_export]
macro_rules! __kotlin_json {
    ($($item:item)*) => {};
}
#[cfg(not(feature = "navigation"))]
#[doc(hidden)]
pub use kompoz_macros::{NoRoute as __KotlinRoute, NoRoute as __KotlinRouteValue};
/// (stage 20 K1) What the Kotlin syntax's `@Serializable` class derives for a typed route: kompoz-navigation's `Route`
/// and `RouteValue` with the `navigation` feature, nothing without it.
#[cfg(feature = "navigation")]
#[doc(hidden)]
pub use kompoz_macros::{Route as __KotlinRoute, RouteValue as __KotlinRouteValue};
// (HTTP: Ktor's client; `kompoz::http::prelude::*` its names)
#[cfg(feature = "http")]
pub use kompoz_http as http;
// (the app updating itself from its GitHub releases; `kompoz::updater::prelude::*` its names)
#[cfg(feature = "updater")]
pub use kompoz_updater as updater;
// (folders watched)
#[cfg(feature = "folder-watch")]
pub use kompoz_folder_watch as folder_watch;
// (stage 21: archives listed, unpacked and made; each format its own `archive-*` feature)
#[cfg(feature = "archive")]
pub use kompoz_archive as archive;
// (the storage volumes)
#[cfg(feature = "storage-volumes")]
pub use kompoz_storage_volumes as storage_volumes;
// (stage 21: "open with")
#[cfg(feature = "open-with")]
pub use kompoz_open_with as open_with;
// (stage 21: sharing)
#[cfg(feature = "share")]
pub use kompoz_share as share;
// (stage 21: the trash)
#[cfg(feature = "trash")]
pub use kompoz_trash as trash;
// (stage 21: the desktop's icon theme)
#[cfg(feature = "icon-theme")]
pub use kompoz_icon_theme as icon_theme;
// (stage 21: the shared thumbnail cache)
#[cfg(feature = "thumbnails")]
pub use kompoz_thumbnails as thumbnails;
// (stage 21: a helper of the app's run as root through polkit)
#[cfg(feature = "privileged")]
pub use kompoz_privileged as privileged;
// (stage 21: an APK installed through Android's PackageInstaller session)
#[cfg(feature = "installer")]
pub use kompoz_installer as installer;
// (stage 21: an APK's details read on Android; with `installer` too, `install_apk` installs it)
#[cfg(feature = "apk")]
pub use kompoz_apk as apk;
// (stage 21: the app answering other apps' GET_CONTENT and OPEN_DOCUMENT requests on Android)
#[cfg(feature = "content-picker")]
pub use kompoz_content_picker as content_picker;
// (stage 21: a shortcut to one of the app's places pinned on the home screen or the desktop)
#[cfg(feature = "shortcuts")]
pub use kompoz_shortcuts as shortcuts;
// (stage 21: the desktop shell's pieces)
#[cfg(feature = "file-manager-service")]
pub use kompoz_file_manager_service as file_manager_service;
#[cfg(feature = "terminal")]
pub use kompoz_terminal as terminal;
#[cfg(feature = "wake-lock")]
pub use kompoz_wake_lock as wake_lock;
#[cfg(feature = "wallpaper")]
pub use kompoz_wallpaper as wallpaper;
// (stage 21: recent files, files' modes and owners, file links)
#[cfg(feature = "file-links")]
pub use kompoz_file_links as file_links;
#[cfg(feature = "file-permissions")]
pub use kompoz_file_permissions as file_permissions;
#[cfg(feature = "recent-files")]
pub use kompoz_recent_files as recent_files;
// (Android's broadcast receivers)
#[cfg(feature = "broadcast")]
pub use kompoz_broadcast as broadcast;
// (stage 21: Android's intents, another app's activity started or resolved)
#[cfg(feature = "intent")]
pub use kompoz_intent as intent;
// (the authentication prompt)
#[cfg(feature = "authentication")]
pub use kompoz_authentication as authentication;
// (the haptics engine)
#[cfg(feature = "haptics")]
pub use kompoz_haptics as haptics;
// (the sound output: Android's AudioTrack)
#[cfg(feature = "audio")]
pub use kompoz_audio as audio;
// (stage 20: the OpenGL ES 3 / WebGL 2 GPU backend, registered as the app starts: `GpuBackend::Gles`, and after the
// platform's own backends in its automatic order)
#[cfg(feature = "gles")]
pub use kompoz_gpu_gles as gles;
// (the cameras)
#[cfg(feature = "camera")]
pub use kompoz_camera as camera;
// (the app's notifications, their channels, buttons and progress, and long jobs)
#[cfg(feature = "notifications")]
pub use kompoz_notifications as notifications;
// (stage 20 WP4c: the tray icons, their menus and notifications)
#[cfg(feature = "tray")]
pub use kompoz_tray as tray;
// (how a desktop app's launches find each other: App::single_instance's claim)
#[cfg(feature = "single-instance")]
pub use kompoz_single_instance as single_instance;
// (stage 20 U2: the wallpaper's colors, what Material 3's wallpaper color schemes read)
#[cfg(feature = "wallpaper-color-scheme")]
pub use kompoz_wallpaper_color_scheme as wallpaper_color_scheme;
// (stage 20 U2: the activity's picture-in-picture, its controls on desktops)
#[cfg(feature = "pip")]
pub use kompoz_pip as pip;
// (stage 20: a window's own frame where the desktop asks for one, its title bar)
#[cfg(feature = "window-frame")]
pub use kompoz_window_frame as window_frame;

// (stage 20) The KompozR libraries with installers of their own (kompoz_platform_sys::library), anchored: an app on
// the umbrella has them linked, and their hooks called as a platform starts, whatever it uses of them. (One per
// enabled feature as the umbrella's features come.)
#[cfg(feature = "mpv")]
kompoz_platform::link_libraries!(kompoz_mpv);
#[cfg(feature = "media")]
kompoz_platform::link_libraries!(kompoz_media);
#[cfg(feature = "media-exoplayer")]
kompoz_platform::link_libraries!(kompoz_media_exoplayer);
// (stage 20: the codec libraries the features add, anchored as the libraries are: found by the engine through
// their linked section)
#[cfg(feature = "media-codecs-av1")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_av1);
#[cfg(feature = "media-codecs-vpx")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_vpx);
#[cfg(feature = "media-codecs-theora")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_theora);
#[cfg(feature = "media-codecs-opus")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_opus);
#[cfg(feature = "media-codecs-vorbis")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_vorbis);
#[cfg(feature = "media-codecs-flac")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_flac);
#[cfg(feature = "media-codecs-mp3")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_mp3);
#[cfg(feature = "media-codecs-alac")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_alac);
#[cfg(feature = "media-codecs-wavpack")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_wavpack);
#[cfg(feature = "media-codecs-ape")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_ape);
#[cfg(feature = "media-codecs-dsd")]
kompoz_media_codec::link_codecs!(kompoz_media_codec_dsd);
#[cfg(feature = "media-control")]
kompoz_platform::link_libraries!(kompoz_media_control);
#[cfg(feature = "media-control")]
kompoz_platform::link_libraries!(kompoz_media_session);
#[cfg(feature = "media-streaming")]
kompoz_platform::link_libraries!(kompoz_media_hls);
#[cfg(feature = "media-streaming")]
kompoz_platform::link_libraries!(kompoz_media_dash);
#[cfg(feature = "media-streaming")]
kompoz_platform::link_libraries!(kompoz_media_smoothstreaming);
#[cfg(feature = "webview")]
kompoz_platform::link_libraries!(kompoz_webview);
#[cfg(feature = "filekit")]
kompoz_platform::link_libraries!(kompoz_filekit);
#[cfg(feature = "preview")]
kompoz_platform::link_libraries!(kompoz_preview);
#[cfg(feature = "pdf")]
kompoz_platform::link_libraries!(kompoz_pdf);
// (stage 20: the hyphenation patterns, found by the hyphenator map through their linked section)
#[cfg(feature = "hyphenation-patterns")]
kompoz_text::link_hyphenation_patterns!(kompoz_hyphenation_patterns);
#[cfg(feature = "secrets")]
kompoz_platform::link_libraries!(kompoz_secrets);
#[cfg(feature = "datastore")]
kompoz_platform::link_libraries!(kompoz_datastore);
#[cfg(feature = "http")]
kompoz_platform::link_libraries!(kompoz_http);
#[cfg(feature = "updater")]
kompoz_platform::link_libraries!(kompoz_updater);
#[cfg(feature = "folder-watch")]
kompoz_platform::link_libraries!(kompoz_folder_watch);
#[cfg(feature = "storage-volumes")]
kompoz_platform::link_libraries!(kompoz_storage_volumes);
#[cfg(feature = "open-with")]
kompoz_platform::link_libraries!(kompoz_open_with);
#[cfg(feature = "share")]
kompoz_platform::link_libraries!(kompoz_share);
#[cfg(feature = "trash")]
kompoz_platform::link_libraries!(kompoz_trash);
#[cfg(feature = "privileged")]
kompoz_platform::link_libraries!(kompoz_privileged);
#[cfg(feature = "installer")]
kompoz_platform::link_libraries!(kompoz_installer);
#[cfg(feature = "apk")]
kompoz_platform::link_libraries!(kompoz_apk);
#[cfg(feature = "content-picker")]
kompoz_platform::link_libraries!(kompoz_content_picker);
#[cfg(feature = "shortcuts")]
kompoz_platform::link_libraries!(kompoz_shortcuts);
#[cfg(feature = "file-manager-service")]
kompoz_platform::link_libraries!(kompoz_file_manager_service);
#[cfg(feature = "terminal")]
kompoz_platform::link_libraries!(kompoz_terminal);
#[cfg(feature = "wallpaper")]
kompoz_platform::link_libraries!(kompoz_wallpaper);
#[cfg(feature = "wake-lock")]
kompoz_platform::link_libraries!(kompoz_wake_lock);
// (kompoz-file-permissions and kompoz-file-links have no installer: nothing to link)
#[cfg(feature = "recent-files")]
kompoz_platform::link_libraries!(kompoz_recent_files);
#[cfg(feature = "broadcast")]
kompoz_platform::link_libraries!(kompoz_broadcast);
#[cfg(feature = "intent")]
kompoz_platform::link_libraries!(kompoz_intent);
#[cfg(feature = "authentication")]
kompoz_platform::link_libraries!(kompoz_authentication);
#[cfg(feature = "haptics")]
kompoz_platform::link_libraries!(kompoz_haptics);
#[cfg(feature = "audio")]
kompoz_platform::link_libraries!(kompoz_audio);
#[cfg(feature = "camera")]
kompoz_platform::link_libraries!(kompoz_camera);
#[cfg(feature = "single-instance")]
kompoz_platform::link_libraries!(kompoz_single_instance);
#[cfg(feature = "notifications")]
kompoz_platform::link_libraries!(kompoz_notifications);
#[cfg(feature = "tray")]
kompoz_platform::link_libraries!(kompoz_tray);
#[cfg(feature = "wallpaper-color-scheme")]
kompoz_platform::link_libraries!(kompoz_wallpaper_color_scheme);
#[cfg(feature = "pip")]
kompoz_platform::link_libraries!(kompoz_pip);
#[cfg(feature = "window-frame")]
kompoz_platform::link_libraries!(kompoz_window_frame);
#[cfg(feature = "gles")]
kompoz_platform::link_libraries!(kompoz_gpu_gles);

/// What `kompoz_file!` has rustc read a `.kr` file as (its mirror, written under the target directory).
#[doc(hidden)]
pub use kompoz_kotlin_macro::__kompoz_kr;
pub use kompoz_kotlin_macro::{kompoz, kompoz_file};
/// (stage 20) The crate's app icon at build time (a PNG its manifest's `[package.metadata.kompoz] icons` names, else
/// `icons/*.png`; empty without one): `App::new(title).icon_bytes(kompoz::app_icon!())`.
pub use kompoz_macros::app_icon;
/// The crate's app id at build time (its manifest's `[package.metadata.kompoz] id`, else its package's name):
/// `App::new(title).id(kompoz::app_id!())`.
pub use kompoz_macros::app_id;
/// (stage 20) The crate's updates at build time (its manifest's `[package.metadata.kompoz.updates]`, its version and
/// name): `AppUpdateManager::create(kompoz::app_updates!())`.
#[cfg(feature = "updater")]
pub use kompoz_macros::app_updates;
// (stage 16 T1: Compose's @Preview — `#[kompoz::preview(…)]`, `kompoz::preview::previews()`: the attribute and the
// module share the name, in their namespaces)
#[cfg(feature = "preview")]
pub use kompoz_preview as preview;
#[cfg(feature = "preview")]
pub use kompoz_preview::{
    preview, preview_dynamic_colors, preview_font_scale, preview_light_dark, preview_screen_sizes,
};
pub use kompoz_runtime::{kompozable, kompozable_block, kompozable_lambda, named, named_args};

/// Material's icons (Compose's `Icons`), a module a theme, a function an icon: `Icons::Filled::Add()`, Kotlin's
/// `Icons.Filled.Add`. The `icons` feature has the core set's (kompoz-material-icons-core) filled icons; each theme's
/// feature (`icons-filled`, `icons-outlined`, `icons-rounded`, `icons-sharp`, `icons-twotone`) every icon of the
/// theme, the core set's and the extended set's (kompoz-material-icons-extended) alike (as Compose's extended icons
/// are extension properties of core's `Icons.Filled` …). A theme whose feature is off is a placeholder, deprecated
/// with what to enable: `Icons::Outlined::Search()` warns "`Icons::Outlined` needs the `icons-outlined` library
/// (feature `icons-outlined` of `kompoz`)" beside rustc's "not found" (the Kotlin syntax's `Icons.Outlined.Search`
/// fails with "`Icons.Outlined.Search` needs the `icons-outlined` library …", and its `Icons.Filled.Alarm`, an
/// extended icon, with "… needs the `icons-filled` library …"). (stage 20) So does Rust's extended filled icon without
/// `icons-filled`: `Icons::Filled::Alarm()` fails, deprecated with "an extended icon of `Icons::Filled` needs the
/// `icons-filled` library (feature `icons-filled` of `kompoz`)" — `Filled` has a unit type of each extended icon's
/// name then (`libraries.rs`, generated from the extended set's data), which isn't an icon.
#[cfg(feature = "icons")]
#[allow(non_snake_case)]
pub mod Icons {
    /// Compose's `Icons.Filled`: the core set's icons with the `icons` feature, every filled icon with
    /// `icons-filled`.
    pub mod Filled {
        pub use kompoz_material_icons_core::Icons::Filled::*;
        #[cfg(feature = "icons-filled")]
        pub use kompoz_material_icons_extended::Icons::Filled::*;
        // ((stage 20) without it, the extended icons' names say what to enable)
        #[cfg(not(feature = "icons-filled"))]
        #[allow(deprecated)]
        pub use crate::libraries::__unavailable_icons::Filled::*;
    }
    /// Compose's `Icons.Outlined`: its icons, with the `icons-outlined` feature of `kompoz`.
    #[cfg(feature = "icons-outlined")]
    pub mod Outlined {
        pub use kompoz_material_icons_core::Icons::Outlined::*;
        pub use kompoz_material_icons_extended::Icons::Outlined::*;
    }
    /// Without the `icons-outlined` feature: a placeholder whose use says what to enable, beside
    /// rustc's "not found".
    #[cfg(not(feature = "icons-outlined"))]
    #[deprecated(note = "`Icons::Outlined` needs the `icons-outlined` library (feature `icons-outlined` of `kompoz`)")]
    pub enum Outlined {}
    /// Compose's `Icons.Rounded`: its icons, with the `icons-rounded` feature of `kompoz`.
    #[cfg(feature = "icons-rounded")]
    pub mod Rounded {
        pub use kompoz_material_icons_core::Icons::Rounded::*;
        pub use kompoz_material_icons_extended::Icons::Rounded::*;
    }
    /// Without the `icons-rounded` feature: a placeholder whose use says what to enable, beside
    /// rustc's "not found".
    #[cfg(not(feature = "icons-rounded"))]
    #[deprecated(note = "`Icons::Rounded` needs the `icons-rounded` library (feature `icons-rounded` of `kompoz`)")]
    pub enum Rounded {}
    /// Compose's `Icons.Sharp`: its icons, with the `icons-sharp` feature of `kompoz`.
    #[cfg(feature = "icons-sharp")]
    pub mod Sharp {
        pub use kompoz_material_icons_core::Icons::Sharp::*;
        pub use kompoz_material_icons_extended::Icons::Sharp::*;
    }
    /// Without the `icons-sharp` feature: a placeholder whose use says what to enable, beside
    /// rustc's "not found".
    #[cfg(not(feature = "icons-sharp"))]
    #[deprecated(note = "`Icons::Sharp` needs the `icons-sharp` library (feature `icons-sharp` of `kompoz`)")]
    pub enum Sharp {}
    /// Compose's `Icons.TwoTone`: its icons, with the `icons-twotone` feature of `kompoz`.
    #[cfg(feature = "icons-twotone")]
    pub mod TwoTone {
        pub use kompoz_material_icons_core::Icons::TwoTone::*;
        pub use kompoz_material_icons_extended::Icons::TwoTone::*;
    }
    /// Without the `icons-twotone` feature: a placeholder whose use says what to enable, beside
    /// rustc's "not found".
    #[cfg(not(feature = "icons-twotone"))]
    #[deprecated(note = "`Icons::TwoTone` needs the `icons-twotone` library (feature `icons-twotone` of `kompoz`)")]
    pub enum TwoTone {}
    /// Compose's `Icons.Default`: the filled ones.
    pub use Filled as Default;

    /// Compose's `Icons.AutoMirrored`: mirrored right to left.
    pub mod AutoMirrored {
        /// Compose's `Icons.AutoMirrored.Filled`: the core set's icons with the `icons` feature, every filled icon with
        /// `icons-filled`.
        pub mod Filled {
            #[cfg(not(feature = "icons-filled"))]
            #[allow(deprecated)]
            pub use crate::libraries::__unavailable_icons::AutoMirrored::Filled::*;
            pub use kompoz_material_icons_core::Icons::AutoMirrored::Filled::*;
            #[cfg(feature = "icons-filled")]
            pub use kompoz_material_icons_extended::Icons::AutoMirrored::Filled::*;
        }
        /// Compose's `Icons.AutoMirrored.Outlined`: its icons, with the `icons-outlined` feature of `kompoz`.
        #[cfg(feature = "icons-outlined")]
        pub mod Outlined {
            pub use kompoz_material_icons_core::Icons::AutoMirrored::Outlined::*;
            pub use kompoz_material_icons_extended::Icons::AutoMirrored::Outlined::*;
        }
        /// Without the `icons-outlined` feature: a placeholder whose use says what to enable, beside
        /// rustc's "not found".
        #[cfg(not(feature = "icons-outlined"))]
        #[deprecated(
            note = "`Icons::AutoMirrored::Outlined` needs the `icons-outlined` library (feature `icons-outlined` of `kompoz`)"
        )]
        pub enum Outlined {}
        /// Compose's `Icons.AutoMirrored.Rounded`: its icons, with the `icons-rounded` feature of `kompoz`.
        #[cfg(feature = "icons-rounded")]
        pub mod Rounded {
            pub use kompoz_material_icons_core::Icons::AutoMirrored::Rounded::*;
            pub use kompoz_material_icons_extended::Icons::AutoMirrored::Rounded::*;
        }
        /// Without the `icons-rounded` feature: a placeholder whose use says what to enable, beside
        /// rustc's "not found".
        #[cfg(not(feature = "icons-rounded"))]
        #[deprecated(
            note = "`Icons::AutoMirrored::Rounded` needs the `icons-rounded` library (feature `icons-rounded` of `kompoz`)"
        )]
        pub enum Rounded {}
        /// Compose's `Icons.AutoMirrored.Sharp`: its icons, with the `icons-sharp` feature of `kompoz`.
        #[cfg(feature = "icons-sharp")]
        pub mod Sharp {
            pub use kompoz_material_icons_core::Icons::AutoMirrored::Sharp::*;
            pub use kompoz_material_icons_extended::Icons::AutoMirrored::Sharp::*;
        }
        /// Without the `icons-sharp` feature: a placeholder whose use says what to enable, beside
        /// rustc's "not found".
        #[cfg(not(feature = "icons-sharp"))]
        #[deprecated(
            note = "`Icons::AutoMirrored::Sharp` needs the `icons-sharp` library (feature `icons-sharp` of `kompoz`)"
        )]
        pub enum Sharp {}
        /// Compose's `Icons.AutoMirrored.TwoTone`: its icons, with the `icons-twotone` feature of `kompoz`.
        #[cfg(feature = "icons-twotone")]
        pub mod TwoTone {
            pub use kompoz_material_icons_core::Icons::AutoMirrored::TwoTone::*;
            pub use kompoz_material_icons_extended::Icons::AutoMirrored::TwoTone::*;
        }
        /// Without the `icons-twotone` feature: a placeholder whose use says what to enable, beside
        /// rustc's "not found".
        #[cfg(not(feature = "icons-twotone"))]
        #[deprecated(
            note = "`Icons::AutoMirrored::TwoTone` needs the `icons-twotone` library (feature `icons-twotone` of `kompoz`)"
        )]
        pub enum TwoTone {}
        /// Compose's `Icons.AutoMirrored.Default`: the filled ones.
        pub use Filled as Default;
    }
}

/// What an app writes with: the runtime (states, `remember`, effects, locals, the macros), coroutines (effects,
/// flows), animation (Animatable, specs, easings, decays), graphics (units — `16.dp()` —, colors, geometry, shapes,
/// brushes, paths, images), text (styles, fonts, annotated strings), the UI core (`Modifier`, `Alignment`, `Layout`,
/// the host's types, the composition locals, `Role`), foundation (Box, Row, Column, BasicText, the modifiers' traits,
/// gestures, interactions), the ripple node (material-ripple's), Material 3 (`MaterialTheme`, `Text`, `Surface`,
/// `Icon`, …) and its icons (`Icons`), lifecycles (`Lifecycle`, `LocalLifecycleOwner`, the lifecycle effects), the app
/// entry (`App`), and the Kotlin syntax's macros.
///
/// The crates' roots are taken whole (their modules with them); where two of them use a name, the one an app means
/// is named here: the modules `draw` and `input` are the UI's (`DrawScope`, pointer input), `shape` and `unit`
/// graphics' (shapes, `Dp`); text's are `kompoz::text::draw`, `kompoz::text::input`, `kompoz::text::shape`.
pub mod prelude {
    pub use kompoz_animation::*;
    pub use kompoz_coroutines::*;
    pub use kompoz_foundation::prelude::*;
    pub use kompoz_graphics::*;
    // (stage 13: androidx.lifecycle and androidx.lifecycle.compose — Lifecycle, its states and events, the observers,
    // LocalLifecycleOwner, the lifecycle effects, collectAsStateWithLifecycle…; navigation's)
    pub use kompoz_lifecycle::*;
    // (stage 16 C1: com.mikepenz.markdown.m3 — Markdown, markdownColor, markdownTypography, markdownPadding,
    // markdownComponents; its parser stays in `markdown::parser` —, com.mohamedrejeb.richeditor — RichTextState,
    // rememberRichTextState, RichTextEditor, OutlinedRichTextEditor, BasicRichTextEditor, RichText)
    #[cfg(feature = "markdown")]
    pub use kompoz_markdown::prelude::*;
    #[cfg(feature = "material-ripple")]
    pub use kompoz_material_ripple::prelude::*;
    #[cfg(feature = "material3")]
    pub use kompoz_material3::prelude::*;
    #[cfg(feature = "richtext")]
    pub use kompoz_richtext::prelude::*;
    // (stage 16 C1: com.dokar.chiptextfield(.m3), com.dokar.sonner, com.eygraber.compose.placeholder(.material3),
    // com.valentinilk.shimmer, com.composables.core)
    #[cfg(feature = "chiptextfield")]
    pub use kompoz_chiptextfield::prelude::*;
    #[cfg(feature = "placeholder")]
    pub use kompoz_placeholder::prelude::*;
    #[cfg(feature = "shimmer")]
    pub use kompoz_shimmer::prelude::*;
    #[cfg(feature = "sonner")]
    pub use kompoz_sonner::prelude::*;
    #[cfg(feature = "unstyled")]
    pub use kompoz_unstyled::prelude::*;
    // (stage 16 C2: sh.calvin.reorderable, org.jetbrains.compose.splitpane, org.jetbrains.jewel.foundation.lazy.tree,
    // com.seanproctor.datatable)
    #[cfg(feature = "datatable")]
    pub use kompoz_datatable::prelude::*;
    // (com.patrykandpatrick.vico)
    #[cfg(feature = "jewel")]
    pub use kompoz_jewel::prelude::*;
    #[cfg(feature = "reorderable")]
    pub use kompoz_reorderable::prelude::*;
    #[cfg(feature = "splitpane")]
    pub use kompoz_splitpane::prelude::*;
    #[cfg(feature = "vico")]
    pub use kompoz_vico::prelude::*;
    // (stage 16 C2: me.saket.telephoto.zoomable, com.gowtham.ratingbar, io.github.binayshaw7777.kotstep(.v3),
    // io.github.composefluent.component (BreadcrumbBar), com.github.skydoves.colorpicker.compose)
    #[cfg(feature = "colorpicker")]
    pub use kompoz_colorpicker::prelude::*;
    #[cfg(feature = "fluent")]
    pub use kompoz_fluent::prelude::*;
    #[cfg(feature = "kotstep")]
    pub use kompoz_kotstep::prelude::*;
    #[cfg(feature = "ratingbar")]
    pub use kompoz_ratingbar::prelude::*;
    #[cfg(feature = "zoomable")]
    pub use kompoz_zoomable::prelude::*;
    // (stage 19: io.github.alexzhirkevich.qrose{,.options,.options.dsl})
    #[cfg(feature = "qr")]
    pub use kompoz_qr::prelude::*;
    // (stage 19 WP-N: dev.kompozr.scaling — SmoothScaling, fluid, AdaptiveRow…)
    #[cfg(feature = "scaling")]
    pub use kompoz_scaling::prelude::*;
    // (stage 19: dev.kompozr.motion, KompozR's own)
    #[cfg(feature = "motion")]
    pub use kompoz_motion::prelude::*;
    // (stage 20: a window's own title bar, KompozR's own)
    #[cfg(feature = "window-frame")]
    pub use kompoz_window_frame::prelude::*;
    // (WP8: adaptive — androidx.compose.material3.adaptive{,.layout,.navigation}, androidx.window.core.layout,
    // androidx.compose.material3.adaptive.navigationsuite)
    #[cfg(feature = "material3-adaptive")]
    pub use kompoz_material3_adaptive::prelude::*;
    #[cfg(feature = "material3-adaptive")]
    pub use kompoz_material3_adaptive_navigation_suite::prelude::*;
    // (stage 13: androidx.navigation — NavController, the graph and its builders, NavType, deep links, NavOptions,
    // typed routes: #[derive(Route)])
    #[cfg(feature = "navigation")]
    pub use kompoz_navigation::*;
    // (stage 13 WP4: androidx.navigation3.{runtime,scene,ui}, androidx.lifecycle.viewmodel.navigation3 — NavKey, NavEntry,
    // entryProvider, NavBackStack, rememberNavBackStack, the decorators, scenes, NavDisplay…; deep links stay in
    // `navigation3::runtime::deeplink`)
    #[cfg(feature = "navigation3")]
    pub use kompoz_navigation3::*;
    // (stage 16 T1: androidx.compose.ui.tooling.preview — the attributes; the registry stays in `preview`)
    #[cfg(feature = "preview")]
    pub use kompoz_preview::{
        preview, preview_dynamic_colors, preview_font_scale, preview_light_dark, preview_screen_sizes,
    };
    // (stage 13 WP-E: androidx.navigationevent{,.compose} — NavigationEvent, the dispatcher and its owner, handlers,
    // inputs, NavigationBackHandler, rememberNavigationEventState…)
    #[cfg(feature = "coil")]
    pub use kompoz_coil::prelude::*;
    pub use kompoz_navigationevent::*;
    #[cfg(feature = "resources")]
    pub use kompoz_resources::prelude::*;
    pub use kompoz_runtime::*;
    pub use kompoz_text::*;
    pub use kompoz_ui::*;
    // (stage 16: com.multiplatform.webview's web, jsbridge, request, setting, cookie and util packages: WebView,
    // rememberWebViewState…, WebViewNavigator, WebViewJsBridge, IJsMessageHandler, Cookie, KLogSeverity…)
    #[cfg(feature = "webview")]
    pub use kompoz_webview::prelude::*;
    // (stage 16: io.github.vinceglb.filekit's dialogs and files: rememberFilePickerLauncher…, FileKit, PlatformFile)
    #[cfg(feature = "filekit")]
    pub use kompoz_filekit::prelude::*;
    // (stage 20: android.webkit.MimeTypeMap; a file type and its icon; the text viewer; android.graphics.pdf's
    // PdfRenderer and the PDF pages' composables)
    #[cfg(feature = "file-icons")]
    pub use kompoz_file_icons::FileType;
    #[cfg(feature = "mime")]
    pub use kompoz_mime::MimeTypeMap;
    #[cfg(feature = "pdf")]
    pub use kompoz_pdf::{
        PdfDocumentState, PdfError, PdfPage, PdfPageImage, PdfRenderMode, PdfRenderer, remember_pdf_document,
        remember_pdf_page,
    };
    #[cfg(feature = "textviewer")]
    pub use kompoz_textviewer::{
        SyntaxLanguage, TextDocument, TextMatch, TextViewer, TextViewerColors, TextViewerDefaults, TextViewerState,
        remember_text_viewer_state, remember_text_viewer_state_of,
    };
    // (stage 20: a music file's tags; its `Picture` and `AudioFormat` named by their path, `audio_tags::Picture` —
    // the prelude's are the UI's and the audio's)
    #[cfg(feature = "audio-tags")]
    pub use kompoz_audio_tags::{AudioTags, PictureType, ReplayGain, SaveOutcome, TagError, TagKey};
    // (stage 20: the spectrum of the sound playing — rememberAudioSpectrum, AudioSpectrumState, SpectrumSmoothing…)
    #[cfg(feature = "audio-spectrum")]
    pub use kompoz_audio_spectrum::prelude::*;
    // (stage 17: dev.nucleusframework.mediaplayer — rememberVideoPlayerState, VideoPlayerSurface, MediaItem,
    // MediaTrack, SubtitleTrack, createMediaPlaybackState…; its `RepeatMode` is `media_engine::RepeatMode`, the
    // prelude's the animations' as before — the Kotlin syntax names the player's by its path, or by the file's import
    // of `dev.kompozr.media.engine.RepeatMode`: the index's `PRELUDE_PICKS`)
    #[cfg(feature = "media")]
    pub use kompoz_media_player::prelude::*;
    // (stage 17 V6b: dev.nucleusframework.mediaplayer.session — MediaSessionEffect, MediaSessionBinding,
    // platformMediaSession… —, .audio — AudioPlayer, rememberAudioPlayerLiveState… — and
    // dev.nucleusframework.media.control — MediaControlService, MediaControlEvent, MediaMetadata… —; both media-engine
    // and media-control have a `MediaPlaybackState`: the prelude's is the playback's, the media center's named by its
    // path — `kompoz::media_control::MediaPlaybackState`, or the Kotlin syntax's import of
    // `dev.kompozr.media.control.MediaPlaybackState`: the index's `PRELUDE_PICKS`)
    #[cfg(feature = "media")]
    pub use kompoz_audio_player::prelude::*;
    #[cfg(feature = "media-control")]
    pub use kompoz_media_control::{MediaControlEvent, MediaControlService, MediaMetadata, MediaPlaybackStatus};
    #[cfg(feature = "media-control")]
    pub use kompoz_media_session::prelude::*;
    // (stage 18: androidx.media3.effect and .transformer — Effect, HslAdjustment, Presentation, OverlayEffect…,
    // Transformer, EditedMediaItem…; Media3's `MediaItem` and `Composition` are the transformer's, the prelude's the
    // player's and the runtime's: named by their path, or the Kotlin syntax's import of
    // `dev.kompozr.media.transformer.MediaItem`: the index's `PRELUDE_PICKS`)
    #[cfg(feature = "media")]
    pub use kompoz_media_effect::prelude::*;
    #[cfg(feature = "media")]
    pub use kompoz_media_transformer::prelude::*;
    // (stage 19: dev.kompozr.mpv — MpvPlayer, rememberMpvPlayerState, MpvPlayerState, MpvSurfaceType, MpvNode…)
    #[cfg(feature = "mpv")]
    pub use kompoz_mpv::prelude::*;

    // (Material's icons, Compose's `Icons`, and building one's own; Material's names win over the lower crates' where
    // both have one, as in a Compose app's imports)
    #[cfg(feature = "icons")]
    pub use crate::Icons;
    #[cfg(feature = "icons")]
    pub use kompoz_material_icons_core::{MaterialPathBuilder, material_icon};
    #[cfg(feature = "material3")]
    pub use kompoz_material3::Text;
    // (WP6: pickers — java.time's dates, as a Kotlin/JVM file imports them for the date pickers' JVM forms; stage 14
    // WPD: its instants and zones, java.util's Calendar, Date, TimeZone and Locale — `JavaLocale`, Kotlin's `Locale`
    // where a file imports `java.util.Locale` —, java.text's SimpleDateFormat, as TimePickerSamples import them;
    // java.util's UUID, as navigation's and lifecycle's samples use it)
    pub use kompoz_runtime::kt::{
        Calendar, Date, DayOfWeek, Instant, JavaLocale, LocalDate, SimpleDateFormat, TimeZone, UUID, YearMonth, ZoneId,
        ZonedDateTime,
    };
    // (stage 16 S: java.lang's System — `JavaSystem`, Kotlin's `System.currentTimeMillis()` — and java.io's File —
    // `JavaFile`, Kotlin's `File` where a file imports `java.io.File`, Compose Desktop's `Font(File(…))`)
    pub use kompoz_runtime::kt::{JavaFile, JavaSystem};
    // (stage 15 closing: android.os's Build, LocaleList — `AndroidLocaleList`, Kotlin's `LocaleList` where a file
    // imports `android.os.LocaleList` —, Parcel and Parcelable, as Compose's Android samples import them)
    pub use kompoz_runtime::kt::{
        AndroidLocaleList, Build, BuildVersion, BuildVersionCodes, Parcel, Parcelable, ParcelableCreator,
    };
    // (stage 16 C1: kotlin.time's Duration and DurationUnit — `6.seconds`, `Duration.ZERO` —, what compose-sonner's
    // toasts last and `delay` waits)
    pub use kompoz_runtime::kt::{Duration, DurationUnit};

    pub use kompoz_graphics::{shape, unit};
    pub use kompoz_ui::{draw, input};

    // (Compose's painters and vector content: `Image(rememberVectorPainter(icon))`, `Path(pathData = …)` — `Group` and
    // `Path` are the table's picks —; Compose's `DefaultAlpha`, a painter's `draw(size)` default)
    // (Compose's Canvas and Paint of `drawIntoCanvas { it.drawRect(rect, Paint()) }`: the type beside the Canvas
    // composable, of another namespace; Kotlin's `Canvas(imageBitmap)` is `canvas_of_image`)
    pub use kompoz_ui::draw::{
        BitmapPainter, BrushPainter, ColorPainter, DefaultAlpha, Painter, VectorPainter, remember_vector_painter,
        remember_vector_painter_content,
    };
    pub use kompoz_ui::draw::{Paint, PaintingStyle, canvas_of_image};
    // (animation-graphics': `Image(rememberAnimatedVectorPainter(image, atEnd))`; its modules `res` and `vector`
    // stay under `kompoz::animation_graphics`)
    #[cfg(feature = "resources")]
    pub use kompoz_animation_graphics::{
        AnimatedImageVector, NoXmlResources, ResourceReference, XmlResourceError, XmlResources,
        remember_animated_vector_painter,
    };

    // (stage 20 WP-IDX) The names several crates have, the one the prelude means (`Canvas`, `Surface`, `RepeatMode`,
    // `Window`…): picked in one table, crates/core/kompoz/libraries.txt, which the Kotlin front end's PRELUDE_PICKS are
    // too (`cargo xtask kotlin-index` writes both and checks that no feature changes what a name means)
    include!("prelude_picks.rs");

    pub use kompoz_kotlin_macro::{kompoz, kompoz_file};
    /// (stage 20) The crate's app icon at build time (a PNG its manifest's `[package.metadata.kompoz] icons` names,
    /// else `icons/*.png`; empty without one): `App::new(title).icon_bytes(kompoz::app_icon!())`.
    pub use kompoz_macros::app_icon;
    /// The crate's app id at build time (its manifest's `[package.metadata.kompoz] id`, else its package's name):
    /// `App::new(title).id(kompoz::app_id!())`.
    pub use kompoz_macros::app_id;
    /// (stage 20) The crate's updates at build time (its manifest's `[package.metadata.kompoz.updates]`):
    /// `AppUpdateManager::create(app_updates!())`.
    #[cfg(feature = "updater")]
    pub use kompoz_macros::app_updates;
    pub use kompoz_platform::App;
    // (stage 19) The graphics API chosen where a platform has several (Windows: Vulkan, Direct3D 11), and what drew.
    pub use kompoz_platform::{GpuApi, GpuBackend, GpuFallback, active_gpu, active_gpu_name};
    // (stage 15 WP-MW: Compose Desktop's androidx.compose.ui.window — windows of their own and their state, the
    // application without a window of its own, the tray icon, its menu and notifications)
    pub use kompoz_platform::{application, single_window_application};
    // (what `application` and `singleWindowApplication` return: a Kotlin `fun main() = application { … }`'s type)
    pub use kompoz_ui::window::{
        ApplicationScope, FrameWindowScope, KeyShortcut, KompozWindow, LayerAnchor, LayerKeyboard, LayerLevel,
        MenuScope, SingleWindowApplicationScope, WindowLayer, WindowPlacement, WindowPopup, WindowPosition,
        WindowScope, WindowState, exit_application, remember_window_state,
    };
    // (stage 20 WP4c: Compose Desktop's tray icon, its state and notifications: the KompozR library kompoz-tray, the
    // data a notification carries kompoz-notifications')
    #[cfg(feature = "notifications")]
    pub use kompoz_notifications::{Notification, NotificationType, remember_notification};
    #[cfg(feature = "tray")]
    pub use kompoz_tray::{Tray, TrayAction, TrayState, is_tray_supported, remember_tray_state};
    pub use std::process::ExitCode;
    // (WP1b: toggle_split — the trait a TooltipBox's `positionProvider` is: Kotlin code naming none of it still
    // makes a value of it, `TooltipDefaults.rememberTooltipPositionProvider(…)`, which the generated Rust types)
    pub use kompoz_ui::window::PopupPositionProvider;
    // (what a scroll behavior's nested scroll connection is — a top app bar's, a floating toolbar's, a sheet's —: the
    // generated Rust types it, as a Compose app imports `NestedScrollConnection` beside `Modifier.nestedScroll`)
    pub use kompoz_ui::input::{NestedScrollConnection, NestedScrollSource};
    // (stage 19 WP-L: KompozR's own, what a connection reads to tell a mouse wheel's scrolls apart)
    pub use kompoz_ui::input::{NestedScrollInput, current_nested_scroll_input, with_nested_scroll_input};
    // (WP1b: fab_segmented — what M15's FloatingActionButtonMenuSample imports: the back handler (CMP's
    // androidx.compose.ui.backhandler.BackHandler), the keys of androidx.compose.ui.input.key, the semantics' custom
    // actions, the focus requester)
    pub use kompoz_ui::back::BackHandler;
    // (stage 13 WP-E: activity-compose's predictive back handler and androidx.activity's BackEventCompat, as a Compose
    // app imports them beside BackHandler)
    pub use kompoz_ui::back::{BackEventCompat, PredictiveBackHandler};
    pub use kompoz_ui::focus::FocusRequester;
    pub use kompoz_ui::input::{KeyEvent, KeyEventType};
    pub use kompoz_ui::semantics::CustomAccessibilityAction;
    // (stage 18 D: the system's authentication prompt; stage 20 WP4: the KompozR library kompoz-authentication)
    #[cfg(feature = "authentication")]
    pub use kompoz_authentication::{
        AllowedAuthenticators, AuthenticationAvailability, AuthenticationFailure, AuthenticationRequest,
        AuthenticationResult, AuthenticationResultFailed, Authenticator, LocalAuthenticator,
    };
    // (stage 19 E: the system's secret store; stage 20 WP4: the KompozR library kompoz-secrets)
    #[cfg(feature = "secrets")]
    pub use kompoz_secrets::{SecretStore, SecretStoreError};
    // (stage 20: the app's settings and data kept in files, Jetpack DataStore's; the KompozR library kompoz-datastore)
    #[cfg(feature = "datastore")]
    pub use kompoz_datastore::{
        DataStore, DataStoreFactory, MutablePreferences, PreferenceDataStoreFactory, Preferences, PreferencesKey,
        boolean_preferences_key, byte_array_preferences_key, double_preferences_key, empty_preferences,
        float_preferences_key, int_preferences_key, long_preferences_key, mutable_preferences_of,
        preferences_data_store, preferences_of, string_preferences_key, string_set_preferences_key,
    };
    // (stage 20: JSON, kotlinx.serialization.json's elements — Json.parseToJsonElement, JsonObject, buildJsonObject …;
    // and its typed JSON, `#[derive(Serializable)]` and Json.encodeToString(value); the KompozR library kompoz-json)
    #[cfg(feature = "json")]
    pub use kompoz_json::{
        Json, JsonArray, JsonArrayBuilder, JsonBuilder, JsonDecodingException, JsonElement, JsonNull, JsonObject,
        JsonObjectBuilder, JsonPrimitive, MutableJsonObject, Serializable, SerializationException, build_json_array,
        build_json_object, json_of,
    };
    // (stage 20 U2: the app updating itself from its GitHub releases, Play's in-app update API's names; the KompozR
    // library kompoz-updater)
    #[cfg(feature = "updater")]
    pub use kompoz_updater::{
        AppUpdateConfig, AppUpdateInfo, AppUpdateManager, AppUpdateManagerFactory, AppUpdateResult, AppUpdateState,
        InstallKind, LocalAppUpdateManager, ReleaseAsset, UpdateAvailability, UpdateError,
    };
    // (stage 20 U6: the update card's holder; the card and the update's words, which need Material 3 or the
    // resources too, are `kompoz::updater::AppUpdateCard` and `app_update_status` — the prelude's names are one
    // library's each)
    #[cfg(feature = "updater")]
    pub use kompoz_updater::{AppUpdateCardState, remember_app_update_state};
    // (stage 19: the app's notifications, Android's NotificationManagerCompat's, and its long jobs; stage 20 WP4b: the
    // KompozR library kompoz-notifications; WP4c: a notification's action and progress too)
    #[cfg(feature = "notifications")]
    pub use kompoz_notifications::{
        ForegroundJob, ForegroundJobScope, ForegroundJobState, ForegroundServiceType, LocalNotificationManager,
        NotificationActionEvent, NotificationActionHandler, NotificationChannel, NotificationImportance,
        NotificationManager,
    };
    #[cfg(feature = "notifications")]
    pub use kompoz_notifications::{NotificationAction, NotificationProgress};
    // (stage 19: the app's run-time permissions, Accompanist's rememberPermissionState & co., and the all files access)
    pub use kompoz_ui::permissions::{
        LocalPermissions, ManifestPermission, MultiplePermissionsState, PermissionState, PermissionStatus, Permissions,
        remember_multiple_permissions_state, remember_permission_state,
    };
    // (stage 19: the storage volumes, Android's StorageManager's, and their changes; stage 20 WP4: the KompozR library
    // kompoz-storage-volumes; stage 21: their mount, unmount, eject and unlock)
    #[cfg(feature = "storage-volumes")]
    pub use kompoz_storage_volumes::{
        LocalStorageManager, StorageManager, StorageVolume, StorageVolumeAction, StorageVolumeChange,
        StorageVolumeChangeHandler, StorageVolumeError, StorageVolumeKind, StorageVolumeProcess, StorageVolumeState,
        remember_storage_volumes,
    };
    // (stage 21: "open with", the KompozR library kompoz-open-with)
    #[cfg(feature = "open-with")]
    pub use kompoz_open_with::{
        AppIcon, AppInfo, OpenWithError, OpenWithFeature, apps_for, apps_for_mime_type, choose_app_for,
        is_open_with_available, mime_type_of, open_with, set_default_app,
    };
    // (stage 21: sharing, the KompozR library kompoz-share)
    #[cfg(feature = "share")]
    pub use kompoz_share::{ShareError, ShareItem, is_share_available, share, share_files, share_text};
    // (stage 21: the desktop's icon theme, the KompozR library kompoz-icon-theme)
    #[cfg(feature = "icon-theme")]
    pub use kompoz_icon_theme::{
        IconImage, IconThemeFeature, IconThemeInfo, current_icon_theme, file_type_icon, installed_icon_themes,
        is_icon_theme_available, lookup_first_icon, lookup_icon, mime_type_icon, reload_icon_themes,
    };
    // (stage 21: the shared thumbnail cache, the KompozR library kompoz-thumbnails)
    #[cfg(feature = "thumbnails")]
    pub use kompoz_thumbnails::{
        Thumbnail, ThumbnailDetails, ThumbnailError, ThumbnailImage, ThumbnailSize, delete_thumbnails, find_thumbnail,
        has_thumbnail_failed, is_thumbnail_cache_available, move_thumbnails, record_thumbnail_failure, save_thumbnail,
    };
    // (stage 21: a privileged helper, the KompozR library kompoz-privileged)
    #[cfg(feature = "privileged")]
    pub use kompoz_privileged::{
        Authorization, HelperOutput, PrivilegedError, PrivilegedFeature, check_privileged_authorization,
        helper_action_id, helper_path, is_privileged_available, run_privileged, run_privileged_helper,
    };
    // (stage 21: an APK installed, the KompozR library kompoz-installer)
    #[cfg(feature = "installer")]
    pub use kompoz_installer::{
        InstallError, InstallOptions, InstallState, can_request_package_installs, install_package,
        is_package_installer_available,
    };
    // (stage 21: an APK's details, the KompozR library kompoz-apk)
    #[cfg(feature = "apk")]
    pub use kompoz_apk::{ApkError, ApkInfo, apk_info, is_apk_available};
    // (`install_apk`, with `installer` too, is `kompoz::apk`'s: Kotlin's `import dev.kompozr.apk.*`)
    // (stage 21: other apps' requests for files answered, the KompozR library kompoz-content-picker)
    #[cfg(feature = "content-picker")]
    pub use kompoz_content_picker::{
        ContentPickerError, ContentRequest, ContentRequestKind, cancel_content_request, content_request,
        finish_content_request, is_content_picker_available,
    };
    // (stage 21: pinned shortcuts, the KompozR library kompoz-shortcuts)
    #[cfg(feature = "shortcuts")]
    pub use kompoz_shortcuts::{
        ShortcutError, ShortcutInfo, is_request_pin_shortcut_supported, remove_shortcut, request_pin_shortcut,
    };
    // (stage 21: the trash, the KompozR library kompoz-trash)
    #[cfg(feature = "trash")]
    pub use kompoz_trash::{
        TrashError, TrashFeature, TrashItem, delete_permanently, empty_trash, is_trash_available, move_to_trash,
        restore_from_trash, restore_from_trash_to, trashed_items,
    };
    // (stage 21: the desktop's file manager, the KompozR library kompoz-file-manager-service)
    #[cfg(feature = "file-manager-service")]
    pub use kompoz_file_manager_service::{
        FileManagerRequest, FileManagerRequestKind, FileManagerServer, FileManagerService, FileManagerServiceError,
        is_file_manager_service_available, serve_file_manager,
    };
    // (stage 21: "open terminal here", the KompozR library kompoz-terminal)
    #[cfg(feature = "terminal")]
    pub use kompoz_terminal::{TerminalApp, TerminalError, default_terminal, is_terminal_available, open_terminal};
    // (stage 21: "set as wallpaper", the KompozR library kompoz-wallpaper)
    #[cfg(feature = "wallpaper")]
    pub use kompoz_wallpaper::{WallpaperError, WallpaperTarget, is_wallpaper_target_supported, set_wallpaper};
    // (stage 21: the device kept awake, the KompozR library kompoz-wake-lock)
    #[cfg(feature = "wake-lock")]
    pub use kompoz_wake_lock::{WakeLock, WakeLockError, acquire_wake_lock, is_wake_lock_available};
    // (stage 21: recent files, the KompozR library kompoz-recent-files)
    #[cfg(feature = "recent-files")]
    pub use kompoz_recent_files::{
        RecentApplication, RecentFile, RecentFileOptions, RecentFilesError, RecentFilesFeature, add_recent_file,
        add_recent_file_with, clear_recent_files, is_recent_files_available, recent_files, recently_used_xbel_path,
        remove_recent_file,
    };
    // (stage 21: files' modes and owners, the KompozR library kompoz-file-permissions)
    #[cfg(feature = "file-permissions")]
    pub use kompoz_file_permissions::{
        Account, ChangeFailure, ChangeProgress, ChangeReport, FileOwner, FilePermissions, PermissionChange,
        PermissionsError, PermissionsFeature, change_permissions, group_id, group_name, is_permissions_available,
        mode_to_string, owner_of, permissions_of, set_mode, set_owner, set_read_only, user_id, user_name,
    };
    // (stage 21: file links, the KompozR library kompoz-file-links)
    #[cfg(feature = "file-links")]
    pub use kompoz_file_links::{
        LinkError, LinkFeature, LinkKind, ShortcutIcon, create_junction, create_shortcut, create_symbolic_link,
        is_link_available, link_kind, read_link, read_shortcut,
    };
    // (`ModeEdit` and `Shortcut`, which Material's icons have too: the table's picks, prelude_picks.rs)
    // (stage 20: Android's broadcast receivers, an ordered broadcast answered while the screen is resumed)
    #[cfg(feature = "broadcast")]
    pub use kompoz_broadcast::{
        BroadcastReceiver, BroadcastReceiverCallbacks, ContextCompat, ContextReceivers, Handler, Looper,
    };
    // (stage 21: Android's intents — kompoz-broadcast's too —, another app's activity started by one or resolved)
    #[cfg(feature = "intent")]
    pub use kompoz_intent::{
        ComponentName, ContextActivities, Intent, IntentFilter, IntentResolution, ResolvedActivity,
        StartActivityResult, is_start_activity_available, query_intent_activities, resolve_activity, start_activity,
    };
    // (the clipboard's entries, Compose's androidx.compose.ui.platform.ClipEntry & co.)
    pub use kompoz_ui::clipboard::{ClipEntry, ClipItem, ClipMetadata};
    // (stage 19: the clipboard's changes followed — `ClipboardChangedEffect { … }`, what the platform can tell —, and
    // an app of a single instance: its later launches)
    pub use kompoz_ui::clipboard_watch::{ClipboardChangedEffect, ClipboardWatchSupport};
    pub use kompoz_ui::single_instance::{LocalSecondInstances, SecondInstance, SecondInstanceHandler};
    // (stage 19: the desktop's services from content: folders watched, the user's folders, a file shown in its
    // folder and a link opened with its answer, the window full screen; stage 20: another app opened by its package
    // name)
    #[cfg(feature = "folder-watch")]
    pub use kompoz_folder_watch::{
        FolderEvent, FolderWatchEffect, FolderWatchError, FolderWatchOptions, FolderWatcher,
    };
    pub use kompoz_ui::shell::{OpenAppResult, ShellError, open_app, open_uri_for_result, show_in_folder};
    pub use kompoz_ui::user_dirs::{UserDirectory, user_directory, user_directory_path};
    pub use kompoz_ui::window::{FullscreenEffect, LocalWindowFullscreen, WindowFullscreen};
    // (stage 20) KompozR's own: a transparent window's backdrop (frosted glass, the platforms' materials) and what the
    // content reads of it
    pub use kompoz_ui::window::{LocalWindowBackdrop, WindowBackdrop, WindowBackdropInfo, WindowBackdropMaterial};
    // (stage 20) KompozR's own: an undecorated window's own frame (rounded corners, shadow, backdrop, resize band)
    pub use kompoz_ui::window::WindowFrameStyle;
    // (stage 20) KompozR's own: a window opened as another program's window's child (a desktop portal's dialog)
    pub use kompoz_ui::window::ForeignParent;
    // (stage 20) KompozR's own: the platform's own context menu (Modifier.platform_context_menu is foundation's
    // prelude's), its items' place in Android's floating toolbar and their text actions
    pub use kompoz_ui::context_menu::{LocalPlatformContextMenu, PlatformContextMenu, PlatformContextMenuStyle};
    pub use kompoz_ui::window::{MenuItem, MenuItemPlacement, MenuItemRole, menu_items};
    // (stage 18 H: haptic patterns, their players, the ready-made effects; stage 20 WP4: the KompozR library
    // kompoz-haptics)
    #[cfg(feature = "haptics")]
    pub use kompoz_haptics::{
        HapticCapabilities, HapticContinuous, HapticCurvePoint, HapticEffect, HapticEngine, HapticEvent,
        HapticParameter, HapticParameterCurve, HapticPattern, HapticPatternError, HapticPlayer, HapticPrimitive,
        HapticTransient, LocalHapticEngine, remember_haptic_player,
    };
    // (stage 20: sound played as it is written — Android's AudioTrack, AudioFormat, AudioAttributes —, the KompozR
    // library kompoz-audio)
    #[cfg(feature = "audio")]
    pub use kompoz_audio::{
        AudioAttributes, AudioAttributesBuilder, AudioData, AudioFormatBuilder, AudioTimestamp, AudioTrack,
        AudioTrackBuilder, AudioTrackError,
    };
    // (stage 21: the output devices — Android's AudioManager, AudioDeviceInfo, AudioDeviceCallback,
    // AudioMixerAttributes —, their changes and what each platform can do with them)
    #[cfg(feature = "audio")]
    pub use kompoz_audio::{
        AudioDeviceCallback, AudioDeviceCallbackImpl, AudioDeviceInfo, AudioManager, AudioMixerAttributes,
        AudioMixerAttributesBuilder, AudioOutputFeature, LocalAudioManager, remember_audio_output_devices,
    };
    pub use kompoz_ui::platform::{
        LocalClipboard, LocalClipboardManager, LocalCursorBlinkEnabled, LocalDeepLinks, LocalDensity,
        LocalDynamicTonalPalette, LocalFocusManager, LocalFontFamilyResolver, LocalHapticFeedback, LocalImeController,
        LocalInputModeManager, LocalLayoutDirection, LocalPlatform, LocalSoftwareKeyboardController, LocalSystemInsets,
        LocalSystemTheme, LocalTextToolbar, LocalUriHandler, LocalViewConfiguration, LocalWallpaperTonalPalette,
        LocalWindowInfo,
    };
    // (stage 15 closing: Compose for Android's LocalConfiguration and LocalContext, android.content.res's
    // Configuration and Resources, android.content's Context, android.util's DisplayMetrics — on every platform)
    pub use kompoz_ui::configuration::{
        Configuration, Context, DisplayMetrics, LocalConfiguration, LocalContext, Resources,
    };
    // (stage 20: android.content's ContentResolver — another app's content provider called — and android.net's Uri)
    pub use kompoz_ui::content_resolver::{ContentResolver, ContentResolverError};
    pub use kompoz_ui::uri::Uri;
    // (the system's theme, Compose's androidx.compose.foundation.isSystemInDarkTheme: what a theme picks its scheme
    // by)
    pub use kompoz_ui::platform::is_system_in_dark_theme;
    // (stage 20) KompozR's own: whether the dark theme is the desktop's setting (Yurt's), the app's own hidden there
    pub use kompoz_ui::platform::is_dark_theme_system_setting;
    // (stage 20) KompozR's own: the app's night mode, AppCompat's `setDefaultNightMode` — what
    // `is_system_in_dark_theme` and the platform's own UI (context menus, frames, system bars) follow
    pub use kompoz_ui::night_mode::{NightMode, default_night_mode, set_default_night_mode};
    pub use kompoz_ui::semantics::Role;
    // (a layer's transform origin, Compose's androidx.compose.ui.graphics.TransformOrigin: `scaleIn(transformOrigin =
    // TransformOrigin(0f, 0f))`)
    pub use kompoz_ui::layout::TransformOrigin;
    // (the state-based text fields, Compose's androidx.compose.foundation.text; the keyboard's options, its
    // androidx.compose.ui.text.input)
    pub use kompoz_foundation::text::{BasicSecureTextField, BasicTextField, TextFieldDecorator};
    pub use kompoz_ui::platform::{ImeAction, KeyboardCapitalization, KeyboardType};
    // (typed text without a text field: a text input session of one's own, Compose's
    // androidx.compose.ui.text.input.TextInputService, LocalTextInputService and ImeOptions; a pointer input's
    // scope, for its type written)
    pub use kompoz_ui::input::PointerInputScope;
    pub use kompoz_ui::platform::{ImeOptions, TextEditState};
    pub use kompoz_ui::text_input::{LocalTextInputService, TextInputService, TextInputSession};
    // (WP4a: tooling preview) (Compose's androidx.compose.ui.tooling.preview: `LoremIpsum().values.first()` in the
    // samples)
    pub use kompoz_ui::tooling::preview::{CollectionPreviewParameterProvider, LoremIpsum};
}
