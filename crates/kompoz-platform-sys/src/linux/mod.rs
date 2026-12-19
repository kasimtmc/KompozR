//! What the Linux platforms (Wayland, X11) and the KompozR libraries' Linux backends share: the kernel's facilities
//! as safe functions ([`sys`]: `unix::sys`'s and Linux's own), KompozR's own D-Bus client ([`dbus`]) and the HTTP
//! client, libcurl ([`curl`]).

pub mod curl;
pub mod dbus;
pub mod sys;
