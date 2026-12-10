//! (stage 18) Frames KompozR's own decoders decoded, shown in a native SurfaceView's layer: a child surface of the
//! view's window (`ASurfaceControl_createFromWindow`), each frame in a hardware buffer of a pool (reused once the
//! compositor lets go of it: the transaction's release fence; the pool grows to what the queue needs, six at most)
//! and shown with its data space and HDR metadata (`ASurfaceTransaction`, Android 10: the app's minimum) —
//! [`video_layer_plan`](super::super::video_layer_plan) says how. A frame the compositor can take as decoded is
//! copied into a YCbCr buffer; any other — colours no data space names, other layouts and depths, a colour
//! transform's or the video effects' LUT, HDR whose scenes the compositor would tone map alike — is drawn into an
//! RGB buffer by KompozR's renderer on the GPU (a Vulkan device of the layers' importing the buffers:
//! `kompoz_gpu::video_layer`), as it draws video in the window, or made by the CPU's model where there is no GPU.
//! Each frame's dynamic HDR metadata (HDR10+, Dolby Vision's level 1) has no way to the compositor in the NDK: it
//! goes as the frame's MaxCLL and MaxFALL (before Android 14 on an HDR display), or the renderer tone maps each
//! scene itself — to SDR white on an SDR display, to the display's headroom now in extended range on Android 14
//! (`setExtendedRangeBrightness`, asking for the content's); Android 15 is told the headroom HDR content wants
//! (`setDesiredHdrHeadroom`). The layer exists while the frames come: [`LayerHolder::hide`] takes it away (another
//! decoder draws into the window then).

use super::super::video_layer_plan::{self as plan, Caps, Fill, Form, Plan, Target};
use super::ffi::{
    AHardwareBuffer, AHardwareBufferDesc, ANativeWindow, ANativeWindow_acquire, ANativeWindow_release, Window,
};
use kompoz_gpu::device::{ExternalTarget, Format};
use kompoz_gpu::video_layer::{LayerDraw, VideoLayerRenderer};
use kompoz_gpu::{HdrEncoding, VideoTarget};
use kompoz_graphics::video::GpuVideoFrame;
use kompoz_graphics::video::cpu::{SdrTarget, to_rgba, to_scrgb};
use std::ffi::{c_char, c_int, c_void};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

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
const USAGE_GPU_COLOR_OUTPUT: u64 = 0x200;
const USAGE_COMPOSER_OVERLAY: u64 = 0x800;

/// The most buffers a layer's pool holds (the one shown, the ones the compositor has queued, the one filled).
const MOST_BUFFERS: usize = 6;

#[repr(C)]
pub struct ASurfaceTransactionStats {
    _p: [u8; 0],
}

type OnComplete = unsafe extern "C" fn(context: *mut c_void, stats: *mut ASurfaceTransactionStats);

#[link(name = "android")]
unsafe extern "C" {
    fn ASurfaceControl_createFromWindow(parent: *mut ANativeWindow, name: *const c_char) -> *mut ASurfaceControl;
    fn ASurfaceControl_release(control: *mut ASurfaceControl);
    fn ASurfaceTransaction_create() -> *mut ASurfaceTransaction;
    fn ASurfaceTransaction_delete(t: *mut ASurfaceTransaction);
    fn ASurfaceTransaction_apply(t: *mut ASurfaceTransaction);
    fn ASurfaceTransaction_reparent(t: *mut ASurfaceTransaction, c: *mut ASurfaceControl, parent: *mut ASurfaceControl);
    fn ASurfaceTransaction_setOnComplete(t: *mut ASurfaceTransaction, context: *mut c_void, done: OnComplete);
    fn ASurfaceTransactionStats_getPreviousReleaseFenceFd(
        stats: *mut ASurfaceTransactionStats,
        c: *mut ASurfaceControl,
    ) -> c_int;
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

/// What a buffer is made for: its format, size and who fills it (the GPU draws, the CPU writes).
type Key = (u32, (u32, u32), bool);

fn desc((format, (width, height), gpu): Key) -> AHardwareBufferDesc {
    let fill = if gpu { USAGE_GPU_COLOR_OUTPUT } else { USAGE_CPU_WRITE_OFTEN };
    AHardwareBufferDesc {
        width,
        height,
        layers: 1,
        format,
        usage: fill | USAGE_GPU_SAMPLED_IMAGE | USAGE_COMPOSER_OVERLAY,
        ..AHardwareBufferDesc::default()
    }
}

// Android 14's and 15's, looked up (the app's minimum is 10).
type SetExtendedRange = unsafe extern "C" fn(*mut ASurfaceTransaction, *mut ASurfaceControl, f32, f32);
type SetDesiredHeadroom = unsafe extern "C" fn(*mut ASurfaceTransaction, *mut ASurfaceControl, f32);

struct Later {
    extended_range: Option<SetExtendedRange>,
    desired_headroom: Option<SetDesiredHeadroom>,
}

fn later() -> &'static Later {
    static LATER: OnceLock<Later> = OnceLock::new();
    LATER.get_or_init(|| {
        // SAFETY: symbols of libandroid looked up by name; each, where found, has the NDK's declared type.
        unsafe {
            let find = |name: &std::ffi::CStr| {
                let f = libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr());
                (!f.is_null()).then_some(f)
            };
            Later {
                extended_range: find(c"ASurfaceTransaction_setExtendedRangeBrightness")
                    .map(|f| std::mem::transmute::<*mut c_void, SetExtendedRange>(f)),
                desired_headroom: find(c"ASurfaceTransaction_setDesiredHdrHeadroom")
                    .map(|f| std::mem::transmute::<*mut c_void, SetDesiredHeadroom>(f)),
            }
        }
    })
}

/// The layers' renderer (made once, at the first layer; none without a GPU to draw with), and whether drawing into
/// a layer's buffer failed (the CPU makes the RGB frames from then on).
fn renderer() -> Option<&'static VideoLayerRenderer> {
    static RENDERER: OnceLock<Option<VideoLayerRenderer>> = OnceLock::new();
    RENDERER.get_or_init(VideoLayerRenderer::spawn).as_ref().filter(|_| !GPU_FAILED.load(Ordering::Relaxed))
}

static GPU_FAILED: AtomicBool = AtomicBool::new(false);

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

/// A buffer of the pool: what it is made for, whether it is out (being filled, queued or shown), and the fence the
/// compositor signals once it no longer reads it (-1: none).
struct Pooled {
    buffer: usize,
    key: Key,
    out: bool,
    fence: c_int,
}

/// A layer's buffers (shared with the transactions' completions, which give them back).
#[derive(Default)]
struct Pool(Mutex<Vec<Pooled>>);

impl Pool {
    /// A buffer for `key`: one given back (its release fence waited for), or a new one while there are fewer than
    /// [`MOST_BUFFERS`]; none while all are out (the compositor is behind: the frame is dropped). Buffers made for
    /// another key that are back go (the frames' size or form changed).
    fn take(&self, key: Key) -> Option<*mut AHardwareBuffer> {
        let mut gone = Vec::new();
        let taken = {
            let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
            all.retain(|p| {
                let stale = p.key != key && !p.out;
                if stale {
                    gone.push((p.buffer, p.key, p.fence));
                }
                !stale
            });
            let free = all.iter().position(|p| p.key == key && !p.out);
            match free {
                Some(i) => {
                    let p = &mut all[i];
                    p.out = true;
                    Some((p.buffer, std::mem::replace(&mut p.fence, -1)))
                }
                None if all.len() < MOST_BUFFERS => {
                    let mut buffer = std::ptr::null_mut();
                    // SAFETY: a buffer allocated, the pool's reference (released when it goes).
                    let made = unsafe { AHardwareBuffer_allocate(&desc(key), &mut buffer) } == 0 && !buffer.is_null();
                    made.then(|| {
                        all.push(Pooled { buffer: buffer as usize, key, out: true, fence: -1 });
                        (buffer as usize, -1)
                    })
                }
                None => None,
            }
        };
        for (buffer, key, fence) in gone {
            release(buffer, key, fence);
        }
        let (buffer, fence) = taken?;
        wait(fence);
        Some(buffer as *mut AHardwareBuffer)
    }

    /// `buffer` back, the compositor done with it once `fence` signals.
    fn give_back(&self, buffer: usize, fence: c_int) {
        let mut all = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match all.iter_mut().find(|p| p.buffer == buffer) {
            Some(p) => {
                close(std::mem::replace(&mut p.fence, fence));
                p.out = false;
            }
            None => close(fence),
        }
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        for p in std::mem::take(self.0.get_mut().unwrap_or_else(|e| e.into_inner())) {
            release(p.buffer, p.key, p.fence);
        }
    }
}

/// A pool's buffer let go of: the renderer's import first (the compositor keeps a reference of its own while it
/// still shows it).
fn release(buffer: usize, key: Key, fence: c_int) {
    close(fence);
    if key.2
        && let Some(r) = renderer()
    {
        r.forget(ExternalTarget::HardwareBuffer(buffer));
    }
    // SAFETY: the pool's reference, released once.
    unsafe { AHardwareBuffer_release(buffer as *mut AHardwareBuffer) };
}

/// Waits (a while at most) for a release fence, then closes it.
fn wait(fence: c_int) {
    if fence < 0 {
        return;
    }
    let mut fd = libc::pollfd { fd: fence, events: libc::POLLIN, revents: 0 };
    // SAFETY: a fence fd of ours, polled then closed.
    unsafe { libc::poll(&mut fd, 1, 200) };
    close(fence);
}

fn close(fd: c_int) {
    if fd >= 0 {
        // SAFETY: an fd of ours, closed once.
        unsafe { libc::close(fd) };
    }
}

/// What a transaction's completion gives back: the buffer it replaced on the screen.
struct Completion {
    pool: Arc<Pool>,
    control: *mut ASurfaceControl,
    previous: usize,
}

unsafe extern "C" fn completed(context: *mut c_void, stats: *mut ASurfaceTransactionStats) {
    // SAFETY: the context is the Box made for this transaction, taken back once (the completion runs once).
    let done = unsafe { Box::from_raw(context as *mut Completion) };
    if done.previous != 0 {
        // SAFETY: the stats of this transaction, which set our surface's buffer; the fence (ours) closed by the pool.
        let fence = unsafe { ASurfaceTransactionStats_getPreviousReleaseFenceFd(stats, done.control) };
        done.pool.give_back(done.previous, fence);
    }
}

/// The child surface frames are shown in.
struct Layer {
    control: *mut ASurfaceControl,
    window: *mut ANativeWindow,
    /// Whether P010 buffers the CPU writes can be had here.
    p010: bool,
    pool: Arc<Pool>,
    /// The buffer on the screen (given back when the next one replaces it).
    shown: usize,
}

impl Layer {
    fn new(window: *mut ANativeWindow) -> Option<Layer> {
        // SAFETY: a live window (the holder's reference); the child surface ours, released when dropped.
        let control = unsafe { ASurfaceControl_createFromWindow(window, c"kompoz-video".as_ptr()) };
        if control.is_null() {
            return None;
        }
        // SAFETY: a description read.
        let p010 = unsafe { AHardwareBuffer_isSupported(&desc((plan::FORMAT_P010, (64, 64), false))) } != 0;
        Some(Layer { control, window, p010, pool: Arc::default(), shown: 0 })
    }

    fn caps(&self, gpu: bool) -> Caps {
        let (display_hdr, headroom) = plan::display();
        Caps { p010: self.p010, gpu, api: super::super::ndk::api_level(), display_hdr, headroom }
    }

    /// `frame` in a buffer of the pool, shown.
    fn show(&mut self, frame: &Arc<GpuVideoFrame>) -> Option<()> {
        let mut made = plan::plan(frame, &self.caps(renderer().is_some()))?;
        let mut buffer = self.fill(frame, &made);
        if buffer == Err(true) && made.fill == Fill::Gpu {
            // (the GPU couldn't draw into the buffer: the CPU's from now on)
            GPU_FAILED.store(true, Ordering::Relaxed);
            made = plan::plan(frame, &self.caps(false))?;
            buffer = self.fill(frame, &made);
        }
        let plan = made;
        // (none free: the compositor is behind, the frame dropped)
        let buffer = buffer.ok()?;
        // SAFETY: the window's size read; the transaction sets our child surface's buffer (referenced by the
        // transaction; the pool's own reference kept), its geometry, data space and metadata; its completion
        // gives the buffer it replaces back to the pool (the context taken back there).
        unsafe {
            let (ww, wh) = (ANativeWindow_getWidth(self.window), ANativeWindow_getHeight(self.window));
            let t = Transaction::new()?;
            let (x, y, w, h) = plan.source;
            let source = ARect { left: x, top: y, right: x + w, bottom: y + h };
            let destination = ARect { left: 0, top: 0, right: ww.max(1), bottom: wh.max(1) };
            ASurfaceTransaction_setBuffer(t.0, self.control, buffer, -1);
            ASurfaceTransaction_setGeometry(t.0, self.control, &source, &destination, plan.transform);
            ASurfaceTransaction_setBufferDataSpace(t.0, self.control, plan.dataspace);
            Self::tell_hdr(&t, self.control, &plan);
            ASurfaceTransaction_setVisibility(t.0, self.control, 1);
            let previous = std::mem::replace(&mut self.shown, buffer as usize);
            let done = Box::new(Completion { pool: self.pool.clone(), control: self.control, previous });
            ASurfaceTransaction_setOnComplete(t.0, Box::into_raw(done) as *mut c_void, completed);
        }
        Some(())
    }

    /// The frame's HDR told to the compositor: HDR10's metadata (a scene's peak and average as MaxCLL and MaxFALL),
    /// the extended range's ratios (Android 14), the headroom wanted (Android 15); cleared for others.
    ///
    /// # Safety
    /// `t` and `control` are live.
    unsafe fn tell_hdr(t: &Transaction, control: *mut ASurfaceControl, plan: &Plan) {
        // SAFETY: the caller's transaction and surface; the metadata read during the calls.
        unsafe {
            match plan.hdr {
                Some(h) => {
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
                        control,
                        if has_mastering { &mastering } else { std::ptr::null() },
                    );
                    ASurfaceTransaction_setHdrMetadata_cta861_3(t.0, control, &light);
                }
                None => {
                    ASurfaceTransaction_setHdrMetadata_smpte2086(t.0, control, std::ptr::null());
                    ASurfaceTransaction_setHdrMetadata_cta861_3(t.0, control, std::ptr::null());
                }
            }
            let later = later();
            if let Some(set) = later.extended_range {
                let (current, desired) = plan.extended.unwrap_or((1.0, 1.0));
                set(t.0, control, current, desired);
            }
            if let Some(set) = later.desired_headroom {
                set(t.0, control, plan.desired_headroom.unwrap_or(0.0));
            }
        }
    }

    /// A buffer of the pool holding `frame` as `plan` says; else whether it couldn't be filled (true: given back) or
    /// no buffer was free (false).
    fn fill(&self, frame: &Arc<GpuVideoFrame>, plan: &Plan) -> Result<*mut AHardwareBuffer, bool> {
        let key = (plan.form.hardware_format(), plan.size, plan.fill == Fill::Gpu);
        let buffer = self.pool.take(key).ok_or(false)?;
        let written = match plan.fill {
            Fill::Gpu => Self::draw(frame, plan, buffer),
            // SAFETY: a buffer of the pool, out (ours alone until shown).
            _ => unsafe { Self::write(frame, plan, buffer) },
        };
        if !written {
            self.pool.give_back(buffer as usize, -1);
            return Err(true);
        }
        Ok(buffer)
    }

    /// The renderer draws `frame` into `buffer` (the GPU done before it returns).
    fn draw(frame: &Arc<GpuVideoFrame>, plan: &Plan, buffer: *mut AHardwareBuffer) -> bool {
        let Some(r) = renderer() else { return false };
        let size = (plan.size.0 as i32, plan.size.1 as i32);
        let white = plan::SDR_WHITE;
        let hdr = VideoTarget {
            hdr: true,
            sdr_white_nits: white,
            peak_nits: plan.peak_nits,
            headroom: plan.peak_nits / white,
            wide_gamut: false,
        };
        let (video, encoding, format) = match plan.form {
            Form::ScRgb => (hdr, Some(HdrEncoding::ScRgb), Format::Rgba16f),
            Form::Extended => (hdr, Some(HdrEncoding::ExtendedLinear), Format::Rgba16f),
            _ => (VideoTarget::default(), None, Format::Rgba8),
        };
        let how = LayerDraw { rect: [0.0, 0.0, size.0 as f32, size.1 as f32], video, encoding };
        r.draw(frame, ExternalTarget::HardwareBuffer(buffer as usize), size, format, how)
    }

    /// The CPU writes `frame` into `buffer`: its samples (the YCbCr forms) or the CPU's model's RGB.
    ///
    /// # Safety
    /// `buffer` is a live buffer of `plan`'s form and size, nobody else's while it is written.
    unsafe fn write(frame: &GpuVideoFrame, plan: &Plan, buffer: *mut AHardwareBuffer) -> bool {
        let usage = USAGE_CPU_WRITE_OFTEN;
        // SAFETY: the buffer locked to write and unlocked; the bytes written are within what the lock says each
        // plane spans.
        unsafe {
            match plan.form {
                Form::Yuv420 | Form::P010 => {
                    let mut planes = std::mem::zeroed::<AHardwareBufferPlanes>();
                    if AHardwareBuffer_lockPlanes(buffer, usage, -1, std::ptr::null(), &mut planes) != 0 {
                        return false;
                    }
                    if planes.plane_count < 3 {
                        AHardwareBuffer_unlock(buffer, std::ptr::null_mut());
                        return false;
                    }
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
                }
                Form::Rgba8 | Form::ScRgb | Form::Extended => {
                    let mut d = AHardwareBufferDesc::default();
                    super::ffi::AHardwareBuffer_describe(buffer, &mut d);
                    let mut p: *mut c_void = std::ptr::null_mut();
                    if AHardwareBuffer_lock(buffer, usage, -1, std::ptr::null(), &mut p) != 0 || p.is_null() {
                        return false;
                    }
                    let (w, h) = (plan.size.0 as usize, plan.size.1 as usize);
                    let texel = if plan.form == Form::Rgba8 { 4 } else { 8 };
                    let pitch = d.stride as usize * texel;
                    let out = std::slice::from_raw_parts_mut(p as *mut u8, pitch * (h - 1) + w * texel);
                    let rows: Option<Vec<u8>> = if plan.form == Form::Rgba8 {
                        to_rgba(frame, SdrTarget::default()).map(|(_, _, px)| px)
                    } else {
                        to_scrgb(frame, SdrTarget::default())
                            .map(|(_, _, px)| px.iter().flat_map(|v| v.to_le_bytes()).collect())
                    };
                    if let Some(rows) = &rows {
                        for y in 0..h {
                            out[y * pitch..y * pitch + w * texel]
                                .copy_from_slice(&rows[y * w * texel..(y + 1) * w * texel]);
                        }
                    }
                    AHardwareBuffer_unlock(buffer, std::ptr::null_mut());
                    rows.is_some()
                }
            }
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        // SAFETY: our child surface taken off the window, then released once (the pool's buffers go once the last
        // transaction's completion lets go of it).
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
        if let Some(layer) = self.layer.as_mut() {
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
