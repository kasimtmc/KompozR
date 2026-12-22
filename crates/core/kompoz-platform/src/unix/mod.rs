//! What KompozR's Linux and Android platforms share of the Linux kernel and its C libraries (glibc's, bionic's):
//! eventfds, timerfds, `poll`, the monotonic clock, pipes, `dlopen`, inotify ([`sys`]), the waker an eventfd makes
//! ([`waker`]) — both kompoz-platform-sys's, which the KompozR libraries' backends use too. Linux's own (memfds,
//! V4L2, signals) and its event loop are in `linux`.

pub use kompoz_platform_sys::unix::{sys, waker};
