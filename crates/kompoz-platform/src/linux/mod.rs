//! KompozR's Linux platforms — Wayland ([`wayland`]) and X11 ([`x11`]) — and what they share: the kernel's facilities
//! as safe functions ([`sys`]), the event loop ([`event_loop`]), keyboards through xkbcommon ([`xkb`]), the desktop's
//! links, dropped files and services ([`desktop`]: [`DesktopServices`](desktop::DesktopServices), what a platform
//! runs them with), and what those are made of: our own D-Bus client ([`dbus`]), the settings portal ([`portal`]),
//! the screen readers' AT-SPI bridge ([`atspi`]), the wallpaper's colors ([`wallpaper`]), a microphone and a camera
//! ([`media`]); the images' HTTP client, libcurl ([`curl`]). (The media player's engine, GStreamer, and the media
//! controls, MPRIS, are the media libraries' since stage 20: kompoz-media, kompoz-media-control.)

pub mod atspi;
pub mod authentication;
pub mod camera;
pub mod desktop;
pub mod event_loop;
pub mod file_chooser;
pub mod haptics;
pub mod media;
pub mod notifications;
pub mod portal;
// (stage 19 E) The secret store: the Secret Service over D-Bus.
pub mod secret_service;
pub mod shell;
pub mod status_notifier;
// (stage 19) The storage volumes: the mount table's.
pub mod storage_volumes;
pub use crate::transfer; // (shared with Windows: the crate's own)
// (kompoz-platform-sys's: what the KompozR libraries' Linux backends use too)
pub use kompoz_platform_sys::linux::{curl, dbus, sys};
pub mod wallpaper;
pub mod wayland;
pub mod webview;
pub mod x11;
pub mod xkb;
