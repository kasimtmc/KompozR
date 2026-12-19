//! KompozR's platform on Windows: its windows Win32 windows with the system's frame (DWM's
//! caption in the app's dark or light theme, Mica behind it where Windows 11 has it, round corners), drawn into
//! with Vulkan (`VK_KHR_win32_surface`; lavapipe beside the program where there is no Vulkan device: kompoz-gpu's
//! software fallback) at each monitor's DPI (per-monitor v2: a window moved to another monitor resized to it, its
//! scale with it; `KOMPOZ_SCALE` instead), its frames on the display's beat (the present waits for it; the refresh
//! rate from the monitor's display settings, read again as the window moves and the displays change), drawn while
//! Windows resizes or moves it in its own loop (a timer of the window's steps the app meanwhile); the mouse with its
//! capture, its leaving and a precision touchpad's fractional wheel; the keyboard as Compose's keys (`keyboard`:
//! scan codes, left and right, AltGr) and what it types (WM_CHAR, its surrogate pairs and dead keys); the cursors;
//! the clipboard both ways, lazily (`clipboard`: text, HTML, PNG and bitmaps, files, the app's own types);
//! links opened by the shell; the display kept on; the media devices looked for; errors shown in a message box.
//!
//! All the app's windows share the UI thread's message loop (the main one and each `Window`'s: [`Win32Window`],
//! each a Win32 window and a Vulkan device of its own): one wait (`event_loop`: the thread's messages, the hosts'
//! wake event, a high-resolution timer for what is due), the events of each window handed to its core. A hidden
//! window of the platform's own owns the clipboard and hears the system's broadcasts (the theme, the devices, the
//! session ending), whatever windows the app has.
//!
//! The process: per-monitor DPI aware (also from the program's manifest: [`build`](crate::build)), its log lines to
//! its standard error (a GUI program's to the console it was started from, `AttachConsole`) and to the debugger
//! (`OutputDebugStringW`), Ctrl+C in that console a quit (the app writes its state on the way out), and the session
//! ending too. Images from http URLs come through WinHTTP (`http`).
//!
//! The input methods (`input_method`): TSF's text services through a text store of the focused field's where TSF
//! can be activated, IMM32's input methods otherwise (`KOMPOZ_WIN_IME=imm32`: always) — their composition drawn in
//! the field, their requests (reconversion, the text around, where characters are) answered, the field's input
//! scopes told.
//!
//! Screen readers and other UI Automation clients (Narrator, NVDA, the touch keyboard) read each window's semantics
//! tree through its providers (`uia_bridge`, `uia`'s model: control types, properties, patterns — a field's text
//! and its ranges too —, the tree's changes as events), at the AT-SPI bridge's parity; `KOMPOZ_UIA=0` turns them
//! off.
//!
//! Drags in and out through OLE (`ole`, its formats the clipboard's: `formats`): drop targets answered by the app,
//! read lazily; the app's drags out by DoDragDrop with their image.
//!
//! Pens and touch screens through WM_POINTER (`pointer`): fingers by their ids, each frame of theirs one move of all
//! with the positions they passed through, cancels; a pen's pressure, eraser, barrel button and hovering, its hover
//! icon; the mouse messages Windows makes of them left out. A precision touchpad's pinches and pans through
//! DirectManipulation (`manipulation`: Compose's trackpad pinch and pan events; the mouse's wheel and Ctrl+wheel as
//! they were).
//!
//! The desktop's services (`desktop`, `settings`, `wallpaper`): the apps' light or dark theme (the captions with
//! it), the accent color and the wallpaper's colors as the dynamic palettes, the system's text size, high contrast,
//! the animations turned off, the mouse's and the caret's settings — from the registry and the system's
//! parameters, followed as they change; the language and the time zone read again as they change.
//!
//! The windows' frames (`frame`, `window`): DWM's caption by default (in the system's theme, Mica, round corners, a
//! `Window`'s menu bar as Windows' own menu with its shortcuts as accelerators: `menus`), KompozR's own title bar with
//! `KOMPOZ_DECORATIONS=kompoz` (Windows 11's caption drawn by the app; WM_NCCALCSIZE and WM_NCHITTEST: Windows'
//! moving, sizing, snapping and snap layouts), none for an undecorated window (Compose Desktop's inner resizing
//! edges), a transparent window layered (its frames' pixels shown by `UpdateLayeredWindow`).
//!
//! The app's windows (`window`): each `Window` a top-level window of its own with its own taskbar button and icons
//! (the picture at the sizes Windows shows at the window's DPI), its state followed both ways — moved, sized,
//! maximized, minimized, full screen and back by the user or by Windows, and by the app —, its close button its close
//! request, brought to the front as its state asks; aligned windows placed in their monitor's work area (the taskbar
//! left out: `Platform::screen_area`), positions on the virtual screen (from the primary monitor's top left).
//!
//! The tray (`tray`, `notification_area`): each tray icon an icon of the taskbar's notification area
//! (`Shell_NotifyIconW`), its picture at the taskbar's DPI, its tooltip, its menu a popup menu (a right click), its
//! `on_action` a double click, as Compose Desktop's on Windows; notifications its balloons (toasts on Windows 10 and
//! 11), a click on one the tray icon's `on_action`. A tray icon's panel (`Window(popup = …)`): a `WS_POPUP` tool
//! window, topmost, in the work area at the click's point (the taskbar's edge), the foreground window as the mouse
//! comes over it with `focus_on_hover`.

mod authentication;
mod camera;
mod clipboard;
// (stage 19 E) The secret store: the Credential Manager.
mod credentials;
mod desktop;
mod event_loop;
pub mod file_dialog;
mod file_filters;
mod formats;
mod frame;
// (kompoz-platform-sys's: the KompozR libraries' Windows backends fetch with it too)
pub use kompoz_platform_sys::windows::http;
mod images;
mod ime;
mod imm;
mod input_method;
mod keyboard;
mod manipulation;
pub mod media_control;
mod media_decoder;
mod media_decoder_pack;
mod media_effect;
pub mod media_player;
mod media_proxy;
mod media_sound_decoder;
mod media_video_tap;
mod menus;
mod native_layer;
mod notification_area;
mod ole;
mod pointer;
mod settings;
pub(crate) mod shell;
pub(crate) mod single_instance;
mod sound_output;
// (stage 19) The storage volumes: the logical drives.
pub mod storage_volumes;
pub mod sys;
mod toast_xml;
mod toasts;
mod tray;
mod tsf;
mod uia;
mod uia_bridge;
mod vulkan;
mod wallpaper;
mod webview;
mod window;

pub use ole::drop_target;
pub use uia_bridge::root_provider as uia_root_provider;
pub use window::Win32Window;

use self::event_loop::EventLoop;
use self::window::{Shared, WindowState};
use crate::app::{AppConfig, AppContent, AppWindows, DisplayPlatform, Event};
use crate::system::{log, set_log_sink};
use kompoz_ui::window::{WindowId, WindowRequest};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::process::ExitCode;
use std::rc::Rc;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Windows among the display platforms ([`DISPLAY_PLATFORMS`](crate::app::DISPLAY_PLATFORMS)).
pub const PLATFORM: DisplayPlatform = DisplayPlatform { name: "windows", run };

/// The platform's clock: ns since the process first asked (Windows' performance counter, as std's `Instant`).
pub fn now() -> i64 {
    static ORIGIN: OnceLock<Instant> = OnceLock::new();
    ORIGIN.get_or_init(Instant::now).elapsed().as_nanos() as i64
}

/// A log line to standard error (where there is one) and to the debugger.
fn log_line(message: &str) {
    eprintln!("{message}");
    sys::debug_output(message);
}

/// The process's AppUserModelID, the app's id (before its first window): what the taskbar groups its windows by and
/// pins them as, the id a shortcut of its package names. Windows takes at most 128 characters, no spaces.
fn set_app_user_model_id(id: &str) {
    let id: String = id.chars().filter(|c| !c.is_whitespace()).take(128).collect();
    if id.is_empty() {
        return;
    }
    if let Err(e) = sys::set_app_user_model_id(&id) {
        log(&format!("kompoz: the app's AppUserModelID {id}: {e}"));
    }
}

/// The app on Windows until it quits (what the program returns), or none where it can't run: no
/// window class, no event, no timer. Its windows share the thread's loop: the root core's (the main window's, or the
/// app's composition's without one) and each `Window`'s.
fn run(config: &AppConfig, content: AppContent) -> Option<ExitCode> {
    sys::attach_parent_console();
    set_log_sink(Some(log_line));
    set_app_user_model_id(&crate::system::app_id());
    let app_id = match content {
        AppContent::Application(_) => WindowId::APPLICATION,
        AppContent::Window(_) => WindowId::MAIN,
    };
    let shared = match Shared::connect(app_id) {
        Ok(shared) => shared,
        Err(why) => {
            log(&format!("kompoz: Windows: {why}"));
            return None;
        }
    };
    // (The WebView's engine: WebView2, over this thread's windows.)
    webview::install();
    // (The media player's engine: Media Foundation's media engine.)
    media_player::install_media_engine();
    // (stage 17 V6b: the system's media controls: System Media Transport Controls.)
    media_control::install_media_control();
    // (stage 19 E: the secret store: the Credential Manager.)
    credentials::install();
    // (stage 19: the storage volumes: the logical drives.)
    storage_volumes::install();
    // (stage 19: folders watched, the Known Folders, Explorer and the handlers with their answer.)
    shell::install();
    // (stage 19: the pictures our decoders lack decoded by WIC, smaller as they decode.)
    crate::image_loader::set_fallback_decoder(Some(images::decode));
    // (stage 20: the KompozR libraries' installers — each linked or added library's start hook, after the
    // platform's own services, before the first window: kompoz_platform_sys::library)
    kompoz_platform_sys::library::start_libraries(kompoz_platform_sys::library::Start::new(
        kompoz_platform_sys::library::PlatformKind::Windows,
    ));
    let root = content.core(Win32Window::new(&shared, app_id), config);
    let make = {
        let shared = shared.clone();
        Box::new(move |r: &WindowRequest| Some(Win32Window::new(&shared, r.id())))
    };
    let looping = Rc::new(Loop {
        windows: RefCell::new(AppWindows::new(root, make)),
        need_frame: RefCell::new(HashMap::new()),
        busy: RefCell::new(HashMap::new()),
        wake_at: RefCell::new(HashMap::new()),
        done: Cell::new(false),
        ended: Cell::new(false),
    });
    if !looping.windows.borrow_mut().start() {
        webview::uninstall();
        kompoz_platform_sys::library::stop_libraries(kompoz_platform_sys::library::PlatformKind::Windows);
        shared.close();
        return Some(ExitCode::FAILURE);
    }
    // (Windows' own loops — a window resized or moved, its system menu — step the app from a timer of theirs; the
    // session ending ends it at once: Windows ends the process after WM_ENDSESSION.)
    let stepper: Rc<dyn Fn(StepKind)> = {
        let (looping, shared) = (Rc::downgrade(&looping), Rc::downgrade(&shared));
        Rc::new(move |kind| {
            let (Some(looping), Some(shared)) = (looping.upgrade(), shared.upgrade()) else { return };
            match kind {
                StepKind::Frame => {
                    let _ = looping.step(&shared);
                }
                StepKind::End => looping.end(),
            }
        })
    };
    shared.set_stepper(Some(stepper));
    looping.run(&shared);
    shared.set_stepper(None);
    looping.end();
    drop(looping); // (the windows and their devices before the platform's own window)
    webview::uninstall();
    kompoz_platform_sys::library::stop_libraries(kompoz_platform_sys::library::PlatformKind::Windows);
    shared.close();
    Some(ExitCode::SUCCESS)
}

/// What the platform's windows ask of the loop from inside Windows' own loops.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StepKind {
    /// What came handed to the cores and the frames that are due drawn (a modal loop's timer, a resize).
    Frame,
    /// The session ends: the app's state written, its windows closed, now.
    End,
}

/// What one step of the loop says.
#[derive(PartialEq)]
enum Step {
    /// The app is done.
    Quit,
    /// Nothing until a message, a wake, or this long (none: the cores' deadline alone).
    Wait(Option<Duration>),
    /// Frames were drawn: on at once.
    Again,
}

/// The loop's state: the app's cores, which windows want a frame, which are busy.
struct Loop {
    windows: RefCell<AppWindows<Win32Window>>,
    need_frame: RefCell<HashMap<WindowId, bool>>,
    busy: RefCell<HashMap<WindowId, bool>>,
    /// When each window's core wants its next frame (its animations', its delays': `Next::wake_at` of its last
    /// frame), kept until it draws again — a window that didn't draw this step still waits for its own.
    wake_at: RefCell<HashMap<WindowId, Option<i64>>>,
    /// The loop is to stop.
    done: Cell<bool>,
    /// The app's end done (its state written).
    ended: Cell<bool>,
}

impl Loop {
    /// Until the app is done: the thread's messages dispatched (each window's become its events), then a step, then
    /// the wait it asks for.
    fn run(&self, shared: &Shared) {
        loop {
            while let Some(message) = sys::peek_message() {
                if message.id() == ::windows::Win32::UI::WindowsAndMessaging::WM_QUIT {
                    self.done.set(true);
                }
                // (A key a text service eats is its own: not translated, not the window's. A menu bar's shortcut is
                // its item's command.)
                if tsf::keystroke(&message) || shared.translate_accelerator(&message) {
                    sys::resume_panic();
                    continue;
                }
                sys::dispatch(&message);
                // (A move took the app's drag out of its window: stepped now, what came after it left queued for
                // OLE's loop.)
                if shared.take_step_first() {
                    break;
                }
            }
            sys::resume_panic();
            if self.done.get() {
                break;
            }
            let step = self.step(shared);
            // (A drag the step handed to OLE runs now, out of it: its modal loop steps the app.)
            if step != Step::Quit && shared.run_drag() {
                sys::resume_panic();
                continue;
            }
            match step {
                Step::Quit => break,
                Step::Again => continue,
                Step::Wait(timeout) => shared.wait(timeout),
            }
        }
    }

    /// The events gathered handed to the cores of their windows, the windows synced with their requests, then a
    /// frame of each window that wants one — the pause until the earliest is due the hosts' for work between
    /// frames, and what comes meanwhile handled before it — (Linux's loops). Re-entered from a modal
    /// loop while a step runs: nothing (the step going on finishes it).
    fn step(&self, shared: &Shared) -> Step {
        if self.done.get() {
            return Step::Quit;
        }
        let Ok(mut windows) = self.windows.try_borrow_mut() else { return Step::Again };
        let mut need_frame = self.need_frame.borrow_mut();
        let mut busy = self.busy.borrow_mut();
        let mut quit = false;
        let mut typed = Vec::new();
        for (id, e) in shared.take_events() {
            quit |= e == Event::Quit;
            if matches!(
                e,
                Event::Text(_)
                    | Event::Preedit { .. }
                    | Event::DeleteSurroundingText { .. }
                    | Event::SetSelection { .. }
            ) && !typed.contains(&id)
            {
                typed.push(id);
            }
            windows.handle(id, &e);
            need_frame.insert(id, true);
        }
        for id in typed {
            // (The input method told the field as the typing left it: what the core took of it.)
            let state = windows.core(id).and_then(|c| c.host()).and_then(|h| h.text_input_service().session_state());
            shared.answer_input_method(id, state);
        }
        if quit {
            self.done.set(true);
            return Step::Quit;
        }
        windows.sync();
        let wanted: Vec<WindowId> = windows
            .ids()
            .into_iter()
            .filter(|id| {
                *need_frame.get(id).unwrap_or(&true)
                    || *busy.get(id).unwrap_or(&false)
                    || windows.core(*id).is_some_and(|c| c.scripted())
            })
            .collect();
        if wanted.is_empty() {
            if windows.quitting() {
                self.done.set(true);
                return Step::Quit;
            }
            return Step::Wait(None);
        }
        let due = wanted.iter().filter_map(|&id| windows.core(id).and_then(|c| c.frame_due())).min();
        if let Some(due) = due {
            let at = now();
            if at < due {
                for core in windows.cores_mut() {
                    core.idle(due - at);
                }
                let at = now();
                if at < due {
                    return Step::Wait(Some(Duration::from_nanos((due - at) as u64)));
                }
            }
        }
        let mut wakes = self.wake_at.borrow_mut();
        for id in wanted {
            need_frame.insert(id, false);
            let Some(core) = windows.core_mut(id) else { continue };
            let next = core.frame(None);
            quit |= next.quit;
            busy.insert(id, next.busy);
            wakes.insert(id, if next.busy { None } else { next.wake_at });
        }
        windows.sync();
        if quit || windows.quitting() {
            self.done.set(true);
            return Step::Quit;
        }
        // (The windows gone forgotten; the earliest of the others' — those that drew now and those that didn't.)
        let ids = windows.ids();
        wakes.retain(|id, _| ids.contains(id));
        busy.retain(|id, _| ids.contains(id));
        let wake_at = wakes.values().flatten().min().copied();
        let any_busy = busy.values().any(|b| *b);
        shared.event_loop().set_deadline(if any_busy { None } else { wake_at });
        Step::Again
    }

    /// The app ended: its windows closed, its tray icons gone, its state written. Once.
    fn end(&self) {
        self.done.set(true);
        if !self.ended.get()
            && let Ok(mut windows) = self.windows.try_borrow_mut()
        {
            self.ended.set(true);
            windows.quit();
        }
    }
}

/// The events the windows' procedures gathered and those of the platform's own (`routed`), for the loop, by window
/// (the root's: `app`).
fn route(windows: &[Rc<WindowState>], routed: Vec<(Route, Event)>, app: WindowId) -> Vec<(WindowId, Event)> {
    let mut out = Vec::new();
    for (route, e) in routed {
        match route {
            Route::App => out.push((app, e)),
            Route::All => out.extend(windows.iter().map(|w| (w.id, e.clone()))),
        }
    }
    for w in windows {
        out.extend(w.take_events().into_iter().map(|e| (w.id, e)));
    }
    out
}

/// Where an event of the platform's own goes: the app's root core, every window's.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Route {
    App,
    All,
}

impl Shared {
    /// Up to `timeout` for a message, a wake or the cores' deadline: a wake
    /// (the hosts', the deadline) to every window; Ctrl+C a quit.
    fn wait(&self, timeout: Option<Duration>) {
        let ready = self.event_loop().wait(timeout, now);
        if ready.woken || ready.deadline {
            self.push(Route::All, Event::Wake);
        }
        if self.event_loop().take_quit_signal() {
            self.push(Route::App, Event::Quit);
        }
    }

    fn event_loop(&self) -> &EventLoop {
        &self.event_loop
    }
}
