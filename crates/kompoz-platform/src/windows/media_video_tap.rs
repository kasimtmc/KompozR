//! (stage 18) HDR frames as Windows' decoder gave them: a video effect of ours in every session's media engine
//! (`IMFMediaEngineEx::InsertVideoEffect`), a Media Foundation transform the decoded samples go through unchanged
//! (the same sample handed on: nothing copied for the engine), which keeps a copy of each HDR frame for the session.
//!
//! Why: the media engine's `TransferVideoFrame` converts a frame with Windows' video processor, and for HDR media
//! (PQ, HLG) that tone maps it to the display Windows shows — to its peak where Windows' HDR is on, to SDR's ~270
//! cd/m² where it is off (an AMD driver on Windows 11, whatever output format is asked: scRGB half floats, 10-bit
//! RGB, 8-bit) —, and KompozR's renderer then tone mapped it again. Here the decoder's own frame (10-bit YCbCr: P010,
//! or P016 at 12 bits), its colours as Media Foundation's types say them (PQ or HLG, BT.2020, HDR10's metadata), goes
//! to the session as it is — as on Linux (dmabufs), macOS (IOSurfaces) and Android (hardware buffers) —, so that
//! only KompozR tone maps (its BT.2390, each scene to its peak, to the display's headroom), the session showing it
//! instead of the engine's conversion ([`SessionLink::frame_at`], by its time, as KompozR's own decoders' frames).
//!
//! Each frame (a slice of the decoder's Direct3D 11 texture array, on the media engine's device) is copied on the GPU
//! into a shared texture of ours — a ring of them, each handed over again once the renderer let go of it, the
//! renderer importing each once — where the renderer's Vulkan device is on the same adapter and imports them; else
//! (another adapter, a renderer that can't import them) read back into memory, as is a frame a software decoder
//! gave in memory. SDR media goes through untouched (the engine's conversion is exact there), as do frames KompozR's
//! own decoders gave (the session has those already).
//!
//! One input and one output stream; the decoder's output type is the effect's on both sides (a format change of the
//! decoder's goes on as one of the effect's: `MF_E_TRANSFORM_STREAM_CHANGE`). Direct3D 11-aware
//! (`MF_SA_D3D11_AWARE`): the decoder keeps decoding into its own textures, nothing goes through memory. Media
//! Foundation calls it from its own threads, one at a time; its state is behind a lock.
//!
//! An FFI module: what Media Foundation passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use super::media_decoder::SessionLink;
use super::media_decoder_pack as pack;
use ::windows::Win32::Foundation::{CloseHandle, E_INVALIDARG, E_NOTIMPL, E_POINTER, HANDLE};
use ::windows::Win32::Graphics::Direct3D11::{
    D3D11_BIND_SHADER_RESOURCE, D3D11_CPU_ACCESS_READ, D3D11_MAP_READ, D3D11_MAPPED_SUBRESOURCE, D3D11_QUERY_DESC,
    D3D11_QUERY_EVENT, D3D11_RESOURCE_MISC_SHARED, D3D11_RESOURCE_MISC_SHARED_NTHANDLE, D3D11_TEXTURE2D_DESC,
    D3D11_USAGE_DEFAULT, D3D11_USAGE_STAGING, ID3D11Device, ID3D11DeviceContext, ID3D11Query, ID3D11Texture2D,
};
use ::windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT;
use ::windows::Win32::Graphics::Dxgi::{DXGI_SHARED_RESOURCE_READ, IDXGIDevice, IDXGIResource1};
use ::windows::Win32::Media::MediaFoundation::*;
use ::windows_core::{Error, GUID, HRESULT, Interface, Ref, Result, implement};
use kompoz_media_engine::{
    ColorTransfer, GpuVideoFrame, HdrMetadata, NativeHandle, PlaneLayout, VideoBuffer, VideoColor, VideoPixelFormat,
};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// How many of its shared textures a session's frames may be in at once: those the session keeps until it shows them
/// (the link's 8), the renderer's few in flight, the one written.
const RING: usize = 14;

/// (stage 18) How many HDR frames the effects kept for their sessions in this process (tests, diagnostics).
pub(super) static TAPPED: AtomicU64 = AtomicU64::new(0);

/// What the frames going through are, as the input type says (decided when it is set).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Shape {
    format: VideoPixelFormat,
    /// The type's frame size (the decoder's surfaces': coded, aligned).
    width: u32,
    height: u32,
    /// The part shown (the type's minimum display aperture, else the whole).
    visible: (i32, i32, i32, i32),
    /// The visible part's size, its pixels' aspect ratio applied.
    display: (i32, i32),
    color: VideoColor,
}

/// The HDR frames' shape of a decoder's output type: none for SDR, or a layout the renderer doesn't take as it is.
/// `stream_transfer`: the stream's transfer (Media Foundation's enum; 0 unknown), where the type doesn't say one.
fn hdr_shape(t: &IMFMediaType, stream_transfer: u32) -> Option<Shape> {
    // SAFETY: getters of a live media type.
    unsafe {
        if t.GetGUID(&MF_MT_MAJOR_TYPE).ok()? != MFMediaType_Video {
            return None;
        }
        let sub = t.GetGUID(&MF_MT_SUBTYPE).ok()?;
        let format = if sub == MFVideoFormat_P010 {
            VideoPixelFormat::P010
        } else if sub == MFVideoFormat_P016 {
            VideoPixelFormat::P016
        } else {
            return None;
        };
        let get = |key: &GUID| t.GetUINT32(key).unwrap_or(0);
        // (PQ: MFVideoTransFunc_2084 = 15, HLG = 16)
        let transfer = match get(&MF_MT_TRANSFER_FUNCTION) {
            0 => stream_transfer,
            t => t,
        };
        if transfer != 15 && transfer != 16 {
            return None;
        }
        let size = t.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
        let (width, height) = ((size >> 32) as u32, size as u32);
        if width < 2 || height < 2 {
            return None;
        }
        let mut visible = (0, 0, width as i32, height as i32);
        let mut area = MFVideoArea::default();
        let bytes = std::slice::from_raw_parts_mut((&raw mut area).cast::<u8>(), size_of::<MFVideoArea>());
        if t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, bytes, None).is_ok()
            && area.Area.cx > 0
            && area.Area.cy > 0
            && area.OffsetX.value as u32 + area.Area.cx as u32 <= width
            && area.OffsetY.value as u32 + area.Area.cy as u32 <= height
        {
            visible = (i32::from(area.OffsetX.value), i32::from(area.OffsetY.value), area.Area.cx, area.Area.cy);
        }
        let (pn, pd) = t.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).map_or((1, 1), |r| ((r >> 32) as u32, r as u32));
        let display = if pn > 0 && pd > 0 && pn != pd {
            ((visible.2 as f64 * pn as f64 / pd as f64).round() as i32, visible.3)
        } else {
            (visible.2, visible.3)
        };
        // (HDR's primaries and matrix where the type doesn't say: BT.2020's — MFVideoPrimaries_BT2020 = 9,
        // MFVideoTransferMatrix_BT2020_10 = 4)
        let or = |v: u32, default: u32| if v == 0 { default } else { v };
        let (primaries, matrix) = (or(get(&MF_MT_VIDEO_PRIMARIES), 9), or(get(&MF_MT_YUV_MATRIX), 4));
        let (p, tr, m) = pack::h273_of_mf(primaries, transfer, matrix).unwrap_or((9, 16, 9));
        // (MFNominalRange_0_255 = 1; HDR video is limited range unless it says)
        let full = get(&MF_MT_VIDEO_NOMINAL_RANGE) == 1;
        let mut color = VideoColor::from_h273(p, tr, m, full, visible.3);
        let level = |key: &GUID| t.GetUINT32(key).map_or(0.0, |v| v as f32);
        color.hdr = Some(HdrMetadata {
            max_mastering_luminance: level(&MF_MT_MAX_MASTERING_LUMINANCE),
            min_mastering_luminance: level(&MF_MT_MIN_MASTERING_LUMINANCE) * 0.0001,
            max_content_light_level: level(&MF_MT_MAX_LUMINANCE_LEVEL),
            max_frame_average_light_level: level(&MF_MT_MAX_FRAME_AVERAGE_LUMINANCE_LEVEL),
            ..HdrMetadata::default()
        });
        if !matches!(color.transfer, ColorTransfer::Pq | ColorTransfer::Hlg) {
            return None;
        }
        Some(Shape { format, width, height, visible, display, color })
    }
}

/// One of the shared textures frames are copied into, `busy` while a frame of it is out.
struct Slot {
    texture: ID3D11Texture2D,
    handle: HANDLE,
    busy: AtomicBool,
    /// What the renderer keeps its import by.
    id: u64,
}

impl Drop for Slot {
    fn drop(&mut self) {
        // SAFETY: the texture's shared handle, ours, closed once (an import made of it keeps the memory; the frames
        // of it hold the slot until the renderer let go of them).
        let _ = unsafe { CloseHandle(self.handle) };
    }
}

// SAFETY: a texture of a multithread-protected device (the media engine's), used under the effect's lock or by the
// renderer through its handle.
unsafe impl Send for Slot {}
// SAFETY: as above.
unsafe impl Sync for Slot {}

/// The textures of the device the decoder writes on, for frames of one format and size.
struct Ring {
    device: ID3D11Device,
    context: ID3D11DeviceContext,
    format: DXGI_FORMAT,
    size: (u32, u32),
    /// Its adapter's LUID (the renderer imports what is on its own adapter).
    luid: Option<[u8; 8]>,
    slots: Vec<Arc<Slot>>,
    /// A copy read back into memory (another adapter's renderer).
    staging: Option<ID3D11Texture2D>,
    done: ID3D11Query,
}

impl Ring {
    fn new(device: ID3D11Device, format: DXGI_FORMAT, size: (u32, u32)) -> Option<Ring> {
        let mut done = None;
        // SAFETY: the device's getters; a query made on it, out pointers written.
        unsafe {
            let context = device.GetImmediateContext().ok()?;
            device.CreateQuery(&D3D11_QUERY_DESC { Query: D3D11_QUERY_EVENT, MiscFlags: 0 }, Some(&mut done)).ok()?;
            let luid =
                device.cast::<IDXGIDevice>().ok().and_then(|d| d.GetAdapter().ok()).and_then(|a| a.GetDesc().ok());
            let luid = luid.map(|desc| {
                let mut b = [0u8; 8];
                b[..4].copy_from_slice(&desc.AdapterLuid.LowPart.to_le_bytes());
                b[4..].copy_from_slice(&desc.AdapterLuid.HighPart.to_le_bytes());
                b
            });
            Some(Ring { device, context, format, size, luid, slots: Vec::new(), staging: None, done: done? })
        }
    }

    fn desc(&self) -> D3D11_TEXTURE2D_DESC {
        D3D11_TEXTURE2D_DESC {
            Width: self.size.0,
            Height: self.size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: self.format,
            SampleDesc: ::windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: (D3D11_RESOURCE_MISC_SHARED.0 | D3D11_RESOURCE_MISC_SHARED_NTHANDLE.0) as u32,
        }
    }

    /// A texture the renderer is done with, or a new one (at most [`RING`]).
    fn free_slot(&mut self) -> Option<Arc<Slot>> {
        if let Some(s) = self.slots.iter().find(|s| !s.busy.load(Ordering::Acquire)) {
            return Some(s.clone());
        }
        if self.slots.len() >= RING {
            return None;
        }
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let mut texture = None;
        // SAFETY: a shared texture made on the decoder's device, its NT handle ours (closed by the slot).
        let slot = unsafe {
            self.device.CreateTexture2D(&self.desc(), None, Some(&mut texture)).ok()?;
            let texture = texture?;
            let handle = texture
                .cast::<IDXGIResource1>()
                .ok()?
                .CreateSharedHandle(None, DXGI_SHARED_RESOURCE_READ.0, None)
                .ok()?;
            // (ids apart from the engine's own transfer textures': those count up from 256 by 256)
            Arc::new(Slot {
                texture,
                handle,
                busy: AtomicBool::new(false),
                id: (1 << 62) | NEXT.fetch_add(1, Ordering::Relaxed),
            })
        };
        self.slots.push(slot.clone());
        Some(slot)
    }

    /// The device's work so far waited for (the copies: the renderer reads them on another API's queue), a quarter
    /// of a second at most.
    fn wait(&self) {
        // SAFETY: the device's immediate context (multithread-protected); the query its own.
        unsafe {
            self.context.End(&self.done);
            self.context.Flush();
            let deadline = Instant::now() + Duration::from_millis(250);
            let started = Instant::now();
            // (The raw call: S_FALSE, not done yet, is a success the binding wouldn't tell apart.)
            let pending = || {
                (Interface::vtable(&self.context).GetData)(
                    Interface::as_raw(&self.context),
                    Interface::as_raw(&self.done),
                    std::ptr::null_mut(),
                    0,
                    0,
                ) != HRESULT(0)
            };
            while pending() && Instant::now() < deadline {
                if started.elapsed() < Duration::from_millis(1) {
                    std::thread::yield_now();
                } else {
                    std::thread::sleep(Duration::from_micros(200));
                }
            }
        }
    }
}

// SAFETY: as the slots'.
unsafe impl Send for Ring {}

struct State {
    input: Option<IMFMediaType>,
    output: Option<IMFMediaType>,
    /// The input type changed since the output type was set: the next output tells (a stream change).
    changed: bool,
    /// The sample taken in and not yet handed out.
    pending: Option<IMFSample>,
    /// What the frames are while they are HDR (none: SDR, not kept).
    shape: Option<Shape>,
    ring: Option<Ring>,
    attributes: Option<IMFAttributes>,
    /// Its input and output streams' attributes (what the pipeline sets of them: kept, nothing else to do).
    streams: Option<(IMFAttributes, IMFAttributes)>,
    /// Said once in the trace: how the frames are kept.
    told: bool,
}

/// The effect (made with [`VideoTap::transform`], inserted as an `IMFTransform`).
#[implement(IMFTransform)]
pub(super) struct VideoTap {
    state: Mutex<State>,
    link: Arc<SessionLink>,
}

// SAFETY: the media types, samples and Direct3D objects held are Media Foundation's free-threaded objects or a
// multithread-protected device's; everything is behind the lock.
unsafe impl Send for VideoTap {}
// SAFETY: as above.
unsafe impl Sync for VideoTap {}

impl VideoTap {
    /// The effect of the session `link` names: its HDR frames go to it.
    pub(super) fn transform(link: Arc<SessionLink>) -> IMFTransform {
        VideoTap {
            state: Mutex::new(State {
                input: None,
                output: None,
                changed: false,
                pending: None,
                shape: None,
                ring: None,
                attributes: None,
                streams: None,
                told: false,
            }),
            link,
        }
        .into()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Its input and output streams' attribute stores, made at the first ask.
    fn stream_attributes(&self) -> Result<(IMFAttributes, IMFAttributes)> {
        let mut s = self.state();
        if let Some(a) = &s.streams {
            return Ok(a.clone());
        }
        let store = || -> Result<IMFAttributes> {
            let mut a = None;
            // SAFETY: a new attribute store, out pointer written.
            unsafe { MFCreateAttributes(&mut a, 2)? };
            a.ok_or_else(|| Error::from(E_POINTER))
        };
        let made = (store()?, store()?);
        s.streams = Some(made.clone());
        Ok(made)
    }

    /// `sample` (shown at its time) kept for the session if it is an HDR frame of Windows' decoder.
    fn keep(&self, s: &mut State, sample: &IMFSample) {
        // (a decoder whose type doesn't say its transfer: the stream's, once the session knows it)
        if s.shape.is_none()
            && matches!(self.link.stream_transfer(), 15 | 16)
            && let Some(t) = &s.input
        {
            s.shape = hdr_shape(t, self.link.stream_transfer());
        }
        let Some(shape) = s.shape else { return };
        if self.link.own_video() {
            return;
        }
        // SAFETY: the sample's time and first buffer read (a live sample of the decoder's).
        let (time, buffer) = match unsafe { (sample.GetSampleTime(), sample.GetBufferByIndex(0)) } {
            (Ok(t), Ok(b)) => (t, b),
            _ => return,
        };
        let frame = match buffer.cast::<IMFDXGIBuffer>() {
            Ok(dxgi) => self.copied(s, &shape, &dxgi),
            Err(_) => in_memory(&shape, &buffer),
        };
        let Some(mut frame) = frame else { return };
        frame.visible = shape.visible;
        frame.display_size = shape.display;
        if !s.told {
            s.told = true;
            super::media_player::media_log(|| format!("HDR frames kept as decoded: {frame:?} {:?}", frame.color));
        }
        TAPPED.fetch_add(1, Ordering::Relaxed);
        self.link.push(time, Arc::new(frame));
    }

    /// A frame of the decoder's texture `buffer` names: copied into a shared texture of ours on the GPU (the
    /// renderer on that adapter imports it), else read back into memory.
    fn copied(&self, s: &mut State, shape: &Shape, buffer: &IMFDXGIBuffer) -> Option<GpuVideoFrame> {
        let mut raw: *mut std::ffi::c_void = std::ptr::null_mut();
        // SAFETY: the buffer's texture (a new reference, owned by `texture`) and its slice.
        let (texture, index) = unsafe {
            buffer.GetResource(&ID3D11Texture2D::IID, &mut raw).ok()?;
            (ID3D11Texture2D::from_raw(raw), buffer.GetSubresourceIndex().ok()?)
        };
        let mut desc = D3D11_TEXTURE2D_DESC::default();
        // SAFETY: getters of a live texture.
        let device = unsafe {
            texture.GetDesc(&mut desc);
            texture.GetDevice().ok()?
        };
        let size = (desc.Width, desc.Height);
        if s.ring.as_ref().is_none_or(|r| r.device != device || r.format != desc.Format || r.size != size) {
            s.ring = Ring::new(device, desc.Format, size);
        }
        let ring = s.ring.as_mut()?;
        let imports = kompoz_graphics::video::video_imports();
        let shared =
            ring.luid.is_some() && imports.d3d11_adapter_luid == ring.luid && !kompoz_graphics::video::import_failed();
        let (w, h) = (size.0 as i32, size.1 as i32);
        if shared {
            let slot = ring.free_slot()?;
            // SAFETY: the decoder's slice copied into our texture of its format and size, on its device's immediate
            // context (multithread-protected); the copy waited for before the frame is handed over.
            unsafe { ring.context.CopySubresourceRegion(&slot.texture, 0, 0, 0, 0, &texture, index, None) };
            ring.wait();
            slot.busy.store(true, Ordering::Release);
            let held = slot.clone();
            let mut frame = GpuVideoFrame::new(
                w,
                h,
                shape.format,
                shape.color,
                VideoBuffer::D3D11Texture { handle: NativeHandle(slot.handle.0 as usize) },
                Some(Box::new(move || held.busy.store(false, Ordering::Release))),
            );
            frame.buffer_id = Some(slot.id);
            return Some(frame);
        }
        if ring.staging.is_none() {
            let mut desc = ring.desc();
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.MiscFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            // SAFETY: a staging texture made on the decoder's device, out pointer written.
            unsafe { ring.device.CreateTexture2D(&desc, None, Some(&mut staging)) }.ok()?;
            ring.staging = staging;
        }
        let staging = ring.staging.as_ref()?;
        let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
        // SAFETY: the slice copied into the staging texture and mapped to read (the chroma plane `RowPitch` × height
        // after the luma's), read, unmapped.
        unsafe {
            ring.context.CopySubresourceRegion(staging, 0, 0, 0, 0, &texture, index, None);
            ring.context.Map(staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped)).ok()?;
            let pitch = mapped.RowPitch as usize;
            let bytes = pitch * size.1 as usize * 3 / 2;
            let data = std::slice::from_raw_parts(mapped.pData as *const u8, bytes).to_vec();
            ring.context.Unmap(staging, 0);
            Some(planes_frame(shape, w, h, data, pitch))
        }
    }
}

/// A frame of 4:2:0 16-bit planes in memory, `pitch` bytes a row, the chroma rows after the luma's.
fn planes_frame(shape: &Shape, w: i32, h: i32, data: Vec<u8>, pitch: usize) -> GpuVideoFrame {
    let planes =
        vec![PlaneLayout { offset: 0, stride: pitch }, PlaneLayout { offset: pitch * h as usize, stride: pitch }];
    GpuVideoFrame::from_planes(w, h, shape.format, shape.color, data, planes)
}

/// (stage 18) An HDR frame of a decoder's output type `t` (P010 / P016, PQ or HLG — the stream's `stream_transfer`
/// where the type doesn't say) in memory, as KompozR's frame (the part shown, its shape): none for SDR. What a
/// thumbnail's source reader gives, made RGB by KompozR as the player shows it.
pub(super) fn hdr_frame(t: &IMFMediaType, stream_transfer: u32, buffer: &IMFMediaBuffer) -> Option<GpuVideoFrame> {
    let shape = hdr_shape(t, stream_transfer)?;
    let mut frame = in_memory(&shape, buffer)?;
    frame.visible = shape.visible;
    frame.display_size = shape.display;
    Some(frame)
}

/// A frame a decoder gave in memory (a software decoder's), copied.
fn in_memory(shape: &Shape, buffer: &IMFMediaBuffer) -> Option<GpuVideoFrame> {
    let (w, h) = (shape.width as i32, shape.height as i32);
    let rows = shape.height as usize * 3 / 2;
    // SAFETY: the buffer locked (as rows `pitch` apart where it is a 2-D one, else contiguous at the type's stride),
    // its rows copied, unlocked.
    unsafe {
        if let Ok(two) = buffer.cast::<IMF2DBuffer>() {
            let (mut p, mut pitch) = (std::ptr::null_mut(), 0i32);
            two.Lock2D(&mut p, &mut pitch).ok()?;
            let frame = (!p.is_null() && pitch > 0).then(|| {
                let pitch = pitch as usize;
                let data = std::slice::from_raw_parts(p, pitch * rows).to_vec();
                planes_frame(shape, w, h, data, pitch)
            });
            let _ = two.Unlock2D();
            return frame;
        }
        let (mut p, mut length) = (std::ptr::null_mut(), 0u32);
        buffer.Lock(&mut p, None, Some(&mut length)).ok()?;
        let pitch = shape.width as usize * 2;
        let frame = (!p.is_null() && length as usize >= pitch * rows).then(|| {
            let data = std::slice::from_raw_parts(p, pitch * rows).to_vec();
            planes_frame(shape, w, h, data, pitch)
        });
        let _ = buffer.Unlock();
        frame
    }
}

/// The decoders' output formats the effect lists (it hands on whatever it is given: the 10-bit ones first, so that
/// a decoder of a 10-bit stream keeps its depth).
const PASSED: [GUID; 12] = [
    MFVideoFormat_P010,
    MFVideoFormat_P016,
    MFVideoFormat_NV12,
    MFVideoFormat_YUY2,
    MFVideoFormat_Y210,
    MFVideoFormat_Y216,
    MFVideoFormat_AYUV,
    MFVideoFormat_Y416,
    MFVideoFormat_RGB32,
    MFVideoFormat_ARGB32,
    MFVideoFormat_A2R10G10B10,
    MFVideoFormat_I420,
];

fn stream(id: u32) -> Result<()> {
    if id == 0 { Ok(()) } else { Err(MF_E_INVALIDSTREAMNUMBER.into()) }
}

/// Whether `t` is an uncompressed video type the effect hands on as it is.
fn video(t: &IMFMediaType) -> bool {
    // SAFETY: getters of a live media type.
    unsafe {
        t.GetGUID(&MF_MT_MAJOR_TYPE).is_ok_and(|g| g == MFMediaType_Video)
            && t.GetUINT32(&MF_MT_COMPRESSED).unwrap_or(0) == 0
            && t.GetUINT64(&MF_MT_FRAME_SIZE).is_ok()
    }
}

/// Whether two types are the same format (subtype and size: what is handed on unchanged).
fn same(a: &IMFMediaType, b: &IMFMediaType) -> bool {
    // SAFETY: getters of live media types.
    unsafe {
        a.GetGUID(&MF_MT_SUBTYPE).ok() == b.GetGUID(&MF_MT_SUBTYPE).ok()
            && a.GetUINT64(&MF_MT_FRAME_SIZE).ok() == b.GetUINT64(&MF_MT_FRAME_SIZE).ok()
    }
}

/// (stage 18) Whether two types say the same in every item (their colours too).
fn identical(a: &IMFMediaType, b: &IMFMediaType) -> bool {
    // SAFETY: a comparison of live media types.
    unsafe { a.Compare(b, MF_ATTRIBUTES_MATCH_ALL_ITEMS).is_ok_and(|same| same.as_bool()) }
}

/// A type's description for the trace.
fn describe(t: &IMFMediaType) -> String {
    // SAFETY: getters of a live media type.
    unsafe {
        let sub = t.GetGUID(&MF_MT_SUBTYPE).map(|g| {
            let four = g.data1.to_le_bytes();
            if four.iter().all(|c| c.is_ascii_graphic()) {
                String::from_utf8_lossy(&four).into_owned()
            } else {
                format!("{g:?}")
            }
        });
        let size = t.GetUINT64(&MF_MT_FRAME_SIZE).map(|s| (s >> 32, s & 0xffff_ffff));
        let get = |key: &GUID| t.GetUINT32(key).ok();
        format!(
            "{sub:?} {size:?} primaries {:?} transfer {:?} matrix {:?} range {:?} MaxCLL {:?} mastering {:?}",
            get(&MF_MT_VIDEO_PRIMARIES),
            get(&MF_MT_TRANSFER_FUNCTION),
            get(&MF_MT_YUV_MATRIX),
            get(&MF_MT_VIDEO_NOMINAL_RANGE),
            get(&MF_MT_MAX_LUMINANCE_LEVEL),
            get(&MF_MT_MAX_MASTERING_LUMINANCE),
        )
    }
}

impl IMFTransform_Impl for VideoTap_Impl {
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
        // The input sample, unchanged, is the output.
        Ok(MFT_OUTPUT_STREAM_INFO {
            dwFlags: (MFT_OUTPUT_STREAM_PROVIDES_SAMPLES.0
                | MFT_OUTPUT_STREAM_WHOLE_SAMPLES.0
                | MFT_OUTPUT_STREAM_SINGLE_SAMPLE_PER_BUFFER.0) as u32,
            ..Default::default()
        })
    }

    fn GetAttributes(&self) -> Result<IMFAttributes> {
        let mut s = self.state();
        if let Some(a) = &s.attributes {
            return Ok(a.clone());
        }
        // SAFETY: a new attribute store, its attributes set.
        let attributes = unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 2)?;
            let a = a.ok_or_else(|| Error::from(E_POINTER))?;
            // (the decoder's Direct3D 11 textures handed on: nothing goes through memory)
            a.SetUINT32(&MF_SA_D3D11_AWARE, 1)?;
            // (the decoder's output type changes as its stream does: so does the effect's)
            a.SetUINT32(&MFT_SUPPORT_DYNAMIC_FORMAT_CHANGE, 1)?;
            a
        };
        s.attributes = Some(attributes.clone());
        Ok(attributes)
    }

    fn GetInputStreamAttributes(&self, id: u32) -> Result<IMFAttributes> {
        stream(id)?;
        Ok(self.stream_attributes()?.0)
    }

    fn GetOutputStreamAttributes(&self, id: u32) -> Result<IMFAttributes> {
        stream(id)?;
        // (a Direct3D 11-aware transform's: the pipeline sets what its textures are bound as here)
        Ok(self.stream_attributes()?.1)
    }

    fn DeleteInputStream(&self, _: u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn AddInputStreams(&self, _: u32, _: *const u32) -> Result<()> {
        Err(E_NOTIMPL.into())
    }

    fn GetInputAvailableType(&self, id: u32, index: u32) -> Result<IMFMediaType> {
        stream(id)?;
        // (whatever the decoder gives: it is handed on as it is)
        let s = self.state();
        if let Some(t) = &s.output {
            return if index == 0 { Ok(t.clone()) } else { Err(MF_E_NO_MORE_TYPES.into()) };
        }
        let subtype = match index {
            0 => None,
            i => Some(*PASSED.get(i as usize - 1).ok_or_else(|| Error::from(MF_E_NO_MORE_TYPES))?),
        };
        // SAFETY: a new media type, its GUIDs set.
        unsafe {
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            if let Some(sub) = subtype {
                t.SetGUID(&MF_MT_SUBTYPE, &sub)?;
            }
            Ok(t)
        }
    }

    fn GetOutputAvailableType(&self, id: u32, index: u32) -> Result<IMFMediaType> {
        stream(id)?;
        if index > 0 {
            return Err(MF_E_NO_MORE_TYPES.into());
        }
        self.state().input.clone().ok_or_else(|| MF_E_TRANSFORM_TYPE_NOT_SET.into())
    }

    fn SetInputType(&self, id: u32, t: Ref<IMFMediaType>, flags: u32) -> Result<()> {
        stream(id)?;
        let mut s = self.state();
        if s.pending.is_some() {
            return Err(MF_E_TRANSFORM_CANNOT_CHANGE_MEDIATYPE_WHILE_PROCESSING.into());
        }
        let Some(t) = t.as_ref() else {
            if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 == 0 {
                (s.input, s.shape) = (None, None);
            }
            return Ok(());
        };
        if !video(t) {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0 {
            return Ok(());
        }
        // (the decoder's format changed: the output type set no longer is, the next output says so — its colours
        // too: Windows' AV1 and VP9 decoders give a type of no matrix first, then the stream's, the same format; the
        // video processor after the effect reads the colours of the type handed on: BT.601 shown as BT.709)
        s.changed = s.output.as_ref().is_some_and(|o| !identical(o, t));
        s.shape = hdr_shape(t, self.link.stream_transfer());
        s.told = false;
        super::media_player::media_log(|| {
            format!("video effect's type: {} (HDR kept: {})", describe(t), s.shape.is_some())
        });
        s.input = Some(t.clone());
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
        if !video(t) || s.input.as_ref().is_some_and(|i| !same(i, t)) {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        if flags & MFT_SET_TYPE_TEST_ONLY.0 as u32 != 0 {
            return Ok(());
        }
        s.output = Some(t.clone());
        s.changed = false;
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
        let mut s = self.state();
        match message {
            // A seek: what was taken in belongs to the media left behind (the decoder's flush emptied the link of
            // what it had kept).
            MFT_MESSAGE_COMMAND_FLUSH => {
                s.pending = None;
                if s.shape.is_some() && !self.link.own_video() {
                    self.link.clear();
                }
            }
            // (the device manager: the decoder's textures are only handed on, read on their own device)
            MFT_MESSAGE_SET_D3D_MANAGER => {}
            _ => {}
        }
        Ok(())
    }

    fn ProcessInput(&self, id: u32, sample: Ref<IMFSample>, _: u32) -> Result<()> {
        stream(id)?;
        let sample = sample.as_ref().ok_or_else(|| Error::from(E_POINTER))?;
        let mut s = self.state();
        if s.input.is_none() || s.pending.is_some() {
            return Err(MF_E_NOTACCEPTING.into());
        }
        self.keep(&mut s, sample);
        s.pending = Some(sample.clone());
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
        if s.pending.is_none() {
            return Err(MF_E_TRANSFORM_NEED_MORE_INPUT.into());
        }
        if s.changed || s.output.is_none() {
            // The frames are no longer what the output type says: the client asks for the types again.
            (s.output, s.changed) = (None, false);
            out.dwStatus = MFT_OUTPUT_DATA_BUFFER_FORMAT_CHANGE.0 as u32;
            return Err(MF_E_TRANSFORM_STREAM_CHANGE.into());
        }
        out.pSample = std::mem::ManuallyDrop::new(s.pending.take());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_media_engine::{ColorPrimaries, ExtensionRendererMode, YCbCrMatrix};

    /// A decoder's 64 × 48 output type of `subtype`, with `transfer` (Media Foundation's enum; 0: none said).
    fn decoded_type(subtype: &GUID, transfer: u32) -> IMFMediaType {
        // SAFETY: a new media type, its attributes set.
        unsafe {
            let t = MFCreateMediaType().unwrap();
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).unwrap();
            t.SetGUID(&MF_MT_SUBTYPE, subtype).unwrap();
            t.SetUINT64(&MF_MT_FRAME_SIZE, (64 << 32) | 48).unwrap();
            t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, 2).unwrap();
            if transfer != 0 {
                t.SetUINT32(&MF_MT_TRANSFER_FUNCTION, transfer).unwrap();
                t.SetUINT32(&MF_MT_VIDEO_PRIMARIES, 9).unwrap();
            }
            t.SetUINT32(&MF_MT_MAX_LUMINANCE_LEVEL, 1000).unwrap();
            t
        }
    }

    /// A 64 × 48 P010 frame in a 2-D buffer of Media Foundation's (luma `y`, chroma 512), shown at `time`.
    fn p010_sample(y: u16, time: i64) -> IMFSample {
        // SAFETY: a new 2-D buffer written while locked (its rows `pitch` apart), in a new sample.
        unsafe {
            let buffer = MFCreate2DMediaBuffer(64, 48, MFVideoFormat_P010.data1, false).unwrap();
            let two: IMF2DBuffer = buffer.cast().unwrap();
            let (mut p, mut pitch) = (std::ptr::null_mut(), 0i32);
            two.Lock2D(&mut p, &mut pitch).unwrap();
            for row in 0..72usize {
                let line = std::slice::from_raw_parts_mut(p.add(row * pitch as usize).cast::<u16>(), 64);
                line.fill(if row < 48 { y << 6 } else { 512 << 6 });
            }
            two.Unlock2D().unwrap();
            let s = MFCreateSample().unwrap();
            s.AddBuffer(&buffer).unwrap();
            s.SetSampleTime(time).unwrap();
            s
        }
    }

    /// One sample through: in, then out (the same sample), or the error the output gave.
    fn through(t: &IMFTransform, sample: &IMFSample) -> std::result::Result<IMFSample, HRESULT> {
        // SAFETY: the transform called as a topology calls it.
        unsafe {
            t.ProcessInput(0, sample, 0).unwrap();
            let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
            let mut status = 0;
            match t.ProcessOutput(0, &mut out, &mut status) {
                Ok(()) => Ok(std::mem::ManuallyDrop::take(&mut out[0].pSample).expect("the sample handed on")),
                Err(e) => Err(e.code()),
            }
        }
    }

    /// The effect as the media engine drives it: Direct3D 11-aware, whatever the decoder gives taken and handed on as
    /// it is (the same sample); an HDR frame (P010, PQ) kept for the session as decoded — its colours, metadata and
    /// time —, an SDR one not; a format change of the decoder's told as the effect's own; a flush lets go of what was
    /// kept; a type that doesn't say its transfer goes by the stream's.
    #[test]
    fn hdr_frames_go_to_the_session_as_decoded() {
        // SAFETY: Media Foundation started for the test; the transform called as a topology calls it.
        unsafe {
            MFStartup(MF_VERSION, MFSTARTUP_FULL).unwrap();
            let link = SessionLink::new(ExtensionRendererMode::ON);
            let t = VideoTap::transform(link.clone());
            assert_eq!(t.GetAttributes().unwrap().GetUINT32(&MF_SA_D3D11_AWARE), Ok(1));
            assert!(t.GetInputAvailableType(0, 0).is_ok(), "a type the topology can start from");
            // SDR NV12: handed on, nothing kept.
            let sdr = decoded_type(&MFVideoFormat_NV12, 0);
            t.SetInputType(0, &sdr, 0).unwrap();
            assert_eq!(t.GetOutputAvailableType(0, 0).unwrap().GetGUID(&MF_MT_SUBTYPE), Ok(MFVideoFormat_NV12));
            t.SetOutputType(0, &sdr, 0).unwrap();
            assert!(t.SetOutputType(0, &decoded_type(&MFVideoFormat_P010, 0), 0).is_err(), "out must be as in");
            let sample = p010_sample(100, 0);
            let out = through(&t, &sample).unwrap();
            assert_eq!(out.as_raw(), sample.as_raw(), "the same sample handed on");
            assert!(link.frame_at(0).is_none(), "an SDR frame isn't kept");
            // The decoder's format changes to P010 PQ: told once, then the output type set again.
            let hdr = decoded_type(&MFVideoFormat_P010, 15);
            t.SetInputType(0, &hdr, 0).unwrap();
            assert_eq!(through(&t, &p010_sample(500, 1_000_000)).err(), Some(MF_E_TRANSFORM_STREAM_CHANGE));
            assert!(t.GetOutputCurrentType(0).is_err());
            t.SetOutputType(0, &t.GetOutputAvailableType(0, 0).unwrap(), 0).unwrap();
            let mut out = [MFT_OUTPUT_DATA_BUFFER::default()];
            let mut status = 0;
            t.ProcessOutput(0, &mut out, &mut status).unwrap();
            drop(std::mem::ManuallyDrop::take(&mut out[0].pSample));
            let frame = link.frame_at(1_000_000).expect("the HDR frame kept for the session");
            assert_eq!((frame.width, frame.height, frame.format), (64, 48, VideoPixelFormat::P010));
            assert_eq!(frame.display_size, (64, 48));
            assert_eq!(frame.color.transfer, ColorTransfer::Pq);
            assert_eq!((frame.color.primaries, frame.color.matrix), (ColorPrimaries::Bt2020, YCbCrMatrix::Bt2020));
            assert_eq!(frame.color.hdr.map(|h| h.max_content_light_level), Some(1000.0));
            let VideoBuffer::Planes { data, planes } = &frame.buffer else { panic!("a frame in memory: {frame:?}") };
            let data: &[u8] = (**data).as_ref();
            assert_eq!(u16::from_le_bytes([data[0], data[1]]), 500 << 6, "its luma as decoded");
            let chroma = planes[1].offset;
            assert_eq!(u16::from_le_bytes([data[chroma], data[chroma + 1]]), 512 << 6, "its chroma");
            // A flush (a seek) lets go of what was kept.
            through(&t, &p010_sample(600, 2_000_000)).unwrap();
            t.ProcessMessage(MFT_MESSAGE_COMMAND_FLUSH, 0).unwrap();
            assert!(link.frame_at(2_000_000).is_none());
            // A type that doesn't say its transfer: the stream's, once the session knows it.
            t.SetInputType(0, &decoded_type(&MFVideoFormat_P010, 0), 0).unwrap();
            t.SetOutputType(0, &decoded_type(&MFVideoFormat_P010, 0), 0).unwrap();
            through(&t, &p010_sample(600, 3_000_000)).unwrap();
            assert!(link.frame_at(3_000_000).is_none(), "SDR as far as anything says");
            link.set_stream_transfer(16);
            through(&t, &p010_sample(600, 4_000_000)).unwrap();
            let frame = link.frame_at(4_000_000).expect("kept once the stream says HLG");
            assert_eq!((frame.color.transfer, frame.color.primaries), (ColorTransfer::Hlg, ColorPrimaries::Bt2020));
        }
    }
}
