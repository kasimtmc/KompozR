//! What KompozR's Linux and Android platforms share of the Linux kernel and its C libraries (glibc's, bionic's):
//! eventfds, timerfds, `poll`, the monotonic clock, pipes, `dlopen`, inotify ([`sys`]), the waker an eventfd makes
//! ([`waker`]) and folders watched with inotify ([`folder_watch`]). Linux's own (memfds, V4L2, signals) and its
//! event loop are in `linux`.

pub mod folder_watch;
pub mod sys;
pub mod waker;
