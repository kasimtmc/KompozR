//! The web's output: an `AudioContext` per output (audio.js's `soundOpen`), the render's samples scheduled on it as
//! buffers one after another, up to a few hundred milliseconds ahead ([`WebSound::target`]), whenever the output is
//! serviced ([`OutputDevice::service`]: the module has no threads — a track services its output as it is written
//! and played). A gap in what was scheduled is silence: the context keeps running. While the page is hidden the
//! sound is scheduled further ahead, and a playing sound's turns come from a worker's timer (audio.js's
//! `soundTicker`: the page's own timers are slowed then).
//!
//! [`WebSound`] is the context itself, for an output that schedules on its own (the media engine's, which follows
//! the context's time as its clock).

/// How many frames an output schedules at once at least (smaller buffers cost more than they bring).
#[cfg_attr(not(all(target_family = "wasm", target_os = "unknown")), allow(dead_code))]
const LEAST_FRAMES: usize = 256;

/// The frames to schedule now: what makes `target` seconds ahead of the `ahead` already scheduled, none below
/// [`LEAST_FRAMES`] (a later turn schedules them with more).
#[cfg_attr(not(all(target_family = "wasm", target_os = "unknown")), allow(dead_code))]
fn frames_to_schedule(target: f64, ahead: f64, rate: u32) -> usize {
    let want = ((target - ahead) * f64::from(rate)).max(0.0) as usize;
    if want < LEAST_FRAMES { 0 } else { want }
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod sys;

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub use output::{WebSound, open};

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod output {
    use super::super::{OutputConfig, OutputDevice, OutputFormat, Render};
    use super::{frames_to_schedule, sys};

    /// An `AudioContext` the samples are scheduled on (audio.js's sound): closed when dropped.
    #[derive(Debug)]
    pub struct WebSound {
        handle: u32,
        rate: u32,
        channels: usize,
    }

    impl WebSound {
        /// A context for `channels` channels at `rate` Hz (where the browser allows that rate; it converts),
        /// `interactive` asking for the least latency; none where the page can make none.
        pub fn open(rate: u32, channels: usize, interactive: bool) -> Option<WebSound> {
            let channels = channels.clamp(1, 2);
            let handle = sys::sound_open(rate, channels as u32, interactive);
            (handle != 0).then_some(WebSound { handle, rate, channels })
        }

        pub fn rate(&self) -> u32 {
            self.rate
        }

        pub fn channels(&self) -> usize {
            self.channels
        }

        /// `samples` (interleaved, the context's channels) played after what is scheduled (after a gap, a little
        /// ahead of now).
        pub fn queue(&self, samples: &[f32]) {
            sys::sound_queue(self.handle, samples, self.channels);
        }

        /// The seconds scheduled and not yet played; none while the context doesn't run.
        pub fn ahead(&self) -> Option<f64> {
            sys::sound_ahead(self.handle)
        }

        /// The context's time in seconds; none while it doesn't run (a playing context still suspended is asked to
        /// resume, once at a time).
        pub fn time(&self) -> Option<f64> {
            sys::sound_time(self.handle)
        }

        /// Resumes or suspends the context.
        pub fn run(&self, running: bool) {
            sys::sound_run(self.handle, running);
        }

        /// Stops what is scheduled.
        pub fn flush(&self) {
            sys::sound_flush(self.handle);
        }

        /// The context's latency and its output's, in seconds.
        pub fn latency(&self) -> f64 {
            sys::sound_latency(self.handle)
        }

        /// How far ahead to schedule, in seconds: further while the page is hidden.
        pub fn target() -> f64 {
            sys::sound_target()
        }
    }

    impl Drop for WebSound {
        fn drop(&mut self) {
            sys::sound_close(self.handle);
        }
    }

    struct WebOutput {
        sound: WebSound,
        render: Render,
        running: bool,
        samples: Vec<f32>,
    }

    impl OutputDevice for WebOutput {
        fn set_running(&mut self, running: bool) {
            if running != self.running {
                self.running = running;
                self.sound.run(running);
            }
        }

        fn latency_us(&self) -> i64 {
            let ahead = self.sound.ahead().unwrap_or(0.0);
            ((ahead + self.sound.latency()) * 1e6) as i64
        }

        fn format(&self) -> OutputFormat {
            OutputFormat { sample_rate: self.sound.rate(), channels: self.sound.channels() }
        }

        fn service(&mut self) {
            if !self.running {
                return;
            }
            // (the context not running yet — the page's user hasn't allowed sound —: nothing taken, it waits)
            let Some(ahead) = self.sound.ahead() else { return };
            let frames = frames_to_schedule(WebSound::target(), ahead, self.sound.rate());
            if frames == 0 {
                return;
            }
            let c = self.sound.channels();
            self.samples.resize(frames * c, 0.0);
            let latency = ((ahead + self.sound.latency()) * 1e6) as i64;
            // (only the render's own frames: what it hasn't is a gap, the context's silence)
            let given = (self.render)(&mut self.samples, latency).min(frames);
            if given > 0 {
                self.sound.queue(&self.samples[..given * c]);
            }
        }

        fn flush(&mut self) {
            self.sound.flush();
        }
    }

    pub fn open(config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
        let interactive = config.performance_mode == crate::AudioTrack::PERFORMANCE_MODE_LOW_LATENCY;
        let sound = WebSound::open(config.sample_rate, config.channels, interactive).ok_or("no AudioContext")?;
        Ok(Box::new(WebOutput { sound, render, running: false, samples: Vec::new() }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_scheduled_makes_the_target_ahead() {
        assert_eq!(frames_to_schedule(0.3, 0.1, 48_000), 9600);
        assert_eq!(frames_to_schedule(0.3, 0.3, 48_000), 0);
        assert_eq!(frames_to_schedule(0.3, 0.299, 48_000), 0);
        assert_eq!(frames_to_schedule(0.3, 0.5, 48_000), 0);
        assert_eq!(frames_to_schedule(1.5, 0.0, 44_100), 66_150);
    }
}
