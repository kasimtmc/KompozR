//! mpv's render API (render.h) on a thread of its own: a render context of the instance drawing its video into a
//! target ([`Target`]) whenever mpv says a frame is due (its update callback) or the target changes — frames for
//! KompozR to composite (Linux: OpenGL into dmabufs the renderer imports, else OpenGL read back, else mpv's
//! software renderer; elsewhere the software renderer), or a surface of the system's (Wayland: an EGL window
//! surface in a subsurface). The thread makes the target and the context, and frees both before it ends (the
//! context first, as render.h asks); the UI thread tells it the size and place, and takes the frames
//! ([`RenderThread::poll_frame`]).

use crate::client::Mpv;
use crate::ffi::{self, mpv_render_context, mpv_render_param};
use kompoz_graphics::video::{
    ColorRange, GpuVideoFrame, PlaneBytes, PlaneLayout, VideoBuffer, VideoColor, VideoPixelFormat,
};
use parking_lot::{Condvar, Mutex};
use std::ffi::c_void;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::task::{Poll, Waker};
use std::thread::JoinHandle;
use std::time::Duration;

/// Where a render thread draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TargetKind {
    /// Frames KompozR draws as its content.
    Frames,
    /// (Linux) A Wayland native layer's surface (libwayland's `wl_display *` and the layer's `wl_surface *`): an EGL
    /// window surface in a subsurface of it.
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Wayland { display: usize, surface: usize },
}

/// Where the picture goes, as the UI last told it: its size (px) and, for a native layer, the part that shows
/// (px, from its top left) and the layer's size in its own units (Wayland's points).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Placement {
    pub width: i32,
    pub height: i32,
    pub visible: (i32, i32, i32, i32),
    pub layer: (i32, i32),
}

/// What the UI and the thread share.
pub(crate) struct Control {
    pub stop: bool,
    /// mpv asked for an update (its callback), not handled yet.
    pub update: bool,
    /// The placement changed since the thread last drew.
    pub moved: bool,
    pub placement: Placement,
    /// The newest frame for the UI, and a count of them.
    pub frame: Option<Arc<GpuVideoFrame>>,
    pub generation: u64,
    pub waker: Option<Waker>,
    /// What the thread draws with (`"OpenGL (dmabuf)"`…), once it started; why it couldn't, where it couldn't.
    pub backend: Option<Result<String, String>>,
}

pub(crate) struct Shared {
    pub control: Mutex<Control>,
    pub signal: Condvar,
}

impl Shared {
    pub(crate) fn new() -> Arc<Shared> {
        Arc::new(Shared {
            control: Mutex::new(Control {
                stop: false,
                update: true,
                moved: true,
                placement: Placement::default(),
                frame: None,
                generation: 0,
                waker: None,
                backend: None,
            }),
            signal: Condvar::new(),
        })
    }

    fn notify(&self) {
        self.signal.notify_all();
    }

    pub(crate) fn wake_ui(control: &mut Control) {
        if let Some(w) = control.waker.take() {
            w.wake();
        }
    }
}

/// A render thread of an instance (stopped and joined as it is dropped, its context and target freed there).
pub(crate) struct RenderThread {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// What a target draws a frame into (its own: the thread makes it, its GL context current there).
pub(crate) trait Target {
    /// What it is, in words (the backend shown to the app).
    fn name(&self) -> String;
    /// The parameters its render context is made with (API type, GL's init parameters…), alive while it lives.
    fn create_params(&mut self) -> Vec<mpv_render_param>;
    /// Draws mpv's current picture at `placement` through `render` (the context's render call, given the target's
    /// parameters), what came of it.
    fn draw(&mut self, placement: &Placement, render: &mut dyn FnMut(&mut [mpv_render_param]) -> bool) -> Drawn;
}

pub(crate) enum Drawn {
    /// A frame for KompozR.
    Frame(Arc<GpuVideoFrame>),
    /// Shown by the system (a native layer's surface).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Presented,
    /// Nothing now: every buffer is in use (drawn again when one is let go of).
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    Busy,
    /// Nothing (no size yet; a failure the next draw may not have).
    Nothing,
}

/// The ids of buffers handed to the renderer (`GpuVideoFrame::buffer_id`): never the same twice, apart from every
/// other source's (the renderer keeps an import by its id).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub(crate) fn next_buffer_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    0x6d70_7600_0000_0000 | NEXT.fetch_add(1, Ordering::Relaxed)
}

/// The colours of mpv's RGB output (full range, BT.709's primaries and transfer: SDR, sRGB-like).
pub(crate) fn rgb_color() -> VideoColor {
    VideoColor { range: ColorRange::Full, ..VideoColor::BT709 }
}

impl RenderThread {
    /// Starts drawing `mpv`'s video into a target of `kind` (made on the thread: the first of the platform's that
    /// works).
    pub(crate) fn start(mpv: Mpv, kind: TargetKind) -> RenderThread {
        let shared = Shared::new();
        let s = shared.clone();
        let thread = std::thread::Builder::new()
            .name("kompoz-mpv-render".into())
            .spawn(move || run(mpv, kind, s))
            .map_err(|e| {
                let mut c = shared.control.lock();
                c.backend = Some(Err(format!("no render thread: {e}")));
            })
            .ok();
        RenderThread { shared, thread }
    }

    /// Where the picture goes now (drawn again there).
    pub(crate) fn place(&self, placement: Placement) {
        let mut c = self.shared.control.lock();
        if c.placement != placement {
            c.placement = placement;
            c.moved = true;
            self.shared.notify();
        }
    }

    /// The newest frame once it is past `seen` (its generation; none: taken already), the waker woken then.
    pub(crate) fn poll_frame(&self, seen: u64, waker: &Waker) -> Poll<(u64, Option<Arc<GpuVideoFrame>>)> {
        let mut c = self.shared.control.lock();
        if c.generation != seen {
            Poll::Ready((c.generation, c.frame.take()))
        } else {
            c.waker = Some(waker.clone());
            Poll::Pending
        }
    }

    /// What the thread draws with, once it knows (a frame's generation is counted then too); why it can't.
    pub(crate) fn backend(&self) -> Option<Result<String, String>> {
        self.shared.control.lock().backend.clone()
    }
}

impl Drop for RenderThread {
    fn drop(&mut self) {
        {
            let mut c = self.shared.control.lock();
            c.stop = true;
            c.frame = None;
        }
        self.shared.notify();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// The context's update callback: mpv wants a frame drawn (on one of mpv's threads: only the flag set).
unsafe extern "C" fn on_update(data: *mut c_void) {
    // SAFETY: the `Shared` the thread gave with it, alive until the context is freed (the thread holds it).
    let shared = unsafe { &*(data as *const Shared) };
    shared.control.lock().update = true;
    shared.notify();
}

/// The targets to try for `kind`, in order (made on this thread).
fn targets(kind: TargetKind, shared: &Arc<Shared>) -> Vec<MakeTarget> {
    let _ = shared;
    match kind {
        TargetKind::Frames => {
            let software: MakeTarget = Box::new(|| Ok(Box::new(SoftwareTarget::new()) as Box<dyn Target>));
            // (Linux: OpenGL into dmabufs, then read back; the software renderer last, and alone elsewhere)
            #[cfg(target_os = "linux")]
            let all = [true, false]
                .into_iter()
                .map(|dmabuf| {
                    let shared = shared.clone();
                    Box::new(move || {
                        crate::gl::FramesTarget::new(dmabuf, shared).map(|t| Box::new(t) as Box<dyn Target>)
                    }) as MakeTarget
                })
                .chain([software])
                .collect();
            #[cfg(not(target_os = "linux"))]
            let all = vec![software];
            all
        }
        #[cfg(target_os = "linux")]
        TargetKind::Wayland { display, surface } => vec![Box::new(move || {
            crate::wayland::WaylandTarget::new(display, surface).map(|t| Box::new(t) as Box<dyn Target>)
        })],
        #[cfg(not(target_os = "linux"))]
        TargetKind::Wayland { .. } => vec![Box::new(|| Err("Wayland is Linux's".into()))],
    }
}

/// Makes a target (on the render thread, only when the ones before it failed: each makes its GL context current).
type MakeTarget = Box<dyn FnOnce() -> Result<Box<dyn Target>, String>>;

/// The thread: a target and a context made (the first target whose context mpv makes), then frames drawn as mpv
/// and the UI ask, until told to stop.
fn run(mpv: Mpv, kind: TargetKind, shared: Arc<Shared>) {
    let api = mpv.api();
    let mut failures = Vec::new();
    let mut made: Option<(Box<dyn Target>, *mut mpv_render_context)> = None;
    for make in targets(kind, &shared) {
        let mut target = match make() {
            Ok(t) => t,
            Err(why) => {
                failures.push(why);
                continue;
            }
        };
        let mut params = target.create_params();
        params.push(mpv_render_param::END);
        let mut ctx: *mut mpv_render_context = std::ptr::null_mut();
        // SAFETY: a live handle; parameters alive for the call (the target keeps what they point to).
        let code = unsafe { (api.render_context_create)(&mut ctx, mpv.handle(), params.as_mut_ptr()) };
        if code < 0 || ctx.is_null() {
            let why = mpv.check(code).err().map_or("no context".into(), |e| e.message());
            failures.push(format!("{}: {why}", target.name()));
            continue;
        }
        made = Some((target, ctx));
        break;
    }
    let Some((mut target, ctx)) = made else {
        let mut c = shared.control.lock();
        c.backend = Some(Err(failures.join("; ")));
        c.generation += 1; // (the UI woken to read it)
        Shared::wake_ui(&mut c);
        return;
    };
    {
        let mut c = shared.control.lock();
        c.backend = Some(Ok(target.name()));
        c.generation += 1;
        Shared::wake_ui(&mut c);
    }
    // SAFETY: the context made above; `shared` outlives it (held by this thread until after the context is freed).
    unsafe {
        (api.render_context_set_update_callback)(ctx, Some(on_update), Arc::as_ptr(&shared) as *mut c_void);
    }
    // mpv's video output: the render API's now that its context is there (mpv makes it again: the video shows).
    // Asynchronously, as every call of this thread's: mpv's core may wait for it to draw.
    let _ = mpv.set_property_async(0, "vo", "libmpv");
    let mut busy = false;
    loop {
        let (placement, draw) = {
            let mut c = shared.control.lock();
            loop {
                if c.stop {
                    break;
                }
                if c.update || c.moved {
                    break;
                }
                // (a buffer let go of: tried again; also now and then, should a release have been missed)
                if busy {
                    let _ = shared.signal.wait_for(&mut c, Duration::from_millis(20));
                    break;
                } else {
                    shared.signal.wait(&mut c);
                }
            }
            if c.stop {
                break;
            }
            let update = std::mem::take(&mut c.update);
            let moved = std::mem::take(&mut c.moved);
            (c.placement, update || moved || busy)
        };
        // SAFETY: the context, on its thread.
        let flags = unsafe { (api.render_context_update)(ctx) };
        if flags & ffi::MPV_RENDER_UPDATE_FRAME == 0 && !draw {
            continue;
        }
        let mut render = |params: &mut [mpv_render_param]| {
            // SAFETY: the context, on its thread; parameters (END-terminated by the target) alive for the call.
            unsafe { (api.render_context_render)(ctx, params.as_mut_ptr()) >= 0 }
        };
        busy = false;
        match target.draw(&placement, &mut render) {
            Drawn::Frame(frame) => {
                let mut c = shared.control.lock();
                c.frame = Some(frame);
                c.generation += 1;
                Shared::wake_ui(&mut c);
                drop(c);
                // SAFETY: the context, on its thread.
                unsafe { (api.render_context_report_swap)(ctx) };
            }
            // SAFETY: as above.
            Drawn::Presented => unsafe { (api.render_context_report_swap)(ctx) },
            Drawn::Busy => busy = true,
            Drawn::Nothing => {}
        }
    }
    // The context freed — once, on its thread, before the target (its GL context) goes: mpv's video output with it
    // (mpv takes it down itself, waiting for nothing of this thread's). Then no output (the video plays on without
    // a picture; the next context's `libmpv` a change mpv makes the output again for), asked asynchronously.
    // SAFETY: as above.
    unsafe { (api.render_context_free)(ctx) };
    let _ = mpv.set_property_async(0, "vo", "null");
    drop(target);
    let mut c = shared.control.lock();
    c.frame = None;
}

// ---- Buffers in memory ----------------------------------------------------------------------------------------------

/// Pixel memory frames are in (mpv's software renderer's, a read back's), aligned to 64 bytes as mpv's software
/// renderer likes it: given back to its pool when the frame holding it is dropped.
pub(crate) struct Pool {
    free: Arc<Mutex<Vec<Vec<u8>>>>,
}

pub(crate) struct Pooled {
    data: Vec<u8>,
    free: Arc<Mutex<Vec<Vec<u8>>>>,
}

impl AsRef<[u8]> for Pooled {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

impl Drop for Pooled {
    fn drop(&mut self) {
        let mut free = self.free.lock();
        if free.len() < 4 {
            free.push(std::mem::take(&mut self.data));
        }
    }
}

impl Pool {
    pub(crate) fn new() -> Pool {
        Pool { free: Arc::new(Mutex::new(Vec::new())) }
    }

    /// Memory for `height` rows of `stride` bytes and where they start in it (64-byte aligned), zeroed the first
    /// time.
    pub(crate) fn take(&self, stride: usize, height: usize) -> (Pooled, usize) {
        let len = stride * height + 64;
        let mut data = self.free.lock().pop().unwrap_or_default();
        data.resize(len, 0);
        let offset = data.as_ptr().align_offset(64).min(63);
        (Pooled { data, free: self.free.clone() }, offset)
    }
}

impl Pooled {
    pub(crate) fn bytes_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }
}

/// A frame of RGBA rows in pooled memory.
pub(crate) fn memory_frame(width: i32, height: i32, bytes: Pooled, offset: usize, stride: usize) -> GpuVideoFrame {
    let data: PlaneBytes = Box::new(bytes);
    GpuVideoFrame::new(
        width,
        height,
        VideoPixelFormat::Rgba8,
        rgb_color(),
        VideoBuffer::Planes { data, planes: vec![PlaneLayout { offset, stride }] },
        None,
    )
}

/// The row pitch of RGBA rows `width` wide, a multiple of 64 bytes.
pub(crate) fn aligned_stride(width: i32) -> usize {
    (width.max(1) as usize * 4).div_ceil(64) * 64
}

// ---- mpv's software renderer ----------------------------------------------------------------------------------------

/// mpv's software renderer (`MPV_RENDER_API_TYPE_SW`): RGB0 rows in memory, uploaded by KompozR's renderer — every
/// platform's (libswscale or zimg scale and convert on the CPU: dearer than the GPU's, the one way without GL).
pub(crate) struct SoftwareTarget {
    pool: Pool,
}

impl SoftwareTarget {
    pub(crate) fn new() -> SoftwareTarget {
        SoftwareTarget { pool: Pool::new() }
    }
}

impl Target for SoftwareTarget {
    fn name(&self) -> String {
        "mpv's software renderer".into()
    }

    fn create_params(&mut self) -> Vec<mpv_render_param> {
        vec![mpv_render_param {
            type_: ffi::MPV_RENDER_PARAM_API_TYPE,
            data: ffi::MPV_RENDER_API_TYPE_SW.as_ptr() as *mut c_void,
        }]
    }

    fn draw(&mut self, placement: &Placement, render: &mut dyn FnMut(&mut [mpv_render_param]) -> bool) -> Drawn {
        let (w, h) = (placement.width, placement.height);
        if w <= 0 || h <= 0 {
            return Drawn::Nothing;
        }
        let stride = aligned_stride(w);
        let (mut bytes, offset) = self.pool.take(stride, h as usize);
        let mut size = [w, h];
        let mut pitch: usize = stride;
        let pixels = bytes.bytes_mut()[offset..].as_mut_ptr();
        let mut params = [
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_SW_SIZE, data: size.as_mut_ptr().cast() },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_SW_FORMAT, data: c"rgb0".as_ptr() as *mut c_void },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_SW_STRIDE, data: (&mut pitch as *mut usize).cast() },
            mpv_render_param { type_: ffi::MPV_RENDER_PARAM_SW_POINTER, data: pixels.cast() },
            mpv_render_param::END,
        ];
        if !render(&mut params) {
            return Drawn::Nothing;
        }
        // (rgb0's fourth byte is undefined, KompozR reads RGBA's alpha: opaque)
        let rows = &mut bytes.bytes_mut()[offset..offset + stride * h as usize];
        for row in rows.chunks_exact_mut(stride) {
            for px in row[..w as usize * 4].as_chunks_mut::<4>().0 {
                px[3] = 255;
            }
        }
        Drawn::Frame(Arc::new(memory_frame(w, h, bytes, offset, stride)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strides_are_64_byte_multiples_and_memory_is_aligned() {
        assert_eq!(aligned_stride(1), 64);
        assert_eq!(aligned_stride(16), 64);
        assert_eq!(aligned_stride(17), 128);
        let pool = Pool::new();
        let (bytes, offset) = pool.take(128, 3);
        assert_eq!((bytes.as_ref().as_ptr() as usize + offset) % 64, 0);
        assert!(bytes.as_ref().len() >= offset + 128 * 3);
        drop(bytes);
        assert_eq!(pool.free.lock().len(), 1, "given back");
    }

    #[test]
    fn buffer_ids_are_never_the_same() {
        let (a, b) = (next_buffer_id(), next_buffer_id());
        assert_ne!(a, b);
        assert_eq!(a >> 40, 0x6d7076);
    }
}
