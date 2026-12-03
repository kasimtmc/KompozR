//! The audio effect every Media Foundation engine of the media player carries (`IMFMediaEngineEx::InsertAudioEffect`,
//! Nucleus's `audio_effect.h` in Rust): a Media Foundation transform of ours that runs kompoz-media-engine's audio
//! effects (the loudness gain, the equalizer's peaking filters, the output level) on the decoded audio — 32-bit float
//! PCM in and out, processed in place (the engine's topology converts around it) — and watches it for the silences
//! skipped (`skipSilence`: Media Foundation has no such setting). Flat and unity, it only measures.
//!
//! One input and one output stream; a sample taken in is handed out processed (`MFT_OUTPUT_STREAM_PROVIDES_SAMPLES`).
//! Media Foundation calls it from its own threads, one at a time per stream; its state is behind a lock.
//!
//! An FFI module: what Media Foundation passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use ::windows::Win32::Foundation::E_NOTIMPL;
use ::windows::Win32::Media::MediaFoundation::*;
use ::windows_core::{Error, Ref, Result, implement};
use kompoz_media_engine::audio::{AudioEffects, EffectsProcessor, SilenceSkipper};
use std::sync::{Arc, Mutex, MutexGuard};

struct State {
    input: Option<IMFMediaType>,
    output: Option<IMFMediaType>,
    /// The sample taken in and not yet handed out.
    pending: Option<IMFSample>,
    processor: EffectsProcessor,
    channels: usize,
    rate: u32,
}

/// The transform (made with [`AudioEffect::transform`], inserted as an `IMFTransform`).
#[implement(IMFTransform)]
pub(super) struct AudioEffect {
    state: Mutex<State>,
    skipper: Arc<SilenceSkipper>,
}

// SAFETY: the media types and samples held are Media Foundation's free-threaded objects; everything is behind the
// lock.
unsafe impl Send for AudioEffect {}
// SAFETY: as above.
unsafe impl Sync for AudioEffect {}

impl AudioEffect {
    pub(super) fn transform(effects: &Arc<AudioEffects>, skipper: Arc<SilenceSkipper>) -> IMFTransform {
        AudioEffect {
            state: Mutex::new(State {
                input: None,
                output: None,
                pending: None,
                processor: effects.processor(),
                channels: 0,
                rate: 0,
            }),
            skipper,
        }
        .into()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn stream(id: u32) -> Result<()> {
    if id == 0 { Ok(()) } else { Err(MF_E_INVALIDSTREAMNUMBER.into()) }
}

/// Whether `t` is 32-bit float PCM, and its channels and rate.
fn float_audio(t: &IMFMediaType) -> Option<(usize, u32)> {
    // SAFETY: getters of a live media type.
    unsafe {
        let float = t.GetGUID(&MF_MT_MAJOR_TYPE).ok()? == MFMediaType_Audio
            && t.GetGUID(&MF_MT_SUBTYPE).ok()? == MFAudioFormat_Float
            && t.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(32) == 32;
        let channels = t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0) as usize;
        let rate = t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0);
        float.then_some((channels, rate))
    }
}

/// The other side's type when it is set (out = in), else a partial float PCM type.
fn available(other: &Option<IMFMediaType>) -> Result<IMFMediaType> {
    if let Some(t) = other {
        return Ok(t.clone());
    }
    // SAFETY: a new media type, its two GUIDs set.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        Ok(t)
    }
}

/// Whether two audio types have the same channels and rate.
fn same_format(a: &IMFMediaType, b: &IMFMediaType) -> bool {
    float_audio(a).is_some_and(|f| float_audio(b) == Some(f))
}

impl IMFTransform_Impl for AudioEffect_Impl {
    fn GetStreamLimits(&self, in_min: *mut u32, in_max: *mut u32, out_min: *mut u32, out_max: *mut u32) -> Result<()> {
        // SAFETY: the caller's out pointers.
        unsafe {
            for p in [in_min, in_max, out_min, out_max] {
                if !p.is_null() {
                    *p = 1;
                }
            }
        }
        Ok(())
    }

    fn GetStreamCount(&self, inputs: *mut u32, outputs: *mut u32) -> Result<()> {
        // SAFETY: the caller's out pointers.
        unsafe {
            for p in [inputs, outputs] {
                if !p.is_null() {
                    *p = 1;
                }
            }
        }
        Ok(())
    }

    fn GetStreamIDs(&self, _: u32, _: *mut u32, _: u32, _: *mut u32) -> Result<()> {
        // (fixed streams, numbered from 0: E_NOTIMPL is the answer the documentation asks for)
        Err(E_NOTIMPL.into())
    }

    fn GetInputStreamInfo(&self, id: u32, info: *mut MFT_INPUT_STREAM_INFO) -> Result<()> {
        stream(id)?;
        if !info.is_null() {
            // SAFETY: the caller's out pointer.
            unsafe { *info = MFT_INPUT_STREAM_INFO::default() };
        }
        Ok(())
    }

    fn GetOutputStreamInfo(&self, id: u32) -> Result<MFT_OUTPUT_STREAM_INFO> {
        stream(id)?;
        // The input sample, processed in place, is the output.
        Ok(MFT_OUTPUT_STREAM_INFO {
            dwFlags: (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_WHOLE_SAMPLES.0) as u32,
            ..Default::default()
        })
    }

    fn GetAttributes(&self) -> Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }

    fn GetInputStreamAttributes(&self, _: u32) -> Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }

    fn GetOutputStreamAttributes(&self, _: u32) -> Result<IMFAttributes> {
        Err(E_NOTIMPL.into())
    }

    fn DeleteInputStream(&self, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn AddInputStreams(&self, _: u32, _: *const u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetInputAvailableType(&self, id: u32, index: u32) -> Result<IMFMediaType> {
        stream(id)?;
        if index > 0 {
            return Err(MF_E_NO_MORE_TYPES.into());
        }
        available(&self.state().output)
    }

    fn GetOutputAvailableType(&self, id: u32, index: u32) -> Result<IMFMediaType> {
        stream(id)?;
        if index > 0 {
            return Err(MF_E_NO_MORE_TYPES.into());
        }
        available(&self.state().input)
    }

    fn SetInputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        if s.pending.is_some() {
            return Err(MF_E_TRANSFORM_CANNOT_CHANGE_MEDIATYPE_WHILE_PROCESSING.into());
        }
        let t = t.as_ref();
        if let Some(t) = t
            && (float_audio(t).is_none() || s.output.as_ref().is_some_and(|o| !same_format(t, o)))
        {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0 {
            return Ok(());
        }
        s.input = t.cloned();
        if let Some((channels, rate)) = t.and_then(float_audio) {
            s.channels = channels;
            s.rate = rate;
            s.processor.set_format(channels, rate);
        }
        Ok(())
    }

    fn SetOutputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        if s.pending.is_some() {
            return Err(MF_E_TRANSFORM_CANNOT_CHANGE_MEDIATYPE_WHILE_PROCESSING.into());
        }
        let t = t.as_ref();
        if let Some(t) = t
            && (float_audio(t).is_none() || s.input.as_ref().is_some_and(|i| !same_format(t, i)))
        {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0 {
            return Ok(());
        }
        s.output = t.cloned();
        Ok(())
    }

    fn GetInputCurrentType(&self, id: u32) -> Result<IMFMediaType> {
        stream(id)?;
        self.state().input.clone().ok_or_else(|| MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }

    fn GetOutputCurrentType(&self, id: u32) -> Result<IMFMediaType> {
        stream(id)?;
        self.state().output.clone().ok_or_else(|| MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }

    fn GetInputStatus(&self, id: u32) -> Result<u32> {
        stream(id)?;
        Ok(if self.state().pending.is_some() { 0 } else { MFT_INPUT_STATUS_ACCEPT_DATA.0 as u32 })
    }

    fn GetOutputStatus(&self) -> Result<u32> {
        Ok(if self.state().pending.is_some() { MFT_OUTPUT_STATUS_SAMPLE_READY.0 as u32 } else { 0 })
    }

    fn SetOutputBounds(&self, _: i64, _: i64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessMessage(&self, message: MFT_MESSAGE_TYPE, _: usize) -> Result<()> {
        if message == MFT_MESSAGE_COMMAND_FLUSH {
            // A seek: what was taken in belongs to the media left behind.
            let mut s = self.state();
            s.pending = None;
            s.processor.reset();
            self.skipper.discontinuity();
        }
        Ok(())
    }

    fn ProcessInput(&self, id: u32, sample: Ref<IMFSample>, _: u32) -> Result<()> {
        stream(id)?;
        let sample = sample.as_ref().ok_or_else(|| Error::from(::windows::Win32::Foundation::E_POINTER))?;
        let mut s = self.state();
        if s.input.is_none() || s.output.is_none() || s.pending.is_some() {
            return Err(MF_E_NOTACCEPTING.into());
        }
        s.pending = Some(sample.clone());
        Ok(())
    }

    fn ProcessOutput(&self, _: u32, count: u32, buffers: *mut MFT_OUTPUT_DATA_BUFFER, status: *mut u32) -> Result<()> {
        if count != 1 || buffers.is_null() {
            return Err(::windows::Win32::Foundation::E_INVALIDARG.into());
        }
        let mut s = self.state();
        if !status.is_null() {
            // SAFETY: the caller's out pointer.
            unsafe { *status = 0 };
        }
        let Some(sample) = s.pending.take() else { return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into()) };
        let (channels, rate) = (s.channels, s.rate);
        // SAFETY: the sample's one buffer (made contiguous), locked while its floats are processed in place (Media
        // Foundation's audio buffers are allocated aligned; one that isn't is left alone), unlocked after; its time
        // read; then handed to the caller, which owns the reference from now on.
        unsafe {
            if let Ok(buffer) = sample.ConvertToContiguousBuffer() {
                let mut data: *mut u8 = std::ptr::null_mut();
                let mut length = 0u32;
                if buffer.Lock(&mut data, None, Some(&mut length)).is_ok() {
                    if !data.is_null() && (data as usize).is_multiple_of(align_of::<f32>()) {
                        let samples = std::slice::from_raw_parts_mut(data.cast::<f32>(), length as usize / 4);
                        if self.skipper.is_enabled()
                            && let Ok(time) = sample.GetSampleTime()
                        {
                            // (100 ns units: the media's time)
                            self.skipper.feed_f32(time / 10, rate, channels, samples);
                        }
                        s.processor.process_f32(samples);
                    }
                    let _ = buffer.Unlock();
                }
            }
            let out = &mut *buffers;
            out.pSample = std::mem::ManuallyDrop::new(Some(sample));
            out.dwStatus = 0;
        }
        Ok(())
    }
}
