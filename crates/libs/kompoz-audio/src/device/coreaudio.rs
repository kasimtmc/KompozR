//! macOS's output: Core Audio's default output unit (the system's output device, followed as the user changes it),
//! its render callback pulling from the render on Core Audio's thread (which never waits: it gives silence when it
//! has nothing). The unit converts the stream's rate to the device's; it is opened for two channels (one is played
//! on both: the render's user mixes it). Core Audio's unit has no stream name or role.
//!
//! (stage 18: kompoz-media's own engine's; stage 20: this library's, the media engine's sound playing through it.)
//!
//! An FFI module: what Core Audio passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::{OutputConfig, OutputDevice, OutputFormat, Render};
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
struct AudioStreamBasicDescription {
    sample_rate: f64,
    format_id: u32,
    format_flags: u32,
    bytes_per_packet: u32,
    frames_per_packet: u32,
    bytes_per_frame: u32,
    channels_per_frame: u32,
    bits_per_channel: u32,
    reserved: u32,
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

#[repr(C)]
struct PropertyAddress {
    selector: u32,
    scope: u32,
    element: u32,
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

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const PropertyAddress,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
}

const fn four(c: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*c)
}

/// `kAudioUnitProperty_StreamFormat`, `kAudioUnitProperty_SetRenderCallback`, `kAudioUnitScope_Input`.
const STREAM_FORMAT: u32 = 8;
const SET_RENDER_CALLBACK: u32 = 23;
const SCOPE_INPUT: u32 = 1;
/// `kAudioFormatLinearPCM`; `kAudioFormatFlagIsFloat | kAudioFormatFlagIsPacked`.
const LINEAR_PCM: u32 = four(b"lpcm");
const FLOAT_PACKED: u32 = 1 | 8;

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

/// The default output device's latency, in µs: its own, its safety offset and its buffer (what Core Audio holds
/// before a frame is heard).
fn device_latency_us() -> i64 {
    let get = |object: u32, selector: u32, scope: u32, out: &mut [u8]| -> bool {
        let address = PropertyAddress { selector, scope, element: 0 };
        let mut size = out.len() as u32;
        // SAFETY: `out` is `size` writable bytes; the address names a property of that size.
        unsafe {
            AudioObjectGetPropertyData(object, &address, 0, std::ptr::null(), &mut size, out.as_mut_ptr().cast()) == 0
        }
    };
    let global = four(b"glob");
    let output = four(b"outp");
    let mut device = [0u8; 4];
    // (kAudioObjectSystemObject = 1, kAudioHardwarePropertyDefaultOutputDevice)
    if !get(1, four(b"dOut"), global, &mut device) {
        return 0;
    }
    let device = u32::from_ne_bytes(device);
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

/// Core Audio's default output unit pulling from a render.
struct CoreAudioDevice {
    unit: AudioUnit,
    callback: *mut Callback,
    format: OutputFormat,
    latency_us: i64,
    running: bool,
}

// SAFETY: the unit is Core Audio's, its calls safe from any thread; the callback is reached by Core Audio's thread
// alone (and freed only after the unit is disposed of).
unsafe impl Send for CoreAudioDevice {}

pub(super) fn open(config: &OutputConfig, pull: Render) -> Result<Box<dyn OutputDevice>, String> {
    let channels = 2u32;
    let desc = AudioComponentDescription {
        kind: four(b"auou"),
        sub_kind: four(b"def "),
        manufacturer: four(b"appl"),
        flags: 0,
        flags_mask: 0,
    };
    let latency_us = device_latency_us();
    // SAFETY: plain Core Audio calls on a unit made here; every pointer passed lives through the call (the callback's
    // until `Drop` disposes of the unit).
    unsafe {
        let component = AudioComponentFindNext(std::ptr::null_mut(), &desc);
        if component.is_null() {
            return Err("no default output unit".into());
        }
        let mut unit: AudioUnit = std::ptr::null_mut();
        let status = AudioComponentInstanceNew(component, &mut unit);
        if status != 0 || unit.is_null() {
            return Err(format!("AudioComponentInstanceNew: {status}"));
        }
        let callback = Box::into_raw(Box::new(Callback { render: pull, latency_us }));
        let device = CoreAudioDevice {
            unit,
            callback,
            format: OutputFormat { sample_rate: config.sample_rate, channels: channels as usize },
            latency_us,
            running: false,
        };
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
        let rc = RenderCallback { proc: render, refcon: callback.cast() };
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
        Ok(Box::new(device))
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
        self.format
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
            drop(Box::from_raw(self.callback));
        }
    }
}
