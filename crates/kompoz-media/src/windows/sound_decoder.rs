//! (stage 18) KompozR's own sound decoders inside Media Foundation: a decoder transform of ours (an `IMFTransform`,
//! synchronous, software) for Opus, Vorbis, FLAC and MPEG audio (`MFAudioFormat_Opus`, `_Vorbis`, `_FLAC`, `_MP3`,
//! `_MPEG`) running kompoz-media-engine's [`SoundDecoder`], registered in the process (`MFTRegisterLocal`,
//! `MFT_CATEGORY_AUDIO_DECODER`) beside the video one ([`media_decoder`](super::decoder)) so that the media
//! engine's pipeline picks it like any decoder Windows has.
//!
//! Registration and choice are the video one's: `ON` registers the codecs Windows has no decoder of (Vorbis
//! without the Web Media Extensions, Opus on an old Windows), `PREFER` all, `OFF` none; a registration is the
//! process's, each engine holding one ([`SoundRegistration`]) — and each player's mode decides all the same, by the
//! session its media types are tagged with ([`SessionLink`]): an input type of a session whose mode doesn't use
//! ours is refused, and the topology takes the next decoder.
//!
//! The decoder is made from the input type: its codec's configuration in `MF_MT_USER_DATA` (Opus's `OpusHead`,
//! Vorbis's three headers Xiph-laced or one after another, FLAC's `fLaC` and metadata blocks or STREAMINFO alone),
//! else from its rate and channels (Opus of one or two channels; MPEG audio needs nothing). It gives 32-bit float
//! PCM in the WAVE order of channels with their mask (`MFAudioFormat_Float`); a change of rate or channels (MPEG
//! audio's) is announced with `MF_E_TRANSFORM_STREAM_CHANGE`. Opus's pre-skip is dropped at the stream's start,
//! the times moved on by it. Flushes (seeks) reset the decoder.
//!
//! An FFI module: what Media Foundation passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::decoder::SessionLink;
use ::windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_INVALIDARG, E_NOTIMPL, E_POINTER};
use ::windows::Win32::Media::MediaFoundation::*;
use ::windows::Win32::System::Com::{CoTaskMemFree, IClassFactory, IClassFactory_Impl};
use ::windows_core::{BOOL, Error, GUID, IUnknown, Interface, Ref, Result, implement, w};
use kompoz_media_engine::ExtensionRendererMode;
use kompoz_media_engine::software_video::sound::{SoundCodec, SoundDecoder, decoder_config, flac_config};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};

/// (stage 18) How many times a transform of ours took a stream to decode (its input type set) in this process:
/// [`kompoz_sound_decoders_opened`](super::player::kompoz_sound_decoders_opened).
pub(super) static OPENED: AtomicU64 = AtomicU64::new(0);

/// Opus as Windows' MP4 source names it ("Opus" in its first four bytes; the Web Media Extensions' WebM and Ogg
/// sources say `MFAudioFormat_Opus`), its type without user data: the decoder's configuration made from its rate and
/// channels, as an `OpusHead` of no pre-skip.
#[allow(non_upper_case_globals)]
const MFAudioFormat_Opus_Mp4: GUID = GUID::from_u128(0x4f707573_767a_494d_b478_f29d25dc9037);

/// The subtypes the transform decodes and their codecs.
const SUBTYPES: [(GUID, SoundCodec); COUNT] = [
    (MFAudioFormat_Opus, SoundCodec::Opus),
    (MFAudioFormat_Opus_Mp4, SoundCodec::Opus),
    (MFAudioFormat_Vorbis, SoundCodec::Vorbis),
    (MFAudioFormat_FLAC, SoundCodec::Flac),
    (MFAudioFormat_MP3, SoundCodec::Mpeg { layer: 3 }),
    (MFAudioFormat_MPEG, SoundCodec::Mpeg { layer: 2 }),
];

/// How many subtypes there are.
const COUNT: usize = 6;

/// Packets in a row that fail before the stream is given up.
const MAX_ERRORS: u32 = 25;

/// The WAVE channel masks of 1 to 8 channels (`dwChannelMask`), the order the decoders give them in.
const CHANNEL_MASKS: [u32; 8] = [0x4, 0x3, 0x7, 0x33, 0x37, 0x3F, 0x70F, 0x63F];

// ---- Windows' own decoders ----

/// Whether Windows has a decoder of `subtype` of its own (ours, registered in the process, not counted), asked once
/// per process.
pub(super) fn system_decoder(subtype: GUID) -> bool {
    static FOUND: OnceLock<[bool; COUNT]> = OnceLock::new();
    let found = FOUND.get_or_init(|| SUBTYPES.map(|(s, _)| enumerate_system_decoders(s)));
    SUBTYPES.iter().position(|(s, _)| *s == subtype).is_some_and(|i| found[i])
}

fn enumerate_system_decoders(subtype: GUID) -> bool {
    let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Audio, guidSubtype: subtype };
    let flags = MFT_ENUM_FLAG(MFT_ENUM_FLAG_SYNCMFT.0 | MFT_ENUM_FLAG_ASYNCMFT.0 | MFT_ENUM_FLAG_SORTANDFILTER.0);
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: the enumeration's array (CoTaskMemAlloc'd, `count` activation objects) read, each released, the array
    // freed.
    unsafe {
        if MFTEnumEx(MFT_CATEGORY_AUDIO_DECODER, flags, Some(&input), None, &mut list, &mut count).is_err() {
            return false;
        }
        if !list.is_null() {
            for i in 0..count as usize {
                drop(std::ptr::read(list.add(i)));
            }
            CoTaskMemFree(Some(list as *const _));
        }
    }
    count > 0
}

/// Whether a sound of `mime` (a track's codec) plays under `mode`: by Windows' decoder or by ours; true for codecs
/// that aren't ours to say (AAC, AC-3…: Windows' own).
pub(super) fn plays_sound(mode: ExtensionRendererMode, mime: &str) -> bool {
    let Some(codec) = SoundCodec::of_mime(mime) else { return true };
    let subtypes: Vec<GUID> = SUBTYPES.iter().filter(|(_, c)| c.mime() == codec.mime()).map(|(s, _)| *s).collect();
    if subtypes.is_empty() {
        return true;
    }
    subtypes.iter().any(|&s| system_decoder(s)) || mode.uses_ours(false, codec.decodes())
}

// ---- Registration ----

struct Registry {
    factories: [Option<IClassFactory>; COUNT],
    users: [usize; COUNT],
}

// SAFETY: the factories are our own free-threaded objects; the registry is only touched under its lock.
unsafe impl Send for Registry {}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { factories: [const { None }; COUNT], users: [0; COUNT] });

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// An engine's want of KompozR's sound decoders: its subtypes registered while it lives (module docs).
pub(super) struct SoundRegistration {
    registered: Vec<usize>,
}

impl SoundRegistration {
    /// Registers what `mode` asks for (Media Foundation started).
    pub(super) fn new(mode: ExtensionRendererMode) -> SoundRegistration {
        let registered: Vec<usize> = (0..SUBTYPES.len())
            .filter(|&i| {
                let (subtype, codec) = SUBTYPES[i];
                codec.decodes() && mode.uses_ours(system_decoder(subtype), true)
            })
            .collect();
        let mut r = registry();
        for &i in &registered {
            r.users[i] += 1;
            if r.factories[i].is_some() {
                continue;
            }
            let (subtype, codec) = SUBTYPES[i];
            let factory: IClassFactory = DecoderFactory { subtype, codec }.into();
            let input = [MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Audio, guidSubtype: subtype }];
            let output =
                [MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Audio, guidSubtype: MFAudioFormat_Float }];
            // SAFETY: our factory and the type arrays, read during the call.
            let done = unsafe {
                MFTRegisterLocal(
                    &factory,
                    &MFT_CATEGORY_AUDIO_DECODER,
                    w!("KompozR sound decoder"),
                    MFT_ENUM_FLAG_SYNCMFT.0 as u32,
                    Some(&input),
                    Some(&output),
                )
            };
            match done {
                Ok(()) => r.factories[i] = Some(factory),
                Err(e) => kompoz_platform_sys::system::log(&format!(
                    "kompoz: media: {}'s decoder isn't registered ({e})",
                    codec.mime()
                )),
            }
        }
        SoundRegistration { registered }
    }

    /// Whether this registration has ours decode `subtype`.
    #[cfg(test)]
    fn has(&self, subtype: GUID) -> bool {
        self.registered.iter().any(|&i| SUBTYPES[i].0 == subtype)
    }
}

impl Drop for SoundRegistration {
    fn drop(&mut self) {
        let mut r = registry();
        for &i in &self.registered {
            r.users[i] = r.users[i].saturating_sub(1);
            if r.users[i] == 0
                && let Some(factory) = r.factories[i].take()
            {
                // SAFETY: the factory registered above.
                let _ = unsafe { MFTUnregisterLocal(&factory) };
            }
        }
    }
}

#[implement(IClassFactory)]
struct DecoderFactory {
    subtype: GUID,
    codec: SoundCodec,
}

impl IClassFactory_Impl for DecoderFactory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        riid: *const GUID,
        object: *mut *mut core::ffi::c_void,
    ) -> Result<()> {
        if object.is_null() || riid.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: the caller's out pointer.
        unsafe { *object = std::ptr::null_mut() };
        if outer.as_ref().is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let transform = SoundTransform::transform(self.subtype, self.codec);
        // SAFETY: the caller's interface id and out pointer, filled with a new reference.
        unsafe { transform.query(riid, object).ok() }
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

// ---- The decoder's configuration ----

// ---- The transform ----

/// Decoded samples not yet handed out: their time and duration (100 ns units), rate and channels.
struct Pcm {
    time: i64,
    samples: Vec<f32>,
    rate: u32,
    channels: usize,
}

struct State {
    input: Option<IMFMediaType>,
    output: Option<IMFMediaType>,
    decoder: Option<SoundDecoder>,
    /// The rate and channels the output type is for.
    format: Option<(u32, usize)>,
    pending: VecDeque<Pcm>,
    /// Where the next samples follow, for input without times (100 ns units).
    next_time: Option<i64>,
    /// Opus's samples still to drop at the stream's start (its pre-skip).
    skip: usize,
    errors: u32,
    discontinuity: bool,
}

/// The transform (made by its factory).
#[implement(IMFTransform)]
struct SoundTransform {
    subtype: GUID,
    codec: SoundCodec,
    state: Mutex<State>,
}

// SAFETY: the media types held are Media Foundation's free-threaded objects; everything is behind the lock.
unsafe impl Send for SoundTransform {}
// SAFETY: as above.
unsafe impl Sync for SoundTransform {}

impl SoundTransform {
    fn transform(subtype: GUID, codec: SoundCodec) -> IMFTransform {
        SoundTransform {
            subtype,
            codec,
            state: Mutex::new(State {
                input: None,
                output: None,
                decoder: None,
                format: None,
                pending: VecDeque::new(),
                next_time: None,
                skip: 0,
                errors: 0,
                discontinuity: false,
            }),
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

/// The float PCM type of `rate` and `channels`.
fn output_type(rate: u32, channels: usize) -> Result<IMFMediaType> {
    // SAFETY: a new media type, its attributes set.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float)?;
        t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate)?;
        t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels as u32)?;
        t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 32)?;
        t.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4 * channels as u32)?;
        t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 4 * channels as u32 * rate)?;
        t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        if let Some(&mask) = CHANNEL_MASKS.get(channels.wrapping_sub(1)) {
            t.SetUINT32(&MF_MT_AUDIO_CHANNEL_MASK, mask)?;
        }
        Ok(t)
    }
}

/// A media sample of `pcm`'s samples.
fn sample_of(pcm: &Pcm, discontinuity: bool) -> Result<IMFSample> {
    let bytes = std::mem::size_of_val(pcm.samples.as_slice());
    let frames = pcm.samples.len() / pcm.channels.max(1);
    // SAFETY: a new buffer of Media Foundation's, written while locked; a new sample holding it.
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes.max(1) as u32)?;
        let mut p: *mut u8 = std::ptr::null_mut();
        buffer.Lock(&mut p, None, None)?;
        std::ptr::copy_nonoverlapping(pcm.samples.as_ptr() as *const u8, p, bytes);
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes as u32)?;
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(pcm.time)?;
        sample.SetSampleDuration(frames as i64 * 10_000_000 / i64::from(pcm.rate.max(1)))?;
        if discontinuity {
            sample.SetUINT32(&MFSampleExtension_Discontinuity, 1)?;
        }
        Ok(sample)
    }
}

impl IMFTransform_Impl for SoundTransform_Impl {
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
        Err(E_NOTIMPL.into())
    }

    fn GetInputStreamInfo(&self, id: u32, info: *mut MFT_INPUT_STREAM_INFO) -> Result<()> {
        stream(id)?;
        if !info.is_null() {
            // SAFETY: the caller's out pointer.
            unsafe {
                *info = MFT_INPUT_STREAM_INFO {
                    dwFlags: (MFT_INPUT_STREAM_WHOLE_SAMPLES.0 | MFT_INPUT_STREAM_SINGLE_SAMPLE_PER_BUFFER.0) as u32,
                    ..Default::default()
                }
            };
        }
        Ok(())
    }

    fn GetOutputStreamInfo(&self, id: u32) -> Result<MFT_OUTPUT_STREAM_INFO> {
        stream(id)?;
        // Samples of its own, as long as each packet's.
        Ok(MFT_OUTPUT_STREAM_INFO {
            dwFlags: (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0 | MFT_OUTPUT_STREAM_WHOLE_SAMPLES.0) as u32,
            cbSize: 0,
            cbAlignment: 0,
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
        // SAFETY: a new media type, its two GUIDs set.
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
            t.SetGUID(&MF_MT_SUBTYPE, &self.subtype)?;
            Ok(t)
        }
    }

    fn GetOutputAvailableType(&self, id: u32, index: u32) -> Result<IMFMediaType> {
        stream(id)?;
        let s = self.state();
        let Some((rate, channels)) = s.format else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        if index > 0 {
            return Err(MF_E_NO_MORE_TYPES.into());
        }
        output_type(rate, channels)
    }

    fn SetInputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        let test = flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0;
        let Some(t) = t.as_ref() else {
            if !test {
                (s.input, s.decoder, s.format, s.output) = (None, None, None, None);
            }
            return Ok(());
        };
        // SAFETY: getters of a live media type; its blob copied out.
        let (ours, rate, channels, bits, user) = unsafe {
            let ours = t.GetGUID(&MF_MT_MAJOR_TYPE).is_ok_and(|g| g == MFMediaType_Audio)
                && t.GetGUID(&MF_MT_SUBTYPE).is_ok_and(|g| g == self.subtype);
            let rate = t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).unwrap_or(0);
            let channels = t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap_or(0) as usize;
            let bits = t.GetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE).unwrap_or(0);
            let mut user = Vec::new();
            if let Ok(n) = t.GetBlobSize(&MF_MT_USER_DATA) {
                user = vec![0; n as usize];
                if t.GetBlob(&MF_MT_USER_DATA, &mut user, None).is_err() {
                    user.clear();
                }
            }
            (ours, rate, channels, bits, user)
        };
        if !ours {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        // (the session's own mode decides; a type of no session's is taken, as the registration says)
        let link = SessionLink::of_type(t);
        if let Some(l) = &link
            && !l.mode.uses_ours(system_decoder(self.subtype), self.codec.decodes())
        {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        // (Windows' FLAC source keeps none of the stream's metadata and hands over the file's bytes unframed — its
        // metadata blocks first, then frames cut at no frame's edge —: its STREAMINFO made of the type's rate,
        // channels and bits per sample, a decoder that finds the frames in the bytes. Containers with FLAC in them
        // give its metadata as user data, a frame a sample.)
        let unframed = self.codec == SoundCodec::Flac && user.is_empty();
        let config = decoder_config(self.codec, &[&user], rate, channels)
            .or_else(|| unframed.then(|| flac_config(rate, channels, bits)).flatten());
        let Some(config) = config else {
            super::player::media_log(|| {
                format!(
                    "KompozR's {} decoder refuses a type: no configuration in its {} bytes of user data ({rate} Hz, \
                     {channels} channels)",
                    self.codec.mime(),
                    user.len()
                )
            });
            return Err(MF_E_INVALIDMEDIATYPE.into());
        };
        // (MPEG audio's samples may hold many frames — Windows' MP3 source gives about a second of them a sample —,
        // and a frame's Layer III data reaches into those before it: each sample's frames decoded in turn)
        let made = if unframed || matches!(self.codec, SoundCodec::Mpeg { .. }) {
            SoundDecoder::stream(self.codec, &config, rate, channels)
        } else {
            SoundDecoder::new(self.codec, &config, rate, channels)
        };
        let decoder = made.map_err(|why| {
            kompoz_platform_sys::system::log(&format!("kompoz: media: {}'s decoder: {why}", self.codec.mime()));
            Error::from(MF_E_INVALIDMEDIATYPE)
        })?;
        if test {
            return Ok(());
        }
        // (MPEG audio says its rate and channels at its first frame: the type's until then)
        let rate = if decoder.sample_rate() > 0 { decoder.sample_rate() } else { rate.max(1) };
        s.format = Some((rate, decoder.channels().max(1)));
        s.skip = if self.codec == SoundCodec::Opus && config.len() >= 12 {
            u16::from_le_bytes([config[10], config[11]]) as usize
        } else {
            0
        };
        s.input = Some(t.clone());
        s.decoder = Some(decoder);
        s.pending.clear();
        s.next_time = None;
        if let Some(link) = &link {
            link.taken.fetch_add(1, Ordering::Relaxed);
        }
        OPENED.fetch_add(1, Ordering::Relaxed);
        super::player::media_log(|| {
            format!(
                "KompozR's {} decoder takes a stream ({rate} Hz, session mode {:?})",
                self.codec.mime(),
                link.as_ref().map(|l| l.mode)
            )
        });
        Ok(())
    }

    fn SetOutputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        let Some(t) = t.as_ref() else {
            if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 == 0 {
                s.output = None;
            }
            return Ok(());
        };
        let Some((rate, channels)) = s.format else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        // SAFETY: getters of a live media type.
        let fits = unsafe {
            t.GetGUID(&MF_MT_SUBTYPE).is_ok_and(|g| g == MFAudioFormat_Float)
                && t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).is_ok_and(|r| r == rate)
                && t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).is_ok_and(|c| c as usize == channels)
        };
        if !fits {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 == 0 {
            s.output = Some(t.clone());
        }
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
        Ok(if self.state().pending.is_empty() { MFT_INPUT_STATUS_ACCEPT_DATA.0 as u32 } else { 0 })
    }

    fn GetOutputStatus(&self) -> Result<u32> {
        Ok(if self.state().pending.is_empty() { 0 } else { MFT_OUTPUT_STATUS_SAMPLE_READY.0 as u32 })
    }

    fn SetOutputBounds(&self, _: i64, _: i64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessMessage(&self, message: MFT_MESSAGE_TYPE, _: usize) -> Result<()> {
        let mut s = self.state();
        if message == MFT_MESSAGE_COMMAND_FLUSH {
            // A seek: what was taken in belongs to the media left behind.
            s.pending.clear();
            s.next_time = None;
            if let Some(d) = &mut s.decoder {
                d.reset();
            }
            s.discontinuity = true;
        }
        Ok(())
    }

    fn ProcessInput(&self, id: u32, sample: Ref<IMFSample>, _: u32) -> Result<()> {
        stream(id)?;
        let sample = sample.as_ref().ok_or_else(|| Error::from(E_POINTER))?;
        let mut s = self.state();
        if s.decoder.is_none() {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        if !s.pending.is_empty() {
            return Err(MF_E_NOTACCEPTING.into());
        }
        let mut out = Vec::new();
        // SAFETY: the sample's time and flags read; its one buffer (made contiguous) read while locked.
        let (time, decoded) = unsafe {
            // (a stream's bytes — an unframed FLAC — decode into frames that began in samples before this one: their
            // time goes on from the last, the samples' own after a flush only)
            let bytes = s.decoder.as_ref().is_some_and(SoundDecoder::takes_bytes);
            let own = sample.GetSampleTime().ok();
            let time = if bytes { s.next_time.or(own) } else { own.or(s.next_time) }.unwrap_or(0);
            if sample.GetUINT32(&MFSampleExtension_Discontinuity).is_ok_and(|v| v != 0) {
                s.discontinuity = true;
            }
            let buffer = sample.ConvertToContiguousBuffer()?;
            let mut p: *mut u8 = std::ptr::null_mut();
            let mut length = 0u32;
            buffer.Lock(&mut p, None, Some(&mut length))?;
            let data = if p.is_null() { &[][..] } else { std::slice::from_raw_parts(p, length as usize) };
            let decoder = s.decoder.as_mut().ok_or_else(|| Error::from(MF_E_TRANSFORM_TYPE_NOT_SET))?;
            let decoded = decoder.decode(data, &mut out);
            let _ = buffer.Unlock();
            (time, decoded)
        };
        let frames = match decoded {
            Ok(n) => {
                s.errors = 0;
                n
            }
            Err(why) => {
                s.errors += 1;
                kompoz_platform_sys::system::log(&format!("kompoz: media: {}: {why}", self.codec.mime()));
                if s.errors >= MAX_ERRORS {
                    return Err(MF_E_INVALID_STREAM_DATA.into());
                }
                0
            }
        };
        let Some(decoder) = s.decoder.as_ref() else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        let (rate, channels) = (decoder.sample_rate().max(1), decoder.channels().max(1));
        let skip = s.skip.min(frames);
        s.skip -= skip;
        let unit = |n: usize| n as i64 * 10_000_000 / i64::from(rate);
        let time = time + unit(skip);
        s.next_time = Some(time + unit(frames - skip));
        if frames > skip {
            out.drain(..skip * channels);
            out.truncate((frames - skip) * channels);
            s.pending.push_back(Pcm { time, samples: out, rate, channels });
        }
        Ok(())
    }

    fn ProcessOutput(&self, _: u32, count: u32, buffers: *mut MFT_OUTPUT_DATA_BUFFER, status: *mut u32) -> Result<()> {
        if count != 1 || buffers.is_null() {
            return Err(E_INVALIDARG.into());
        }
        if !status.is_null() {
            // SAFETY: the caller's out pointer.
            unsafe { *status = 0 };
        }
        // SAFETY: the caller's one output buffer.
        let out = unsafe { &mut *buffers };
        out.dwStatus = 0;
        let mut s = self.state();
        let Some(front) = s.pending.front() else { return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into()) };
        let format = (front.rate, front.channels);
        if s.format != Some(format) {
            // The samples are no longer what the output type says: the client asks for the types again.
            s.format = Some(format);
            s.output = None;
            out.dwStatus = MFT_OUTPUT_DATA_BUFFER_FORMAT_CHANGE.0 as u32;
            return Err(MF_E_TRANSFORM_STREAM_CHANGE.into());
        }
        if s.output.is_none() {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        let Some(pcm) = s.pending.pop_front() else { return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into()) };
        let discontinuity = std::mem::take(&mut s.discontinuity);
        let sample = sample_of(&pcm, discontinuity)?;
        out.pSample = std::mem::ManuallyDrop::new(Some(sample));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_media_engine::software_video::demux::VideoDemuxer;
    use kompoz_media_engine::software_video::{CodedSource, SourceNext};

    /// A second of a 440 Hz tone in `name`: from `KOMPOZ_TEST_SOUND_DIR` (made on the host, for wine), else made by
    /// the local FFmpeg (none: neither).
    fn made(name: &str, args: &[&str]) -> Option<std::path::PathBuf> {
        if let Some(dir) = std::env::var_os("KOMPOZ_TEST_SOUND_DIR") {
            let path = std::path::PathBuf::from(dir).join(name);
            return path.is_file().then_some(path);
        }
        let dir = std::env::temp_dir().join("kompoz-mf-sound");
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(name);
        if !path.is_file() {
            let ok = std::process::Command::new("ffmpeg")
                .args(["-v", "error", "-y", "-f", "lavfi", "-i", "sine=f=440:d=1:r=48000"])
                .args(args)
                .arg(&path)
                .status()
                .is_ok_and(|s| s.success());
            if !ok {
                return None;
            }
        }
        Some(path)
    }

    /// Each sound packet of a file and what its type would keep (the demuxer's configuration as `MF_MT_USER_DATA`).
    fn packets(path: &std::path::Path) -> Option<(Vec<u8>, u32, usize, Vec<Vec<u8>>)> {
        let probe = VideoDemuxer::open_file(path)?;
        let stream = probe.info().sound.first()?.clone();
        let mut source = VideoDemuxer::open_sound(Box::new(std::fs::File::open(path).ok()?), stream.id)?;
        let mut packets = Vec::new();
        while let SourceNext::Frame(f) = source.next() {
            packets.push(f.data);
        }
        Some((stream.config, stream.rate, stream.channels, packets))
    }

    /// The transform made by its factory, its input type set as a source would.
    fn transform(subtype: GUID, user: &[u8], rate: u32, channels: usize) -> IMFTransform {
        // SAFETY: Media Foundation started; our factory's object; a new media type set.
        unsafe {
            let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
            let codec = SUBTYPES.iter().find(|(s, _)| *s == subtype).expect("ours").1;
            let factory: IClassFactory = DecoderFactory { subtype, codec }.into();
            let t: IMFTransform = factory.CreateInstance(None).expect("a transform");
            let input = MFCreateMediaType().unwrap();
            input.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).unwrap();
            input.SetGUID(&MF_MT_SUBTYPE, &subtype).unwrap();
            input.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, rate).unwrap();
            input.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, channels as u32).unwrap();
            if !user.is_empty() {
                input.SetBlob(&MF_MT_USER_DATA, user).unwrap();
            }
            t.SetInputType(0, &input, 0).expect("the input type");
            let output = t.GetOutputAvailableType(0, 0).expect("an output type");
            t.SetOutputType(0, &output, 0).expect("the output type");
            t
        }
    }

    /// Every packet through the transform as a topology drives it: the samples out, interleaved, and their times.
    fn decode_all(t: &IMFTransform, packets: &[Vec<u8>], rate: u32) -> (Vec<f32>, Vec<i64>) {
        let (mut samples, mut times) = (Vec::new(), Vec::new());
        let mut time = 0i64;
        for p in packets {
            // SAFETY: new samples and buffers of Media Foundation's; the transform's output samples read.
            unsafe {
                let buffer = MFCreateMemoryBuffer(p.len().max(1) as u32).unwrap();
                let mut d: *mut u8 = std::ptr::null_mut();
                buffer.Lock(&mut d, None, None).unwrap();
                std::ptr::copy_nonoverlapping(p.as_ptr(), d, p.len());
                buffer.Unlock().unwrap();
                buffer.SetCurrentLength(p.len() as u32).unwrap();
                let sample = MFCreateSample().unwrap();
                sample.AddBuffer(&buffer).unwrap();
                sample.SetSampleTime(time).unwrap();
                t.ProcessInput(0, &sample, 0).expect("input taken");
                loop {
                    let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
                    let mut status = 0;
                    match t.ProcessOutput(0, &mut out, &mut status) {
                        Ok(()) => {
                            let s = std::mem::ManuallyDrop::take(&mut out[0].pSample).expect("a sample");
                            times.push(s.GetSampleTime().unwrap());
                            let b = s.ConvertToContiguousBuffer().unwrap();
                            let (mut q, mut n) = (std::ptr::null_mut(), 0u32);
                            b.Lock(&mut q, None, Some(&mut n)).unwrap();
                            let f = std::slice::from_raw_parts(q as *const f32, n as usize / 4);
                            samples.extend_from_slice(f);
                            b.Unlock().unwrap();
                        }
                        Err(e) if e.code() == MF_E_TRANSFORM_NEED_MORE_INPUT => break,
                        Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                            let output = t.GetOutputAvailableType(0, 0).unwrap();
                            t.SetOutputType(0, &output, 0).unwrap();
                        }
                        Err(e) => panic!("output: {e}"),
                    }
                }
            }
            time += 200_000;
            let _ = rate;
        }
        (samples, times)
    }

    /// Opus, Vorbis, FLAC and MP3 through the transform as a topology drives it: the samples KompozR's decoder gives
    /// (Opus's pre-skip dropped), at the stream's rate and channels.
    #[test]
    fn the_transform_decodes_as_a_topology_drives_it() {
        let cases: [(&str, &[&str], GUID); 4] = [
            ("a.opus", &["-c:a", "libopus"], MFAudioFormat_Opus),
            ("a.ogg", &["-c:a", "libvorbis"], MFAudioFormat_Vorbis),
            ("a.flac", &["-c:a", "flac"], MFAudioFormat_FLAC),
            ("a.mp3", &["-c:a", "libmp3lame"], MFAudioFormat_MP3),
        ];
        for (name, args, subtype) in cases {
            let Some(path) = made(name, args) else {
                println!("{name}: no FFmpeg or encoder: left out");
                continue;
            };
            let (config, rate, channels, packets) = packets(&path).expect("its sound packets");
            let codec = SUBTYPES.iter().find(|(s, _)| *s == subtype).unwrap().1;
            let mut reference = SoundDecoder::new(codec, &config, rate, channels).expect("a decoder");
            let mut want = Vec::new();
            for p in &packets {
                reference.decode(p, &mut want).expect("decoded");
            }
            let t = transform(subtype, &config, rate, channels);
            let (got, times) = decode_all(&t, &packets, rate);
            let skip =
                if codec == SoundCodec::Opus { u16::from_le_bytes([config[10], config[11]]) as usize } else { 0 };
            let ch = reference.channels();
            assert_eq!(got.len(), want.len() - skip * ch, "{name}: the samples' count");
            assert!(got.len() >= 40_000 * ch, "{name}: a second of sound ({} samples)", got.len());
            assert!(got.iter().zip(&want[skip * ch..]).all(|(a, b)| a == b), "{name}: the samples");
            assert!(times.windows(2).all(|w| w[0] < w[1]), "{name}: the times ascend");
            if codec == SoundCodec::Opus {
                assert_eq!(times[0], skip as i64 * 10_000_000 / 48_000, "{name}: the times moved on by the pre-skip");
            }
            // SAFETY: the output type the transform set.
            let out = unsafe { t.GetOutputCurrentType(0).unwrap() };
            // SAFETY: getters of a live media type.
            unsafe {
                assert_eq!(out.GetGUID(&MF_MT_SUBTYPE).unwrap(), MFAudioFormat_Float, "{name}");
                assert_eq!(out.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).unwrap() as usize, ch, "{name}");
            }
        }
    }

    #[test]
    fn the_mode_registers_the_codecs() {
        // SAFETY: Media Foundation started.
        unsafe {
            let _ = MFStartup(MF_VERSION, MFSTARTUP_FULL);
        }
        let prefer = SoundRegistration::new(ExtensionRendererMode::PREFER);
        assert!(SUBTYPES.iter().all(|(s, c)| !c.decodes() || prefer.has(*s)));
        let off = SoundRegistration::new(ExtensionRendererMode::OFF);
        assert!(SUBTYPES.iter().all(|(s, _)| !off.has(*s)));
        // (ON: only what Windows lacks)
        let on = SoundRegistration::new(ExtensionRendererMode::ON);
        assert!(SUBTYPES.iter().all(|(s, _)| on.has(*s) == !system_decoder(*s)));
    }
}
