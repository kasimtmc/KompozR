//! What the Linux platforms need of the kernel and the C library besides what Android shares with them
//! ([`crate::unix::sys`], re-exported here: eventfds, timerfds, `poll`, the monotonic clock, pipes, `dlopen`), as safe
//! functions over libc (with that one, the only modules of the crate with `unsafe` code besides the FFI modules):
//! memfds and mappings (shared memory for the compositor, a keymap handed over), V4L2's capability query (a camera
//! looked for), SIGINT and SIGTERM turned into a quit, file descriptors passed over Unix sockets (D-Bus's). (inotify,
//! which Android shares, is `unix::sys`'s.)
//!
//! Every `unsafe` block says why it holds.

#![allow(unsafe_code)]

pub use crate::unix::sys::*;

use crate::unix::sys::{check, owned, write_eventfd};
use std::ffi::{CString, c_void};
use std::io;
use std::os::fd::{AsRawFd, BorrowedFd, OwnedFd, RawFd};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

// ---- Shared memory, mappings ------------------------------------------------------------------------------------

/// An anonymous file in memory (`memfd_create`, closed on exec, sealable), of no size yet (`File::set_len` sizes it):
/// shared memory to hand a compositor.
pub fn memfd(name: &str) -> io::Result<OwnedFd> {
    let name = CString::new(name).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: `name` is a valid C string; the flags are memfd_create's.
    owned(unsafe { libc::memfd_create(name.as_ptr(), libc::MFD_CLOEXEC | libc::MFD_ALLOW_SEALING) })
}

/// A file mapped into memory, unmapped when dropped.
pub struct Mmap {
    ptr: *mut c_void,
    len: usize,
}

impl Mmap {
    /// `len` bytes of `fd` from its start, shared with whoever else maps it (writable or not).
    pub fn shared(fd: BorrowedFd<'_>, len: usize, writable: bool) -> io::Result<Mmap> {
        let protection = if writable { libc::PROT_READ | libc::PROT_WRITE } else { libc::PROT_READ };
        Mmap::map(fd, len, protection, libc::MAP_SHARED)
    }

    /// `len` bytes of `fd` from its start, read only, private (a keymap handed over: Wayland's needs MAP_PRIVATE).
    pub fn private_read(fd: BorrowedFd<'_>, len: usize) -> io::Result<Mmap> {
        Mmap::map(fd, len, libc::PROT_READ, libc::MAP_PRIVATE)
    }

    fn map(fd: BorrowedFd<'_>, len: usize, protection: libc::c_int, flags: libc::c_int) -> io::Result<Mmap> {
        if len == 0 {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        // SAFETY: a new mapping of an open fd at an address the kernel picks: nothing existing is touched.
        let ptr = unsafe { libc::mmap(std::ptr::null_mut(), len, protection, flags, fd.as_raw_fd(), 0) };
        if ptr == libc::MAP_FAILED {
            return Err(io::Error::last_os_error());
        }
        Ok(Mmap { ptr, len })
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Its bytes. (Another process may write a shared mapping meanwhile: what is read is what was there.)
    pub fn as_slice(&self) -> &[u8] {
        // SAFETY: the mapping is `len` readable bytes for as long as `self` lives.
        unsafe { std::slice::from_raw_parts(self.ptr.cast(), self.len) }
    }

    /// Its bytes to write (a mapping made writable; else writing them faults).
    pub fn as_mut_slice(&mut self) -> &mut [u8] {
        // SAFETY: the mapping is `len` bytes for as long as `self` lives, borrowed mutably once.
        unsafe { std::slice::from_raw_parts_mut(self.ptr.cast(), self.len) }
    }
}

impl Drop for Mmap {
    fn drop(&mut self) {
        // SAFETY: the mapping made by `map`, not unmapped before; no slice of it outlives `self`.
        unsafe { libc::munmap(self.ptr, self.len) };
    }
}

// ---- V4L2 ---------------------------------------------------------------------------------------------------------

/// `struct v4l2_capability` (linux/videodev2.h), what VIDIOC_QUERYCAP fills.
#[repr(C)]
struct V4l2Capability {
    driver: [u8; 16],
    card: [u8; 32],
    bus_info: [u8; 32],
    version: u32,
    capabilities: u32,
    device_caps: u32,
    reserved: [u32; 3],
}

const V4L2_CAP_VIDEO_CAPTURE: u32 = 0x0000_0001;
const V4L2_CAP_DEVICE_CAPS: u32 = 0x8000_0000;

/// Whether the V4L2 device open as `fd` captures video (its own capabilities where it tells them apart from its
/// driver's); an error if it is no V4L2 device.
pub fn v4l2_captures_video(fd: BorrowedFd<'_>) -> io::Result<bool> {
    let mut caps = V4l2Capability {
        driver: [0; 16],
        card: [0; 32],
        bus_info: [0; 32],
        version: 0,
        capabilities: 0,
        device_caps: 0,
        reserved: [0; 3],
    };
    let request = libc::_IOR::<V4l2Capability>(b'V' as u32, 0);
    // SAFETY: VIDIOC_QUERYCAP writes one v4l2_capability, `caps` (repr(C), the kernel's layout); the fd is open.
    check(unsafe { libc::ioctl(fd.as_raw_fd(), request, &mut caps as *mut V4l2Capability) })?;
    let caps = if caps.capabilities & V4L2_CAP_DEVICE_CAPS != 0 { caps.device_caps } else { caps.capabilities };
    Ok(caps & V4L2_CAP_VIDEO_CAPTURE != 0)
}

// ---- Signals ----------------------------------------------------------------------------------------------------

static QUIT_SIGNALLED: AtomicBool = AtomicBool::new(false);
static SIGNAL_WAKE_FD: AtomicI32 = AtomicI32::new(-1);

/// SIGINT and SIGTERM's handler: async-signal-safe (an atomic store and a write).
extern "C" fn on_quit_signal(_: libc::c_int) {
    QUIT_SIGNALLED.store(true, Ordering::SeqCst);
    let fd = SIGNAL_WAKE_FD.load(Ordering::SeqCst);
    if fd >= 0 {
        let _ = write_eventfd(fd, 1);
    }
}

/// SIGINT and SIGTERM (Ctrl+C in a terminal, a service stopping it) as a quit, as SDL takes them: the app
/// writes its state on its way out. The handler sets a flag ([`take_quit_signal`]) and writes `wake_fd` (the loop's
/// eventfd, which must stay open while the handler is installed).
pub fn quit_on_signals(wake_fd: RawFd) -> io::Result<()> {
    SIGNAL_WAKE_FD.store(wake_fd, Ordering::SeqCst);
    // SAFETY: a zeroed sigaction is a valid one to fill (no handler, no flags, an empty mask).
    let mut action: libc::sigaction = unsafe { std::mem::zeroed() };
    action.sa_sigaction = on_quit_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
    action.sa_flags = libc::SA_RESTART;
    // SAFETY: `sa_mask` is the action's own signal set.
    unsafe { libc::sigemptyset(&mut action.sa_mask) };
    for signal in [libc::SIGINT, libc::SIGTERM] {
        // SAFETY: a valid action whose handler only stores an atomic and writes an fd (async-signal-safe); the old
        // action isn't asked for.
        check(unsafe { libc::sigaction(signal, &action, std::ptr::null_mut()) })?;
    }
    Ok(())
}

/// The wake fd the signal handler writes no longer (the loop's going): its signals still set the flag.
pub fn forget_signal_wake_fd(wake_fd: RawFd) {
    let _ = SIGNAL_WAKE_FD.compare_exchange(wake_fd, -1, Ordering::SeqCst, Ordering::SeqCst);
}

/// Whether SIGINT or SIGTERM came since this was last asked.
pub fn take_quit_signal() -> bool {
    QUIT_SIGNALLED.swap(false, Ordering::SeqCst)
}

/// Sends `signal` to this process (tests: a SIGTERM as a service manager would send it).
pub fn raise(signal: libc::c_int) -> io::Result<()> {
    // SAFETY: raise only delivers the signal to this thread, its handler (ours, or the default) runs.
    check(unsafe { libc::raise(signal) })?;
    Ok(())
}

// ---- File systems -----------------------------------------------------------------------------------------------

/// (stage 19) A file system's size and the space free for the app (not root's reserve), bytes (`statvfs`).
// (`fsblkcnt_t` and `c_ulong` are 32 bits on 32-bit targets: the conversions are no-ops only on 64-bit ones.)
#[allow(clippy::useless_conversion)]
pub fn file_system_space(path: &str) -> io::Result<(u64, u64)> {
    let path = CString::new(path).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
    // SAFETY: a zeroed statvfs is a valid one to fill.
    let mut s: libc::statvfs = unsafe { std::mem::zeroed() };
    // SAFETY: `path` is a valid C string, `s` a statvfs to write.
    check(unsafe { libc::statvfs(path.as_ptr(), &mut s) })?;
    let unit = u64::from(s.f_frsize).max(1);
    Ok((u64::from(s.f_blocks) * unit, u64::from(s.f_bavail) * unit))
}

/// (stage 19) Waits until `fd` has an exceptional condition (`POLLPRI`, `POLLERR`: what the kernel raises on
/// `/proc/self/mountinfo` as the mounts change) or `wake` is readable: whether `fd`'s came. A signal ends the wait early
/// (false).
pub fn wait_priority(fd: BorrowedFd<'_>, wake: BorrowedFd<'_>) -> io::Result<bool> {
    let mut raw = [
        libc::pollfd { fd: fd.as_raw_fd(), events: libc::POLLPRI | libc::POLLERR, revents: 0 },
        libc::pollfd { fd: wake.as_raw_fd(), events: libc::POLLIN, revents: 0 },
    ];
    // SAFETY: `raw` is two valid pollfd structs; poll writes only their revents.
    let n = unsafe { libc::poll(raw.as_mut_ptr(), 2, -1) };
    if n < 0 {
        let e = io::Error::last_os_error();
        return if e.kind() == io::ErrorKind::Interrupted { Ok(false) } else { Err(e) };
    }
    Ok(raw[0].revents & (libc::POLLPRI | libc::POLLERR) != 0)
}

// ---- File descriptors over Unix sockets ---------------------------------------------------------------------------

/// (stage 21) The most file descriptors one call of [`send_with_fds`] passes, and [`recv_with_fds`] takes (the
/// kernel's `SCM_MAX_FD`).
pub const MAX_PASSED_FDS: usize = 253;

/// (stage 21) `bytes` written to the Unix socket `socket` with `fds` passed alongside them (`sendmsg`, `SCM_RIGHTS`:
/// the peer receives its own copies with the first of these bytes): how many bytes went (the rest is the caller's to
/// write, without the descriptors again).
pub fn send_with_fds(socket: BorrowedFd<'_>, bytes: &[u8], fds: &[BorrowedFd<'_>]) -> io::Result<usize> {
    if fds.len() > MAX_PASSED_FDS {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "too many file descriptors for one message"));
    }
    let raw: Vec<libc::c_int> = fds.iter().map(|f| f.as_raw_fd()).collect();
    let data_len = std::mem::size_of_val(raw.as_slice());
    // SAFETY: CMSG_SPACE only computes a size.
    let space = unsafe { libc::CMSG_SPACE(data_len as u32) } as usize;
    // (u64s: the control buffer aligned as a cmsghdr wants)
    let mut control = vec![0u64; space.div_ceil(8).max(1)];
    let mut iov = libc::iovec { iov_base: bytes.as_ptr() as *mut c_void, iov_len: bytes.len() };
    // SAFETY: a zeroed msghdr is a valid empty one.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    if !raw.is_empty() {
        msg.msg_control = control.as_mut_ptr() as *mut c_void;
        msg.msg_controllen = space as _;
        // SAFETY: `msg` has a control buffer of `space` bytes: room for one header and `data_len` bytes of data.
        let header = unsafe { libc::CMSG_FIRSTHDR(&msg) };
        // SAFETY: `header` points into `control` (CMSG_FIRSTHDR of a buffer big enough is never null), and its data
        // has room for `raw` (CMSG_SPACE of its length).
        unsafe {
            (*header).cmsg_level = libc::SOL_SOCKET;
            (*header).cmsg_type = libc::SCM_RIGHTS;
            (*header).cmsg_len = libc::CMSG_LEN(data_len as u32) as _;
            std::ptr::copy_nonoverlapping(raw.as_ptr() as *const u8, libc::CMSG_DATA(header), data_len);
        }
    }
    loop {
        // SAFETY: `msg` points at `iov` (the caller's bytes, only read) and `control`, both alive for the call.
        let n = unsafe { libc::sendmsg(socket.as_raw_fd(), &msg, libc::MSG_NOSIGNAL) };
        if n >= 0 {
            return Ok(n as usize);
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    }
}

/// (stage 21) What is there on the Unix socket `socket`, read into `buf` (`recvmsg`): how many bytes (0: the peer
/// closed it); the file descriptors passed with them appended to `fds` (close on exec).
pub fn recv_with_fds(socket: BorrowedFd<'_>, buf: &mut [u8], fds: &mut Vec<OwnedFd>) -> io::Result<usize> {
    let data_len = MAX_PASSED_FDS * std::mem::size_of::<libc::c_int>();
    // SAFETY: CMSG_SPACE only computes a size.
    let space = unsafe { libc::CMSG_SPACE(data_len as u32) } as usize;
    let mut control = vec![0u64; space.div_ceil(8)];
    let mut iov = libc::iovec { iov_base: buf.as_mut_ptr() as *mut c_void, iov_len: buf.len() };
    // SAFETY: a zeroed msghdr is a valid empty one.
    let mut msg: libc::msghdr = unsafe { std::mem::zeroed() };
    msg.msg_iov = &mut iov;
    msg.msg_iovlen = 1;
    msg.msg_control = control.as_mut_ptr() as *mut c_void;
    msg.msg_controllen = space as _;
    let n = loop {
        // SAFETY: `msg` points at `buf` and `control`, both writable and alive for the call.
        let n = unsafe { libc::recvmsg(socket.as_raw_fd(), &mut msg, libc::MSG_CMSG_CLOEXEC) };
        if n >= 0 {
            break n as usize;
        }
        let e = io::Error::last_os_error();
        if e.kind() != io::ErrorKind::Interrupted {
            return Err(e);
        }
    };
    // SAFETY: `msg`'s control buffer was filled by recvmsg (its msg_controllen says how much of it).
    let mut header = unsafe { libc::CMSG_FIRSTHDR(&msg) };
    while !header.is_null() {
        // SAFETY: a header CMSG_FIRSTHDR or CMSG_NXTHDR gave is within the filled control buffer.
        let (level, kind, len) = unsafe { ((*header).cmsg_level, (*header).cmsg_type, (*header).cmsg_len as usize) };
        if level == libc::SOL_SOCKET && kind == libc::SCM_RIGHTS {
            // SAFETY: as above; CMSG_LEN only computes a size.
            let (data, start) = unsafe { (libc::CMSG_DATA(header), libc::CMSG_LEN(0) as usize) };
            let count = len.saturating_sub(start) / std::mem::size_of::<libc::c_int>();
            for i in 0..count {
                // SAFETY: the data holds `count` ints (the header's length says so), perhaps unaligned.
                let fd = unsafe { std::ptr::read_unaligned((data as *const libc::c_int).add(i)) };
                if let Ok(fd) = owned(fd) {
                    fds.push(fd);
                }
            }
        }
        // SAFETY: `header` is a header of `msg`'s control buffer.
        header = unsafe { libc::CMSG_NXTHDR(&msg, header) };
    }
    Ok(n)
}
