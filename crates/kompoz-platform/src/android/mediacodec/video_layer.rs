//! (stage 18) Frames KompozR's own decoders decoded, shown in a native SurfaceView's layer: a child surface of the
//! view's window (`ASurfaceControl_createFromWindow`), each frame a hardware buffer the CPU fills
//! (`AHardwareBuffer_lockPlanes`) and the compositor shows with its data space and HDR10 static metadata
//! (`ASurfaceTransaction`, Android 10: the app's minimum) — [`video_layer_plan`](super::super::video_layer_plan) says how.
//! The layer exists while the frames come: [`LayerHolder::hide`] takes it away (another decoder draws into the
//! window then).
//!
//! Each frame's dynamic HDR metadata (HDR10+, Dolby Vision's level 1) has no way to the compositor in the NDK (no
//! transaction carries it; MediaCodec's own output passes it inside the platform): it is the GPU renderer's, which
//! tone maps each scene to its own peak, in KompozR's own surface.

use super::super::video_layer_plan::{self as plan, Form, Plan, Target};
use super::ffi::{
    AHardwareBuffer, AHardwareBufferDesc, ANativeWindow, ANativeWindow_acquire, ANativeWindow_release, Window,
};
use kompoz_graphics::video::GpuVideoFrame;
use kompoz_graphics::video::cpu::{SdrTarget, to_rgba, to_scrgb};
use std::ffi::{c_char, c_int, c_void};
use std::sync::Arc;

#[repr(C)]
pub struct ASurfaceControl {
    _p: [u8; 0],
}

#[repr(C)]
pub struct ASurfaceTransaction {
    _p: [u8; 0],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ARect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AHardwareBufferPlane {
    data: *mut c_void,
    pixel_stride: u32,
    row_stride: u32,
}

#[repr(C)]
struct AHardwareBufferPlanes {
    plane_count: u32,
    planes: [AHardwareBufferPlane; 4],
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AColorXy {
    x: f32,
    y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AHdrMetadataSmpte2086 {
    red: AColorXy,
    green: AColorXy,
    blue: AColorXy,
    white: AColorXy,
    max_luminance: f32,
    min_luminance: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct AHdrMetadataCta8613 {
    max_content_light_level: f32,
    max_frame_average_light_level: f32,
}

const USAGE_CPU_WRITE_OFTEN: u64 = 0x30;
const USAGE_GPU_SAMPLED_IMAGE: u64 = 0x100;
const USAGE_COMPOSER_OVERLAY: u64 = 0x800;

#[link(name = "android")]
unsafe extern "C" {
    fn ASurfaceControl_createFromWindow(parent: *mut ANativeWindow, name: *const c_char) -> *mut ASurfaceControl;
    fn ASurfaceControl_release(control: *mut ASurfaceControl);
    fn ASurfaceTransaction_create() -> *mut ASurfaceTransaction;
    fn ASurfaceTransaction_delete(t: *mut ASurfaceTransaction);
    fn ASurfaceTransaction_apply(t: *mut ASurfaceTransaction);
    fn ASurfaceTransaction_reparent(t: *mut ASurfaceTransaction, c: *mut ASurfaceControl, parent: *mut ASurfaceControl);
    fn ASurfaceTransaction_setVisibility(t: *mut ASurfaceTransaction, c: *mut ASurfaceControl, visibility: i8);
    fn ASurfaceTransaction_setBuffer(
        t: *mut ASurfaceTransaction,
        c: *mut ASurfaceControl,
        buffer: *mut AHardwareBuffer,
        acquire_fence_fd: c_int,
    );
    fn ASurfaceTransaction_setGeometry(
        t: *mut ASurfaceTransaction,
        c: *mut ASurfaceControl,
        source: *const ARect,
        destination: *const ARect,
        transform: i32,
    );
    fn ASurfaceTransaction_setBufferDataSpace(t: *mut ASurfaceTransaction, c: *mut ASurfaceControl, space: i32);
    fn ASurfaceTransaction_setHdrMetadata_smpte2086(
        t: *mut ASurfaceTransaction,
        c: *mut ASurfaceControl,
        metadata: *const AHdrMetadataSmpte2086,
    );
    fn ASurfaceTransaction_setHdrMetadata_cta861_3(
        t: *mut ASurfaceTransaction,
        c: *mut ASurfaceControl,
        metadata: *const AHdrMetadataCta8613,
    );
    fn ANativeWindow_getWidth(window: *mut ANativeWindow) -> i32;
    fn ANativeWindow_getHeight(window: *mut ANativeWindow) -> i32;
    fn AHardwareBuffer_allocate(desc: *const AHardwareBufferDesc, out: *mut *mut AHardwareBuffer) -> c_int;
    fn AHardwareBuffer_release(buffer: *mut AHardwareBuffer);
    fn AHardwareBuffer_isSupported(desc: *const AHardwareBufferDesc) -> c_int;
    fn AHardwareBuffer_lock(
        buffer: *mut AHardwareBuffer,
        usage: u64,
        fence: i32,
        rect: *const ARect,
        out: *mut *mut c_void,
    ) -> c_int;
    fn AHardwareBuffer_lockPlanes(
        buffer: *mut AHardwareBuffer,
        usage: u64,
        fence: i32,
        rect: *const ARect,
        out: *mut AHardwareBufferPlanes,
    ) -> c_int;
    fn AHardwareBuffer_unlock(buffer: *mut AHardwareBuffer, fence: *mut i32) -> c_int;
}

fn desc(format: u32, (width, height): (u32, u32)) -> AHardwareBufferDesc {
    AHardwareBufferDesc {
        width,
        height,
        layers: 1,
        format,
        usage: USAGE_CPU_WRITE_OFTEN | USAGE_GPU_SAMPLED_IMAGE | USAGE_COMPOSER_OVERLAY,
        ..AHardwareBufferDesc::default()
    }
}

/// A transaction, applied and deleted when dropped.
struct Transaction(*mut ASurfaceTransaction);

impl Transaction {
    fn new() -> Option<Transaction> {
        // SAFETY: a plain constructor.
        let t = unsafe { ASurfaceTransaction_create() };
        (!t.is_null()).then_some(Transaction(t))
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        // SAFETY: ours, applied then deleted once.
        unsafe {
            ASurfaceTransaction_apply(self.0);
            ASurfaceTransaction_delete(self.0);
        }
    }
}

/// The child surface frames are shown in.
struct Layer {
    control: *mut ASurfaceControl,
    window: *mut ANativeWindow,
    /// Whether P010 buffers the CPU writes can be had here.
    p010: bool,
}

impl Layer {
    fn new(window: *mut ANativeWindow) -> Option<Layer> {
        // SAFETY: a live window (the holder's reference); the child surface ours, released when dropped.
        let control = unsafe { ASurfaceControl_createFromWindow(window, c"kompoz-video".as_ptr()) };
        if control.is_null() {
            return None;
        }
        // SAFETY: a description read.
        let p010 = unsafe { AHardwareBuffer_isSupported(&desc(plan::FORMAT_P010, (64, 64))) } != 0;
        Some(Layer { control, window, p010 })
    }

    /// `frame` in a new buffer, shown.
    fn show(&self, frame: &GpuVideoFrame) -> Option<()> {
        let plan = plan::plan(frame, self.p010)?;
        let buffer = Self::fill(frame, &plan)?;
        // SAFETY: the window's size read; the transaction sets our child surface's buffer (referenced by the
        // transaction: ours released after), its geometry, data space and metadata.
        unsafe {
            let (ww, wh) = (ANativeWindow_getWidth(self.window), ANativeWindow_getHeight(self.window));
            let t = Transaction::new()?;
            let (x, y, w, h) = plan.source;
            let source = ARect { left: x, top: y, right: x + w, bottom: y + h };
            let destination = ARect { left: 0, top: 0, right: ww.max(1), bottom: wh.max(1) };
            ASurfaceTransaction_setBuffer(t.0, self.control, buffer, -1);
            ASurfaceTransaction_setGeometry(t.0, self.control, &source, &destination, plan.transform);
            ASurfaceTransaction_setBufferDataSpace(t.0, self.control, plan.dataspace);
            if let Some(h) = plan.hdr {
                let xy = |(x, y): (f32, f32)| AColorXy { x, y };
                let mastering = AHdrMetadataSmpte2086 {
                    red: xy(h.red),
                    green: xy(h.green),
                    blue: xy(h.blue),
                    white: xy(h.white),
                    max_luminance: h.max_mastering_luminance,
                    min_luminance: h.min_mastering_luminance,
                };
                let light = AHdrMetadataCta8613 {
                    max_content_light_level: h.max_content_light_level,
                    max_frame_average_light_level: h.max_frame_average_light_level,
                };
                let has_mastering = h.max_mastering_luminance > 0.0;
                ASurfaceTransaction_setHdrMetadata_smpte2086(
                    t.0,
                    self.control,
                    if has_mastering { &mastering } else { std::ptr::null() },
                );
                ASurfaceTransaction_setHdrMetadata_cta861_3(t.0, self.control, &light);
            }
            ASurfaceTransaction_setVisibility(t.0, self.control, 1);
            drop(t);
            AHardwareBuffer_release(buffer);
        }
        Some(())
    }

    /// A new buffer of `plan`'s form holding `frame`.
    fn fill(frame: &GpuVideoFrame, plan: &Plan) -> Option<*mut AHardwareBuffer> {
        let mut buffer = std::ptr::null_mut();
        // SAFETY: a buffer allocated (ours: released by the caller, or here on failure), locked to write and
        // unlocked; the bytes written are within what the lock says each plane spans.
        unsafe {
            if AHardwareBuffer_allocate(&desc(plan.form.hardware_format(), plan.size), &mut buffer) != 0
                || buffer.is_null()
            {
                return None;
            }
            let usage = USAGE_CPU_WRITE_OFTEN;
            let written = match plan.form {
                Form::Yuv420 | Form::P010 => {
                    let mut planes = std::mem::zeroed::<AHardwareBufferPlanes>();
                    if AHardwareBuffer_lockPlanes(buffer, usage, -1, std::ptr::null(), &mut planes) == 0
                        && planes.plane_count >= 3
                    {
                        let (bw, bh) = (plan.size.0 as usize, plan.size.1 as usize);
                        let ps = &planes.planes[..3];
                        // (the planes as offsets into the span from the lowest to the end of the furthest)
                        let base = ps.iter().map(|p| p.data as usize).min().unwrap_or(0);
                        let end = ps
                            .iter()
                            .enumerate()
                            .map(|(i, p)| {
                                let rows = if i == 0 { bh } else { bh / 2 };
                                let cols = if i == 0 { bw } else { bw / 2 };
                                p.data as usize
                                    + (rows - 1) * p.row_stride as usize
                                    + (cols - 1) * p.pixel_stride as usize
                                    + if plan.form == Form::P010 { 2 } else { 1 }
                            })
                            .max()
                            .unwrap_or(base);
                        let out = std::slice::from_raw_parts_mut(base as *mut u8, end - base);
                        let target = |p: &AHardwareBufferPlane| Target {
                            offset: p.data as usize - base,
                            pixel_stride: p.pixel_stride as usize,
                            row_stride: p.row_stride as usize,
                        };
                        plan::write_420(
                            frame,
                            out,
                            [target(&ps[0]), target(&ps[1]), target(&ps[2])],
                            plan.form == Form::P010,
                            plan.size,
                        );
                        AHardwareBuffer_unlock(buffer, std::ptr::null_mut());
                        true
                    } else {
                        false
                    }
                }
                Form::Rgba8 | Form::ScRgb => {
                    let mut d = AHardwareBufferDesc::default();
                    super::ffi::AHardwareBuffer_describe(buffer, &mut d);
                    let mut p: *mut c_void = std::ptr::null_mut();
                    if AHardwareBuffer_lock(buffer, usage, -1, std::ptr::null(), &mut p) == 0 && !p.is_null() {
                        let (w, h) = (plan.size.0 as usize, plan.size.1 as usize);
                        let texel = if plan.form == Form::ScRgb { 8 } else { 4 };
                        let pitch = d.stride as usize * texel;
                        let out = std::slice::from_raw_parts_mut(p as *mut u8, pitch * (h - 1) + w * texel);
                        let rows: Option<Vec<u8>> = if plan.form == Form::ScRgb {
                            to_scrgb(frame, SdrTarget::default())
                                .map(|(_, _, px)| px.iter().flat_map(|v| v.to_le_bytes()).collect())
                        } else {
                            to_rgba(frame, SdrTarget::default()).map(|(_, _, px)| px)
                        };
                        if let Some(rows) = &rows {
                            for y in 0..h {
                                out[y * pitch..y * pitch + w * texel]
                                    .copy_from_slice(&rows[y * w * texel..(y + 1) * w * texel]);
                            }
                        }
                        AHardwareBuffer_unlock(buffer, std::ptr::null_mut());
                        rows.is_some()
                    } else {
                        false
                    }
                }
            };
            if !written {
                AHardwareBuffer_release(buffer);
                return None;
            }
        }
        Some(buffer)
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: our child surface taken off the window, then released once.
        unsafe {
            if let Some(t) = Transaction::new() {
                ASurfaceTransaction_reparent(t.0, self.control, std::ptr::null_mut());
            }
            ASurfaceControl_release(self.control);
        }
    }
}

/// A SurfaceView's window and the layer KompozR's decoders' frames go to in it, made at the first frame.
pub struct LayerHolder {
    window: *mut ANativeWindow,
    layer: Option<Layer>,
}

// SAFETY: ANativeWindow and ASurfaceControl references are thread-safe; the holder is used under a mutex.
unsafe impl Send for LayerHolder {}

impl LayerHolder {
    /// A holder of `window` (referenced while it lives).
    pub fn new(window: *mut ANativeWindow) -> LayerHolder {
        // SAFETY: a live window, referenced (released when dropped).
        unsafe { ANativeWindow_acquire(window) };
        LayerHolder { window, layer: None }
    }

    /// Shows `frame` (the layer made first if there is none).
    pub fn show(&mut self, frame: &Arc<GpuVideoFrame>) {
        if self.layer.is_none() {
            self.layer = Layer::new(self.window);
        }
        if let Some(layer) = &self.layer {
            let _ = layer.show(frame);
        }
    }

    /// Another reference to the window.
    pub fn window(&self) -> Window {
        // SAFETY: a live window (ours), referenced again for the new owner.
        unsafe { ANativeWindow_acquire(self.window) };
        Window(self.window)
    }

    /// Takes the layer away (the window's own content shows again).
    pub fn hide(&mut self) {
        self.layer = None;
    }
}

impl Drop for LayerHolder {
    fn drop(&mut self) {
        self.layer = None;
        // SAFETY: our reference, released once.
        unsafe { ANativeWindow_release(self.window) };
    }
}

/// A holder of a Surface's window (`surface`: a live `android.view.Surface`).
pub fn holder_of_surface(env: &super::super::jni::Env<'_>, surface: super::super::jni::JObject) -> Option<LayerHolder> {
    let window = Window::from_surface(env, surface)?;
    Some(LayerHolder::new(window.0))
}

/// A sink for a session's output: its frames shown in `holder`'s layer.
pub fn sink(holder: Arc<std::sync::Mutex<LayerHolder>>) -> kompoz_media_engine::VideoSink {
    Arc::new(move |frame: &Arc<GpuVideoFrame>| {
        holder.lock().unwrap_or_else(|e| e.into_inner()).show(frame);
    })
}
