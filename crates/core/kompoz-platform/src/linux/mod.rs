//! KompozR's Linux platforms — Wayland ([`wayland`]) and X11 ([`x11`]) — and what they share: the kernel's facilities
//! as safe functions ([`sys`]), the event loop ([`event_loop`]), keyboards through xkbcommon ([`xkb`]), the desktop's
//! links, dropped files and services ([`desktop`]: [`DesktopServices`](desktop::DesktopServices), what a platform
//! runs them with), and what those are made of: our own D-Bus client ([`dbus`]), the settings portal ([`portal`]),
//! the screen readers' AT-SPI bridge ([`atspi`]), a microphone and a camera ([`media`]), the system's time zone
//! followed ([`zone_watch`]); the images' HTTP client, libcurl ([`curl`]). (The media player's engine, GStreamer, and the media
//! controls, MPRIS, are the media libraries' since stage 20: kompoz-media, kompoz-media-control; the wallpaper's colors the
//! library kompoz-wallpaper-color-scheme'.)

pub mod atspi;
pub mod dbusmenu;
pub mod desktop;
pub mod event_loop;
pub(crate) mod event_time;
pub mod global_menu;
pub mod media;
pub mod pointer_settings;
pub mod portal;
pub mod shell;
pub use crate::transfer; // (shared with Windows: the crate's own)
// (kompoz-platform-sys's: what the KompozR libraries' Linux backends use too)
pub use kompoz_platform_sys::linux::{curl, dbus, sys};
pub mod wayland;
pub mod x11;
pub mod xkb;
pub mod zone_watch;
