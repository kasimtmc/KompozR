//! (stage 21) A wake lock on macOS ([`PowerAssertions`]): an IOKit power assertion
//! (`IOPMAssertionCreateWithName` of `kIOPMAssertionTypePreventUserIdleSystemSleep`, level on, named by the
//! reason: what `pmset -g assertions` and Activity Monitor's "Preventing Sleep" show), released by
//! `IOPMAssertionRelease`. The display may still sleep, as with Android's partial wake lock.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{HeldWakeLock, WakeLockBackend, WakeLockError};
use objc2_core_foundation::CFString;

/// `kIOPMAssertionLevelOn`.
const LEVEL_ON: u32 = 255;
/// `kIOReturnSuccess`.
const SUCCESS: i32 = 0;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPMAssertionCreateWithName(
        assertion_type: *const CFString,
        level: u32,
        name: *const CFString,
        id: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(id: u32) -> i32;
}

pub(crate) struct PowerAssertions;

/// An assertion held: its id.
struct Held(u32);

impl HeldWakeLock for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the id is this guard's own assertion's, released once.
        unsafe { IOPMAssertionRelease(self.0) };
    }
}

impl WakeLockBackend for PowerAssertions {
    fn is_available(&self) -> bool {
        true
    }

    fn acquire(&self, reason: &str) -> Result<Box<dyn HeldWakeLock>, WakeLockError> {
        let kind = CFString::from_str("PreventUserIdleSystemSleep");
        let name = CFString::from_str(reason);
        let mut id = 0u32;
        // SAFETY: both strings are alive for the call (IOKit retains what it keeps); `id` is written on success.
        let status = unsafe { IOPMAssertionCreateWithName(&*kind, LEVEL_ON, &*name, &mut id) };
        if status != SUCCESS {
            return Err(WakeLockError::Failed(format!("IOPMAssertionCreateWithName: error {status:#x}")));
        }
        Ok(Box::new(Held(id)))
    }
}
