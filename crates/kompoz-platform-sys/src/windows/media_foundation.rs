//! Media Foundation started once per process: what the camera (the platform's) and the media engine (kompoz-media's)
//! both need before their first Media Foundation call.

#![allow(unsafe_code)]

use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Media::MediaFoundation::{MF_VERSION, MFSTARTUP_FULL, MFStartup};
use windows::Win32::System::Com::CoIncrementMTAUsage;

/// Media Foundation started (and every thread without COM of its own in the process's multithreaded apartment: the
/// engine's callbacks, the render and reader threads, a test's main thread), or why not (logged once).
pub fn media_foundation() -> Result<(), &'static str> {
    static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
    let started = STARTED.get_or_init(|| {
        // SAFETY: plain calls; the MTA's usage cookie is kept for the process's life (never decremented).
        unsafe {
            CoIncrementMTAUsage().map_err(|e| format!("no COM ({e})"))?;
            MFStartup(MF_VERSION, MFSTARTUP_FULL).map_err(|e| format!("Media Foundation didn't start ({e})"))
        }
    });
    match started {
        Ok(()) => Ok(()),
        Err(why) => {
            static TOLD: AtomicBool = AtomicBool::new(false);
            if !TOLD.swap(true, Ordering::Relaxed) {
                crate::system::log(&format!("kompoz: media: {why}: players and cameras can't work"));
            }
            Err(why)
        }
    }
}
