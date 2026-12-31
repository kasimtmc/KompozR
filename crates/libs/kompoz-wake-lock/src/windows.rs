//! (stage 21) A wake lock on Windows ([`PowerRequests`]): a power request (`PowerCreateRequest` with the reason as
//! its simple string, `PowerSetRequest` of `PowerRequestSystemRequired`), cleared and closed to release it. It does
//! what `SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)` does — the system doesn't sleep on its own,
//! the display may turn off — held by its handle instead of by the thread that set it (a lock may be released on
//! another thread, or outlive the one that took it), and its reason shows in `powercfg /requests`.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{HeldWakeLock, WakeLockBackend, WakeLockError};
use kompoz_platform_sys::windows::sys::wide;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::Power::{
    PowerClearRequest, PowerCreateRequest, PowerRequestSystemRequired, PowerSetRequest,
};
use windows::Win32::System::SystemServices::POWER_REQUEST_CONTEXT_VERSION;
use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
use windows::core::PWSTR;

pub(crate) struct PowerRequests;

/// A power request set: its handle.
struct Held(HANDLE);

// SAFETY: a power request's handle is a kernel object's, usable from any thread of the process.
unsafe impl Send for Held {}

impl HeldWakeLock for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: the handle is this guard's own (PowerCreateRequest's), its request set; cleared, then closed once.
        unsafe {
            let _ = PowerClearRequest(self.0, PowerRequestSystemRequired);
            let _ = CloseHandle(self.0);
        }
    }
}

impl WakeLockBackend for PowerRequests {
    fn is_available(&self) -> bool {
        true
    }

    fn acquire(&self, reason: &str) -> Result<Box<dyn HeldWakeLock>, WakeLockError> {
        let mut text = wide(reason);
        let context = REASON_CONTEXT {
            Version: POWER_REQUEST_CONTEXT_VERSION,
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(text.as_mut_ptr()) },
        };
        // SAFETY: the context and its string (NUL-ended, `text`) outlive the call, which copies the string.
        let handle = unsafe { PowerCreateRequest(&context) }
            .map_err(|e| WakeLockError::Failed(format!("PowerCreateRequest: {e}")))?;
        // SAFETY: the request just created.
        if let Err(e) = unsafe { PowerSetRequest(handle, PowerRequestSystemRequired) } {
            // SAFETY: the request just created, not set: closed once.
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Err(WakeLockError::Failed(format!("PowerSetRequest: {e}")));
        }
        Ok(Box::new(Held(handle)))
    }
}
