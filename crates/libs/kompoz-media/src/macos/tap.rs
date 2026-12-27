//! The audio effects of a macOS media session (Nucleus's `audio_effects.h` in Rust): an `MTAudioProcessingTap` on
//! each audio track of the item's audio mix runs kompoz-media-engine's effects (the loudness gain, the equalizer's
//! peaking filters, the output level) on the decoded audio, after AVFoundation's own effects, on Core Audio's thread,
//! and watches it for the silences skipped (`skipSilence`: AVFoundation has no such setting). The parameters are taken
//! by the tap through a try-lock (`AudioEffects`): Core Audio's thread never waits for the app's.
//!
//! AVFoundation applies an audio mix to file-based assets only: an HLS stream gets no effects (no level, no silences
//! skipped).
//!
//! An FFI module: what Core Audio passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::player::{AudioStreamBasicDescription, CMTime, CMTimeRange, media_log};
use kompoz_media_engine::audio::{AudioEffects, EffectsProcessor, SILENCE_THRESHOLD, SilenceSkipper};
use objc2::encode::{Encoding, RefEncode};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use std::ffi::c_void;
use std::sync::{Arc, Mutex};

/// `MTAudioProcessingTapRef`'s target, opaque.
#[repr(C)]
pub(super) struct OpaqueTap {
    _opaque: [u8; 0],
}

// SAFETY: a pointer to it is MediaToolbox's `MTAudioProcessingTapRef` (`^{opaqueMTAudioProcessingTap=}`).
unsafe impl RefEncode for OpaqueTap {
    const ENCODING_REF: Encoding = Encoding::Pointer(&Encoding::Struct("opaqueMTAudioProcessingTap", &[]));
}

/// `AudioBuffer`.
#[repr(C)]
struct AudioBuffer {
    channels: u32,
    size: u32,
    data: *mut c_void,
}

/// `AudioBufferList` (its buffers follow the first).
#[repr(C)]
struct AudioBufferList {
    count: u32,
    buffers: [AudioBuffer; 1],
}

type Tap = *mut OpaqueTap;

/// `MTAudioProcessingTapCallbacks` (version 0). MediaToolbox's headers pack their structs to 4 bytes
/// (`#pragma pack(push, 4)`): the client's pointer follows the version at 4, not at 8.
#[repr(C, packed(4))]
struct Callbacks {
    version: i32,
    client_info: *mut c_void,
    init: Option<unsafe extern "C" fn(Tap, *mut c_void, *mut *mut c_void)>,
    finalize: Option<unsafe extern "C" fn(Tap)>,
    prepare: Option<unsafe extern "C" fn(Tap, isize, *const AudioStreamBasicDescription)>,
    unprepare: Option<unsafe extern "C" fn(Tap)>,
    process: Option<unsafe extern "C" fn(Tap, isize, u32, *mut AudioBufferList, *mut isize, *mut u32)>,
}

/// `kMTAudioProcessingTapCreationFlag_PostEffects`: after AVFoundation's own (the volume, the pitch).
const POST_EFFECTS: u32 = 1 << 1;
/// `kAudioFormatLinearPCM` ('lpcm'), `kAudioFormatFlagIsFloat`.
const LINEAR_PCM: u32 = 0x6C70_636D;
const FLAG_FLOAT: u32 = 1;

#[link(name = "MediaToolbox", kind = "framework")]
unsafe extern "C" {
    fn MTAudioProcessingTapCreate(
        allocator: *const c_void,
        callbacks: *const Callbacks,
        flags: u32,
        tap: *mut Tap,
    ) -> i32;
    fn MTAudioProcessingTapGetStorage(tap: Tap) -> *mut c_void;
    fn MTAudioProcessingTapGetSourceAudio(
        tap: Tap,
        frames: isize,
        list: *mut AudioBufferList,
        flags: *mut u32,
        range: *mut CMTimeRange,
        frames_out: *mut isize,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFRelease(object: *const c_void);
}

/// One tap's own: its processor (the filters' history is its track's) and what it shares with the session.
struct TapContext {
    /// The processor and the format (channels, rate; 0 when the format isn't 32-bit float PCM: passed through).
    state: Mutex<(EffectsProcessor, usize, u32)>,
    skipper: Arc<SilenceSkipper>,
}

unsafe extern "C" fn tap_init(_: Tap, client: *mut c_void, storage: *mut *mut c_void) {
    // SAFETY: the context `audio_mix` leaked for this tap (one strong count, given to the tap here, dropped by
    // finalize).
    unsafe { *storage = client };
}

unsafe extern "C" fn tap_finalize(tap: Tap) {
    // SAFETY: the storage init set: the tap's strong count, given back.
    unsafe { drop(Arc::from_raw(MTAudioProcessingTapGetStorage(tap) as *const TapContext)) };
}

unsafe extern "C" fn tap_prepare(tap: Tap, _: isize, format: *const AudioStreamBasicDescription) {
    // SAFETY: the tap's context (alive until finalize); the format Core Audio gives, read.
    unsafe {
        let context = &*(MTAudioProcessingTapGetStorage(tap) as *const TapContext);
        let f = &*format;
        let float = f.format_id == LINEAR_PCM && f.format_flags & FLAG_FLOAT != 0 && f.bits_per_channel == 32;
        let mut state = context.state.lock().unwrap_or_else(|e| e.into_inner());
        let (channels, rate) =
            if float { (f.channels_per_frame as usize, f.sample_rate.round() as u32) } else { (0, 0) };
        media_log(|| format!("audio tap prepared: {channels} channels at {rate} Hz (float: {float})"));
        state.0.set_format(channels, rate);
        state.0.reset();
        state.1 = channels;
        state.2 = rate;
    }
}

unsafe extern "C" fn tap_unprepare(_: Tap) {}

unsafe extern "C" fn tap_process(
    tap: Tap,
    frames: isize,
    _: u32,
    list: *mut AudioBufferList,
    frames_out: *mut isize,
    flags_out: *mut u32,
) {
    // SAFETY: the source audio fetched into Core Audio's list (its buffers, `count` of them, each `size` bytes of
    // floats when prepared so), processed in place; the tap's context alive until finalize.
    unsafe {
        let mut range = CMTimeRange { start: CMTime::INVALID, duration: CMTime::INVALID };
        if MTAudioProcessingTapGetSourceAudio(tap, frames, list, flags_out, &mut range, frames_out) != 0 {
            return;
        }
        let context = &*(MTAudioProcessingTapGetStorage(tap) as *const TapContext);
        // (Core Audio's thread never waits: a tap being prepared meanwhile skips this buffer)
        let Ok(mut state) = context.state.try_lock() else { return };
        let channels = state.1;
        if channels == 0 || *frames_out <= 0 || list.is_null() {
            return;
        }
        let count = (*list).count as usize;
        let buffers = std::slice::from_raw_parts_mut((*list).buffers.as_mut_ptr(), count);
        let slice = |b: &AudioBuffer| -> &mut [f32] {
            if b.data.is_null() || !(b.data as usize).is_multiple_of(align_of::<f32>()) {
                return &mut [];
            }
            std::slice::from_raw_parts_mut(b.data as *mut f32, b.size as usize / 4)
        };
        // Only audio that covers media time is watched: after a seek or a change of speed AVFoundation hands the tap
        // buffers of no duration, stamped ahead of where playback is (its time stretching starting again: silence, or
        // sound of another time) — taken as the media at their stamp, they were silences in the middle of the sound,
        // which then played fast.
        let covered = range.duration.seconds();
        if context.skipper.is_enabled() && range.start.numeric() && range.duration.numeric() && covered > 0.0 {
            let start_us = (range.start.seconds() * 1e6) as i64;
            // (the media time the frames cover: at another speed, after AVFoundation's time stretching, more or less
            // than the frames at the stream's rate)
            let media_rate = (*frames_out as f64 / covered).round() as u32;
            context.skipper.feed(start_us, media_rate.max(1), *frames_out as usize, |r| {
                buffers.iter().all(|b| {
                    let stride = b.channels.max(1) as usize;
                    let data = slice(b);
                    data.get(r.start * stride..(r.end * stride).min(data.len()))
                        .is_none_or(|d| d.iter().all(|s| s.abs() < SILENCE_THRESHOLD))
                })
            });
        }
        let rate = state.2;
        let processor = &mut state.0;
        if processor.start() {
            let (mut sum, mut samples, mut first) = (0.0, 0, 0);
            for b in buffers.iter() {
                let data = slice(b);
                let stride = b.channels.max(1) as usize;
                sum += processor.run(data, stride, first);
                samples += data.len();
                first += stride;
            }
            processor.finish(sum, samples);
        }
        // (stage 20) What is heard, by the media time it covers (the same buffers of no duration left out)
        if let Some(tap) = processor.tapped()
            && range.start.numeric()
            && range.duration.numeric()
            && covered > 0.0
        {
            const MAX_BUFFERS: usize = 16;
            let mut list: [(&[f32], usize); MAX_BUFFERS] = [(&[], 1); MAX_BUFFERS];
            for (l, b) in list.iter_mut().zip(buffers.iter()) {
                *l = (&*slice(b), b.channels.max(1) as usize);
            }
            let start_us = (range.start.seconds() * 1e6) as i64;
            let duration_us = (covered * 1e6) as i64;
            tap.feed_buffers(start_us, Some(duration_us), rate, *frames_out as usize, &list[..count.min(MAX_BUFFERS)]);
        }
    }
}

/// An audio mix running `effects` on each of `tracks` (the asset's audio tracks: whichever plays), feeding
/// `skipper`; none when no tap could be made.
pub(super) fn audio_mix(
    tracks: &[Retained<AnyObject>],
    effects: &Arc<AudioEffects>,
    skipper: &Arc<SilenceSkipper>,
) -> Option<Retained<AnyObject>> {
    let mut parameters = Vec::new();
    for track in tracks {
        let context = Arc::new(TapContext { state: Mutex::new((effects.processor(), 0, 0)), skipper: skipper.clone() });
        let client = Arc::into_raw(context.clone()) as *mut c_void;
        let callbacks = Callbacks {
            version: 0,
            client_info: client,
            init: Some(tap_init),
            finalize: Some(tap_finalize),
            prepare: Some(tap_prepare),
            unprepare: Some(tap_unprepare),
            process: Some(tap_process),
        };
        let mut tap: Tap = std::ptr::null_mut();
        // SAFETY: a new tap (init runs within, taking the leaked strong count); a failure gives it back here. The
        // input parameters retain the tap (a CF object), our reference released after.
        unsafe {
            let status = MTAudioProcessingTapCreate(std::ptr::null(), &callbacks, POST_EFFECTS, &mut tap);
            media_log(|| format!("audio tap made: {status}"));
            if status != 0 || tap.is_null() {
                drop(Arc::from_raw(client as *const TapContext));
                continue;
            }
            let params: Retained<AnyObject> =
                msg_send![class!(AVMutableAudioMixInputParameters), audioMixInputParametersWithTrack: &**track];
            let _: () = msg_send![&*params, setAudioTapProcessor: tap];
            CFRelease(tap as *const c_void);
            parameters.push(params);
        }
    }
    if parameters.is_empty() {
        return None;
    }
    // SAFETY: an AVMutableAudioMix given its input parameters (an NSArray of them, copied).
    unsafe {
        let objects: Vec<*const AnyObject> = parameters.iter().map(Retained::as_ptr).collect();
        let array: Retained<AnyObject> =
            msg_send![class!(NSArray), arrayWithObjects: objects.as_ptr(), count: objects.len()];
        let mix: Retained<AnyObject> = msg_send![class!(AVMutableAudioMix), audioMix];
        let _: () = msg_send![&*mix, setInputParameters: &*array];
        Some(mix)
    }
}
