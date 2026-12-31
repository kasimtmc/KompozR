//! The headless platform's outputs, and a test's: what each output opened pulled is kept, silence too. A test drives
//! the outputs' time itself ([`RecordingOutput::advance`]); the headless platform's run at real time
//! ([`RecordingOutput::real_time`]: a thread each, as a device's would), keeping the last minute of each.

use super::{OutputBackend, OutputConfig, OutputDevice, OutputFormat, Render};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// The frames a real-time recording keeps of each output (a minute at 48 kHz).
const REAL_TIME_KEPT_FRAMES: usize = 48_000 * 60;

struct State {
    render: Option<Render>,
    running: bool,
    closed: bool,
    samples: Vec<f32>,
    /// Frames pulled in all (more than `samples` holds once a real-time recording drops its oldest).
    pulled: u64,
    flushes: u32,
}

/// An output a [`RecordingOutput`] opened.
struct Recorded {
    config: OutputConfig,
    format: OutputFormat,
    state: Mutex<State>,
}

impl Recorded {
    /// The output's next `frames` (silence where it isn't running), kept.
    fn pull(&self, frames: usize, keep: Option<usize>) {
        let mut s = lock(&self.state);
        if !s.running || s.closed || frames == 0 {
            return;
        }
        let c = self.format.channels;
        let at = s.samples.len();
        s.samples.resize(at + frames * c, 0.0);
        let State { render, samples, .. } = &mut *s;
        if let Some(render) = render.as_mut() {
            let _ = render(&mut samples[at..], 0);
        }
        s.pulled += frames as u64;
        if let Some(keep) = keep
            && s.samples.len() > keep * c
        {
            let drop = s.samples.len() - keep * c;
            s.samples.drain(..drop);
        }
    }
}

/// What a [`RecordingOutput`]'s output did, as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct RecordedOutput {
    /// What it was opened for (its name, usage, content type).
    pub config: OutputConfig,
    /// What it was opened with.
    pub format: OutputFormat,
    /// Whether it is pulling now.
    pub running: bool,
    /// Whether it was closed (dropped by its user).
    pub closed: bool,
    /// What it pulled, interleaved (silence where its render had nothing); a real-time recording keeps the last
    /// minute.
    pub samples: Vec<f32>,
    /// The frames it pulled in all.
    pub pulled_frames: u64,
    /// How many times it was flushed.
    pub flushes: u32,
}

/// Outputs that keep what they pull (module docs).
#[derive(Clone, Default)]
pub struct RecordingOutput {
    outputs: Arc<Mutex<Vec<Arc<Recorded>>>>,
    real_time: bool,
}

impl std::fmt::Debug for RecordingOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RecordingOutput")
            .field("outputs", &lock(&self.outputs).len())
            .field("real_time", &self.real_time)
            .finish()
    }
}

impl RecordingOutput {
    /// Outputs whose time the test moves ([`advance`](Self::advance)).
    pub fn new() -> RecordingOutput {
        RecordingOutput::default()
    }

    /// Outputs that pull at real time, a thread each (the headless platform's).
    pub fn real_time() -> RecordingOutput {
        RecordingOutput { real_time: true, ..RecordingOutput::default() }
    }

    /// Every running output pulls its next `frames` (a test's time going on).
    pub fn advance(&self, frames: usize) {
        let outputs = lock(&self.outputs).clone();
        for o in outputs {
            o.pull(frames, None);
        }
    }

    /// The outputs opened so far, in order, as they are now.
    pub fn outputs(&self) -> Vec<RecordedOutput> {
        lock(&self.outputs)
            .iter()
            .map(|o| {
                let s = lock(&o.state);
                RecordedOutput {
                    config: o.config.clone(),
                    format: o.format.clone(),
                    running: s.running,
                    closed: s.closed,
                    samples: s.samples.clone(),
                    pulled_frames: s.pulled,
                    flushes: s.flushes,
                }
            })
            .collect()
    }

    /// The last output opened, as it is now.
    pub fn last(&self) -> Option<RecordedOutput> {
        self.outputs().pop()
    }

    /// Forgets what the outputs pulled so far.
    pub fn clear_samples(&self) {
        for o in lock(&self.outputs).iter() {
            lock(&o.state).samples.clear();
        }
    }
}

impl OutputBackend for RecordingOutput {
    fn open(&self, config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
        let mut format = OutputFormat::new(config.sample_rate, config.channels.clamp(1, 2));
        // (stage 21) what a device would be asked for: the test sees it
        format.device = config.device.clone();
        format.encoding = if config.integer_samples() { config.encoding } else { format.encoding };
        format.device_rate = config.device_rate.unwrap_or(0);
        format.exclusive = config.exclusive;
        format.bit_perfect = config.bit_perfect;
        let recorded = Arc::new(Recorded {
            config: config.clone(),
            format,
            state: Mutex::new(State {
                render: Some(render),
                running: false,
                closed: false,
                samples: Vec::new(),
                pulled: 0,
                flushes: 0,
            }),
        });
        lock(&self.outputs).push(Arc::clone(&recorded));
        Ok(Box::new(RecordingDevice {
            recorded,
            real_time: self.real_time,
            stop: Arc::new(AtomicBool::new(false)),
            thread: None,
            served: None,
        }))
    }
}

struct RecordingDevice {
    recorded: Arc<Recorded>,
    real_time: bool,
    stop: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
    /// (the web, real time: no thread; frames pulled as time passes, at each service) since when, how many.
    served: Option<(kompoz_runtime::clock::Instant, u64)>,
}

impl RecordingDevice {
    fn end_thread(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl OutputDevice for RecordingDevice {
    fn set_running(&mut self, running: bool) {
        lock(&self.recorded.state).running = running;
        if !self.real_time {
            return;
        }
        if !running {
            self.end_thread();
            self.served = None;
            return;
        }
        if cfg!(target_family = "wasm") {
            self.served = Some((kompoz_runtime::clock::Instant::now(), 0));
            return;
        }
        if self.thread.is_some() {
            return;
        }
        self.stop.store(false, Ordering::Relaxed);
        let (recorded, stop) = (Arc::clone(&self.recorded), Arc::clone(&self.stop));
        self.thread = std::thread::Builder::new()
            .name("kompoz-audio-record".into())
            .spawn(move || {
                let step_ms = 10u64;
                let frames = (recorded.format.sample_rate as usize * step_ms as usize / 1000).max(1);
                let start = kompoz_runtime::clock::Instant::now();
                let mut n = 0u64;
                while !stop.load(Ordering::Relaxed) {
                    recorded.pull(frames, Some(REAL_TIME_KEPT_FRAMES));
                    n += 1;
                    if let Some(wait) = std::time::Duration::from_millis(n * step_ms).checked_sub(start.elapsed()) {
                        std::thread::sleep(wait);
                    }
                }
            })
            .ok();
    }

    fn latency_us(&self) -> i64 {
        0
    }

    fn format(&self) -> OutputFormat {
        self.recorded.format.clone()
    }

    fn service(&mut self) {
        if let Some((since, done)) = self.served.as_mut() {
            let due = since.elapsed().as_micros() as u64 * u64::from(self.recorded.format.sample_rate) / 1_000_000;
            let frames = due.saturating_sub(*done);
            *done = due;
            self.recorded.pull(frames as usize, Some(REAL_TIME_KEPT_FRAMES));
        }
    }

    fn flush(&mut self) {
        lock(&self.recorded.state).flushes += 1;
    }
}

impl Drop for RecordingDevice {
    fn drop(&mut self) {
        self.end_thread();
        let mut s = lock(&self.recorded.state);
        s.running = false;
        s.closed = true;
        s.render = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_output_keeps_what_it_pulled_while_running() {
        let rec = RecordingOutput::new();
        let mut n = 0.0f32;
        let render: Render = Box::new(move |out, _| {
            for s in out.iter_mut() {
                n += 1.0;
                *s = n;
            }
            out.len()
        });
        let mut config = OutputConfig::new(1000, 1);
        config.name = "test".into();
        let mut device = rec.open(&config, render).unwrap();
        assert_eq!(device.format(), OutputFormat::new(1000, 1));
        rec.advance(3);
        assert!(rec.last().unwrap().samples.is_empty());
        device.set_running(true);
        rec.advance(3);
        assert_eq!(rec.last().unwrap().samples, [1.0, 2.0, 3.0]);
        device.flush();
        drop(device);
        let last = rec.last().unwrap();
        assert!(last.closed && !last.running);
        assert_eq!((last.flushes, last.pulled_frames, last.config.name.as_str()), (1, 3, "test"));
        rec.advance(3);
        assert_eq!(rec.last().unwrap().samples.len(), 3);
    }

    #[test]
    fn a_real_time_output_pulls_on_its_own() {
        let rec = RecordingOutput::real_time();
        let mut device = rec
            .open(
                &OutputConfig::new(48_000, 2),
                Box::new(|out, _| {
                    out.fill(0.5);
                    out.len() / 2
                }),
            )
            .unwrap();
        device.set_running(true);
        // (its thread pulls 10 ms at a time from when it starts: waited for, not slept on — a loaded machine may
        // start it late, CI's linux job once got none in 60 ms)
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while rec.last().unwrap().pulled_frames < 480 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        device.set_running(false);
        let last = rec.last().unwrap();
        assert!(last.pulled_frames >= 480, "{}", last.pulled_frames);
        // (stopped: it pulls no more)
        std::thread::sleep(std::time::Duration::from_millis(30));
        assert_eq!(rec.last().unwrap().pulled_frames, last.pulled_frames);
        assert!(last.samples.iter().all(|&s| s == 0.5));
    }
}
