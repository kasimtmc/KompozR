//! The system's cryptographic randomness (the `random` feature, `sign`'s too: new keys, signify's salt, the WebSocket
//! handshake's key and frame masks), with no dependency: each system's own call.

use std::io;

/// Fills `buf` with random bytes from the system's generator.
pub fn fill(buf: &mut [u8]) -> io::Result<()> {
    imp::fill(buf)
}

#[cfg(any(target_os = "linux", target_os = "android"))]
mod imp {
    use std::io;

    unsafe extern "C" {
        // glibc 2.25+, musl 1.1.20+, bionic (API 28+; KompozR's Android minimum is 29).
        fn getrandom(buf: *mut u8, len: usize, flags: u32) -> isize;
    }

    pub(super) fn fill(mut buf: &mut [u8]) -> io::Result<()> {
        while !buf.is_empty() {
            // Blocks only until the kernel's pool was first seeded (flags 0), then never.
            let n = unsafe { getrandom(buf.as_mut_ptr(), buf.len(), 0) };
            if n < 0 {
                let error = io::Error::last_os_error();
                if error.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(error);
            }
            buf = &mut buf[n as usize..];
        }
        Ok(())
    }
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
mod imp {
    use std::io;

    #[link(name = "Security", kind = "framework")]
    unsafe extern "C" {
        fn SecRandomCopyBytes(rnd: *const std::ffi::c_void, count: usize, bytes: *mut u8) -> i32;
    }

    pub(super) fn fill(buf: &mut [u8]) -> io::Result<()> {
        // kSecRandomDefault is NULL.
        let status = unsafe { SecRandomCopyBytes(std::ptr::null(), buf.len(), buf.as_mut_ptr()) };
        if status == 0 { Ok(()) } else { Err(io::Error::other(format!("SecRandomCopyBytes failed ({status})"))) }
    }
}

#[cfg(windows)]
mod imp {
    use std::io;

    const BCRYPT_USE_SYSTEM_PREFERRED_RNG: u32 = 2;

    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(algorithm: *mut std::ffi::c_void, buf: *mut u8, len: u32, flags: u32) -> i32;
    }

    pub(super) fn fill(buf: &mut [u8]) -> io::Result<()> {
        for chunk in buf.chunks_mut(u32::MAX as usize) {
            let status = unsafe {
                BCryptGenRandom(
                    std::ptr::null_mut(),
                    chunk.as_mut_ptr(),
                    chunk.len() as u32,
                    BCRYPT_USE_SYSTEM_PREFERRED_RNG,
                )
            };
            if status != 0 {
                return Err(io::Error::other(format!("BCryptGenRandom failed (NTSTATUS {status:#x})")));
            }
        }
        Ok(())
    }
}

#[cfg(all(unix, not(any(target_os = "linux", target_os = "android", target_os = "macos", target_os = "ios"))))]
mod imp {
    use std::io::{self, Read};

    pub(super) fn fill(buf: &mut [u8]) -> io::Result<()> {
        std::fs::File::open("/dev/urandom")?.read_exact(buf)
    }
}

#[cfg(not(any(unix, windows)))]
mod imp {
    use std::io;

    pub(super) fn fill(_: &mut [u8]) -> io::Result<()> {
        Err(io::Error::new(io::ErrorKind::Unsupported, "no system randomness on this platform"))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn fills_with_different_bytes_each_time() {
        let (mut a, mut b) = ([0u8; 64], [0u8; 64]);
        super::fill(&mut a).unwrap();
        super::fill(&mut b).unwrap();
        assert_ne!(a, b);
        assert_ne!(a, [0; 64]);
    }
}
