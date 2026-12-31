//! macOS's output: Core Audio's default output unit (the system's output device, followed as the user changes it),
//! its render callback pulling from the render on Core Audio's thread (which never waits: it gives silence when it
//! has nothing). The unit converts the stream's rate to the device's; it is opened for two channels (one is played
//! on both: the render's user mixes it). Core Audio's unit has no stream name or role.
//!
//! (stage 21) A chosen device ([`OutputConfig::device`]: its UID) is played to by a HAL output unit set to it (lost
//! as the device goes); a device rate asked for ([`OutputConfig::device_rate`]) is set as the device's nominal rate
//! as the output opens, the one it had given back as it closes; an exclusive output ([`OutputConfig::exclusive`])
//! takes the device in hog mode (no other app's sound on it) and sets its output stream's physical format to the
//! stream's rate and bit depth (16, 24 or 32-bit integers): the unit's floats become those integers unchanged for 16
//! and 24-bit samples — bit-perfect at the device's own volume. Where hog mode or the format isn't taken, the
//! output plays mixed.
//!
//! (stage 18: kompoz-media's own engine's; stage 20: this library's, the media engine's sound playing through it.)
//!
//! An FFI module: what Core Audio passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::coreaudio_devices::{
    AudioObjectGetPropertyData, AudioStreamBasicDescription, FLAG_FLOAT, FLAG_PACKED, GLOBAL, LINEAR_PCM, OUTPUT,
    PropertyAddress, default_output, device_of_uid, encoding_of, four, get, get_list, output_stream, set, uid_of,
};
use super::{OutputConfig, OutputDevice, OutputFormat, Render};
use crate::AudioFormat;
use std::ffi::c_void;

#[repr(C)]
struct AudioComponentDescription {
    kind: u32,
    sub_kind: u32,
    manufacturer: u32,
    flags: u32,
    flags_mask: u32,
}

#[repr(C)]
struct AudioBuffer {
    channels: u32,
    size: u32,
    data: *mut c_void,
}

#[repr(C)]
struct AudioBufferList {
    count: u32,
    buffers: [AudioBuffer; 1],
}

type RenderProc = unsafe extern "C" fn(*mut c_void, *mut u32, *const c_void, u32, u32, *mut AudioBufferList) -> i32;

#[repr(C)]
struct RenderCallback {
    proc: RenderProc,
    refcon: *mut c_void,
}

type AudioUnit = *mut c_void;

#[link(name = "AudioToolbox", kind = "framework")]
unsafe extern "C" {
    fn AudioComponentFindNext(after: *mut c_void, desc: *const AudioComponentDescription) -> *mut c_void;
    fn AudioComponentInstanceNew(component: *mut c_void, unit: *mut AudioUnit) -> i32;
    fn AudioComponentInstanceDispose(unit: AudioUnit) -> i32;
    fn AudioUnitSetProperty(unit: AudioUnit, id: u32, scope: u32, element: u32, data: *const c_void, size: u32) -> i32;
    fn AudioUnitInitialize(unit: AudioUnit) -> i32;
    fn AudioUnitUninitialize(unit: AudioUnit) -> i32;
    fn AudioOutputUnitStart(unit: AudioUnit) -> i32;
    fn AudioOutputUnitStop(unit: AudioUnit) -> i32;
}

unsafe extern "C" {
    fn getpid() -> i32;
}

/// `kAudioOutputUnitProperty_CurrentDevice`, `kAudioUnitScope_Global`.
const CURRENT_DEVICE: u32 = 2000;
const SCOPE_GLOBAL: u32 = 0;

/// `kAudioUnitProperty_StreamFormat`, `kAudioUnitProperty_SetRenderCallback`, `kAudioUnitScope_Input`.
const STREAM_FORMAT: u32 = 8;
const SET_RENDER_CALLBACK: u32 = 23;
const SCOPE_INPUT: u32 = 1;
/// `kAudioFormatLinearPCM`; `kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked`.
const FLOAT_PACKED: u32 = FLAG_FLOAT | FLAG_PACKED;

/// What the render callback reaches: the render and the device's latency.
struct Callback {
    render: Render,
    latency_us: i64,
}

/// Core Audio's render callback: the render's next frames into the unit's buffer.
unsafe extern "C" fn render(
    refcon: *mut c_void,
    _flags: *mut u32,
    _time: *const c_void,
    _bus: u32,
    _frames: u32,
    data: *mut AudioBufferList,
) -> i32 {
    // SAFETY: `refcon` is the output's `Callback`, alive until the unit is disposed of and reached only from Core
    // Audio's render thread (one render at a time); `data` is the unit's buffer list (one interleaved buffer: the
    // format set says so), its `size` bytes writable for this call.
    unsafe {
        let callback = &mut *(refcon as *mut Callback);
        if data.is_null() || (*data).count == 0 {
            return 0;
        }
        let buffer = &mut (*data).buffers[0];
        if buffer.data.is_null() {
            return 0;
        }
        let out = std::slice::from_raw_parts_mut(buffer.data as *mut f32, buffer.size as usize / 4);
        let _ = (callback.render)(out, callback.latency_us);
    }
    0
}

/// A device's latency, in µs: its own, its safety offset and its buffer (what Core Audio holds before a frame is
/// heard).
fn device_latency_us(device: u32) -> i64 {
    let get = |object: u32, selector: u32, scope: u32, out: &mut [u8]| -> bool {
        let address = PropertyAddress { selector, scope, element: 0 };
        let mut size = out.len() as u32;
        // SAFETY: `out` is `size` writable bytes; the address names a property of that size.
        unsafe {
            AudioObjectGetPropertyData(object, &address, 0, std::ptr::null(), &mut size, out.as_mut_ptr().cast()) == 0
        }
    };
    let (global, output) = (GLOBAL, OUTPUT);
    let mut frames = 0u32;
    for selector in [four(b"ltnc"), four(b"saft"), four(b"fsiz")] {
        let mut v = [0u8; 4];
        if get(device, selector, output, &mut v) {
            frames += u32::from_ne_bytes(v);
        }
    }
    let mut rate = [0u8; 8];
    let rate = if get(device, four(b"nsrt"), global, &mut rate) { f64::from_ne_bytes(rate) } else { 48_000.0 };
    (f64::from(frames) * 1_000_000.0 / rate.max(1.0)) as i64
}

/// Core Audio's default output unit (or a HAL output unit on a chosen device) pulling from a render.
struct CoreAudioDevice {
    unit: AudioUnit,
    callback: *mut Callback,
    format: OutputFormat,
    latency_us: i64,
    running: bool,
    /// The device played to (the default's as the output opened), and whether it was chosen.
    device: u32,
    chosen: bool,
    /// What the output changed on the device, given back as it closes: its nominal rate, its hog mode, its output
    /// stream's physical format.
    restore_rate: Option<f64>,
    hogged: bool,
    restore_format: Option<(u32, AudioStreamBasicDescription)>,
}

/// The output stream's physical format of `rate` and `encoding`'s integers (16, 24, 32 bits; the device's channels),
/// where the device has one.
fn physical_format(stream: u32, rate: u32, encoding: i32) -> Option<AudioStreamBasicDescription> {
    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct Ranged {
        format: AudioStreamBasicDescription,
        min: f64,
        max: f64,
    }
    let wanted: &[i32] = match encoding {
        AudioFormat::ENCODING_PCM_16BIT | AudioFormat::ENCODING_PCM_8BIT => {
            &[AudioFormat::ENCODING_PCM_16BIT, AudioFormat::ENCODING_PCM_24BIT_PACKED, AudioFormat::ENCODING_PCM_32BIT]
        }
        AudioFormat::ENCODING_PCM_24BIT_PACKED => {
            &[AudioFormat::ENCODING_PCM_24BIT_PACKED, AudioFormat::ENCODING_PCM_32BIT]
        }
        AudioFormat::ENCODING_PCM_32BIT => &[AudioFormat::ENCODING_PCM_32BIT],
        _ => {
            &[AudioFormat::ENCODING_PCM_FLOAT, AudioFormat::ENCODING_PCM_32BIT, AudioFormat::ENCODING_PCM_24BIT_PACKED]
        }
    };
    let all = get_list::<Ranged>(stream, four(b"pft#"), GLOBAL);
    let rate = f64::from(rate);
    wanted.iter().find_map(|&e| {
        all.iter()
            .filter(|r| r.min <= rate && rate <= r.max && encoding_of(&r.format) == Some(e))
            .map(|r| AudioStreamBasicDescription { sample_rate: rate, ..r.format })
            .next()
    })
}

// SAFETY: the unit is Core Audio's, its calls safe from any thread; the callback is reached by Core Audio's thread
// alone (and freed only after the unit is disposed of).
unsafe impl Send for CoreAudioDevice {}

pub(super) fn open(config: &OutputConfig, pull: Render) -> Result<Box<dyn OutputDevice>, String> {
    let channels = 2u32;
    // (stage 21) a chosen device: a HAL output unit set to it; else the default output unit, following the default
    let chosen = config.device.as_deref().and_then(device_of_uid);
    let device = chosen.or_else(default_output).unwrap_or(0);
    let desc = AudioComponentDescription {
        kind: four(b"auou"),
        sub_kind: if chosen.is_some() { four(b"ahal") } else { four(b"def ") },
        manufacturer: four(b"appl"),
        flags: 0,
        flags_mask: 0,
    };
    // SAFETY: plain Core Audio calls on a unit made here; every pointer passed lives through the call (the callback's
    // until `Drop` disposes of the unit).
    unsafe {
        let component = AudioComponentFindNext(std::ptr::null_mut(), &desc);
        if component.is_null() {
            return Err("no output unit".into());
        }
        let mut unit: AudioUnit = std::ptr::null_mut();
        let status = AudioComponentInstanceNew(component, &mut unit);
        if status != 0 || unit.is_null() {
            return Err(format!("AudioComponentInstanceNew: {status}"));
        }
        let mut format = OutputFormat::new(config.sample_rate, channels as usize);
        let mut out = CoreAudioDevice {
            unit,
            callback: std::ptr::null_mut(),
            format: format.clone(),
            latency_us: 0,
            running: false,
            device,
            chosen: chosen.is_some(),
            restore_rate: None,
            hogged: false,
            restore_format: None,
        };
        if let Some(id) = chosen {
            let status = AudioUnitSetProperty(
                unit,
                CURRENT_DEVICE,
                SCOPE_GLOBAL,
                0,
                (&id as *const u32).cast(),
                size_of::<u32>() as u32,
            );
            if status != 0 {
                return Err(format!("the device: {status}"));
            }
            format.device = uid_of(id);
        }
        if device != 0 {
            out.prepare_device(config, &mut format);
        }
        let latency_us = device_latency_us(device);
        out.latency_us = latency_us;
        out.callback = Box::into_raw(Box::new(Callback { render: pull, latency_us }));
        let asbd = AudioStreamBasicDescription {
            sample_rate: f64::from(config.sample_rate),
            format_id: LINEAR_PCM,
            format_flags: FLOAT_PACKED,
            bytes_per_packet: 4 * channels,
            frames_per_packet: 1,
            bytes_per_frame: 4 * channels,
            channels_per_frame: channels,
            bits_per_channel: 32,
            reserved: 0,
        };
        let status = AudioUnitSetProperty(
            unit,
            STREAM_FORMAT,
            SCOPE_INPUT,
            0,
            (&asbd as *const AudioStreamBasicDescription).cast(),
            size_of::<AudioStreamBasicDescription>() as u32,
        );
        if status != 0 {
            return Err(format!("the stream format: {status}"));
        }
        let rc = RenderCallback { proc: render, refcon: out.callback.cast() };
        let status = AudioUnitSetProperty(
            unit,
            SET_RENDER_CALLBACK,
            SCOPE_INPUT,
            0,
            (&rc as *const RenderCallback).cast(),
            size_of::<RenderCallback>() as u32,
        );
        if status != 0 {
            return Err(format!("the render callback: {status}"));
        }
        let status = AudioUnitInitialize(unit);
        if status != 0 {
            return Err(format!("AudioUnitInitialize: {status}"));
        }
        out.format = format;
        Ok(Box::new(out))
    }
}

impl CoreAudioDevice {
    /// The device's nominal rate set to the one asked for, and for an exclusive output its hog mode and physical
    /// format taken (each one's former state kept, given back as the output closes).
    fn prepare_device(&mut self, config: &OutputConfig, format: &mut OutputFormat) {
        let nominal = four(b"nsrt");
        if let Some(rate) = config.device_rate {
            let rate = f64::from(rate);
            if let Some(was) = get::<f64>(self.device, nominal, GLOBAL)
                && was != rate
                && set(self.device, nominal, GLOBAL, rate)
            {
                self.restore_rate = Some(was);
            }
        }
        if config.exclusive {
            // SAFETY: a plain libc call.
            let pid = unsafe { getpid() };
            let hog = four(b"oink");
            if get::<i32>(self.device, hog, GLOBAL) == Some(-1) && set(self.device, hog, GLOBAL, pid) {
                self.hogged = get::<i32>(self.device, hog, GLOBAL) == Some(pid);
            }
            let physical = four(b"pft ");
            if self.hogged
                && let Some(stream) = output_stream(self.device)
                && let Some(wanted) = physical_format(stream, config.sample_rate, config.encoding)
                && let Some(was) = get::<AudioStreamBasicDescription>(stream, physical, GLOBAL)
                && set(stream, physical, GLOBAL, wanted)
            {
                self.restore_format = Some((stream, was));
                format.encoding = encoding_of(&wanted).unwrap_or(AudioFormat::ENCODING_PCM_FLOAT);
                format.exclusive = true;
                format.bit_perfect = config.bit_perfect;
            } else {
                kompoz_platform_sys::system::log(
                    "kompoz: audio: the device takes no exclusive format of the stream's: mixed",
                );
            }
        }
        format.device_rate = get::<f64>(self.device, nominal, GLOBAL).map_or(0, |r| r as u32);
    }
}

impl OutputDevice for CoreAudioDevice {
    fn set_running(&mut self, running: bool) {
        if running == self.running {
            return;
        }
        self.running = running;
        // SAFETY: the unit is initialized and alive.
        unsafe {
            if running {
                AudioOutputUnitStart(self.unit);
            } else {
                AudioOutputUnitStop(self.unit);
            }
        }
    }

    fn latency_us(&self) -> i64 {
        self.latency_us
    }

    fn format(&self) -> OutputFormat {
        let mut format = self.format.clone();
        if let Some(rate) = get::<f64>(self.device, four(b"nsrt"), GLOBAL) {
            format.device_rate = rate as u32;
        }
        format
    }

    fn lost(&self) -> bool {
        // (a chosen device gone: `kAudioDevicePropertyDeviceIsAlive`; the default unit follows the default itself)
        self.chosen && get::<u32>(self.device, four(b"livn"), GLOBAL) != Some(1)
    }
}

impl Drop for CoreAudioDevice {
    fn drop(&mut self) {
        // SAFETY: the unit stops and is disposed of before the callback it calls is let go of (stopping waits for a
        // render in progress).
        unsafe {
            AudioOutputUnitStop(self.unit);
            AudioUnitUninitialize(self.unit);
            AudioComponentInstanceDispose(self.unit);
            if !self.callback.is_null() {
                drop(Box::from_raw(self.callback));
            }
        }
        if let Some((stream, was)) = self.restore_format {
            set(stream, four(b"pft "), GLOBAL, was);
        }
        if self.hogged {
            set(self.device, four(b"oink"), GLOBAL, -1i32);
        }
        if let Some(rate) = self.restore_rate {
            set(self.device, four(b"nsrt"), GLOBAL, rate);
        }
    }
}
