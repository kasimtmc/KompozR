//! The app core on the headless platform, with a GPU device (lavapipe in CI): scripts drive it (a click changes
//! the shot; a resize gives the window its size; the checks find nothing wrong; a full redraw draws the same), the
//! saved state goes to its file and comes back, frames are paced on the display's beat, the platform's events
//! reach the host as its input (in px: points and notches turned), KompozR's title bar frames the content while the
//! platform reports one and what it asks reaches the platform, metrics are read once before input, and the
//! kept frame reaches swapchain images of every age through only what changed (a swapchain faked over the device),
//! the window's events move the app's lifecycle (CMP's mapping) and dropping the core destroys it; frames
//! are drawn on the render thread, the UI thread going on while one is in flight (a resize, the surface lost and
//! back, the core ending meanwhile).
//! One device-holding test after another on this thread; without a device they are skipped, unless
//! `KOMPOZ_GPU_REQUIRED=1`.

#![allow(non_snake_case)]

use kompoz_foundation::prelude::*;
use kompoz_gpu::device::{
    self, Backend, BufferRef, ClearColor, Device, Format, GpuFrameTime, IRect, Pipeline, PipelineDesc, PipelineFactory,
    PipelineId, Sampler, Surface, Texture, TextureId, TextureUsage,
};
use kompoz_graphics::*;
use kompoz_lifecycle::{
    ComponentActivity, LifecycleEvent, LifecycleObserver, LifecycleOwner, LifecycleState, LocalActivity,
    PictureInPictureParamsBuilder, Rational, remember_is_in_pip_mode,
};
use kompoz_platform::headless::{EventQueue, HeadlessPlatform, HeadlessShared, headless_windows, run_core};
use kompoz_platform::{
    AppConfig, AppContent, AppCore, AppWindows, Event, GpuPriority, LayerSpec, Metrics, MouseButton, PhysicalAnchor,
    PipChange, PipWindow, Platform, PresentThread, TitleBar, WindowAction, WindowButton, WindowSpec, resolve_anchor,
};
use kompoz_runtime::*;
use kompoz_ui::KompozHost;
use kompoz_ui::clipboard::ClipEntry;
use kompoz_ui::clipboard_watch::ClipboardChangedEffect;
use kompoz_ui::draganddrop::{DragAndDropEvent, DragAndDropTarget, DragAndDropTransferData};
use kompoz_ui::input::*;
use kompoz_ui::media_query::{MediaInfo, PointerPrecision};
use kompoz_ui::platform::{
    ImeOptions, LocalClipboard, LocalLayoutDirection, PlatformCallbacks, TextEditState, ViewConfiguration,
};
use kompoz_ui::semantics::Role;
use kompoz_ui::text_input::EditCommand;
use kompoz_ui::window::{
    ApplicationScope, FrameWindowScope, FullscreenEffect, LayerAnchor, LayerKeyboard, LocalWindowFullscreen, Window,
    WindowId, WindowLayer, WindowPlacement, WindowPopup, WindowRequest, remember_window_state,
};
use kompoz_ui::{Alignment, Modifier};
use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

type Log = Rc<RefCell<Vec<String>>>;

fn new_log() -> Log {
    Rc::new(RefCell::new(Vec::new()))
}

fn push(log: &Log, s: impl Into<String>) {
    log.borrow_mut().push(s.into());
}

fn taken(log: &Log) -> Vec<String> {
    std::mem::take(&mut *log.borrow_mut())
}

/// A directory of the test's own.
fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("kompoz-app-core-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The headless platform with metrics of a test's (px per dp, px per point), its `metrics` calls counted and its
/// media's probes, its log kept.
struct TestPlatform {
    inner: HeadlessPlatform,
    scale: f32,
    point_to_px: f32,
    metrics_read: Rc<Cell<u32>>,
    probes: Rc<Cell<u32>>,
    log: Log,
    /// KompozR's title bar, as the platform reports it; what it asked of the window.
    title_bar: Option<TitleBar>,
    window_actions: Log,
    /// The frames' pixels it is handed, where it shows them itself (a layered window's way).
    presented: Option<Rc<RefCell<Vec<(i32, i32, Vec<u8>)>>>>,
    /// (stage 19) How it makes its window picture-in-picture, its screen's work area; what it was asked of its
    /// window (picture-in-picture, minimized, to the front, opened) is logged in `window_actions`.
    pip: PipChange,
    screen: Option<(i32, i32, i32, i32)>,
    /// (stage 20) Its clipboard is the system's, as a window's platform's: a script's clipboard commands refused.
    system_clipboard: bool,
    /// (stage 20) Where its window's frames are presented, as the core tells it; what it was told (and its window
    /// closed), in order.
    presenting: Option<PresentThread>,
    presents: Log,
    /// (stage 20) The system's double click time it sets as the view configuration's double tap timeout (none:
    /// Compose's).
    double_click_ms: Option<u64>,
}

/// A picture-in-picture window as the test's log has it.
fn pip_text(pip: Option<&PipWindow>) -> String {
    match pip {
        Some(p) => format!("{}x{} at {:?} {:?}", p.width, p.height, p.position, p.aspect),
        None => "none".into(),
    }
}

impl TestPlatform {
    fn new(options: &[(&str, &str)]) -> TestPlatform {
        let mut inner = HeadlessPlatform::new();
        for (name, value) in options {
            inner.set_option(name, value);
        }
        TestPlatform {
            inner,
            scale: 1.0,
            point_to_px: 1.0,
            metrics_read: Rc::new(Cell::new(0)),
            probes: Rc::new(Cell::new(0)),
            log: new_log(),
            title_bar: None,
            window_actions: new_log(),
            presented: None,
            pip: PipChange::Unsupported,
            screen: None,
            system_clipboard: false,
            presenting: None,
            presents: new_log(),
            double_click_ms: None,
        }
    }
}

impl Platform for TestPlatform {
    fn option(&self, name: &str) -> Option<String> {
        self.inner.option(name)
    }
    fn log(&self, message: &str) {
        push(&self.log, message);
    }
    fn now(&self) -> i64 {
        self.inner.now()
    }
    fn backends(&self) -> Vec<Backend> {
        self.inner.backends()
    }
    fn open_window(&mut self, app: &WindowSpec, backend: Backend) -> Result<Surface, String> {
        if self.pip != PipChange::Unsupported {
            let size = (app.width.0, app.height.0);
            let pip = pip_text(app.picture_in_picture.as_ref());
            push(&self.window_actions, format!("open {size:?} minimized {} pip {pip}", app.minimized));
        }
        self.inner.open_window(app, backend)
    }
    fn picture_in_picture_support(&self) -> PipChange {
        self.pip
    }
    fn set_picture_in_picture(&mut self, pip: Option<&PipWindow>) {
        push(&self.window_actions, format!("pip {}", pip_text(pip)));
        if let Some(p) = pip {
            self.inner.set_window_size(p.width, p.height);
        }
    }
    fn set_minimized(&mut self, minimized: bool) {
        push(&self.window_actions, format!("minimized {minimized}"));
    }
    fn set_clip_entry_from_another_app(&mut self, entry: Option<ClipEntry>) -> bool {
        // (a platform with the system's clipboard — a window's — leaves the trait's refusal as it is)
        !self.system_clipboard && self.inner.set_clip_entry_from_another_app(entry)
    }
    fn set_placement(&mut self, placement: WindowPlacement) {
        push(&self.window_actions, format!("placement {placement:?}"));
        self.inner.set_placement(placement);
    }
    fn window_placement(&self) -> Option<WindowPlacement> {
        self.inner.window_placement()
    }
    fn to_front(&mut self) {
        push(&self.window_actions, "to front");
    }
    fn screen_area(&self) -> Option<(i32, i32, i32, i32)> {
        self.screen
    }
    fn close_window(&mut self) {
        push(&self.presents, "closed");
        self.inner.close_window();
    }
    fn presenting(&mut self, thread: Option<PresentThread>) {
        push(&self.presents, if thread.is_some() { "presenting" } else { "not presenting" });
        self.presenting = thread;
    }
    fn show_error(&mut self, message: &str) {
        push(&self.log, message);
    }
    fn metrics(&self) -> Metrics {
        self.metrics_read.set(self.metrics_read.get() + 1);
        let m = self.inner.metrics();
        Metrics {
            scale: self.scale,
            point_to_px: self.point_to_px,
            point_width: (m.pixel_width as f32 / self.point_to_px) as i32,
            point_height: (m.pixel_height as f32 / self.point_to_px) as i32,
            safe_area: None,
            language: "en".into(),
            title_bar: self.title_bar.clone(),
            ..m
        }
    }
    fn window_action(&mut self, action: WindowAction, x: f32, y: f32) {
        push(&self.window_actions, format!("{action:?} {x},{y}"));
    }
    fn presents_pixels(&self) -> bool {
        self.presented.is_some()
    }
    fn present_pixels(&mut self, width: i32, height: i32, rgba: &[u8]) {
        if let Some(p) = &self.presented {
            p.borrow_mut().push((width, height, rgba.to_vec()));
        }
    }
    fn pixel_size(&self) -> (i32, i32) {
        self.inner.pixel_size()
    }
    fn set_window_size(&mut self, width: i32, height: i32) {
        self.inner.set_window_size(width, height);
    }
    fn media(&mut self, probe: bool) -> MediaInfo {
        if probe {
            self.probes.set(self.probes.get() + 1);
        }
        MediaInfo { pointer_precision: PointerPrecision::Fine, has_camera: probe, ..MediaInfo::default() }
    }
    fn attach(&mut self, host: &KompozHost) -> Rc<dyn PlatformCallbacks> {
        self.inner.attach(host)
    }
    fn composed(&mut self, host: &KompozHost, redraw: bool, frame_time: i64) {
        self.inner.composed(host, redraw, frame_time);
    }
    fn metrics_updated(&mut self, host: &KompozHost) {
        if let Some(ms) = self.double_click_ms {
            let double_tap_timeout = std::time::Duration::from_millis(ms);
            host.set_view_configuration(ViewConfiguration { double_tap_timeout, ..ViewConfiguration::default() });
        }
    }
}

fn config(width: f32, height: f32) -> AppConfig {
    AppConfig {
        title: "KompozR app core test".into(),
        id: None,
        width: Dp(width),
        height: Dp(height),
        image_disk_cache_bytes: 0,
        args: vec!["test".into(), "kompoz://item/1".into()],
        single_instance: false,
        gpu_priority: GpuPriority::Auto,
        gpu_backend: Default::default(),
        gpu_fallback: Default::default(),
    }
}

/// A core started on `platform` composing `content`.
fn started(platform: TestPlatform, width: f32, height: f32, content: impl Content + 'static) -> AppCore<TestPlatform> {
    let mut core = AppCore::new(platform, config(width, height), Rc::new(content));
    assert!(core.start(), "the core starts");
    core
}

/// Runs a started core until its script quits.
fn run(core: &mut AppCore<TestPlatform>) {
    let queue: Arc<EventQueue> = core.platform().inner.queue();
    run_core(core, &queue);
}

/// A PNG's size and pixels.
fn picture(path: &std::path::Path) -> ImageBitmap {
    let bytes = std::fs::read(path).unwrap_or_else(|_| panic!("{} was written", path.display()));
    decode_image(&bytes, ImageRequestSize::default()).expect("a PNG")
}

#[kompozable]
fn Counter(seen: Rc<Cell<i32>>) {
    let count = remember_saveable(|| mutable_state_of(0));
    seen.set(count.get());
    Column(
        modifier = Modifier.fill_max_size().background(Color::White).padding(24.dp()),
        content = move || {
            Box(
                modifier = Modifier
                    .size_wh(120.dp(), 80.dp())
                    .background(Color::from_argb(0xff3f51b5))
                    .clickable(role = Some(Role::Button), on_click = move || count.set(count.get() + 1)),
                content_alignment = Alignment::Center,
                content = || BasicText("+1"),
            );
            BasicText(format!("Count: {}", count.get()));
        },
    );
}

fn counter(seen: &Rc<Cell<i32>>) -> impl Content + 'static {
    let seen = seen.clone();
    kompozable_lambda!(move || {
        Counter(seen.clone());
    })
}

// ---------------------------------------------------------------------------------------------------------------

fn a_scripts_click_changes_the_shot() {
    let dir = temp_dir("click");
    let (a, b) = (dir.join("a.png"), dir.join("b.png"));
    let script = format!("wait 30;shot {};click 70 70;wait 30;shot {};quit", a.display(), b.display());
    let seen = Rc::new(Cell::new(-1));
    let options = [
        ("KOMPOZ_SCRIPT", script.as_str()),
        ("KOMPOZ_DAMAGE_CHECK", "1"),
        ("KOMPOZ_KEEP_CHECK", "1"),
        ("KOMPOZ_TRACE", "1"),
    ];
    let mut core = started(TestPlatform::new(&options), 360.0, 480.0, counter(&seen));
    let log = core.platform().log.clone();
    run(&mut core);
    assert_eq!(seen.get(), 1, "the click counted");
    let (before, after) = (picture(&a), picture(&b));
    assert_eq!((before.width(), before.height(), after.width(), after.height()), (360, 480, 360, 480));
    let (p, q) = (before.pixels(), after.pixels());
    let differ = p.chunks(4).zip(q.chunks(4)).filter(|(x, y)| x != y).count();
    assert!(differ > 20 && differ < 360 * 480 / 10, "{differ} pixels differ: the count's text");
    // The button's color is where it is drawn, the window white elsewhere.
    let at = |img: &ImageBitmap, x: usize, y: usize| img.pixels()[(y * 360 + x) * 4..][..4].to_vec();
    assert_eq!(at(&after, 30, 30), [0x3f, 0x51, 0xb5, 255]);
    assert_eq!(at(&after, 300, 400), [255, 255, 255, 255]);
    drop(core);
    let log = taken(&log);
    assert!(log.iter().any(|l| l.starts_with("kompoz: recomposition")), "{log:?}");
    assert!(log.iter().any(|l| l.contains("damage check: 0 of")), "{log:?}");
    assert!(log.iter().any(|l| l.contains("keep check: 0 of")), "{log:?}");
    assert!(!log.iter().any(|l| l.contains("GPU validation")), "{log:?}");
    // All of every frame drawn: the same pictures.
    let c = dir.join("c.png");
    let script = format!("wait 30;click 70 70;wait 30;shot {};quit", c.display());
    let options = [("KOMPOZ_SCRIPT", script.as_str()), ("KOMPOZ_FULL_REDRAW", "1")];
    let mut core = started(TestPlatform::new(&options), 360.0, 480.0, counter(&seen));
    run(&mut core);
    drop(core);
    assert!(picture(&c).pixels() == after.pixels(), "a full redraw draws what only the changes drew");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A platform showing the frames' pixels itself (Windows' layered windows) is handed the kept frame after each frame
/// that changed it — what a screenshot of it reads —, and nothing for a frame that changed nothing.
fn a_platform_presenting_pixels_is_handed_each_changed_frame() {
    let dir = temp_dir("pixels");
    let shot = dir.join("after.png");
    let script = format!("wait 10;click 70 70;wait 10;shot {};wait 10;quit", shot.display());
    let seen = Rc::new(Cell::new(-1));
    let mut platform = TestPlatform::new(&[("KOMPOZ_SCRIPT", &script)]);
    let presented = Rc::new(RefCell::new(Vec::new()));
    platform.presented = Some(presented.clone());
    let mut core = started(platform, 200.0, 160.0, counter(&seen));
    run(&mut core);
    drop(core);
    assert_eq!(seen.get(), 1);
    let frames = presented.borrow();
    // The first frame, the click's (its ripple's frames, the count's), not one a frame for the waits.
    assert!(frames.len() >= 2 && frames.len() < 25, "{} frames presented", frames.len());
    assert!(frames.iter().all(|(w, h, p)| (*w, *h) == (200, 160) && p.len() == 200 * 160 * 4));
    let last = &frames.last().unwrap().2;
    assert!(picture(&shot).pixels().as_slice() == last.as_slice(), "the last frame presented is the one shot");
    assert_eq!(last[(30 * 200 + 30) * 4..][..4], [0x3f, 0x51, 0xb5, 255]);
    let _ = std::fs::remove_dir_all(&dir);
}

fn a_resize_gives_the_window_its_size() {
    let dir = temp_dir("resize");
    let shot = dir.join("small.png");
    let script = format!("wait 2;resize 200 120;wait 3;shot {};quit", shot.display());
    let seen = Rc::new(Cell::new(-1));
    let mut core = started(TestPlatform::new(&[("KOMPOZ_SCRIPT", &script)]), 360.0, 480.0, counter(&seen));
    run(&mut core);
    let host = core.host().unwrap();
    assert_eq!(host.viewport_size(), IntSize::new(200, 120));
    let small = picture(&shot);
    assert_eq!((small.width(), small.height()), (200, 120));
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}

fn the_saved_state_goes_to_its_file_and_comes_back() {
    let dir = temp_dir("state");
    let file = dir.join("state.bin");
    let file = file.to_str().unwrap();
    let seen = Rc::new(Cell::new(-1));
    let options = [("KOMPOZ_SCRIPT", "wait 2;click 70 70;wait 2;click 70 70;wait 2;quit"), ("KOMPOZ_STATE_FILE", file)];
    let mut core = started(TestPlatform::new(&options), 360.0, 480.0, counter(&seen));
    run(&mut core);
    drop(core);
    assert_eq!(seen.get(), 2);
    assert!(std::fs::metadata(file).is_ok_and(|m| m.len() > 0), "the state was written");
    // The next run starts where it left.
    let again = Rc::new(Cell::new(-1));
    let options = [("KOMPOZ_SCRIPT", "wait 1;quit"), ("KOMPOZ_STATE_FILE", file)];
    let mut core = started(TestPlatform::new(&options), 360.0, 480.0, counter(&again));
    run(&mut core);
    assert_eq!(again.get(), 2);
    // The command line's address: a deep link.
    assert_eq!(core.host().unwrap().deep_links().pending().as_deref(), Some("kompoz://item/1"));
    drop(core);
    let _ = std::fs::remove_dir_all(&dir);
}

fn frames_are_paced_on_the_displays_beat() {
    let seen = Rc::new(Cell::new(-1));
    let mut core = started(TestPlatform::new(&[]), 100.0, 100.0, counter(&seen));
    assert_eq!(core.frame_due(), None); // (no frame yet: now)
    // The display's time given (a vsync's): the next due 3/5 of a period after it (60 Hz).
    let vsync = core.platform().now();
    let next = core.frame(Some(vsync));
    assert!(!next.quit);
    assert_eq!(core.frame_due(), Some(vsync + 16_666_667 * 3 / 5));
    // On the platform's clock: on the beat of the last (a whole number of periods after it, never before it), the
    // one nearest the frame's start (at most half a period from it), so due 1/10 to 11/10 of a period after it.
    std::thread::sleep(std::time::Duration::from_millis(40));
    let before = core.platform().now();
    core.frame(None);
    let after = core.platform().now();
    let due = core.frame_due().unwrap();
    let beats = (due - 16_666_667 * 3 / 5 - vsync) as f64 / 16_666_667.0;
    assert!((beats - beats.round()).abs() < 1e-6 && beats >= 2.0, "{beats} beats after the vsync");
    assert!(
        due >= before + 16_666_667 / 10 && due <= after + 16_666_667 * 11 / 10,
        "{due} after {before} (the frame ended at {after})"
    );
    // A script in virtual time has its frames at once.
    let mut scripted = started(TestPlatform::new(&[("KOMPOZ_SCRIPT", "wait 5;quit")]), 100.0, 100.0, counter(&seen));
    scripted.frame(None);
    assert_eq!(scripted.frame_due(), None);
    // Work between frames goes to the host's idle work.
    let ran = Rc::new(Cell::new(false));
    let r = ran.clone();
    core.host().unwrap().request_idle_work(
        1,
        0,
        move || {
            r.set(true);
            false
        },
        |_| {},
    );
    core.idle(5_000_000);
    assert!(ran.get());
}

/// (stage 20) A script in virtual time holds its next frame, in real time, while background work is in flight (a
/// media opening on a thread of its own, an image read): no frame meanwhile, its virtual time unmoved, so what the
/// work brings lands at the same frame however long it takes; the frames go on once it is done. In real time
/// (`realtime`) nothing is held.
fn a_scripts_frames_wait_for_background_work() {
    let seen = Rc::new(Cell::new(-1));
    let mut core = started(TestPlatform::new(&[("KOMPOZ_SCRIPT", "wait 20;quit")]), 100.0, 100.0, counter(&seen));
    core.frame(None);
    core.frame(None);
    let time = |core: &AppCore<TestPlatform>| core.host().unwrap().frame_time();
    let before = time(&core);
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let work = kompoz_coroutines::BackgroundWork::begin();
    for _ in 0..5 {
        assert!(core.frame(None).busy, "held, to be called again");
    }
    assert_eq!(time(&core), before, "no frame while the work runs");
    let d = done.clone();
    let thread = std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_millis(30));
        d.store(true, std::sync::atomic::Ordering::SeqCst);
        drop(work);
    });
    // (the frames called on, as the platform's loop does: the next one comes once the work is done)
    while time(&core) == before {
        core.frame(None);
    }
    assert!(done.load(std::sync::atomic::Ordering::SeqCst), "a frame before the work was done");
    assert_eq!(time(&core), before + 16_666_667, "the next frame at the next virtual time");
    thread.join().unwrap();
    // In real time a script's frames don't wait.
    let mut real =
        started(TestPlatform::new(&[("KOMPOZ_SCRIPT", "realtime;wait 20;quit")]), 100.0, 100.0, counter(&seen));
    real.frame(None);
    let work = kompoz_coroutines::BackgroundWork::begin();
    let at = time(&real);
    std::thread::sleep(std::time::Duration::from_millis(2));
    real.frame(None);
    assert_ne!(time(&real), at, "a frame in real time with the work in flight");
    drop(work);
}

/// A target recording drops.
struct Drops(Log);

impl DragAndDropTarget for Drops {
    fn on_drop(&self, event: &DragAndDropEvent) -> bool {
        let data = event.transfer_data.clone().unwrap_or_default();
        push(&self.0, format!("drop {:?} {:?} {:?}", data.mime_types(), data.text(), data.files()));
        true
    }
}

fn the_platforms_events_are_the_hosts_input() {
    let log = new_log();
    let l = log.clone();
    let drops: Rc<dyn DragAndDropTarget> = Rc::new(Drops(log.clone()));
    let mut platform = TestPlatform::new(&[]);
    platform.scale = 2.0;
    platform.point_to_px = 1.5;
    let content = kompozable_lambda!(move || {
        let l = l.clone();
        let record = move |label: &'static str| {
            let l = l.clone();
            move |_: &AwaitPointerEventScope, e: &PointerEvent| {
                let c = &e.changes[0];
                let mut entry = format!("{label} {},{}", c.position.x, c.position.y);
                match label {
                    "scroll" => entry += &format!(" d{},{}", c.scroll_delta.x, c.scroll_delta.y),
                    "scale" => entry += &format!(" x{:.4} r{}", c.scale_factor, c.rotation),
                    "pan" => entry += &format!(" o{},{}", c.pan_offset.x, c.pan_offset.y),
                    _ => entry += &format!(" {:?}", c.r#type),
                }
                if matches!(c.r#type, PointerType::Stylus | PointerType::Eraser) {
                    entry += &format!(" p{} b{}", c.pressure, e.buttons.0);
                }
                if let Some(b) = e.button {
                    entry += &format!(" b{}", b.index());
                }
                push(&l, entry);
                if matches!(label, "scroll" | "scale") {
                    c.consume();
                }
            }
        };
        Box(modifier = Modifier
            .fill_max_size()
            .on_pointer_event(PointerEventType::Press, on_event = record("press"))
            .on_pointer_event(PointerEventType::Release, on_event = record("release"))
            .on_pointer_event(PointerEventType::Scroll, on_event = record("scroll"))
            .on_pointer_event(PointerEventType::ScaleChange, on_event = record("scale"))
            .on_pointer_event(PointerEventType::PanMove, on_event = record("pan"))
            .drag_and_drop_target(|_: &DragAndDropEvent| true, drops.clone()));
    });
    let mut core = started(platform, 300.0, 300.0, content);
    core.frame(None);
    let none = KeyModifiers::None;
    let ctrl = KeyModifiers::Ctrl;
    // Points become px (1.5 a point); the left button presses, the others are buttons of the mouse's events.
    for e in [
        Event::MouseMove { x: 10.0, y: 20.0, modifiers: none, time: -1 },
        Event::MouseDown { x: 10.0, y: 20.0, button: MouseButton::Left, modifiers: none, time: -1 },
        Event::MouseUp { x: 10.0, y: 20.0, button: MouseButton::Left, modifiers: none, time: -1 },
        Event::MouseDown { x: 10.0, y: 20.0, button: MouseButton::Right, modifiers: none, time: -1 },
        Event::MouseUp { x: 10.0, y: 20.0, button: MouseButton::Right, modifiers: none, time: -1 },
    ] {
        core.handle(&e);
    }
    assert_eq!(
        taken(&log),
        ["press 15,30 Mouse b0", "release 15,30 Mouse b0", "press 15,30 Mouse b1", "release 15,30 Mouse b1"]
    );
    // The wheel's notches as they come (Compose's scroll deltas: the scrollables make a notch 64 dp), its up a
    // scroll up; parts of notches as they come.
    core.handle(&Event::Wheel { x: 10.0, y: 20.0, dx: 0.0, dy: 1.0, modifiers: none, time: -1 });
    core.handle(&Event::Wheel { x: 10.0, y: 20.0, dx: 0.5, dy: -0.25, modifiers: none, time: -1 });
    assert_eq!(taken(&log), ["scroll 15,30 d0,-1", "scroll 15,30 d0.5,0.25"]);
    // Shift turns a vertical turn sideways, down to the right (Compose for desktop's); a turn with a horizontal part
    // (macOS's and the browsers', turned already) as it comes.
    let shift = KeyModifiers::Shift;
    core.handle(&Event::Wheel { x: 10.0, y: 20.0, dx: 0.0, dy: -1.0, modifiers: shift, time: -1 });
    core.handle(&Event::Wheel { x: 10.0, y: 20.0, dx: -2.0, dy: 0.0, modifiers: shift, time: -1 });
    assert_eq!(taken(&log), ["scroll 15,30 d1,-0", "scroll 15,30 d-2,-0"]);
    // Ctrl+wheel zooms (1.1 a notch), Ctrl+Shift+wheel turns (15° a notch); a touchpad pinches.
    core.handle(&Event::Wheel { x: 10.0, y: 20.0, dx: 0.0, dy: 2.0, modifiers: ctrl, time: -1 });
    core.handle(&Event::Wheel { x: 10.0, y: 20.0, dx: 0.0, dy: 1.0, modifiers: ctrl | KeyModifiers::Shift, time: -1 });
    core.handle(&Event::PinchBegin { x: 20.0, y: 20.0 });
    core.handle(&Event::Pinch { x: 20.0, y: 20.0, scale: 1.5, rotation: 10.0 });
    core.handle(&Event::PinchEnd { x: 20.0, y: 20.0 });
    assert_eq!(taken(&log), ["scale 15,30 x1.2100 r0", "scale 15,30 x1.0000 r-15", "scale 30,30 x1.5000 r10"]);
    assert_eq!(core.host().unwrap().keyboard_modifiers(), ctrl | KeyModifiers::Shift); // (what the wheel carried)
    // A touchpad's pan (Windows' DirectManipulation): its offsets in px, about the pointer.
    core.handle(&Event::PanBegin { x: 20.0, y: 20.0 });
    core.handle(&Event::Pan { x: 20.0, y: 20.0, dx: 2.0, dy: -4.0 });
    core.handle(&Event::PanEnd { x: 20.0, y: 20.0 });
    assert_eq!(taken(&log), ["pan 30,30 o3,-6"]);
    // A finger: pressed and lifted (and hovering no more).
    core.handle(&Event::TouchDown { pointer: 3, x: 40.0, y: 40.0, time: -1 });
    core.handle(&Event::TouchUp { pointer: 3, x: 40.0, y: 40.0, time: -1 });
    assert_eq!(taken(&log), ["press 60,60 Touch", "release 60,60 Touch"]);
    // A stylus: near, touching (its pressure and barrel buttons), lifted, gone; its eraser touching as it comes.
    let stylus = |pointer, eraser, down, pressure, buttons| Event::Stylus {
        pointer,
        eraser,
        x: 40.0,
        y: 40.0,
        down,
        pressure,
        buttons,
        time: -1,
    };
    for e in [
        stylus(7, false, false, 0.0, 0),
        stylus(7, false, true, 0.5, 2),
        stylus(7, false, false, 0.0, 0),
        Event::StylusLeft { pointer: 7 },
        stylus(8, true, true, 1.0, 0),
        Event::StylusLeft { pointer: 8 },
    ] {
        core.handle(&e);
    }
    assert_eq!(
        taken(&log),
        [
            "press 60,60 Stylus p0.5 b2",
            "release 60,60 Stylus p0 b0",
            "press 60,60 Eraser p1 b0",
            "release 60,60 Eraser p0 b0"
        ]
    );
    // Keys carry their modifiers; text and an input method's go to the editor's session.
    let edits = new_log();
    let e = edits.clone();
    let session = core.host().unwrap().text_input_service().start_input(
        TextEditState::default(),
        ImeOptions::default(),
        move |c: &[EditCommand]| push(&e, format!("{c:?}")),
        |_| {},
    );
    core.handle(&Event::KeyDown {
        key: Key::A,
        code_point: 'a' as i32,
        modifiers: KeyModifiers::Shift,
        time: -1,
        from_soft_keyboard: false,
    });
    assert_eq!(core.host().unwrap().keyboard_modifiers(), KeyModifiers::Shift);
    core.handle(&Event::Text("ş".into()));
    // The composing text's caret after it (or hidden), at its start, or a part of it highlighted.
    core.handle(&Event::Preedit { text: "ka".into(), cursor: Some((2, 2)) });
    core.handle(&Event::Preedit { text: "ka".into(), cursor: None });
    core.handle(&Event::Preedit { text: "ka".into(), cursor: Some((0, 0)) });
    core.handle(&Event::Preedit { text: "kar".into(), cursor: Some((1, 3)) });
    core.handle(&Event::Preedit { text: String::new(), cursor: None });
    core.handle(&Event::DeleteSurroundingText { before: 1, after: 0 });
    // A text service's selection (the part it reconverts).
    core.handle(&Event::SetSelection { start: 0, end: 1 });
    assert_eq!(
        taken(&edits),
        [
            "[CommitText { text: \"ş\", new_cursor_position: 1 }]",
            "[SetComposingText { text: \"ka\", new_cursor_position: 1 }]",
            "[SetComposingText { text: \"ka\", new_cursor_position: 1 }]",
            "[SetComposingText { text: \"ka\", new_cursor_position: 1 }, SetSelection { start: 2, end: 2 }]",
            "[SetComposingText { text: \"kar\", new_cursor_position: 1 }, SetSelection { start: 3, end: 5 }]",
            "[SetComposingText { text: \"\", new_cursor_position: 1 }]",
            "[DeleteSurroundingText { before: 1, after: 0 }]",
            "[SetSelection { start: 0, end: 1 }]",
        ]
    );
    session.dispose();
    // Files dropped from a file manager: a uri-list; text from a browser: plain text; nothing: it left. (A path as the
    // system writes it: a drive's on Windows.)
    let (dropped_path, dropped_uri) = if cfg!(windows) {
        ("C:\\tmp\\a b.png", "file:///C:/tmp/a%20b.png")
    } else {
        ("/tmp/a b.png", "file:///tmp/a%20b.png")
    };
    for e in [
        Event::DropBegin { x: 20.0, y: 20.0, mime_types: Vec::new() },
        Event::DropMove { x: 21.0, y: 20.0 },
        Event::DropFile { x: 21.0, y: 20.0, path: dropped_path.to_string() },
        Event::DropComplete { x: 21.0, y: 20.0 },
        Event::DropMove { x: 20.0, y: 20.0 },
        Event::DropText { x: 20.0, y: 20.0, text: "merhaba".into() },
        Event::DropComplete { x: 20.0, y: 20.0 },
        Event::DropBegin { x: 20.0, y: 20.0, mime_types: Vec::new() },
        Event::DropComplete { x: 20.0, y: 20.0 },
    ] {
        core.handle(&e);
    }
    assert_eq!(
        taken(&log),
        [
            format!("drop [\"text/uri-list\"] {dropped_uri:?} [{dropped_path:?}]"),
            "drop [\"text/plain\"] \"merhaba\" []".to_string(),
        ]
    );
    // A quit.
    core.handle(&Event::Quit);
    assert!(core.frame(None).quit);
}

fn the_title_bar_frames_the_content_and_asks_the_window() {
    // The window's frame around the app's content while the platform reports a title bar: 40 dp across the top (80
    // px at 2 px a dp), the content below; what it asks goes to the platform in its points (1.5 px each).
    let seen = Rc::new(Cell::new(-1));
    let mut platform = TestPlatform::new(&[]);
    platform.scale = 2.0;
    platform.point_to_px = 1.5;
    platform.title_bar = Some(TitleBar { end: vec![WindowButton::Close], ..TitleBar::default() });
    let actions = platform.window_actions.clone();
    let mut core = started(platform, 300.0, 300.0, counter(&seen));
    core.frame(None);
    assert!(core.title_bar().get().is_some());
    let click = |core: &mut AppCore<TestPlatform>, x: f32, y: f32, button: MouseButton| {
        let none = KeyModifiers::None;
        core.handle(&Event::MouseMove { x, y, modifiers: none, time: -1 });
        core.handle(&Event::MouseDown { x, y, button, modifiers: none, time: -1 });
        core.handle(&Event::MouseUp { x, y, button, modifiers: none, time: -1 });
        core.frame(None);
    };
    assert_eq!(seen.get(), 0);
    // The bar where the counter's button was; the button below it.
    click(&mut core, 70.0, 40.0, MouseButton::Left);
    assert_eq!(seen.get(), 0);
    click(&mut core, 70.0, 120.0, MouseButton::Left);
    assert_eq!(seen.get(), 1);
    // The menu where the bar was pressed with the secondary button; the close button (28 dp, 8 from the end).
    click(&mut core, 100.0, 20.0, MouseButton::Right);
    click(&mut core, 170.0, 25.0, MouseButton::Left);
    assert_eq!(taken(&actions), ["Menu 100,20", "Close 0,0"]);
    // No bar (the compositor decorates the window now): the content the whole window again, its count kept.
    core.platform_mut().title_bar = None;
    core.handle(&Event::MetricsChanged);
    core.frame(None);
    assert!(core.title_bar().get().is_none());
    click(&mut core, 70.0, 40.0, MouseButton::Left);
    assert_eq!(seen.get(), 2);
    click(&mut core, 100.0, 20.0, MouseButton::Right);
    assert!(taken(&actions).is_empty());
}

fn metrics_are_read_once_before_the_next_input_or_frame() {
    let seen = Rc::new(Cell::new(-1));
    let platform = TestPlatform::new(&[]);
    let read = platform.metrics_read.clone();
    let mut core = started(platform, 100.0, 100.0, counter(&seen));
    let after_start = read.get();
    assert_eq!(after_start, 1);
    // Window events say the metrics changed: read once, when input or a frame comes.
    for e in [Event::Resized, Event::MetricsChanged, Event::FocusGained, Event::MetricsChanged] {
        core.handle(&e);
    }
    assert_eq!(read.get(), after_start);
    core.handle(&Event::MouseMove { x: 1.0, y: 1.0, modifiers: KeyModifiers::None, time: -1 });
    assert_eq!(read.get(), after_start + 1);
    core.frame(None);
    assert_eq!(read.get(), after_start + 1);
    core.handle(&Event::MetricsChanged);
    core.frame(None);
    assert_eq!(read.get(), after_start + 2);
}

// ---- A swapchain faked over the device ----------------------------------------------------------------------------

/// What the fake swapchain saw.
#[derive(Default)]
struct SwapchainLog {
    presents: Cell<u32>,
    /// Frames presented without the image discarded: only what changed copied over it.
    partial: Cell<u32>,
    /// Frames whose presented image wasn't the kept frame.
    wrong: RefCell<Vec<String>>,
    /// The platform's media probes, and how many there were when the first frame was presented.
    probes: Rc<Cell<u32>>,
    probes_at_first_present: Cell<Option<u32>>,
}

/// A device presenting into textures of its own, three in turn, each holding what was last presented into it (its
/// age told as a swapchain's), each presented one compared with the kept frame.
struct FakeSwapchain {
    inner: Box<dyn Device>,
    drawable: Box<dyn Fn() -> (i32, i32)>,
    images: Vec<Texture>,
    shown_at: Vec<u32>,
    next: usize,
    acquired: Option<usize>,
    discarded: bool,
    /// The kept frame: the last render target made at the drawable's size.
    kept: Option<TextureId>,
    log: Rc<SwapchainLog>,
}

impl FakeSwapchain {
    fn image(&mut self) -> Option<TextureId> {
        let (w, h) = (self.drawable)();
        if self.images.first().is_none_or(|t| t.width() != w || t.height() != h) {
            let usage = TextureUsage::SAMPLED | TextureUsage::RENDER_TARGET;
            self.images = (0..3).filter_map(|_| self.inner.create_texture(w, h, Format::Rgba8, usage)).collect();
            self.shown_at = vec![0; self.images.len()];
            self.next = 0;
        }
        self.images.get(self.next).map(Texture::id)
    }
}

macro_rules! passed_on {
    ($($name:ident(&self $(, $arg:ident: $ty:ty)*) -> $ret:ty;)*) => {
        $(fn $name(&self $(, $arg: $ty)*) -> $ret { self.inner.$name($($arg),*) })*
    };
}

macro_rules! passed_on_mut {
    ($($name:ident(&mut self $(, $arg:ident: $ty:ty)*) -> $ret:ty;)*) => {
        $(fn $name(&mut self $(, $arg: $ty)*) -> $ret { self.inner.$name($($arg),*) })*
    };
}

impl Device for FakeSwapchain {
    passed_on! {
        backend(&self) -> Backend;
        device_name(&self) -> String;
        validation_errors(&self) -> u32;
        clip_y_down(&self) -> bool;
        pipeline_factory(&self) -> Option<Arc<dyn PipelineFactory>>;
    }
    passed_on_mut! {
        create_pipeline(&mut self, desc: &PipelineDesc<'_>) -> Option<Pipeline>;
        begin_frame(&mut self) -> ();
        write_frame_data(&mut self, data: &[u8], alignment: usize) -> Option<BufferRef>;
        upload(&mut self, texture: TextureId, region: IRect, pixels: &[u8], row_bytes: usize) -> ();
        begin_pass(&mut self, target: TextureId, clear: Option<ClearColor>, reads: &[TextureId], area: Option<IRect>) -> ();
        set_pipeline(&mut self, pipeline: PipelineId) -> ();
        set_scissor(&mut self, rect: IRect) -> ();
        set_uniforms(&mut self, data: &[u8]) -> ();
        set_texture(&mut self, slot: usize, texture: TextureId, sampler: Sampler) -> ();
        draw(&mut self, instances: Option<BufferRef>, vertex_count: u32, instance_count: u32) -> ();
        keep_until_done(&mut self, object: Box<dyn std::any::Any>) -> ();
        end_pass(&mut self) -> ();
        generate_mipmaps(&mut self, texture: TextureId) -> ();
        copy_texture(&mut self, source: TextureId, region: IRect, destination: TextureId, x: i32, y: i32) -> ();
        read_pixels(&mut self, texture: TextureId, region: IRect) -> Vec<u8>;
        set_gpu_timing(&mut self, on: bool) -> bool;
        take_gpu_times(&mut self) -> Vec<GpuFrameTime>;
        wait_idle(&mut self) -> ();
    }

    fn create_texture(&mut self, width: i32, height: i32, format: Format, usage: TextureUsage) -> Option<Texture> {
        let t = self.inner.create_texture(width, height, format, usage)?;
        if (width, height) == (self.drawable)() && usage.contains(TextureUsage::RENDER_TARGET) {
            self.kept = Some(t.id());
        }
        Some(t)
    }

    fn swapchain_format(&self) -> Format {
        Format::Rgba8
    }

    fn swapchain_texture(&mut self) -> Option<TextureId> {
        let image = self.image()?;
        self.acquired = Some(self.next);
        self.discarded = false;
        Some(image)
    }

    fn swapchain_age(&self) -> i32 {
        match self.acquired {
            Some(i) if self.shown_at[i] > 0 => (self.log.presents.get() - self.shown_at[i] + 1) as i32,
            _ => 0,
        }
    }

    fn discard(&mut self, texture: TextureId) {
        if self.acquired.and_then(|i| self.images.get(i)).is_some_and(|t| t.id() == texture) {
            self.discarded = true;
        }
        self.inner.discard(texture);
    }

    fn end_frame(&mut self, present: bool) {
        if let (true, Some(i)) = (present, self.acquired.take()) {
            let image = self.images[i].id();
            let all = image.bounds();
            let shown = self.inner.read_pixels(image, all);
            let kept = self.kept.map(|k| self.inner.read_pixels(k, all)).unwrap_or_default();
            let n = self.log.presents.get() + 1;
            self.log.presents.set(n);
            if n == 1 {
                self.log.probes_at_first_present.set(Some(self.log.probes.get()));
            }
            if shown != kept {
                let differ = shown.chunks(4).zip(kept.chunks(4)).filter(|(a, b)| a != b).count();
                self.log.wrong.borrow_mut().push(format!("present {n}: {differ} pixels differ"));
            }
            if !self.discarded {
                self.log.partial.set(self.log.partial.get() + 1);
            }
            self.shown_at[i] = n;
            self.next = (i + 1) % self.images.len();
        }
        self.inner.end_frame(false);
    }
}

fn the_kept_frame_reaches_swapchain_images_of_every_age() {
    let seen = Rc::new(Cell::new(-1));
    let mut script = String::from("wait 3");
    for _ in 0..7 {
        script += ";click 70 70;wait 1";
    }
    script += ";resize 300 200;wait 2;click 70 70;wait 2;quit";
    let platform = TestPlatform::new(&[("KOMPOZ_SCRIPT", &script)]);
    let probes = platform.probes.clone();
    let platform_log = platform.log.clone();
    let log = Rc::new(SwapchainLog { probes: probes.clone(), ..SwapchainLog::default() });
    let l = log.clone();
    let mut core = AppCore::new(platform, config(360.0, 480.0), Rc::new(counter(&seen)));
    core.set_device_factory(Box::new(move |backend, surface: Surface| {
        let Surface { drawable_size, pipeline_cache, .. } = surface;
        let drawable = drawable_size.ok_or("a drawable size")?;
        let inner = device::create(backend, Surface { pipeline_cache, ..Surface::default() })?;
        Ok(Box::new(FakeSwapchain {
            inner,
            drawable,
            images: Vec::new(),
            shown_at: Vec::new(),
            next: 0,
            acquired: None,
            discarded: false,
            kept: None,
            log: l.clone(),
        }))
    }));
    assert!(core.start());
    run(&mut core);
    drop(core);
    assert_eq!(seen.get(), 8);
    let messages = taken(&platform_log);
    assert!(!messages.iter().any(|l| l.contains("GPU validation")), "{messages:?}");
    let wrong = log.wrong.borrow().clone();
    assert!(wrong.is_empty(), "{wrong:?}");
    // Every click shown, most of them copying only what changed (each image three frames old).
    assert!(log.presents.get() >= 9, "{} presents", log.presents.get());
    assert!(
        log.partial.get() >= 5,
        "{} of {} presents copied only what changed",
        log.partial.get(),
        log.presents.get()
    );
    // The microphone and camera looked for after the first frame shown (and as the media are asked for since).
    assert_eq!(log.probes_at_first_present.get(), Some(0));
    assert!(probes.get() >= 1);
}

// ---------------------------------------------------------------------------------------------------------------

/// The app's lifecycle follows the window, as CMP's ComposeContainer has it: resumed
/// while focused, started while shown without the focus, created while minimized or hidden (whatever the focus);
/// restored and shown again it goes back up; the core dropped (the host gone), it is destroyed — paused, stopped,
/// destroyed, its observers told each step. A phone's background events don't move a desktop's.
fn the_windows_events_move_the_apps_lifecycle() {
    let mut core = started(TestPlatform::new(&[]), 100.0, 100.0, kompozable_lambda!(|| {}));
    let state = |core: &AppCore<TestPlatform>| core.host().unwrap().lifecycle_owner().lifecycle().current_state();
    let events = new_log();
    let e = events.clone();
    let observer: Rc<dyn LifecycleObserver> =
        Rc::new(move |_: &dyn LifecycleOwner, event: LifecycleEvent| push(&e, event.name()));
    core.host().unwrap().lifecycle_owner().lifecycle().add_observer(observer);
    assert_eq!(state(&core), LifecycleState::Resumed);
    assert_eq!(taken(&events), ["ON_CREATE", "ON_START", "ON_RESUME"]);
    let steps = [
        (Event::FocusLost, LifecycleState::Started),
        (Event::Minimized, LifecycleState::Created),
        (Event::FocusGained, LifecycleState::Created), // (minimized: focused or not)
        (Event::Restored, LifecycleState::Resumed),
        (Event::Hidden, LifecycleState::Created),
        (Event::Maximized, LifecycleState::Created), // (still hidden)
        (Event::Shown, LifecycleState::Resumed),
        (Event::WillEnterBackground, LifecycleState::Resumed), // (a phone's)
        (Event::DidEnterBackground, LifecycleState::Resumed),
        (Event::FocusLost, LifecycleState::Started),
    ];
    for (event, expected) in steps {
        core.handle(&event);
        assert_eq!(state(&core), expected, "after {event:?}");
    }
    taken(&events);
    drop(core);
    assert_eq!(taken(&events), ["ON_STOP", "ON_DESTROY"]);
}

/// What changes in a minimized window, or one out of sight, is drawn as it comes back, not before.
fn an_unseen_window_is_not_drawn() {
    let (tick, draws) = (mutable_state_of(0), Rc::new(Cell::new(0)));
    let (t, d) = (tick.clone(), draws.clone());
    let content = kompozable_lambda!(move || {
        let (t, d) = (t.clone(), d.clone());
        Box(modifier = Modifier.size(10.dp()).draw_behind(move |_| {
            t.get();
            d.set(d.get() + 1);
        }));
    });
    let mut core = started(TestPlatform::new(&[]), 100.0, 100.0, content);
    let changed = |core: &mut AppCore<TestPlatform>| {
        let before = draws.get();
        tick.set(tick.get() + 1);
        for _ in 0..3 {
            core.frame(None);
            core.read_frame(0, 0, 1, 1); // (the render thread done with it)
        }
        draws.get() > before
    };
    for _ in 0..6 {
        changed(&mut core); // (its first frames)
    }
    for (gone, back) in [(Event::Minimized, Event::Restored), (Event::Hidden, Event::Shown)] {
        assert!(changed(&mut core));
        core.handle(&gone);
        assert!(!changed(&mut core), "{gone:?}");
        core.handle(&back);
        assert!(changed(&mut core), "{back:?}");
    }
}

/// (stage 19) The activity's picture-in-picture on a desktop, Android's API: entered (its window a quarter of the
/// screen's width at its bottom right, its aspect ratio the parameters'; the activity told, paused as Android's is),
/// its controls over the content (shown as the pointer comes: the close button minimizes the window — the activity
/// stopped —, the expand button brings it back to the front), entered by itself as the window is minimized while its
/// parameters say so; on a platform that changes the window in place and on one that opens it anew (Wayland's).
fn picture_in_picture_on_a_desktop() {
    // (stage 20 U2: kompoz-pip's backend, as the library gives it as an app starts)
    kompoz_platform::set_pip_backend(Some(kompoz_pip::backend()));
    for support in [PipChange::InPlace, PipChange::Reopen] {
        let mut platform = TestPlatform::new(&[]);
        platform.pip = support;
        platform.screen = Some((0, 0, 1920, 1080));
        let asked = platform.window_actions.clone();
        let activity: Rc<RefCell<Option<Rc<dyn ComponentActivity>>>> = Rc::default();
        let in_pip = Rc::new(Cell::new(false));
        let (a, p) = (activity.clone(), in_pip.clone());
        let content = kompozable_lambda!(move || {
            *a.borrow_mut() = LocalActivity.current();
            p.set(remember_is_in_pip_mode());
            Box(modifier = Modifier.fill_max_size().background(Color::White));
        });
        let mut core = started(platform, 400.0, 300.0, content);
        core.frame(None);
        taken(&asked);
        let state = |core: &AppCore<TestPlatform>| core.host().unwrap().lifecycle_owner().lifecycle().current_state();
        let activity = activity.borrow().clone().expect("the activity");
        let frames = |core: &mut AppCore<TestPlatform>| {
            for _ in 0..3 {
                core.frame(None);
                core.read_frame(0, 0, 1, 1);
            }
        };
        let click = |core: &mut AppCore<TestPlatform>, x: f32, y: f32| {
            let none = KeyModifiers::None;
            core.handle(&Event::MouseMove { x, y, modifiers: none, time: -1 });
            frames(core); // (its controls shown as the pointer comes)
            core.handle(&Event::MouseDown { x, y, button: MouseButton::Left, modifiers: none, time: -1 });
            core.handle(&Event::MouseUp { x, y, button: MouseButton::Left, modifiers: none, time: -1 });
            frames(core);
        };
        assert_eq!(activity.max_num_picture_in_picture_actions(), 3, "{support:?}");
        let params = PictureInPictureParamsBuilder()
            .set_aspect_ratio(Some(Rational(16, 9)))
            .set_auto_enter_enabled(true)
            .build();
        assert!(activity.enter_picture_in_picture_mode(&params));
        frames(&mut core);
        core.handle(&Event::Resized);
        frames(&mut core);
        assert!(
            core.in_picture_in_picture() && activity.is_in_picture_in_picture_mode() && in_pip.get(),
            "{support:?}"
        );
        assert_eq!(state(&core), LifecycleState::Started, "paused in it, as Android's activity is");
        let window = "480x270 at Some((1424, 794)) Some((16, 9))";
        let entered = match support {
            PipChange::InPlace => vec![format!("pip {window}")],
            _ => vec![format!("open (480.0, 270.0) minimized false pip {window}")],
        };
        assert_eq!(taken(&asked), entered);
        assert_eq!(core.platform().pixel_size(), (480, 270));
        // Closed by its controls' close button (8 + 16 dp from the top right): minimized, stopped.
        click(&mut core, 480.0 - 20.0, 20.0);
        assert!(!core.in_picture_in_picture() && !activity.is_in_picture_in_picture_mode() && !in_pip.get());
        assert_eq!(state(&core), LifecycleState::Created);
        let closed = match support {
            PipChange::InPlace => vec!["pip none".to_string(), "minimized true".into()],
            _ => vec!["open (400.0, 300.0) minimized true pip none".to_string()],
        };
        assert_eq!(taken(&asked), closed);
        // Back; then minimized: in it by itself (its parameters' auto-enter), expanded back by its controls.
        core.handle(&Event::Restored);
        core.handle(&Event::Resized);
        frames(&mut core);
        assert_eq!(state(&core), LifecycleState::Resumed);
        core.handle(&Event::Minimized);
        frames(&mut core);
        core.handle(&Event::Resized);
        frames(&mut core);
        assert!(core.in_picture_in_picture() && in_pip.get(), "auto-entered: {support:?}");
        assert_eq!(state(&core), LifecycleState::Started);
        assert_eq!(taken(&asked), entered);
        click(&mut core, 240.0, 135.0);
        assert!(!core.in_picture_in_picture() && !in_pip.get());
        let expanded = match support {
            PipChange::InPlace => vec!["pip none".to_string(), "to front".into()],
            _ => vec!["open (400.0, 300.0) minimized false pip none".to_string(), "to front".into()],
        };
        assert_eq!(taken(&asked), expanded);
        assert_eq!(state(&core), LifecycleState::Resumed);
    }
    // Where the platform has none: the activity's entering fails, as it does off Android (no window changed).
    let mut core = started(TestPlatform::new(&[]), 100.0, 100.0, kompozable_lambda!(|| {}));
    core.frame(None);
    assert!(!core.in_picture_in_picture());
}

// ---- The render thread: frames handed over while one is in flight -------------------------------------------------

/// A gate the render thread's device waits at as a frame begins (a long GPU frame: the first frame's pipelines
/// compiled by a software GPU), opened by the test.
#[derive(Default)]
struct Gate {
    open: std::sync::Mutex<bool>,
    opened: std::sync::Condvar,
}

impl Gate {
    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.opened.wait(open).unwrap();
        }
    }

    fn set(&self, open: bool) {
        *self.open.lock().unwrap() = open;
        self.opened.notify_all();
    }

    /// Opened from another thread after `ms` (while the UI thread waits for the render thread).
    fn open_after(self: &Arc<Gate>, ms: u64) -> std::thread::JoinHandle<()> {
        let gate = self.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            gate.set(true);
        })
    }
}

/// What the device on the render thread did, in order, and on which thread.
type DeviceLog = Arc<std::sync::Mutex<Vec<String>>>;

/// A device made on the render thread (the core's render device factory) over a real one: its frames begin at the
/// gate, and what it does is logged (each frame's drawable size, the thread it ran on).
struct GatedDevice {
    inner: Box<dyn Device>,
    drawable: Box<dyn Fn() -> (i32, i32) + Send>,
    gate: Arc<Gate>,
    log: DeviceLog,
}

impl GatedDevice {
    fn note(&self, what: String) {
        self.log.lock().unwrap().push(what);
    }
}

impl Drop for GatedDevice {
    fn drop(&mut self) {
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        self.note(format!("dropped on {thread}"));
    }
}

/// Notes a thread's end in a device's log: kept in the thread's own storage, which the thread lets go of as its
/// function has returned — before a `join` of it returns.
struct ThreadEnd(DeviceLog, String);

impl Drop for ThreadEnd {
    fn drop(&mut self) {
        self.0.lock().unwrap().push(format!("ended {}", self.1));
    }
}

thread_local! {
    // (const already: clippy's missing_const_for_thread_local still names it on Android's targets, where std's
    // thread_local! expands a value that needs dropping through its lazy form)
    #[allow(clippy::missing_const_for_thread_local)]
    static THREAD_END: RefCell<Option<ThreadEnd>> = const { RefCell::new(None) };
}

impl Device for GatedDevice {
    passed_on! {
        backend(&self) -> Backend;
        device_name(&self) -> String;
        validation_errors(&self) -> u32;
        clip_y_down(&self) -> bool;
        pipeline_factory(&self) -> Option<Arc<dyn PipelineFactory>>;
        swapchain_format(&self) -> Format;
    }
    passed_on_mut! {
        create_texture(&mut self, width: i32, height: i32, format: Format, usage: TextureUsage) -> Option<Texture>;
        create_pipeline(&mut self, desc: &PipelineDesc<'_>) -> Option<Pipeline>;
        swapchain_texture(&mut self) -> Option<TextureId>;
        write_frame_data(&mut self, data: &[u8], alignment: usize) -> Option<BufferRef>;
        upload(&mut self, texture: TextureId, region: IRect, pixels: &[u8], row_bytes: usize) -> ();
        begin_pass(&mut self, target: TextureId, clear: Option<ClearColor>, reads: &[TextureId], area: Option<IRect>) -> ();
        set_pipeline(&mut self, pipeline: PipelineId) -> ();
        set_scissor(&mut self, rect: IRect) -> ();
        set_uniforms(&mut self, data: &[u8]) -> ();
        set_texture(&mut self, slot: usize, texture: TextureId, sampler: Sampler) -> ();
        draw(&mut self, instances: Option<BufferRef>, vertex_count: u32, instance_count: u32) -> ();
        keep_until_done(&mut self, object: Box<dyn std::any::Any>) -> ();
        end_pass(&mut self) -> ();
        generate_mipmaps(&mut self, texture: TextureId) -> ();
        discard(&mut self, texture: TextureId) -> ();
        copy_texture(&mut self, source: TextureId, region: IRect, destination: TextureId, x: i32, y: i32) -> ();
        read_pixels(&mut self, texture: TextureId, region: IRect) -> Vec<u8>;
        set_gpu_timing(&mut self, on: bool) -> bool;
        take_gpu_times(&mut self) -> Vec<GpuFrameTime>;
    }

    fn begin_frame(&mut self) {
        self.gate.wait();
        let (w, h) = (self.drawable)();
        let thread = std::thread::current().name().unwrap_or("?").to_string();
        // (the thread that draws: its end noted where this device's doings are)
        THREAD_END.with(|end| {
            end.borrow_mut().get_or_insert_with(|| ThreadEnd(self.log.clone(), thread.clone()));
        });
        self.note(format!("begin {w}x{h} on {thread}"));
        self.inner.begin_frame();
    }

    fn end_frame(&mut self, present: bool) {
        self.inner.end_frame(present);
        self.note("end".to_string());
    }

    fn surface_changed(&mut self) {
        self.inner.surface_changed();
        self.note("surface changed".to_string());
    }

    fn wait_idle(&mut self) {
        self.inner.wait_idle();
        self.note("idle".to_string());
    }
}

/// A core on the headless platform drawing the counter on the render thread, through a gated device; the gate and
/// what the device did.
fn gated_core(width: f32, height: f32, seen: &Rc<Cell<i32>>) -> (AppCore<TestPlatform>, Arc<Gate>, DeviceLog) {
    gated_core_of(TestPlatform::new(&[]), width, height, counter(seen))
}

/// The same with a platform and content of the test's.
fn gated_core_of(
    platform: TestPlatform,
    width: f32,
    height: f32,
    content: impl Content + 'static,
) -> (AppCore<TestPlatform>, Arc<Gate>, DeviceLog) {
    let gate = Arc::new(Gate::default());
    gate.set(true);
    let log = DeviceLog::default();
    let mut core = AppCore::new(platform, config(width, height), Rc::new(content));
    let (g, l) = (gate.clone(), log.clone());
    core.set_render_device_factory(Arc::new(move |backend, surface: Surface| {
        let Surface { drawable_size, pipeline_cache, .. } = surface;
        let drawable = drawable_size.ok_or("a drawable size")?;
        let inner = device::create(backend, Surface { pipeline_cache, ..Surface::default() })?;
        Ok(Box::new(GatedDevice { inner, drawable, gate: g.clone(), log: l.clone() }))
    }));
    assert!(core.start(), "the core starts");
    (core, gate, log)
}

/// Frames until the core has nothing more to draw and the render thread has drawn all it was handed (`read_frame`
/// waits for what was posted before it).
fn settle(core: &mut AppCore<TestPlatform>) {
    for _ in 0..200 {
        core.frame(None);
        core.read_frame(0, 0, 1, 1);
        core.frame(None); // (what was left to draw while the render thread was behind)
        core.read_frame(0, 0, 1, 1);
        if !core.host().unwrap().has_pending_work() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    panic!("the core didn't settle");
}

fn begun(log: &DeviceLog) -> Vec<String> {
    log.lock().unwrap().iter().filter(|l| l.starts_with("begin")).cloned().collect()
}

/// The UI thread hands a frame over and goes on while the render thread is held in it (a GPU frame taking seconds):
/// input is handled and composed meanwhile, the frame after it waits for it instead of blocking the UI thread; a
/// resize then gives the next frame the new size (drawn while the UI thread waits for it, a desktop's resize), all of
/// it drawn on the render thread.
fn a_resize_during_a_frame_draws_the_next_at_its_size() {
    let seen = Rc::new(Cell::new(-1));
    let (mut core, gate, log) = gated_core(360.0, 480.0, &seen);
    settle(&mut core);
    let start = begun(&log).len();
    // A frame in flight: the render thread held at its start.
    gate.set(false);
    core.host().unwrap().request_redraw();
    let at = std::time::Instant::now();
    core.frame(None);
    // A click meanwhile: composed at once, its frame left for when the render thread takes the last.
    let none = KeyModifiers::None;
    core.handle(&Event::MouseMove { x: 70.0, y: 70.0, modifiers: none, time: -1 });
    core.handle(&Event::MouseDown { x: 70.0, y: 70.0, button: MouseButton::Left, modifiers: none, time: -1 });
    core.handle(&Event::MouseUp { x: 70.0, y: 70.0, button: MouseButton::Left, modifiers: none, time: -1 });
    for _ in 0..3 {
        core.frame(None);
    }
    assert!(at.elapsed() < std::time::Duration::from_secs(2), "the UI thread waited for the render thread");
    assert_eq!(seen.get(), 1, "the click was composed while the render thread was held");
    assert_eq!(begun(&log).len(), start, "{:?}", begun(&log));
    // The window resized while the frame is in flight: the resize's frame waits for it, then is drawn at 200x120.
    core.platform_mut().set_window_size(200, 120);
    core.handle(&Event::Resized);
    let opener = gate.open_after(200);
    core.frame(None);
    opener.join().unwrap();
    settle(&mut core);
    let frames = begun(&log);
    assert!(frames.iter().all(|f| f.ends_with("on kompoz-render")), "{frames:?}");
    assert!(frames.last().is_some_and(|f| f.starts_with("begin 200x120")), "{frames:?}");
    let (w, h, pixels) = core.read_frame(0, 0, 1000, 1000).expect("the kept frame");
    assert_eq!((w, h), (200, 120));
    // (The background, and the button under the pointer: its hover over its blue.)
    assert_eq!(pixels[(5 * 200 + 5) * 4..][..4], [255, 255, 255, 255]);
    let button = &pixels[(30 * 200 + 30) * 4..][..4];
    assert!(button[2] > 150 && button[0] < 70 && button[3] == 255, "{button:?}");
    drop(core);
}

/// The window's surface lost (Android's surfaceDestroyed) while a frame is in flight: the core returns only once the
/// device let go of it, after that frame; back, the window is drawn whole again.
fn the_surface_lost_and_back_waits_for_the_frame_in_flight() {
    let seen = Rc::new(Cell::new(-1));
    let (mut core, gate, log) = gated_core(200.0, 160.0, &seen);
    settle(&mut core);
    gate.set(false);
    core.host().unwrap().request_redraw();
    core.frame(None);
    log.lock().unwrap().clear();
    let opener = gate.open_after(200);
    let at = std::time::Instant::now();
    core.surface_changed();
    assert!(at.elapsed() >= std::time::Duration::from_millis(150), "it didn't wait for the frame in flight");
    opener.join().unwrap();
    let after: Vec<String> = log.lock().unwrap().clone();
    let end = after.iter().position(|l| l == "end").expect("the frame in flight ended");
    let changed = after.iter().position(|l| l == "surface changed").expect("the surface let go of");
    assert!(end < changed, "{after:?}");
    // Back: drawn whole, the same pixels.
    core.handle(&Event::SurfaceLost);
    core.handle(&Event::Shown);
    settle(&mut core);
    let (w, h, pixels) = core.read_frame(0, 0, 200, 160).expect("the kept frame");
    assert_eq!((w, h), (200, 160));
    assert_eq!(pixels[(30 * 200 + 30) * 4..][..4], [0x3f, 0x51, 0xb5, 255]);
    drop(core);
}

/// The core dropped while a frame is in flight: the frame ends, the GPU goes idle and the device goes on the render
/// thread, then the thread ends (the app's last core let go of it) — all of it before the drop returns: the drop
/// joins the thread. (The thread's end is what the thread itself notes as it lets go of its storage, which a join
/// waits for. The system's list of the process's threads, /proc/self/task, is no witness of it: the kernel wakes the
/// joiner before it takes the thread off that list, so a joined thread is still listed for a moment — one join in
/// some hundreds on an idle machine, nearly every one when both threads share a CPU.)
fn ending_with_a_frame_in_flight_lets_it_finish() {
    let seen = Rc::new(Cell::new(-1));
    let (mut core, gate, log) = gated_core(200.0, 160.0, &seen);
    settle(&mut core);
    gate.set(false);
    core.host().unwrap().request_redraw();
    core.frame(None);
    log.lock().unwrap().clear();
    let opener = gate.open_after(200);
    drop(core);
    opener.join().unwrap();
    let after: Vec<String> = log.lock().unwrap().clone();
    let at = |what: &str| after.iter().position(|l| l.starts_with(what)).unwrap_or_else(|| panic!("{what}: {after:?}"));
    assert!(at("begin") < at("end") && at("end") < at("idle") && at("idle") < at("dropped"), "{after:?}");
    assert!(after.iter().any(|l| l == "dropped on kompoz-render"), "{after:?}");
    assert!(at("dropped") < at("ended kompoz-render"), "the render thread ended, its device gone: {after:?}");
}

/// What a photo tool does on the UI thread while the app runs: a bitmap of a panorama with its frame (5000 x 600,
/// bigger than a texture) drawn into with a canvas (the render thread's renderer drawing it in tiles), its pixels
/// read back whole, right at the far corners; then written as a JPEG of that size.
fn a_bitmap_bigger_than_a_texture_is_drawn_on_the_ui_thread() {
    type Found = Rc<RefCell<Option<(Vec<[u8; 4]>, Option<(i32, i32)>)>>>;
    fn frame(found: &Found) {
        let (w, h) = (5000, 600);
        let b = ImageBitmap::new(w, h, ImageBitmapConfig::Argb8888, true, &colorspace::ColorSpaces::Srgb);
        {
            let mut c = kompoz_ui::draw::Canvas::from_image(&b);
            let paint = |color: Color| kompoz_ui::draw::Paint { color, ..Default::default() };
            let (wf, hf) = (w as f32, h as f32);
            c.draw_rect(Rect::new(0.0, 0.0, wf, hf), &paint(Color::new(0.5, 0.5, 0.5, 1.0)));
            c.draw_rect(Rect::new(0.0, 0.0, 32.0, 32.0), &paint(Color::Red));
            c.draw_rect(Rect::new(wf - 32.0, hf - 32.0, wf, hf), &paint(Color::Blue));
        }
        let p = b.pixels();
        let at = |x: i32, y: i32| -> [u8; 4] {
            let i = (y as usize * w as usize + x as usize) * 4;
            [p[i], p[i + 1], p[i + 2], p[i + 3]]
        };
        let corners = vec![at(1, 1), at(w - 2, h - 2), at(w / 2, h / 2)];
        let jpeg = b.encode_to_byte_array(CompressFormat::JPEG, 80);
        let size = jpeg.and_then(|j| decode_image(&j, ImageRequestSize::original())).map(|d| (d.width(), d.height()));
        found.replace(Some((corners, size)));
    }
    #[kompozable]
    fn Framer(found: Found) {
        Box(
            modifier = Modifier.fill_max_size().background(Color::White).clickable(on_click = move || frame(&found)),
            content = || {},
        );
    }
    let found: Found = Rc::default();
    let f = found.clone();
    let content = kompozable_lambda!(move || Framer(f.clone()));
    let options = [("KOMPOZ_SCRIPT", "wait 30;click 70 70;wait 10;quit")];
    let mut core = started(TestPlatform::new(&options), 360.0, 480.0, content);
    let log = core.platform().log.clone();
    run(&mut core);
    drop(core);
    let found = found.borrow_mut().take().expect("the click drew it");
    assert_eq!(found.0, vec![[255, 0, 0, 255], [0, 0, 255, 255], [128, 128, 128, 255]]);
    assert_eq!(found.1, Some((5000, 600)));
    assert!(!taken(&log).iter().any(|l| l.contains("GPU validation")));
}

/// (stage 20) A script's click, select-all key and typing in one frame (`click …; key ctrl+a; type yeni.txt`): the
/// typing replaces the whole text of a value-based field, each starting from what the one before it did (it went in
/// front of the text, at the cursor the field was composed with).
fn a_scripts_select_all_then_typing_replaces_a_fields_text() {
    #[kompozable]
    fn Field(name: MutableState<String>) {
        let n = name.clone();
        Box(
            modifier = Modifier.fill_max_size().background(Color::White),
            content = move || {
                let n = n.clone();
                BasicTextFieldString(n.get(), move |it: String| n.set(it), modifier = Modifier.width(180.dp()));
            },
        );
    }
    let name = mutable_state_of("deneme.txt".to_string());
    let n = name.clone();
    let content = kompozable_lambda!(move || Field(n.clone()));
    // (the platform's select-all: Cmd+A on macOS, where Ctrl+A goes to the line's start)
    let select_all = if cfg!(target_os = "macos") { "cmd+a" } else { "ctrl+a" };
    let script = format!("wait 3;click 170 8;key {select_all};type yeni.txt;wait 2;quit");
    let mut core = started(TestPlatform::new(&[("KOMPOZ_SCRIPT", &script)]), 200.0, 100.0, content);
    run(&mut core);
    drop(core);
    assert_eq!(name.peek(), "yeni.txt");
}

/// (stage 19) A script's mouse commands with modifier keys: held for each alone, a click the mouse's; a key's own let
/// go after it. (stage 20) The wheel by two amounts, sideways (right) and up, as a platform's wheel.
fn a_scripts_mouse_holds_its_modifiers() {
    #[kompozable]
    fn Recorder(log: Log) {
        let record = |label: &'static str, log: &Log| {
            let log = log.clone();
            move |_: &AwaitPointerEventScope, e: &PointerEvent| {
                let m = e.keyboard_modifiers;
                let held: String =
                    [("ctrl", m.is_ctrl_pressed()), ("shift", m.is_shift_pressed()), ("alt", m.is_alt_pressed())]
                        .iter()
                        .filter(|(_, on)| *on)
                        .map(|(n, _)| format!(" {n}"))
                        .collect();
                let kind = if e.changes[0].r#type == PointerType::Mouse { "mouse" } else { "touch" };
                let d = e.changes[0].scroll_delta;
                let delta = if label == "scroll" { format!(" {},{}", d.x, d.y) } else { String::new() };
                push(&log, format!("{label} {kind}{held}{delta}"));
            }
        };
        Box(
            modifier = Modifier
                .fill_max_size()
                .background(Color::White)
                .on_pointer_event(PointerEventType::Press, on_event = record("press", &log))
                .on_pointer_event(PointerEventType::Scroll, on_event = record("scroll", &log)),
            content = || {},
        );
    }
    let log = new_log();
    let l = log.clone();
    let content = kompozable_lambda!(move || Recorder(l.clone()));
    let script = "wait 3;click ctrl 70 70;wait 1;wheel shift 70 70 1;wait 1;click ctrl+alt 70 70;wait 1;key ctrl+=;\
                  click 70 70;wait 1;wheel 70 70 3 -2;wait 1;wheel 70 70 0 -10 5;wait 1;quit";
    let mut core = started(TestPlatform::new(&[("KOMPOZ_SCRIPT", script)]), 200.0, 200.0, content);
    run(&mut core);
    drop(core);
    assert_eq!(
        taken(&log),
        ["press mouse ctrl", "scroll mouse shift 0,-1", "press mouse ctrl alt", "press touch", "scroll mouse 3,2"],
        "each with its own modifiers, none after; (stage 20) the wheel sideways and down at once, a line off its form \
         left out"
    );
}

/// The target of `a_scripts_mouse_drags_a_command_at_a_time`: green while a drag is over it, what is dropped logged.
struct Highlighted {
    log: Log,
    over: MutableState<bool>,
}

impl DragAndDropTarget for Highlighted {
    fn on_drop(&self, event: &DragAndDropEvent) -> bool {
        push(&self.log, format!("drop {}", event.text()));
        true
    }
    fn on_entered(&self, _: &DragAndDropEvent) {
        self.over.set(true);
    }
    fn on_exited(&self, _: &DragAndDropEvent) {
        self.over.set(false);
    }
    fn on_ended(&self, _: &DragAndDropEvent) {
        self.over.set(false);
    }
}

/// (stage 20) A mouse's drag a command at a time (`mdown`, `mmove`, `mup`): each the mouse's own event (moved there
/// before the press), with the modifiers its line names; frames and a shot between them see the drag in progress —
/// the target it is over shows it, which `mdrag`'s drag in one step never lets a shot see.
fn a_scripts_mouse_drags_a_command_at_a_time() {
    #[kompozable]
    fn Board(log: Log) {
        let over = remember(|| mutable_state_of(false));
        let record = |label: &'static str, log: &Log| {
            let log = log.clone();
            move |_: &AwaitPointerEventScope, e: &PointerEvent| {
                let kind = if e.changes[0].r#type == PointerType::Mouse { "mouse" } else { "touch" };
                let ctrl = if e.keyboard_modifiers.is_ctrl_pressed() { " ctrl" } else { "" };
                push(&log, format!("{label} {kind}{ctrl}"));
            }
        };
        let target: Rc<dyn DragAndDropTarget> =
            remember(|| Rc::new(Highlighted { log: log.clone(), over: over.clone() }) as Rc<dyn DragAndDropTarget>);
        Column(
            modifier = Modifier.fill_max_size().background(Color::White),
            content = move || {
                Box(
                    modifier = Modifier
                        .size_wh(100.dp(), 50.dp())
                        .background(Color::Blue)
                        .on_pointer_event(PointerEventType::Press, on_event = record("press", &log))
                        .on_pointer_event(PointerEventType::Move, on_event = record("move", &log))
                        .on_pointer_event(PointerEventType::Release, on_event = record("release", &log))
                        .drag_and_drop_source(|_| {
                            Some(DragAndDropTransferData {
                                clip_entry: ClipEntry::with_plain_text("kutu"),
                                ..Default::default()
                            })
                        }),
                    content = || {},
                );
                Box(
                    modifier = Modifier
                        .fill_max_width()
                        .height(100.dp())
                        .background(if over.get() { Color::Green } else { Color::White })
                        .drag_and_drop_target(|_: &DragAndDropEvent| true, target.clone()),
                    content = || {},
                );
            },
        );
    }
    let dir = temp_dir("mouse-drag");
    let (mid, after) = (dir.join("mid.png"), dir.join("after.png"));
    let log = new_log();
    let l = log.clone();
    let content = kompozable_lambda!(move || Board(l.clone()));
    // (a click first, the mouse's: pressed and let go where it is)
    let script = format!(
        "wait 3;mdown 20 20;wait 1;mup 20 20;wait 1;mdown ctrl 20 20;wait 1;mmove 30 30;wait 1;mmove 50 100;wait 2;\
         shot {};mup 50 100;wait 2;shot {};quit",
        mid.display(),
        after.display()
    );
    let mut core = started(TestPlatform::new(&[("KOMPOZ_SCRIPT", script.as_str())]), 200.0, 200.0, content);
    run(&mut core);
    drop(core);
    assert_eq!(
        taken(&log),
        ["press mouse", "release mouse", "press mouse ctrl", "move mouse", "release mouse", "drop kutu"],
        "each its own event; past the touch slop the in-app drag's (its pointer's moves move it, not the nodes), the \
         release the nodes' too"
    );
    let at = |img: &ImageBitmap, x: usize, y: usize| img.pixels()[(y * 200 + x) * 4..][..4].to_vec();
    let (mid, after) = (picture(&mid), picture(&after));
    assert_eq!(at(&mid, 150, 100), [0, 255, 0, 255], "the target shows the drag over it");
    assert_eq!(at(&after, 150, 100), [255, 255, 255, 255], "and no longer once dropped");
    let _ = std::fs::remove_dir_all(&dir);
}

#[kompozable]
fn DoubleClickable(log: Log) {
    let (single, double) = (log.clone(), log.clone());
    Box(
        modifier = Modifier.fill_max_size().background(Color::White).combined_clickable(
            on_double_click = Some(Rc::new(move || push(&double, "double"))),
            on_click = move || push(&single, "click"),
        ),
        content = || {},
    );
}

/// The double clicks a script's clicks on a double-clickable make: the log of clicks and double clicks.
fn double_clicks(script: &str, double_click_ms: Option<u64>) -> Vec<String> {
    let log = new_log();
    let l = log.clone();
    let content = kompozable_lambda!(move || DoubleClickable(l.clone()));
    let mut platform = TestPlatform::new(&[("KOMPOZ_SCRIPT", script)]);
    platform.double_click_ms = double_click_ms;
    let mut core = started(platform, 200.0, 200.0, content);
    run(&mut core);
    drop(core);
    taken(&log)
}

/// (stage 20) A double-clickable's single click in a script: after the double tap's timeout a click, in virtual time
/// and in real time (`realtime`); in real time two clicks a sleep apart are as far apart on the gestures' clock
/// (each command at the time it runs — one in `realtime`'s own step too —, not at the last frame's: the first was
/// at the virtual clock's time, seconds before the second, its timeout run out as the clock jumped); two clicks
/// 350 ms apart a double click where the system's double click time (the view configuration the platform sets) is
/// longer than that, Compose's 300 ms not.
fn a_scripts_clicks_on_a_double_clickable() {
    assert_eq!(double_clicks("wait 3;click 70 70;wait 30;quit", None), ["click"], "virtual time");
    assert_eq!(double_clicks("wait 3;realtime;click 70 70;wait 40;quit", None), ["click"], "real time");
    assert_eq!(double_clicks("wait 3;realtime;click 70 70;sleep 600;quit", None), ["click"], "real time, idle");
    let script = "wait 3;realtime;click 70 70;sleep 100;click 70 70;sleep 600;quit";
    assert_eq!(double_clicks(script, None), ["double"], "real time, 100 ms apart");
    let script = "wait 3;realtime;click 70 70;sleep 500;click 70 70;sleep 600;quit";
    assert_eq!(double_clicks(script, None), ["click", "click"], "real time, 500 ms apart");
    // 350 ms apart (21 frames of 16.7 ms): Compose's 300 ms timeout passed, the system's 400 not.
    let script = "wait 3;click 70 70;wait 21;click 70 70;wait 40;quit";
    assert_eq!(double_clicks(script, None), ["click", "click"], "Compose's 300 ms");
    assert_eq!(double_clicks(script, Some(400)), ["double"], "the system's 400 ms");
}

/// (stage 20) A double click the window system hands over late (a compositor busy drawing — cosmic-comp in a
/// virtual machine on a software renderer —: each click's press and release read together, `late_ms` after the
/// release's own time): still a double click, the double tap's timeout counting from when the first click is handled
/// (the gesture's coroutine runs at the frame after it, Compose's `delay` from its dispatcher's now), not from the
/// release's own time; the clicks' own times what the double tap's minimum time is measured on. The app idle before
/// it (its frame clock seconds behind), as a file manager waits for a click.
fn a_double_click_handed_over_late_is_a_double_click() {
    let clicks = |late_ms: u64, apart_ms: u64| {
        let log = new_log();
        let l = log.clone();
        let content = kompozable_lambda!(move || DoubleClickable(l.clone()));
        let mut platform = TestPlatform::new(&[]);
        platform.double_click_ms = Some(400);
        let shared = platform.inner.shared();
        shared.hold_clock();
        let mut core = started(platform, 200.0, 200.0, content);
        let ms = |v: u64| std::time::Duration::from_millis(v);
        for _ in 0..3 {
            core.frame(None);
            shared.advance_clock(ms(17));
        }
        // Idle: no frames for two seconds.
        shared.advance_clock(ms(2000));
        let none = KeyModifiers::None;
        let start = core.platform().now();
        let at = |t: u64| start + (t * 1_000_000) as i64;
        // A click pressed at `own` (its own time), released 80 ms later, both read `late_ms` after the release; frames
        // where the app would draw before it (its timers due among them) and after it.
        let click = |core: &mut AppCore<TestPlatform>, own: u64| {
            let read = at(own + 80 + late_ms);
            while core.platform().now() + 17_000_000 <= read {
                shared.advance_clock(ms(17));
                core.frame(None);
            }
            shared.advance_clock(std::time::Duration::from_nanos((read - core.platform().now()) as u64));
            let (x, y, button, modifiers) = (70.0, 70.0, MouseButton::Left, none);
            core.handle(&Event::MouseDown { x, y, button, modifiers, time: at(own) });
            core.handle(&Event::MouseUp { x, y, button, modifiers, time: at(own + 80) });
            core.frame(None);
        };
        click(&mut core, 0);
        click(&mut core, 80 + apart_ms);
        for _ in 0..60 {
            shared.advance_clock(ms(17));
            core.frame(None);
        }
        drop(core);
        taken(&log)
    };
    assert_eq!(clicks(0, 250), ["double"], "read at once");
    assert_eq!(clicks(200, 250), ["double"], "read 200 ms late");
    assert_eq!(clicks(350, 250), ["double"], "read 350 ms late");
    assert_eq!(clicks(200, 500), ["click", "click"], "500 ms apart: two clicks, read late or not");
    assert_eq!(clicks(0, 500), ["click", "click"]);
    assert_eq!(clicks(200, 20), ["click"], "20 ms apart (their own times): under the minimum, one click");
}

/// (stage 20) Raf's list row in a script: the mouse rests over a `TooltipArea` in a clickable row until the tooltip
/// shows (16 dp below the cursor), then `mdown` and `mup` where it is — with frames between them and without —
/// hide the tooltip and click the row once each (the tooltip's popup isn't focusable: a press outside it goes on to
/// the window below, as in Compose for desktop); the same click before the tooltip shows clicks it too; a click on
/// the tooltip is the tooltip's.
fn a_scripts_click_while_a_tooltip_shows_reaches_the_row() {
    #[kompozable]
    fn ListRow(log: Log) {
        let shown = log.clone();
        Row(
            modifier = Modifier.fill_max_width().height(30.dp()).clickable(on_click = move || push(&log, "row")),
            content = move || {
                let shown = shown.clone();
                TooltipArea(
                    tooltip = move || {
                        let shown = shown.clone();
                        Box(
                            modifier = Modifier
                                .size_wh(60.dp(), 20.dp())
                                .on_pointer_event(PointerEventType::Press, on_event = move |_, _| push(&shown, "tip")),
                            content = || {},
                        );
                    },
                    modifier = Modifier.weight(1.0, fill = false),
                    content = || BasicText("uzun bir dosya adı.txt"),
                );
            },
        );
    }
    let clicks = |script: &str| {
        let log = new_log();
        let l = log.clone();
        let content = kompozable_lambda!(move || ListRow(l.clone()));
        let mut core = started(TestPlatform::new(&[("KOMPOZ_SCRIPT", script)]), 200.0, 200.0, content);
        run(&mut core);
        drop(core);
        taken(&log)
    };
    // (60 frames of 16.7 ms: the tooltip's 500 ms passed)
    assert_eq!(
        clicks("wait 3;mmove 10 10;wait 60;mdown 10 10;wait 1;mup 10 10;wait 3;quit"),
        ["row"],
        "frames between"
    );
    assert_eq!(clicks("wait 3;mmove 10 10;wait 60;mdown 10 10;mup 10 10;wait 3;quit"), ["row"], "in one step");
    assert_eq!(clicks("wait 3;mmove 10 10;wait 60;click 10 10;wait 3;quit"), ["row"], "a touch's click");
    assert_eq!(
        clicks("wait 3;mmove 10 10;wait 3;mdown 10 10;wait 1;mup 10 10;wait 3;quit"),
        ["row"],
        "before it shows"
    );
    assert_eq!(
        clicks(
            "wait 3;mmove 10 10;wait 60;mdown 10 10;wait 1;mup 10 10;wait 3;mmove 11 10;wait 60;mdown 10 10;mup 10 10;wait 3;quit"
        ),
        ["row", "row"],
        "twice"
    );
    assert_eq!(
        clicks("wait 3;mmove 10 10;wait 60;mdown 15 31;wait 1;mup 15 31;wait 3;quit"),
        ["tip"],
        "on the tooltip"
    );
}

/// (stage 20) A script fills the clipboard as another app would (`clipfiles`, `cliptext`, `cliphtml`, `clipclear`):
/// the content reads what a file manager's copy, a text's, a page's would leave, and is told each change while it
/// follows the clipboard; on a platform whose clipboard is the system's each is an error in the log and nothing is
/// written.
fn a_script_fills_the_clipboard_as_another_app_would() {
    #[kompozable]
    fn Reader(log: Log) {
        let clipboard = LocalClipboard.current();
        let read = {
            let (clipboard, log) = (clipboard.clone(), log.clone());
            move |what: &str| {
                let line = match clipboard.get_clip_entry_now() {
                    Some(e) => format!(
                        "{what}: types {:?} files {:?} text {:?} html {:?}",
                        e.clip_metadata().mime_types(),
                        e.files(),
                        e.read_plain_text(),
                        e.get_item_at(0).and_then(|i| i.html_text())
                    ),
                    None => format!("{what}: nothing"),
                };
                push(&log, line);
            }
        };
        let changed = read.clone();
        ClipboardChangedEffect(move || changed("changed"));
        Box(modifier = Modifier.fill_max_size().clickable(on_click = move || read("read")), content = || {});
    }
    let script = "wait 3;click 70 70;wait 1;clipfiles \"/tmp/kompoz test/a b.png\" /tmp/c.txt;wait 2;click 70 70;wait 1;\
                  cliptext merhaba  dünya;wait 2;cliphtml <b>kalın</b> yazı;wait 2;clipclear;wait 2;clipfiles;wait 1;quit";
    let run_with = |system_clipboard: bool| {
        let log = new_log();
        let l = log.clone();
        let mut platform = TestPlatform::new(&[("KOMPOZ_SCRIPT", script)]);
        platform.system_clipboard = system_clipboard;
        let platform_log = platform.log.clone();
        let mut core = started(platform, 200.0, 200.0, kompozable_lambda!(move || Reader(l.clone())));
        run(&mut core);
        drop(core);
        let said: Vec<String> = taken(&platform_log).into_iter().filter(|l| l.contains("script")).collect();
        (taken(&log), said)
    };
    let (seen, said) = run_with(false);
    // (the paths as the system writes them: on Windows a drive's, with backslashes)
    let paths = ClipEntry::with_files(vec!["/tmp/kompoz test/a b.png".into(), "/tmp/c.txt".into()]).files();
    let files = format!(r#"types ["text/uri-list"] files {paths:?} text None html None"#);
    assert_eq!(
        seen,
        [
            "read: nothing".to_string(),
            format!("changed: {files}"),
            format!("read: {files}"),
            r#"changed: types ["text/plain"] files [] text Some("merhaba  dünya") html None"#.to_string(),
            r#"changed: types ["text/html", "text/plain"] files [] text Some("kalın yazı") html Some("<b>kalın</b> yazı")"#
                .to_string(),
            "changed: nothing".to_string(),
        ]
    );
    assert_eq!(
        said,
        ["kompoz: script: 'clipfiles': expected clipfiles path path… (a path with blanks in double quotes)"]
    );
    // A window's platform: each command said to be the headless platform's, the clipboard as it was.
    let (seen, said) = run_with(true);
    assert_eq!(seen, ["read: nothing", "read: nothing"]);
    let refused = |name: &str| {
        format!(
            "kompoz: script: '{name}' is the headless platform's only (KOMPOZ_HEADLESS=1): the system's clipboard is \
             left as it is"
        )
    };
    assert_eq!(
        said,
        [
            refused("clipfiles"),
            refused("cliptext"),
            refused("cliphtml"),
            refused("clipclear"),
            "kompoz: script: 'clipfiles': expected clipfiles path path… (a path with blanks in double quotes)"
                .to_string()
        ]
    );
}

/// (stage 19) The content takes its own window full screen and back (`LocalWindowFullscreen`), and holds it there
/// while a `FullscreenEffect` is composed: the main window's placement given to the platform between frames, the
/// state the content reads following it.
fn the_content_takes_its_main_window_full_screen() {
    #[kompozable]
    fn Content(log: Log) {
        let fullscreen = LocalWindowFullscreen.current();
        let effect = remember(|| mutable_state_of(false));
        let shown = fullscreen.is_fullscreen();
        let l = log.clone();
        SideEffect(move || push(&l, format!("content {shown}")));
        let f = fullscreen.clone();
        Row(
            modifier = Modifier.fill_max_size(),
            content = move || {
                let f = f.clone();
                Box(
                    modifier = Modifier.weight(1.0).fill_max_height().clickable(on_click = move || f.toggle()),
                    content = || {},
                );
                let e = effect.clone();
                Box(
                    modifier = Modifier.weight(1.0).fill_max_height().clickable(on_click = move || e.set(!e.get())),
                    content = || {},
                );
                if effect.get() {
                    FullscreenEffect();
                }
            },
        );
    }
    let log = new_log();
    let l = log.clone();
    let content = kompozable_lambda!(move || Content(l.clone()));
    let script = "wait 3;click 40 100;wait 3;click 40 100;wait 3;click 160 100;wait 3;click 160 100;wait 3;quit";
    let platform = TestPlatform::new(&[("KOMPOZ_SCRIPT", script)]);
    let actions = platform.window_actions.clone();
    let mut core = started(platform, 200.0, 200.0, content);
    run(&mut core);
    drop(core);
    let placements: Vec<String> = taken(&actions).into_iter().filter(|a| a.starts_with("placement")).collect();
    assert_eq!(
        placements,
        ["placement Fullscreen", "placement Floating", "placement Fullscreen", "placement Floating"],
        "toggled twice, then held by the effect while composed"
    );
    let mut seen = taken(&log);
    seen.dedup();
    assert_eq!(seen, ["content false", "content true", "content false", "content true", "content false"]);
}

/// (stage 20) A platform's own commits of its window's surface go where the frames are presented (Wayland's, whose
/// driver commits each frame with its explicit sync points from the render thread: a commit of the UI thread's in
/// the middle of one broke a downstream app's connection as picture-in-picture rebuilt its window's device). The
/// platform is told the render thread just after the device starts and told no more once the device is let go,
/// before its window closes — around each window picture-in-picture opens anew too —; what it runs there waits for
/// the frames handed over before: a commit asked while a frame is held on the render thread (a slow device, the
/// window being rebuilt) comes after that frame's present, on the render thread, never inside it.
fn the_platforms_commits_go_between_the_frames() {
    kompoz_platform::set_pip_backend(Some(kompoz_pip::backend()));
    let mut platform = TestPlatform::new(&[]);
    platform.pip = PipChange::Reopen;
    platform.screen = Some((0, 0, 1920, 1080));
    let presents = platform.presents.clone();
    let activity: Rc<RefCell<Option<Rc<dyn ComponentActivity>>>> = Rc::default();
    let a = activity.clone();
    let content = kompozable_lambda!(move || {
        *a.borrow_mut() = LocalActivity.current();
        Box(modifier = Modifier.fill_max_size().background(Color::White));
    });
    let (mut core, gate, log) = gated_core_of(platform, 400.0, 300.0, content);
    settle(&mut core);
    assert_eq!(taken(&presents), ["presenting"]);
    let commit = |core: &AppCore<TestPlatform>| {
        let thread = core.platform().presenting.clone().expect("where the frames are presented");
        assert!(thread.threaded());
        let log = log.clone();
        thread.run(move || {
            let on = std::thread::current().name().unwrap_or("?").to_string();
            log.lock().unwrap().push(format!("commit on {on}"));
        });
        thread
    };
    // A frame held on the render thread; the platform commits meanwhile (a frame callback, a layer's size).
    gate.set(false);
    core.host().unwrap().request_redraw();
    core.frame(None);
    log.lock().unwrap().clear();
    let thread = commit(&core);
    std::thread::sleep(std::time::Duration::from_millis(100));
    assert!(log.lock().unwrap().iter().all(|l| !l.starts_with("commit")), "{:?}", log.lock().unwrap());
    gate.set(true);
    thread.wait();
    let after = log.lock().unwrap().clone();
    assert_eq!(after.iter().filter(|l| l.starts_with("commit")).count(), 1, "{after:?}");
    let end = after.iter().position(|l| l == "end").expect("the held frame presented");
    let committed = after.iter().position(|l| l == "commit on kompoz-render").expect("committed on the render thread");
    assert!(end < committed, "{after:?}");
    // Picture-in-picture: the window opened anew, its device rebuilt — told no more before the old window closes,
    // told again for the new one —, the platform's commits there again between its frames.
    let activity = activity.borrow().clone().expect("the activity");
    let params = PictureInPictureParamsBuilder().set_aspect_ratio(Some(Rational(16, 9))).build();
    assert!(activity.enter_picture_in_picture_mode(&params));
    settle(&mut core);
    assert!(core.in_picture_in_picture());
    assert_eq!(taken(&presents), ["not presenting", "closed", "presenting"]);
    log.lock().unwrap().clear();
    gate.set(false);
    core.host().unwrap().request_redraw();
    core.frame(None);
    let thread = commit(&core);
    gate.set(true);
    thread.wait();
    let after = log.lock().unwrap().clone();
    let end = after.iter().rposition(|l| l == "end").expect("the frame presented");
    let committed = after.iter().position(|l| l == "commit on kompoz-render").expect("committed on the render thread");
    assert!(end < committed, "{after:?}");
    // The app ends: no more where the frames were presented, then the window closes.
    drop(core);
    assert_eq!(taken(&presents), ["not presenting", "closed"]);
}

/// An `application { }` of one `Window` titled "Layer" whose `layer` is what `layer` holds as it is composed, on the
/// headless platform: the windows' platform and what it was given for the window.
fn layer_app(
    layer: &MutableState<Option<WindowLayer>>,
) -> (AppWindows<HeadlessPlatform>, Rc<HeadlessShared>, Arc<EventQueue>) {
    layer_app_of(layer, LayerShape::default(), None)
}

/// How [`layer_app_of`]'s window is drawn: undecorated, transparent, with a shadow (and rounded by 20 dp where it is
/// both undecorated and transparent), a popup.
#[derive(Clone, Copy, Default)]
struct LayerShape {
    undecorated: bool,
    transparent: bool,
    shadow: bool,
    popup: bool,
}

impl LayerShape {
    /// Undecorated, transparent and with a shadow: a floating window's own frame.
    const SHAPED: LayerShape = LayerShape { undecorated: true, transparent: true, shadow: true, popup: false };
}

/// [`layer_app`] with its window drawn as `shape` says, and `KOMPOZ_WINDOW_FILE` `file` where it has one.
fn layer_app_of(
    layer: &MutableState<Option<WindowLayer>>,
    shape: LayerShape,
    file: Option<&std::path::Path>,
) -> (AppWindows<HeadlessPlatform>, Rc<HeadlessShared>, Arc<EventQueue>) {
    let layer = layer.clone();
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let layer = layer.clone();
        let shaped = shape.undecorated && shape.transparent;
        let shadow = shape.shadow.then(|| {
            ShapeShadow::new(
                Dp(12.0),
                Dp(0.0),
                DpOffset { x: Dp(0.0), y: Dp(4.0) },
                Color::Black,
                None,
                0.5,
                BlendMode::SrcOver,
            )
        });
        kompozable_block!({
            Window(
                on_close_request = || {},
                layer = layer.get(),
                popup = shape.popup.then(WindowPopup::default),
                undecorated = shape.undecorated,
                transparent = shape.transparent,
                corner_radius = Dp(if shaped { 20.0 } else { 0.0 }),
                shadow = shadow.clone(),
                title = "Layer".to_string(),
                state = remember_window_state(size = DpSize(Dp(400.0), Dp(36.0))),
                content = |_: &FrameWindowScope| Box(modifier = Modifier.fill_max_size().background(Color::White)),
            );
        });
    }));
    let mut platform = HeadlessPlatform::new();
    if let Some(file) = file {
        platform.set_option("KOMPOZ_WINDOW_FILE", file.to_str().unwrap());
    }
    let (shared, queue) = (platform.shared(), platform.queue());
    let mut windows = headless_windows(platform, &config(400.0, 300.0), &content);
    assert!(windows.start());
    (windows, shared, queue)
}

/// The windows' events handled, their compositions synced and their frames drawn, `n` rounds.
fn rounds(windows: &mut AppWindows<HeadlessPlatform>, queue: &Arc<EventQueue>, n: usize) {
    for _ in 0..n {
        for (id, e) in queue.take() {
            if e != Event::Wake {
                windows.handle(id, &e);
            }
        }
        windows.sync();
        for core in windows.cores_mut() {
            core.frame(None);
        }
        windows.sync();
    }
}

/// `layer` as the platform is given it, its content laid out left to right (its anchors here are on no side).
fn given(layer: WindowLayer) -> LayerSpec {
    LayerSpec::resolved(&layer, LayoutDirection::Ltr)
}

/// `Window(layer = …)`: the platform is given the layer as the app asked for it.
fn a_layer_window_reaches_the_platform() {
    let asked = named_args!(WindowLayer(anchor = LayerAnchor::Bottom, reserve_space = true));
    let layer = mutable_state_of(Some(asked));
    let (mut windows, shared, queue) = layer_app(&layer);
    rounds(&mut windows, &queue, 3);
    let panel = shared.window_titled("Layer").expect("the layer window opened");
    assert_eq!(panel.layer, Some(given(asked)), "the platform was given the layer");
    assert_eq!(panel.popup, None);
}

/// A window's layer is read as it opens: given another, the window is opened again with it (and with none, as a
/// window of its own).
fn changing_the_layer_reopens_the_window() {
    let first = named_args!(WindowLayer(anchor = LayerAnchor::Bottom, reserve_space = true));
    let layer = mutable_state_of(Some(first));
    let (mut windows, shared, queue) = layer_app(&layer);
    rounds(&mut windows, &queue, 3);
    assert_eq!(shared.window_titled("Layer").map(|w| w.layer), Some(Some(given(first))));
    let second = named_args!(WindowLayer(anchor = LayerAnchor::Top));
    layer.set(Some(second));
    rounds(&mut windows, &queue, 4);
    let panel = shared.window_titled("Layer").expect("the window is open again");
    assert_eq!(panel.layer, Some(given(second)), "opened again with the new layer");
    assert_eq!(shared.windows().len(), 1, "closed, not kept beside the new one");
    layer.set(None);
    rounds(&mut windows, &queue, 4);
    assert_eq!(shared.window_titled("Layer").map(|w| w.layer), Some(None), "a window of its own again");
}

/// (stage 21) A layer window that is undecorated and transparent takes its `corner_radius` and `shadow` as a floating
/// window of its own does (a layer is never maximized): the platform is given them, its content is clipped to its
/// rounded corners. One that is not transparent, or decorated, gets none (its corners the content's), as a popup.
fn a_shaped_layer_window_takes_its_corners_and_shadow() {
    let corner = |layer: Option<WindowLayer>, shape: LayerShape| {
        let layer = mutable_state_of(layer);
        let (mut windows, shared, queue) = layer_app_of(&layer, shape, None);
        rounds(&mut windows, &queue, 4);
        let spec = shared.window_titled("Layer").expect("the window opened");
        let (id, _) = shared.windows().into_iter().find(|(_, w)| w.title == "Layer").unwrap();
        let core = windows.core_mut(id).expect("its core");
        let (_, _, px) = core.read_frame(0, 0, 1, 1).expect("a frame drawn");
        (spec.corner_radius, spec.shadow.is_some(), px[3])
    };
    let panel = Some(named_args!(WindowLayer(anchor = LayerAnchor::Top, reserve_space = true)));
    // (the control: a window of its own, rounded, its corner pixel clear)
    assert_eq!(corner(None, LayerShape::SHAPED), (Dp(20.0), true, 0), "a shaped window's corner is clipped");
    // (a layer: the same)
    assert_eq!(corner(Some(WindowLayer()), LayerShape::SHAPED), (Dp(20.0), true, 0), "a shaped layer");
    assert_eq!(corner(panel, LayerShape::SHAPED), (Dp(20.0), true, 0), "a shaped top panel");
    // (not transparent, or decorated: none, its corner pixel the content's)
    let opaque = LayerShape { transparent: false, ..LayerShape::SHAPED };
    assert_eq!(corner(panel, opaque), (Dp(0.0), false, 255), "an opaque layer");
    let decorated = LayerShape { undecorated: false, ..LayerShape::SHAPED };
    assert_eq!(corner(panel, decorated), (Dp(0.0), false, 255), "a decorated layer");
    // (a popup: none either)
    let popup = LayerShape { popup: true, ..LayerShape::SHAPED };
    assert_eq!(corner(None, popup), (Dp(0.0), false, 255), "a popup");
}

/// (stage 20) `Window(own_frame = true)`, forced on by `KOMPOZ_OWN_FRAME` (as the Yurt desktop's sessions want it):
/// the window undecorated, transparent, rounded by 12 dp with a shadow, KompozR's title bar above the content (40 dp:
/// the content's top there), the content told; a content placing its own bar: none of KompozR's above it. Forced off:
/// the window as its other parameters say, no bar.
fn an_own_frame_draws_its_title_bar_above_the_content() {
    struct Seen {
        top: Cell<f32>,
        shown: Cell<bool>,
        height: Cell<Dp>,
    }
    let frame_of = |force: &str, places_own: bool| {
        // SAFETY: the tests run one after another on this thread, nothing else reads the environment meanwhile.
        unsafe { std::env::set_var("KOMPOZ_OWN_FRAME", force) };
        let seen = Rc::new(Seen { top: Cell::new(-1.0), shown: Cell::new(false), height: Cell::new(Dp(-1.0)) });
        let saw = seen.clone();
        let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
            let saw = saw.clone();
            kompozable_block!({
                let saw = saw.clone();
                Window(
                    on_close_request = || {},
                    title = "Tını".to_string(),
                    own_frame = true,
                    state = remember_window_state(size = DpSize(Dp(400.0), Dp(300.0))),
                    content = move |_: &FrameWindowScope| {
                        let saw = saw.clone();
                        let frame = kompoz_ui::window::LocalWindowFrame.current();
                        saw.shown.set(frame.is_title_bar_shown());
                        saw.height.set(frame.title_bar_height());
                        Column(
                            modifier = Modifier.fill_max_size(),
                            content = move || {
                                if places_own {
                                    kompoz_window_frame::WindowTitleBar();
                                }
                                let saw = saw.clone();
                                Box(modifier = Modifier.fill_max_size().on_globally_positioned(
                                    move |c: &kompoz_ui::layout::LayoutCoordinates| saw.top.set(c.position_in_root().y),
                                ));
                            },
                        );
                    },
                );
            });
        }));
        let platform = HeadlessPlatform::new();
        let (shared, queue) = (platform.shared(), platform.queue());
        let mut windows = headless_windows(platform, &config(400.0, 300.0), &content);
        assert!(windows.start());
        rounds(&mut windows, &queue, 4);
        unsafe { std::env::remove_var("KOMPOZ_OWN_FRAME") };
        let w = shared.window_titled("Tını").expect("the window opened");
        let (id, _) = shared.windows().into_iter().find(|(_, w)| w.title == "Tını").unwrap();
        let scale = windows.core_mut(id).expect("its core").platform().metrics().scale;
        let [_, margin_top, ..] = windows.core_mut(id).unwrap().platform().metrics().shadow_margin;
        let top = (seen.top.get() - margin_top as f32) / scale;
        // The glass's edge: a hairline stroked round the window, light, following its 12 dp corners.
        let mut canvas = kompoz_test::RecordingCanvas::new();
        windows.core_mut(id).unwrap().host().unwrap().draw(&mut canvas);
        let edge = canvas
            .strokes
            .iter()
            .zip(&canvas.stroke_colors)
            .zip(&canvas.stroke_corners)
            .find(|((r, _), _)| r.width() / scale > 390.0 && r.height() / scale > 290.0)
            .map(|((_, c), k)| {
                assert!(c.red() > 0.8 && c.alpha() > 0.1 && c.alpha() < 0.8, "{c:?}");
                (k.top_left / scale).round()
            });
        (w.undecorated, w.transparent, seen.shown.get(), seen.height.get(), top, edge)
    };
    // Forced on: undecorated, transparent; the bar shown and 40 dp; the content below KompozR's bar; the edge.
    assert_eq!(frame_of("1", false), (true, true, true, Dp(40.0), 40.0, Some(12.0)), "KompozR's bar above the content");
    // The content's own bar at its top: none of KompozR's above it (its own the same 40 dp).
    assert_eq!(frame_of("1", true), (true, true, true, Dp(40.0), 40.0, Some(12.0)), "the content's own bar");
    // Forced off (Yurt's too): as without the option.
    assert_eq!(frame_of("0", false), (false, false, false, Dp(0.0), 0.0, None), "no frame of its own");
    assert_eq!(frame_of("0", true), (false, false, false, Dp(0.0), 0.0, None), "no bar of the content's either");
}

/// `KOMPOZ_WINDOW_FILE`'s place is a window of its own's: a layer's size is its own, and its geometry isn't saved.
fn a_layer_windows_geometry_is_not_kept_in_the_window_file() {
    let dir = temp_dir("layer-window-file");
    let file = dir.join("windows.txt");
    let kept = "Layer\t10\t20\t200\t50\tfloating\n";
    for layer in [None, Some(WindowLayer())] {
        std::fs::write(&file, kept).unwrap();
        let layer_state = mutable_state_of(layer);
        let (mut windows, shared, queue) = layer_app_of(&layer_state, LayerShape::default(), Some(&file));
        rounds(&mut windows, &queue, 3);
        let size = shared.window_titled("Layer").expect("opened").size;
        windows.quit();
        drop(windows);
        let after = std::fs::read_to_string(&file).unwrap();
        if layer.is_none() {
            assert_eq!(size, (200, 50), "the control: a window of its own opens where the file says");
        } else {
            assert_eq!(size, (400, 36), "a layer's size is the app's");
            assert_eq!(after, kept, "a layer's geometry isn't written");
        }
    }
}

/// What an `application { }` of one `Window` titled "Role" has in `role_app`: its popup and layer as they are composed,
/// its `on_close_request`s counted, the platform windows made (the first `refuse` asked for refused) counted.
struct RoleApp {
    layer: MutableState<Option<WindowLayer>>,
    popup: MutableState<Option<WindowPopup>>,
    closes: Rc<Cell<u32>>,
    makes: Rc<Cell<u32>>,
    /// Whether the window is `focusable` (true unless a test says).
    focusable: MutableState<bool>,
    /// The times its content's `remember` made its value (once while its composition lasts).
    remembered: Rc<Cell<u32>>,
}

/// The app of [`RoleApp`] on the headless platform (`KOMPOZ_STATE_FILE` `state` where it has one), its platform
/// refusing the first `refuse` windows.
fn role_app(
    state: Option<&std::path::Path>,
    refuse: u32,
    layer: Option<WindowLayer>,
) -> (AppWindows<HeadlessPlatform>, Rc<HeadlessShared>, Arc<EventQueue>, RoleApp) {
    role_app_of(state, refuse, None, layer)
}

/// The same, the window a popup as `popup` says from the start.
fn role_app_of(
    state: Option<&std::path::Path>,
    refuse: u32,
    popup: Option<WindowPopup>,
    layer: Option<WindowLayer>,
) -> (AppWindows<HeadlessPlatform>, Rc<HeadlessShared>, Arc<EventQueue>, RoleApp) {
    let app = RoleApp {
        layer: mutable_state_of(layer),
        popup: mutable_state_of(popup),
        closes: Rc::default(),
        makes: Rc::default(),
        focusable: mutable_state_of(true),
        remembered: Rc::default(),
    };
    let (layer, popup, closes) = (app.layer.clone(), app.popup.clone(), app.closes.clone());
    let (focusable, remembered) = (app.focusable.clone(), app.remembered.clone());
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let (layer, popup, closes) = (layer.clone(), popup.clone(), closes.clone());
        let (focusable, remembered) = (focusable.clone(), remembered.clone());
        kompozable_block!({
            Window(
                on_close_request = move || closes.set(closes.get() + 1),
                layer = layer.get(),
                popup = popup.get(),
                focusable = focusable.get(),
                title = "Role".to_string(),
                state = remember_window_state(size = DpSize(Dp(400.0), Dp(36.0))),
                content = |_: &FrameWindowScope| {
                    let remembered = remembered.clone();
                    remember(move || remembered.set(remembered.get() + 1));
                    Box(modifier = Modifier.fill_max_size().background(Color::White))
                },
            );
        });
    }));
    let mut platform = HeadlessPlatform::new();
    if let Some(state) = state {
        platform.set_option("KOMPOZ_STATE_FILE", state.to_str().unwrap());
    }
    let (shared, queue) = (platform.shared(), platform.queue());
    let base = platform.for_window(WindowId::MAIN);
    let core = content.core(platform.for_window(WindowId::APPLICATION), &config(400.0, 300.0));
    let (asked, makes) = (Cell::new(0), app.makes.clone());
    let make = move |r: &WindowRequest| {
        asked.set(asked.get() + 1);
        if asked.get() <= refuse {
            return None;
        }
        makes.set(makes.get() + 1);
        Some(base.for_window(r.id()))
    };
    let mut windows = AppWindows::new(core, Box::new(make));
    assert!(windows.start());
    (windows, shared, queue, app)
}

/// A popup alone opens as a popup (no layer), a layer alone as a layer (no popup): each the role it asks, on the
/// platform (the control for `Window`'s panic given both, kompoz-ui's `a_window_cant_be_both_a_popup_and_a_layer`).
fn a_popup_alone_and_a_layer_alone_open_as_they_ask() {
    let popup = WindowPopup::default();
    let (mut windows, shared, queue, app) = role_app_of(None, 0, Some(popup), None);
    rounds(&mut windows, &queue, 3);
    let opened = shared.window_titled("Role").expect("the popup opened");
    assert_eq!((opened.popup, opened.layer), (Some(popup), None), "a popup, not a layer");
    assert_eq!(app.makes.get(), 1);
    let layer = named_args!(WindowLayer(anchor = LayerAnchor::Bottom, keyboard = LayerKeyboard::None));
    let (mut windows, shared, queue, app) = role_app_of(None, 0, None, Some(layer));
    rounds(&mut windows, &queue, 3);
    let opened = shared.window_titled("Role").expect("the layer opened");
    assert_eq!((opened.popup, opened.layer), (None, Some(given(layer))), "a layer, not a popup");
    assert_eq!(app.makes.get(), 1);
}

/// A popup given or taken away, a layer given, taken away or changed: the window is opened again as it says (one
/// rule for the roles), and that is not the app quitting (nothing a quit does is done: its state file isn't written).
fn a_changed_role_opens_the_window_again_not_ending_it() {
    let dir = temp_dir("role-reopen");
    let state = dir.join("state");
    let (mut windows, shared, queue, app) = role_app(Some(&state), 0, None);
    rounds(&mut windows, &queue, 3);
    let seen = || shared.window_titled("Role").map(|w| (w.popup, w.layer));
    assert_eq!((seen(), app.makes.get()), (Some((None, None)), 1));
    let popup = WindowPopup::default();
    let layer = named_args!(WindowLayer(anchor = LayerAnchor::Bottom));
    let steps: [(Option<WindowPopup>, Option<WindowLayer>); 5] =
        [(Some(popup), None), (None, None), (None, Some(layer)), (None, Some(WindowLayer())), (Some(popup), None)];
    for (i, (p, l)) in steps.into_iter().enumerate() {
        app.layer.set(l);
        app.popup.set(p);
        rounds(&mut windows, &queue, 4);
        assert_eq!(seen(), Some((p, l.map(given))), "step {i}: the platform was given the role");
        assert_eq!(app.makes.get(), 2 + i as u32, "step {i}: opened again once");
        assert!(!windows.quitting(), "step {i}: the app goes on");
        assert!(!state.exists(), "step {i}: no state written, as a quit does");
    }
    // The same role given again leaves it be.
    app.popup.set(Some(popup));
    rounds(&mut windows, &queue, 3);
    assert_eq!(app.makes.get(), 6);
    // (the control: the app's end writes it)
    windows.quit();
    assert!(state.exists(), "a quit writes the state");
}

/// A window that couldn't be opened is tried again as its request changes (its role), not before.
fn a_changed_request_is_tried_again_where_the_window_couldnt_be_opened() {
    let (mut windows, shared, queue, app) = role_app(None, 1, Some(WindowLayer()));
    rounds(&mut windows, &queue, 4);
    assert!(shared.window_titled("Role").is_none(), "the first opening was refused");
    rounds(&mut windows, &queue, 4);
    assert!(shared.window_titled("Role").is_none(), "nothing changed: not tried again");
    assert_eq!(app.makes.get(), 0);
    app.layer.set(Some(named_args!(WindowLayer(anchor = LayerAnchor::Bottom))));
    rounds(&mut windows, &queue, 4);
    let opened = shared.window_titled("Role").expect("the changed request was tried again");
    assert_eq!(opened.layer.map(|l| l.anchor), Some(PhysicalAnchor::Bottom));
    assert_eq!(app.makes.get(), 1);
}

/// The Escape key pressed in window `id` (down and up).
fn escape(queue: &Arc<EventQueue>, id: WindowId) {
    for down in [true, false] {
        let (key, code_point, modifiers, time) = (Key::Escape, 0, KeyModifiers::None, 0);
        queue.post_to(
            id,
            match down {
                true => Event::KeyDown { key, code_point, modifiers, time, from_soft_keyboard: false },
                false => Event::KeyUp { key, code_point, modifiers, time, from_soft_keyboard: false },
            },
        );
    }
}

/// Escape its content leaves unused closes a layer that asked for it (`close_on_escape`: a launcher's) and takes the
/// keyboard (`on_close_request`), as a popup's; one that never has it (`LayerKeyboard::None`) isn't asked to, nor is
/// one that didn't ask (the default: a panel's, which Escape in its content never closes); the focus gone elsewhere
/// closes no layer.
fn escape_closes_a_layer_that_asks_for_it_and_takes_the_keyboard() {
    let cases = [
        (LayerKeyboard::OnDemand, true, 1),
        (LayerKeyboard::Exclusive, true, 1),
        (LayerKeyboard::None, true, 0),
        (LayerKeyboard::OnDemand, false, 0),
        (LayerKeyboard::Exclusive, false, 0),
    ];
    for (keyboard, close_on_escape, closes) in cases {
        let layer = named_args!(WindowLayer(keyboard = keyboard, close_on_escape = close_on_escape));
        let (mut windows, shared, queue, app) = role_app(None, 0, Some(layer));
        rounds(&mut windows, &queue, 3);
        let (id, _) = shared.windows().into_iter().find(|(_, w)| w.title == "Role").expect("opened");
        queue.post_to(id, Event::FocusLost);
        rounds(&mut windows, &queue, 2);
        assert_eq!(app.closes.get(), 0, "{keyboard:?}: the focus lost closes a popup only");
        escape(&queue, id);
        rounds(&mut windows, &queue, 3);
        assert_eq!(app.closes.get(), closes, "{keyboard:?}, close_on_escape {close_on_escape}");
    }
}

/// (stage 21) A `Window` that isn't focusable takes no keyboard as a layer whatever its layer asks: the platform is
/// given `LayerKeyboard::None` (on every platform alike), and Escape doesn't close it even where it asked for that.
fn a_layer_that_isnt_focusable_takes_no_keyboard() {
    for keyboard in [LayerKeyboard::OnDemand, LayerKeyboard::Exclusive, LayerKeyboard::None] {
        let layer = named_args!(WindowLayer(keyboard = keyboard, close_on_escape = true));
        let (mut windows, shared, queue, app) = role_app(None, 0, Some(layer));
        app.focusable.set(false);
        rounds(&mut windows, &queue, 3);
        let (id, opened) = shared.windows().into_iter().find(|(_, w)| w.title == "Role").expect("opened");
        assert_eq!(opened.layer.map(|l| l.keyboard), Some(LayerKeyboard::None), "{keyboard:?}");
        escape(&queue, id);
        rounds(&mut windows, &queue, 3);
        assert_eq!(app.closes.get(), 0, "{keyboard:?}: no keyboard, nothing closed by a key");
    }
    // (focusable: the layer's own keyboard)
    let (mut windows, shared, queue, _app) =
        role_app(None, 0, Some(named_args!(WindowLayer(keyboard = LayerKeyboard::Exclusive))));
    rounds(&mut windows, &queue, 3);
    let opened = shared.window_titled("Role").expect("opened");
    assert_eq!(opened.layer.map(|l| l.keyboard), Some(LayerKeyboard::Exclusive));
}

/// (stage 21) The platform's `ReopenRequest` (a Wayland layer whose output went: its surface taken away by the
/// compositor) opens the window again as it is, its composition kept (its content's `remember` not made again),
/// nothing closed: no `on_close_request`, the app going on.
fn a_reopen_request_opens_the_window_again_its_content_kept() {
    let (mut windows, shared, queue, app) = role_app(None, 0, Some(named_args!(WindowLayer(reserve_space = true))));
    rounds(&mut windows, &queue, 3);
    let (id, opened) = shared.windows().into_iter().find(|(_, w)| w.title == "Role").expect("opened");
    assert_eq!((shared.opens(id), app.remembered.get()), (1, 1));
    queue.post_to(id, Event::ReopenRequest);
    rounds(&mut windows, &queue, 3);
    let again = shared.window_titled("Role").expect("open again");
    assert_eq!(shared.opens(id), 2, "the platform window opened again");
    assert_eq!(again.layer, opened.layer, "as it was");
    assert_eq!(app.remembered.get(), 1, "its composition kept");
    assert_eq!((app.closes.get(), app.makes.get()), (0, 1), "nothing closed, the same core");
    assert!(!windows.quitting(), "the app goes on");
}

/// A layer's relative anchors (`Start`, `End` and the corners named by them) follow its content's layout direction:
/// `Start` is the left in a left-to-right layout, the right in a right-to-left one. The physical ones (`Left`,
/// `TopRight` …) and those on no side (`Top`, `Bottom`, `Center`, `Fill`) are the same in both.
fn relative_anchors_follow_the_layout_direction() {
    use LayoutDirection::{Ltr, Rtl};
    assert_eq!(resolve_anchor(LayerAnchor::TopStart, Ltr), PhysicalAnchor::TopLeft);
    assert_eq!(resolve_anchor(LayerAnchor::End, Ltr), PhysicalAnchor::Right);
    assert_eq!(resolve_anchor(LayerAnchor::TopStart, Rtl), PhysicalAnchor::TopRight);
    assert_eq!(resolve_anchor(LayerAnchor::Start, Rtl), PhysicalAnchor::Right);
    assert_eq!(resolve_anchor(LayerAnchor::BottomEnd, Rtl), PhysicalAnchor::BottomLeft);
    // Every relative anchor, in both directions.
    let relative = [
        (LayerAnchor::Start, PhysicalAnchor::Left, PhysicalAnchor::Right),
        (LayerAnchor::End, PhysicalAnchor::Right, PhysicalAnchor::Left),
        (LayerAnchor::TopStart, PhysicalAnchor::TopLeft, PhysicalAnchor::TopRight),
        (LayerAnchor::TopEnd, PhysicalAnchor::TopRight, PhysicalAnchor::TopLeft),
        (LayerAnchor::BottomStart, PhysicalAnchor::BottomLeft, PhysicalAnchor::BottomRight),
        (LayerAnchor::BottomEnd, PhysicalAnchor::BottomRight, PhysicalAnchor::BottomLeft),
    ];
    for (anchor, ltr, rtl) in relative {
        assert_eq!((resolve_anchor(anchor, Ltr), resolve_anchor(anchor, Rtl)), (ltr, rtl), "{anchor:?}");
    }
    // The physical ones and those on no side: never flipped.
    let fixed = [
        (LayerAnchor::Top, PhysicalAnchor::Top),
        (LayerAnchor::Bottom, PhysicalAnchor::Bottom),
        (LayerAnchor::Center, PhysicalAnchor::Center),
        (LayerAnchor::Fill, PhysicalAnchor::Fill),
        (LayerAnchor::Left, PhysicalAnchor::Left),
        (LayerAnchor::Right, PhysicalAnchor::Right),
        (LayerAnchor::TopLeft, PhysicalAnchor::TopLeft),
        (LayerAnchor::TopRight, PhysicalAnchor::TopRight),
        (LayerAnchor::BottomLeft, PhysicalAnchor::BottomLeft),
        (LayerAnchor::BottomRight, PhysicalAnchor::BottomRight),
    ];
    for (anchor, physical) in fixed {
        assert_eq!((resolve_anchor(anchor, Ltr), resolve_anchor(anchor, Rtl)), (physical, physical), "{anchor:?}");
    }
}

/// The platform sees a layer's anchor resolved by its content's layout direction: a `TopStart` layer whose content is
/// laid out right to left is at the top right (and, the control, at the top left left to right).
fn a_layer_reaches_the_platform_resolved() {
    for (direction, expected) in [("rtl", PhysicalAnchor::TopRight), ("ltr", PhysicalAnchor::TopLeft)] {
        let layer = named_args!(WindowLayer(anchor = LayerAnchor::TopStart, margin = Dp(8.0)));
        let (mut windows, shared, queue, _app) = role_app(None, 0, Some(layer));
        // (The system's direction, told to the app too: its root provides it around `Window(…)`, as Compose's
        // `application` provides the locale's.)
        shared.set_option("KOMPOZ_LAYOUT_DIRECTION", direction);
        queue.post_to(windows.app_id(), Event::MetricsChanged);
        rounds(&mut windows, &queue, 3);
        let given = shared.window_titled("Role").expect("opened").layer.expect("as a layer");
        assert_eq!(given.anchor, expected, "{direction}");
        assert_eq!(given.margin, Dp(8.0), "{direction}: the rest as the app asked");
    }
}

/// The layout direction changing while a layer is open moves it, the window kept (not opened again: it is no new
/// role): the platform is asked once to place it again at the anchor the new direction resolves to.
fn a_direction_change_moves_the_layer_without_reopening() {
    let layer = named_args!(WindowLayer(anchor = LayerAnchor::Start, reserve_space = true));
    let (mut windows, shared, queue, app) = role_app(None, 0, Some(layer));
    shared.set_option("KOMPOZ_LAYOUT_DIRECTION", "ltr");
    rounds(&mut windows, &queue, 3);
    let (id, opened) = shared.windows().into_iter().find(|(_, w)| w.title == "Role").expect("opened");
    assert_eq!(opened.layer.map(|l| l.anchor), Some(PhysicalAnchor::Left));
    assert_eq!((opened.layer_placed, app.makes.get()), (0, 1));
    // (A change of the system's: every window told, the app's composition too, as the platforms route it.)
    shared.set_option("KOMPOZ_LAYOUT_DIRECTION", "rtl");
    queue.post_to(windows.app_id(), Event::MetricsChanged);
    queue.post_to(id, Event::MetricsChanged);
    rounds(&mut windows, &queue, 3);
    let now = shared.windows();
    assert_eq!(now.keys().copied().collect::<Vec<_>>(), [id], "the same window, alone");
    let moved = &now[&id];
    assert_eq!(moved.layer.map(|l| l.anchor), Some(PhysicalAnchor::Right), "placed at the new direction's start");
    assert_eq!(moved.layer_placed, 1, "placed again once");
    assert_eq!(app.makes.get(), 1, "not opened again");
    // Nothing changed: not placed again.
    rounds(&mut windows, &queue, 3);
    assert_eq!(shared.windows()[&id].layer_placed, 1);
    // And back.
    shared.set_option("KOMPOZ_LAYOUT_DIRECTION", "ltr");
    queue.post_to(windows.app_id(), Event::MetricsChanged);
    queue.post_to(id, Event::MetricsChanged);
    rounds(&mut windows, &queue, 3);
    let back = &shared.windows()[&id];
    assert_eq!((back.layer.map(|l| l.anchor), back.layer_placed, app.makes.get()), (Some(PhysicalAnchor::Left), 2, 1));
}

/// A `TopStart` layer window "Dir" whose `Window(…)` is wrapped in a `LocalLayoutDirection` provider of `provided`'s
/// value (none: not wrapped), its content noting the direction it sees; on the headless platform, its system direction
/// `system` (`KOMPOZ_LAYOUT_DIRECTION`). The app windows, the platform, its queue, the provided value's state, the
/// direction the content saw last and how many platform windows were made.
#[allow(clippy::type_complexity)]
fn direction_app(
    provided: Option<LayoutDirection>,
    system: &str,
) -> (
    AppWindows<HeadlessPlatform>,
    Rc<HeadlessShared>,
    Arc<EventQueue>,
    MutableState<LayoutDirection>,
    Rc<Cell<Option<LayoutDirection>>>,
    Rc<Cell<u32>>,
) {
    let wrapped = provided.is_some();
    let direction = mutable_state_of(provided.unwrap_or(LayoutDirection::Ltr));
    let seen: Rc<Cell<Option<LayoutDirection>>> = Rc::default();
    let (given, noted) = (direction.clone(), seen.clone());
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let (given, noted) = (given.clone(), noted.clone());
        kompozable_block!({
            let window = move || {
                let noted = noted.clone();
                Window(
                    on_close_request = || {},
                    layer = Some(named_args!(WindowLayer(anchor = LayerAnchor::TopStart))),
                    title = "Dir".to_string(),
                    state = remember_window_state(size = DpSize(Dp(200.0), Dp(36.0))),
                    content = move |_: &FrameWindowScope| {
                        noted.set(Some(LocalLayoutDirection.current()));
                        Box(modifier = Modifier.fill_max_size().background(Color::White));
                    },
                );
            };
            if wrapped {
                KompozitionLocalProvider(&[LocalLayoutDirection.provides(given.get())], window);
            } else {
                window();
            }
        });
    }));
    let mut platform = HeadlessPlatform::new();
    platform.set_option("KOMPOZ_LAYOUT_DIRECTION", system);
    let (shared, queue) = (platform.shared(), platform.queue());
    let base = platform.for_window(WindowId::MAIN);
    let core = content.core(platform.for_window(WindowId::APPLICATION), &config(400.0, 300.0));
    let makes: Rc<Cell<u32>> = Rc::default();
    let made = makes.clone();
    let make = move |r: &WindowRequest| {
        made.set(made.get() + 1);
        Some(base.for_window(r.id()))
    };
    let mut windows = AppWindows::new(core, Box::new(make));
    assert!(windows.start());
    rounds(&mut windows, &queue, 3);
    (windows, shared, queue, direction, seen, makes)
}

/// No `LocalLayoutDirection` provided around `Window(…)`: the window's content and its layer's anchor follow the
/// system's direction (`KOMPOZ_LAYOUT_DIRECTION` here), as Compose Desktop's window falls back to the locale.
fn without_a_provider_the_window_follows_the_system_direction() {
    use LayoutDirection::{Ltr, Rtl};
    for (system, direction, anchor) in [("ltr", Ltr, PhysicalAnchor::TopLeft), ("rtl", Rtl, PhysicalAnchor::TopRight)] {
        let (_windows, shared, _queue, _given, seen, makes) = direction_app(None, system);
        let opened = shared.window_titled("Dir").expect("opened");
        assert_eq!(seen.get(), Some(direction), "{system}: the content's");
        assert_eq!(opened.layer.map(|l| l.anchor), Some(anchor), "{system}: the anchor's");
        assert_eq!(makes.get(), 1);
    }
}

/// A `LocalLayoutDirection` provided around `Window(…)` reaches the window (Compose Desktop's `Window` reads it at the
/// call and sets its window's orientation from it): wrapped in `Rtl` on a left-to-right system, its content is laid out
/// right to left and a `TopStart` layer is at the top right; wrapped in `Ltr` on a right-to-left one, the reverse.
fn a_direction_provided_around_the_window_reaches_it() {
    use LayoutDirection::{Ltr, Rtl};
    for (system, provided, anchor) in [("ltr", Rtl, PhysicalAnchor::TopRight), ("rtl", Ltr, PhysicalAnchor::TopLeft)] {
        let (_windows, shared, _queue, _given, seen, _makes) = direction_app(Some(provided), system);
        let opened = shared.window_titled("Dir").expect("opened");
        assert_eq!(seen.get(), Some(provided), "{system}: the content sees the provided direction");
        assert_eq!(opened.layer.map(|l| l.anchor), Some(anchor), "{system}: the anchor resolved by it");
    }
}

/// The direction provided around `Window(…)` changing while the window is open: its content is composed again in the
/// new one and the layer is placed again at the anchor it names, the window kept (the same one, not made again).
fn a_provided_direction_change_moves_the_layer_without_reopening() {
    use LayoutDirection::{Ltr, Rtl};
    let (mut windows, shared, queue, given, seen, makes) = direction_app(Some(Ltr), "ltr");
    let (id, opened) = shared.windows().into_iter().find(|(_, w)| w.title == "Dir").expect("opened");
    assert_eq!((seen.get(), opened.layer.map(|l| l.anchor)), (Some(Ltr), Some(PhysicalAnchor::TopLeft)));
    assert_eq!((opened.layer_placed, makes.get()), (0, 1));
    given.set(Rtl);
    rounds(&mut windows, &queue, 3);
    let now = shared.windows();
    assert_eq!(now.keys().copied().collect::<Vec<_>>(), [id], "the same window, alone");
    let moved = &now[&id];
    assert_eq!(seen.get(), Some(Rtl), "the content composed again in the new direction");
    assert_eq!(moved.layer.map(|l| l.anchor), Some(PhysicalAnchor::TopRight), "placed at the new direction's start");
    assert_eq!((moved.layer_placed, makes.get()), (1, 1), "placed again once, not opened again");
    // Nothing changed: not placed again.
    rounds(&mut windows, &queue, 3);
    assert_eq!(shared.windows()[&id].layer_placed, 1);
    // And back.
    given.set(Ltr);
    rounds(&mut windows, &queue, 3);
    let back = &shared.windows()[&id];
    assert_eq!(seen.get(), Some(Ltr));
    assert_eq!((back.layer.map(|l| l.anchor), back.layer_placed, makes.get()), (Some(PhysicalAnchor::TopLeft), 2, 1));
}

/// The system's direction changing (a language, `KOMPOZ_LAYOUT_DIRECTION` here, told the app and its windows) with no
/// provider around `Window(…)`: the window's content is composed again in the new direction (what it reads of
/// `LocalLayoutDirection`), and its layer placed again at the anchor that names, the window kept.
fn a_system_direction_change_reaches_the_windows_content() {
    use LayoutDirection::{Ltr, Rtl};
    let (mut windows, shared, queue, _given, seen, makes) = direction_app(None, "ltr");
    let (id, opened) = shared.windows().into_iter().find(|(_, w)| w.title == "Dir").expect("opened");
    assert_eq!((seen.get(), opened.layer.map(|l| l.anchor)), (Some(Ltr), Some(PhysicalAnchor::TopLeft)));
    for (system, direction, anchor, placed) in
        [("rtl", Rtl, PhysicalAnchor::TopRight, 1), ("ltr", Ltr, PhysicalAnchor::TopLeft, 2)]
    {
        // (as the platforms route a language change: the app's composition and every window told)
        shared.set_option("KOMPOZ_LAYOUT_DIRECTION", system);
        queue.post_to(windows.app_id(), Event::MetricsChanged);
        queue.post_to(id, Event::MetricsChanged);
        rounds(&mut windows, &queue, 3);
        assert_eq!(seen.get(), Some(direction), "{system}: the content sees the system's new direction");
        let now = &shared.windows()[&id];
        assert_eq!(now.layer.map(|l| l.anchor), Some(anchor), "{system}: the anchor follows it");
        assert_eq!((now.layer_placed, makes.get()), (placed, 1), "{system}: placed again, the same window");
    }
}

/// (stage 20) An own frame's title bar in the app's theme's colors from the window's first frame on, in a script's
/// shot as on the screen: the window's outermost theme tells the frame its colors (kompoz-ui's `WindowFrameTheme`,
/// as kompoz-material3's `MaterialTheme` does) as the content composes, and the bar above it — composed before it —
/// takes them within the same frame (the host composes again while a pass wrote state). The shot's first frame and a
/// later one are the same picture: the bar's dark theme's shade (`DarkTint`, black at 10%: see-through, the glass —
/// what the compositor shows behind it isn't the window's) and its glyphs in the theme's light content color, with
/// their own colors (a PNG's alpha is straight); without a theme, the system theme's (the headless one's light).
fn an_own_frame_s_first_shot_has_the_theme_s_bar() {
    let shots = |themed: bool| {
        let dir = temp_dir(if themed { "own-frame-themed" } else { "own-frame-unthemed" });
        let (first, later) = (dir.join("first.png"), dir.join("later.png"));
        // SAFETY: the tests run one after another on this thread, nothing else reads the environment meanwhile.
        unsafe { std::env::set_var("KOMPOZ_OWN_FRAME", "1") };
        let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
            kompozable_block!({
                Window(
                    on_close_request = || {},
                    title = "Gece".to_string(),
                    own_frame = true,
                    state = remember_window_state(size = DpSize(Dp(240.0), Dp(120.0))),
                    content = move |_: &FrameWindowScope| {
                        // (Material 3's dark scheme's on_surface and surface, as its MaterialTheme tells them)
                        if themed {
                            kompoz_ui::window::WindowFrameTheme(
                                Color::from_argb(0xFFE6E0E9),
                                Color::from_argb(0xFF141218),
                            );
                        }
                        Box(modifier = Modifier.fill_max_size().background(Color::from_argb(0xFF141218)));
                    },
                );
            });
        }));
        let mut platform = HeadlessPlatform::new();
        let script = format!("@Gece: shot {};wait 10;@Gece: shot {};wait 2;quit", first.display(), later.display());
        platform.set_option("KOMPOZ_SCRIPT", &script);
        let queue = platform.queue();
        let mut windows = headless_windows(platform, &config(240.0, 120.0), &content);
        assert!(windows.start());
        kompoz_platform::headless::run_windows(&mut windows, &queue);
        unsafe { std::env::remove_var("KOMPOZ_OWN_FRAME") };
        drop(windows);
        let (first, later) = (picture(&first), picture(&later));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(first.pixels() == later.pixels(), "the first frame is the later frames' (themed: {themed})");
        first
    };
    let at = |img: &ImageBitmap, x: usize, y: usize| -> [u8; 4] {
        img.pixels()[(y * img.width() as usize + x) * 4..][..4].try_into().unwrap()
    };
    // (the bar 40 dp at the window's top, its buttons at its end; the content below it)
    let dark = shots(true);
    let (w, h) = (dark.width() as usize, dark.height() as usize);
    let k = h as f32 / 120.0;
    let bar = (40.0 * k) as usize;
    assert_eq!(at(&dark, w / 4, bar / 2), [0, 0, 0, 26], "the dark theme's shade, see-through");
    assert_eq!(at(&dark, w / 4, bar + (h - bar) / 2), [0x14, 0x12, 0x18, 255], "the content");
    let glyphs: Vec<[u8; 4]> = (w / 2..w)
        .flat_map(|x| (0..bar).map(move |y| (x, y)))
        .map(|(x, y)| at(&dark, x, y))
        .filter(|p| p[3] > 128)
        .collect();
    assert!(!glyphs.is_empty(), "the buttons' glyphs are drawn");
    assert!(glyphs.iter().all(|p| p[..3].iter().all(|&c| c > 200)), "in the theme's light content color: {glyphs:?}");
    // Without a theme: the system theme's (the headless platform's light one: its light shade).
    let light = shots(false);
    assert_eq!(at(&light, w / 4, bar / 2), [0, 0, 0, 10], "the light shade");
}

/// (stage 20) A dialog's Close alone (`Window(minimizable = false, maximizable = false)`) in its own frame: the
/// platform given it as the window opens, the frame's bar told it has neither button (`LocalWindowFrame`), its double
/// click (a maximize, as the desktop says here) and a Minimize asked of it going nowhere, its Close through; the
/// window's buttons back while it is open: the platform told, the bar's double click maximizing again.
fn a_dialog_shows_close_alone_and_is_never_maximized_from_its_bar() {
    use kompoz_ui::window::WindowAction as A;
    // SAFETY: the tests run one after another on this thread, nothing else reads the environment meanwhile.
    unsafe { std::env::set_var("KOMPOZ_OWN_FRAME", "1") };
    let dialog = mutable_state_of(true);
    let buttons = Rc::new(Cell::new((true, true)));
    let (d, b) = (dialog.clone(), buttons.clone());
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let (d, b) = (d.clone(), b.clone());
        kompozable_block!({
            let b = b.clone();
            Window(
                on_close_request = || {},
                title = "Diyalog".to_string(),
                own_frame = true,
                minimizable = !d.get(),
                maximizable = !d.get(),
                state = remember_window_state(size = DpSize(Dp(240.0), Dp(120.0))),
                content = move |_: &FrameWindowScope| {
                    let frame = kompoz_ui::window::LocalWindowFrame.current();
                    b.set((frame.can_minimize(), frame.can_maximize()));
                },
            );
        });
    }));
    let platform = HeadlessPlatform::new();
    let (shared, queue) = (platform.shared(), platform.queue());
    let mut windows = headless_windows(platform, &config(240.0, 120.0), &content);
    assert!(windows.start());
    rounds(&mut windows, &queue, 4);
    let (id, w) = shared.windows().into_iter().find(|(_, w)| w.title == "Diyalog").expect("the dialog opened");
    assert_eq!((w.minimizable, w.maximizable), (false, false), "the platform given it as it opened");
    assert_eq!(buttons.get(), (false, false), "the bar: Close alone");
    let core = windows.core_mut(id).expect("its core");
    for action in [A::CaptionDoubleClick, A::ToggleMaximize, A::Minimize, A::Close] {
        core.window_action(action, Offset::Zero);
    }
    assert_eq!(shared.take_window_actions(), [(id, A::Close)], "nothing minimized or maximized from its bar");
    dialog.set(false);
    rounds(&mut windows, &queue, 4);
    let w = shared.window_titled("Diyalog").expect("still open");
    assert_eq!((w.minimizable, w.maximizable), (true, true), "the platform told");
    assert_eq!(buttons.get(), (true, true), "the bar's buttons back");
    windows.core_mut(id).expect("its core").window_action(A::CaptionDoubleClick, Offset::Zero);
    assert_eq!(shared.take_window_actions(), [(id, A::ToggleMaximize)], "its double click maximizing");
    unsafe { std::env::remove_var("KOMPOZ_OWN_FRAME") };
    drop(windows);
}

/// (stage 20) A `Window`'s foreign parent (`ForeignParent::parse` of a portal's `parent_window`) reaches the platform
/// as the window opens and as it changes; an empty or malformed one, or a popup's, is none.
fn a_foreign_parent_reaches_the_platform() {
    use kompoz_ui::window::{ForeignParent, WindowPopup};
    let parent = mutable_state_of("wayland:abc-123".to_string());
    let p = parent.clone();
    let content = AppContent::Application(Rc::new(move |_: &ApplicationScope| {
        let p = p.clone();
        kompozable_block!({
            Window(
                on_close_request = || {},
                title = "Seç".to_string(),
                foreign_parent = ForeignParent::parse(&p.get()),
                content = |_: &FrameWindowScope| {},
            );
            Window(
                on_close_request = || {},
                title = "Panel".to_string(),
                popup = Some(WindowPopup()),
                foreign_parent = ForeignParent::parse("x11:2a"),
                content = |_: &FrameWindowScope| {},
            );
        });
    }));
    let platform = HeadlessPlatform::new();
    let (shared, queue) = (platform.shared(), platform.queue());
    let mut windows = headless_windows(platform, &config(240.0, 120.0), &content);
    assert!(windows.start());
    rounds(&mut windows, &queue, 4);
    let of = |title: &str| shared.window_titled(title).expect("open").foreign_parent;
    assert_eq!(of("Seç"), Some(ForeignParent::Wayland("abc-123".into())), "as it opened");
    assert_eq!(of("Panel"), None, "a popup has none");
    for (given, want) in [
        ("x11:4a0000b", Some(ForeignParent::X11(0x4a0000b))),
        ("", None),
        ("x11:nope", None),
        ("wayland:def", Some(ForeignParent::Wayland("def".into()))),
    ] {
        parent.set(given.to_string());
        rounds(&mut windows, &queue, 3);
        assert_eq!(of("Seç"), want, "'{given}' followed, the window kept open");
    }
    drop(windows);
}

fn main() {
    kompoz_runtime::set_ui_thread();
    // (stage 20: a window's own frame drawn by the window-frame library, as its installer gives it as an app starts)
    kompoz_window_frame::install();
    let required = std::env::var_os("KOMPOZ_GPU_REQUIRED").is_some_and(|v| v == "1");
    match device::create(device::NATIVE_BACKEND, Surface::default()) {
        Ok(d) => println!("device: {}", d.device_name()),
        Err(why) => {
            println!("skipped: {why}");
            std::process::exit(if required { 1 } else { 0 });
        }
    }
    let tests: &[(&str, fn())] = &[
        ("relative_anchors_follow_the_layout_direction", relative_anchors_follow_the_layout_direction),
        ("a_layer_reaches_the_platform_resolved", a_layer_reaches_the_platform_resolved),
        ("a_direction_change_moves_the_layer_without_reopening", a_direction_change_moves_the_layer_without_reopening),
        (
            "without_a_provider_the_window_follows_the_system_direction",
            without_a_provider_the_window_follows_the_system_direction,
        ),
        ("a_direction_provided_around_the_window_reaches_it", a_direction_provided_around_the_window_reaches_it),
        (
            "a_provided_direction_change_moves_the_layer_without_reopening",
            a_provided_direction_change_moves_the_layer_without_reopening,
        ),
        ("a_layer_window_reaches_the_platform", a_layer_window_reaches_the_platform),
        ("a_popup_alone_and_a_layer_alone_open_as_they_ask", a_popup_alone_and_a_layer_alone_open_as_they_ask),
        (
            "a_system_direction_change_reaches_the_windows_content",
            a_system_direction_change_reaches_the_windows_content,
        ),
        ("changing_the_layer_reopens_the_window", changing_the_layer_reopens_the_window),
        ("a_changed_role_opens_the_window_again_not_ending_it", a_changed_role_opens_the_window_again_not_ending_it),
        (
            "a_changed_request_is_tried_again_where_the_window_couldnt_be_opened",
            a_changed_request_is_tried_again_where_the_window_couldnt_be_opened,
        ),
        (
            "escape_closes_a_layer_that_asks_for_it_and_takes_the_keyboard",
            escape_closes_a_layer_that_asks_for_it_and_takes_the_keyboard,
        ),
        ("a_layer_that_isnt_focusable_takes_no_keyboard", a_layer_that_isnt_focusable_takes_no_keyboard),
        (
            "a_reopen_request_opens_the_window_again_its_content_kept",
            a_reopen_request_opens_the_window_again_its_content_kept,
        ),
        ("a_shaped_layer_window_takes_its_corners_and_shadow", a_shaped_layer_window_takes_its_corners_and_shadow),
        ("an_own_frame_draws_its_title_bar_above_the_content", an_own_frame_draws_its_title_bar_above_the_content),
        ("an_own_frame_s_first_shot_has_the_theme_s_bar", an_own_frame_s_first_shot_has_the_theme_s_bar),
        (
            "a_dialog_shows_close_alone_and_is_never_maximized_from_its_bar",
            a_dialog_shows_close_alone_and_is_never_maximized_from_its_bar,
        ),
        ("a_foreign_parent_reaches_the_platform", a_foreign_parent_reaches_the_platform),
        (
            "a_layer_windows_geometry_is_not_kept_in_the_window_file",
            a_layer_windows_geometry_is_not_kept_in_the_window_file,
        ),
        ("a_scripts_click_changes_the_shot", a_scripts_click_changes_the_shot),
        ("a_resize_gives_the_window_its_size", a_resize_gives_the_window_its_size),
        ("a_scripts_mouse_holds_its_modifiers", a_scripts_mouse_holds_its_modifiers),
        ("a_scripts_mouse_drags_a_command_at_a_time", a_scripts_mouse_drags_a_command_at_a_time),
        ("a_scripts_clicks_on_a_double_clickable", a_scripts_clicks_on_a_double_clickable),
        ("a_double_click_handed_over_late_is_a_double_click", a_double_click_handed_over_late_is_a_double_click),
        (
            "a_scripts_click_while_a_tooltip_shows_reaches_the_row",
            a_scripts_click_while_a_tooltip_shows_reaches_the_row,
        ),
        (
            "a_scripts_select_all_then_typing_replaces_a_fields_text",
            a_scripts_select_all_then_typing_replaces_a_fields_text,
        ),
        ("the_content_takes_its_main_window_full_screen", the_content_takes_its_main_window_full_screen),
        ("a_script_fills_the_clipboard_as_another_app_would", a_script_fills_the_clipboard_as_another_app_would),
        (
            "a_platform_presenting_pixels_is_handed_each_changed_frame",
            a_platform_presenting_pixels_is_handed_each_changed_frame,
        ),
        ("the_saved_state_goes_to_its_file_and_comes_back", the_saved_state_goes_to_its_file_and_comes_back),
        ("frames_are_paced_on_the_displays_beat", frames_are_paced_on_the_displays_beat),
        ("a_scripts_frames_wait_for_background_work", a_scripts_frames_wait_for_background_work),
        ("the_platforms_events_are_the_hosts_input", the_platforms_events_are_the_hosts_input),
        ("the_title_bar_frames_the_content_and_asks_the_window", the_title_bar_frames_the_content_and_asks_the_window),
        ("metrics_are_read_once_before_the_next_input_or_frame", metrics_are_read_once_before_the_next_input_or_frame),
        ("the_kept_frame_reaches_swapchain_images_of_every_age", the_kept_frame_reaches_swapchain_images_of_every_age),
        ("an_unseen_window_is_not_drawn", an_unseen_window_is_not_drawn),
        ("picture_in_picture_on_a_desktop", picture_in_picture_on_a_desktop),
        ("the_windows_events_move_the_apps_lifecycle", the_windows_events_move_the_apps_lifecycle),
        ("a_resize_during_a_frame_draws_the_next_at_its_size", a_resize_during_a_frame_draws_the_next_at_its_size),
        (
            "the_surface_lost_and_back_waits_for_the_frame_in_flight",
            the_surface_lost_and_back_waits_for_the_frame_in_flight,
        ),
        ("ending_with_a_frame_in_flight_lets_it_finish", ending_with_a_frame_in_flight_lets_it_finish),
        ("the_platforms_commits_go_between_the_frames", the_platforms_commits_go_between_the_frames),
        (
            "a_bitmap_bigger_than_a_texture_is_drawn_on_the_ui_thread",
            a_bitmap_bigger_than_a_texture_is_drawn_on_the_ui_thread,
        ),
    ];
    kompoz_test_runner::run(tests);
}
