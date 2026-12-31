//! What KompozR's platforms on a Linux desktop (Wayland, X11) take from the desktop alike: links opened with
//! `xdg-open`, the files a dropped `text/uri-list` names, the title bar's
//! buttons as the desktop lays them out, and the desktop's services ([`DesktopServices`]), each on a thread of its
//! own that wakes the platform's loop: the accent color, the light or dark preference, GNOME's window buttons and
//! the system's text size and GNOME's clock (the settings portal: [`portal`](super::portal)), the system's time zone
//! ([`zone_watch`](super::zone_watch)), (stage 20) the mouse's settings — the double click time, the drag threshold,
//! the cursor's blink — as the view configuration (GSettings' through the portal, KDE's kdeglobals followed, X11's
//! XSETTINGS as its platform tells them: [`pointer_settings`](super::pointer_settings)), the screen readers (AT-SPI:
//! [`atspi`](super::atspi)), the windows' menu bars
//! on a global menu ([`global_menu`](super::global_menu)); (stage 20 WP4c: the tray icons are the KompozR library
//! kompoz-tray's; stage 20 U2: the wallpaper's colors the library kompoz-wallpaper-color-scheme')
//! the screen saver held off over D-Bus,
//! a microphone and a camera ([`media`](super::media)).
//!
//! # How a platform runs them
//!
//! A platform owns one `DesktopServices` and passes its [`Platform`](crate::app::Platform) hooks on to it:
//!
//! ```text
//! // Platform::attach (the host made): started, its threads waking the platform's loop.
//! self.desktop.start(&config.title, self.event_loop.waker().as_fn());
//! // After each wait of the loop (woken or not): what the services told, as events for the app core.
//! for e in self.desktop.take_events() { core.handle(&e) }        // (or queued with the platform's own)
//! // Platform::metrics:
//! m.dark_theme = self.desktop.dark_theme();
//! m.font_scale = KOMPOZ_FONT_SCALE, else self.desktop.font_scale().unwrap_or(1.0);
//! m.title_bar = own_decorations.then(|| self.desktop.title_bar(maximized, can_minimize, can_maximize));
//! // Platform::metrics_updated (stage 20): the mouse's settings at the window's scale; (X11) the XSETTINGS
//! // manager's told as they change: `if self.desktop.set_xsettings(read) { MetricsChanged }`.
//! host.set_view_configuration(self.desktop.view_configuration(px_per_dp));
//! // Platform::handled, composed, wants_frames, media:
//! // (each for the window the call is for: its id; every window's tree is published, a frame each under the app)
//! fn handled(&mut self, host: &KompozHost, e: &Event) { self.desktop.handled(id, host, e) }
//! fn composed(&mut self, host: &KompozHost, redraw: bool, t: i64) {
//!     // (X11 only: Wayland holds the screen saver off with an idle inhibitor on its surface.)
//!     self.desktop.keep_screen_on(host.keep_screen_on(), &title);
//!     self.desktop.composed(id, host, redraw, t, window_in_points, points_per_px, &title);
//! }
//! fn wants_frames(&self) -> bool { self.desktop.wants_frames(id) }  // a frame more: the tree to publish
//! // A window closed or hidden: its tree gone from the screen readers.
//! self.desktop.window_closed(id);
//! fn media(&mut self, probe: bool) -> MediaInfo { self.desktop.media(probe, pointer, keyboard) }
//! // Before the loop goes: their threads ended.
//! self.desktop.stop();
//! ```

use super::atspi::{AtspiBridge, AtspiOptions, Window as AtspiWindow};
use super::dbus::Connection;
use super::global_menu::GlobalMenu;
use super::media::MediaDevices;
use super::pointer_settings::{self, KdeGlobals, PointerSettings};
use super::portal::{DesktopSettings, PortalOptions, Settings};
use super::zone_watch::ZoneWatch;
use crate::app::{Event, MenuBarShown, TitleBar, TrayMenuItem, WindowAction, WindowButton};
use crate::system::log;
use kompoz_graphics::Rect;
use kompoz_graphics::material_color::palettes::DynamicTonalPalette;
use kompoz_ui::KompozHost;
use kompoz_ui::media_query::{MediaInfo, PointerPrecision};
use kompoz_ui::platform::ViewConfiguration;
use kompoz_ui::window::WindowId;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

/// What a service on another thread calls as it learns something: the platform's loop woken (an
/// [`event_loop::Waker`](super::event_loop::Waker)'s [`as_fn`](super::event_loop::Waker::as_fn)).
pub type Notify = Arc<dyn Fn() + Send + Sync>;

/// (stage 20) Tells kompoz-ui, as a Linux desktop platform (Wayland, X11) starts (`started`) or stops, whether the
/// desktop keeps the dark or light theme as a setting of its own (`XDG_CURRENT_DESKTOP` naming Yurt:
/// `kompoz_ui::platform::is_dark_theme_system_setting`); false again once it stopped.
pub(crate) fn tell_system_settings(started: bool) {
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let keeps = started && kompoz_ui::platform::desktop_keeps_dark_theme(desktops.as_deref());
    kompoz_ui::platform::set_dark_theme_system_setting(keeps);
}

/// The title bar's buttons as GNOME's `button-layout` lays them out ("appmenu:minimize,maximize,close": those
/// before the colon at the start, those after it at the end; what the window manager can't do left out).
pub fn title_bar_from_layout(layout: &str, maximized: bool, can_minimize: bool, can_maximize: bool) -> TitleBar {
    let side = |names: &str| {
        names
            .split(',')
            .filter_map(|name| match name.trim() {
                "close" => Some(WindowButton::Close),
                "minimize" if can_minimize => Some(WindowButton::Minimize),
                "maximize" if can_maximize => Some(WindowButton::Maximize),
                _ => None,
            })
            .collect()
    };
    let (start, end) = layout.split_once(':').unwrap_or((layout, ""));
    TitleBar { start: side(start), end: side(end), maximized, ..TitleBar::default() }
}

/// The desktop's buttons where it doesn't say: Minimize, Maximize and Close at the end.
const DEFAULT_LAYOUT: &str = "appmenu:minimize,maximize,close";

/// Where each service is and whether it runs.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DesktopOptions {
    pub portal: PortalOptions,
    pub atspi: AtspiOptions,
    /// The session bus the windows' menu bars go to where the desktop has a global menu (none: drawn in the
    /// windows).
    pub global_menu: Option<String>,
    /// (stage 20) KDE's kdeglobals, read and followed for the mouse's settings (none: not KDE Plasma).
    pub kdeglobals: Option<KdeGlobalsOptions>,
}

/// (stage 20) Where KDE's kdeglobals are: the user's config directory (followed), the files to read (the most
/// important last).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct KdeGlobalsOptions {
    pub config_home: PathBuf,
    pub files: Vec<PathBuf>,
}

impl DesktopOptions {
    /// As the environment says.
    pub fn from_env() -> DesktopOptions {
        let current_desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
        let kdeglobals = pointer_settings::kde_desktop(&current_desktop)
            .then(pointer_settings::config_home)
            .flatten()
            .map(|config_home| {
                let dirs = std::env::var("XDG_CONFIG_DIRS").unwrap_or_default();
                KdeGlobalsOptions { files: pointer_settings::kdeglobals_files(&config_home, &dirs), config_home }
            });
        DesktopOptions {
            portal: PortalOptions::from_env(),
            atspi: AtspiOptions::from_env(),
            global_menu: super::dbus::session_bus_address(),
            kdeglobals,
        }
    }
}

/// What the services told since they were last asked.
#[derive(Default)]
struct Told {
    settings: AtomicBool,
    accessibility: AtomicBool,
    menus: AtomicBool,
    zone: AtomicBool,
}

/// A window's tree as the screen readers were last given it: whether the window has the focus, whether its tree
/// changed since, when it was published.
struct A11yWindow {
    focused: bool,
    dirty: bool,
    last: Option<i64>,
}

impl A11yWindow {
    fn new() -> A11yWindow {
        A11yWindow { focused: false, dirty: true, last: None }
    }
}

/// The desktop's services a Linux platform runs: see the module's documentation for the
/// hooks a platform passes on.
pub struct DesktopServices {
    told: Arc<Told>,
    settings: Option<DesktopSettings>,
    /// The settings as the app was last told them.
    known: Settings,
    /// (stage 20) KDE's kdeglobals followed (on KDE Plasma), the XSETTINGS manager's mouse settings (X11, as its
    /// platform tells them), the mouse's settings as the app was last told them.
    kde: bool,
    kdeglobals: Option<KdeGlobals>,
    /// (stage 20) KWin's configuration files (on KDE Plasma: what a title bar's double click does), the later over
    /// the earlier.
    kwinrc: Vec<std::path::PathBuf>,
    xsettings: Option<PointerSettings>,
    pointer: PointerSettings,
    a11y: Option<AtspiBridge>,
    /// Each window's tree as the screen readers were last given it.
    a11y_windows: HashMap<WindowId, A11yWindow>,
    global_menu: Option<GlobalMenu>,
    /// The session bus connection holding the screen saver off (closing it lets it go).
    screen_saver: Option<Connection>,
    media: MediaDevices,
    /// `/etc`'s zone files watched.
    zone_watch: Option<ZoneWatch>,
}

impl Default for DesktopServices {
    fn default() -> Self {
        DesktopServices::new()
    }
}

impl DesktopServices {
    /// None started yet.
    pub fn new() -> DesktopServices {
        DesktopServices {
            told: Arc::new(Told::default()),
            settings: None,
            known: Settings::default(),
            kde: false,
            kdeglobals: None,
            kwinrc: Vec::new(),
            xsettings: None,
            pointer: PointerSettings::default(),
            a11y: None,
            a11y_windows: HashMap::new(),
            global_menu: None,
            screen_saver: None,
            media: MediaDevices::default(),
            zone_watch: None,
        }
    }

    /// Started as the host is made (`Platform::attach`), for the app titled `title`, as the environment says;
    /// `wake` wakes the platform's loop.
    pub fn start(&mut self, title: &str, wake: Notify) {
        self.start_with(title, wake, DesktopOptions::from_env());
    }

    /// Started with these options (a test's buses).
    pub fn start_with(&mut self, title: &str, wake: Notify, options: DesktopOptions) {
        let notify = |flag: fn(&Told) -> &AtomicBool| -> Notify {
            let (told, wake) = (self.told.clone(), wake.clone());
            Arc::new(move || {
                flag(&told).store(true, Ordering::SeqCst);
                wake();
            })
        };
        self.settings = Some(DesktopSettings::new(notify(|t| &t.settings), options.portal));
        self.kde = options.kdeglobals.is_some();
        self.kwinrc = options
            .kdeglobals
            .as_ref()
            .map_or_else(Vec::new, |k| k.files.iter().map(|f| f.with_file_name("kwinrc")).collect());
        self.kdeglobals = options.kdeglobals.map(|k| KdeGlobals::new(k.config_home, k.files, notify(|t| &t.settings)));
        self.pointer = self.pointer_settings();
        self.a11y = Some(AtspiBridge::new(title, notify(|t| &t.accessibility), options.atspi));
        self.global_menu = Some(GlobalMenu::new(notify(|t| &t.menus), options.global_menu));
        self.zone_watch = ZoneWatch::new(std::path::Path::new("/etc"), notify(|t| &t.zone));
    }

    /// What they told since, as events for the app core: AccentChanged when the accent color changed,
    /// MetricsChanged when the light or dark preference, the window buttons or the text size did,
    /// AccessibilityRequest (an assistive technology's requests, or its wish for the tree), what the user did with
    /// the windows' menus on a global menu (MenuBarItem) and the global menu coming or going (MenuBarHostChanged).
    pub fn take_events(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        if self.told.settings.swap(false, Ordering::SeqCst)
            && let Some(settings) = &self.settings
        {
            let now = settings.settings();
            if now.accent != self.known.accent {
                events.push(Event::AccentChanged);
            }
            let pointer = self.pointer_settings_with(&now);
            if now.dark != self.known.dark
                || now.button_layout != self.known.button_layout
                || now.text_scaling_factor != self.known.text_scaling_factor
                || pointer != self.pointer
            {
                events.push(Event::MetricsChanged);
            }
            // (GNOME's clock: what the app's times are written by, heard by what shows them)
            if now.clock_24 != self.known.clock_24 {
                kompoz_runtime::environment::set_system_24_hour_format(now.clock_24);
            }
            self.known = now;
            self.pointer = pointer;
        }
        if self.told.zone.swap(false, Ordering::SeqCst) {
            // (found again as the system has it now; what shows times hears of it)
            kompoz_runtime::environment::set_system_time_zone(None);
        }
        if self.told.accessibility.swap(false, Ordering::SeqCst) {
            events.push(Event::AccessibilityRequest);
        }
        if self.told.menus.swap(false, Ordering::SeqCst)
            && let Some(menus) = &self.global_menu
        {
            events.extend(menus.take_actions());
        }
        events
    }

    /// `Platform::set_menu_bar` for window `window`: its menus exported to the desktop's global menu where there
    /// is one (a `com.canonical.AppMenu.Registrar` on the session bus: KDE's, Unity's) and the window can tell it
    /// (`can_export`: an X11 window, registered by its id `xid`; a Wayland window through KDE's appmenu protocol,
    /// told [`window_menu_address`](Self::window_menu_address) by its platform), else drawn in the window
    /// (Compose Desktop's Swing JMenuBar). `KOMPOZ_MENU_BAR=window` draws it in the window anyway.
    pub fn set_window_menu(
        &mut self,
        window: WindowId,
        menus: Option<&[TrayMenuItem]>,
        xid: Option<u32>,
        can_export: bool,
    ) -> MenuBarShown {
        let Some(global) = &self.global_menu else { return MenuBarShown::Drawn };
        let in_window = std::env::var("KOMPOZ_MENU_BAR").is_ok_and(|v| v.trim() == "window");
        if menus.is_none() || in_window || !can_export || !global.global_menu() {
            global.set_window_menu(window.0, None, None);
            return MenuBarShown::Drawn;
        }
        global.set_window_menu(window.0, menus, xid);
        MenuBarShown::Exported
    }

    /// Where window `window`'s menus are published on the session bus: the connection's name and the object's path
    /// (what KDE's appmenu protocol tells the compositor); none before the bus is connected.
    pub fn window_menu_address(&self, window: WindowId) -> Option<(String, String)> {
        let name = self.global_menu.as_ref()?.bus_name()?;
        Some((name, super::global_menu::window_menu_path(window.0)))
    }

    /// The desktop's accent color, as the app was last told it.
    pub fn accent(&self) -> Option<kompoz_graphics::Color> {
        self.known.accent
    }

    /// Whether the desktop prefers dark (the portal's color-scheme), as the app was last told.
    pub fn dark_theme(&self) -> bool {
        self.known.dark.unwrap_or(false)
    }

    /// GNOME's window buttons' layout ("appmenu:close"); none: the desktop doesn't say.
    pub fn button_layout(&self) -> Option<String> {
        self.known.button_layout.clone()
    }

    /// The system's text size (`text-scaling-factor`); none: the desktop doesn't say. (`KOMPOZ_FONT_SCALE`, where
    /// set, is the platform's to put first.)
    pub fn font_scale(&self) -> Option<f32> {
        self.known.text_scaling_factor
    }

    /// (stage 20) The mouse's settings as the desktop gives them (see [`PointerSettings::of_desktop`]), as the app
    /// was last told.
    pub fn pointer(&self) -> PointerSettings {
        self.pointer
    }

    /// (stage 20) The view configuration at `scale` px per dp, the mouse's settings in it:
    /// [`PointerSettings::view_configuration`] (`Platform::metrics_updated`).
    pub fn view_configuration(&self, scale: f32) -> ViewConfiguration {
        self.pointer.view_configuration(scale)
    }

    /// (stage 20) The XSETTINGS manager's mouse settings, as the X11 platform reads them (none: no manager): whether
    /// the mouse's settings changed with them (the platform's MetricsChanged to tell).
    pub fn set_xsettings(&mut self, xsettings: Option<PointerSettings>) -> bool {
        self.xsettings = xsettings;
        let now = self.pointer_settings();
        std::mem::replace(&mut self.pointer, now) != now
    }

    fn pointer_settings(&self) -> PointerSettings {
        self.pointer_settings_with(&self.known)
    }

    /// The mouse's settings with the portal's `portal` (what it says now, or as the app was told).
    fn pointer_settings_with(&self, portal: &Settings) -> PointerSettings {
        let kdeglobals = self.kdeglobals.as_ref().and_then(KdeGlobals::settings);
        PointerSettings::of_desktop(self.kde, kdeglobals, self.xsettings, portal.pointer)
    }

    /// (stage 20) What a title bar's double click does, as the desktop says (`Platform::caption_double_click`): on
    /// KDE Plasma KWin's `[Windows]` `TitlebarDoubleClickCommand` (read as it is asked), else GNOME's
    /// `action-double-click-titlebar` through the portal; maximizing or restoring the window where neither says.
    pub fn caption_double_click(&self) -> Option<WindowAction> {
        let kde = self.kde.then(|| {
            let mut command = None;
            for file in &self.kwinrc {
                if let Ok(text) = std::fs::read_to_string(file)
                    && let Some(c) = kwin_titlebar_double_click(&text)
                {
                    command = Some(c);
                }
            }
            command
        });
        let gnome = self.settings.as_ref().and_then(|s| s.settings().titlebar_double_click);
        caption_double_click_of(kde.flatten().as_deref(), gnome.as_deref())
    }

    /// The title bar KompozR draws, its buttons as the desktop lays them out (elsewhere Minimize, Maximize and
    /// Close at the end), those the window manager can do.
    pub fn title_bar(&self, maximized: bool, can_minimize: bool, can_maximize: bool) -> TitleBar {
        let layout = self.button_layout().unwrap_or_else(|| DEFAULT_LAYOUT.to_string());
        title_bar_from_layout(&layout, maximized, can_minimize, can_maximize)
    }

    /// `Platform::handled` for window `window`: the accent's palettes set, assistive
    /// technologies' requests for this window's nodes performed, the window's focus kept for the screen readers.
    pub fn handled(&mut self, window: WindowId, host: &KompozHost, event: &Event) {
        match event {
            Event::AccentChanged if self.settings.is_some() => {
                host.set_dynamic_tonal_palette(self.known.accent.map(DynamicTonalPalette::from_seed));
            }
            Event::AccessibilityRequest => {
                if let Some(a11y) = &self.a11y {
                    for r in a11y.take_requests(window.0) {
                        host.perform_semantics_action(r.id, r.action);
                    }
                }
            }
            Event::FocusGained | Event::FocusLost => {
                let w = self.a11y_windows.entry(window).or_insert_with(A11yWindow::new);
                w.focused = matches!(event, Event::FocusGained);
                w.dirty = true;
            }
            _ => {}
        }
    }

    /// `Platform::composed` for window `window` (each window's, its own tree): its semantics tree published to the
    /// screen readers as they ask for it (at once when they ask, else at most every 50 ms, 500 ms while the app is
    /// busy), `frame` where the window is (points), `px_to_points` its points per px, `title` its title.
    #[allow(clippy::too_many_arguments)]
    pub fn composed(
        &mut self,
        window: WindowId,
        host: &KompozHost,
        redraw: bool,
        frame_time: i64,
        frame: Rect,
        px_to_points: f32,
        title: &str,
    ) {
        let Some(a11y) = &self.a11y else { return };
        if !a11y.active() {
            return;
        }
        let w = self.a11y_windows.entry(window).or_insert_with(A11yWindow::new);
        let tree_requested = a11y.take_tree_request(window.0);
        w.dirty |= redraw || tree_requested || host.take_semantics_changed();
        let interval = if host.has_pending_work() { 500_000_000 } else { 50_000_000 };
        if w.dirty && (tree_requested || w.last.is_none_or(|t| frame_time - t > interval)) {
            w.last = Some(frame_time);
            w.dirty = false;
            let at = AtspiWindow {
                x: frame.left,
                y: frame.top,
                width: frame.width(),
                height: frame.height(),
                px_to_points,
                focused: w.focused,
                title: title.to_string(),
            };
            a11y.publish(window.0, host.accessibility_tree(), at);
        }
    }

    /// `Platform::wants_frames` for window `window`: one more frame publishes its tree (it changed, or the screen
    /// readers want it).
    pub fn wants_frames(&self, window: WindowId) -> bool {
        self.a11y.as_ref().is_some_and(AtspiBridge::active) && self.a11y_windows.get(&window).is_none_or(|w| w.dirty)
    }

    /// Window `window` closed (or hidden): its tree taken from the screen readers, its state forgotten.
    pub fn window_closed(&mut self, window: WindowId) {
        self.a11y_windows.remove(&window);
        if let Some(a11y) = &self.a11y {
            a11y.remove_window(window.0);
        }
    }

    /// `Platform::media`: the pointer and the keyboard as the platform knows them, a microphone and a camera probed.
    pub fn media(&mut self, probe: bool, pointer_precision: PointerPrecision, physical_keyboard: bool) -> MediaInfo {
        self.media.info(probe, pointer_precision, physical_keyboard)
    }

    /// The screen saver held off (`org.freedesktop.ScreenSaver.Inhibit`, for as long as the connection that asked
    /// is open) for the app named `app`, or let go; where the window system can't (X11).
    pub fn keep_screen_on(&mut self, on: bool, app: &str) {
        if on == self.screen_saver.is_some() {
            return;
        }
        if !on {
            self.screen_saver = None; // (closing the connection lets the screen saver go)
            return;
        }
        let Ok(mut bus) = Connection::session() else { return };
        let inhibited = bus.call_method(
            "org.freedesktop.ScreenSaver",
            "/org/freedesktop/ScreenSaver",
            "org.freedesktop.ScreenSaver",
            "Inhibit",
            vec![app.into(), "keepScreenOn".into()],
            Duration::from_secs(1),
        );
        match inhibited {
            Ok(_) => self.screen_saver = Some(bus),
            Err(e) => log(&format!("kompoz: the screen saver can't be held off ({e})")),
        }
    }

    /// Their threads ended (before the loop they wake goes), the screen saver let go.
    pub fn stop(&mut self) {
        self.keep_screen_on(false, "");
        self.global_menu = None;
        self.a11y = None;
        self.settings = None;
        self.kdeglobals = None;
        self.zone_watch = None;
    }
}

/// Opens `uri` with the desktop's browser, or the app for its scheme (`xdg-open`), its process waited for on a
/// thread of its own.
pub fn open_uri(uri: &str) {
    match std::process::Command::new("xdg-open").arg(uri).spawn() {
        Ok(mut child) => {
            let spawned = std::thread::Builder::new().name("kompoz-xdg-open".into()).spawn(move || {
                let _ = child.wait();
            });
            if spawned.is_err() {
                log("kompoz: can't wait for xdg-open");
            }
        }
        Err(_) => log(&format!("kompoz: can't open {uri}")),
    }
}

/// The local files a `text/uri-list` names: kompoz-ui's.
pub use kompoz_ui::clipboard::files_in_uri_list;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_lists_name_their_local_files() {
        let list = "# a comment\r\nfile:///home/kasim/G%C3%B6r%C3%BCnt%C3%BC.png\r\nhttps://example.org/x\r\n\
                    file://host/tmp/a%20b.txt\nfile:///bad%2\r\n";
        assert_eq!(files_in_uri_list(list), ["/home/kasim/Görüntü.png", "/tmp/a b.txt", "/bad%2"]);
        assert!(files_in_uri_list("").is_empty());
    }
}

/// (stage 20) KWin's `[Windows]` group's `TitlebarDoubleClickCommand` in `text` (KConfig's INI); none where it isn't
/// there.
pub fn kwin_titlebar_double_click(text: &str) -> Option<String> {
    let mut in_windows = false;
    let mut found = None;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            in_windows = line == "[Windows]";
        } else if in_windows
            && let Some((key, value)) = line.split_once('=')
            && key.trim().split('[').next() == Some("TitlebarDoubleClickCommand")
        {
            found = Some(value.trim().to_string());
        }
    }
    found
}

/// (stage 20) What a title bar's double click does, from KWin's `TitlebarDoubleClickCommand` (`kde`, on KDE Plasma)
/// or else GNOME's `action-double-click-titlebar` (`gnome`): maximizing or restoring the window (either's maximizing,
/// one way only too: KompozR's windows are maximized both ways), minimizing it, closing it (KDE), the window
/// manager's menu, or nothing (`Nothing`, `none`, and what an app can't ask of a window manager: shading it,
/// lowering it, …); maximizing or restoring it where neither says.
pub fn caption_double_click_of(kde: Option<&str>, gnome: Option<&str>) -> Option<WindowAction> {
    if let Some(command) = kde {
        return match command {
            c if c.starts_with("Maximize") => Some(WindowAction::ToggleMaximize),
            "Minimize" => Some(WindowAction::Minimize),
            "Close" => Some(WindowAction::Close),
            "Window Operations Menu" => Some(WindowAction::Menu),
            _ => None,
        };
    }
    match gnome {
        None => Some(WindowAction::ToggleMaximize),
        Some(a) if a.starts_with("toggle-maximize") => Some(WindowAction::ToggleMaximize),
        Some("minimize") => Some(WindowAction::Minimize),
        Some("menu") => Some(WindowAction::Menu),
        Some(_) => None,
    }
}

#[cfg(test)]
mod caption_double_click_tests {
    use super::*;

    #[test]
    fn a_title_bars_double_click_does_what_the_desktop_says() {
        let kwinrc =
            "[Desktops]\nNumber=2\n\n[Windows]\nFocusPolicy=ClickToFocus\nTitlebarDoubleClickCommand=Minimize\n";
        assert_eq!(kwin_titlebar_double_click(kwinrc).as_deref(), Some("Minimize"));
        assert_eq!(kwin_titlebar_double_click("[Windows]\nFocusPolicy=ClickToFocus\n"), None);
        assert_eq!(kwin_titlebar_double_click("[Other]\nTitlebarDoubleClickCommand=Close\n"), None);
        let kde = |c| caption_double_click_of(Some(c), Some("menu"));
        assert_eq!(kde("Maximize"), Some(WindowAction::ToggleMaximize));
        assert_eq!(kde("Maximize (vertical only)"), Some(WindowAction::ToggleMaximize));
        assert_eq!(kde("Minimize"), Some(WindowAction::Minimize));
        assert_eq!(kde("Close"), Some(WindowAction::Close));
        assert_eq!(kde("Window Operations Menu"), Some(WindowAction::Menu));
        assert_eq!(kde("Shade"), None);
        assert_eq!(kde("Nothing"), None);
        let gnome = |a| caption_double_click_of(None, a);
        assert_eq!(gnome(None), Some(WindowAction::ToggleMaximize));
        assert_eq!(gnome(Some("toggle-maximize-vertically")), Some(WindowAction::ToggleMaximize));
        assert_eq!(gnome(Some("minimize")), Some(WindowAction::Minimize));
        assert_eq!(gnome(Some("menu")), Some(WindowAction::Menu));
        assert_eq!(gnome(Some("none")), None);
        assert_eq!(gnome(Some("toggle-shade")), None);
    }
}
