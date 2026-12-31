//! The platform's sound outputs, pulled: an output asks its [`Render`] for each buffer of samples as the device needs
//! it, on the device's own thread (or callback), and plays what it is given. What an [`AudioTrack`](crate::AudioTrack)
//! plays through, and the media engine's sound (kompoz-media's own engine on Windows, macOS and the web) too.
//!
//! | Platform | Output | (stage 21) Its devices |
//! |---|---|---|
//! | Linux | PulseAudio's (PipeWire's pulse server too): libpulse, loaded at run time, a stream of the threaded main loop whose write callback pulls (`media.name`, `media.role`) | the sinks (their subscription); a sink by name; PipeWire's `node.rate` |
//! | Windows | WASAPI: the default render endpoint's shared-mode stream, event-driven, on a thread of its own (its session's display name, its stream category) | the render endpoints (`IMMNotificationClient`); an endpoint by id; exclusive streams |
//! | macOS | Core Audio's default output unit, its render callback pulling | the output devices (property listeners); a HAL unit on one; nominal rate, hog mode, physical format |
//! | Android | AAudio (the NDK's): a stream whose data callback pulls (its usage and content type) | AudioManager's (KompozAudioDevices, `:kompoz-audio`); `setDeviceId`; integer streams, exclusive sharing; Android 14's mixer attributes |
//! | web | an `AudioContext`, the samples scheduled on it as buffers one after another ([`OutputDevice::service`]) | `enumerateDevices` (`devicechange`); `setSinkId`; `selectAudioOutput` |
//! | headless | a [`RecordingOutput`] as the headless platform starts (what was played is kept) | none ([`FakeAudioDevices`](crate::FakeAudioDevices) in tests) |
//!
//! A render never waits: it takes what it has (its lock with `try_lock`) and gives silence for the rest. Where to
//! open (a test's [`RecordingOutput`], the headless platform's) is [`set_output_backend`]'s and
//! [`set_default_output_backend`]'s; [`open_output`] opens there, else on the platform's ([`open_system_output`]).

#[cfg(target_os = "android")]
mod aaudio;
#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) mod android;
#[cfg(target_os = "macos")]
mod coreaudio;
#[cfg(target_os = "macos")]
mod coreaudio_devices;
#[cfg(target_os = "linux")]
mod pulse;
mod recording;
#[cfg(windows)]
mod wasapi;
#[cfg(windows)]
mod wasapi_devices;
#[cfg(any(target_family = "wasm", test))]
#[cfg_attr(not(target_family = "wasm"), allow(dead_code))]
pub mod web;

pub use recording::{RecordedOutput, RecordingOutput};

use std::sync::{Arc, Mutex};

/// What an output is opened for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputConfig {
    /// Frames a second.
    pub sample_rate: u32,
    /// The channels of each frame (an output opens at most two: what has more is mixed into two by its user).
    pub channels: usize,
    /// The stream's name, as the desktop shows it (PulseAudio's and PipeWire's `media.name`, Windows' session's
    /// display name); empty: the app's name.
    pub name: String,
    /// What it is ([`AudioAttributes`](crate::AudioAttributes)' `USAGE_*`): PulseAudio's `media.role`, Windows' stream
    /// category, AAudio's usage.
    pub usage: i32,
    /// [`AudioAttributes`](crate::AudioAttributes)' `CONTENT_TYPE_*`.
    pub content_type: i32,
    /// [`AudioTrack`](crate::AudioTrack)'s `PERFORMANCE_MODE_*`: how much the device buffers.
    pub performance_mode: i32,
    /// (stage 21) The device played to: an [`AudioDeviceInfo`](crate::AudioDeviceInfo)'s output address (PulseAudio's
    /// sink name, Windows' endpoint id, Core Audio's device UID, Android's device id, the web's sink id); none: the
    /// system's default, followed as it changes. A device that isn't there (any more) is the default's.
    pub device: Option<String>,
    /// (stage 21) What the stream's samples are (`AudioFormat.ENCODING_*`: an [`AudioTrack`](crate::AudioTrack)'s,
    /// a file's bit depth): what a device given its samples as they are is opened with. Floats by default.
    pub encoding: i32,
    /// (stage 21) The rate the device is asked to run at (the stream's own: not resampled); none: the device's
    /// own. PipeWire's `node.rate`, Core Audio's nominal rate, an exclusive WASAPI stream's, AAudio's mixer
    /// (Android 14).
    pub device_rate: Option<u32>,
    /// (stage 21) The device the output's alone while it plays: WASAPI's exclusive mode, Core Audio's hog mode,
    /// AAudio's exclusive sharing.
    pub exclusive: bool,
    /// (stage 21) The samples played as they are: the stream's rate and [`encoding`](Self::encoding) given to the
    /// device, nothing mixed in (exclusive), nothing converted.
    pub bit_perfect: bool,
}

impl OutputConfig {
    /// A configuration of `channels` × `sample_rate`, of no name and media's usage.
    pub fn new(sample_rate: u32, channels: usize) -> OutputConfig {
        OutputConfig {
            sample_rate,
            channels,
            name: String::new(),
            usage: crate::AudioAttributes::USAGE_MEDIA,
            content_type: crate::AudioAttributes::CONTENT_TYPE_UNKNOWN,
            performance_mode: crate::AudioTrack::PERFORMANCE_MODE_NONE,
            device: None,
            encoding: crate::AudioFormat::ENCODING_PCM_FLOAT,
            device_rate: None,
            exclusive: false,
            bit_perfect: false,
        }
    }

    /// (stage 21) It with what the app prefers for its usage on its device (the default device's where it names
    /// none): the mixer attributes set by
    /// [`AudioManager::set_preferred_mixer_attributes`](crate::AudioManager::set_preferred_mixer_attributes) — their
    /// rate asked of the device (unspecified: the stream's own), their encoding (invalid: the stream's own), and
    /// bit-perfect's exclusive mode. What [`open_output`] opens.
    pub fn with_preferences(&self) -> OutputConfig {
        let mut config = self.clone();
        let address = config.device.clone().or_else(crate::devices::default_output_address);
        let Some(mixer) = address.and_then(|a| crate::devices::preferred_mixer_for(config.usage, &a)) else {
            return config;
        };
        let format = mixer.format();
        config.device_rate =
            Some(if format.sample_rate() > 0 { format.sample_rate() as u32 } else { config.sample_rate });
        if format.encoding() != crate::AudioFormat::ENCODING_INVALID {
            config.encoding = format.encoding();
        }
        if mixer.is_bit_perfect() {
            config.exclusive = true;
            config.bit_perfect = true;
        }
        config
    }

    /// (stage 21) Whether the device is to be given integers (16, 24 or 32 bits: a bit-perfect output's, or an
    /// exclusive one's of an integer stream), not floats.
    pub fn integer_samples(&self) -> bool {
        (self.bit_perfect || self.exclusive)
            && matches!(
                self.encoding,
                crate::AudioFormat::ENCODING_PCM_16BIT
                    | crate::AudioFormat::ENCODING_PCM_24BIT_PACKED
                    | crate::AudioFormat::ENCODING_PCM_32BIT
            )
    }

    /// The stream's name, the app's where none was given.
    pub fn stream_name(&self) -> String {
        if !self.name.is_empty() {
            return self.name.clone();
        }
        let app = kompoz_platform_sys::system::app_name();
        if app.is_empty() { "KompozR".to_string() } else { app }
    }

    /// How long the device is to buffer, in ms (its performance mode's).
    pub fn device_buffer_ms(&self) -> u32 {
        match self.performance_mode {
            crate::AudioTrack::PERFORMANCE_MODE_LOW_LATENCY => 10,
            crate::AudioTrack::PERFORMANCE_MODE_POWER_SAVING => 100,
            _ => 30,
        }
    }

    /// PulseAudio's and PipeWire's `media.role` for the usage and content type (none: no role said).
    pub fn media_role(&self) -> Option<&'static str> {
        use crate::AudioAttributes as A;
        Some(match self.usage {
            A::USAGE_MEDIA if self.content_type == A::CONTENT_TYPE_MOVIE => "video",
            A::USAGE_MEDIA => "music",
            A::USAGE_GAME => "game",
            A::USAGE_VOICE_COMMUNICATION | A::USAGE_VOICE_COMMUNICATION_SIGNALLING => "phone",
            A::USAGE_ALARM
            | A::USAGE_NOTIFICATION
            | A::USAGE_NOTIFICATION_RINGTONE
            | A::USAGE_NOTIFICATION_EVENT
            | A::USAGE_ASSISTANCE_SONIFICATION
            | A::USAGE_ASSISTANCE_NAVIGATION_GUIDANCE => "event",
            A::USAGE_ASSISTANCE_ACCESSIBILITY => "a11y",
            _ => match self.content_type {
                A::CONTENT_TYPE_MOVIE => "video",
                A::CONTENT_TYPE_MUSIC => "music",
                A::CONTENT_TYPE_SONIFICATION => "event",
                _ => return None,
            },
        })
    }

    /// Windows' `AUDIO_STREAM_CATEGORY` for the usage and content type (`AudioCategory_*`'s value).
    pub fn windows_category(&self) -> i32 {
        use crate::AudioAttributes as A;
        match self.usage {
            A::USAGE_MEDIA if self.content_type == A::CONTENT_TYPE_MOVIE => 10,
            A::USAGE_MEDIA => 11,
            A::USAGE_GAME if self.content_type == A::CONTENT_TYPE_SONIFICATION => 6,
            A::USAGE_GAME => 7,
            A::USAGE_VOICE_COMMUNICATION | A::USAGE_VOICE_COMMUNICATION_SIGNALLING => 3,
            A::USAGE_ALARM | A::USAGE_NOTIFICATION | A::USAGE_NOTIFICATION_RINGTONE | A::USAGE_NOTIFICATION_EVENT => 4,
            A::USAGE_ASSISTANCE_SONIFICATION => 5,
            A::USAGE_ASSISTANCE_ACCESSIBILITY | A::USAGE_ASSISTANCE_NAVIGATION_GUIDANCE | A::USAGE_ASSISTANT => 9,
            _ => match self.content_type {
                A::CONTENT_TYPE_MOVIE => 10,
                A::CONTENT_TYPE_MUSIC => 11,
                A::CONTENT_TYPE_SPEECH => 9,
                A::CONTENT_TYPE_SONIFICATION => 5,
                _ => 0,
            },
        }
    }
}

/// The samples an output was opened with, and (stage 21) how the device plays them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutputFormat {
    /// The render's frames a second.
    pub sample_rate: u32,
    /// The render's channels.
    pub channels: usize,
    /// (stage 21) What the device is given (`AudioFormat.ENCODING_*`; the render's floats converted to it).
    pub encoding: i32,
    /// (stage 21) The rate the device runs at, where the platform says (0: not known); the render's rate: not
    /// resampled.
    pub device_rate: u32,
    /// (stage 21) The device it plays to (its output address); none: the system's default.
    pub device: Option<String>,
    /// (stage 21) The device the output's alone.
    pub exclusive: bool,
    /// (stage 21) Played bit-perfect: the device at the render's rate, given its samples as they are, alone.
    pub bit_perfect: bool,
}

impl OutputFormat {
    /// `channels` × `sample_rate` of floats, on the default device, how it plays them not known.
    pub fn new(sample_rate: u32, channels: usize) -> OutputFormat {
        OutputFormat {
            sample_rate,
            channels,
            encoding: crate::AudioFormat::ENCODING_PCM_FLOAT,
            device_rate: 0,
            device: None,
            exclusive: false,
            bit_perfect: false,
        }
    }

    /// (stage 21) Whether the device runs at the render's rate (as far as the platform says).
    pub fn is_native_rate(&self) -> bool {
        self.device_rate == self.sample_rate
    }
}

/// What an output pulls with: fills its first argument (interleaved `f32` frames of the output's
/// [`format`](OutputDevice::format)), told how long until its first frame is heard, in µs (the device's buffers);
/// the frames of its own it gave, from the start (silence for the rest: an output that schedules plays only those).
/// Never waits.
pub type Render = Box<dyn FnMut(&mut [f32], i64) -> usize + Send>;

/// A platform's open sound output, pulling from its [`Render`]. Dropping it closes it (the render is let go of once
/// no call of it runs).
pub trait OutputDevice: Send {
    /// Starts or stops pulling (play / pause).
    fn set_running(&mut self, running: bool);
    /// How long a frame given by the render takes to be heard, in µs (the device's buffers), as last known.
    fn latency_us(&self) -> i64;
    /// What it was opened with (the channels may be fewer than asked for, or two for one: then the render's user
    /// mixes them).
    fn format(&self) -> OutputFormat;
    /// Called now and then by its user (the web's output pulls and schedules then; outputs of a thread of their own
    /// do nothing).
    fn service(&mut self) {}
    /// Drops what the device holds and hasn't played, where that is much (the web's scheduled buffers).
    fn flush(&mut self) {}
    /// The device went (unplugged, the default changed): open again.
    fn lost(&self) -> bool {
        false
    }
}

/// Where outputs are opened: the platform's, or a [`RecordingOutput`].
pub trait OutputBackend: Send + Sync {
    /// Opens an output for `config`, pulling from `render` once running.
    fn open(&self, config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String>;
}

kompoz_runtime::tls::thread_local! {
    /// This thread's outputs (a test's), in place of the process's.
    static THREAD_BACKEND: std::cell::RefCell<Option<Arc<dyn OutputBackend>>> = const { std::cell::RefCell::new(None) };
}

/// The process's outputs in place of the platform's (the headless platform's recorder).
static DEFAULT_BACKEND: Mutex<Option<Arc<dyn OutputBackend>>> = Mutex::new(None);

/// The outputs opened on this thread in place of the process's (a test's; none: the process's again).
pub fn set_output_backend(backend: Option<Arc<dyn OutputBackend>>) {
    THREAD_BACKEND.with(|b| *b.borrow_mut() = backend);
}

/// The outputs opened in this process in place of the platform's (the headless platform sets a
/// [`RecordingOutput`] as it starts; none: the platform's again).
pub fn set_default_output_backend(backend: Option<Arc<dyn OutputBackend>>) {
    *DEFAULT_BACKEND.lock().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// Where an output opened on this thread now goes: this thread's backend, else the process's; none: the platform's.
pub fn output_backend() -> Option<Arc<dyn OutputBackend>> {
    THREAD_BACKEND
        .with(|b| b.borrow().clone())
        .or_else(|| DEFAULT_BACKEND.lock().unwrap_or_else(|e| e.into_inner()).clone())
}

/// Opens an output for `config` (stage 21: [with the app's preferences](OutputConfig::with_preferences)) pulling
/// from `render`: this thread's or the process's backend ([`output_backend`]), else the platform's
/// ([`open_system_output`]).
pub fn open_output(config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
    let config = config.with_preferences();
    match output_backend() {
        Some(backend) => backend.open(&config, render),
        None => open_system_output(&config, render),
    }
}

/// Opens the platform's own output for `config` (the module's table), whatever backend is set; why it can't. (stage
/// 21) A device named that the platform doesn't list (any more) is the default's.
pub fn open_system_output(config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
    if config.sample_rate == 0 || config.channels == 0 {
        return Err(format!("no output of {} Hz × {} channels", config.sample_rate, config.channels));
    }
    let gone = config.device.as_ref().is_some_and(|address| {
        crate::devices::audio_devices_backend()
            .is_some_and(|b| !b.output_devices().iter().any(|d| d.output_address() == *address))
    });
    if gone {
        let mut config = config.clone();
        config.device = None;
        return open_platform(&config, render);
    }
    open_platform(config, render)
}

/// (stage 21) The platform's own devices (this library's installer sets them as the platform starts); none where it
/// lists none.
pub fn platform_audio_devices() -> Option<Arc<dyn crate::PlatformAudioDevices>> {
    #[cfg(target_os = "linux")]
    return Some(Arc::new(pulse::PulseDevices::new()));
    #[cfg(windows)]
    return Some(Arc::new(wasapi_devices::WasapiDevices));
    #[cfg(target_os = "macos")]
    return Some(Arc::new(coreaudio_devices::CoreAudioDevices));
    #[cfg(target_os = "android")]
    return android::platform();
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    return Some(Arc::new(web::WebDevices));
    #[allow(unreachable_code)]
    None
}

fn open_platform(config: &OutputConfig, render: Render) -> Result<Box<dyn OutputDevice>, String> {
    #[cfg(target_os = "linux")]
    return pulse::open(config, render);
    #[cfg(windows)]
    return wasapi::open(config, render);
    #[cfg(target_os = "macos")]
    return coreaudio::open(config, render);
    #[cfg(target_os = "android")]
    return aaudio::open(config, render);
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    return web::open(config, render);
    #[allow(unreachable_code)]
    {
        let _ = render;
        Err("no sound output on this platform".into())
    }
}

/// Interleaved frames of `from` channels into `to` channels (at most two: one is both, more are mixed into two in
/// WAVE order), into `out` (cleared first).
pub fn mix_channels(samples: &[f32], from: usize, to: usize, out: &mut Vec<f32>) {
    out.clear();
    let (from, to) = (from.max(1), to.max(1));
    if from == to {
        out.extend_from_slice(samples);
        return;
    }
    if to == 1 {
        out.extend(samples.chunks_exact(from).map(|f| f.iter().sum::<f32>() / from as f32));
        return;
    }
    if from == 1 {
        out.extend(samples.iter().flat_map(|&s| [s, s]));
        return;
    }
    const HALF: f32 = std::f32::consts::FRAC_1_SQRT_2;
    let gains: &[(f32, f32)] = match from {
        2 => &[(1.0, 0.0), (0.0, 1.0)],
        3 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF)],
        4 => &[(1.0, 0.0), (0.0, 1.0), (HALF, 0.0), (0.0, HALF)],
        5 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (HALF, 0.0), (0.0, HALF)],
        6 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF)],
        7 => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF), (0.5, 0.5)],
        _ => &[(1.0, 0.0), (0.0, 1.0), (HALF, HALF), (0.0, 0.0), (HALF, 0.0), (0.0, HALF), (HALF, 0.0), (0.0, HALF)],
    };
    let whole: f32 = gains.iter().map(|g| g.0).sum();
    for frame in samples.chunks_exact(from) {
        let (l, r) = frame.iter().zip(gains).fold((0.0, 0.0), |(l, r), (s, g)| (l + s * g.0, r + s * g.1));
        out.extend([l / whole, r / whole]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_are_mixed() {
        let mut out = Vec::new();
        mix_channels(&[0.25, -0.5], 1, 2, &mut out);
        assert_eq!(out, [0.25, 0.25, -0.5, -0.5]);
        mix_channels(&[0.25, 0.75], 2, 1, &mut out);
        assert_eq!(out, [0.5]);
        mix_channels(&[1.0, 0.0, 0.0, 0.0, 0.0, 0.0], 6, 2, &mut out);
        assert!(out[0] > 0.0 && out[1] == 0.0);
        mix_channels(&[0.1, 0.2], 2, 2, &mut out);
        assert_eq!(out, [0.1, 0.2]);
    }

    #[test]
    fn roles_and_categories_follow_the_attributes() {
        use crate::AudioAttributes as A;
        let mut c = OutputConfig::new(48_000, 1);
        assert_eq!(c.media_role(), Some("music"));
        assert_eq!(c.windows_category(), 11);
        c.content_type = A::CONTENT_TYPE_MOVIE;
        assert_eq!(c.media_role(), Some("video"));
        assert_eq!(c.windows_category(), 10);
        c.usage = A::USAGE_VOICE_COMMUNICATION;
        assert_eq!(c.media_role(), Some("phone"));
        assert_eq!(c.windows_category(), 3);
        c.usage = A::USAGE_UNKNOWN;
        c.content_type = A::CONTENT_TYPE_SPEECH;
        assert_eq!(c.media_role(), None);
        assert_eq!(c.windows_category(), 9);
        c.usage = A::USAGE_NOTIFICATION;
        assert_eq!(c.media_role(), Some("event"));
        assert_eq!(c.windows_category(), 4);
    }

    #[test]
    fn a_stream_without_a_name_is_the_apps() {
        let mut c = OutputConfig::new(48_000, 1);
        assert!(!c.stream_name().is_empty());
        c.name = "Telefon medya sesi".into();
        assert_eq!(c.stream_name(), "Telefon medya sesi");
        assert_eq!(c.device_buffer_ms(), 30);
        c.performance_mode = crate::AudioTrack::PERFORMANCE_MODE_LOW_LATENCY;
        assert_eq!(c.device_buffer_ms(), 10);
    }
}
