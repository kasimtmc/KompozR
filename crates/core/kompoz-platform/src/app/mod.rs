//! A KompozR app on a platform: the app's entry ([`App`]), what a platform is to
//! the app core ([`Platform`], [`Metrics`], [`Event`]), the core every platform runs the app with ([`AppCore`]), the
//! title bar it draws where the platform leaves the window undecorated ([`WindowFrame`]), and the display platforms
//! built in ([`DISPLAY_PLATFORMS`]).
//!
//! ```text
//! fn main() -> ExitCode {
//!     App::new("Sayaç").id(kompoz::app_id!()).size(360.dp(), 480.dp()).run(Counter)
//! }
//! ```

mod app_core;
mod app_icon;
// (stage 20: a transparent window's backdrop as each platform asks for it)
pub mod backdrop;
mod content_min;
// (used by Android's platform; tested on every host)
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub(crate) mod context_menu;
// (stage 16 T1: hot restart's side in the app, `cargo xtask dev`)
mod dev;
pub mod entry;
mod event;
mod fit_image;
pub use fit_image::{fit_image, scaled};
pub mod menu_bar;
mod pip;
mod platform;
mod profile;
pub mod regions;
mod render_thread;
mod script;
mod title_bar;
mod windows;

pub use app_core::{AppCore, DeviceFactory, Next, RenderDeviceFactory, lifecycle_state_of, paint_image};
pub use entry::{active_gpu_name, application, single_window_application};
#[cfg_attr(not(all(feature = "platform", any(target_os = "linux", target_os = "macos"))), allow(unused_imports))]
pub(crate) use event::HeldButtons;
pub use event::{Event, MouseButton};
pub use kompoz_gpu::device::{Backend as GpuApi, GpuBackend, GpuFallback, GpuPriority};
pub use menu_bar::{MENU_BAR_HEIGHT, MENU_BAR_ID, MenuBarColors, MenuBarFrame, MenuBarView, MenuNav};
pub use pip::{
    ActivityPip, DocumentPip, PIP_MAX_ACTIONS, PipBackend, PipControls, PipOverlay, PipOverlayAction, PipRequest,
    pip_backend, resized, set_pip_backend,
};
#[cfg(feature = "picture-in-picture")]
pub use pip::{pip_window, pip_window_resized};
pub use platform::{
    LayerSpec, LayerThickness, MenuBarShown, Metrics, PhysicalAnchor, PipChange, PipWindow, Platform, ResizeEdge,
    TitleBar, TitleBarStyle, TrayImage, TrayMenuItem, WindowAction, WindowButton, WindowSpec, popup_position,
    resolve_anchor,
};
pub use render_thread::PresentThread;
pub use title_bar::{
    CaptionPart, PipFrame, PipWindowFrame, ShapedWindowFrame, TITLE_BAR_BUTTON, TITLE_BAR_GAP, TITLE_BAR_HEIGHT,
    TITLE_BAR_ID, TitleBarColors, WINDOWS_CAPTION_BUTTON, WINDOWS_CAPTION_HEIGHT, WindowActions, WindowChrome,
    WindowFrame, button_action, button_icon, caption_button_colors, caption_button_icon, caption_part, resizer_handles,
};
pub use windows::{AppWindows, MakeWindow, key_name, menu_item};

use crate::system::log;
use kompoz_graphics::Dp;
use kompoz_runtime::Content;
use kompoz_runtime::kompozable_block;
use kompoz_ui::draw::Painter;
use kompoz_ui::input::KeyEvent;
use kompoz_ui::window::{
    ApplicationScope, FrameWindowScope, SingleWindowApplicationScope, Window, WindowBackdrop, WindowFrameStyle,
    WindowState,
};
use std::process::ExitCode;
use std::rc::Rc;

static ACTIVE_GPU: std::sync::Mutex<Option<(GpuApi, String)>> = std::sync::Mutex::new(None);

/// (stage 19) What draws the app now: the graphics API and the device's name (`(GpuApi::D3D11, "AMD Radeon RX 6600,
/// feature level 11_1")`) — the last window's renderer started —; none before the first starts. For an app's "about"
/// or diagnostics; `GpuApi::display_name` names the API for people.
pub fn active_gpu() -> Option<(GpuApi, String)> {
    ACTIVE_GPU.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(crate) fn set_active_gpu(api: GpuApi, device: String) {
    *ACTIVE_GPU.lock().unwrap_or_else(|e| e.into_inner()) = Some((api, device));
}

/// What the app is: its title, its id, its window's first size (dp, desktops only), how much of
/// what it downloads it keeps, the command line it was started with.
#[derive(Clone, PartialEq, Debug)]
pub struct AppConfig {
    pub title: String,
    /// Its id (reverse DNS: `dev.kompozr.showcase`), what the desktop knows its windows by and its packages are
    /// named for ([`system::app_id`](crate::system::app_id)); none: the program's name.
    pub id: Option<String>,
    pub width: Dp,
    pub height: Dp,
    /// Images AsyncImage downloaded are kept in the app's cache directory up to this size (the least recently used
    /// go first), for the next time and the next run; 0: not kept.
    pub image_disk_cache_bytes: u64,
    /// The program's arguments (the first its name): an address in them is a deep link.
    pub args: Vec<String>,
    /// Which GPU draws where there are two (`KOMPOZ_GPU_PRIORITY` instead).
    pub gpu_priority: GpuPriority,
    /// (stage 19) The graphics API it draws with where the platform has several (Windows: Vulkan or Direct3D 11;
    /// Auto, the platform's order). `KOMPOZ_GPU` overrides it, a package built for one backend sets it.
    pub gpu_backend: GpuBackend,
    /// (stage 19) What happens when that backend can't be had: the platform's order instead (Auto), or the app
    /// doesn't start (Fail).
    pub gpu_fallback: GpuFallback,
    /// (stage 19) A single instance: launched again while it runs, the new process hands its command line to this
    /// one and ends ([`single_instance`](crate::single_instance)).
    pub single_instance: bool,
}

impl AppConfig {
    /// "KompozR"'s, 480 by 800 dp, a 64 MB image cache, the process's arguments.
    pub fn new(title: impl Into<String>) -> AppConfig {
        AppConfig {
            title: title.into(),
            id: None,
            width: Dp(480.0),
            height: Dp(800.0),
            image_disk_cache_bytes: 64 << 20,
            args: std::env::args().collect(),
            gpu_priority: GpuPriority::Auto,
            gpu_backend: GpuBackend::Auto,
            gpu_fallback: GpuFallback::Auto,
            single_instance: false,
        }
    }
}

/// What an app composes: its main window's content (`App::run`: closing that window ends the app), or a
/// composition without a window of its own (`application { }`: its `Window`s and `Tray`s; it ends with
/// `exit_application` or when nothing is left in it).
#[derive(Clone)]
pub enum AppContent {
    Window(Rc<dyn Content>),
    Application(Rc<dyn Fn(&ApplicationScope)>),
}

impl AppContent {
    /// The app's root core for it on `platform` (not started).
    pub fn core<P: Platform>(&self, platform: P, config: &AppConfig) -> AppCore<P> {
        match self {
            AppContent::Window(content) => AppCore::new(platform, config.clone(), content.clone()),
            AppContent::Application(content) => AppCore::application(platform, config.clone(), content.clone()),
        }
    }
}

/// A display platform's entry point: runs the app on it until it quits (what the program returns), or none if it
/// can't run here (no display: the next is tried).
pub type DisplayPlatformRun = fn(&AppConfig, AppContent) -> Option<ExitCode>;

/// A display platform built in.
#[derive(Clone, Copy, Debug)]
pub struct DisplayPlatform {
    /// What `KOMPOZ_PLATFORM` names it ("wayland", "x11").
    pub name: &'static str,
    pub run: DisplayPlatformRun,
}

/// The display platforms built in, tried in this order when the app isn't headless (a Wayland
/// session's, then X11's; Win32 on Windows).
#[cfg(target_os = "linux")]
pub const DISPLAY_PLATFORMS: &[DisplayPlatform] = &[crate::linux::wayland::PLATFORM, crate::linux::x11::PLATFORM];
#[cfg(windows)]
pub const DISPLAY_PLATFORMS: &[DisplayPlatform] = &[crate::windows::PLATFORM];
#[cfg(target_os = "macos")]
pub const DISPLAY_PLATFORMS: &[DisplayPlatform] = &[crate::macos::PLATFORM];
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub const DISPLAY_PLATFORMS: &[DisplayPlatform] = &[crate::web::PLATFORM];
#[cfg(not(any(
    target_os = "linux",
    windows,
    target_os = "macos",
    all(target_family = "wasm", target_os = "unknown")
)))]
pub const DISPLAY_PLATFORMS: &[DisplayPlatform] = &[];

/// A KompozR app: `App::new(title).size(w, h).run(content)`.
#[derive(Clone, PartialEq, Debug)]
pub struct App {
    config: AppConfig,
}

impl App {
    /// An app titled `title` (its window's, its cache directory's name).
    /// Made on the program's main thread, it makes that thread the UI thread (the one states are read on without
    /// the lock: [`set_ui_thread`](kompoz_runtime::set_ui_thread)) before anything of the app's runs.
    pub fn new(title: impl Into<String>) -> App {
        kompoz_runtime::set_ui_thread();
        App { config: AppConfig::new(title) }
    }

    /// Its id (reverse DNS: `dev.kompozr.showcase`): what the desktop knows its windows by — Wayland's app_id, X11's
    /// WM_CLASS (its class; the program's name its instance), Windows' AppUserModelID (the taskbar's group), the
    /// macOS log's subsystem — and what its packages are named for (`cargo xtask package`: the desktop entry, its
    /// `StartupWMClass`, the Flatpak, the bundle's identifier), so that the desktop finds its icon and name for its
    /// windows. `kompoz::app_id!()` is the crate's own (Cargo.toml's `[package.metadata.kompoz] id`, else the
    /// package's name). Without one: the program's name. A Flatpak's sandbox (`FLATPAK_ID`) and `KOMPOZ_APP_ID`
    /// come before it.
    pub fn id(mut self, id: impl Into<String>) -> App {
        self.config.id = Some(id.into());
        self
    }

    /// (stage 20) Its own icon: what the system services show of the app where the system knows no icon of its own
    /// for it — its notifications on Linux run from its build folder (`cargo run`, no icon installed under its id),
    /// Windows' of an unpackaged app —, from its start, with no window (an app started in the background, its tray
    /// icon only) and before any is drawn. It comes before a `Window`'s `icon` and a `Tray`'s, which are the app's
    /// where it gives none ([`kompoz_ui::window::app_icon`]); it isn't a window's (each window's is its `icon`).
    /// Painted at a notification's size by the app's renderer as it starts; [`icon_bytes`](App::icon_bytes) has it
    /// at once. `application(icon = …)` gives it too.
    pub fn icon(self, icon: Rc<dyn Painter>) -> App {
        kompoz_ui::window::set_app_icon_painter(kompoz_ui::window::AppIconSource::Explicit, 0, Some(icon));
        self
    }

    /// (stage 20) Its own icon, as [`icon`](App::icon), from an image file's bytes (a PNG: `kompoz::app_icon!()`'s,
    /// the icon its manifest declares for its packages, embedded at build time): decoded now, so that it is there
    /// before the app's renderer (a notification sent at once has it). Bytes that aren't a picture (an empty
    /// `app_icon!()`: the manifest declares none) give none.
    pub fn icon_bytes(self, bytes: &[u8]) -> App {
        if let Some(icon) = app_icon::decoded(bytes) {
            // (a painter given before goes first: its pixels are replaced, not taken away after)
            kompoz_ui::window::set_app_icon_painter(kompoz_ui::window::AppIconSource::Explicit, 0, None);
            crate::system::set_app_icon(Some(icon));
        }
        self
    }

    /// Its window's first size (desktops).
    pub fn size(mut self, width: Dp, height: Dp) -> App {
        self.config.width = width;
        self.config.height = height;
        self
    }

    /// How much of the images it downloads it keeps (0: none).
    pub fn image_disk_cache_bytes(mut self, bytes: u64) -> App {
        self.config.image_disk_cache_bytes = bytes;
        self
    }

    /// The program's arguments instead of the process's (the first its name).
    pub fn args(mut self, args: Vec<String>) -> App {
        self.config.args = args;
        self
    }

    /// Which GPU draws where there are two (Auto, the screen's, else the
    /// integrated one; Integrated; Discrete, else the integrated one). `KOMPOZ_GPU_PRIORITY=auto|integrated|discrete`
    /// overrides it, `KOMPOZ_GPU_DEVICE` both.
    pub fn gpu_priority(mut self, priority: GpuPriority) -> App {
        self.config.gpu_priority = priority;
        self
    }

    /// (stage 19) The graphics API the app draws with where its platform has several — Windows: `Vulkan`,
    /// `Direct3D11`, `Software` (WARP, then lavapipe) or `Auto` (the default: Vulkan on a GPU with a Vulkan driver,
    /// else Direct3D 11, on a GPU or else WARP, then lavapipe) — and what happens if it can't be had: the platform's
    /// order instead (`GpuFallback::Auto`, the default) or the app doesn't start (`GpuFallback::Fail`). Elsewhere the
    /// platform's one API draws whatever is asked (`Software`: its CPU driver, where it has one). `KOMPOZ_GPU`
    /// (`vulkan`, `d3d11`, `software`, `auto`) overrides it; a package built with `cargo xtask windows-dist
    /// --gpu-backend` sets it.
    pub fn gpu_backend(mut self, backend: GpuBackend, fallback: GpuFallback) -> App {
        self.config.gpu_backend = backend;
        self.config.gpu_fallback = fallback;
        self
    }

    /// (stage 19) Runs as a single instance (Electron's `requestSingleInstanceLock`): launched again while it runs,
    /// the new process hands its arguments, the directory it was started in and its activation token to this one and
    /// ends (exit code 0) before opening a window; this one hears it through
    /// [`SecondInstanceHandler`](kompoz_ui::single_instance::SecondInstanceHandler), its window brought to the front
    /// first. The app is known by its [`id`](App::id) (one per user and session). Not on the web; on Android the
    /// activity's `launchMode` decides (each new intent is a second instance). (stage 20) On the headless platform
    /// each run is its own, unless `KOMPOZ_HEADLESS_SINGLE_INSTANCE=<group>` names a group: the headless runs of that
    /// group are then a single instance among themselves (a test of the handover), never handing a launch to the
    /// app running on the display, nor to another group's runs. See [`single_instance`](crate::single_instance).
    pub fn single_instance(mut self, single_instance: bool) -> App {
        self.config.single_instance = single_instance;
        self
    }

    /// (stage 20) Registers a KompozR library explicitly: its installers are called as those of a library the
    /// program links are ([`kompoz_platform_sys::library`](mod@kompoz_platform_sys::library)). The fallback for a program where the linker gathers
    /// none (a static library handed to another linker, a target without one of the object formats) and for tests;
    /// a library the app uses is linked and registered by itself, and one it only added is anchored by
    /// [`link_libraries!`](crate::link_libraries) (the umbrella `kompoz` anchors its own). A library of a name
    /// already there is left as it is; one added after its platform started has its hooks run now.
    pub fn library(self, library: kompoz_platform_sys::library::Library) -> App {
        kompoz_platform_sys::library::add(library);
        self
    }

    pub fn config(&self) -> &AppConfig {
        &self.config
    }

    /// Runs the app until it quits; what the program returns: headless with `KOMPOZ_HEADLESS=1`, else
    /// on the display platforms built in, in order (`KOMPOZ_PLATFORM=x11` and the like: that one only), the first
    /// that can run here. On the web it returns as the app starts (the page runs it on: [`web`](crate::web)).
    pub fn run(self, content: impl Content + 'static) -> ExitCode {
        self.run_content(AppContent::Window(Rc::new(content)))
    }

    /// Runs the app as Compose Desktop's `application { }` does: `content` composed without a window of its own,
    /// given the app's scope (`exit_application`), its `Window`s and `Tray`s shown; until it exits or nothing is
    /// left in it. What the program returns.
    pub fn application(self, content: impl Fn(&ApplicationScope) + 'static) -> ExitCode {
        self.run_content(AppContent::Application(Rc::new(content)))
    }

    /// Runs `content` as [`run`](App::run) does (headless, or on the first display platform that can); what a
    /// library's entry hook runs instead where it says so ([`backend::set_entry_hook`](crate::backend::set_entry_hook):
    /// kompoz-preview's preview where `KOMPOZ_PREVIEW` names one).
    pub fn run_content(self, content: AppContent) -> ExitCode {
        // (the thread the app runs on is the UI thread: `App::new`'s already, unless the app was made elsewhere)
        kompoz_runtime::set_ui_thread();
        // (the app's id first: a preview shows as its app does)
        crate::system::set_app_id(self.config.id.as_deref());
        crate::system::set_app_name(&self.config.title);
        // (stage 20: the KompozR libraries' register hooks, once per process: kompoz_platform_sys::library)
        kompoz_platform_sys::library::register_libraries();
        // (stage 16 T1, stage 20) What a library runs instead of the app (kompoz-preview's: a preview, or the
        // previews listed or drawn), or the app.
        let instead = match crate::backend::entry_hook() {
            Some(hook) => hook(&self.config),
            None => {
                if ["KOMPOZ_PREVIEW", "KOMPOZ_PREVIEW_LIST", "KOMPOZ_PREVIEW_RENDER"]
                    .iter()
                    .any(|v| kompoz_runtime::environment::var(v).is_some_and(|v| !v.trim().is_empty()))
                {
                    log(
                        "kompoz: KOMPOZ_PREVIEW…: previews need kompoz-preview linked (the umbrella's `kompoz`, or kompoz_platform::link_libraries!(kompoz_preview)); the app runs",
                    );
                }
                None
            }
        };
        let (config, content) = match instead {
            Some(Ok((config, preview))) => (config, preview),
            Some(Err(code)) => return code,
            None => (self.config, content),
        };
        App { config }.run_now(content)
    }

    /// Runs `content` as it is (no preview instead).
    fn run_now(self, content: AppContent) -> ExitCode {
        let headless = crate::headless::headless_requested();
        // (stage 19) Another launch of the app runs: this one handed to it, nothing opened. (stage 20) A headless
        // run claims a name of its own group's (`KOMPOZ_HEADLESS_SINGLE_INSTANCE`), never the app's: it never hands
        // its command line to the user's running app, nor a test's to another test's run; none named: its own.
        let group = headless.then(|| kompoz_runtime::environment::var("KOMPOZ_HEADLESS_SINGLE_INSTANCE")).flatten();
        if self.config.single_instance
            && !cfg!(target_os = "android")
            && let Some(name) =
                crate::single_instance::instance_name(&crate::system::app_id(), headless, group.as_deref())
            && crate::single_instance::claim(&name, &self.config.args) == crate::single_instance::Claim::HandedOver
        {
            return ExitCode::SUCCESS;
        }
        if headless {
            return crate::headless::run_headless(&self.config, content);
        }
        let only = kompoz_runtime::environment::var("KOMPOZ_PLATFORM").filter(|p| !p.is_empty());
        if DISPLAY_PLATFORMS.is_empty() {
            log("kompoz: no display platform built in (KOMPOZ_HEADLESS=1 runs the app without a window)");
            return ExitCode::FAILURE;
        }
        for platform in DISPLAY_PLATFORMS {
            if only.as_deref().is_some_and(|o| o != platform.name) {
                continue;
            }
            if let Some(code) = (platform.run)(&self.config, content.clone()) {
                return code;
            }
        }
        let names: Vec<&str> = DISPLAY_PLATFORMS.iter().map(|p| p.name).collect();
        log(&format!(
            "kompoz: no display to run on ({}{}; or KOMPOZ_HEADLESS=1)",
            names.join(", "),
            only.map(|o| format!(", KOMPOZ_PLATFORM={o}")).unwrap_or_default()
        ));
        ExitCode::FAILURE
    }
}

/// What `single_window_application` composes in the app's scope: its one `Window`, closed by `exit_application`
/// (a test's headless run composes the same; not Kotlin's: the platform's entry module is).
#[allow(clippy::too_many_arguments)]
pub fn single_window_content(
    state: WindowState,
    visible: bool,
    title: String,
    icon: Option<Rc<dyn Painter>>,
    undecorated: bool,
    transparent: bool,
    resizable: bool,
    enabled: bool,
    focusable: bool,
    always_on_top: bool,
    backdrop: WindowBackdrop,
    frame_style: WindowFrameStyle,
    on_preview_key_event: Rc<dyn Fn(&KeyEvent) -> bool>,
    on_key_event: Rc<dyn Fn(&KeyEvent) -> bool>,
    content: Rc<dyn Fn(&SingleWindowApplicationScope)>,
) -> impl Fn(&ApplicationScope) + 'static {
    move |app: &ApplicationScope| {
        let (state, title, icon, style) = (state.clone(), title.clone(), icon.clone(), frame_style.clone());
        let (preview, after, content) = (on_preview_key_event.clone(), on_key_event.clone(), content.clone());
        let (closer, scope) = (app.clone(), app.clone());
        kompozable_block!({
            Window(
                on_close_request = move || closer.exit_application(),
                state = state,
                visible = visible,
                title = title,
                icon = icon,
                undecorated = undecorated,
                transparent = transparent,
                resizable = resizable,
                enabled = enabled,
                focusable = focusable,
                always_on_top = always_on_top,
                backdrop = backdrop,
                frame_style = style,
                on_preview_key_event = move |e: &KeyEvent| preview(e),
                on_key_event = move |e: &KeyEvent| after(e),
                content = move |frame: &FrameWindowScope| {
                    content(&SingleWindowApplicationScope::new(scope.clone(), frame.clone()));
                },
            );
        });
    }
}
