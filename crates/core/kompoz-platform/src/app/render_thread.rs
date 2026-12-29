//! The render thread (Android's RenderThread, Flutter's raster thread): where the app's renderers, their GPU devices
//! and swapchains live, and where every frame is drawn, submitted and presented, so that the UI thread — composing,
//! laying out, recording the frame's display list, handling input — is never held by GPU work. (The first frame's
//! pipelines, compiled for seconds by the Android emulator's software GPU, held its UI thread past the system's input
//! deadline: an "isn't responding" dialog.)
//!
//! One thread for the app, as Android has one RenderThread a process: every window's renderer is on it (the app's
//! root renderer draws the app's bitmaps, which the windows' renderers read back: on the same thread). Its work comes
//! as jobs, run in order: a frame's ([`draw_frame`]), a bitmap drawn, a texture read back. The core posts a frame
//! and goes on (its display list is a [`DisplayFrame`], shared, not copied), or waits for it where it must (a script's
//! frames, whose screenshots are those of that very frame; a desktop's frames during a resize). What comes back —
//! pixels read back, the frame's times — comes through the window's [`Mailbox`], which wakes the UI thread's loop.
//!
//! Where there are no threads (the web: see tools' design note), or a core is given a device of its own a test made
//! (its state not `Send`), or `KOMPOZ_RENDER_THREAD=0`, the same jobs run at once on the calling thread ("inline").

use super::profile::DrawCounts;
use super::regions::ShownChanges;
use kompoz_gpu::device::{
    self, Backend, Device, Format, GpuFrameTime, IRect, SharedSize, Surface, Texture, TextureUsage,
};
use kompoz_gpu::renderer::RendererBitmaps;
use kompoz_gpu::{HdrEncoding, Renderer, VideoTarget};
use kompoz_graphics::{Color, ImageBitmap, Matrix, Rect, encode_png};
use kompoz_runtime::clock::Instant;
use kompoz_ui::DisplayFrame;
use kompoz_ui::draw::{BitmapRenderer, Picture};
use kompoz_ui::graphics_context::{CornerRadii, GraphicsContext, ShadowLight};
use kompoz_ui::platform::HdrCapabilities;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};

/// A wait for the render thread this long (ms) is logged: the UI thread held.
const SLOW_CALL_MS: u128 = 100;

/// Work for the render thread, on its world.
type Job = Box<dyn FnOnce(&RenderWorld) + Send>;

/// The renderers and what they draw into, by window (the core's number): the render thread's (or, inline, the
/// calling thread's) own.
#[derive(Default)]
pub(super) struct RenderWorld {
    windows: RefCell<HashMap<u64, Rc<WindowGpu>>>,
    /// The window whose renderer draws the app's bitmaps (set on this thread for what reads them back here).
    bitmaps_owner: Cell<Option<u64>>,
}

impl RenderWorld {
    fn window(&self, id: u64) -> Option<Rc<WindowGpu>> {
        self.windows.borrow().get(&id).cloned()
    }
}

/// A window's GPU side: its renderer (and device, swapchain), the kept frame, what each frame shown changed.
pub(super) struct WindowGpu {
    renderer: Rc<RefCell<Renderer>>,
    bitmaps: Rc<RendererBitmaps>,
    state: RefCell<GpuState>,
}

struct GpuState {
    /// The kept frame.
    frame: Option<Texture>,
    shown_changes: ShownChanges,
    /// The drawable's size the device reads: the frame's (as the UI thread recorded it), not the window's now.
    drawable: SharedSize,
    timed: bool,
    /// A frame was shown (the first's report wakes the core: what it looks for after the first frame shown).
    shown_once: bool,
    /// (stage 17 V7) The HDR encoding the window is shown in (none: SDR), and when HDR content was last about.
    hdr: Option<HdrEncoding>,
    /// The last frame's report's.
    hdr_lingering: bool,
    hdr_seen: Option<Instant>,
}

/// How long the window stays in HDR after its HDR content went (a video's surface gone): long enough not to switch
/// back and forth between two videos, or a surface made again.
const HDR_LINGER: std::time::Duration = std::time::Duration::from_secs(2);

// ---- The thread ----------------------------------------------------------------------------------------------------

enum Runner {
    Inline(RenderWorld),
    Thread { jobs: RefCell<Option<mpsc::Sender<Job>>>, thread: RefCell<Option<std::thread::JoinHandle<()>>> },
}

/// The app's last core letting go of the render thread waits for it to end: when this returns the thread's last
/// jobs are done, what was left on it is gone (devices, the bitmaps' renderer) and its function has returned (it is
/// joined). What the system still says of the thread then is the system's: Linux lists a joined thread among the
/// process's tasks for a moment more.
impl Drop for Runner {
    fn drop(&mut self) {
        if let Runner::Thread { jobs, thread } = self {
            // (Its last jobs done — the windows let go of their devices before — then it ends.)
            drop(jobs.get_mut().take());
            if let Some(t) = thread.get_mut().take() {
                let _ = t.join();
            }
        }
    }
}

kompoz_runtime::tls::thread_local! {
    /// The app's render thread, while a core holds it.
    static SHARED: RefCell<Weak<Runner>> = const { RefCell::new(Weak::new()) };
}

/// Where a core's GPU work runs: the app's render thread, or inline.
#[derive(Clone)]
pub(super) struct RenderThread(Rc<Runner>);

impl RenderThread {
    /// The app's render thread (started by the first core that asks; it ends when the last lets go of it); inline
    /// where there are no threads, or `threads` is false (`KOMPOZ_RENDER_THREAD=0`).
    pub(super) fn for_app(threads: bool) -> RenderThread {
        if !threads || cfg!(all(target_family = "wasm", target_os = "unknown")) {
            return RenderThread::inline();
        }
        if let Some(runner) = SHARED.with(|s| s.borrow().upgrade()) {
            return RenderThread(runner);
        }
        let (send, receive) = mpsc::channel::<Job>();
        let thread = std::thread::Builder::new()
            .name("kompoz-render".to_string())
            .spawn(move || {
                let world = RenderWorld::default();
                for job in receive {
                    job(&world);
                }
                // (A window still about at the end — the app's thread ending without letting go —: its device waits
                // for the GPU before it goes.)
                for (_, w) in world.windows.borrow_mut().drain() {
                    if let Ok(mut r) = w.renderer.try_borrow_mut() {
                        r.device_mut().wait_idle();
                    }
                }
                kompoz_ui::draw::set_bitmap_renderer(None);
            })
            .expect("the render thread");
        let runner = Rc::new(Runner::Thread { jobs: RefCell::new(Some(send)), thread: RefCell::new(Some(thread)) });
        SHARED.with(|s| *s.borrow_mut() = Rc::downgrade(&runner));
        RenderThread(runner)
    }

    /// Jobs run at once on the calling thread.
    pub(super) fn inline() -> RenderThread {
        RenderThread(Rc::new(Runner::Inline(RenderWorld::default())))
    }

    /// The render thread's id as the system knows it (Linux's and Android's tid): none inline, or elsewhere.
    pub(super) fn system_id(&self) -> Option<i32> {
        if !self.threaded() {
            return None;
        }
        #[cfg(any(target_os = "linux", target_os = "android"))]
        return Some(self.call(|_| crate::unix::sys::thread_id()));
        #[cfg(not(any(target_os = "linux", target_os = "android")))]
        None
    }

    /// Whether its jobs run on a thread of their own.
    pub(super) fn threaded(&self) -> bool {
        matches!(*self.0, Runner::Thread { .. })
    }

    /// `job` run after those posted before (at once, inline).
    pub(super) fn post(&self, job: impl FnOnce(&RenderWorld) + Send + 'static) {
        match &*self.0 {
            Runner::Inline(world) => job(world),
            Runner::Thread { jobs, .. } => {
                let sent = jobs.borrow().as_ref().map(|s| s.send(Box::new(job)));
                if !matches!(sent, Some(Ok(()))) {
                    panic!("kompoz: the render thread stopped (a panic there: see above)");
                }
            }
        }
    }

    /// `job`'s result, once it ran after those posted before: the caller waits for it. A wait of the UI thread's
    /// longer than [`SLOW_CALL_MS`] is logged with where it was asked for (what held the UI thread: the render
    /// thread busy with a frame's pipelines, say).
    #[track_caller]
    pub(super) fn call<R: Send + 'static>(&self, job: impl FnOnce(&RenderWorld) -> R + Send + 'static) -> R {
        self.call_and(job, true)
    }

    /// The same; a slow wait logged only if `tell` (a frame waited for on purpose — a script's, a resize's — isn't
    /// news; one still waited for after 2 s is).
    #[track_caller]
    fn call_and<R: Send + 'static>(&self, job: impl FnOnce(&RenderWorld) -> R + Send + 'static, tell: bool) -> R {
        if let Runner::Inline(world) = &*self.0 {
            return job(world);
        }
        let asked = std::panic::Location::caller();
        let start = Instant::now();
        let (send, receive) = mpsc::sync_channel(1);
        self.post(move |world| {
            let _ = send.send(job(world));
        });
        // (A wait this long is told while it lasts: a UI thread held for good shows where.)
        let result = match receive.recv_timeout(std::time::Duration::from_secs(2)) {
            Ok(result) => result,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                device::log(&format!("kompoz: render thread: still waiting after 2 s ({asked})"));
                receive.recv().ok()
            }
            .unwrap_or_else(|| panic!("kompoz: the render thread stopped (a panic there: see above)")),
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                panic!("kompoz: the render thread stopped (a panic there: see above)")
            }
        };
        let waited = start.elapsed().as_millis();
        if tell && waited >= SLOW_CALL_MS {
            device::log(&format!("kompoz: render thread: waited for {waited} ms ({asked})"));
        }
        result
    }

    /// `job` with the world, inline only (what can't go to a thread: a test's device): none on a thread.
    pub(super) fn with_inline<R>(&self, job: impl FnOnce(&RenderWorld) -> R) -> Option<R> {
        match &*self.0 {
            Runner::Inline(world) => Some(job(world)),
            Runner::Thread { .. } => None,
        }
    }
}

/// (stage 20) Where a window's frames are presented, as its platform reaches it while the window's GPU device lives
/// ([`Platform::presenting`](super::Platform::presenting)): the app's render thread, or the UI thread itself where
/// the frames are drawn inline. A platform whose window surface the presenting code commits itself — Wayland's,
/// where the driver's WSI attaches each frame's buffer with its explicit sync points (`wp_linux_drm_syncobj_v1`'s
/// acquire and release points) and commits it — makes its own commits of that surface here, between the frames,
/// never in the middle of a present: a commit of the UI thread's landing between the WSI's acquire point and its
/// release point is a protocol error that breaks the connection ("explicit sync is used, but no release point is
/// set").
#[derive(Clone)]
pub struct PresentThread(RenderThread);

impl PresentThread {
    pub(super) fn new(thread: RenderThread) -> PresentThread {
        PresentThread(thread)
    }

    /// `job` run where the frames are presented, after the frames handed over before it (at once, inline).
    pub fn run(&self, job: impl FnOnce() + Send + 'static) {
        self.0.post(move |_| job());
    }

    /// Returns once what was handed over before is done (the frames, the jobs `run` gave it).
    pub fn wait(&self) {
        self.0.call(|_| ());
    }

    /// Whether it is a thread of its own (else the jobs run at once on the caller's).
    pub fn threaded(&self) -> bool {
        self.0.threaded()
    }
}

// ---- What comes back -----------------------------------------------------------------------------------------------

/// What the render thread hands back to a window's core, through its mailbox.
pub(super) enum Mail {
    /// A frame done.
    Frame(Box<FrameReport>),
    /// A screenshot's PNG (none: it couldn't be read back or encoded).
    Shot { path: String, png: Option<Vec<u8>> },
    /// A frame's pixels, for a platform that shows them itself.
    Present { width: i32, height: i32, pixels: Vec<u8> },
    /// `KOMPOZ_DAMAGE_CHECK`'s comparison of a frame: why it differed, if it did.
    Damage(Option<String>),
    /// An image drawn offscreen and read back (`render_image_async`'s), by its request's number.
    Image { request: u64, image: Option<ImageBitmap> },
}

/// A window's mail from the render thread, and what wakes its loop to read it.
#[derive(Default)]
pub(super) struct Mailbox {
    mail: Mutex<Vec<Mail>>,
    waker: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    /// Woken as mail comes (a thread's: inline, the core reads it as it returns).
    wakes: AtomicBool,
    /// Frames posted the render thread hasn't started on yet.
    pub(super) waiting: AtomicUsize,
    /// The core skipped a frame while one waited: woken as the render thread takes it.
    pub(super) deferred: AtomicBool,
}

impl Mailbox {
    pub(super) fn new(wakes: bool) -> Arc<Mailbox> {
        Arc::new(Mailbox { wakes: AtomicBool::new(wakes), ..Mailbox::default() })
    }

    /// What wakes the core's loop: its host's (a frame asked for, the platform's loop woken).
    pub(super) fn set_waker(&self, host: kompoz_ui::HostHandle) {
        *self.waker.lock().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(move || host.wake()));
    }

    pub(super) fn send(&self, mail: Mail) {
        self.send_and(mail, true);
    }

    /// `mail`, the core's loop woken for it if `wake` (else read with the next frame: a frame's report the core
    /// needn't act on now).
    fn send_and(&self, mail: Mail, wake: bool) {
        self.mail.lock().unwrap_or_else(|e| e.into_inner()).push(mail);
        if wake && self.wakes.load(Ordering::Acquire) {
            self.wake();
        }
    }

    fn wake(&self) {
        let waker = self.waker.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if let Some(w) = waker {
            w();
        }
    }

    pub(super) fn take(&self) -> Vec<Mail> {
        std::mem::take(&mut *self.mail.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// A frame the core posted begun: one waiting fewer; the core woken if it skipped a frame meanwhile.
    fn frame_taken(&self) {
        self.waiting.fetch_sub(1, Ordering::AcqRel);
        if self.deferred.swap(false, Ordering::AcqRel) {
            self.wake();
        }
    }
}

// ---- A window's GPU started ----------------------------------------------------------------------------------------

/// What a window's GPU needs besides its device.
pub(super) struct GpuOptions {
    pub transparent: bool,
    pub profile: bool,
    /// The list of pipelines made in earlier runs, to make again ahead of the frames (the app's first window's).
    pub warm_list: Option<std::path::PathBuf>,
    /// Its renderer draws the app's bitmaps.
    pub draws_bitmaps: bool,
}

/// What the core is told of a window's GPU once it started.
pub(super) struct GpuStarted {
    pub device_name: String,
    /// The GPU's time measured (`KOMPOZ_PROFILE`): or why not.
    pub timed: bool,
}

/// A window's GPU made on `device`: on the render thread (or inline), the world's from now on.
fn add_window(
    world: &RenderWorld,
    id: u64,
    device: Result<Box<dyn Device>, String>,
    drawable: SharedSize,
    options: GpuOptions,
) -> Result<GpuStarted, String> {
    let mut renderer = device.and_then(|d| Renderer::new(d).ok_or("no renderer".to_string()))?;
    if options.transparent {
        renderer.set_frame_background(Color::Transparent);
    }
    let device_name = renderer.device().device_name();
    let timed = options.profile && renderer.device_mut().set_gpu_timing(true);
    if let Some(list) = &options.warm_list {
        renderer.warm_pipelines(list);
    }
    let renderer = Rc::new(RefCell::new(renderer));
    let bitmaps = RendererBitmaps::new(&renderer);
    if options.draws_bitmaps {
        // (What reads back a bitmap on this thread — a window's renderer drawing one the app's drew — reaches it.)
        if world.bitmaps_owner.get().is_none() || world.bitmaps_owner.get() == Some(id) {
            kompoz_ui::draw::set_bitmap_renderer(Some(bitmaps.clone()));
            world.bitmaps_owner.set(Some(id));
        }
    }
    #[cfg(target_os = "android")]
    let read_right = crate::android::ndk::hardware_buffers_read_right();
    #[cfg(not(target_os = "android"))]
    let read_right = true;
    // (What the GPU takes of decoders' buffers where they are: what the platform's video engines ask for.)
    kompoz_graphics::external::set_external_imports(kompoz_graphics::external::ExternalImports {
        dmabuf_formats: renderer.borrow().device().dmabuf_formats(),
        drm_render_node: renderer.borrow().device().drm_render_node(),
        d3d11_adapter_luid: renderer.borrow().device().d3d11_adapter_luid(),
        android_hardware_buffers: read_right && renderer.borrow().device().imports_hardware_buffers(),
        cuda_device_uuid: renderer.borrow().device().cuda_device_uuid(),
    });
    let state = GpuState {
        frame: None,
        shown_changes: ShownChanges::default(),
        drawable,
        timed,
        shown_once: false,
        hdr: None,
        hdr_lingering: false,
        hdr_seen: None,
    };
    world.windows.borrow_mut().insert(id, Rc::new(WindowGpu { renderer, bitmaps, state: RefCell::new(state) }));
    Ok(GpuStarted { device_name, timed })
}

/// The surface a window's device is made with on the render thread: its drawable's size the one each frame says
/// (`drawable`), not the platform's now.
fn surface_for_frames(mut surface: Surface, drawable: &SharedSize) -> Surface {
    let size = drawable.clone();
    surface.drawable_size = Some(Box::new(move || size.get()));
    surface
}

impl RenderThread {
    /// Window `id`'s GPU on `backend` for `surface`, made where its frames are drawn (by `make`, if given: the
    /// app's own device); or why not.
    pub(super) fn start_window(
        &self,
        id: u64,
        backend: Backend,
        surface: Surface,
        drawable: (i32, i32),
        options: GpuOptions,
        make: Option<super::app_core::RenderDeviceFactory>,
    ) -> Result<GpuStarted, String> {
        let size = SharedSize::new(drawable);
        let surface = surface_for_frames(surface, &size);
        self.call(move |world| {
            let device = match make {
                Some(make) => make(backend, surface),
                None => device::create(backend, surface),
            };
            add_window(world, id, device, size, options)
        })
    }

    /// The same with a device a test makes (inline: its state stays on this thread).
    pub(super) fn start_window_with(
        &self,
        id: u64,
        make: impl FnOnce(Surface) -> Result<Box<dyn Device>, String>,
        surface: Surface,
        drawable: (i32, i32),
        options: GpuOptions,
    ) -> Result<GpuStarted, String> {
        let size = SharedSize::new(drawable);
        let surface = surface_for_frames(surface, &size);
        let device = make(surface);
        self.with_inline(move |world| add_window(world, id, device, size, options))
            .unwrap_or_else(|| Err("a device of the app's own renders inline only".to_string()))
    }

    /// Window `id`'s GPU let go (its frames done, the GPU idle): what the API's validation found, logged by the
    /// caller.
    #[track_caller]
    pub(super) fn release_window(&self, id: u64) -> u32 {
        self.call(move |world| {
            let Some(w) = world.windows.borrow_mut().remove(&id) else { return 0 };
            if world.bitmaps_owner.get() == Some(id) {
                // (What only its renderer has of bitmaps still about: back into them.)
                kompoz_ui::draw::set_bitmap_renderer(None);
                world.bitmaps_owner.set(None);
            }
            w.state.borrow_mut().frame = None;
            let mut errors = 0;
            if let Ok(mut r) = w.renderer.try_borrow_mut() {
                r.device_mut().wait_idle();
                errors = r.device().validation_errors();
            }
            errors
        })
    }

    /// `then` with window `id`'s renderer, after what was posted before: in a frame of its own (`frame`), and flushed
    /// then.
    #[track_caller]
    fn with_renderer<R: Send + 'static>(
        &self,
        id: u64,
        frame: bool,
        then: impl FnOnce(&mut Renderer, &mut GpuState) -> R + Send + 'static,
    ) -> Option<R> {
        self.call(move |world| {
            let w = world.window(id)?;
            let mut r = w.renderer.try_borrow_mut().ok()?;
            let mut state = w.state.borrow_mut();
            if frame {
                r.device_mut().begin_frame();
            }
            let result = then(&mut r, &mut state);
            if frame {
                r.device_mut().end_frame(false);
            }
            Some(result)
        })
    }

    pub(super) fn set_light(&self, id: u64, light: ShadowLight) {
        self.post(move |world| {
            if let Some(w) = world.window(id) {
                w.renderer.borrow_mut().set_light(light);
            }
        });
    }

    pub(super) fn trim_memory(&self, id: u64) {
        self.post(move |world| {
            if let Some(w) = world.window(id) {
                w.renderer.borrow_mut().trim_memory();
            }
        });
    }

    /// The window's native surface went away or is another: what its device made for the old one let go of before
    /// this returns (Android's surfaceDestroyed contract), after the frames posted before.
    #[track_caller]
    pub(super) fn surface_changed(&self, id: u64) {
        self.with_renderer(id, false, |r, _| r.device_mut().surface_changed());
    }

    /// The kept frame's pixels in `area` (px, within it): RGBA, premultiplied; none before a frame was drawn.
    #[track_caller]
    pub(super) fn read_frame(&self, id: u64, area: IRect) -> Option<(i32, i32, Vec<u8>)> {
        self.with_renderer(id, true, move |r, state| {
            let frame = state.frame.as_ref()?;
            let b = frame.id().bounds();
            let (left, top) = (area.x.clamp(0, b.width), area.y.clamp(0, b.height));
            let right = area.x.saturating_add(area.width).clamp(left, b.width);
            let bottom = area.y.saturating_add(area.height).clamp(top, b.height);
            let (w, h) = (right - left, bottom - top);
            if w <= 0 || h <= 0 {
                return None;
            }
            let pixels = r.device_mut().read_pixels(frame.id(), IRect::new(left, top, w, h));
            (pixels.len() == w as usize * h as usize * 4).then_some((w, h, pixels))
        })
        .flatten()
    }

    /// `picture` (px, from 0, 0) drawn into a bitmap of `size` px by window `id`'s renderer (in tiles where it is
    /// bigger than a texture: [`Renderer::render_picture`]), in a frame of its own after what was posted before,
    /// handed to `deliver` as the device reads it back: at once on a device that waits for the GPU (Vulkan, Metal),
    /// else (WebGPU) later; none without the window's renderer, or where it would come later and `at_once` asks for
    /// it now. `wait`: the caller waits for it.
    pub(super) fn render_picture(
        &self,
        id: u64,
        size: (i32, i32),
        picture: Picture,
        at_once: bool,
        wait: bool,
        deliver: impl FnOnce(Option<ImageBitmap>) + Send + 'static,
    ) {
        let job = move |world: &RenderWorld| {
            let Some(w) = world.window(id) else { return deliver(None) };
            let Ok(mut r) = w.renderer.try_borrow_mut() else { return deliver(None) };
            let (width, height) = size;
            if at_once && !r.device().reads_pixels_at_once() {
                return deliver(None);
            }
            r.device_mut().begin_frame();
            r.render_picture(width, height, &picture, Box::new(deliver));
            r.device_mut().end_frame(false);
        };
        if wait { self.call(job) } else { self.post(job) }
    }
}

// ---- The app's bitmaps, from the UI thread -------------------------------------------------------------------------

/// What draws into the app's bitmaps on the UI thread when the renderer that does is on the render thread
/// (kompoz-ui's [`BitmapRenderer`]): a bitmap drawn into is marked so at once — a new version, its CPU copy behind
/// it, as the renderer marks it — and drawn there after what was posted before (the frame drawing it comes after);
/// its pixels read back, and all of them released, wait for the render thread.
pub(super) struct ThreadBitmaps {
    pub thread: RenderThread,
    /// The window whose renderer draws them.
    pub window: u64,
}

impl BitmapRenderer for ThreadBitmaps {
    fn draw(&self, bitmap: &ImageBitmap, draws: &Picture) {
        let version = bitmap.drawn_on_renderer();
        let (bitmap, draws, id) = (bitmap.clone(), draws.clone(), self.window);
        self.thread.post(move |world| {
            if let Some(w) = world.window(id) {
                w.bitmaps.draw_version(&bitmap, &draws, version);
            }
        });
    }

    fn read_back(&self, bitmap: &ImageBitmap) {
        let (bitmap, id) = (bitmap.clone(), self.window);
        self.thread.call(move |world| {
            if let Some(w) = world.window(id) {
                w.bitmaps.read_back(&bitmap);
            }
        });
    }

    fn release(&self) {
        let id = self.window;
        self.thread.call(move |world| {
            if let Some(w) = world.window(id) {
                w.bitmaps.release();
            }
        });
    }
}

// ---- A frame -------------------------------------------------------------------------------------------------------

/// A frame for the render thread to draw: what the UI thread recorded, and how it is to be shown.
pub(super) struct FrameJob {
    /// The frame recorded, and whether it changed anything (its damage drawn into the kept frame).
    pub frame: DisplayFrame,
    pub damaged: bool,
    /// The kept frame's size (the window's pixels when it was recorded), and the drawable's.
    pub size: (i32, i32),
    pub drawable: (i32, i32),
    /// The window needs all of the kept pixels (exposed, first frame, resized).
    pub show_frame: bool,
    pub damage_show: bool,
    /// `KOMPOZ_DAMAGE_CHECK`: the damage's bounds, to compare the kept pixels with all of it drawn afresh.
    pub damage_check: Option<Rect>,
    /// A screenshot's path, to read the kept frame back into.
    pub shot: Option<String>,
    /// The platform shows the frame's pixels itself where there is no swapchain.
    pub presents_pixels: bool,
    /// (stage 17 V7) What HDR the window's display shows (the host's, as the platform said).
    pub hdr: HdrCapabilities,
    /// `KOMPOZ_HDR` as the platform reads it.
    pub hdr_option: Option<String>,
    /// The window asks for a wide gamut (`Modifier.window_color_mode`) and its display shows one.
    pub wide_gamut: bool,
    /// The renderer's counts asked (KOMPOZ_PROFILE).
    pub counts: bool,
    /// What the UI thread measured and counted of it, handed back with its report.
    pub ui: UiFrame,
}

/// The UI thread's side of a frame, carried through the render thread to its report.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct UiFrame {
    pub frame_start: u64,
    pub display_time: Option<i64>,
    pub t0: u64,
    pub t1: u64,
    pub told: u64,
    pub record_ns: u64,
    pub redraw: bool,
    pub area: f32,
    /// Its own work on the UI thread (composing, recording), ns.
    pub work_ns: u64,
    pub drawn_nodes: usize,
    pub kept_nodes: usize,
    /// It waited for the frame (its times are as they were on one thread).
    pub waited_for: bool,
}

/// A frame drawn: what the core logs, counts and does after it.
pub(super) struct FrameReport {
    pub ui: UiFrame,
    /// Presented (a swapchain image, or the pixels handed to the platform).
    pub shown: bool,
    /// The window needed all of the kept pixels, which it couldn't be shown (no image to present to now).
    pub show_frame_kept: bool,
    /// No memory for the kept frame.
    pub no_kept_frame: bool,
    /// The window went into or out of HDR: all of the next frame is to be drawn (its video for the other target).
    pub redraw_all: bool,
    /// Whether the window is in HDR now, else in a wide gamut, when it changed (the platform told: Android's window color
    /// mode).
    pub hdr_output: Option<(bool, bool)>,
    /// The window in HDR with no HDR content left: frames wanted until it is back in SDR (a while after).
    pub hdr_lingering: bool,
    pub wait_ns: u64,
    pub acquire_ns: u64,
    pub draw_ns: u64,
    pub present_ns: u64,
    pub counts: DrawCounts,
    pub gpu_times: Vec<GpuFrameTime>,
    /// (stage 19) The device is gone for good (Direct3D's device removed): the core makes the window's device
    /// again.
    pub device_lost: bool,
}

impl RenderThread {
    /// Window `id`'s frame `job`: posted (the UI thread goes on), or (`wait`) drawn before this returns. What it gives
    /// back comes through `mail`.
    #[track_caller]
    pub(super) fn draw(&self, id: u64, job: FrameJob, mail: &Arc<Mailbox>, wait: bool) {
        let m = mail.clone();
        if wait || !self.threaded() {
            self.call_and(move |world| draw_frame(world, id, job, &m), false);
        } else {
            mail.waiting.fetch_add(1, Ordering::AcqRel);
            self.post(move |world| {
                m.frame_taken();
                draw_frame(world, id, job, &m);
            });
        }
    }
}

/// Nanoseconds since `start`.
fn since(start: Instant) -> u64 {
    start.elapsed().as_nanos() as u64
}

/// Draws a frame: what changed drawn again into the kept pixels, which are put in the window if
/// anything changed (or for a screenshot, or when the window lost them), only what the swapchain image lacks of them
/// copied over; then submitted and presented.
fn draw_frame(world: &RenderWorld, id: u64, job: FrameJob, mail: &Arc<Mailbox>) {
    let Some(w) = world.window(id) else { return };
    let mut report = FrameReport {
        ui: job.ui,
        shown: false,
        show_frame_kept: false,
        no_kept_frame: false,
        redraw_all: false,
        hdr_output: None,
        hdr_lingering: false,
        wait_ns: 0,
        acquire_ns: 0,
        draw_ns: 0,
        present_ns: 0,
        counts: DrawCounts::default(),
        gpu_times: Vec::new(),
        device_lost: false,
    };
    let wake;
    {
        let mut r = w.renderer.borrow_mut();
        let mut state = w.state.borrow_mut();
        state.drawable.set(job.drawable);
        let before = Instant::now();
        r.device_mut().begin_frame(); // (waits for the GPU to be done with a frame before)
        report.wait_ns = since(before);
        w.bitmaps.set_in_frame(true);
        let glyphs_before = r.glyphs_rasterized();
        let drawing = Instant::now();
        choose_dynamic_range(&mut r, &mut state, &job, &mut report);
        let shown = draw_into_window(&mut r, &mut state, &job, mail, &mut report);
        report.draw_ns = since(drawing).saturating_sub(report.acquire_ns);
        let presenting = Instant::now();
        r.device_mut().end_frame(shown);
        w.bitmaps.set_in_frame(false);
        r.end_frame();
        report.present_ns = since(presenting);
        report.shown = shown;
        if job.counts {
            report.counts = DrawCounts {
                drawn_nodes: job.ui.drawn_nodes,
                kept_nodes: job.ui.kept_nodes,
                layers: r.layer_count,
                kept_layers: r.kept_layers,
                paths: r.path_count,
                kept_paths: r.kept_paths,
                path_shadows: r.path_shadows,
                kept_shadows: r.kept_shadows,
                textures_made: r.textures_made,
                glyphs: r.glyphs_rasterized() - glyphs_before,
            };
        }
        if state.timed {
            report.gpu_times = r.device_mut().take_gpu_times();
        }
        report.device_lost = r.device().device_lost();
        // (The core acts on a report now only where something is left to do: else it reads it with its next frame.)
        // (Into HDR or out of it, or waiting to go out: a still picture has no next frame by itself.)
        let hdr_turned = report.redraw_all || report.hdr_lingering != state.hdr_lingering;
        state.hdr_lingering = report.hdr_lingering;
        wake = report.show_frame_kept
            || report.no_kept_frame
            || hdr_turned
            || report.device_lost
            || (shown && !state.shown_once);
        state.shown_once |= shown;
    }
    mail.send_and(Mail::Frame(Box::new(report)), wake);
}

/// (stage 17 V7) The window shown in an HDR color space while HDR content (an HDR video, an Ultra HDR picture) is about and the display
/// shows HDR — its swapchain made again in the device's best HDR encoding, the kept frame half floats (the UI's
/// values as they are in 8 bits, HDR video's above 1), what was kept copied over and all of the next frame drawn —,
/// and back in SDR a while after it went; what video is drawn for set from the display's luminances.
/// `KOMPOZ_HDR=0` keeps windows SDR (HDR video tone mapped, Ultra HDR pictures SDR); `KOMPOZ_HDR=extended` shows them in
/// linear light relative to SDR white where the device offers it (Android: in place of HDR10's absolute luminances).
///
/// Without HDR content, a window asking for a wide gamut is shown in Display P3, by the same means: half floats, encoded
/// for the display. Between it and HDR the kept frame holds the same values, so nothing is shown in between.
fn choose_dynamic_range(r: &mut Renderer, state: &mut GpuState, job: &FrameJob, report: &mut FrameReport) {
    let content = r.hdr_content();
    let now = Instant::now();
    let about = content.is_some() || job.frame.has_gainmap();
    if about {
        state.hdr_seen = Some(now);
    }
    let allowed = job.hdr_option.as_deref() != Some("0");
    let lingering = state.hdr_seen.is_some_and(|t| now.duration_since(t) < HDR_LINGER);
    let want = if allowed && job.hdr.is_hdr() && lingering {
        // (an encoding the device let go of as it showed a frame — a browser's canvas without HDR after all —: SDR)
        state.hdr.filter(|&e| r.device().hdr_output() == Some(e)).or_else(|| {
            let offered = r.device().hdr_encodings();
            let relative = Some(HdrEncoding::ExtendedLinear)
                .filter(|e| job.hdr_option.as_deref() == Some("extended") && offered.contains(e));
            relative.or(offered.first().copied())
        })
    } else {
        None
    };
    let want = want.or_else(|| {
        // (What it is in already isn't asked of the surface again: Android's has none in the background.)
        let p3 = HdrEncoding::DisplayP3;
        let now = state.hdr == Some(p3) && r.device().hdr_output() == Some(p3);
        (job.wide_gamut && (now || r.device().shows_display_p3())).then_some(p3)
    });
    let hdr = want.is_some_and(HdrEncoding::is_hdr);
    if want != state.hdr && r.device_mut().set_hdr_output(want, content.flatten()) {
        state.hdr = want;
        report.redraw_all = true;
        report.hdr_output = Some((hdr, want.is_some() && !hdr));
        // The kept frame in the other format, what it held copied over (the UI's values are the same in both).
        let (pw, ph) = job.size;
        let format = if want.is_some() { Format::Rgba16f } else { Format::Rgba8 };
        let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
        if let Some(old) = state.frame.take()
            && let Some(new) = r.device_mut().create_texture(old.width(), old.height(), format, usage)
        {
            r.begin_target(new.id(), Some(kompoz_gpu::device::ClearColor::TRANSPARENT));
            r.blit(old.id(), 0, false, None);
            r.end_target();
            state.frame = Some(new);
        } else {
            state.frame = r.device_mut().create_texture(pw, ph, format, usage);
        }
    } else if want == state.hdr && state.hdr.is_some() {
        // (The content's metadata told the display as it changes.)
        r.device_mut().set_hdr_output(state.hdr, content.flatten());
    }
    let hdr = state.hdr.is_some_and(HdrEncoding::is_hdr);
    report.hdr_lingering = hdr && !about;
    let caps = &job.hdr;
    let white = caps.sdr_white_luminance;
    let headroom = if hdr { caps.current_headroom() } else { 1.0 };
    // (Relative to SDR white on Android: video up to what the display shows now, past which it clips.)
    let relative = cfg!(target_os = "android") && state.hdr == Some(HdrEncoding::ExtendedLinear);
    r.set_video_target(VideoTarget {
        hdr,
        wide_gamut: state.hdr.is_some() && !hdr,
        sdr_white_nits: white,
        peak_nits: if relative { white * headroom } else { caps.desired_max_luminance.max(white) },
        headroom,
    });
}

/// The frame's drawing between the device's begin_frame and end_frame; whether there is something to present.
fn draw_into_window(
    r: &mut Renderer,
    state: &mut GpuState,
    job: &FrameJob,
    mail: &Arc<Mailbox>,
    report: &mut FrameReport,
) -> bool {
    let (pw, ph) = job.size;
    if state.frame.as_ref().is_none_or(|f| f.width() != pw || f.height() != ph) {
        // (The core drew all of this frame: it saw the size change. Half floats while the window shows HDR.)
        let format = if state.hdr.is_some() { Format::Rgba16f } else { Format::Rgba8 };
        state.frame =
            r.device_mut().create_texture(pw, ph, format, TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET);
    }
    // (A half-float kept frame — the window in HDR — read back as 8 bits: its values past 1 clipped.)
    let half = state.frame.as_ref().is_some_and(|f| f.format() == Format::Rgba16f);
    let Some(frame) = state.frame.as_ref().map(Texture::id) else {
        report.no_kept_frame = true;
        r.flush();
        return false;
    };
    r.layer_count = 0;
    r.kept_layers = 0;
    r.path_count = 0;
    r.kept_paths = 0;
    r.textures_made = 0;
    r.path_shadows = 0;
    r.kept_shadows = 0;
    // (Drawn only where it changed, into the frame before.)
    let kept_changes = if job.damaged { r.draw_frame(frame, &job.frame, true) } else { true };
    if let Some(damage) = job.damage_check
        && let Some(full) =
            r.device_mut().create_texture(pw, ph, frame.format(), TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET)
    {
        r.draw_frame(full.id(), &job.frame, false);
        r.flush();
        // (Both read back, then compared: at once where the device waits for the GPU, a turn later on WebGPU.)
        let all = IRect::new(0, 0, pw, ph);
        let pair: Rc<RefCell<(Option<Vec<u8>>, Option<Vec<u8>>)>> = Rc::default();
        for kept in [true, false] {
            let pair = pair.clone();
            let mail = mail.clone();
            let texture = if kept { frame } else { full.id() };
            r.device_mut().read_pixels_async(
                texture,
                all,
                Box::new(move |pixels| {
                    let mut p = pair.borrow_mut();
                    if kept {
                        p.0 = Some(pixels);
                    } else {
                        p.1 = Some(pixels);
                    }
                    if let (Some(kept), Some(fresh)) = (&p.0, &p.1) {
                        let (kept, fresh) = (rgba8(half, kept.clone()), rgba8(half, fresh.clone()));
                        mail.send(Mail::Damage(super::app_core::compare_damage(&kept, &fresh, pw, ph, damage)));
                    }
                }),
            );
        }
    }
    if !job.damaged && job.shot.is_none() && !job.show_frame {
        r.flush();
        return false;
    }
    let acquiring = Instant::now();
    let swapchain = r.device_mut().swapchain_texture();
    // (A window the platform shows from the frame's pixels: no swapchain image, the kept frame read back.)
    let pixels_shown = swapchain.is_none() && job.presents_pixels;
    report.acquire_ns = since(acquiring);
    report.show_frame_kept = job.show_frame && swapchain.is_none() && !pixels_shown;
    let hdr = state.hdr.filter(|&e| r.device().hdr_output() == Some(e));
    kompoz_graphics::colorimetry::report_hdr_output(swapchain.is_some() && hdr.is_some_and(HdrEncoding::is_hdr));
    if let Some(target) = swapchain
        && let Some(encoding) = hdr
    {
        // (An HDR swapchain: all of the kept frame encoded for it, every frame — the changes' copies are 8-bit
        // frames' saving.)
        state.shown_changes.shown(None);
        r.device_mut().discard(target);
        r.present_hdr(frame, target, r.device().swapchain_turns(), encoding);
    } else if let Some(target) = swapchain {
        // What this frame changed in the kept pixels (all of it when the window needs it all, or the outlines of
        // what was drawn again are shown, which stay in the image).
        let all = job.show_frame || job.damage_show || !kept_changes;
        let changed = if all {
            None
        } else if job.damaged {
            Some(super::regions::frame_changes(job.frame.areas(), job.frame.moves()))
        } else {
            Some(Vec::new())
        };
        state.shown_changes.shown(changed);
        // A swapchain image holding the frame `age` frames ago: what changed since copied over.
        let copied = state.shown_changes.copied(r.device().swapchain_age(), pw, ph);
        if copied.is_none() {
            r.device_mut().discard(target); // (all of it copied over: what it held isn't loaded on a tiling GPU)
        }
        let turns = r.device().swapchain_turns();
        r.begin_target(target, None);
        r.blit(frame, turns, false, copied.as_deref());
        if job.damaged && job.damage_show {
            outline_damage(r, job.frame.areas(), turns, (pw as f32, ph as f32));
        }
        r.end_target();
    }
    r.flush();
    if pixels_shown {
        let mail = mail.clone();
        r.device_mut().read_pixels_async(
            frame,
            IRect::new(0, 0, pw, ph),
            Box::new(move |pixels| mail.send(Mail::Present { width: pw, height: ph, pixels: rgba8(half, pixels) })),
        );
    }
    if let Some(path) = &job.shot {
        // (Encoded here, off the UI thread; written by it.)
        let (mail, path) = (mail.clone(), path.clone());
        r.device_mut().read_pixels_async(
            frame,
            IRect::new(0, 0, pw, ph),
            Box::new(move |pixels| {
                mail.send(Mail::Shot { path, png: encode_png(pw, ph, &straight_alpha(rgba8(half, pixels))) })
            }),
        );
    }
    swapchain.is_some() || pixels_shown
}

/// (stage 20) A kept frame's pixels (alpha premultiplied, as drawn) with straight alpha, as a PNG holds them: where
/// the window is see-through (a transparent window's glass, an own frame's title bar over it) a shot has the colors
/// drawn there, not those colors darkened by their alpha.
fn straight_alpha(mut pixels: Vec<u8>) -> Vec<u8> {
    for p in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(p[3]);
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    pixels
}

/// A kept frame's pixels as 8 bits a channel: as read back, or (`half`: a half-float frame's) each value clipped to
/// 0..1 and rounded.
fn rgba8(half: bool, pixels: Vec<u8>) -> Vec<u8> {
    if !half {
        return pixels;
    }
    let from_half = |h: u16| -> f32 {
        let (e, m) = ((h >> 10) & 0x1f, (h & 0x3ff) as f32);
        let v = match e {
            0 => m / 16_777_216.0,
            31 => f32::INFINITY,
            _ => (m + 1024.0) * f32::from_bits(((e as i32 - 25 + 127) as u32) << 23),
        };
        if h & 0x8000 != 0 { -v } else { v }
    };
    pixels
        .as_chunks::<2>()
        .0
        .iter()
        .map(|b| (from_half(u16::from_ne_bytes(*b)).clamp(0.0, 1.0) * 255.0).round() as u8)
        .collect()
}

/// What was drawn again, outlined (only in the window, not the kept pixels), turned as the frame is.
fn outline_damage(r: &mut Renderer, areas: &[Rect], turns: i32, (width, height): (f32, f32)) {
    let mut turned = Matrix::new();
    let (cs, sn) = [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][(turns & 3) as usize];
    turned.set(0, 0, cs);
    turned.set(0, 1, sn);
    turned.set(1, 0, -sn);
    turned.set(1, 1, cs);
    turned.set(
        3,
        0,
        match turns & 3 {
            1 => height,
            2 => width,
            _ => 0.0,
        },
    );
    turned.set(
        3,
        1,
        match turns & 3 {
            2 => height,
            3 => width,
            _ => 0.0,
        },
    );
    r.push_transform(&turned);
    for &a in areas {
        r.stroke_round_rect(a, CornerRadii::Zero, 3.0, Color::new(1.0, 0.0, 80.0 / 255.0, 1.0));
    }
    r.pop_transform();
}

#[cfg(test)]
mod tests {
    use super::straight_alpha;

    #[test]
    fn a_shot_s_colors_are_straight() {
        // (opaque and clear pixels as they are; a light glyph at 78% over nothing its own color, a 10% black shade
        // black)
        let premultiplied = vec![20, 18, 24, 255, 0, 0, 0, 0, 179, 174, 181, 198, 0, 0, 0, 26];
        assert_eq!(straight_alpha(premultiplied), [20, 18, 24, 255, 0, 0, 0, 0, 231, 224, 233, 198, 0, 0, 0, 26]);
    }
}
