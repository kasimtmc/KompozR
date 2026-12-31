//! What the Linux platforms (Wayland, X11) and the KompozR libraries' Linux backends share: the kernel's facilities
//! as safe functions ([`sys`]: `unix::sys`'s and Linux's own), KompozR's own D-Bus client ([`dbus`]) and (stage 21)
//! the X11 desktop's XSETTINGS as the X11 platform read them ([`xsettings`]). (The core HTTP layer's client, libcurl,
//! is kompoz-net's.)

pub mod dbus;
pub mod sys;
pub mod xsettings;
