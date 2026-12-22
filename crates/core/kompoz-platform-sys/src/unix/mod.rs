//! What KompozR's Linux and Android platforms share of the Linux kernel and its C libraries (glibc's, bionic's):
//! eventfds, timerfds, `poll`, the monotonic clock, pipes, `dlopen`, inotify ([`sys`]) and the waker an eventfd
//! makes ([`waker`]). Linux's own (memfds, V4L2, signals) are in `linux::sys`.

pub mod sys;
pub mod waker;
