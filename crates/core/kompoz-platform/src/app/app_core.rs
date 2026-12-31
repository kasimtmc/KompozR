//! The app core: a KompozR app on any platform. The app composed by the host, drawn by the GPU
//! renderer into a kept frame where only what changed is drawn again, shown in the platform's window; the
//! platform's events turned into the host's input; frames paced on the display's beat; a script driving it
//! (`KOMPOZ_SCRIPT`); the environment's flags. What is the platform's own comes through [`Platform`]; nothing here
//! knows which one it is on.
//!
//! The environment:
//! - `KOMPOZ_GPU=vulkan|metal|webgpu|auto`: the renderer's backend (auto: the platform's order, the first that
//!   starts).
//! - `KOMPOZ_SCRIPT`: see [`script`](super::script). `KOMPOZ_STATE_FILE=path`: the saved state written there at exit
//!   and read at start (`remember_saveable` on the desktop, as Android ends and brings back an app).
//! - `KOMPOZ_TRACE`: what each recomposition ran. `KOMPOZ_PROFILE`: where frame time goes. `KOMPOZ_FRAME_TIMES`:
//!   every frame's phases, a line each.
//! - `KOMPOZ_DAMAGE_CHECK`: each frame's kept pixels compared with all of it drawn afresh (stale pixels logged).
//!   `KOMPOZ_KEEP_CHECK`: each frame's recording keeping nodes compared with one drawing them all.
//!   `KOMPOZ_DAMAGE_SHOW`: what was drawn again outlined in the window. `KOMPOZ_FULL_REDRAW`: all of every frame
//!   drawn.
//! - `KOMPOZ_LAYOUT_DIRECTION=rtl|ltr`, `KOMPOZ_LANGUAGE=tr|en`: instead of the system language's.

use super::menu_bar::MenuBarFrame;
use super::pip::{PIP_MAX_ACTIONS, PipOverlay, PipRequest, pip_backend};
use super::profile::{DrawCounts, FramePhases, FrameTimes, Profile};
use super::regions::drawn_area;
use super::render_thread::{FrameJob, FrameReport, GpuOptions, Mail, Mailbox, RenderThread, ThreadBitmaps, UiFrame};
use super::script::{Command, Script, WindowEvent, parse_command};
use super::title_bar::{ShapedWindowFrame, WindowActions, WindowChrome};
use super::windows::{menu_item, menu_item_sized};
use super::{
    AppConfig, Event, LayerSpec, MenuBarShown, MouseButton, PipChange, PipWindow, Platform, TitleBar, TrayImage,
    WindowAction, WindowSpec,
};
use crate::image_loader::{self, load_image_async, load_image_file, start_image_disk_cache, stop_image_loader};
use crate::system::{app_cache_directory, log, read_file};
use kompoz_coroutines::CoroutineContext;
use kompoz_gpu::Renderer;
use kompoz_gpu::device::{self, Backend, Device, GpuAttempt, GpuBackend, GpuFallback, IRect, Surface};
use kompoz_graphics::{Density, Dp, DpSize, ImageBitmap, IntRect, IntSize, LayoutDirection, Offset, Rect, Size};
use kompoz_lifecycle::LifecycleState;
use kompoz_runtime::clock::Instant;
use kompoz_runtime::timing::{self, Part};
use kompoz_runtime::{
    Content, KompozitionLocalProvider, MutableState, RecompositionStats, kompozable_lambda, mutable_state_of,
};
use kompoz_ui::clipboard::{ClipEntry, ClipMetadata};
use kompoz_ui::context_menu::{PlatformContextMenuRequest, PlatformContextMenuStyle};
use kompoz_ui::draganddrop::DragAndDropTransferData;
use kompoz_ui::draw::Picture;
use kompoz_ui::graphics_context::{GraphicsContext, ShadowLight};
use kompoz_ui::input::{
    Key, KeyEvent, KeyEventType, KeyModifiers, PointerButton, PointerButtons, PointerEventType, PointerType,
};
use kompoz_ui::platform::{
    HapticFeedbackType, ImageRequestSize, ImeOptions, Insets, PlatformCallbacks, PointerIcon, TextEditState,
    TextToolbarActions,
};
use kompoz_ui::strings::{Strings, is_rtl_language};
use kompoz_ui::text_input::EditCommand;
use kompoz_ui::window::{
    ApplicationScope, FrameWindowScope, KompozWindow, LayerKeyboard, LocalWindowBackdrop, LocalWindowFrame,
    LocalWindowFullscreen, WindowBackdrop, WindowBackdropInfo, WindowFrameInfo, WindowFullscreen, WindowHitArea,
    WindowLayer, WindowPlacement, WindowPopup, WindowPosition, WindowProperties, WindowRequest, WindowState,
    window_layout_direction,
};
use kompoz_ui::{DisplayList, KompozHost};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// What the platform's frame loop does after a frame.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Next {
    /// The next frame right away (something animates, recomposes, or a script runs): don't wait for events.
    pub busy: bool,
    /// Else a wake then (a coroutine's delay), on the platform's clock; none: wait for events only.
    pub wake_at: Option<i64>,
    /// The app is done.
    pub quit: bool,
}

/// Frames of a script in virtual time: 60 a second.
const SCRIPT_FRAME_NS: i64 = 16_666_667;

/// (stage 20) How long a script in virtual time holds its next frame for background work at most (real time): ten
/// seconds, a loaded machine's slowest image or media opening many times over.
const BACKGROUND_WAIT_NS: i64 = 10_000_000_000;

/// A popup's first moments (ns), in which its focus lost is the opening click's (the tray icon taking the focus back
/// to the panel) and doesn't close it (300 ms).
const POPUP_OPENING_GRACE: u64 = 300_000_000;

/// What makes the GPU device on a backend for a window's surface: kompoz-gpu's [`device::create`] unless the
/// platform (or a test, wrapping it) gives its own.
pub type DeviceFactory = Box<dyn Fn(Backend, Surface) -> Result<Box<dyn Device>, String>>;

/// The same, made on the render thread (where the window's device lives and draws): a device of the platform's or a
/// test's own whose state can go there.
pub type RenderDeviceFactory = Arc<dyn Fn(Backend, Surface) -> Result<Box<dyn Device>, String> + Send + Sync>;

/// The window's GPU, as the core reaches it: its renderer, device and kept frame are on the render thread (see
/// [`render_thread`](super::render_thread)), by the core's number.
#[derive(Clone)]
struct GpuLink {
    thread: RenderThread,
    id: u64,
    mail: Arc<Mailbox>,
}

/// The window's GPU and what the core keeps of it.
struct Gpu {
    link: GpuLink,
    /// The kept frame's size the render thread has (none: it makes one at the next frame, all of which is drawn).
    kept_size: Option<(i32, i32)>,
    /// The drawable's size, as the platform says it now (asked as each frame is recorded: the render thread's
    /// device presents that frame at that size).
    drawable: Option<Box<dyn Fn() -> (i32, i32) + Send>>,
    timed: bool,
}

/// Each core's number (its window's GPU's on the render thread).
static NEXT_CORE: AtomicU64 = AtomicU64::new(1);

kompoz_runtime::tls::thread_local! {
    /// On the web: a core's renderer draws the app's bitmaps (see `AppCore::draws_bitmaps`).
    static WEB_BITMAPS_TAKEN: Cell<bool> = const { Cell::new(false) };
}

/// The flags of the environment.
#[derive(Clone, Copy, Debug, Default)]
struct Flags {
    trace: bool,
    profile: bool,
    /// `KOMPOZ_FRAME_TIMES`: every frame's phases logged.
    frame_times: bool,
    damage_check: bool,
    keep_check: bool,
    damage_show: bool,
    full_redraw: bool,
    /// `KOMPOZ_RENDER_SYNC`: every frame waited for (drawn on the render thread while the UI thread waits).
    render_sync: bool,
    /// (stage 19 WP-N) `KOMPOZ_RESIZE_LOG`: each resize's first frame logged — how long after the platform told
    /// it, whether it was drawn at the window's size.
    resize_log: bool,
}

/// Whether the app's lifecycle follows the app going to the background and back (phones) rather than its window.
const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

/// (stage 20 U2) The activity's picture-in-picture on desktops: with the kompoz-pip library only.
#[cfg(feature = "picture-in-picture")]
mod pip;
#[cfg(not(feature = "picture-in-picture"))]
#[path = "app_core/no_pip.rs"]
mod pip;

/// The app's lifecycle state on desktops, of its window (CMP's mapping): created
/// while it is minimized or hidden, resumed while it has the focus, started while it is shown without it. (The host
/// dropped: destroyed.)
pub fn lifecycle_state_of(focused: bool, minimized: bool, hidden: bool) -> LifecycleState {
    if minimized || hidden {
        LifecycleState::Created
    } else if focused {
        LifecycleState::Resumed
    } else {
        LifecycleState::Started
    }
}

/// Which of the app's compositions a core runs.
#[derive(Clone)]
enum Kind {
    /// The app's own window (`App::run`): closing it ends the app.
    Main,
    /// The app's composition without a window (`application { }`, Compose Desktop's): its GPU device draws only into
    /// textures (the app's bitmaps, its tray icons).
    Application,
    /// A `Window` of the app's: its request's content in a host of its own.
    Window(Rc<WindowRequest>),
}

/// What of a `Window`'s request and state the platform's window was last given (or reported).
#[derive(Clone, Debug, Default)]
struct Applied {
    title: String,
    size: DpSize,
    minimized: bool,
    placement: WindowPlacement,
    position: WindowPosition,
    front: u64,
    /// The menu bar's version the platform was last given (none: not yet, or to give again).
    menu_bar: Option<u64>,
    properties: Option<WindowProperties>,
    /// (stage 20) The backdrop the platform was last told (as the window opened, or since).
    backdrop: Option<WindowBackdrop>,
}

/// The app core on platform `P`: made with the app's configuration and content (the main window's,
/// [`new`](AppCore::new); the app's composition's without one, [`application`](AppCore::application); a `Window`'s,
/// [`window`](AppCore::window)), then [`start`](AppCore::start)ed; the platform's loop hands it events
/// ([`handle`](AppCore::handle)) and asks it for frames ([`frame`](AppCore::frame)), pacing them by
/// [`frame_due`](AppCore::frame_due); [`quit`](AppCore::quit) as it goes. The app's cores together:
/// [`AppWindows`](super::AppWindows).
pub struct AppCore<P: Platform> {
    platform: P,
    config: AppConfig,
    content: Rc<dyn Content>,
    kind: Kind,
    host: Option<KompozHost>,
    /// (stage 20) The coroutines the app's composition's effects run (`application { }`'s: [`effects_running`]).
    effect_jobs: kompoz_coroutines::EffectJobs,
    gpu: Option<Gpu>,
    /// The core's number (its window's GPU's on the render thread).
    id: u64,
    /// Where its GPU work runs (the app's render thread, or inline): chosen as it starts.
    render: Option<RenderThread>,
    /// The GPU, for the host's callbacks (another as a hidden window is shown again; none while it is hidden).
    gpu_slot: Rc<RefCell<Option<GpuLink>>>,
    /// Offscreen images asked for (`render_image_async`), by their request's number, until they come back.
    images: Rc<RefCell<HashMap<u64, Box<dyn FnOnce(Option<ImageBitmap>)>>>>,
    /// Its renderer draws the app's bitmaps (see `draws_bitmaps`).
    bitmaps_owner: bool,
    window_open: bool,
    /// When the window was opened (ns, the platform's clock): a popup's focus lost right after is the opening click's.
    opened_at: u64,
    /// A `Window`'s: shown (its `visible`); hidden, its host goes on without a GPU device or a platform window.
    shown: bool,
    applied: Applied,
    /// The system's layout direction (its language's, or `KOMPOZ_LAYOUT_DIRECTION`), known from before the window
    /// opens: a `Window`'s content's and its layer's anchor's where no direction is provided around its `Window(…)`
    /// ([`content_direction`](Self::content_direction)).
    layout_direction: LayoutDirection,
    /// A layer window's layer as the platform last placed it (none: not a layer, or not open).
    placed_layer: Option<LayerSpec>,
    /// The window's title (KompozR's title bar shows it).
    title: MutableState<String>,
    /// `exit_application` asked (the app ends after this frame).
    exit: Rc<Cell<bool>>,
    /// The host's handle once started (what `exit_application` wakes the loop with).
    exit_wake: Rc<RefCell<Option<kompoz_ui::HostHandle>>>,
    /// A script's "@Title: command"s, for the windows they name (the app's `AppWindows` hands them on).
    script_out: Vec<(String, String)>,
    /// The app's virtual clock while its script runs: a window's frames are at its times (none: its own clock).
    virtual_clock: Option<i64>,
    /// (stage 20) Since when (the platform's clock) a script in virtual time has held its next frame for the
    /// background work in flight; and whether it gave up waiting (it waits again once that work is all done).
    background_wait: Option<i64>,
    background_wait_over: bool,
    /// A `Window`'s icon given to the platform once.
    icon_told: bool,
    /// Frames so far.
    frames: u64,
    /// The frame recorded; only what changed in it is drawn again into the kept frame.
    display: DisplayList,
    /// A frame composed wasn't drawn (the render thread was behind): the next one is.
    draw_pending: bool,
    /// px per dp, px per window point.
    scale: f32,
    point_to_px: f32,
    /// KompozR's title bar, as the platform says (Metrics::title_bar).
    title_bar: MutableState<Option<TitleBar>>,
    /// Who shows a `Window`'s menu bar, as the platform last said (KompozR draws it where none other does).
    menu_bar_shown: MutableState<MenuBarShown>,
    /// What the title bar asked of the window while the host was busy (its input, its frame), done after.
    window_actions: Rc<RefCell<Vec<(WindowAction, Offset)>>>,
    /// (stage 20) The platform's own context menus the host asked for while it was busy, shown (or closed) after.
    context_menus: Rc<RefCell<ContextMenus>>,
    /// (stage 20) An undecorated window's own frame as KompozR keeps it now (its resizing band, the room for its
    /// shadow, its corners): what the window's frame composes.
    chrome: MutableState<WindowChrome>,
    /// (stage 20) What the parts of the window's own chrome are to the window system (`Modifier.window_resize_handle`,
    /// `Modifier.window_caption_button`), by their nodes, and whether they changed since the platform was told.
    hit_areas: Rc<RefCell<HitAreas>>,
    quit: bool,
    script: Script,
    /// Added to the platform's clock after a script whose virtual time got ahead of it.
    clock_offset: i64,
    flags: Flags,
    profile: Profile,
    /// `KOMPOZ_FRAME_TIMES`' state between frames.
    frame_times: FrameTimes,
    /// The window needs the kept pixels again (exposed, first frame).
    show_frame: bool,
    /// Frames still to draw whole and show after the window was resized.
    resize_frames: i32,
    /// (stage 19 WP-N) When the last resize was told (`KOMPOZ_RESIZE_LOG`), until a frame was drawn for it.
    resized_at: Option<i64>,
    /// (stage 17 V7) The window still in HDR with its HDR content gone: frames until it is back in SDR.
    hdr_lingering: bool,
    /// The window is in HDR; `KOMPOZ_HDR`, read with the metrics.
    hdr_on: bool,
    hdr_option: Option<String>,
    /// The window's display shows a wide gamut (read with the metrics); the window was last drawn for one.
    display_wide: bool,
    drawn_wide: bool,
    secure: SecureWindow,
    /// The window's size, scale, insets, theme or language changed: read once before the next frame or input.
    metrics_changed: bool,
    focused: bool,
    /// The window minimized, hidden (with focused: the app's lifecycle on desktops).
    minimized: bool,
    hidden: bool,
    /// A microphone and a camera looked for (after the first frame shown).
    media_probed: bool,
    /// The display's refresh interval: frames not shown are paced to it.
    frame_period_ns: i64,
    /// The last frame's time, on the display's beat.
    last_frame_time: Option<i64>,
    /// A drag from another app coming in: what it drops, gathered until it is complete.
    dropping: bool,
    drop_files: Vec<String>,
    drop_text: String,
    drop_at: Offset,
    /// The app's own drag was dropped (`Event::DropOwn`): what it carries is the host's.
    drop_own: bool,
    /// What the drag coming in offers, as the platform described it (none: not told).
    drop_offered: Option<Vec<String>>,
    /// What it dropped, as the platform reads it (`Event::DropData`).
    drop_entry: Option<ClipEntry>,
    /// A drag of the app's own the platform has (it left the window): its MIME types (what the window is told it
    /// carries as it comes back over it).
    own_drag: Rc<RefCell<Option<Vec<String>>>>,
    /// `KOMPOZ_DAMAGE_CHECK`'s frames compared and those that differed (counted as the pixels come back).
    damage_frames: Rc<Cell<i32>>,
    damage_wrong: Rc<Cell<i32>>,
    /// Pixels read back still to come (a screenshot's, a damage check's: WebGPU's come a turn or two later).
    reading: Rc<Cell<usize>>,
    /// Screenshots read back, to write (their paths and PNG bytes).
    written: Rc<RefCell<Vec<(String, Option<Vec<u8>>)>>>,
    keep_frames: i32,
    keep_wrong: i32,
    traced: RecompositionStats,
    device_factory: Option<DeviceFactory>,
    render_device_factory: Option<RenderDeviceFactory>,
    /// (stage 16 T1) `KOMPOZ_DEV_CONTROL`: the hot restart tool's requests read (its `quit` ends the app).
    dev_control: bool,
    /// (stage 16 T1) The main window shows what is behind it where nothing is drawn (a preview's PNG).
    transparent_main: bool,
    /// (stage 19) How the platform makes the window picture-in-picture (asked as the core starts).
    pip_support: PipChange,
    /// The activity in picture-in-picture: its window and the parameters it shows.
    pip: Option<PipActive>,
    /// What the activity (its `enter_picture_in_picture_mode`) and the window's controls asked, done between frames.
    pip_requests: Rc<RefCell<Vec<PipRequest>>>,
    /// (stage 19) The window's least size from what its content needs (`SmoothScaling`'s), applied between frames.
    content_min: Rc<RefCell<super::content_min::ContentMin>>,
    /// The controls KompozR draws over the content while in picture-in-picture (none: not in it).
    pip_overlay: MutableState<Option<PipOverlay>>,
    /// The window as a `Reopen` platform opens it next: picture-in-picture's, or back from it.
    pip_reopen: Option<PipReopen>,
    /// The size the platform enters picture-in-picture at by itself, as last told it (`set_picture_in_picture_auto`).
    #[cfg_attr(not(feature = "picture-in-picture"), allow(dead_code))]
    pip_auto: Option<PipWindow>,
    /// Picture-in-picture closed, the window minimized by it: not entered again by itself until the window is back.
    pip_closed: bool,
    /// A window opened again takes the app's bitmaps over (the root's, made anew for picture-in-picture).
    retake_bitmaps: bool,
    /// (stage 19) The GPU plan's attempt the device was started by, and when; the attempts passed over (a device lost
    /// again soon after it was made: the next attempt instead).
    gpu_started: Option<(usize, Instant)>,
    gpu_skipped: usize,
    /// (stage 19) The window's full screen as its content asks for it (`LocalWindowFullscreen`): a `Window`'s over its
    /// state; the main window's over a state of the core's, whose placement it keeps ([`sync_main_placement`]).
    fullscreen: WindowFullscreen,
    /// (stage 20) The window's backdrop as the platform shows it (`LocalWindowBackdrop`), followed between frames; and
    /// whether an opaque window's backdrop, left out, was told in the log.
    backdrop: WindowBackdropInfo,
    backdrop_told: bool,
    /// (stage 20) The window's own frame as it is now (`LocalWindowFrame`), followed between frames.
    frame: WindowFrameInfo,
}

/// (stage 19) The activity in picture-in-picture on a desktop.
#[derive(Clone, Debug)]
#[cfg_attr(not(feature = "picture-in-picture"), allow(dead_code))]
struct PipActive {
    window: PipWindow,
    params: kompoz_lifecycle::PictureInPictureParams,
    /// The window's size before it (dp): what a `Reopen` platform's window opens at again.
    restore: (Dp, Dp),
}

/// (stage 19) How a `Reopen` platform's window opens next.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(not(feature = "picture-in-picture"), allow(dead_code))]
enum PipReopen {
    Into(PipWindow),
    Back { size: (Dp, Dp), minimized: bool },
}

impl<P: Platform> AppCore<P> {
    /// A core for `config`'s app composing `content`, on `platform` (not started).
    pub fn new(platform: P, config: AppConfig, content: Rc<dyn Content>) -> AppCore<P> {
        let mut display = DisplayList::new();
        display.set_allow_moves(true); // (the kept frame moves its pixels)
        display.set_keep_nodes(true); // (nodes that didn't change aren't drawn again)
        let title = mutable_state_of(config.title.clone());
        AppCore {
            platform,
            config,
            content,
            kind: Kind::Main,
            host: None,
            effect_jobs: kompoz_coroutines::EffectJobs::new(),
            gpu: None,
            id: NEXT_CORE.fetch_add(1, Ordering::Relaxed),
            render: None,
            gpu_slot: Rc::default(),
            images: Rc::default(),
            bitmaps_owner: false,
            window_open: false,
            opened_at: 0,
            shown: true,
            applied: Applied::default(),
            layout_direction: LayoutDirection::Ltr,
            placed_layer: None,
            title,
            exit: Rc::new(Cell::new(false)),
            exit_wake: Rc::default(),
            script_out: Vec::new(),
            virtual_clock: None,
            background_wait: None,
            background_wait_over: false,
            icon_told: false,
            frames: 0,
            display,
            draw_pending: false,
            scale: 1.0,
            point_to_px: 1.0,
            title_bar: mutable_state_of(None),
            menu_bar_shown: mutable_state_of(MenuBarShown::Drawn),
            window_actions: Rc::default(),
            context_menus: Rc::default(),
            chrome: mutable_state_of(WindowChrome::default()),
            hit_areas: Rc::default(),
            quit: false,
            script: Script::default(),
            clock_offset: 0,
            flags: Flags::default(),
            profile: Profile::default(),
            dev_control: false,
            transparent_main: false,
            frame_times: FrameTimes::default(),
            show_frame: true,
            resize_frames: 0,
            resized_at: None,
            hdr_lingering: false,
            hdr_on: false,
            hdr_option: None,
            display_wide: false,
            drawn_wide: false,
            secure: SecureWindow::default(),
            metrics_changed: false,
            focused: true,
            minimized: false,
            hidden: false,
            media_probed: false,
            frame_period_ns: 16_666_667,
            last_frame_time: None,
            dropping: false,
            drop_files: Vec::new(),
            drop_text: String::new(),
            drop_at: Offset::Zero,
            drop_own: false,
            drop_offered: None,
            drop_entry: None,
            own_drag: Rc::default(),
            damage_frames: Rc::default(),
            damage_wrong: Rc::default(),
            reading: Rc::default(),
            written: Rc::default(),
            keep_frames: 0,
            keep_wrong: 0,
            traced: RecompositionStats::default(),
            device_factory: None,
            render_device_factory: None,
            pip_support: PipChange::Unsupported,
            pip: None,
            pip_requests: Rc::default(),
            content_min: Rc::default(),
            pip_overlay: mutable_state_of(None),
            pip_reopen: None,
            pip_auto: None,
            pip_closed: false,
            retake_bitmaps: false,
            gpu_started: None,
            gpu_skipped: 0,
            fullscreen: WindowFullscreen::new(WindowState::default(), true),
            backdrop: WindowBackdropInfo::new(),
            backdrop_told: false,
            frame: WindowFrameInfo::new(),
        }
    }

    /// A core for the app's composition without a window of its own (`application { }`, Compose Desktop's): `content`
    /// given the app's scope (its `exit_application` ends the app after the frame it is asked in), on `platform`
    /// (the app's: its tray icons, its notifications); its windows are `Window`s ([`AppWindows`](super::AppWindows)
    /// opens them). Not started.
    pub fn application(platform: P, config: AppConfig, content: Rc<dyn Fn(&ApplicationScope)>) -> AppCore<P> {
        let exit = Rc::new(Cell::new(false));
        let exit_wake: Rc<RefCell<Option<kompoz_ui::HostHandle>>> = Rc::default();
        let scope = {
            let (exit, wake) = (exit.clone(), exit_wake.clone());
            ApplicationScope::new(Rc::new(move || {
                exit.set(true);
                if let Some(h) = wake.borrow().as_ref() {
                    h.wake();
                }
            }))
        };
        let content: Rc<dyn Content> = Rc::new(kompozable_lambda!(move || content(&scope)));
        let mut core = AppCore::new(platform, config, content);
        core.kind = Kind::Application;
        core.fullscreen = WindowFullscreen::default(); // (no window of its own)
        core.exit = exit;
        core.exit_wake = exit_wake;
        core
    }

    /// A core for a `Window` of the app's: its request's content in a host of its own
    /// (the caller's locals provided), on `platform` (the window's), its title and state kept as the request has
    /// them ([`sync_window`](AppCore::sync_window)), the user closing it its `on_close_request`. `app`: the app's
    /// configuration (its title names the caches). Not started.
    pub fn window(platform: P, app: &AppConfig, request: Rc<WindowRequest>) -> AppCore<P> {
        let mut config = app.clone();
        let size = request.state().size();
        if size.is_specified() {
            (config.width, config.height) = (size.width, size.height);
        }
        let content: Rc<dyn Content> = {
            let request = request.clone();
            let scope = FrameWindowScope::new(KompozWindow::new(&request));
            Rc::new(kompozable_lambda!(move || {
                let content = request.content();
                content(&scope);
            }))
        };
        let mut core = AppCore::new(platform, config, content);
        core.title.set(request.title());
        core.applied.title = request.title();
        core.shown = request.visible();
        core.fullscreen = WindowFullscreen::new(request.state(), true);
        core.kind = Kind::Window(request);
        core
    }

    /// Whether this is the app's root core (the main window's, or the app's composition's): what is the process's
    /// (the GPU layer's log, the image caches, the bitmaps' renderer, the state file, deep links, the script) is its
    /// own.
    fn is_root(&self) -> bool {
        !matches!(self.kind, Kind::Window(_))
    }

    /// A `Window`'s request (none: the main window's core, the app's composition's).
    pub fn request(&self) -> Option<&Rc<WindowRequest>> {
        match &self.kind {
            Kind::Window(r) => Some(r),
            _ => None,
        }
    }

    /// Whether it is the app's composition without a window (`application { }`).
    pub fn is_application(&self) -> bool {
        matches!(self.kind, Kind::Application)
    }

    /// (stage 20) Whether a coroutine its composition's effects launched is running (`LaunchedEffect`,
    /// `produce_state`, `remember_coroutine_scope`'s: Compose's active composition), for the app's composition
    /// (`application { }`); never for a window's.
    pub fn effects_running(&self) -> bool {
        self.is_application() && self.effect_jobs.is_active()
    }

    /// The window's title now.
    pub fn title(&self) -> String {
        self.title.peek()
    }

    /// Frames so far.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// What `exit_application` sets (the app ends after the frame it is set in).
    pub fn exit_flag(&self) -> Rc<Cell<bool>> {
        self.exit.clone()
    }

    /// Makes the GPU device with `factory` instead of kompoz-gpu's `device::create` (before `start`).
    pub fn set_device_factory(&mut self, factory: DeviceFactory) {
        self.device_factory = Some(factory);
    }

    /// The device made by `factory` on the render thread, where the window's frames are drawn (`set_device_factory`'s
    /// devices, whose state can't go to a thread, are made and drawn with on the UI thread).
    pub fn set_render_device_factory(&mut self, factory: RenderDeviceFactory) {
        self.render_device_factory = Some(factory);
    }

    pub fn platform(&self) -> &P {
        &self.platform
    }

    pub fn platform_mut(&mut self) -> &mut P {
        &mut self.platform
    }

    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    /// The host (once started).
    pub fn host(&self) -> Option<&KompozHost> {
        self.host.as_ref()
    }

    /// The title bar KompozR is to draw, as the platform last said (read: what reads it composes again when it
    /// changes).
    pub fn title_bar(&self) -> MutableState<Option<TitleBar>> {
        self.title_bar.clone()
    }

    /// What the title bar (or a `WindowDraggableArea`) asks of the window, at `at` (px in the window): to the
    /// platform, in its points.
    pub fn window_action(&mut self, action: WindowAction, at: Offset) {
        // (stage 20) A title bar's double click: what the desktop says it does (nothing, where it says so).
        let action = match action {
            WindowAction::CaptionDoubleClick => match self.platform.caption_double_click() {
                Some(a) => a,
                None => return,
            },
            a => a,
        };
        // (stage 20) Nothing minimized or maximized from the bar where the window has no such button
        // (`Window(minimizable, maximizable)`, the window manager's capabilities): its double click either.
        let (can_minimize, can_maximize) = self.window_buttons();
        match action {
            WindowAction::Minimize if !can_minimize => return,
            WindowAction::ToggleMaximize if !can_maximize => return,
            _ => {}
        }
        let k = 1.0 / self.point_to_px;
        self.platform.window_action(action, at.x * k, at.y * k);
    }

    /// (stage 20) An undecorated window's own frame as it is now: its resizing band while it is resizable and floats
    /// (Compose Desktop's `UndecoratedWindowResizer`), the room the platform keeps around it for its shadow (px), its
    /// corners and shadow (an undecorated transparent window's, while it floats). (stage 21) A layer's too: never
    /// maximized, it always floats; its size is its layer's, no band resizes it.
    fn current_chrome(&self) -> WindowChrome {
        let Kind::Window(request) = &self.kind else { return WindowChrome::default() };
        let p = request.properties();
        if !p.undecorated || p.popup.is_some() || self.pip.is_some() || !self.window_open {
            return WindowChrome::default();
        }
        let layer = p.layer.is_some();
        let floating = layer || self.platform.window_placement().unwrap_or_default() == WindowPlacement::Floating;
        let margin = self.platform.metrics().shadow_margin.map(|v| (v as f32 * self.point_to_px).round() as i32);
        let shaped = p.transparent && floating;
        WindowChrome {
            resizer: p.resizable && p.resize_band && floating && !layer,
            margin,
            corner_radius: if shaped { p.corner_radius } else { Dp(0.0) },
            // (drawn only in the room the platform keeps for it: none on macOS — its own shadow —, nor maximized)
            shadow: p.shadow.filter(|_| shaped && margin != [0; 4]),
        }
    }

    /// (stage 20) The window's own chrome as it is now ([`current_chrome`](Self::current_chrome)), for the frame to
    /// compose with: before each frame's composition — a window's first frame is drawn with its corners and shadow,
    /// a frame after the window manager maximized it without them — and after what the bar asked was done.
    fn update_chrome(&self) {
        let chrome = self.current_chrome();
        if self.chrome.peek() != chrome {
            self.chrome.set(chrome);
        }
    }

    /// What the title bar asked while the host was busy, done in order (the platform is the core's, so the bar's
    /// requests wait for the host to be done).
    fn do_window_actions(&mut self) {
        // (A `Window`'s content's moves first: `WindowDraggableArea`'s.)
        if let Kind::Window(request) = &self.kind {
            let moves = request.take_moves();
            self.window_actions.borrow_mut().extend(moves.into_iter().map(|at| (WindowAction::Move, at)));
        }
        let asked = std::mem::take(&mut *self.window_actions.borrow_mut());
        for (action, at) in asked {
            self.window_action(action, at);
        }
        // (stage 20) The platform's own context menus asked for, shown or closed.
        let asked = self.context_menus.borrow_mut().take_asked();
        if !asked.is_empty() {
            let (k, icon_size) = (1.0 / self.point_to_px, self.platform.context_menu_icon_size());
            for ask in asked {
                match ask {
                    ContextMenuAsk::Show { id, anchor, style, dark, items } => {
                        let items: Vec<super::TrayMenuItem> =
                            items.iter().map(|i| menu_item_sized(i, icon_size)).collect();
                        let anchor = Rect::new(anchor.left * k, anchor.top * k, anchor.right * k, anchor.bottom * k);
                        self.platform.show_context_menu(id, anchor, style, dark, &items);
                    }
                    ContextMenuAsk::Dismiss(id) => self.platform.dismiss_context_menu(id),
                }
            }
        }
        // (stage 20) The window's own chrome as it is now, and what its parts are to the window system.
        self.update_chrome();
        let told = {
            let mut h = self.hit_areas.borrow_mut();
            std::mem::take(&mut h.changed).then(|| h.areas.values().copied().collect::<Vec<_>>())
        };
        if let Some(areas) = told {
            self.platform.set_window_hit_areas(&areas);
        }
        // (stage 19) Picture-in-picture's requests, then its parameters followed while in it.
        let requests = std::mem::take(&mut *self.pip_requests.borrow_mut());
        for r in requests {
            self.pip_request(r);
        }
        if self.pip.is_some() {
            self.follow_pip_params();
        }
        self.tell_pip_auto();
        self.apply_content_min();
    }

    /// (stage 19) The window's least size, as its content needs it now (`SmoothScaling`'s), given to the platform
    /// when it changed: in its points, kept under nine tenths of the screen. Not while the window is the activity's
    /// picture-in-picture (its own small size), nor for the app's composition of windows.
    fn apply_content_min(&mut self) {
        if !self.window_open || self.pip.is_some() || self.is_application() {
            return;
        }
        let point_to_px = self.point_to_px;
        let screen = self.platform.screen_size();
        let change = self.content_min.borrow_mut().take_change(point_to_px, screen);
        if let Some(size) = change {
            // (`KOMPOZ_LEAST_WINDOW_LOG=1`: each least size told, in points — what a test opening a real window reads
            // to ask for one the platform allows)
            if std::env::var_os("KOMPOZ_LEAST_WINDOW_LOG").is_some_and(|v| v == "1") {
                match size {
                    Some((w, h)) => eprintln!("kompoz: least window: {w}x{h}"),
                    None => eprintln!("kompoz: least window: none"),
                }
            }
            self.platform.set_min_size(size);
            // (a floating window under its new least size grows to it: the size the user can't drag it under)
            if let Some((w, h)) = size
                && self.platform.grows_to_min_size()
                && self.platform.window_placement() == Some(WindowPlacement::Floating)
            {
                let (pw, ph) = self.platform.pixel_size();
                let scale = if point_to_px > 0.0 { point_to_px } else { 1.0 };
                let (cw, ch) = ((pw as f32 / scale).round() as i32, (ph as f32 / scale).round() as i32);
                if cw < w || ch < h {
                    self.platform.set_window_size(cw.max(w), ch.max(h));
                }
            }
        }
    }

    // ---- (stage 19) Picture-in-picture on desktops (see `pip`; stage 20 U2: its machinery in `app_core::pip`, built
    // with the kompoz-pip library — kompoz-platform's `picture-in-picture` feature —, none without it) ----

    /// Whether the activity is in picture-in-picture (the core's, on a desktop).
    pub fn in_picture_in_picture(&self) -> bool {
        self.pip.is_some()
    }

    fn logf(&self, message: &str) {
        self.platform.log(message);
    }

    fn flag(&self, name: &str) -> bool {
        self.platform.option(name).is_some()
    }

    fn now(&self) -> u64 {
        self.platform.now().max(0) as u64
    }

    /// Frame and input times are on one clock: a script's virtual one while it runs, the platform's after.
    fn clock(&self) -> i64 {
        self.platform.now() + self.clock_offset
    }

    /// An input event's time on the frames' clock: a window following the app's script in virtual time has its
    /// input at that time too (on the platform's clock, ahead of the virtual one, the composition's clock would jump
    /// there with the event and its delays would wait for frames that never come so far).
    fn event_time(&self, timestamp: i64) -> i64 {
        if let Some(t) = self.virtual_clock {
            t
        } else if self.script.running() && !self.script.realtime {
            self.script.clock
        } else {
            (if timestamp < 0 { self.platform.now() } else { timestamp }) + self.clock_offset
        }
    }

    /// A position in the window's points, in px.
    fn to_px(&self, x: f32, y: f32) -> Offset {
        Offset::new(x * self.point_to_px, y * self.point_to_px)
    }

    /// What a drag coming over the window may carry, as the targets are told: the app's own drag's MIME types (one
    /// the platform has, coming back), else what drops from other apps are taken as (which isn't told until the
    /// drop).
    fn drop_types(&self) -> Vec<String> {
        if let Some(own) = self.own_drag.borrow().clone() {
            return own;
        }
        self.drop_offered.clone().unwrap_or_else(|| vec!["text/uri-list".into(), "text/plain".into()])
    }

    // ---- Starting ----

    /// The app's window opened and the GPU renderer started on the first backend that does, the host made and
    /// given its callbacks; false if the app can't run (logged, and shown when not scripted).
    pub fn start(&mut self) -> bool {
        if self.is_root() {
            device::set_logger(Some(log));
            start_image_disk_cache(&self.config.title, self.config.image_disk_cache_bytes);
            // Which GPU draws, for all the app's windows (its gpu_priority; KOMPOZ_GPU_PRIORITY instead).
            let mut priority = self.config.gpu_priority;
            if let Some(asked) = self.platform.option("KOMPOZ_GPU_PRIORITY") {
                match asked.trim() {
                    "auto" => priority = device::GpuPriority::Auto,
                    "integrated" => priority = device::GpuPriority::Integrated,
                    "discrete" => priority = device::GpuPriority::Discrete,
                    other => self.logf(&format!(
                        "kompoz: KOMPOZ_GPU_PRIORITY={other}: not auto, integrated or discrete: the app's own"
                    )),
                }
            }
            device::set_gpu_priority(priority);
        }
        self.flags = Flags {
            trace: self.flag("KOMPOZ_TRACE"),
            profile: self.flag("KOMPOZ_PROFILE"),
            frame_times: self.flag("KOMPOZ_FRAME_TIMES"),
            damage_check: self.flag("KOMPOZ_DAMAGE_CHECK"),
            keep_check: self.flag("KOMPOZ_KEEP_CHECK"),
            damage_show: self.flag("KOMPOZ_DAMAGE_SHOW"),
            full_redraw: self.flag("KOMPOZ_FULL_REDRAW"),
            render_sync: self.platform.option("KOMPOZ_RENDER_SYNC").is_some_and(|v| v == "1"),
            resize_log: self.flag("KOMPOZ_RESIZE_LOG"),
        };
        if self.is_root() {
            // (stage 20) The parts' timers (fonts, shaping, glyphs, hinter, paths, pipelines …) with the frames' times.
            timing::set_enabled(self.timing());
            // The system's fonts scanned while the window opens and the GPU device is made, not in the first frame's
            // composition.
            kompoz_text::font::scan_system_fonts_ahead();
        }
        // Where the GPU work runs: the app's render thread (`KOMPOZ_RENDER_THREAD=0`: the UI thread, as it was), or
        // the calling thread where a device of the app's own is given (a test's: its state can't go to a thread).
        if self.render.is_none() {
            self.render = Some(if self.device_factory.is_some() {
                RenderThread::inline()
            } else {
                RenderThread::for_app(self.platform.option("KOMPOZ_RENDER_THREAD").is_none_or(|v| v != "0"))
            });
        }
        // (The platform's scale before the window opens: a `Window`'s place is worked out in dp from it.)
        // (And its content's layout direction: a layer's anchor is resolved by it as the window opens.)
        if matches!(self.kind, Kind::Window(_)) {
            let m = self.platform.metrics();
            (self.scale, self.point_to_px) = (if m.scale > 0.0 { m.scale } else { 1.0 }, m.point_to_px.max(1e-3));
            self.layout_direction = self.layout_direction_for(&m.language);
        }
        let scripted = self.flag("KOMPOZ_SCRIPT"); // (an error is logged, not shown in a box to close)
        if !self.start_planned_gpu() {
            let (_, asked) = self.gpu_plan();
            self.logf(&format!("kompoz: no GPU renderer started ({asked})"));
            if !scripted {
                let error = "No graphics device could be started (Vulkan, Direct3D 11, Metal or WebGPU).";
                self.platform.show_error(error);
            }
            return false;
        }
        if self.draws_bitmaps() {
            self.own_bitmaps();
        }
        // (stage 20) The app's icon painted for the system services as it is given (the app's own, its windows' and
        // tray icons' as they are composed), from before its composition: super::app_icon.
        if self.is_root() {
            super::app_icon::follow();
        }
        if self.is_root() && self.flag("KOMPOZ_INFO") {
            for line in self.info_block() {
                self.logf(&format!("kompoz: info: {line}"));
            }
        }
        // (stage 20 U2: none without kompoz-pip — its machinery isn't built —, nor where the library hasn't started)
        self.pip_support = if self.is_application() || !cfg!(feature = "picture-in-picture") || pip_backend().is_none()
        {
            PipChange::Unsupported
        } else {
            self.platform.picture_in_picture_support()
        };
        // The app's content in the window's frame: below KompozR's title bar while the platform reports one, what
        // the bar asks of the window queued for the core to do once the host is done. (The app's composition
        // without a window: as it is.)
        let content = self.content.clone();
        let (title_bar, title) = (self.title_bar.clone(), self.title.clone());
        let queue = self.window_actions.clone();
        let act: WindowActions = Rc::new(move |action, at| queue.borrow_mut().push((action, at)));
        // (A `Window`'s menu bar between the title bar and the content while KompozR draws it.)
        let menu_bar = match &self.kind {
            Kind::Window(request) => {
                Some(MenuBarFrame { request: Rc::downgrade(request), shown: self.menu_bar_shown.clone() })
            }
            _ => None,
        };
        // (stage 19) In picture-in-picture: no bars, its controls over the content (what they ask done between
        // frames).
        let (pip_overlay, pip_queue) = (self.pip_overlay.clone(), self.pip_requests.clone());
        let pip_act: Rc<dyn Fn(PipRequest)> = Rc::new(move |r| pip_queue.borrow_mut().push(r));
        // (stage 19) The window's full screen, the content's to ask for (no title bar of KompozR's while in it).
        let fullscreen = self.fullscreen.clone();
        let window_chrome = self.chrome.clone();
        // (stage 20) The window's backdrop as the platform shows it, for the content to follow.
        let backdrop = self.backdrop.clone();
        // (stage 20) The window's own frame, for its title bar and the content (as it is before the first frame).
        self.update_frame();
        let frame = self.frame.clone();
        let framed = kompozable_lambda!(move || {
            let pip = pip_overlay.get().map(|o| (o, pip_act.clone()));
            let bar = title_bar.get().filter(|_| !fullscreen.is_fullscreen());
            let chrome = window_chrome.get();
            let (title, act, menu_bar, content) = (title.get(), act.clone(), menu_bar.clone(), content.clone());
            let locals = [
                LocalWindowFullscreen.provides(fullscreen.clone()),
                LocalWindowBackdrop.provides(backdrop.clone()),
                LocalWindowFrame.provides(frame.clone()),
            ];
            KompozitionLocalProvider(&locals, move || {
                let (bar, title, act, menu_bar) = (bar.clone(), title.clone(), act.clone(), menu_bar.clone());
                ShapedWindowFrame(chrome.clone(), bar, title, act, menu_bar, pip.clone(), content.clone());
            });
        });
        // (The system's word on animations' durations, where it has one: the effects' coroutine context's.)
        let effects = self.platform.motion_duration_scale().map(CoroutineContext::from).unwrap_or_default();
        let host = match &self.kind {
            Kind::Main => KompozHost::with_effect_coroutine_context(framed, effects),
            Kind::Application => {
                // (stage 20) Its effects' coroutines followed: running, they keep the app going with no window open
                // (Compose Desktop's `application`: `AppWindows::quitting`).
                let effects = effects.plus_element(self.effect_jobs.clone());
                let content = self.content.clone();
                KompozHost::with_effect_coroutine_context(kompozable_lambda!(move || content.compose()), effects)
            }
            Kind::Window(request) => {
                let host = KompozHost::new_window_with_effect_coroutine_context(framed, request.locals(), effects);
                // The window's keys: an open menu of the drawn menu bar's first (it has the keyboard), then the
                // window's own handlers around its focused path, then the menu bar's shortcuts and mnemonics
                // (where the platform's own menu doesn't run the shortcuts).
                let shown = self.menu_bar_shown.clone();
                host.set_window_key_handlers(Some(WindowRequest::key_handlers(request, move || {
                    shown.peek() != MenuBarShown::Native
                })));
                host
            }
        };
        let callbacks = AppCallbacks {
            platform: self.platform.attach(&host),
            reading: self.reading.clone(),
            gpu: self.gpu_slot.clone(),
            images: self.images.clone(),
            own_drag: self.own_drag.clone(),
            pip: (self.pip_support != PipChange::Unsupported).then(|| self.pip_requests.clone()),
            content_min: self.content_min.clone(),
            window_actions: self.window_actions.clone(),
            hit_areas: self.hit_areas.clone(),
            context_menus: self.context_menus.clone(),
        };
        {
            let mut menus = self.context_menus.borrow_mut();
            menus.menu = self.platform.shows_context_menus(PlatformContextMenuStyle::Menu);
            menus.toolbar = self.platform.shows_context_menus(PlatformContextMenuStyle::FloatingToolbar);
        }
        host.set_callbacks(Rc::new(callbacks));
        host.set_keep_check(self.flags.keep_check);
        // (A phone's frames stop while the app is stopped, as Android's do — what the app does as it goes, a player
        // paused, still runs at once: see `run_stopped`; a desktop's window composes while minimized, not drawn.)
        host.set_frames_pause_when_stopped(PHONE);
        *self.exit_wake.borrow_mut() = Some(host.handle());
        if let Some(gpu) = &self.gpu {
            gpu.link.mail.set_waker(host.handle()); // (the render thread's mail wakes the loop through the host)
        }
        if self.is_root() {
            // Deep links: an address given on the command line.
            for arg in self.config.args.iter().skip(1) {
                if arg.contains("://") {
                    host.open_deep_link(arg);
                }
            }
            if let Some(path) = self.platform.option("KOMPOZ_STATE_FILE").filter(|p| !p.is_empty())
                && let Some(state) = read_file(&path)
            {
                host.restore_state(&state);
            }
            // (stage 16 T1) Hot restart's requests (`cargo xtask dev`).
            if let Some(control) = self.platform.option("KOMPOZ_DEV_CONTROL").filter(|c| !c.is_empty()) {
                super::dev::start_control(Some(control), host.handle());
                self.dev_control = true;
            }
            // (stage 19) The app's later launches wake it (a single instance's; Android's new intents).
            kompoz_ui::single_instance::set_second_instance_root(host.handle());
        }
        self.platform.started(&host);
        self.host = Some(host);
        if self.is_root() {
            self.script = Script::parse(&self.platform.option("KOMPOZ_SCRIPT").unwrap_or_default());
        }
        if matches!(self.kind, Kind::Main) {
            // (the main window's placement as the platform opened it: what its content's full screen starts from)
            let placed = self.platform.window_placement().unwrap_or_default();
            self.applied.placement = placed;
            self.fullscreen.window_state().set_placement(placed);
        }
        if let Kind::Window(request) = &self.kind {
            let state = request.state();
            let (placement, minimized, position, size) = state.peek();
            self.applied = Applied {
                title: request.title(),
                size,
                minimized,
                placement,
                position,
                front: state.to_front_requests(),
                menu_bar: None,
                properties: Some(request.properties()),
                backdrop: self.applied.backdrop, // (as the window opened with it)
            };
        }
        self.update_metrics();
        self.log_parts("start-parts");
        true
    }

    /// (stage 20) `KOMPOZ_INFO=1`'s block, written once as the app's first window's GPU started: what this machine
    /// gave the app — KompozR's version and the system, the GPU (backend and adapter, and what chose them), the
    /// window system, the libraries registered (each with its own line where it says one: the media library's
    /// engine), the dynamic libraries loaded by then. The same lines a bug report wants.
    fn info_block(&self) -> Vec<String> {
        use kompoz_platform_sys::library::{self, PlatformKind};
        let mut lines = vec![format!(
            "KompozR {} on {} {} ({}), app \"{}\"",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            if cfg!(debug_assertions) { "debug build" } else { "release build" },
            self.config.title
        )];
        let (_, chosen_by) = self.gpu_plan();
        lines.push(match super::active_gpu() {
            Some((api, device)) => format!("GPU: {} on {device} ({chosen_by})", api.name()),
            None => format!("GPU: none started ({chosen_by})"),
        });
        let env = |name: &str| kompoz_runtime::environment::var(name).filter(|v| !v.is_empty());
        let desktop = env("XDG_CURRENT_DESKTOP").or_else(|| env("XDG_SESSION_DESKTOP"));
        let desktop = desktop.map(|d| format!(", desktop {d}")).unwrap_or_default();
        lines.push(match library::started_platform() {
            Some(PlatformKind::Wayland) => {
                format!("window system: Wayland ({}{desktop})", env("WAYLAND_DISPLAY").unwrap_or("wayland-0".into()))
            }
            Some(PlatformKind::X11) => {
                let session = env("XDG_SESSION_TYPE").map(|t| format!(", session {t}")).unwrap_or_default();
                format!("window system: X11 ({}{session}{desktop})", env("DISPLAY").unwrap_or_default())
            }
            Some(PlatformKind::Windows) => "window system: Win32 (DWM composited)".to_string(),
            Some(PlatformKind::MacOs) => "window system: AppKit (the window server)".to_string(),
            Some(PlatformKind::Android) => "window system: Android (SurfaceFlinger)".to_string(),
            Some(PlatformKind::Web) => "window system: the browser's canvas".to_string(),
            Some(PlatformKind::Headless) => "window system: none (headless)".to_string(),
            Some(other) => format!("window system: {other:?}"),
            None => "window system: (no platform started)".to_string(),
        });
        let registered = library::libraries();
        let names: Vec<&str> = registered.iter().map(|l| l.name()).collect();
        if !names.contains(&"kompoz-media") {
            lines.push("media engine: none (the kompoz-media library isn't added)".to_string());
        }
        lines.extend(registered.iter().filter_map(|l| l.info()));
        lines.push(format!(
            "libraries ({}): {}",
            names.len(),
            if names.is_empty() { "-".into() } else { names.join(", ") }
        ));
        let loaded = kompoz_platform_sys::loaded::loaded_libraries();
        lines.push(format!("dynamic libraries loaded ({}): {}", loaded.len(), loaded.join(", ")));
        lines
    }

    /// (stage 20) What the parts' timers measured since they were last read (`KOMPOZ_PROFILE`,
    /// `KOMPOZ_FRAME_TIMES`), on a line of its own after `what`: `kompoz: frame-parts font-scan 12.30 (1) …`.
    fn log_parts(&self, what: &str) {
        if self.timing() {
            let parts = timing::take();
            if !parts.is_empty() {
                self.logf(&format!("kompoz: {what} {}", timing::describe(&parts)));
            }
        }
    }

    /// The window's popup (a `Window`'s `popup`: a tray icon's panel), none for a window of its own.
    fn popup(&self) -> Option<WindowPopup> {
        match &self.kind {
            Kind::Window(r) => r.properties().popup,
            _ => None,
        }
    }

    /// The window's layer (a `Window`'s `layer`: a panel of the desktop), none for a window of its own.
    fn layer(&self) -> Option<WindowLayer> {
        match &self.kind {
            Kind::Window(r) => r.properties().layer,
            _ => None,
        }
    }

    /// Whether an Escape the content leaves unused closes the window (its `on_close_request`): a popup's, and a
    /// layer's that asked for it (`close_on_escape`: a launcher's, not a panel's) where it takes the keyboard (a layer
    /// that doesn't — `LayerKeyboard::None`, or a window that isn't `focusable` — never has it). Its focus lost closes
    /// only a popup.
    fn closes_on_escape(&self) -> bool {
        let Kind::Window(r) = &self.kind else { return false };
        let p = r.properties();
        p.popup.is_some()
            || p.layer.is_some_and(|l| l.close_on_escape && l.keyboard != LayerKeyboard::None && p.focusable)
    }

    /// A window's `layer` as the platform is given it: its anchor resolved by its content's layout direction; its
    /// keyboard `None` where the window isn't `focusable`, whatever the layer asks (one rule for every platform:
    /// `focusable = false` wins).
    fn layer_spec(&self, layer: Option<WindowLayer>, focusable: bool) -> Option<LayerSpec> {
        layer.map(|l| {
            let mut layer = LayerSpec::resolved(&l, self.content_direction());
            if !focusable {
                layer.keyboard = LayerKeyboard::None;
            }
            layer
        })
    }

    /// A popup's focus lost or an Escape unused: as the user closing it, its `Window`'s `on_close_request`.
    fn popup_close_requested(&self) {
        if let Kind::Window(r) = &self.kind {
            r.clone().close_requested();
        }
    }

    /// The window as it opens: the main one's from the app's configuration, a `Window`'s from its request and state
    /// (an aligned position worked out in the screen the platform tells).
    fn window_spec(&self) -> WindowSpec {
        let mut spec = WindowSpec::main(&self.config.title, self.config.width, self.config.height);
        if let Kind::Window(request) = &self.kind {
            let p = request.properties();
            let (placement, minimized, position, size) = request.state().peek();
            spec.id = request.id();
            spec.backdrop = effective_backdrop(&p);
            spec.title = p.title;
            if size.is_specified() {
                (spec.width, spec.height) = (size.width, size.height);
            }
            spec.placement = placement;
            spec.minimized = minimized;
            spec.undecorated = p.undecorated;
            spec.transparent = p.transparent;
            spec.resizable = p.resizable;
            spec.layer = self.layer_spec(p.layer, p.focusable);
            // (stage 20) An undecorated transparent window's shape (KompozR's own); (stage 21) a layer's too.
            if p.undecorated && p.transparent && p.popup.is_none() {
                spec.corner_radius = p.corner_radius;
                spec.shadow = p.shadow;
            }
            spec.resize_band = p.resize_band;
            spec.focusable = p.focusable;
            spec.always_on_top = p.always_on_top;
            spec.popup = p.popup;
            spec.minimizable = p.minimizable;
            spec.maximizable = p.maximizable;
            spec.foreign_parent = p.foreign_parent;
            spec.position = self.position_on_screen(&position, spec.width, spec.height);
        } else {
            spec.transparent = self.transparent_main;
        }
        // (stage 16 T1) Where the window was before a hot restart (`KOMPOZ_WINDOW_FILE`, by its title).
        // (a popup's or a layer's place is the compositor's, or its anchor's)
        if spec.popup.is_none()
            && spec.layer.is_none()
            && let Some(path) = self.platform.option("KOMPOZ_WINDOW_FILE").filter(|p| !p.is_empty())
            && let Some(g) = super::dev::read_geometry(&path, &spec.title)
        {
            (spec.width, spec.height) = (Dp(g.size.0), Dp(g.size.1));
            spec.position = g.position.map(|(x, y)| (Dp(x), Dp(y))).or(spec.position);
            spec.placement = g.placement;
        }
        // (stage 19) Opened again as picture-in-picture, or back from it.
        let k = self.point_to_px / self.scale; // (dp per point)
        match self.pip_reopen {
            Some(PipReopen::Into(pip)) => {
                spec.picture_in_picture = Some(pip);
                (spec.width, spec.height) = (Dp(pip.width as f32 * k), Dp(pip.height as f32 * k));
                spec.position = pip.position.map(|(x, y)| (Dp(x as f32 * k), Dp(y as f32 * k)));
                (spec.placement, spec.minimized, spec.undecorated, spec.always_on_top) =
                    (WindowPlacement::Floating, false, true, true);
            }
            Some(PipReopen::Back { size, minimized }) => {
                (spec.width, spec.height) = size;
                spec.minimized = minimized;
            }
            None => {}
        }
        spec
    }

    /// (stage 16 T1) The main window drawn over nothing where the app draws nothing (a preview's PNG with its
    /// transparent pixels), as a `Window(transparent = true)` is. Before it starts.
    pub fn set_transparent(&mut self, transparent: bool) {
        self.transparent_main = transparent;
    }

    /// (stage 16 T1) The window's place, size and placement kept in `KOMPOZ_WINDOW_FILE` by its title (hot restart:
    /// the next build's window opens there). Where the platform places windows itself (Wayland), no position.
    pub fn save_window_geometry(&self) {
        let Some(path) = self.platform.option("KOMPOZ_WINDOW_FILE").filter(|p| !p.is_empty()) else { return };
        if !self.window_open || self.is_application() || self.popup().is_some() || self.layer().is_some() {
            return;
        }
        let m = self.platform.metrics();
        let k = self.point_to_px / self.scale; // (dp per point)
        let [l, t, r, b] = m.shadow_margin;
        let size = ((m.point_width - l - r) as f32 * k, (m.point_height - t - b) as f32 * k);
        if size.0 <= 0.0 || size.1 <= 0.0 {
            return;
        }
        let position = self.platform.window_position().map(|(x, y)| (x as f32 * k, y as f32 * k));
        let placement = self.platform.window_placement().unwrap_or_default();
        let geometry = super::dev::Geometry { position, size, placement };
        if super::dev::write_geometry(&path, &self.title.peek(), geometry).is_err() {
            self.logf(&format!("kompoz: can't write the window file {path}"));
        }
    }

    /// Where `position` puts a window of `width` by `height` dp: dp from the screen's top left (none: the platform's
    /// place, or an aligned one where the screen's size isn't told). An aligned one in the part of the screen windows
    /// go in ([`Platform::screen_area`]), as Compose Desktop's `Window.align`.
    fn position_on_screen(&self, position: &WindowPosition, width: Dp, height: Dp) -> Option<(Dp, Dp)> {
        match position {
            WindowPosition::PlatformDefault => None,
            &WindowPosition::Absolute { x, y } => Some((x, y)),
            WindowPosition::Aligned(alignment) => {
                let (ax, ay, aw, ah) = self.platform.screen_area()?;
                let k = self.point_to_px / self.scale; // (dp per point)
                let screen = IntSize::new((aw as f32 * k) as i32, (ah as f32 * k) as i32);
                let size = IntSize::new(width.0 as i32, height.0 as i32);
                let at = alignment.align(size, screen, LayoutDirection::Ltr);
                Some((Dp((ax as f32 * k).round() + at.x as f32), Dp((ay as f32 * k).round() + at.y as f32)))
            }
        }
    }

    /// (stage 19) The devices tried, in turn, and what asked for them: `KOMPOZ_GPU` (a backend's name — vulkan,
    /// d3d11, metal, webgpu, (stage 20) gles — or software: that one only, the app's failure if it doesn't start; auto: the
    /// platform's order), else the backend the package was built for (`cargo xtask windows-dist --gpu-backend`),
    /// else the app's [`AppConfig::gpu_backend`], with its [`AppConfig::gpu_fallback`].
    pub(crate) fn gpu_plan(&self) -> (Vec<GpuAttempt>, String) {
        let auto = self.platform.backends();
        let env = self.platform.option("KOMPOZ_GPU").unwrap_or_default();
        let env = env.split_whitespace().next().unwrap_or("").to_string();
        if !env.is_empty() {
            match Backend::from_name(&env) {
                // (A backend by name, the only one tried: its own failure if it can't start.)
                Some(backend) if device::has_backend(backend) => {
                    return (vec![GpuAttempt::on(backend, false)], format!("KOMPOZ_GPU={env}"));
                }
                // (One this platform hasn't is never tried.)
                Some(backend) => self.logf(&format!(
                    "kompoz: KOMPOZ_GPU={env}: this platform has no {}: the app's choice",
                    backend.display_name()
                )),
                None => {}
            }
            match GpuBackend::from_name(&env) {
                Some(choice) => {
                    return (device::gpu_plan(choice, GpuFallback::Fail, &auto), format!("KOMPOZ_GPU={env}"));
                }
                None => self.logf(&format!(
                    "kompoz: KOMPOZ_GPU={env}: not vulkan, d3d11, metal, webgpu, gles, software or auto: the app's choice"
                )),
            }
        }
        let packaged = option_env!("KOMPOZ_PACKAGED_GPU_BACKEND").and_then(GpuBackend::from_name);
        let (choice, by) = match packaged {
            Some(choice) if choice != GpuBackend::Auto => (choice, "the package's"),
            _ => (self.config.gpu_backend, "the app's"),
        };
        let fallback = self.config.gpu_fallback;
        if let Some(why) = device::not_here(choice, &auto) {
            let then = if fallback == GpuFallback::Fail { "no GPU (fallback Fail)" } else { "the automatic order" };
            self.logf(&format!("kompoz: GPU: {by} gpu_backend {}: {why}: {then}", choice.name()));
        }
        let plan = device::gpu_plan(choice, fallback, &auto);
        (plan, format!("{by} gpu_backend {}, fallback {fallback:?}", choice.name()))
    }

    /// The renderer started on the first of [`gpu_plan`](Self::gpu_plan)'s devices that starts (each tried on a
    /// window of its own); false if none does.
    fn start_planned_gpu(&mut self) -> bool {
        let (plan, _) = self.gpu_plan();
        let mut before: Option<GpuAttempt> = None;
        for (index, attempt) in plan.into_iter().enumerate().skip(self.gpu_skipped) {
            if let Some(b) = before {
                self.logf(&format!("kompoz: GPU: {} didn't start: {} next", b.describe(), attempt.describe()));
            }
            device::set_software(attempt.software);
            if self.start_gpu(attempt) {
                self.gpu_started = Some((index, Instant::now()));
                return true;
            }
            before = Some(attempt);
        }
        device::set_software(false);
        false
    }

    /// Whether its renderer draws the app's bitmaps: the root's, which lives as long as the app — but on the web,
    /// where a bitmap can't be read back from one WebGPU device for another's frame in time (reading back waits for
    /// the page), an app of windows' root, drawing nothing, leaves them to its first window that draws (the
    /// canvas's).
    fn draws_bitmaps(&self) -> bool {
        if cfg!(all(target_family = "wasm", target_os = "unknown")) {
            match &self.kind {
                Kind::Application => false,
                Kind::Window(_) => !WEB_BITMAPS_TAKEN.with(|t| t.get()),
                Kind::Main => true,
            }
        } else {
            self.is_root()
        }
    }

    /// The renderer's device for `attempt` (its backend; (stage 20) a GPU's only where it says so), in a window the
    /// platform opens for it; false (and the window closed again) if it can't be made.
    fn start_gpu(&mut self, attempt: GpuAttempt) -> bool {
        let backend = attempt.backend;
        // (The app's composition without a window: a device that draws only into textures.)
        let spec = self.window_spec();
        let mut surface = if self.is_application() {
            Surface::default()
        } else {
            match timing::time(Part::Window, || self.platform.open_window(&spec, backend)) {
                Ok(surface) => surface,
                Err(why) => {
                    self.logf(&format!("kompoz: no window for {}: {why}", backend.name()));
                    return false;
                }
            }
        };
        // A transparent window's: presented with its alpha, its frames drawn over nothing (where the app draws
        // nothing, what is behind the window shows).
        surface.transparent = spec.transparent && !self.is_application();
        surface.gpu_only = attempt.gpu_only;
        self.applied.backdrop = Some(spec.backdrop); // (stage 20: the window opened with it)
        self.placed_layer = spec.layer.filter(|_| !self.is_application());
        self.window_open = !self.is_application();
        (self.secure.told, self.secure.until) = (false, None); // (a new window)
        self.content_min.borrow_mut().reapply(); // (its least size given again: a new platform window knows none)
        self.opened_at = self.now();
        // The compiled pipelines beside the downloaded images, a file for each backend and build of the shaders;
        // another's goes (a driver keeps what it was given: an older build's pipelines would stay in it, read at
        // every start, the file growing with each update).
        if let Some(dir) = app_cache_directory(&self.config.title) {
            let prefix = format!("pipelines-{}", backend.name());
            let name = format!("{prefix}-{:016x}", Renderer::shaders_version());
            if let Ok(entries) = std::fs::read_dir(&dir) {
                for entry in entries.flatten() {
                    let other = entry.file_name().to_string_lossy().into_owned();
                    if other == prefix || (other.starts_with(&format!("{prefix}-")) && !other.starts_with(&name)) {
                        let _ = std::fs::remove_file(entry.path());
                    }
                }
            }
            surface.pipeline_cache = Some(dir.join(name));
        }
        // The pipelines made in earlier runs, made again ahead of the frames that need them: the app's window's, or
        // (stage 20) in an app of windows (`application { Window { … } }`, as the showcase is) each window's — each
        // has a device of its own —, not its root's, which draws nothing (before, the windows warmed nothing and
        // listed nothing: the showcase's first frame made its 15 pipelines in the frame, ~440 ms cold on an Intel
        // laptop's GPU). The windows share the list (each key once in it: a read list's repeats are dropped).
        let warm_list = app_cache_directory(&self.config.title)
            .filter(|_| !self.is_application())
            .map(|dir| dir.join(format!("pipelines-{}.list", backend.name())));
        let options = GpuOptions {
            transparent: spec.transparent,
            profile: self.flags.profile,
            warm_list,
            // (As the core starts — no host yet —; a window shown again doesn't take the app's bitmaps over.)
            draws_bitmaps: self.draws_bitmaps() && (self.host.is_none() || self.retake_bitmaps),
        };
        // (The drawable's size stays here, asked as each frame is recorded; the device, made where the frames are
        // drawn, is given that.)
        let drawable = surface.drawable_size.take();
        let size = drawable.as_ref().map_or((0, 0), |d| d());
        let thread = self.render.clone().expect("the core started");
        let made = match &self.device_factory {
            Some(factory) => thread.start_window_with(self.id, |s| factory(backend, s), surface, size, options),
            None => thread.start_window(self.id, backend, surface, size, options, self.render_device_factory.clone()),
        };
        match made {
            Ok(started) => {
                self.logf(&format!("kompoz: renderer: KompozR on {} ({})", backend.name(), started.device_name));
                super::set_active_gpu(backend, started.device_name.clone());
                if self.flags.profile && !started.timed {
                    self.logf("kompoz: profile: this GPU's time can't be measured here");
                }
                if let Some(tid) = thread.system_id() {
                    self.platform.render_thread(tid);
                }
                if self.window_open {
                    // (Its own commits of the window's surface made between the frames, never inside a present.)
                    self.platform.presenting(Some(super::PresentThread::new(thread.clone())));
                }
                // (Mail woken for on a thread of its own; inline, the core reads it as each call returns.)
                let mail = Mailbox::new(thread.threaded());
                if let Some(host) = &self.host {
                    mail.set_waker(host.handle());
                }
                let link = GpuLink { thread, id: self.id, mail };
                *self.gpu_slot.borrow_mut() = Some(link.clone());
                self.gpu = Some(Gpu { link, kept_size: None, drawable, timed: started.timed });
                true
            }
            Err(why) => {
                self.logf(&format!("kompoz: no {} device: {why}", backend.name()));
                if self.window_open {
                    self.platform.close_window();
                }
                self.window_open = false;
                false
            }
        }
    }

    /// The app's bitmaps drawn by this core's renderer (the root's, which lives as long as the app: a window's draws
    /// them read back from it). On the render thread, that renderer is set there; the UI thread's draws go to it.
    fn own_bitmaps(&mut self) {
        let link = self.gpu.as_ref().expect("a renderer").link.clone();
        if link.thread.threaded() {
            let proxy = ThreadBitmaps { thread: link.thread.clone(), window: link.id };
            kompoz_ui::draw::set_bitmap_renderer(Some(Rc::new(proxy)));
        }
        self.bitmaps_owner = true;
        WEB_BITMAPS_TAKEN.with(|t| t.set(true));
        // (the app's icon given before there was a renderer to paint it: now)
        super::app_icon::paint();
    }

    /// The GPU device let go (its frames done), then the window (a `Window` hidden; the core going).
    fn release_gpu(&mut self) {
        if let Some(gpu) = self.gpu.take() {
            if self.bitmaps_owner {
                // What only the renderer has of bitmaps still about: back into them.
                kompoz_ui::draw::set_bitmap_renderer(None);
                self.bitmaps_owner = false;
                WEB_BITMAPS_TAKEN.with(|t| t.set(false));
            }
            *self.gpu_slot.borrow_mut() = None;
            // (Its frames done — those posted are drawn first —, the GPU idle, the device gone, before the window.)
            let errors = gpu.link.thread.release_window(gpu.link.id);
            if self.window_open {
                self.platform.presenting(None); // (nothing presents to the window from now on)
            }
            self.read_mail(&gpu.link.mail);
            // (KOMPOZ_GPU_VALIDATION=1: what the API's validation found, for scripted runs to fail on.)
            if errors > 0 {
                self.platform.log(&format!("kompoz: GPU validation: {errors} errors"));
            }
        }
        if self.window_open {
            self.platform.close_window();
            self.window_open = false;
        }
    }

    /// The window closed and opened again, its core kept (its composition goes on): a `Reopen` platform's
    /// picture-in-picture, or back from it (`pip`), or (stage 21) as the platform asks (`Event::ReopenRequest`: a
    /// Wayland layer's surface taken away by the compositor). Its GPU device made afresh (the app's bitmaps taken
    /// over again where it had them), all of it drawn. False if it couldn't be (logged).
    fn reopen_window(&mut self, pip: Option<PipReopen>) -> bool {
        self.pip_reopen = pip;
        self.applied.menu_bar = None; // (told again as it opens)
        let owner = self.bitmaps_owner;
        self.release_gpu();
        self.retake_bitmaps = owner;
        let opened = self.start_planned_gpu();
        self.retake_bitmaps = false;
        self.pip_reopen = None;
        if !opened {
            self.logf("kompoz: the window couldn't be opened again: no GPU device");
            return false;
        }
        if owner {
            self.own_bitmaps();
        }
        self.display.invalidate();
        self.show_frame = true;
        self.metrics_changed = true;
        if let Some(host) = &self.host {
            host.request_redraw();
        }
        true
    }

    /// A `Window` shown or hidden (its `visible`): hidden, its GPU device and platform window let go, its host going
    /// on (its state kept, Compose Desktop's); shown again, a window and a device made afresh, all of it drawn.
    /// False if it can't be shown again (logged).
    pub fn set_visible(&mut self, visible: bool) -> bool {
        if visible == self.shown || self.host.is_none() {
            self.shown = visible;
            return true;
        }
        self.shown = visible;
        if !visible {
            self.applied.menu_bar = None; // (its window goes: told again as it is shown)
            self.release_gpu();
            self.hidden = true;
            self.update_lifecycle();
            return true;
        }
        if !self.start_planned_gpu() {
            self.logf("kompoz: the window couldn't be shown again: no GPU device");
            return false;
        }
        self.hidden = false;
        self.update_lifecycle();
        self.display.invalidate();
        self.show_frame = true;
        self.metrics_changed = true;
        if let Some(host) = &self.host {
            host.request_redraw();
        }
        true
    }

    /// Whether its window is kept out of screenshots: by its own content, or with the window that opened it.
    pub fn is_secure(&self) -> bool {
        self.secure.opener || self.host.as_ref().is_some_and(|h| h.secure_window())
    }

    /// The window it was opened from is secure, or no longer: so is this one.
    pub(super) fn set_opener_secure(&mut self, secure: bool) {
        if std::mem::replace(&mut self.secure.opener, secure) != secure
            && let Some(host) = &self.host
        {
            host.request_redraw(); // (told at the next frame)
            host.handle().wake();
        }
    }

    /// Whether it is shown (a hidden `Window`'s isn't).
    pub fn is_shown(&self) -> bool {
        self.shown
    }

    // ---- Metrics ----

    /// The platform's metrics read again: density, viewport, the shadows' light, the
    /// refresh rate, the safe area, the theme, the title bar, the language (its direction and the library's texts),
    /// the media.
    fn update_metrics(&mut self) {
        let Some(host) = &self.host else { return };
        let m = self.platform.metrics();
        let scale = if m.scale > 0.0 { m.scale } else { 1.0 };
        self.scale = scale;
        self.point_to_px = if m.point_to_px > 0.0 { m.point_to_px } else { 1.0 };
        host.set_density(Density::new(scale, m.font_scale));
        self.hdr_option = self.platform.option("KOMPOZ_HDR");
        self.display_wide = self.platform.wide_color_gamut();
        let hdr = self.platform.hdr_capabilities();
        if self.hdr_on && hdr != host.hdr_capabilities() {
            // (What the display shows now: HDR pictures drawn for it.)
            if let Some(gpu) = &mut self.gpu {
                gpu.kept_size = None;
            }
            self.show_frame = true;
        }
        host.set_hdr_capabilities(hdr);
        host.set_viewport_size(IntSize::new(m.pixel_width.max(1), m.pixel_height.max(1)));
        // Elevation shadows' light: above the window's top middle, as Android's (its theme's values, in px).
        let light = ShadowLight {
            center: Offset::new(m.pixel_width as f32 / 2.0, 0.0),
            z: 500.0 * scale,
            radius: 800.0 * scale,
            ..ShadowLight::default()
        };
        self.display.set_light(light);
        if let Some(gpu) = &self.gpu {
            gpu.link.thread.set_light(gpu.link.id, light);
        }
        self.frame_period_ns = (1e9 / if m.refresh_rate > 0.0 { m.refresh_rate } else { 60.0 }) as i64;
        // A desktop's safe area: taken as the display cutout.
        if let Some(safe) = m.safe_area {
            let k = self.point_to_px;
            let px = |v: f32| (v * k).round() as i32;
            let mut insets = host.system_insets();
            insets.display_cutout = Insets::new(
                px(safe.left),
                px(safe.top),
                px(m.point_width as f32 - safe.right),
                px(m.point_height as f32 - safe.bottom),
            );
            host.set_system_insets(insets);
        }
        host.set_system_dark_theme(m.dark_theme);
        // A `Window`'s size as the user (or the window manager) left it, back into its state (dp).
        if let Kind::Window(r) = &self.kind
            && self.window_open
        {
            let k = self.point_to_px / scale;
            // (the window itself: the room for its shadow left out)
            let [ml, mt, mr, mb] = m.shadow_margin;
            let size = DpSize(Dp((m.point_width - ml - mr) as f32 * k), Dp((m.point_height - mt - mb) as f32 * k));
            if (size.width.0 - self.applied.size.width.0).abs() >= 0.5
                || (size.height.0 - self.applied.size.height.0).abs() >= 0.5
            {
                self.applied.size = size;
                r.state().set_size(size);
            }
        }
        let Some(host) = &self.host else { return };
        if self.title_bar.peek() != m.title_bar {
            self.title_bar.set(m.title_bar.clone());
        }
        // The preferred language: right to left when it is written so (KOMPOZ_LAYOUT_DIRECTION=rtl|ltr decides
        // instead), and the library's texts in it (KOMPOZ_LANGUAGE=tr|en decides instead).
        let mut language = m.language.clone();
        self.layout_direction = self.layout_direction_for(&language);
        host.set_layout_direction(self.layout_direction);
        if let Some(forced) = self.platform.option("KOMPOZ_LANGUAGE") {
            language = forced;
        }
        host.set_strings(Strings::for_language(&language));
        self.platform.metrics_updated(host);
        self.refresh_media();
        if let Some(host) = &self.host {
            host.request_redraw();
        }
    }

    /// The direction a `Window`'s content is laid out in, the one its layer's relative anchor is resolved by: the
    /// `LocalLayoutDirection` provided around its `Window(…)`, else the system's (its host decides the same:
    /// `window_layout_direction`, so the two never differ). The app's own window: the system's.
    fn content_direction(&self) -> LayoutDirection {
        match &self.kind {
            Kind::Window(request) => window_layout_direction(&request.locals().peek(), self.layout_direction),
            _ => self.layout_direction,
        }
    }

    /// The direction the content is laid out in for the platform's preferred `language`: right to left where it is
    /// written so (`KOMPOZ_LAYOUT_DIRECTION=rtl|ltr` decides instead).
    fn layout_direction_for(&self, language: &str) -> LayoutDirection {
        let rtl = match self.platform.option("KOMPOZ_LAYOUT_DIRECTION") {
            Some(forced) => forced == "rtl",
            None => is_rtl_language(language),
        };
        if rtl { LayoutDirection::Rtl } else { LayoutDirection::Ltr }
    }

    /// The device and the window's folds for the media scope, as the platform knows them (a microphone and a camera looked for only after
    /// the first frame: starting the systems that tell takes a few tens of milliseconds).
    fn refresh_media(&mut self) {
        let info = self.platform.media(self.media_probed);
        let folding_features = self.platform.folding_features();
        if let Some(host) = &self.host {
            host.set_folding_features(&folding_features);
            host.set_media_info(info);
        }
    }

    // ---- Events ----

    /// An event, then the platform's own after it.
    pub fn handle(&mut self, event: &Event) {
        let start = if self.timing() { self.now() } else { 0 };
        // (stage 19) Minimized while the activity's picture-in-picture enters by itself: into it instead (not
        // again once its window closed it, until the window is back).
        if matches!(event, Event::Restored | Event::Shown) {
            self.pip_closed = false;
        }
        let entered = match self.auto_enter_params(event) {
            Some(params) => self.enter_pip(params),
            None => false,
        };
        if !entered {
            self.handle_event(event);
        }
        self.do_window_actions();
        if let Some(host) = &self.host {
            self.platform.handled(host, event);
        }
        if self.timing() {
            self.profile.events_ns += self.now().saturating_sub(start);
        }
    }

    /// The mouse's buttons other than the left one, as pointer events know them.
    fn other_button(button: MouseButton) -> PointerButton {
        match button {
            MouseButton::Right => PointerButton::Secondary,
            MouseButton::Middle => PointerButton::Tertiary,
            MouseButton::Back => PointerButton::Back,
            _ => PointerButton::Forward,
        }
    }

    fn handle_event(&mut self, e: &Event) {
        if self.metrics_changed && !e.is_window_event() {
            // (Input meets the window as it is now.)
            self.metrics_changed = false;
            self.update_metrics();
        }
        let Some(host) = &self.host else {
            if matches!(e, Event::Quit) {
                self.quit = true;
            }
            return;
        };
        // (A `Window` not enabled takes no input. What ends a press is still heard, as a cancel: a press begun while
        // it was enabled is called off rather than left held with its release dropped.)
        if let Kind::Window(r) = &self.kind
            && is_input(e)
            && !r.properties().enabled
        {
            if ends_a_press(e) {
                host.pointer_cancel();
            }
            return;
        }
        if let Some(modifiers) = e.modifiers() {
            host.set_keyboard_modifiers(modifiers); // (pointer events carry the keys held down)
        }
        match e {
            Event::Quit => self.quit = true,
            Event::MenuBarItem { path, .. } => {
                if let Kind::Window(r) = &self.kind {
                    r.clone().click_menu_bar_item(path);
                }
            }
            Event::MenuBarHostChanged => self.applied.menu_bar = None, // (shown again at the next sync)
            Event::ContextMenuClosed { id, picked } => host.platform_context_menu_closed(*id, picked.as_deref()),
            Event::ProcessTextResult { id, text } => host.process_text_result(*id, text.clone()),
            Event::CloseRequest => match &self.kind {
                Kind::Main => self.quit = true,
                Kind::Window(r) => r.clone().close_requested(),
                Kind::Application => {}
            },
            // (stage 21) The platform took the window away (a Wayland layer's output gone) and can show it again: opened
            // again as it is, its composition kept; nothing closes (where it can't be, a later request tries again).
            Event::ReopenRequest if self.shown && !self.is_application() => {
                self.reopen_window(None);
            }
            Event::FocusGained | Event::FocusLost => {
                self.focused = matches!(e, Event::FocusGained);
                host.set_window_focused(self.focused);
                self.update_lifecycle();
                // A popup goes as the user turns elsewhere (a click outside it), unless it stays
                // (`dismiss_on_focus_loss` false). Not in its first moments: the click on the tray icon that opened it
                // may still be taking the focus back to the panel.
                if let Some(popup) = self.popup()
                    && popup.dismiss_on_focus_loss
                    && !self.focused
                    && self.now().saturating_sub(self.opened_at) >= POPUP_OPENING_GRACE
                {
                    self.popup_close_requested();
                }
            }
            Event::Minimized | Event::Maximized => {
                self.minimized = matches!(e, Event::Minimized);
                self.minimized_by_user(self.minimized);
                self.update_lifecycle();
            }
            Event::Hidden => {
                self.hidden = true;
                self.update_lifecycle();
            }
            // Phones: the app's lifecycle follows it going to the background and back (paused before the system may
            // end it: what that saves goes in the saved state), not its window.
            Event::WillEnterBackground if PHONE => host.set_lifecycle_state(LifecycleState::Started),
            Event::DidEnterBackground if PHONE => host.set_lifecycle_state(LifecycleState::Created),
            Event::WillEnterForeground if PHONE => host.set_lifecycle_state(LifecycleState::Started),
            Event::DevicesChanged => self.refresh_media(),
            Event::Resized => {
                self.resize_frames = 4;
                if self.flags.resize_log {
                    self.resized_at.get_or_insert(self.platform.now());
                }
                self.metrics_changed = true;
            }
            Event::MetricsChanged => self.metrics_changed = true,
            Event::DidEnterForeground | Event::Shown | Event::Restored => {
                if matches!(e, Event::DidEnterForeground) {
                    self.update_metrics(); // (the wallpaper, and so the dynamic colors, may have changed meanwhile)
                    if PHONE && let Some(host) = &self.host {
                        host.set_lifecycle_state(LifecycleState::Resumed);
                    }
                }
                match e {
                    Event::Shown => self.hidden = false,
                    Event::Restored => {
                        self.minimized = false;
                        self.minimized_by_user(false);
                    }
                    _ => {}
                }
                self.update_lifecycle();
                // Back on the screen: all of it drawn again, in case the kept pixels went with the old surface.
                self.display.invalidate();
                self.show_frame = true;
                if let Some(host) = &self.host {
                    host.request_redraw();
                }
            }
            Event::Exposed => {
                self.show_frame = true;
                host.request_redraw();
            }
            Event::LowMemory => {
                if let Some(gpu) = &self.gpu {
                    gpu.link.thread.trim_memory(gpu.link.id);
                }
            }
            Event::SurfaceLost => {
                // The kept pixels are gone.
                self.display.invalidate();
                self.show_frame = true;
                host.request_redraw();
            }
            Event::PointerLeft => host.pointer_exit(),
            &Event::MouseMove { x, y, time, .. } => {
                host.pointer_move(self.to_px(x, y), self.event_time(time), 0);
            }
            &Event::MouseDown { x, y, button, time, .. } => {
                let at = self.to_px(x, y);
                let t = self.event_time(time);
                if button == MouseButton::Left {
                    host.pointer_down(at, t, 0, PointerType::Mouse);
                } else {
                    // (A context menu opens on the secondary button's press: Compose's, through pointer events.)
                    host.mouse_button(at, t, Self::other_button(button), true);
                }
            }
            &Event::MouseUp { x, y, button, time, .. } => {
                let at = self.to_px(x, y);
                let t = self.event_time(time);
                if button == MouseButton::Left {
                    host.pointer_up(at, t, 0);
                } else {
                    host.mouse_button(at, t, Self::other_button(button), false);
                }
            }
            &Event::TouchDown { pointer, x, y, time } => {
                host.pointer_down(self.to_px(x, y), self.event_time(time), pointer, PointerType::Touch);
            }
            &Event::TouchMove { pointer, x, y, time } => {
                host.pointer_move(self.to_px(x, y), self.event_time(time), pointer);
            }
            Event::TouchMoves { moves, time } => {
                let moves: Vec<(i64, Offset)> = moves.iter().map(|&(p, x, y)| (p, self.to_px(x, y))).collect();
                host.pointer_moves(&moves, self.event_time(*time));
            }
            Event::TouchCancel | Event::MouseCancel => host.pointer_cancel(),
            Event::History { pointer, samples } => {
                let samples: Vec<(Offset, i64)> =
                    samples.iter().map(|&(x, y, time)| (self.to_px(x, y), self.event_time(time))).collect();
                host.pointer_historical(*pointer, &samples);
            }
            &Event::TouchUp { pointer, x, y, time } => {
                host.pointer_up(self.to_px(x, y), self.event_time(time), pointer);
                host.pointer_exit(); // (a lifted finger doesn't hover)
            }
            &Event::Stylus { pointer, eraser, x, y, down, pressure, buttons, time } => {
                let r#type = if eraser { PointerType::Eraser } else { PointerType::Stylus };
                let at = self.to_px(x, y);
                let t = self.event_time(time);
                host.stylus(at, t, pointer, r#type, down, pressure, PointerButtons(buttons));
            }
            &Event::StylusLeft { pointer } => host.stylus_exit(pointer),
            &Event::Wheel { x, y, dx, dy, modifiers, .. } => {
                let at = self.to_px(x, y);
                // Ctrl+wheel zooms (a transformable), as touchpad pinches do; Ctrl+Shift turns it, 15° a notch.
                let ctrl = modifiers.contains(kompoz_ui::input::KeyModifiers::Ctrl);
                let shift = modifiers.contains(kompoz_ui::input::KeyModifiers::Shift);
                if ctrl && shift && host.zoom(at, 1.0, -15.0 * dy) {
                    return;
                }
                if ctrl && host.zoom(at, 1.1f32.powf(dy), 0.0) {
                    return;
                }
                // Shift turns a vertical wheel's turn sideways, a turn down to the right (Compose for desktop's, the
                // browsers'; macOS and the browsers turn it themselves: no vertical part is left then).
                let (dx, dy) = if shift && !ctrl && dx == 0.0 { (-dy, 0.0) } else { (dx, dy) };
                host.scroll(at, Offset::new(dx, -dy));
            }
            &Event::PinchBegin { x, y } => {
                host.scale(self.to_px(x, y), PointerEventType::ScaleStart, 1.0, 0.0);
            }
            &Event::Pinch { x, y, scale, rotation } => {
                host.zoom(self.to_px(x, y), scale, rotation);
            }
            &Event::PinchEnd { x, y } => {
                host.scale(self.to_px(x, y), PointerEventType::ScaleEnd, 1.0, 0.0);
            }
            &Event::PanBegin { x, y } => {
                host.pan(self.to_px(x, y), PointerEventType::PanStart, Offset::Zero);
            }
            &Event::Pan { x, y, dx, dy } => {
                host.pan(self.to_px(x, y), PointerEventType::PanMove, self.to_px(dx, dy));
            }
            &Event::PanEnd { x, y } => {
                host.pan(self.to_px(x, y), PointerEventType::PanEnd, Offset::Zero);
            }
            Event::Text(text) => {
                host.text_input(text);
            }
            // (A KEY_TYPED key event: the field's key handling types it, its composition ended first.)
            &Event::KeyTyped { key, code_point, modifiers, from_soft_keyboard, .. } => {
                let event = KeyEvent::with_code_point(key, KeyEventType::Unknown, code_point, modifiers);
                host.send_key_event(KeyEvent { from_soft_keyboard, ..event });
            }
            Event::Preedit { text, cursor } => match *cursor {
                // (The caret after the composing text: Compose's plain SetComposingTextCommand; inside it, or a part
                // of it highlighted: the selection set inside the composition after it.)
                Some((start, end)) if !text.is_empty() && (start, end) != (text.len(), text.len()) => {
                    host.set_composing_text_with_selection(text, start, end);
                }
                _ => {
                    host.set_composing_text(text, 1);
                }
            },
            &Event::DeleteSurroundingText { before, after } => {
                host.send_edit_commands(&[EditCommand::DeleteSurroundingText { before, after }]);
            }
            &Event::SetSelection { start, end } => {
                host.send_edit_commands(&[EditCommand::SetSelection { start, end }]);
            }
            Event::Back => {
                if !host.back_invoked() {
                    self.platform.leave_app(); // (as usual: Android leaves the app)
                }
            }
            &Event::KeyDown { key, code_point, modifiers, from_soft_keyboard, .. }
            | &Event::KeyUp { key, code_point, modifiers, from_soft_keyboard, .. } => {
                if key == Key::Unknown {
                    return;
                }
                let r#type =
                    if matches!(e, Event::KeyDown { .. }) { KeyEventType::KeyDown } else { KeyEventType::KeyUp };
                let event = KeyEvent::with_code_point(key, r#type, code_point, modifiers);
                let used = host.send_key_event(KeyEvent { from_soft_keyboard, ..event });
                // Escape a popup's or a keyboard-taking layer's content left unused (no menu or field of its own took
                // it) closes it.
                if !used && key == Key::Escape && r#type == KeyEventType::KeyDown && self.closes_on_escape() {
                    self.popup_close_requested();
                }
            }
            // Files from a file manager, text from a browser: the drag and drop targets take them. (The app's own
            // drag, back over the window from the platform: with its own MIME types; the host has what it carries.)
            Event::DropBegin { mime_types, .. } => {
                self.dropping = true;
                self.drop_own = false;
                self.drop_files.clear();
                self.drop_text.clear();
                self.drop_entry = None;
                self.drop_offered = (!mime_types.is_empty()).then(|| mime_types.clone());
                host.external_drag_entered(self.drop_types());
            }
            &Event::DropMove { x, y } => {
                if !self.dropping {
                    self.dropping = true;
                    host.external_drag_entered(self.drop_types());
                }
                let wanted = host.external_drag_moved(self.to_px(x, y));
                self.platform.drop_over(wanted);
            }
            Event::DropFile { x, y, path } => {
                if !path.is_empty() {
                    self.drop_files.push(path.clone());
                }
                self.drop_at = self.to_px(*x, *y);
            }
            Event::DropText { x, y, text } => {
                self.drop_text += text;
                self.drop_at = self.to_px(*x, *y);
            }
            &Event::DropData { x, y } => {
                self.drop_entry = self.platform.take_drop_entry();
                self.drop_at = self.to_px(x, y);
            }
            &Event::DropOwn { x, y } => {
                self.drop_own = true;
                self.drop_at = self.to_px(x, y);
            }
            &Event::DropComplete { .. } => {
                self.dropping = false;
                self.drop_offered = None;
                let data = if std::mem::take(&mut self.drop_own) {
                    // (the host's own taken instead)
                    let mime_types = self.own_drag.borrow().clone().unwrap_or_default();
                    let clip_entry = ClipEntry::with_metadata(Vec::new(), ClipMetadata::new(mime_types));
                    DragAndDropTransferData { clip_entry, ..Default::default() }
                } else if let Some(clip_entry) = self.drop_entry.take() {
                    // (all it offers, read as the target asks for it, until the platform is told it is done)
                    DragAndDropTransferData { clip_entry, ..Default::default() }
                } else if !self.drop_files.is_empty() {
                    let files = std::mem::take(&mut self.drop_files);
                    DragAndDropTransferData { clip_entry: ClipEntry::with_files(files), ..Default::default() }
                } else if !self.drop_text.is_empty() {
                    let text = std::mem::take(&mut self.drop_text);
                    DragAndDropTransferData { clip_entry: ClipEntry::with_plain_text(text), ..Default::default() }
                } else {
                    host.external_drag_left(); // it left the window, or brought nothing
                    self.platform.drop_done(false);
                    return;
                };
                let taken = host.external_drop(data, self.drop_at);
                self.platform.drop_done(taken);
            }
            // The platform's drag of the app's own ended: its source told.
            &Event::OwnDragEnded { action } => {
                self.own_drag.borrow_mut().take();
                host.platform_drag_ended(action);
            }
            // Picture-in-picture (Android's): the activity's state and its listeners, an action's `on_click`.
            &Event::PictureInPictureModeChanged { in_picture_in_picture } => {
                host.set_in_picture_in_picture_mode(in_picture_in_picture);
                if in_picture_in_picture {
                    self.pip_entered_by_platform();
                } else {
                    self.pip_left_by_platform();
                }
            }
            &Event::TopResumedActivityChanged { is_top_resumed, is_in_multi_window_mode } => {
                host.set_top_resumed_activity(is_top_resumed, is_in_multi_window_mode);
            }
            &Event::PictureInPictureAction { action } => {
                let known = host.picture_in_picture_action(action);
                if !known {
                    self.platform.log(&format!("kompoz: a picture-in-picture action of no parameters now ({action})"));
                }
            }
            // (stage 19) The system's clipboard changed (while the app follows it): the listeners told.
            Event::ClipboardChanged => kompoz_ui::clipboard_watch::primary_clip_changed(),
            // (AccentChanged, SystemColorsChanged, AccessibilityRequest and Wake are the platform's own:
            // Platform::handled; the phones' lifecycle events on desktops: the window's says it.)
            _ => {}
        }
    }

    /// The app's lifecycle on desktops (CMP's `ComposeContainer.updateLifecycleState`):
    /// [`lifecycle_state_of`] the window; phones follow the app's background events instead.
    fn update_lifecycle(&self) {
        if PHONE {
            return;
        }
        // (stage 19: in picture-in-picture, paused — Android's activity is, its window focused or not)
        if let Some(host) = &self.host {
            host.set_lifecycle_state(lifecycle_state_of(
                self.focused && self.pip.is_none(),
                self.minimized,
                self.hidden,
            ));
        }
    }

    // ---- Frames ----

    /// When the next frame is due on the platform's clock, for a platform pacing its frames itself: one a
    /// display beat, never a second for the beat of the last (a frame started sooner would get
    /// the last one's time: a scroll or an animation would stand still in it and jump two beats in the next); none:
    /// now. A script in virtual time has its frames at once.
    pub fn frame_due(&self) -> Option<i64> {
        if self.virtual_clock.is_some() {
            return None; // (the app's script's frames, at once)
        }
        let last = self.last_frame_time?;
        if self.script.running() && !self.script.realtime {
            return None;
        }
        Some(last - self.clock_offset + self.frame_period_ns * 3 / 5)
    }

    /// The time until the next frame is due: the host's for work between frames (a lazy list's next item).
    pub fn idle(&mut self, budget_nanos: i64) {
        let start = if self.timing() { self.now() } else { 0 };
        if let Some(host) = &self.host
            && host.has_idle_work()
        {
            host.idle(budget_nanos);
        }
        self.do_window_actions();
        if self.timing() {
            self.frame_times.idle_ns += self.now().saturating_sub(start);
            self.frame_times.idle_budget_ns += budget_nanos.max(0) as u64;
        }
    }

    /// (stage 20) Whether a script in virtual time holds its next frame for KompozR's background work in flight (an
    /// image read, a font found, a media opened and its first picture decoded: `background_work_in_flight`), waited
    /// for in real time as a test's `wait_for_idle` waits for it, its virtual time unmoved meanwhile: what that work
    /// brings is there at the same frame each run, however long the machine takes (a loaded one's threads late). At
    /// most [`BACKGROUND_WAIT_NS`] at a time: past that the script goes on, said once, and waits again once the work
    /// in flight is all done. Not on the web, whose background work runs as the dispatcher does (in the frames).
    fn holds_for_background_work(&mut self) -> bool {
        if cfg!(all(target_family = "wasm", target_os = "unknown"))
            || !self.script.running()
            || self.script.realtime
            || self.virtual_clock.is_some()
            || kompoz_coroutines::background_work_in_flight() == 0
        {
            self.background_wait = None;
            if kompoz_coroutines::background_work_in_flight() == 0 {
                self.background_wait_over = false;
            }
            return false;
        }
        if self.background_wait_over {
            return false;
        }
        let now = self.platform.now();
        let since = *self.background_wait.get_or_insert(now);
        if now - since > BACKGROUND_WAIT_NS {
            self.background_wait = None;
            self.background_wait_over = true;
            self.logf(&format!(
                "kompoz: script: background work still running after {} s; the script goes on without it",
                BACKGROUND_WAIT_NS / 1_000_000_000
            ));
            return false;
        }
        true
    }

    /// Frame phases are timed (`KOMPOZ_PROFILE`, `KOMPOZ_FRAME_TIMES`).
    fn timing(&self) -> bool {
        self.flags.profile || self.flags.frame_times
    }

    /// A frame: a script's next step, composition, what changed drawn and shown. `display_time`:
    /// the frame's time where the platform knows it (the vsync it starts on); else the core puts it on the display's
    /// beat.
    pub fn frame(&mut self, display_time: Option<i64>) -> Next {
        self.read_gpu_mail();
        if self.is_root() {
            self.take_second_instances();
        }
        if self.holds_script() && self.render_behind() {
            return Next { busy: true, wake_at: None, quit: false }; // (its next step once the render thread took it)
        }
        if self.holds_for_background_work() {
            // (no frame, its virtual time unmoved: the work given a moment of real time)
            #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
            std::thread::sleep(std::time::Duration::from_millis(1));
            return Next { busy: true, wake_at: None, quit: false };
        }
        let frame_start = self.now();
        self.frames += 1;
        if let Some(t) = self.virtual_clock {
            self.script.clock = self.script.clock.max(t);
        }
        let scripted = self.script.running();
        let shot = if self.script.enabled() { self.step_script() } else { None };
        let now = if let Some(t) = self.virtual_clock {
            // (The app's script's virtual time: this window's frames at its frames' times.)
            self.last_frame_time = Some(t);
            t
        } else if scripted && !self.script.realtime {
            self.script.clock += SCRIPT_FRAME_NS;
            self.script.clock
        } else {
            let t = match display_time {
                Some(t) => t + self.clock_offset,
                None => kompoz_ui::host::frame_time_on_beat(self.last_frame_time, self.clock(), self.frame_period_ns),
            };
            self.last_frame_time = Some(t);
            t
        };
        if scripted {
            self.script.clock = self.script.clock.max(now);
            if !self.script.running() {
                // Its last frame: real time from here, never back.
                self.clock_offset = (now - self.platform.now()).max(0);
            }
        }
        if self.metrics_changed {
            self.metrics_changed = false;
            self.update_metrics();
        }
        self.update_chrome();
        let Some(host) = &self.host else { return Next { quit: true, ..Next::default() } };
        let timing = self.timing();
        let t0 = if timing { self.now() } else { 0 };
        let redraw = host.frame(now);
        self.do_window_actions();
        self.sync_main_placement();
        let Some(host) = &self.host else { return Next { quit: true, ..Next::default() } };
        let t1 = if timing { self.now() } else { 0 };
        // (before this frame is drawn)
        let secure = host.secure_window();
        if self.window_open
            && let Some(on) = self.secure.tell(secure, self.platform.now())
        {
            self.platform.set_window_secure(on);
        }
        self.platform.composed(host, redraw, now);
        let told = if timing { self.now() } else { 0 };
        let stats = host.stats();
        if self.flags.trace && stats.recompositions != self.traced.recompositions {
            self.logf(&format!(
                "kompoz: recomposition {}: {} scopes ran, {} skipped",
                stats.recompositions,
                stats.scopes_run - self.traced.scopes_run,
                stats.scopes_skipped - self.traced.scopes_skipped
            ));
            self.traced = stats;
        }
        if self.flags.keep_check {
            let mismatches = host.take_keep_check_mismatches();
            if redraw {
                self.keep_frames += 1;
            }
            if !mismatches.is_empty() {
                self.keep_wrong += 1;
            }
            for m in mismatches {
                self.logf(&m);
            }
        }
        if self.resize_frames > 0 {
            self.resize_frames -= 1;
            self.display.invalidate();
            self.show_frame = true;
        }
        if self.hdr_lingering {
            self.show_frame = true; // (the render thread to see the HDR content gone long enough: back in SDR)
        }
        let wide = self.display_wide && self.host.as_ref().is_some_and(|h| h.wide_color_gamut());
        if std::mem::replace(&mut self.drawn_wide, wide) != wide {
            self.show_frame = true; // (the render thread told, whatever else this frame changes)
        }
        // (Drawn where there is a window to show it in: not the app's composition's, nor a hidden window's. While a
        // frame of ours still waits on the render thread — busy with the one before —, this one is composed but not
        // drawn: the frame drawn as the render thread takes that one, woken for, has what is latest by then. Nor is
        // one drawn for what changed in a window minimized or out of sight: it is as it comes back.)
        let wanted = (redraw || shot.is_some() || self.show_frame || self.draw_pending)
            && self.window_open
            && self.gpu.is_some();
        // (stage 19) A window the platform knows is out of sight (Wayland's: its frame callbacks stopped) isn't drawn
        // for a script either — a present there may wait on the compositor for as long as it stays hidden —, a
        // shot's frame alone.
        let unseen = ((self.minimized || self.hidden) && !self.script.enabled() && self.virtual_clock.is_none()
            || self.platform.out_of_sight())
            && shot.is_none()
            && self.resize_frames == 0
            && self.gpu.as_ref().is_some_and(|g| g.kept_size.is_some()); // (a window's first frame may be what maps it)
        let drawn = wanted && !unseen && (self.holds_script() || !self.render_behind());
        let pending = std::mem::replace(&mut self.draw_pending, wanted && !drawn);
        if drawn {
            let redraw = redraw || pending;
            let ui = UiFrame { frame_start, display_time, t0, t1, told, redraw, ..UiFrame::default() };
            self.hand_off(shot, ui);
        } else {
            // (Nothing drawn: its times now.)
            if self.flags.frame_times {
                let late = display_time.map(|t| frame_start as i64 - t);
                let phases = FramePhases {
                    late_ns: late,
                    compose_ns: t1.saturating_sub(t0),
                    told_ns: told.saturating_sub(t1),
                    ..FramePhases::default()
                };
                let line = self.frame_times.frame(frame_start, self.profile.events_ns, phases);
                self.platform.log(&line);
                self.log_parts("frame-parts");
                if !self.flags.profile {
                    (self.profile.events_ns, self.profile.record_ns, self.profile.acquire_ns) = (0, 0, 0);
                }
            }
            if self.flags.profile && redraw {
                let log = |m: &str| self.platform.log(m);
                let counts = DrawCounts::default();
                self.profile.frame(&log, self.frame_period_ns as u64, t0, t1, 0, told, told, false, 0.0, counts);
            }
        }
        if self.window_open {
            self.platform.frame_done(drawn);
            self.log_resize(drawn);
        }
        // Waiting for the next event when there is nothing to animate or compose, or until the next coroutine
        // delay is due.
        let Some(host) = &self.host else { return Next { quit: true, ..Next::default() } };
        let busy = host.has_pending_work()
            || self.script.running()
            || self.resize_frames > 0
            || self.hdr_lingering
            || self.platform.wants_frames();
        // (Frames meant to follow each other: what the app shows asks for the next. Not a script waiting its frames
        // out, a semantics publish, a timer or work on another thread: a pause in which nothing changes on the
        // screen missed no refresh.)
        let due = host.wants_frame();
        if due && !self.profile.busy {
            self.profile.due_since = self.now(); // (a pause before it missed nothing)
        }
        self.profile.busy = due;
        let wake_at = host.next_deadline().map(|deadline| deadline - self.clock_offset + 1_000_000);
        let wake_at = wake_at.into_iter().chain(self.secure.until.filter(|_| self.window_open)).min();
        if self.dev_control && super::dev::quit_requested() {
            self.quit = true; // (the hot restart tool's `quit`: ended as its user closing it would)
        }
        let quit = self.quit || self.exit.get();
        if quit {
            self.drain_render();
        }
        Next { busy, wake_at, quit }
    }

    /// (stage 19 WP-N) `KOMPOZ_RESIZE_LOG`: a resize's first frame drawn, logged — its size against the window's
    /// (a mismatch: a frame of another size shown, stretched or cut by the compositor), how long after the platform
    /// told the resize (the latency a drag of its edge sees), whether the frame was waited for.
    fn log_resize(&mut self, drawn: bool) {
        if !drawn {
            return;
        }
        let Some(at) = self.resized_at.take() else { return };
        let window = self.platform.pixel_size();
        let frame = self.gpu.as_ref().and_then(|g| g.kept_size);
        let ms = (self.platform.now() - at) as f64 / 1e6;
        let state = if frame == Some(window) { "match" } else { "MISMATCH" };
        let waited = if self.waits_for_frames() { "waited" } else { "async" };
        self.logf(&format!(
            "kompoz: resize {}x{} frame {:?} {state} after {ms:.1} ms ({waited})",
            window.0, window.1, frame
        ));
    }

    /// (stage 19) The app's later launches heard since ([`single_instance`](crate::single_instance)): each one's
    /// addresses opened as deep links (as the first launch's are), the app's window brought to the front with its
    /// activation token (the main window; an app of windows' first one shown: the token is good only now, the user
    /// having just asked for the app), the launch given to the app's handlers.
    fn take_second_instances(&mut self) {
        let launches = crate::single_instance::take();
        let Some(host) = self.host.as_ref() else {
            launches.into_iter().for_each(crate::single_instance::deliver); // (kept for the host)
            return;
        };
        for launch in launches {
            for arg in launch.args.iter().skip(1) {
                if arg.contains("://") {
                    host.open_deep_link(arg);
                }
            }
            if let Some(token) = &launch.activation_token {
                self.platform.set_activation_token(token);
            }
            match &self.kind {
                Kind::Main => self.platform.to_front(),
                _ => {
                    let shown = host.window_registry().windows().into_iter().find(|r| r.visible());
                    if let Some(window) = shown {
                        window.state().to_front();
                    }
                }
            }
            host.second_instance(&launch);
        }
    }

    /// While the app is stopped and its frames with it (a phone's app in the background: the host's
    /// [`frames_paused`](KompozHost::frames_paused)), what needs no frame run now: the tasks posted, the coroutines
    /// woken and the timers due — a player paused as the app stopped tells its engine then, not as the app comes back.
    /// When the next timer is due, on the platform's clock (none: nothing waits).
    pub fn run_stopped(&mut self) -> Option<i64> {
        let now = self.clock();
        let host = self.host.as_ref()?;
        host.run_due(now);
        self.do_window_actions();
        let host = self.host.as_ref()?;
        host.next_deadline().map(|deadline| deadline - self.clock_offset + 1_000_000)
    }

    /// Frames are drawn while the UI thread waits (on the render thread, through the same code): a script's (its
    /// screenshots are those of the very frame, its pixels those of one thread), `KOMPOZ_RENDER_SYNC`'s, and a
    /// desktop's while it is resized (as Flutter's desktops do: the window never shows a frame of the old size).
    fn waits_for_frames(&self) -> bool {
        (self.script.enabled() && !PHONE) || self.flags.render_sync || (!PHONE && self.resize_frames > 0)
    }

    /// A phone's script: its frames aren't waited for (a phone's UI thread must stay free: the system's input
    /// deadline), but none is skipped either — the script's next frame isn't begun while one waits on the render
    /// thread —, so that its frames, and so its shots, are those of a desktop's run, frame for frame.
    fn holds_script(&self) -> bool {
        PHONE && self.script.enabled() && self.gpu.as_ref().is_some_and(|g| g.link.thread.threaded())
    }

    /// Everything handed to the render thread drawn, and what it gave back read (an app ending: its screenshots
    /// written before it goes).
    fn drain_render(&mut self) {
        let Some(link) = self.gpu.as_ref().map(|g| g.link.clone()) else { return };
        link.thread.call(|_| ());
        self.read_mail(&link.mail);
    }

    /// A frame of ours waits on the render thread still (frames are posted one ahead at most): told to wake the
    /// loop as it is taken.
    fn render_behind(&self) -> bool {
        let Some(gpu) = &self.gpu else { return false };
        if !gpu.link.thread.threaded() || self.waits_for_frames() {
            return false;
        }
        let mail = &gpu.link.mail;
        if mail.waiting.load(Ordering::Acquire) == 0 {
            return false;
        }
        mail.deferred.store(true, Ordering::Release);
        mail.waiting.load(Ordering::Acquire) > 0 // (taken meanwhile: on with this frame)
    }

    /// The frame recorded and handed to the render thread, which draws what changed
    /// in it again into the kept pixels and shows them (see `render_thread::draw_frame`); waited for where
    /// `waits_for_frames`.
    fn hand_off(&mut self, shot: Option<String>, mut ui: UiFrame) {
        let (pw, ph) = self.platform.pixel_size();
        let (pw, ph) = (pw.max(1), ph.max(1));
        let wait = self.waits_for_frames();
        let Some(host) = &self.host else { return };
        let Some(gpu) = &mut self.gpu else { return };
        if gpu.kept_size != Some((pw, ph)) {
            // (A kept frame of this size made for it on the render thread: all of it drawn.)
            gpu.kept_size = Some((pw, ph));
            self.display.invalidate();
            self.show_frame = true;
        }
        let screen = Size::new(pw as f32, ph as f32);
        let recording = Instant::now();
        self.display.begin(screen);
        host.draw(&mut self.display);
        if self.flags.full_redraw {
            self.display.invalidate();
        }
        let damage = self.display.end();
        ui.record_ns = recording.elapsed().as_nanos() as u64;
        ui.area = drawn_area(self.display.areas(), screen.width, screen.height);
        ui.drawn_nodes = self.display.drawn_nodes();
        ui.kept_nodes = self.display.kept_nodes();
        ui.waited_for = wait;
        let drawable = gpu.drawable.as_ref().map_or((pw, ph), |size| size());
        let damage_check = damage.filter(|_| self.flags.damage_check);
        let job = FrameJob {
            frame: self.display.frame(),
            damaged: damage.is_some(),
            size: (pw, ph),
            drawable,
            show_frame: self.show_frame,
            damage_show: self.flags.damage_show,
            damage_check,
            shot: shot.clone(),
            presents_pixels: self.platform.presents_pixels(),
            hdr: host.hdr_capabilities(),
            hdr_option: self.hdr_option.clone(),
            wide_gamut: self.drawn_wide,
            counts: self.flags.profile && ui.redraw,
            ui,
        };
        self.platform.frame_recorded(&job.frame);
        // (Shown with this frame: the render thread tells if it couldn't be.)
        self.show_frame = false;
        // (What it reads back comes later: an app ending waits for its screenshots.)
        self.reading.set(self.reading.get() + usize::from(shot.is_some()) + usize::from(damage_check.is_some()));
        let link = gpu.link.clone();
        let mut job = job;
        job.ui.work_ns = self.now().saturating_sub(job.ui.frame_start);
        link.thread.draw(link.id, job, &link.mail, wait);
        if wait || !link.thread.threaded() {
            self.read_mail(&link.mail);
        }
    }

    /// What the render thread handed back since (frames drawn, pixels read back).
    fn read_gpu_mail(&mut self) {
        let Some(mail) = self.gpu.as_ref().map(|g| g.link.mail.clone()) else { return };
        self.read_mail(&mail);
    }

    fn read_mail(&mut self, mail: &Mailbox) {
        let mut wrote = false;
        for m in mail.take() {
            match m {
                Mail::Frame(report) => self.frame_done(*report),
                Mail::Shot { path, png } => {
                    self.reading.set(self.reading.get().saturating_sub(1));
                    self.written.borrow_mut().push((path, png));
                    wrote = true;
                }
                Mail::Present { width, height, pixels } => self.platform.present_pixels(width, height, &pixels),
                Mail::Damage(differed) => {
                    self.reading.set(self.reading.get().saturating_sub(1));
                    self.damage_frames.set(self.damage_frames.get() + 1);
                    if let Some(why) = differed {
                        self.damage_wrong.set(self.damage_wrong.get() + 1);
                        log(&why);
                    }
                }
                Mail::Image { request, image } => {
                    let done = self.images.borrow_mut().remove(&request);
                    if let Some(done) = done {
                        self.reading.set(self.reading.get().saturating_sub(1));
                        done(image);
                    }
                }
            }
        }
        if wrote {
            self.write_shots();
        }
    }

    /// A frame the render thread drew: what it couldn't do redone, its times logged.
    fn frame_done(&mut self, report: FrameReport) {
        let ui = report.ui;
        if report.no_kept_frame {
            self.platform.log("kompoz: no memory for the kept frame");
            if let Some(gpu) = &mut self.gpu {
                gpu.kept_size = None;
            }
        }
        if let Some((on, wide)) = report.hdr_output {
            self.hdr_on = on;
            self.platform.set_window_hdr(on, wide);
        }
        self.hdr_lingering = report.hdr_lingering;
        if report.device_lost {
            // (stage 19) The device removed (a driver's reset, update or crash): a device made again, everything
            // drawn again on it.
            self.logf("kompoz: GPU: the device was lost: made again");
            // (Lost within a minute of being made, a hang it can't get out of, say: the plan's next attempt.)
            if let Some((index, at)) = self.gpu_started
                && at.elapsed() < std::time::Duration::from_secs(60)
            {
                self.gpu_skipped = index + 1;
            }
            let owner = self.bitmaps_owner;
            self.release_gpu();
            self.retake_bitmaps = owner;
            let started = self.start_planned_gpu();
            self.retake_bitmaps = false;
            if !started {
                self.logf("kompoz: GPU: no device after the loss");
                return;
            }
            if owner {
                self.own_bitmaps();
            }
            self.display.invalidate();
            self.show_frame = true;
            if let Some(host) = &self.host {
                host.request_redraw();
            }
            return;
        }
        if report.redraw_all
            && let Some(gpu) = &mut self.gpu
        {
            gpu.kept_size = None; // (into HDR or out of it: its video for the other target)
            self.show_frame = true; // (now: a still picture has no frame coming)
        }
        if report.show_frame_kept {
            self.show_frame = true; // (no image to show it in now: at the next frame)
        }
        // (The frame's own work, the UI thread's and the render thread's, for the system's performance hints.)
        self.platform.frame_work((ui.work_ns + report.draw_ns) as i64);
        if report.shown && !self.media_probed {
            self.media_probed = true;
            self.refresh_media();
        }
        // Its phases as one thread would have had them, one after the other.
        let waited = report.wait_ns;
        let t2 = ui.told + waited + ui.record_ns + report.acquire_ns + report.draw_ns;
        let t3 = t2 + report.present_ns;
        self.profile.record_ns = ui.record_ns;
        self.profile.acquire_ns = report.acquire_ns;
        if self.flags.frame_times {
            let phases = FramePhases {
                late_ns: ui.display_time.map(|t| ui.frame_start as i64 - t),
                compose_ns: ui.t1.saturating_sub(ui.t0),
                told_ns: ui.told.saturating_sub(ui.t1),
                wait_ns: waited,
                record_ns: ui.record_ns,
                acquire_ns: report.acquire_ns,
                draw_ns: ui.record_ns + report.acquire_ns + report.draw_ns,
                present_ns: report.present_ns,
                shown: report.shown,
                area: ui.area,
            };
            let line = self.frame_times.frame(ui.frame_start, self.profile.events_ns, phases);
            self.platform.log(&line);
            self.log_parts("frame-parts");
            if !self.flags.profile {
                (self.profile.events_ns, self.profile.record_ns, self.profile.acquire_ns) = (0, 0, 0);
            }
        }
        if self.flags.profile && ui.redraw {
            let log = |m: &str| self.platform.log(m);
            let period = self.frame_period_ns as u64;
            self.profile.frame(&log, period, ui.t0, ui.t1, waited, t2, t3, report.shown, ui.area, report.counts);
        }
        if self.gpu.as_ref().is_some_and(|g| g.timed) {
            let log = |m: &str| self.platform.log(m);
            self.profile.gpu(&log, self.frame_period_ns as u64, report.gpu_times);
        }
    }

    // ---- The script ----

    /// The script's next step: a swipe's next move, a frame waited, or commands until one
    /// waits; a screenshot's path to take in this frame, if one asks.
    fn step_script(&mut self) -> Option<String> {
        let px = self.scale; // (a script's positions are dp)
        let dp = |p: Offset| Offset::new(p.x * px, p.y * px);
        // (Its input at the time its frames are on: the virtual clock's, or in real time now — never the last
        // frame's, which in real time may be long past: a double click's two clicks a sleep apart would come at
        // once.)
        let clock = self.event_time(-1);
        if self.script.swipe_step < self.script.swipe_frames {
            let s = &mut self.script;
            s.swipe_step += 1;
            let t = s.swipe_step as f32 / s.swipe_frames as f32;
            let p = s.swipe_from + (s.swipe_to - s.swipe_from) * t;
            let last = s.swipe_step == s.swipe_frames;
            let host = self.host.as_ref()?;
            host.pointer_move(dp(p), clock, 0);
            if last {
                host.pointer_up(dp(p), clock, 0);
            }
            return None;
        }
        // (an app of windows: its script goes on once its windows have run what it handed them — on a display their
        // frames, not its own, are the pace; headless they come together)
        if self.script.held {
            return None;
        }
        if self.script.wait_frames > 0 {
            self.script.wait_frames -= 1;
            return None;
        }
        if self.script.sleep_until > 0 {
            if self.platform.now() < self.script.sleep_until {
                // (not a frame after another while the time goes by; on the web, which can't block, the page's next
                // frame comes when it does)
                #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
                std::thread::sleep(std::time::Duration::from_millis(2));
                return None;
            }
            self.script.sleep_until = 0;
        }
        while self.script.next < self.script.commands.len() {
            let line = self.script.commands[self.script.next].clone();
            self.script.next += 1;
            // "@Title: command": the command in the app's window of that title (a `Window`'s), at its next frame.
            if let Some(rest) = line.trim_start().strip_prefix('@') {
                match rest.split_once(':') {
                    Some((title, command)) => self.script_out.push((title.to_string(), command.to_string())),
                    None => self.logf(&format!("kompoz: script: '{line}' names no command (@Title: command)")),
                }
                continue;
            }
            // (stage 20) A line that isn't a command, or doesn't keep to its form: said (the command and its form),
            // and left out.
            let command = match parse_command(&line) {
                None => continue,
                Some(Ok(command)) => command,
                Some(Err(error)) => {
                    self.logf(&error);
                    continue;
                }
            };
            // An app of windows (`application { Window(…) }`, `singleWindowApplication`) has none of its own: what a
            // script does to a window (a click, a key, a shot, a resize) goes to its first window, as the main
            // window's would (the `@Title:`-less script of a single window app); the time it waits, sleeps or
            // quits is the app's.
            if self.is_application()
                && !matches!(command, Command::Wait(_) | Command::Realtime | Command::Sleep(_) | Command::Quit)
            {
                self.script_out.push((String::new(), line));
                continue;
            }
            // (each command's at the time it runs: after a `realtime` in the same step, the real one)
            let clock = self.event_time(-1);
            let host = self.host.as_ref()?;
            // (stage 19) A mouse's command with modifier keys held: held for it alone, a click the mouse's.
            let (command, held) = match command {
                Command::Held(held, command) => (*command, Some(held)),
                command => (command, None),
            };
            if let Some(held) = held {
                host.set_keyboard_modifiers(held);
            }
            match command {
                Command::Click(p) if held.is_some() => {
                    host.pointer_move(dp(p), clock, 0);
                    host.mouse_button(dp(p), clock, PointerButton::Primary, true);
                    host.mouse_button(dp(p), clock, PointerButton::Primary, false);
                }
                Command::Wait(frames) => {
                    self.script.wait_frames = frames;
                    return None;
                }
                Command::Realtime => {
                    // The rest in real time, frames paced to the display: as a person would see it.
                    self.script.realtime = true;
                    self.clock_offset = (self.script.clock - self.platform.now()).max(0); // (never back)
                }
                Command::Sleep(ms) => {
                    // Real milliseconds: what other threads do (an image read).
                    self.script.sleep_until = self.platform.now() + ms.max(0) as i64 * 1_000_000;
                    return None;
                }
                Command::Click(p) => {
                    host.pointer_move(dp(p), clock, 0);
                    host.pointer_down(dp(p), clock, 0, PointerType::Touch);
                    host.pointer_up(dp(p), clock, 0);
                }
                Command::RightClick(p) => {
                    host.mouse_button(dp(p), clock, PointerButton::Secondary, true);
                    host.mouse_button(dp(p), clock, PointerButton::Secondary, false);
                }
                Command::MiddleClick(p) => {
                    host.mouse_button(dp(p), clock, PointerButton::Tertiary, true);
                    host.mouse_button(dp(p), clock, PointerButton::Tertiary, false);
                }
                // A press held across waits (a long press).
                Command::Down(p) => {
                    host.pointer_down(dp(p), clock, 0, PointerType::Touch);
                }
                Command::Up(p) => {
                    host.pointer_up(dp(p), clock, 0);
                }
                Command::Move(p) => {
                    host.pointer_move(dp(p), clock, 0);
                }
                // (stage 20) The mouse's primary button, as a platform's mouse gives it (moved there, then pressed);
                // a mouse's drag a command at a time, frames and shots between.
                Command::MouseDown(p) => {
                    host.pointer_move(dp(p), clock, 0);
                    host.pointer_down(dp(p), clock, 0, PointerType::Mouse);
                }
                Command::MouseMove(p) => {
                    host.pointer_move(dp(p), clock, 0);
                }
                Command::MouseUp(p) => {
                    host.pointer_up(dp(p), clock, 0);
                }
                // Several fingers.
                Command::FingerDown(id, p) => {
                    host.pointer_down(dp(p), clock, id, PointerType::Touch);
                }
                Command::FingerMove(id, p) => {
                    host.pointer_move(dp(p), clock, id);
                }
                Command::FingerUp(id, p) => {
                    host.pointer_up(dp(p), clock, id);
                }
                Command::Drag { from, to, mouse } => {
                    let r#type = if mouse { PointerType::Mouse } else { PointerType::Touch };
                    host.pointer_down(dp(from), clock, 0, r#type);
                    for i in 1..=10 {
                        host.pointer_move(dp(from + (to - from) * (i as f32 / 10.0)), clock, 0);
                    }
                    host.pointer_up(dp(to), clock, 0);
                }
                Command::Swipe { from, to, frames } => {
                    let s = &mut self.script;
                    s.swipe_from = from;
                    s.swipe_to = to;
                    s.swipe_frames = frames.max(1);
                    s.swipe_step = 0;
                    host.pointer_down(dp(from), clock, 0, PointerType::Touch);
                    return None;
                }
                // (as a platform's wheel: right and up positive; scrolled right and down positive)
                Command::Wheel(p, notches) => {
                    host.scroll(dp(p), Offset::new(notches.x, -notches.y));
                }
                Command::Zoom(p, factor) => {
                    host.zoom(dp(p), factor, 0.0);
                }
                // As a file manager's or a browser's drag would come: in the window's points.
                Command::DropFile(p, what) | Command::DropText(p, what) => {
                    let file = matches!(line.split_whitespace().next(), Some("dropfile"));
                    let k = px / self.point_to_px;
                    let (x, y) = (p.x * k, p.y * k);
                    let carried =
                        if file { Event::DropFile { x, y, path: what } } else { Event::DropText { x, y, text: what } };
                    let begin = Event::DropBegin { x, y, mime_types: Vec::new() };
                    for e in [begin, Event::DropMove { x, y }, carried, Event::DropComplete { x, y }] {
                        self.handle_event(&e);
                    }
                }
                // As the window manager would.
                Command::Window(what) => {
                    let e = match what {
                        WindowEvent::FocusLost => Some(Event::FocusLost),
                        WindowEvent::FocusGained => Some(Event::FocusGained),
                        WindowEvent::Minimized => Some(Event::Minimized),
                        WindowEvent::Restored => Some(Event::Restored),
                        WindowEvent::Close => Some(Event::CloseRequest),
                        WindowEvent::Minimize => {
                            self.platform.set_minimized(true);
                            None
                        }
                    };
                    if let Some(e) = e {
                        self.handle_event(&e);
                    }
                }
                Command::Type(text) => {
                    host.text_input(&text);
                }
                Command::Key(key, modifiers) => {
                    let used = host.key_down(key, modifiers);
                    host.key_up(key, modifiers);
                    // (the modifier keys let go with it: what comes next isn't Ctrl's)
                    host.set_keyboard_modifiers(KeyModifiers::None);
                    // (as the user's Escape: one a popup's or a layer's content leaves unused closes it)
                    if !used && key == Key::Escape && self.closes_on_escape() {
                        self.popup_close_requested();
                    }
                }
                Command::Resize(w, h) => {
                    self.platform.set_window_size(w, h);
                    self.update_metrics();
                }
                Command::Shot(path) => return Some(path),
                // (stage 20) As another app's copy would come: on a clipboard that is the platform's own only.
                Command::ClipFiles(_) | Command::ClipText(_) | Command::ClipHtml(_) | Command::ClipClear => {
                    let name = line.split_whitespace().next().unwrap_or_default();
                    let entry = match command {
                        Command::ClipFiles(paths) => Some(ClipEntry::with_files(paths)),
                        Command::ClipText(text) => Some(ClipEntry::with_plain_text(text)),
                        Command::ClipHtml(html) => {
                            let text = kompoz_text::AnnotatedString::from_html(&html).text().to_string();
                            Some(ClipEntry::with_html_text(text, html))
                        }
                        _ => None,
                    };
                    if !self.platform.set_clip_entry_from_another_app(entry) {
                        self.logf(&format!(
                            "kompoz: script: '{name}' is the headless platform's only (KOMPOZ_HEADLESS=1): the \
                             system's clipboard is left as it is"
                        ));
                    }
                }
                Command::Quit => {
                    // (The app ends once its windows have run what its script handed them: a shot handed on in this
                    // very step — "shot x.png; quit" — is taken at the window's next frame, which a quit now would
                    // never let come. Tried again at the next frame.)
                    if !self.script_out.is_empty() || self.script.quit_held {
                        self.script.next -= 1;
                        return None;
                    }
                    self.quit = true;
                    return None;
                }
                // (one is never inside another)
                Command::Held(..) => {}
            }
            if held.is_some()
                && let Some(host) = self.host.as_ref()
            {
                host.set_keyboard_modifiers(KeyModifiers::None);
            }
        }
        None
    }

    // ---- Quitting ----

    /// The screenshots read back since written through the platform ([`Platform::write_file`]: a file; the web's
    /// page). A frame does it after drawing; the web's loop also as the GPU hands pixels back between frames.
    pub fn finish_writes(&mut self) {
        self.read_gpu_mail();
        self.write_shots();
    }

    /// The screenshots read back, written.
    fn write_shots(&mut self) {
        let written = std::mem::take(&mut *self.written.borrow_mut());
        for (path, png) in written {
            let saved = png.is_some_and(|png| self.platform.write_file(&path, &png));
            self.logf(&format!("kompoz: screenshot {path} {}", if saved { "saved" } else { "not saved" }));
        }
    }

    /// Whether pixels read back are still to come or to be written (an app ending waits for its screenshots).
    pub fn writing(&self) -> bool {
        // (What the render thread is still to hand back is counted in `reading` until it is read: a frame's report
        // isn't a write — a window shown from no swapchain draws every frame.)
        self.reading.get() > 0 || !self.written.borrow().is_empty()
    }

    /// The window's native surface went away or is another (between frames): what the device made for the old one
    /// let go of now.
    pub fn surface_changed(&mut self) {
        if let Some(gpu) = &self.gpu {
            // (On the render thread, after the frames posted before: the old surface let go of before this returns.)
            gpu.link.thread.surface_changed(gpu.link.id);
        }
    }

    /// The window's pixels in `x, y, width, height` (px, cut to the window) as the last frame drew them: the kept
    /// frame read back (RGBA, alpha premultiplied, row by row) and the size read; none before a frame was drawn, or
    /// while the renderer is busy. What a platform copies of the window itself (Android's scroll capture: the parts
    /// of a long screenshot).
    pub fn read_frame(&mut self, x: i32, y: i32, width: i32, height: i32) -> Option<(i32, i32, Vec<u8>)> {
        let gpu = self.gpu.as_ref()?;
        // (After the frames posted before: the last one's pixels.)
        gpu.link.thread.read_frame(gpu.link.id, IRect::new(x, y, width, height))
    }

    /// Before the platform goes: `KOMPOZ_STATE_FILE` written, as Android keeps an app's state when
    /// it ends it.
    pub fn quit(&mut self) {
        self.save_window_geometry();
        if let Some(path) = self.platform.option("KOMPOZ_STATE_FILE").filter(|p| !p.is_empty())
            && let Some(host) = &self.host
            && std::fs::write(&path, host.save_state()).is_err()
        {
            self.logf(&format!("kompoz: can't write the state file {path}"));
        }
    }

    /// Whether the app asked to quit (a script's `quit`, the main window closed, `exit_application`).
    pub fn quitting(&self) -> bool {
        self.quit || self.exit.get()
    }

    /// The app's script's virtual time while it runs in virtual time (none: real time, or no script): what the
    /// app's windows' frames follow ([`set_virtual_clock`](AppCore::set_virtual_clock)).
    pub fn virtual_time(&self) -> Option<i64> {
        (self.script.running() && !self.script.realtime).then_some(self.script.clock)
    }

    /// Whether its script goes on in real time (its `realtime`).
    pub fn script_real_time(&self) -> bool {
        self.script.realtime
    }

    /// (stage 20) The app's script went on in real time (its `realtime`): what it hands this window from there runs
    /// in real time too — its input at the time it runs, its frames paced as without a script —, never back on the
    /// window's script's own virtual clock.
    pub fn set_script_real_time(&mut self) {
        if !self.script.realtime {
            self.script.realtime = true;
            self.clock_offset = self.clock_offset.max(self.script.clock - self.platform.now()); // (never back)
        }
    }

    /// A window's frames at the app's script's virtual times (none: its own clock again).
    pub fn set_virtual_clock(&mut self, time: Option<i64>) {
        if self.virtual_clock.is_some() && time.is_none() {
            // (Real time from here, never back.)
            if let Some(t) = self.last_frame_time {
                self.clock_offset = self.clock_offset.max(t - self.platform.now());
            }
        }
        self.virtual_clock = time;
    }

    /// Whether its next frame is due whatever the platform says: a script of its own runs, or the app's runs in
    /// virtual time (its windows' frames follow it, one each of its).
    pub fn scripted(&self) -> bool {
        self.script.running() || self.virtual_clock.is_some()
    }

    /// A window following the app's script in virtual time ([`set_virtual_clock`](Self::set_virtual_clock)).
    pub fn follows_virtual_clock(&self) -> bool {
        self.virtual_clock.is_some()
    }

    /// A window following the app's script in virtual time that hasn't had its frame at the time it was last given
    /// yet: where windows frame at their display's pace, the root's next frame waits for it (one frame of the
    /// window's each of the root's, as headless).
    pub fn behind_virtual_clock(&self) -> bool {
        self.virtual_clock.is_some_and(|t| self.last_frame_time != Some(t))
    }

    /// Whether its script has commands it was handed and hasn't run yet (another core's "@Title: command"s).
    pub fn script_pending(&self) -> bool {
        self.script.next < self.script.commands.len()
    }

    /// Holds its script (an app of windows' root) while its windows run what it handed them.
    pub fn hold_script(&mut self, held: bool) {
        self.script.held = held;
    }

    /// Whether its script still runs: commands to come (its own or handed to it), a wait, a sleep or a swipe.
    pub fn script_running(&self) -> bool {
        self.script.running()
    }

    /// Holds its script's `quit` while the app's windows still run what it handed them (their scripts running,
    /// their shots being written).
    pub fn hold_quit(&mut self, held: bool) {
        self.script.quit_held = held;
    }

    /// The script's "@Title: command"s since, taken (for the windows they name).
    pub fn take_script_forwards(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.script_out)
    }

    /// A script's command for this window (another's "@Title: command"), run at its next frame.
    pub fn run_script(&mut self, command: &str) {
        self.script.commands.push(command.to_string());
        if let Some(host) = &self.host {
            host.request_redraw(); // (a frame for it: a platform frames a window only when something asks)
            host.wake();
        }
    }

    /// The user minimized or restored a `Window`: its state told (once each way).
    fn minimized_by_user(&mut self, minimized: bool) {
        if let Kind::Window(r) = &self.kind
            && self.applied.minimized != minimized
        {
            self.applied.minimized = minimized;
            r.state().set_is_minimized(minimized);
        }
    }

    /// (stage 19) The main window's placement as its content asks for it (full screen and back:
    /// `LocalWindowFullscreen`), given to the platform where it changed (between frames); how the window manager
    /// placed it read back into it first (the user's F11, the browser's Escape). A `Window`'s is its state's
    /// ([`sync_window`](Self::sync_window)).
    fn sync_main_placement(&mut self) {
        if !matches!(self.kind, Kind::Main) || !self.window_open {
            return;
        }
        let state = self.fullscreen.window_state();
        let asked = state.peek().0;
        if let Some(placed) = self.platform.window_placement()
            && placed != self.applied.placement
            && asked == self.applied.placement
        {
            self.applied.placement = placed;
            state.set_placement(placed);
            return;
        }
        if asked != self.applied.placement {
            self.applied.placement = asked;
            self.platform.set_placement(asked);
        }
    }

    /// (stage 20) The window's own frame as it is now, for its title bar and the content (`LocalWindowFrame`): drawn
    /// where its `Window` asked for it and the desktop wants it (its properties say: kompoz-ui's `own_frame`), not in
    /// picture-in-picture; the window's placement as the platform has it (else its state's), the buttons the window
    /// manager has, its title and icon (else the app's).
    fn update_frame(&self) {
        let Kind::Window(request) = &self.kind else { return };
        let p = request.properties();
        let active = p.own_frame && self.pip.is_none();
        let placement = self.platform.window_placement().unwrap_or_else(|| request.state().peek().0);
        self.frame.update(active, placement, self.window_buttons());
    }

    /// (stage 20) Whether the window is minimized and maximized from its title bar: as its `Window` asks
    /// (`minimizable`, `maximizable`; the main window's always) and the window manager does
    /// ([`Platform::window_capabilities`]).
    fn window_buttons(&self) -> (bool, bool) {
        let (can_minimize, can_maximize) = self.platform.window_capabilities();
        match &self.kind {
            Kind::Window(request) => {
                let p = request.properties();
                (can_minimize && p.minimizable, can_maximize && p.maximizable)
            }
            _ => (can_minimize, can_maximize),
        }
    }

    /// A `Window`'s title, state and parameters as its request has them now, given to the platform where they
    /// changed (between frames); how the window manager placed it and where read back into its
    /// state.
    pub fn sync_window(&mut self) {
        let Kind::Window(request) = &self.kind else { return };
        let request = request.clone();
        let p = request.properties();
        let state = request.state();
        let (placement, minimized, position, size) = state.peek();
        if p.title != self.applied.title {
            self.applied.title = p.title.clone();
            self.title.set(p.title.clone()); // (KompozR's own title bar shows it)
            self.platform.set_title(&p.title);
        }
        // (stage 20) Its backdrop as the platform shows it now (none while it is hidden), for the content.
        let backdrop = effective_backdrop(&p);
        if !p.backdrop.is_none() && backdrop.is_none() && !self.backdrop_told {
            self.backdrop_told = true;
            self.logf(&format!("kompoz: the window '{}' isn't transparent: its backdrop is left out", p.title));
        }
        self.backdrop.update(backdrop, self.window_open && !backdrop.is_none() && self.platform.backdrop_shown());
        self.update_frame();
        if !self.window_open {
            return; // (hidden: the rest as it is shown again)
        }
        // Its menu bar, to whatever shows it (the platform, or KompozR's own frame).
        let version = request.menu_bar_version();
        if self.applied.menu_bar != Some(version) {
            self.applied.menu_bar = Some(version);
            let menus: Option<Vec<_>> = request.menu_bar_menus().map(|m| m.iter().map(menu_item).collect());
            let shown = self.platform.set_menu_bar(menus.as_deref());
            if self.menu_bar_shown.peek() != shown {
                self.menu_bar_shown.set(shown);
            }
        }
        // What the window manager did, back into the state first (then what the app set since is told).
        if let Some(placed) = self.platform.window_placement()
            && placed != self.applied.placement
            && placement == self.applied.placement
        {
            self.applied.placement = placed;
            state.set_placement(placed);
        }
        let k = self.point_to_px / self.scale; // (dp per point)
        if let Some((x, y)) = self.platform.window_position() {
            let at = WindowPosition::Absolute { x: Dp((x as f32 * k).round()), y: Dp((y as f32 * k).round()) };
            if at != self.applied.position && position == self.applied.position {
                self.applied.position = at.clone();
                state.set_position(at);
            }
        }
        let (placement, minimized, position, size) = if state.peek() != (placement, minimized, position.clone(), size) {
            state.peek()
        } else {
            (placement, minimized, position, size)
        };
        let points = |v: Dp| ((v.0 / k).round() as i32).max(1);
        if size.is_specified()
            && ((size.width.0 - self.applied.size.width.0).abs() >= 0.5
                || (size.height.0 - self.applied.size.height.0).abs() >= 0.5)
        {
            self.applied.size = size;
            if placement == WindowPlacement::Floating {
                self.platform.set_window_size(points(size.width), points(size.height));
            }
        }
        if minimized != self.applied.minimized {
            self.applied.minimized = minimized;
            self.platform.set_minimized(minimized);
        }
        if placement != self.applied.placement {
            self.applied.placement = placement;
            self.platform.set_placement(placement);
        }
        if position != self.applied.position {
            self.applied.position = position.clone();
            if let Some((x, y)) = self.position_on_screen(&position, size.width, size.height) {
                self.platform.set_position(points(x), points(y));
            }
        }
        let front = state.to_front_requests();
        if front != self.applied.front {
            self.applied.front = front;
            self.platform.to_front();
        }
        // A layer's anchor resolved anew as its content's layout direction changed (the system's, or the one provided
        // around its `Window(…)`): the window moved there, kept. Only the anchor is compared: any other change of the
        // layer is a new role, which opens the window again (`AppWindows::sync`, before or after this).
        if let Some(layer) = self.layer_spec(p.layer, p.focusable)
            && self.placed_layer.is_some_and(|placed| placed.anchor != layer.anchor)
        {
            self.placed_layer = Some(layer);
            self.platform.place_layer(&layer);
        }
        let before = self.applied.properties.replace(p.clone()).unwrap_or_default();
        if before.resizable != p.resizable {
            self.platform.set_resizable(p.resizable);
        }
        if before.always_on_top != p.always_on_top {
            self.platform.set_always_on_top(p.always_on_top);
        }
        if (before.minimizable, before.maximizable) != (p.minimizable, p.maximizable) {
            self.platform.set_window_buttons(p.minimizable, p.maximizable);
        }
        if before.foreign_parent != p.foreign_parent {
            self.platform.set_foreign_parent(p.foreign_parent.as_ref());
        }
        if self.applied.backdrop != Some(backdrop) {
            self.platform.set_backdrop(&backdrop);
            // (what the platform shows of it, for the content at once)
            self.backdrop.update(backdrop, !backdrop.is_none() && self.platform.backdrop_shown());
        }
        self.applied.backdrop = Some(backdrop);
        let same_icon = match (&before.icon, &p.icon) {
            (None, None) => true,
            (Some(a), Some(b)) => a.painter_eq(&**b),
            _ => false,
        };
        if !same_icon || !self.icon_told {
            self.icon_told = true;
            let image = p.icon.as_ref().and_then(|icon| self.painted(&**icon, 64));
            self.platform.set_icon(image.as_ref());
            // (the app's icon, for the system services that show it, is the window's as it is composed: app_icon)
        }
    }

    /// `painter` drawn at `size` by `size` px (its intrinsic aspect kept, centered), as a tray or a title bar shows
    /// it: by the app's renderer (the bitmaps' own), read back; none without one.
    pub fn painted(&self, painter: &dyn kompoz_ui::draw::Painter, size: i32) -> Option<TrayImage> {
        paint_image(painter, size)
    }
}

/// (stage 20) The backdrop a `Window`'s parameters ask the platform for: its own where it is transparent, else none
/// (an opaque window draws its own background over it).
fn effective_backdrop(p: &WindowProperties) -> WindowBackdrop {
    if p.transparent { p.backdrop } else { WindowBackdrop::None }
}

/// Whether `e` ends a press under way (a release, a cancel): what a `Window` that isn't enabled still hears, as a
/// cancel.
fn ends_a_press(e: &Event) -> bool {
    matches!(e, Event::MouseUp { .. } | Event::MouseCancel | Event::TouchUp { .. } | Event::TouchCancel)
}

/// Whether `e` is input (what a `Window` that isn't enabled leaves out).
fn is_input(e: &Event) -> bool {
    e.modifiers().is_some()
        || matches!(
            e,
            Event::MouseMove { .. }
                | Event::MouseDown { .. }
                | Event::MouseUp { .. }
                | Event::TouchDown { .. }
                | Event::TouchMove { .. }
                | Event::TouchMoves { .. }
                | Event::TouchCancel
                | Event::MouseCancel
                | Event::History { .. }
                | Event::TouchUp { .. }
                | Event::Stylus { .. }
                | Event::Wheel { .. }
                | Event::PinchBegin { .. }
                | Event::Pinch { .. }
                | Event::PinchEnd { .. }
                | Event::PanBegin { .. }
                | Event::Pan { .. }
                | Event::PanEnd { .. }
                | Event::Text(_)
                | Event::Preedit { .. }
                | Event::DeleteSurroundingText { .. }
                | Event::SetSelection { .. }
                | Event::DropBegin { .. }
                | Event::DropMove { .. }
                | Event::DropComplete { .. }
        )
}

/// `painter` drawn into a bitmap of `size` by `size` px (its intrinsic aspect kept, centered) by the renderer set for
/// the app's bitmaps, its pixels read back (none where there is none, or nothing drew).
pub fn paint_image(painter: &dyn kompoz_ui::draw::Painter, size: i32) -> Option<TrayImage> {
    use kompoz_ui::draw::{Canvas, DrawScope};
    let size = size.max(1);
    let bitmap = ImageBitmap::new(
        size,
        size,
        kompoz_graphics::ImageBitmapConfig::Argb8888,
        true,
        &kompoz_graphics::colorspace::ColorSpaces::Srgb,
    );
    {
        let mut canvas = Canvas::from_image(&bitmap);
        let intrinsic = painter.intrinsic_size();
        let s = size as f32;
        let (w, h) = if intrinsic.is_specified() && intrinsic.width > 0.0 && intrinsic.height > 0.0 {
            let k = (s / intrinsic.width).min(s / intrinsic.height);
            (intrinsic.width * k, intrinsic.height * k)
        } else {
            (s, s)
        };
        let mut scope =
            DrawScope::over_canvas(&mut canvas, Size::new(s, s), LayoutDirection::Ltr, Density::new(1.0, 1.0));
        scope.translate_with((s - w) / 2.0, (s - h) / 2.0, |scope| painter.draw(scope, Size::new(w, h), 1.0, None));
    }
    // (drawn by a renderer: not waiting for one to come, its pixels still none)
    if bitmap.version() > 0 && kompoz_ui::draw::pending_draws(&bitmap).is_empty() {
        let rgba = bitmap.pixels();
        return Some(TrayImage { width: size, height: size, rgba: rgba.to_vec() });
    }
    None
}

impl<P: Platform> Drop for AppCore<P> {
    fn drop(&mut self) {
        if self.is_root() {
            stop_image_loader(); // (its threads end before the rest goes)
        }
        if self.flags.damage_check {
            self.logf(&format!(
                "kompoz: damage check: {} of {} frames differed",
                self.damage_wrong.get(),
                self.damage_frames.get()
            ));
        }
        if self.flags.keep_check {
            self.logf(&format!(
                "kompoz: keep check: {} of {} frames recorded otherwise",
                self.keep_wrong, self.keep_frames
            ));
        }
        self.host.take(); // (runs effect cleanups while the window still exists)
        self.release_gpu();
    }
}

/// `KOMPOZ_DAMAGE_CHECK`: the kept pixels (`kept`), with only what changed drawn again, against all of the frame
/// drawn afresh (`fresh`), `w` x `h` RGBA; why they differ (stale pixels on the screen), if they do.
pub(super) fn compare_damage(kept: &[u8], fresh: &[u8], w: i32, h: i32, damage: Rect) -> Option<String> {
    if kept.len() != fresh.len() || kept.is_empty() {
        return None;
    }
    let (mut count, mut worst) = (0, 0);
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1, -1);
    for y in 0..h {
        for x in 0..w {
            let i = (y * w + x) as usize * 4;
            let d = (0..4).map(|k| (kept[i + k] as i32 - fresh[i + k] as i32).abs()).max().unwrap_or(0);
            if d == 0 {
                continue;
            }
            count += 1;
            worst = worst.max(d);
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
    }
    (count > 0).then(|| {
        format!(
            "kompoz: damage check: {count} pixels differ (by up to {worst}) in {x0},{y0} {}x{} px; drawn again: \
             {:.0},{:.0} {:.0}x{:.0} px",
            x1 - x0 + 1,
            y1 - y0 + 1,
            damage.left,
            damage.top,
            damage.width(),
            damage.height()
        )
    })
}

/// The host's callbacks: images, bitmaps drawn to images and assets the core's own; the rest the platform's.
struct AppCallbacks {
    platform: Rc<dyn PlatformCallbacks>,
    /// The core's reads under way (an offscreen image read back later: the core turns until they are done).
    reading: Rc<Cell<usize>>,
    /// The core's GPU (another as a hidden window is shown again; none while it is hidden).
    gpu: Rc<RefCell<Option<GpuLink>>>,
    /// Offscreen images asked for, until they come back (the core hands them over as they do).
    images: Rc<RefCell<HashMap<u64, Box<dyn FnOnce(Option<ImageBitmap>)>>>>,
    /// The MIME types of the app's own drag the platform took, until it ends (`Event::OwnDragEnded`).
    own_drag: Rc<RefCell<Option<Vec<String>>>>,
    /// (stage 19) Where the activity's picture-in-picture is the core's (a desktop's): its requests (none: the
    /// platform's own, Android's).
    pip: Option<Rc<RefCell<Vec<PipRequest>>>>,
    /// (stage 19) What the content's `SmoothScaling`s need the window to be at least.
    content_min: Rc<RefCell<super::content_min::ContentMin>>,
    /// (stage 20) What the window's own chrome asks of it (the core's queue, done once the host is), and what its
    /// parts are to the window system.
    window_actions: Rc<RefCell<Vec<(WindowAction, Offset)>>>,
    hit_areas: Rc<RefCell<HitAreas>>,
    /// (stage 20) The platform's own context menus asked for (the core's queue, done once the host is).
    context_menus: Rc<RefCell<ContextMenus>>,
}

/// (stage 20) The platform's own context menus: the styles the platform shows, and what the host asked while it was
/// busy (shown by the core once it is done: a modal menu's loop out of the app's step).
#[derive(Default)]
struct ContextMenus {
    menu: bool,
    toolbar: bool,
    asked: Vec<ContextMenuAsk>,
}

enum ContextMenuAsk {
    /// A menu to show (or a floating toolbar to move): its anchor px in the window.
    Show {
        id: u64,
        anchor: Rect,
        style: PlatformContextMenuStyle,
        dark: bool,
        items: Vec<kompoz_ui::window::MenuItem>,
    },
    Dismiss(u64),
}

impl ContextMenus {
    fn shows(&self, style: PlatformContextMenuStyle) -> bool {
        match style {
            PlatformContextMenuStyle::Menu => self.menu,
            PlatformContextMenuStyle::FloatingToolbar => self.toolbar,
        }
    }

    /// What was asked, in order, without what came to nothing: a menu closed in the same turn it was shown in isn't
    /// shown (the platform still told to close it: a toolbar shown again may be shown already), and of a toolbar
    /// shown again only the last showing is.
    fn take_asked(&mut self) -> Vec<ContextMenuAsk> {
        let asked = std::mem::take(&mut self.asked);
        let mut kept: Vec<ContextMenuAsk> = Vec::with_capacity(asked.len());
        for ask in asked {
            let (ContextMenuAsk::Dismiss(id) | ContextMenuAsk::Show { id, .. }) = &ask;
            let id = *id;
            kept.retain(|k| !matches!(k, ContextMenuAsk::Show { id: shown, .. } if *shown == id));
            kept.push(ask);
        }
        kept
    }
}

/// (stage 20) The parts of a window's own chrome by their nodes' numbers, where each is (px in the window), and
/// whether they changed since the platform was told.
#[derive(Default)]
struct HitAreas {
    areas: std::collections::BTreeMap<u64, (WindowHitArea, IntRect)>,
    changed: bool,
}

/// Offscreen images' request numbers.
static NEXT_IMAGE: AtomicU64 = AtomicU64::new(1);

/// Where an offscreen image read back goes: to the caller still waiting for it, or later through the mail.
enum ImageSlot {
    Waiting,
    Got(Option<ImageBitmap>),
    Later,
}

impl AppCallbacks {
    /// `draw` (px, from 0, 0) into a bitmap of `size` at the window's density (in tiles where it is bigger than a
    /// texture), to `done` as the device reads it back; `at_once`: only where it reads it at once (none given
    /// elsewhere), waiting for the render thread. Recorded here, drawn by the window's renderer after what was posted before, in a frame
    /// of its own; none without a GPU.
    fn render_offscreen(
        &self,
        size: Size,
        draw: &dyn Fn(&mut dyn GraphicsContext),
        at_once: bool,
        done: Box<dyn FnOnce(Option<ImageBitmap>)>,
    ) {
        let Some(link) = self.gpu.borrow().clone() else { return done(None) };
        let (w, h) = ((size.width.ceil() as i32).max(1), (size.height.ceil() as i32).max(1));
        // (Any size a bitmap can be: the renderer draws one bigger than its textures in tiles.)
        if !ImageBitmap::size_ok(w, h) {
            return done(None);
        }
        let mut picture = Picture::new();
        draw(&mut picture);
        let request = NEXT_IMAGE.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let slot = Arc::new(std::sync::Mutex::new(ImageSlot::Waiting));
        let (into, mail) = (slot.clone(), link.mail.clone());
        let deliver = move |image: Option<ImageBitmap>| {
            let mut s = into.lock().unwrap_or_else(|e| e.into_inner());
            match *s {
                ImageSlot::Later => mail.send(Mail::Image { request, image }),
                _ => *s = ImageSlot::Got(image),
            }
        };
        link.thread.render_picture(link.id, (w, h), picture, at_once, at_once, deliver);
        let mut s = slot.lock().unwrap_or_else(|e| e.into_inner());
        match std::mem::replace(&mut *s, ImageSlot::Later) {
            ImageSlot::Got(image) => {
                drop(s);
                done(image);
            }
            _ if at_once => {
                drop(s);
                done(None);
            }
            _ => {
                // (Read back later: the core hands it over as it comes, turning until it has.)
                self.reading.set(self.reading.get() + 1);
                self.images.borrow_mut().insert(request, done);
            }
        }
    }
}

impl PlatformCallbacks for AppCallbacks {
    fn waker(&self) -> Option<Arc<dyn Fn() + Send + Sync>> {
        self.platform.waker()
    }
    fn text_input(&self, active: bool, area: Rect, state: &TextEditState, options: &ImeOptions) {
        self.platform.text_input(active, area, state, options);
    }
    fn text_input_changed(&self, state: &TextEditState) {
        self.platform.text_input_changed(state);
    }
    fn text_input_updated(&self, state: &TextEditState, restart: bool) {
        self.platform.text_input_updated(state, restart);
    }
    fn update_text_layout_result(&self, layout: &kompoz_ui::platform_text_layout::PlatformTextLayout) {
        self.platform.update_text_layout_result(layout);
    }
    fn cursor(&self, icon: PointerIcon) {
        self.platform.cursor(icon);
    }
    fn stylus_hover_icon(&self, icon: Option<PointerIcon>) {
        self.platform.stylus_hover_icon(icon);
    }
    fn load_image(&self, path: &str) -> Option<ImageBitmap> {
        load_image_file(path)
    }
    fn load_image_async(&self, model: &str, size: ImageRequestSize, done: Box<dyn FnOnce(Option<ImageBitmap>) + Send>) {
        load_image_async(model, size, done);
    }
    fn load_image_stamped_async(
        &self,
        model: &str,
        size: ImageRequestSize,
        done: Box<dyn FnOnce(Option<ImageBitmap>, Option<String>) + Send>,
    ) {
        image_loader::load_image_stamped_async(model, size, done);
    }
    fn image_stamp_async(&self, model: &str, done: Box<dyn FnOnce(Option<String>) + Send>) {
        image_loader::image_stamp_async(model, done);
    }
    fn decode_image_async(
        &self,
        bytes: Arc<[u8]>,
        size: ImageRequestSize,
        done: Box<dyn FnOnce(Option<ImageBitmap>) + Send>,
    ) {
        image_loader::decode_image_async(bytes, size, done);
    }
    fn get_clip_entry(&self) -> Option<ClipEntry> {
        self.platform.get_clip_entry()
    }
    fn set_clip_entry(&self, entry: Option<ClipEntry>) {
        self.platform.set_clip_entry(entry);
    }
    fn watch_clipboard(&self, watching: bool) {
        self.platform.watch_clipboard(watching);
    }
    fn clipboard_watch_support(&self) -> kompoz_ui::clipboard_watch::ClipboardWatchSupport {
        self.platform.clipboard_watch_support()
    }
    fn enable_edge_to_edge(&self, style: kompoz_ui::edge_to_edge::EdgeToEdgeStyle) {
        self.platform.enable_edge_to_edge(style);
    }
    fn location_changed(&self, path: &str) {
        self.platform.location_changed(path);
    }
    fn open_uri(&self, uri: &str) {
        self.platform.open_uri(uri);
    }
    fn haptic_feedback(&self, kind: HapticFeedbackType) {
        self.platform.haptic_feedback(kind);
    }
    fn hide_software_keyboard(&self) {
        self.platform.hide_software_keyboard();
    }
    fn can_control_ime(&self) -> bool {
        self.platform.can_control_ime()
    }
    fn ime_control_by(&self, px: f32) {
        self.platform.ime_control_by(px);
    }
    fn ime_control_end(&self, velocity: f32) {
        self.platform.ime_control_end(velocity);
    }
    /// `draw` (px, from 0, 0) into a texture of `size` at the window's density, read back at once (GraphicsLayer's
    /// `to_image_bitmap_now`, a drag's icon): in the frame going on, or one of its own between frames; none while
    /// the renderer is busy, and where the device reads back only later (WebGPU: `render_image_async`).
    fn render_image(&self, size: Size, draw: &dyn Fn(&mut dyn GraphicsContext)) -> Option<ImageBitmap> {
        let image: Rc<RefCell<Option<Option<ImageBitmap>>>> = Rc::default();
        let into = image.clone();
        self.render_offscreen(size, draw, true, Box::new(move |i| *into.borrow_mut() = Some(i)));
        image.borrow_mut().take().flatten()
    }
    /// [`render_image`](Self::render_image) read back as the device can: at once, or once WebGPU mapped its buffer
    /// (the page's loop hands it over; the core keeps turning until it has).
    fn render_image_async(
        &self,
        size: Size,
        draw: &dyn Fn(&mut dyn GraphicsContext),
        done: Box<dyn FnOnce(Option<ImageBitmap>)>,
    ) {
        self.render_offscreen(size, draw, false, done);
    }
    fn in_app_drag_started(&self, drag: &kompoz_ui::draganddrop::PlatformDragAndDrop) {
        self.platform.in_app_drag_started(drag);
    }
    fn autofill_focus(&self, id: u64, bounds: Rect, entered: bool) {
        self.platform.autofill_focus(id, bounds, entered);
    }
    fn autofill_value(&self, id: u64, text: &str) {
        self.platform.autofill_value(id, text);
    }
    fn autofill_visibility(&self, id: u64, visible: bool) {
        self.platform.autofill_visibility(id, visible);
    }
    fn autofill_done(&self, commit: bool) {
        self.platform.autofill_done(commit);
    }
    fn autofill_request(&self, id: u64, bounds: Rect) {
        self.platform.autofill_request(id, bounds);
    }
    fn system_gesture_exclusion(&self, rects: &[kompoz_graphics::IntRect]) {
        self.platform.system_gesture_exclusion(rects);
    }
    fn read_asset(&self, path: &str) -> Option<Vec<u8>> {
        read_file(path)
    }
    fn show_text_toolbar(&self, rect: Rect, actions: &TextToolbarActions) {
        self.platform.show_text_toolbar(rect, actions);
    }
    fn hide_text_toolbar(&self) {
        self.platform.hide_text_toolbar();
    }
    /// (stage 20) The platform's own context menu: shown by the core once the host is done (the platform's
    /// [`Platform::show_context_menu`]), where the platform shows its style.
    fn show_context_menu(&self, menu: &PlatformContextMenuRequest<'_>) -> bool {
        let mut menus = self.context_menus.borrow_mut();
        if !menus.shows(menu.style) {
            return false;
        }
        let (id, anchor, style, dark, items) = (menu.id, menu.anchor, menu.style, menu.dark, menu.items.to_vec());
        menus.asked.push(ContextMenuAsk::Show { id, anchor, style, dark, items });
        true
    }
    fn dismiss_context_menu(&self, id: u64) {
        self.context_menus.borrow_mut().asked.push(ContextMenuAsk::Dismiss(id));
    }
    // (the platform's own, as asked: its result an `Event::ProcessTextResult`)
    fn context_menu_content_color(
        &self,
        style: PlatformContextMenuStyle,
        dark: bool,
    ) -> Option<kompoz_graphics::Color> {
        self.platform.context_menu_content_color(style, dark)
    }
    /// (stage 20) The app's night mode: the platform's own UI drawn light or dark with it.
    fn night_mode_changed(&self, mode: kompoz_ui::night_mode::NightMode) {
        self.platform.night_mode_changed(mode);
    }
    fn process_text_actions(&self) -> Vec<kompoz_ui::context_menu::ProcessTextAction> {
        self.platform.process_text_actions()
    }
    fn process_text(
        &self,
        id: u64,
        action: &kompoz_ui::context_menu::ProcessTextAction,
        text: &str,
        editable: bool,
    ) -> bool {
        self.platform.process_text(id, action, text, editable)
    }
    /// The platform's own drag of a drag within the app that left the window; while it runs, the window is told
    /// the app's own MIME types as it comes back over it.
    fn native_window(&self) -> Option<kompoz_ui::platform::NativeWindow> {
        self.platform.native_window()
    }
    fn native_layer(&self) -> Option<Rc<dyn kompoz_ui::platform::NativeLayer>> {
        self.platform.native_layer()
    }
    fn portal_parent_window(&self) -> Option<String> {
        self.platform.portal_parent_window()
    }
    fn start_drag_and_drop(&self, drag: &kompoz_ui::draganddrop::PlatformDragAndDrop) -> bool {
        let taken = self.platform.start_drag_and_drop(drag);
        if taken {
            *self.own_drag.borrow_mut() = Some(drag.transfer_data.mime_types());
        }
        taken
    }
    // The activity's window (Android's picture-in-picture, orientation and recents picture).
    fn set_recents_screenshot_enabled(&self, enabled: bool) {
        self.platform.set_recents_screenshot_enabled(enabled);
    }
    fn enter_picture_in_picture(&self, params: &kompoz_lifecycle::PictureInPictureParams) -> bool {
        match &self.pip {
            // (a desktop's: the core's, between frames — the activity's state told as the window has changed)
            Some(requests) => {
                requests.borrow_mut().push(PipRequest::Enter(Box::new(params.clone())));
                true
            }
            None => self.platform.enter_picture_in_picture(params),
        }
    }
    fn max_picture_in_picture_actions(&self) -> i32 {
        if self.pip.is_some() { PIP_MAX_ACTIONS } else { self.platform.max_picture_in_picture_actions() }
    }
    fn requested_orientation(&self) -> i32 {
        self.platform.requested_orientation()
    }
    fn set_content_min_size(&self, owner: u64, size: Option<IntSize>) {
        self.content_min.borrow_mut().set(owner, size);
    }
    fn window_action(&self, action: WindowAction, at: Offset) {
        self.window_actions.borrow_mut().push((action, at));
    }
    fn set_window_hit_area(&self, owner: u64, area: Option<(WindowHitArea, Rect)>) {
        let mut h = self.hit_areas.borrow_mut();
        // (whole pixels, rounded as Compose's bounds are)
        let area = area.map(|(a, r)| {
            let px = |v: f32| (v + 0.5).floor() as i32;
            (a, IntRect::new(px(r.left), px(r.top), px(r.right), px(r.bottom)))
        });
        let before = match area {
            Some(a) => h.areas.insert(owner, a),
            None => h.areas.remove(&owner),
        };
        if before != area {
            h.changed = true;
        }
    }
}

/// How long a window stays secure after the last `secure_window` left its tree: the frames that still show what it
/// kept are off the screen by then (one or two wait on the render thread and the compositor).
const SECURE_LINGER_NS: i64 = 250_000_000;

/// Whether the window is kept out of screenshots, as the platform was told.
#[derive(Default)]
struct SecureWindow {
    told: bool,
    /// The window it was opened from is secure.
    opener: bool,
    /// When it stops being so (none: it is wanted, or it isn't secure).
    until: Option<i64>,
}

impl SecureWindow {
    /// What the platform is to be told now, if anything: `wanted` by the window's content.
    fn tell(&mut self, wanted: bool, now: i64) -> Option<bool> {
        if wanted || self.opener {
            self.until = None;
            return (!std::mem::replace(&mut self.told, true)).then_some(true);
        }
        if !self.told {
            self.until = None;
            return None;
        }
        if now < *self.until.get_or_insert(now + SECURE_LINGER_NS) {
            return None;
        }
        (self.told, self.until) = (false, None);
        Some(false)
    }
}

#[cfg(test)]
mod tests {
    use super::{SECURE_LINGER_NS, SecureWindow, lifecycle_state_of};

    /// Secure at once, no longer only after the frames that showed what was kept are gone.
    #[test]
    fn a_window_stays_secure_a_while_after() {
        let mut w = SecureWindow::default();
        assert_eq!(w.tell(false, 0), None);
        assert_eq!(w.tell(true, 1), Some(true));
        assert_eq!(w.tell(true, 2), None);
        assert_eq!(w.tell(false, 10), None);
        assert_eq!(w.until, Some(10 + SECURE_LINGER_NS));
        assert_eq!(w.tell(true, 20), None); // (wanted again meanwhile)
        assert_eq!(w.until, None);
        assert_eq!(w.tell(false, 30), None);
        assert_eq!(w.tell(false, 30 + SECURE_LINGER_NS), Some(false));
        w.opener = true;
        assert_eq!(w.tell(false, 40 + SECURE_LINGER_NS), Some(true));
    }
    use kompoz_lifecycle::LifecycleState;

    /// The window's state to the app's lifecycle state: minimized or hidden is created whatever the focus; shown,
    /// focused is resumed, unfocused started.
    #[test]
    fn the_windows_state_is_the_apps_lifecycle_state() {
        let cases = [
            (true, false, false, LifecycleState::Resumed),
            (false, false, false, LifecycleState::Started),
            (true, true, false, LifecycleState::Created),
            (false, true, false, LifecycleState::Created),
            (true, false, true, LifecycleState::Created),
            (false, false, true, LifecycleState::Created),
            (true, true, true, LifecycleState::Created),
        ];
        for (focused, minimized, hidden, expected) in cases {
            assert_eq!(lifecycle_state_of(focused, minimized, hidden), expected, "{focused} {minimized} {hidden}");
        }
    }
}
