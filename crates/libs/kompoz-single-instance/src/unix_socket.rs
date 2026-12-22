//! A single instance's launches over a Unix socket: on Linux without a session bus an abstract one (no file left
//! behind; its name the app's id and the user's id, a launch of another user refused by its credentials), on macOS
//! one in the user's own temporary directory (`$TMPDIR`), a lock file keeping two first launches apart while they
//! claim it. The first listens on a thread of its own; a later launch writes itself ([`super::encode`]) and closes.

#![allow(unsafe_code)]

use crate::{Claim, MAX_MESSAGE, channel_name, decode, deliver, encode};
use kompoz_platform_sys::system::log;
use kompoz_ui::single_instance::SecondInstance;
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

/// How long a launch waits on the first, and the first on a launch's bytes.
const PATIENCE: Duration = Duration::from_secs(5);

/// The user's id.
fn uid() -> u32 {
    // SAFETY: geteuid has no preconditions and can't fail.
    unsafe { libc::geteuid() }
}

/// Whether `stream`'s other end is this user's (Linux's `SO_PEERCRED`, macOS's `getpeereid`).
fn same_user(stream: &UnixStream) -> bool {
    use std::os::fd::AsRawFd;
    #[cfg(target_os = "linux")]
    {
        let mut cred = libc::ucred { pid: 0, uid: u32::MAX, gid: 0 };
        let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
        // SAFETY: `cred` and `len` are valid for the call; SO_PEERCRED fills a ucred.
        let r = unsafe {
            libc::getsockopt(
                stream.as_raw_fd(),
                libc::SOL_SOCKET,
                libc::SO_PEERCRED,
                (&mut cred as *mut libc::ucred).cast(),
                &mut len,
            )
        };
        r == 0 && cred.uid == uid()
    }
    #[cfg(not(target_os = "linux"))]
    {
        let (mut peer, mut group) = (u32::MAX, 0);
        // SAFETY: both pointers are valid for the call.
        let r = unsafe { libc::getpeereid(stream.as_raw_fd(), &mut peer, &mut group) };
        r == 0 && peer == uid()
    }
}

/// The first's listener: each launch read (at most [`MAX_MESSAGE`] bytes, a few seconds) and delivered, one of
/// another user or not a launch dropped.
fn serve(listener: UnixListener) {
    let spawned = std::thread::Builder::new().name("kompoz-instance".into()).spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else { continue };
            if !same_user(&stream) {
                continue;
            }
            let _ = stream.set_read_timeout(Some(PATIENCE));
            let mut bytes = Vec::new();
            if stream.take(MAX_MESSAGE as u64).read_to_end(&mut bytes).is_ok()
                && let Some(instance) = decode(&bytes)
            {
                deliver(instance);
            }
        }
    });
    if spawned.is_err() {
        log("kompoz: single instance: no thread to hear the later launches on");
    }
}

/// This launch written to the first, over `stream`; whether it was.
fn hand_over(mut stream: &UnixStream, launch: &SecondInstance) -> bool {
    let _ = stream.set_write_timeout(Some(PATIENCE));
    stream.write_all(&encode(launch)).is_ok() && stream.shutdown(std::net::Shutdown::Write).is_ok()
}

/// (Linux, without a session bus) The claim on an abstract socket named for the app's id and the user.
#[cfg(target_os = "linux")]
pub(crate) fn claim_abstract(app_id: &str, launch: &SecondInstance) -> Claim {
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::net::SocketAddr;
    let name = format!("kompoz-instance-{}-{}", channel_name(app_id), uid());
    let Ok(address) = SocketAddr::from_abstract_name(name.as_bytes()) else { return Claim::First };
    match UnixListener::bind_addr(&address) {
        Ok(listener) => {
            serve(listener);
            Claim::First
        }
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => match UnixStream::connect_addr(&address) {
            Ok(stream) if hand_over(&stream, launch) => Claim::HandedOver,
            _ => {
                log("kompoz: single instance: the app runs, but didn't take this launch: running as another");
                Claim::First
            }
        },
        Err(e) => {
            log(&format!("kompoz: single instance: no socket ({e}): running as another instance"));
            Claim::First
        }
    }
}

/// (macOS, and a launch of a bundle's binary by hand) The claim on a socket in the user's temporary directory: a lock
/// held while it is made; a socket left by a first that ended (nothing answers it) taken over.
#[cfg(target_os = "macos")]
pub(crate) fn claim_path(app_id: &str, launch: &SecondInstance) -> Claim {
    use std::os::fd::AsRawFd;
    // (A socket's path is at most 104 bytes with its NUL, and the temporary directory's is some 50 (more on CI's
    // runners): the name is the id's hash alone; a temporary directory too long for even that gives /tmp, the
    // name the user's too there — the socket's peers are checked to be the user's either way.)
    let id = channel_name(app_id);
    let hash = id.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    let mut dir = std::env::temp_dir();
    let mut name = format!("kompoz-{hash:016x}");
    if dir.as_os_str().len() + name.len() + ".sock".len() + 2 > 104 {
        dir = std::path::PathBuf::from("/tmp");
        name = format!("kompoz-{}-{hash:016x}", uid());
    }
    let socket = dir.join(format!("{name}.sock"));
    let lock_path = dir.join(format!("{name}.lock"));
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(&lock_path);
    let lock = match lock {
        Ok(f) => f,
        Err(e) => {
            log(&format!("kompoz: single instance: no lock file ({e}): running as another instance"));
            return Claim::First;
        }
    };
    // SAFETY: a file descriptor of ours; flock blocks until the claim of another launch is made.
    unsafe { libc::flock(lock.as_raw_fd(), libc::LOCK_EX) };
    if let Ok(stream) = UnixStream::connect(&socket) {
        return if hand_over(&stream, launch) { Claim::HandedOver } else { Claim::First };
    }
    let _ = std::fs::remove_file(&socket);
    match UnixListener::bind(&socket) {
        Ok(listener) => serve(listener),
        Err(e) => log(&format!("kompoz: single instance: no socket ({e}): later launches won't be heard")),
    }
    // (the lock let go as `lock` closes: the claim is made)
    Claim::First
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The claim of the platform's socket (Linux's abstract one, macOS's in the temporary directory).
    fn claim_here(id: &str, launch: &SecondInstance) -> Claim {
        #[cfg(target_os = "linux")]
        return claim_abstract(id, launch);
        #[cfg(target_os = "macos")]
        return claim_path(id, launch);
    }

    /// The first launch hears a later one over the socket (an id of the test's own: no app's).
    #[test]
    fn a_later_launch_is_heard_over_the_socket() {
        let _serial = kompoz_ui::single_instance::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let id = format!("dev.kompozr.test.instance{}", std::process::id());
        let first = SecondInstance { args: vec!["app".into()], ..Default::default() };
        assert_eq!(claim_here(&id, &first), Claim::First);
        let later = SecondInstance {
            args: vec!["app".into(), "file.txt".into()],
            cwd: "/tmp".into(),
            activation_token: Some("token".into()),
        };
        assert_eq!(claim_here(&id, &later), Claim::HandedOver);
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut heard = Vec::new();
        while heard.is_empty() && std::time::Instant::now() < deadline {
            heard = kompoz_ui::single_instance::take();
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(heard, vec![later]);
    }
}
