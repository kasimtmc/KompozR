//! (stage 18) KompozR's own video decoders inside Media Foundation: a decoder transform of ours (an `IMFTransform`,
//! synchronous, software) for AV1, VP9 and VP8 (`MFVideoFormat_AV1`, `_VP90`, `_VP80`) running kompoz-media-engine's
//! [`SoftwareVideoDecoder`], registered in the process (`MFTRegisterLocal`, `MFT_CATEGORY_VIDEO_DECODER`) so that
//! the media engine's pipeline and the thumbnails' source reader pick it like any decoder Windows has.
//!
//! Which codecs it is registered for follows the players' [`ExtensionRendererMode`]: `ON` (the default) those
//! Windows has no decoder of (`MFTEnumEx` finds none: no AV1 Video Extension, no VP9 Video Extensions from the
//! Store, no GPU decoding them), `PREFER` all three (ours first: `MFTEnumEx` lists the MFTs registered in the process
//! before every other — hardware, Store and system ones — and the media engine's topology tries them in that order),
//! `OFF` none. A registration is the process's, not a player's (Media Foundation has nothing narrower): each engine
//! holds one ([`Registration`]) and a codec is registered while any engine alive wants ours for it — two players
//! with different modes at once get what the more permissive one asks for.
//!
//! What it gives (see [`media_decoder_pack`](super::media_decoder_pack)): NV12, P010 or P016 for 4:2:0 at 8, 10 or
//! 12 bits (and luma alone), YUY2 / Y210 / Y216 for 4:2:2 and AYUV / Y416 for 4:4:4 and 4:4:0 (each with the 4:2:0
//! one of its depth after it), RGB32 / A2R10G10B10 for G, B, R planes; the colours as the output type's attributes
//! (primaries, transfer, matrix, range, chroma siting, HDR10's static metadata). Its output type is first a guess
//! from the input's; the first frame decoded (and any whose layout, size or colours change) is announced with
//! `MF_E_TRANSFORM_STREAM_CHANGE`, as Windows' own decoders do. Each frame is copied into a buffer of Media
//! Foundation's and the decoder's pooled frame given back at once.
//!
//! Times: the input samples' (100 ns units) go through the decoder unchanged (it carries them, opaque, to the
//! frames it gives), their durations remembered by time. Flushes (seeks) reset the decoder, drains give what it
//! holds back (AV1 decodes a few frames ahead on its threads).
//!
//! An FFI module: what Media Foundation passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::media_decoder_pack::{self as pack, OutFormat, Planes};
use ::windows::Win32::Foundation::{CLASS_E_NOAGGREGATION, E_INVALIDARG, E_NOTIMPL, E_POINTER, SIZE};
use ::windows::Win32::Media::MediaFoundation::*;
use ::windows::Win32::System::Com::{CoTaskMemFree, IClassFactory, IClassFactory_Impl};
use ::windows_core::{BOOL, Error, GUID, IUnknown, Interface, Ref, Result, implement, w};
use kompoz_media_engine::software_video::{DecodedFrame, SoftwareVideoDecoder, StreamHints, VideoCodec};
use kompoz_media_engine::{ColorRange, ExtensionRendererMode, VideoBuffer, VideoColor, VideoPixelFormat, YCbCrMatrix};
use std::collections::VecDeque;
use std::sync::{Mutex, MutexGuard, OnceLock};

/// The codecs the transform decodes, in the order of [`codec_index`].
const CODECS: [VideoCodec; 3] = [VideoCodec::Av1, VideoCodec::Vp9, VideoCodec::Vp8];

fn codec_index(codec: VideoCodec) -> Option<usize> {
    CODECS.iter().position(|&c| c == codec)
}

/// A codec's Media Foundation subtype.
fn subtype(codec: VideoCodec) -> GUID {
    match codec {
        VideoCodec::Av1 => MFVideoFormat_AV1,
        VideoCodec::Vp9 => MFVideoFormat_VP90,
        _ => MFVideoFormat_VP80,
    }
}

/// An output format's Media Foundation subtype.
fn out_subtype(format: OutFormat) -> GUID {
    match format {
        OutFormat::Nv12 => MFVideoFormat_NV12,
        OutFormat::P010 => MFVideoFormat_P010,
        OutFormat::P016 => MFVideoFormat_P016,
        OutFormat::Yuy2 => MFVideoFormat_YUY2,
        OutFormat::Y210 => MFVideoFormat_Y210,
        OutFormat::Y216 => MFVideoFormat_Y216,
        OutFormat::Ayuv => MFVideoFormat_AYUV,
        OutFormat::Y416 => MFVideoFormat_Y416,
        OutFormat::Rgb32 => MFVideoFormat_RGB32,
        OutFormat::A2r10g10b10 => MFVideoFormat_A2R10G10B10,
    }
}

const OUT_FORMATS: [OutFormat; 10] = [
    OutFormat::Nv12,
    OutFormat::P010,
    OutFormat::P016,
    OutFormat::Yuy2,
    OutFormat::Y210,
    OutFormat::Y216,
    OutFormat::Ayuv,
    OutFormat::Y416,
    OutFormat::Rgb32,
    OutFormat::A2r10g10b10,
];

// ---- Windows' own decoders ----

/// Whether Windows has a decoder of `codec` of its own (a system, Store or hardware MFT; ours, registered in the
/// process, not counted), asked once per process.
pub(super) fn system_decoder(codec: VideoCodec) -> bool {
    static FOUND: OnceLock<[bool; 3]> = OnceLock::new();
    let found = FOUND.get_or_init(|| CODECS.map(enumerate_system_decoders));
    codec_index(codec).is_some_and(|i| found[i])
}

fn enumerate_system_decoders(codec: VideoCodec) -> bool {
    let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: subtype(codec) };
    let flags = MFT_ENUM_FLAG(
        MFT_ENUM_FLAG_SYNCMFT.0 | MFT_ENUM_FLAG_ASYNCMFT.0 | MFT_ENUM_FLAG_HARDWARE.0 | MFT_ENUM_FLAG_SORTANDFILTER.0,
    );
    let mut list: *mut Option<IMFActivate> = std::ptr::null_mut();
    let mut count = 0u32;
    // SAFETY: the enumeration's array (CoTaskMemAlloc'd, `count` activation objects) read, each released, the array
    // freed.
    unsafe {
        if MFTEnumEx(MFT_CATEGORY_VIDEO_DECODER, flags, Some(&input), None, &mut list, &mut count).is_err() {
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

// ---- Registration ----

struct Registry {
    /// Each codec's factory while it is registered.
    factories: [Option<IClassFactory>; 3],
    /// How many engines want ours for each codec.
    users: [usize; 3],
}

// SAFETY: the factories are our own free-threaded objects; the registry is only touched under its lock.
unsafe impl Send for Registry {}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry { factories: [None, None, None], users: [0; 3] });

fn registry() -> MutexGuard<'static, Registry> {
    REGISTRY.lock().unwrap_or_else(|e| e.into_inner())
}

/// An engine's want of KompozR's decoders: its codecs registered while it lives (module docs).
pub(super) struct Registration {
    codecs: Vec<VideoCodec>,
}

impl Registration {
    /// Registers what `mode` asks for (Media Foundation started).
    pub(super) fn new(mode: ExtensionRendererMode) -> Registration {
        let codecs = pack::registered_codecs(mode, system_decoder);
        let mut r = registry();
        for &codec in &codecs {
            let Some(i) = codec_index(codec) else { continue };
            r.users[i] += 1;
            if r.factories[i].is_none() {
                let factory: IClassFactory = DecoderFactory { codec }.into();
                let input = [MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: subtype(codec) }];
                let outputs = OUT_FORMATS
                    .map(|f| MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: out_subtype(f) });
                // SAFETY: our factory and the type arrays, read during the call.
                let registered = unsafe {
                    MFTRegisterLocal(
                        &factory,
                        &MFT_CATEGORY_VIDEO_DECODER,
                        w!("KompozR video decoder"),
                        MFT_ENUM_FLAG_SYNCMFT.0 as u32,
                        Some(&input),
                        Some(&outputs),
                    )
                };
                match registered {
                    Ok(()) => r.factories[i] = Some(factory),
                    Err(e) => crate::system::log(&format!("kompoz: media: {codec:?}'s decoder isn't registered ({e})")),
                }
            }
        }
        Registration { codecs }
    }

    /// Whether this registration has ours decode `codec`.
    #[cfg(test)]
    fn has(&self, codec: VideoCodec) -> bool {
        self.codecs.contains(&codec)
    }
}

impl Drop for Registration {
    fn drop(&mut self) {
        let mut r = registry();
        for &codec in &self.codecs {
            let Some(i) = codec_index(codec) else { continue };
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

/// Whether a picture of `mime` (a track's codec) plays under `mode`: by Windows' decoder or by ours; true for codecs
/// that aren't ours to say (Windows' own: H.264, HEVC…).
pub(super) fn plays_video(mode: ExtensionRendererMode, mime: &str) -> bool {
    match VideoCodec::of_mime(mime).filter(|c| codec_index(*c).is_some()) {
        Some(codec) => system_decoder(codec) || mode.uses_ours(false, codec.decodes()),
        None => true,
    }
}

#[implement(IClassFactory)]
struct DecoderFactory {
    codec: VideoCodec,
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
        let transform = SoftwareDecoder::transform(self.codec);
        // SAFETY: the caller's interface id and out pointer, filled with a new reference.
        unsafe { transform.query(riid, object).ok() }
    }

    fn LockServer(&self, _: BOOL) -> Result<()> {
        Ok(())
    }
}

// ---- The transform ----

/// What the frames given are: their layout, size (visible) and colours; what the output type says.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Shape {
    format: VideoPixelFormat,
    rgb: bool,
    width: u32,
    height: u32,
    color: VideoColor,
}

impl Shape {
    fn of(frame: &DecodedFrame) -> Shape {
        let f = &frame.frame;
        Shape {
            format: f.format,
            rgb: f.color.matrix == YCbCrMatrix::Identity && !f.format.is_monochrome(),
            width: f.visible.2.max(1) as u32,
            height: f.visible.3.max(1) as u32,
            color: f.color,
        }
    }

    fn formats(&self) -> Vec<OutFormat> {
        pack::out_formats(self.format, self.rgb)
    }
}

struct State {
    input: Option<IMFMediaType>,
    output: Option<IMFMediaType>,
    /// The format the output type set is.
    out_format: Option<OutFormat>,
    decoder: Option<SoftwareVideoDecoder>,
    /// The frames decoded and not yet handed out.
    frames: VecDeque<DecodedFrame>,
    /// What the output type is for (before the first frame: a guess from the input type).
    shape: Option<Shape>,
    /// The input samples' durations by time (the last few).
    durations: VecDeque<(i64, i64)>,
    /// The next sample handed out follows a flush or a discontinuity.
    discontinuity: bool,
    attributes: Option<IMFAttributes>,
}

/// The transform (made by its factory).
#[implement(IMFTransform)]
struct SoftwareDecoder {
    codec: VideoCodec,
    state: Mutex<State>,
}

// SAFETY: the media types, attributes and samples held are Media Foundation's free-threaded objects; everything is
// behind the lock.
unsafe impl Send for SoftwareDecoder {}
// SAFETY: as above.
unsafe impl Sync for SoftwareDecoder {}

impl SoftwareDecoder {
    fn transform(codec: VideoCodec) -> IMFTransform {
        SoftwareDecoder {
            codec,
            state: Mutex::new(State {
                input: None,
                output: None,
                out_format: None,
                decoder: None,
                frames: VecDeque::new(),
                shape: None,
                durations: VecDeque::new(),
                discontinuity: false,
                attributes: None,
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

fn pair(v: u64) -> (u32, u32) {
    ((v >> 32) as u32, v as u32)
}

/// What a compressed stream's type says of its picture: its size and the container's colours.
fn input_facts(t: &IMFMediaType) -> ((u32, u32), StreamHints) {
    // SAFETY: getters of a live media type.
    unsafe {
        let size = t.GetUINT64(&MF_MT_FRAME_SIZE).map(pair).unwrap_or((0, 0));
        let get = |key: &GUID| t.GetUINT32(key).unwrap_or(0);
        let hints = StreamHints {
            h273: pack::h273_of_mf(get(&MF_MT_VIDEO_PRIMARIES), get(&MF_MT_TRANSFER_FUNCTION), get(&MF_MT_YUV_MATRIX)),
            ..StreamHints::default()
        };
        (size, hints)
    }
}

/// The configuration the container keeps for the stream (AV1's `av1C`, in MF_MT_MPEG_SEQUENCE_HEADER), if any.
fn config_of(t: &IMFMediaType) -> Vec<u8> {
    // SAFETY: a blob of a live media type, copied out.
    unsafe {
        let Ok(n) = t.GetBlobSize(&MF_MT_MPEG_SEQUENCE_HEADER) else { return Vec::new() };
        let mut data = vec![0; n as usize];
        if t.GetBlob(&MF_MT_MPEG_SEQUENCE_HEADER, &mut data, None).is_err() {
            return Vec::new();
        }
        data
    }
}

/// The output type of `format` for frames of `shape`, the input type's frame rate, pixel aspect ratio and rotation
/// carried over.
fn output_type(shape: &Shape, format: OutFormat, input: Option<&IMFMediaType>) -> Result<IMFMediaType> {
    let (w, h) = format.frame_size(shape.width, shape.height);
    let bits = shape.format.code_scale().0;
    let color = pack::mf_color(&shape.color, format, bits);
    // SAFETY: a new media type, its attributes set; the input type's read.
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &out_subtype(format))?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, (u64::from(w) << 32) | u64::from(h))?;
        t.SetUINT32(&MF_MT_DEFAULT_STRIDE, format.stride(w))?;
        t.SetUINT32(&MF_MT_SAMPLE_SIZE, format.image_bytes(w, h) as u32)?;
        t.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        if (w, h) != (shape.width, shape.height) {
            let area = MFVideoArea {
                OffsetX: MFOffset::default(),
                OffsetY: MFOffset::default(),
                Area: SIZE { cx: shape.width as i32, cy: shape.height as i32 },
            };
            let bytes = std::slice::from_raw_parts((&raw const area).cast::<u8>(), size_of::<MFVideoArea>());
            t.SetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes)?;
            t.SetBlob(&MF_MT_GEOMETRIC_APERTURE, bytes)?;
        }
        let mut par = false;
        if let Some(input) = input {
            for key in [&MF_MT_FRAME_RATE, &MF_MT_PIXEL_ASPECT_RATIO] {
                if let Ok(v) = input.GetUINT64(key) {
                    t.SetUINT64(key, v)?;
                    par |= *key == MF_MT_PIXEL_ASPECT_RATIO;
                }
            }
            if let Ok(v) = input.GetUINT32(&MF_MT_VIDEO_ROTATION) {
                t.SetUINT32(&MF_MT_VIDEO_ROTATION, v)?;
            }
        }
        if !par {
            t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        }
        t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, color.primaries)?;
        t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, color.transfer)?;
        if let Some(m) = color.matrix {
            t.SetUINT32(&MF_MT_YUV_MATRIX, m)?;
        }
        t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, color.range)?;
        t.SetUINT32(&MF_MT_VIDEO_CHROMA_SITING, color.siting)?;
        if let Some(c) = color.custom_primaries {
            let custom = MT_CUSTOM_VIDEO_PRIMARIES {
                fRx: c[0],
                fRy: c[1],
                fGx: c[2],
                fGy: c[3],
                fBx: c[4],
                fBy: c[5],
                fWx: c[6],
                fWy: c[7],
            };
            let bytes =
                std::slice::from_raw_parts((&raw const custom).cast::<u8>(), size_of::<MT_CUSTOM_VIDEO_PRIMARIES>());
            t.SetBlob(&MF_MT_CUSTOM_VIDEO_PRIMARIES, bytes)?;
        }
        if let Some((cll, fall)) = color.content_light {
            t.SetUINT32(&MF_MT_MAX_LUMINANCE_LEVEL, cll)?;
            t.SetUINT32(&MF_MT_MAX_FRAME_AVERAGE_LUMINANCE_LEVEL, fall)?;
        }
        if let Some((max, min)) = color.mastering {
            t.SetUINT32(&MF_MT_MAX_MASTERING_LUMINANCE, max)?;
            t.SetUINT32(&MF_MT_MIN_MASTERING_LUMINANCE, min)?;
        }
        Ok(t)
    }
}

/// `frame` packed as `format` in a new sample of Media Foundation's (the frame then dropped: its pooled buffer given
/// back to the decoder).
fn sample_of(frame: DecodedFrame, format: OutFormat, duration: Option<i64>, discontinuity: bool) -> Result<IMFSample> {
    let f = &frame.frame;
    let VideoBuffer::Planes { data, planes } = &f.buffer else { return Err(MF_E_INVALID_STREAM_DATA.into()) };
    let layout = |i: usize| planes.get(i).map_or((0, 0), |p| (p.offset, p.stride));
    let (x, y, w, h) = f.visible;
    let src = Planes {
        data: (**data).as_ref(),
        planes: [layout(0), layout(1), layout(2)],
        format: f.format,
        visible: (x.max(0) as u32, y.max(0) as u32, w.max(1) as u32, h.max(1) as u32),
        limited: f.color.range == ColorRange::Limited,
    };
    let (fw, fh) = format.frame_size(src.visible.2, src.visible.3);
    let bytes = format.image_bytes(fw, fh);
    // SAFETY: a new buffer, written while locked (its `bytes`), in a new sample.
    unsafe {
        let buffer = MFCreateMemoryBuffer(bytes as u32)?;
        let mut p: *mut u8 = std::ptr::null_mut();
        let mut max = 0u32;
        buffer.Lock(&mut p, Some(&mut max), None)?;
        if p.is_null() || (max as usize) < bytes {
            let _ = buffer.Unlock();
            return Err(E_INVALIDARG.into());
        }
        pack::pack(&src, format, std::slice::from_raw_parts_mut(p, bytes));
        buffer.Unlock()?;
        buffer.SetCurrentLength(bytes as u32)?;
        let pts = frame.pts_us;
        drop(frame);
        let sample = MFCreateSample()?;
        sample.AddBuffer(&buffer)?;
        sample.SetSampleTime(pts)?;
        if let Some(d) = duration {
            sample.SetSampleDuration(d)?;
        }
        sample.SetUINT32(&MFSampleExtension_CleanPoint, 1)?;
        if discontinuity {
            sample.SetUINT32(&MFSampleExtension_Discontinuity, 1)?;
        }
        Ok(sample)
    }
}

impl IMFTransform_Impl for SoftwareDecoder_Impl {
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
        let s = self.state();
        let size = match (s.shape, s.out_format) {
            (Some(shape), Some(f)) => {
                let (w, h) = f.frame_size(shape.width, shape.height);
                f.image_bytes(w, h) as u32
            }
            _ => 0,
        };
        // Samples of its own, one whole frame each.
        Ok(MFT_OUTPUT_STREAM_INFO {
            dwFlags: (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0
                | MFT_OUTPUT_STREAM_WHOLE_SAMPLES.0
                | MFT_OUTPUT_STREAM_SINGLE_SAMPLE_PER_BUFFER.0
                | MFT_OUTPUT_STREAM_FIXED_SAMPLE_SIZE.0) as u32,
            cbSize: size,
            cbAlignment: 0,
        })
    }

    fn GetAttributes(&self) -> Result<IMFAttributes> {
        let mut s = self.state();
        if let Some(a) = &s.attributes {
            return Ok(a.clone());
        }
        // SAFETY: a new attribute store, its one attribute set.
        let attributes = unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.ok_or_else(|| Error::from(E_POINTER))?;
            // (its output type changes as the stream does: MF_E_TRANSFORM_STREAM_CHANGE)
            a.SetUINT32(&MFT_SUPPORT_DYNAMIC_FORMAT_CHANGE, 1)?;
            a
        };
        s.attributes = Some(attributes.clone());
        Ok(attributes)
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
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, &subtype(self.codec))?;
            Ok(t)
        }
    }

    fn GetOutputAvailableType(&self, id: u32, index: u32) -> Result<IMFMediaType> {
        stream(id)?;
        let s = self.state();
        let Some(shape) = s.shape else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        let Some(&format) = shape.formats().get(index as usize) else { return Err(MF_E_NO_MORE_TYPES.into()) };
        output_type(&shape, format, s.input.as_ref())
    }

    fn SetInputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        if !s.frames.is_empty() {
            return Err(MF_E_TRANSFORM_CANNOT_CHANGE_MEDIATYPE_WHILE_PROCESSING.into());
        }
        let Some(t) = t.as_ref() else {
            if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 == 0 {
                (s.input, s.decoder, s.shape, s.output, s.out_format) = (None, None, None, None, None);
            }
            return Ok(());
        };
        // SAFETY: getters of a live media type.
        let ours = unsafe {
            t.GetGUID(&MF_MT_MAJOR_TYPE).is_ok_and(|g| g == MFMediaType_Video)
                && t.GetGUID(&MF_MT_SUBTYPE).is_ok_and(|g| g == subtype(self.codec))
        };
        if !ours {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0 {
            return Ok(());
        }
        let ((w, h), hints) = input_facts(t);
        let decoder = SoftwareVideoDecoder::new(self.codec, &config_of(t), hints, 0).map_err(|why| {
            crate::system::log(&format!("kompoz: media: {:?}'s decoder: {why}", self.codec));
            Error::from(MF_E_INVALIDMEDIATYPE)
        })?;
        // (a guess until the first frame says: 8-bit 4:2:0, the container's colours)
        let color = hints
            .h273
            .map(|(p, tr, m)| VideoColor::from_h273(p, tr, m, false, h as i32))
            .unwrap_or_else(|| VideoColor::from_h273(2, 2, 2, false, h as i32));
        s.shape = Some(Shape { format: VideoPixelFormat::I420, rgb: false, width: w.max(2), height: h.max(2), color });
        s.input = Some(t.clone());
        s.decoder = Some(decoder);
        s.durations.clear();
        Ok(())
    }

    fn SetOutputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        let Some(t) = t.as_ref() else {
            if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 == 0 {
                (s.output, s.out_format) = (None, None);
            }
            return Ok(());
        };
        let Some(shape) = s.shape else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        // SAFETY: a getter of a live media type.
        let sub = unsafe { t.GetGUID(&MF_MT_SUBTYPE) }.map_err(|_| Error::from(MF_E_INVALIDMEDIATYPE))?;
        let Some(format) = shape.formats().into_iter().find(|f| out_subtype(*f) == sub) else {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        };
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0 {
            return Ok(());
        }
        s.output = Some(t.clone());
        s.out_format = Some(format);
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
        Ok(if self.state().frames.is_empty() { MFT_INPUT_STATUS_ACCEPT_DATA.0 as u32 } else { 0 })
    }

    fn GetOutputStatus(&self) -> Result<u32> {
        Ok(if self.state().frames.is_empty() { 0 } else { MFT_OUTPUT_STATUS_SAMPLE_READY.0 as u32 })
    }

    fn SetOutputBounds(&self, _: i64, _: i64) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessEvent(&self, _: u32, _: Ref<IMFMediaEvent>) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn ProcessMessage(&self, message: MFT_MESSAGE_TYPE, _: usize) -> Result<()> {
        let mut s = self.state();
        match message {
            // A seek: what was taken in belongs to the media left behind.
            MFT_MESSAGE_COMMAND_FLUSH => {
                s.frames.clear();
                s.durations.clear();
                if let Some(d) = &mut s.decoder {
                    d.reset();
                }
                s.discontinuity = true;
            }
            // The stream's end (or a format change ahead): what the decoder holds back, handed out next.
            MFT_MESSAGE_COMMAND_DRAIN => {
                let State { decoder, frames, .. } = &mut *s;
                if let Some(d) = decoder {
                    let mut out = Vec::new();
                    d.drain(&mut out);
                    frames.extend(out);
                }
            }
            // (software: no Direct3D device taken)
            MFT_MESSAGE_SET_D3D_MANAGER => return Err(E_NOTIMPL.into()),
            _ => {}
        }
        Ok(())
    }

    fn ProcessInput(&self, id: u32, sample: Ref<IMFSample>, _: u32) -> Result<()> {
        stream(id)?;
        let sample = sample.as_ref().ok_or_else(|| Error::from(E_POINTER))?;
        let mut s = self.state();
        if s.input.is_none() || s.decoder.is_none() {
            return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into());
        }
        if !s.frames.is_empty() {
            return Err(MF_E_NOTACCEPTING.into());
        }
        // SAFETY: the sample's times and flags read; its one buffer (made contiguous) read while locked.
        unsafe {
            let time = sample.GetSampleTime().unwrap_or(0);
            if let Ok(d) = sample.GetSampleDuration() {
                if s.durations.len() >= 32 {
                    s.durations.pop_front();
                }
                s.durations.push_back((time, d));
            }
            if sample.GetUINT32(&MFSampleExtension_Discontinuity).is_ok_and(|v| v != 0) {
                s.discontinuity = true;
            }
            let buffer = sample.ConvertToContiguousBuffer()?;
            let mut p: *mut u8 = std::ptr::null_mut();
            let mut length = 0u32;
            buffer.Lock(&mut p, None, Some(&mut length))?;
            let data = if p.is_null() { &[][..] } else { std::slice::from_raw_parts(p, length as usize) };
            let mut out = Vec::new();
            let State { decoder, frames, .. } = &mut *s;
            let Some(decoder) = decoder else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
            // (the time, in 100 ns units, carried through the decoder as it is)
            let decoded = decoder.decode(data, time, &mut out);
            let _ = buffer.Unlock();
            frames.extend(out);
            if let Err(why) = decoded {
                // (frames before the first key frame a seek lands near are refused, not a damaged stream)
                if decoder.decoded() > 0 {
                    crate::system::log(&format!("kompoz: media: {:?}: {why}", self.codec));
                    return Err(MF_E_INVALID_STREAM_DATA.into());
                }
            }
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
        let Some(front) = s.frames.front() else { return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into()) };
        let shape = Shape::of(front);
        if s.shape != Some(shape) {
            // The frames are no longer what the output type says: the client asks for the types again.
            s.shape = Some(shape);
            (s.output, s.out_format) = (None, None);
            out.dwStatus = MFT_OUTPUT_DATA_BUFFER_FORMAT_CHANGE.0 as u32;
            return Err(MF_E_TRANSFORM_STREAM_CHANGE.into());
        }
        let Some(format) = s.out_format else { return Err(MF_E_TRANSFORM_TYPE_NOT_SET.into()) };
        let Some(frame) = s.frames.pop_front() else { return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into()) };
        let duration = s.durations.iter().find(|d| d.0 == frame.pts_us).map(|d| d.1);
        let discontinuity = std::mem::take(&mut s.discontinuity);
        let sample = sample_of(frame, format, duration, discontinuity)?;
        out.pSample = std::mem::ManuallyDrop::new(Some(sample));
        if !s.frames.is_empty() {
            out.dwStatus = MFT_OUTPUT_DATA_BUFFER_INCOMPLETE.0 as u32;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 64 × 48 VP9 stream's frames (a WebM made by the test: see the core's software_video tests), found by
    /// kompoz-media-engine's demuxer.
    fn vp9_frames() -> Option<Vec<(Vec<u8>, i64)>> {
        use kompoz_media_engine::software_video::demux::VideoDemuxer;
        use kompoz_media_engine::software_video::{CodedSource, SourceNext};
        let path = std::env::var_os("KOMPOZ_TEST_VP9_WEBM")?;
        let mut d = VideoDemuxer::open_file(std::path::Path::new(&path)).expect("KOMPOZ_TEST_VP9_WEBM opens");
        let mut frames = Vec::new();
        while let SourceNext::Frame(f) = d.next() {
            frames.push((f.data.to_vec(), f.pts_us * 10));
        }
        Some(frames)
    }

    fn sample(data: &[u8], time: i64) -> IMFSample {
        // SAFETY: a new buffer filled while locked, in a new sample.
        unsafe {
            let buffer = MFCreateMemoryBuffer(data.len() as u32).unwrap();
            let mut p: *mut u8 = std::ptr::null_mut();
            buffer.Lock(&mut p, None, None).unwrap();
            std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
            buffer.Unlock().unwrap();
            buffer.SetCurrentLength(data.len() as u32).unwrap();
            let s = MFCreateSample().unwrap();
            s.AddBuffer(&buffer).unwrap();
            s.SetSampleTime(time).unwrap();
            s.SetSampleDuration(333_333).unwrap();
            s
        }
    }

    /// The transform as a topology drives it: types, a stream change at the first frame, NV12 frames at their
    /// times, a flush; registered and found by `MFTEnumEx` (with `MFT_ENUM_FLAG_LOCALMFT`) first. The frames from
    /// `KOMPOZ_TEST_VP9_WEBM` (a 64 × 48 VP9 WebM) when it is set, else the transform's types and registration only.
    #[test]
    fn the_transform_decodes_as_a_topology_drives_it() {
        // SAFETY: Media Foundation started for the test; the transform called as a topology calls it.
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let registration = Registration::new(ExtensionRendererMode::PREFER);
            assert!(registration.has(VideoCodec::Vp9));
            let input = MFT_REGISTER_TYPE_INFO { guidMajorType: MFMediaType_Video, guidSubtype: MFVideoFormat_VP90 };
            let flags = MFT_ENUM_FLAG(MFT_ENUM_FLAG_ALL.0 | MFT_ENUM_FLAG_SORTANDFILTER.0);
            let (mut list, mut n): (*mut Option<IMFActivate>, u32) = (std::ptr::null_mut(), 0);
            MFTEnumEx(MFT_CATEGORY_VIDEO_DECODER, flags, Some(&input), None, &mut list, &mut n).unwrap();
            assert!(n >= 1, "ours is listed");
            let first = std::ptr::read(list).unwrap();
            for i in 1..n as usize {
                drop(std::ptr::read(list.add(i)));
            }
            CoTaskMemFree(Some(list as *const _));
            let t: IMFTransform = first.ActivateObject().unwrap();
            let in_type = MFCreateMediaType().unwrap();
            in_type.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
            in_type.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_VP90).unwrap();
            in_type.SetUINT64(&MF_MT_FRAME_SIZE, (64 << 32) | 48).unwrap();
            in_type.SetUINT64(&MF_MT_FRAME_RATE, (30 << 32) | 1).unwrap();
            t.SetInputType(0, &in_type, 0).expect("ours is the first listed: it takes VP9");
            let guess = t.GetOutputAvailableType(0, 0).unwrap();
            assert_eq!(guess.GetGUID(&MF_MT_SUBTYPE).unwrap(), MFVideoFormat_NV12);
            t.SetOutputType(0, &guess, 0).unwrap();
            let Some(frames) = vp9_frames() else { return };
            let mut times = Vec::new();
            for (data, time) in &frames {
                t.ProcessInput(0, &sample(data, *time), 0).unwrap();
                loop {
                    let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
                    let mut status = 0;
                    match t.ProcessOutput(0, &mut out, &mut status) {
                        Ok(()) => {
                            let s = std::mem::ManuallyDrop::take(&mut out[0].pSample).unwrap();
                            assert_eq!(s.GetTotalLength().unwrap(), 64 * 48 * 3 / 2);
                            times.push(s.GetSampleTime().unwrap());
                        }
                        Err(e) if e.code() == MF_E_TRANSFORM_STREAM_CHANGE => {
                            let new = t.GetOutputAvailableType(0, 0).unwrap();
                            assert_eq!(new.GetUINT64(&MF_MT_FRAME_SIZE).unwrap(), (64 << 32) | 48);
                            assert_eq!(new.GetUINT64(&MF_MT_FRAME_RATE).unwrap(), (30 << 32) | 1);
                            t.SetOutputType(0, &new, 0).unwrap();
                        }
                        Err(e) => {
                            assert_eq!(e.code(), MF_E_TRANSFORM_NEED_MORE_INPUT);
                            break;
                        }
                    }
                }
            }
            assert!(!frames.is_empty());
            assert_eq!(times, frames.iter().map(|f| f.1).collect::<Vec<_>>(), "every frame at its time");
            t.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0).unwrap();
            assert_eq!(t.GetOutputStatus().unwrap(), 0);
            drop(registration);
        }
    }
}
