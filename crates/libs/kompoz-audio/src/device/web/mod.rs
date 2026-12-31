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
pub(crate) use output::WebDevices;
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub use output::{WebSound, open};

/// (stage 21) The page's outputs as audio.js gives them (per device its deviceId, label and default flag, each ended
/// by a NUL), the default first: the type guessed from the label (the web names no kind).
#[cfg_attr(not(all(target_family = "wasm", target_os = "unknown")), allow(dead_code))]
pub(crate) fn decode_devices(text: &str) -> Vec<crate::AudioDeviceInfo> {
    use crate::AudioDeviceInfo as D;
    let fields: Vec<&str> = text.split('\0').collect();
    let mut out: Vec<D> = fields
        .as_chunks::<3>()
        .0
        .iter()
        .map(|&[id, label, default]| {
            let l = label.to_ascii_lowercase();
            let kind = if l.contains("bluetooth") || l.contains("airpods") || l.contains("hands-free") {
                D::TYPE_BLUETOOTH_A2DP
            } else if l.contains("usb") {
                D::TYPE_USB_DEVICE
            } else if l.contains("hdmi") || l.contains("displayport") {
                D::TYPE_HDMI
            } else if l.contains("headphone") || l.contains("headset") {
                D::TYPE_WIRED_HEADPHONES
            } else if l.contains("speaker") {
                D::TYPE_BUILTIN_SPEAKER
            } else {
                D::TYPE_UNKNOWN
            };
            let name = if label.is_empty() && id == "default" { "Default" } else { label };
            D::output(id, name, kind).with_default(default == "1")
        })
        .collect();
    out.sort_by_key(|d| !d.is_default());
    out
}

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
            Self::open_on(rate, channels, interactive, "")
        }

        /// (stage 21) The same on the output device `sink` (its deviceId, where the browser lets a context choose:
        /// `setSinkId`; empty: the default).
        pub fn open_on(rate: u32, channels: usize, interactive: bool, sink: &str) -> Option<WebSound> {
            let channels = channels.clamp(1, 2);
            let handle = sys::sound_open(rate, channels as u32, interactive, sink);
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
        device: Option<String>,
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
            let mut format = OutputFormat::new(self.sound.rate(), self.sound.channels());
            format.device = self.device.clone();
            format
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
        let sink = config.device.clone().filter(|d| d != "default");
        let sound = WebSound::open_on(config.sample_rate, config.channels, interactive, sink.as_deref().unwrap_or(""))
            .ok_or("no AudioContext")?;
        Ok(Box::new(WebOutput { device: sink, sound, render, running: false, samples: Vec::new() }))
    }

    /// (stage 21) The browser's output picker shown (`selectAudioOutput`); whether it has one.
    pub(crate) fn select_output() -> bool {
        sys::sound_select_output()
    }

    /// The page's devices: audio.js's list, its changes looked for on the main thread's turns (the web has no
    /// thread to wait on them).
    pub(crate) struct WebDevices;

    /// The watch's coroutine, ended at its next turn once the watch is dropped.
    struct WebWatch(std::sync::Arc<std::sync::atomic::AtomicBool>);

    impl crate::AudioDevicesWatch for WebWatch {}

    impl Drop for WebWatch {
        fn drop(&mut self) {
            self.0.store(true, std::sync::atomic::Ordering::Relaxed);
        }
    }

    impl crate::PlatformAudioDevices for WebDevices {
        fn output_devices(&self) -> Vec<crate::AudioDeviceInfo> {
            super::decode_devices(&sys::sound_devices())
        }

        fn watch(&self, changed: crate::AudioDevicesChanged) -> Option<Box<dyn crate::AudioDevicesWatch>> {
            let dispatcher = kompoz_coroutines::Dispatcher::try_main()?;
            let ended = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
            let ending = std::sync::Arc::clone(&ended);
            kompoz_coroutines::CoroutineScope::new(&dispatcher).launch(async move {
                let mut seen = sys::sound_devices_generation();
                loop {
                    kompoz_coroutines::delay_ms(500).await;
                    if ending.load(std::sync::atomic::Ordering::Relaxed) {
                        break;
                    }
                    let now = sys::sound_devices_generation();
                    if now != seen {
                        seen = now;
                        changed();
                    }
                }
            });
            Some(Box::new(WebWatch(ended)))
        }

        fn supports(&self, feature: crate::AudioOutputFeature) -> bool {
            use crate::AudioOutputFeature::*;
            let f = sys::sound_features();
            match feature {
                DeviceList => f & 1 != 0,
                DeviceSelection => f & 2 != 0,
                DeviceChanges => f & 4 != 0,
                OutputPicker => f & 8 != 0,
                // (the browser's context runs at the device's rate, its own mixer between: none of these)
                NativeSampleRate | HighBitDepth | ExclusiveMode | BitPerfect => false,
            }
        }

        fn select_audio_output(&self) -> bool {
            select_output()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pages_outputs_are_devices() {
        let v = decode_devices("ab12\0USB DAC (1234:5678)\x000\0default\0\x001\0cd34\0Bluetooth headphones\x000\0");
        assert_eq!(v.len(), 3);
        assert_eq!(
            (v[0].address(), v[0].product_name(), v[0].is_default()),
            ("default".into(), "Default".into(), true)
        );
        assert_eq!(v[1].r#type(), crate::AudioDeviceInfo::TYPE_USB_DEVICE);
        assert_eq!(v[2].r#type(), crate::AudioDeviceInfo::TYPE_BLUETOOTH_A2DP);
    }

    #[test]
    fn what_is_scheduled_makes_the_target_ahead() {
        assert_eq!(frames_to_schedule(0.3, 0.1, 48_000), 9600);
        assert_eq!(frames_to_schedule(0.3, 0.3, 48_000), 0);
        assert_eq!(frames_to_schedule(0.3, 0.299, 48_000), 0);
        assert_eq!(frames_to_schedule(0.3, 0.5, 48_000), 0);
        assert_eq!(frames_to_schedule(1.5, 0.0, 44_100), 66_150);
    }
}
