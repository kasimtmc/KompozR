//! What the Linux platforms (Wayland, X11) and the KompozR libraries' Linux backends share: the kernel's facilities
//! as safe functions ([`sys`]: `unix::sys`'s and Linux's own) and KompozR's own D-Bus client ([`dbus`]). (The core
//! HTTP layer's client, libcurl, is kompoz-net's.)

pub mod dbus;
pub mod sys;
