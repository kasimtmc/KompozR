//! (stage 18) Where KompozR's own engine plays its sound on the web: an `AudioContext` per stream (web.js's
//! `soundOpen`), the engine's [`SoundFeed`] read at each turn of the platform's loop (the module has no threads:
//! [`SoundDevice::service`]) and scheduled on it as buffers one after another, [`AHEAD_S`] ahead. The clock is the
//! frame being heard: what was taken less what is scheduled and not played and the context's latency. While the page
//! is hidden (no animation frames, its timers slowed) the turns come from a worker's timer and the sound is scheduled
//! further ahead (web.js's `soundTicker`, `soundTarget`).

use super::sys;
use kompoz_media_engine::software_video::sound::{SoundDevice, SoundDeviceOpener, SoundFeed, SoundFormat};
use std::sync::Arc;

/// The fewest frames scheduled at once (smaller buffers cost more than they bring).
const LEAST_FRAMES: usize = 1024;

struct WebSoundDevice {
    handle: u32,
    feed: Arc<SoundFeed>,
    format: SoundFormat,
    running: bool,
    samples: Vec<f32>,
}

impl WebSoundDevice {
    fn latency_us(&self) -> i64 {
        (sys::sound_latency(self.handle) * 1e6) as i64
    }
}

impl SoundDevice for WebSoundDevice {
    fn set_running(&mut self, running: bool) {
        if running == self.running {
            return;
        }
        self.running = running;
        // (the clock stands at the frame heard: what is scheduled counted as the device's while paused)
        let ahead = sys::sound_ahead(self.handle).unwrap_or(0.0);
        self.feed.set_latency_us(self.latency_us() + (ahead * 1e6) as i64);
        sys::sound_run(self.handle, running);
        self.feed.set_running(running);
    }

    fn latency_us(&self) -> i64 {
        WebSoundDevice::latency_us(self)
    }

    fn format(&self) -> SoundFormat {
        self.format
    }

    fn service(&mut self) {
        if !self.running {
            return;
        }
        // (the context not running yet — the page's user hasn't allowed it —: nothing taken, the clock waits)
        let Some(ahead) = sys::sound_ahead(self.handle) else { return };
        let rate = f64::from(self.format.rate);
        let want = ((sys::sound_target() - ahead) * rate) as usize;
        if want < LEAST_FRAMES {
            return;
        }
        let c = self.format.channels;
        self.samples.resize(want * c, 0.0);
        let frames = self.feed.pull_scheduled(&mut self.samples, (ahead * rate) as i64);
        if frames > 0 {
            sys::sound_queue(self.handle, &self.samples[..frames * c], c);
        }
        self.feed.set_latency_us(self.latency_us());
    }

    fn flush(&mut self) {
        sys::sound_flush(self.handle);
    }
}

impl Drop for WebSoundDevice {
    fn drop(&mut self) {
        sys::sound_close(self.handle);
    }
}

/// The sound output of KompozR's own engine on the web.
pub(super) fn opener() -> SoundDeviceOpener {
    Arc::new(|format: SoundFormat, feed: Arc<SoundFeed>| {
        let format = SoundFormat { rate: format.rate, channels: format.channels.clamp(1, 2) };
        let handle = sys::sound_open(format.rate, format.channels as u32);
        if handle == 0 {
            return Err("no AudioContext".into());
        }
        Ok(Box::new(WebSoundDevice { handle, feed, format, running: false, samples: Vec::new() })
            as Box<dyn SoundDevice>)
    })
}
