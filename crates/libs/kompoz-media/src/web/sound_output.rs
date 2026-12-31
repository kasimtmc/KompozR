//! (stage 18) Where KompozR's own engine plays its sound on the web: an `AudioContext` per stream (kompoz-audio's
//! [`WebSound`](kompoz_audio::device::web::WebSound): its audio.js's `soundOpen`, since stage 20), the engine's [`SoundFeed`] read at each turn of the platform's loop (the module has no threads:
//! [`SoundDevice::service`]) and scheduled on it as buffers one after another, a few hundred milliseconds ahead. The
//! clock is the frame being heard: what was taken less what is scheduled and not played and the context's latency.
//! While the page is hidden (no animation frames, its timers slowed) the turns come from a worker's timer and the
//! sound is scheduled further ahead (audio.js's `soundTicker`, `soundTarget`).
//!
//! A context that isn't heard — a browser with no sound output (Firefox's context doesn't start then, as its media
//! elements fail to play), one the page's user hasn't allowed yet, or one whose time stands still — would hold that
//! clock, and the picture following it: after [`UNHEARD_AFTER_US`] the sound is taken at real time and dropped instead
//! (as the engine's `NullDevice` does on a machine with no output), the picture going on silent, until the context's
//! time moves again ([`Hearing`]).

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub(super) use device::opener;

/// How long a playing sound's context may not move before the sound is taken as unheard.
const UNHEARD_AFTER_US: i64 = 500_000;

/// What a turn of a playing sound does: schedule it on the context ([`Turn::Heard`]; `again` where it was unheard
/// before), take `frames` at real time and drop them ([`Turn::Unheard`]; `first` as it becomes so), or give the
/// context a little longer to start ([`Turn::Waiting`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    Heard { again: bool },
    Unheard { first: bool, frames: usize },
    Waiting,
}

/// Whether a playing sound's context is heard: its time seen moving (the module's comment).
#[derive(Debug, Default)]
struct Hearing {
    /// The context's time as last seen since the sound played (none: not seen, or the context didn't run).
    last_time: Option<f64>,
    /// When it was last seen moving, or the sound began to play (µs).
    moved_us: i64,
    /// Unheard: up to when its frames have been taken (µs; a frame's fraction kept for the next turn).
    taken_to_us: Option<f64>,
}

impl Hearing {
    /// The sound plays from `now_us` (played, or played again after a pause): the context's time to be seen again.
    fn start(&mut self, now_us: i64) {
        self.last_time = None;
        self.moved_us = now_us;
        // (unheard: nothing taken for the pause)
        if let Some(to) = self.taken_to_us.as_mut() {
            *to = now_us as f64;
        }
    }

    /// A turn at `now_us`, the context's time `time` (none: it doesn't run), the sound's `rate` frames a second.
    fn turn(&mut self, time: Option<f64>, now_us: i64, rate: u32) -> Turn {
        let moving = matches!((time, self.last_time), (Some(t), Some(last)) if t > last);
        if time.is_some() {
            self.last_time = time;
        }
        if moving {
            self.moved_us = now_us;
            return Turn::Heard { again: self.taken_to_us.take().is_some() };
        }
        let first = self.taken_to_us.is_none();
        if first && now_us - self.moved_us < UNHEARD_AFTER_US {
            return Turn::Waiting;
        }
        // (from when it was taken as unheard: the clock goes on from where it stood, at real time)
        let to = self.taken_to_us.get_or_insert(now_us as f64);
        let per_us = f64::from(rate.max(1)) / 1e6;
        let frames = ((now_us as f64 - *to) * per_us).max(0.0).floor();
        *to += frames / per_us;
        Turn::Unheard { first, frames: frames as usize }
    }
}

#[cfg(all(target_family = "wasm", target_os = "unknown"))]
mod device {
    use super::{Hearing, Turn};
    use kompoz_audio::device::web::WebSound;
    use kompoz_media_engine::software_video::sound::{SoundDevice, SoundDeviceOpener, SoundFeed, SoundFormat};
    use std::sync::Arc;

    /// The fewest frames scheduled at once (smaller buffers cost more than they bring).
    const LEAST_FRAMES: usize = 1024;

    struct WebSoundDevice {
        sound: WebSound,
        feed: Arc<SoundFeed>,
        format: SoundFormat,
        running: bool,
        samples: Vec<f32>,
        hearing: Hearing,
        /// What the turns' times are told from.
        epoch: kompoz_runtime::clock::Instant,
        /// (stage 21) The device it was opened on (none: the default): another preferred since, it is lost.
        device: Option<String>,
    }

    impl WebSoundDevice {
        fn latency_us(&self) -> i64 {
            (self.sound.latency() * 1e6) as i64
        }

        fn now_us(&self) -> i64 {
            self.epoch.elapsed().as_micros() as i64
        }

        /// Unheard: `frames` taken from the feed and dropped, the clock moving on as they are.
        fn drop_frames(&mut self, frames: usize) {
            let c = self.format.channels.max(1);
            self.feed.set_latency_us(0);
            self.samples.resize(frames.clamp(1, self.format.rate as usize) * c, 0.0);
            let mut left = frames;
            while left > 0 {
                let n = left.min(self.samples.len() / c);
                if self.feed.pull(&mut self.samples[..n * c]) == 0 {
                    break;
                }
                left -= n;
            }
        }
    }

    impl SoundDevice for WebSoundDevice {
        fn lost(&self) -> bool {
            self.feed.device() != self.device
        }

        fn set_running(&mut self, running: bool) {
            if running == self.running {
                return;
            }
            self.running = running;
            // (the clock stands at the frame heard: what is scheduled counted as the device's while paused)
            let ahead = self.sound.ahead().unwrap_or(0.0);
            self.feed.set_latency_us(self.latency_us() + (ahead * 1e6) as i64);
            self.sound.run(running);
            self.feed.set_running(running);
            if running {
                let now = self.now_us();
                self.hearing.start(now);
            }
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
            // (a context that isn't heard: its sound taken at real time and dropped, the clock going on)
            let time = self.sound.time();
            match self.hearing.turn(time, self.now_us(), self.format.rate) {
                Turn::Unheard { first, frames } => {
                    if first {
                        kompoz_platform_sys::system::log(&format!(
                            "kompoz: media: KompozR's sound isn't heard (its AudioContext {}): the picture goes on \
                             silent",
                            if time.is_some() { "runs, its time standing still" } else { "doesn't run" }
                        ));
                        self.sound.flush();
                    }
                    self.drop_frames(frames);
                    return;
                }
                Turn::Heard { again: true } => {
                    kompoz_platform_sys::system::log("kompoz: media: KompozR's sound is heard again")
                }
                Turn::Heard { again: false } | Turn::Waiting => {}
            }
            // (the context not running yet: nothing taken, the clock waits)
            let Some(ahead) = self.sound.ahead() else { return };
            let rate = f64::from(self.format.rate);
            let want = ((WebSound::target() - ahead) * rate) as usize;
            if want < LEAST_FRAMES {
                return;
            }
            let c = self.format.channels;
            self.samples.resize(want * c, 0.0);
            let frames = self.feed.pull_scheduled(&mut self.samples, (ahead * rate) as i64);
            if frames > 0 {
                self.sound.queue(&self.samples[..frames * c]);
            }
            self.feed.set_latency_us(self.latency_us());
        }

        fn flush(&mut self) {
            self.sound.flush();
        }
    }

    /// The sound output of KompozR's own engine on the web.
    pub(in crate::web) fn opener() -> SoundDeviceOpener {
        Arc::new(|format: SoundFormat, feed: Arc<SoundFeed>| {
            let format = SoundFormat { rate: format.rate, channels: format.channels.clamp(1, 2) };
            let device = feed.device();
            let sound = WebSound::open_on(format.rate, format.channels, false, device.as_deref().unwrap_or(""))
                .ok_or("no AudioContext")?;
            Ok(Box::new(WebSoundDevice {
                sound,
                feed,
                format,
                running: false,
                samples: Vec::new(),
                hearing: Hearing::default(),
                epoch: kompoz_runtime::clock::Instant::now(),
                device,
            }) as Box<dyn SoundDevice>)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Hearing, Turn, UNHEARD_AFTER_US};

    #[test]
    fn a_context_whose_time_moves_is_heard() {
        let mut h = Hearing::default();
        h.start(0);
        assert_eq!(h.turn(Some(0.0), 0, 48_000), Turn::Waiting);
        for i in 1..100 {
            let t = i as f64 * 0.016;
            assert_eq!(h.turn(Some(t), i * 16_000, 48_000), Turn::Heard { again: false });
        }
    }

    #[test]
    fn a_context_that_never_runs_is_unheard_after_a_while_its_frames_taken_at_real_time() {
        let mut h = Hearing::default();
        h.start(1_000_000);
        // (a while for it to start: nothing taken)
        assert_eq!(h.turn(None, 1_000_000, 48_000), Turn::Waiting);
        assert_eq!(h.turn(None, 1_000_000 + UNHEARD_AFTER_US - 1, 48_000), Turn::Waiting);
        // (then unheard: taken from there, at real time — the clock goes on from where it stood)
        let at = 1_000_000 + UNHEARD_AFTER_US;
        assert_eq!(h.turn(None, at, 48_000), Turn::Unheard { first: true, frames: 0 });
        let mut taken = 0;
        for i in 1..=100 {
            match h.turn(None, at + i * 16_667, 48_000) {
                Turn::Unheard { first: false, frames } => taken += frames,
                other => panic!("{other:?}"),
            }
        }
        // (100 turns of 16.667 ms: 1.6667 s of frames, none lost to rounding)
        assert!((taken as i64 - 80_001).abs() <= 1, "{taken}");
    }

    #[test]
    fn a_context_whose_time_stands_still_is_unheard_then_heard_again() {
        let mut h = Hearing::default();
        h.start(0);
        assert_eq!(h.turn(Some(0.25), 0, 44_100), Turn::Waiting);
        assert_eq!(h.turn(Some(0.25), 400_000, 44_100), Turn::Waiting);
        assert!(matches!(h.turn(Some(0.25), 600_000, 44_100), Turn::Unheard { first: true, .. }));
        assert_eq!(h.turn(Some(0.25), 700_000, 44_100), Turn::Unheard { first: false, frames: 4410 });
        // (its time moves: scheduled on it again)
        assert_eq!(h.turn(Some(0.26), 716_000, 44_100), Turn::Heard { again: true });
        assert_eq!(h.turn(Some(0.27), 732_000, 44_100), Turn::Heard { again: false });
    }

    #[test]
    fn played_again_while_unheard_takes_nothing_for_the_pause() {
        let mut h = Hearing::default();
        h.start(0);
        assert!(matches!(h.turn(None, UNHEARD_AFTER_US, 48_000), Turn::Unheard { first: true, .. }));
        // (paused for 10 s, played again: still unheard, its frames from the play on)
        h.start(10_000_000);
        assert_eq!(h.turn(None, 10_100_000, 48_000), Turn::Unheard { first: false, frames: 4800 });
    }

    #[test]
    fn a_context_that_starts_late_is_heard_without_being_unheard() {
        let mut h = Hearing::default();
        h.start(0);
        assert_eq!(h.turn(None, 100_000, 48_000), Turn::Waiting);
        assert_eq!(h.turn(Some(0.0), 300_000, 48_000), Turn::Waiting);
        assert_eq!(h.turn(Some(0.016), 316_000, 48_000), Turn::Heard { again: false });
        // (its time moving since: never unheard, however long it plays)
        assert_eq!(h.turn(Some(5.0), 5_300_000, 48_000), Turn::Heard { again: false });
    }
}
