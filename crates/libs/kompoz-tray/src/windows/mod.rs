//! The app's tray icons and notifications on Windows (Compose Desktop's AWT TrayIcon there): each
//! tray icon an icon of the taskbar's notification area (`Shell_NotifyIconW`, NOTIFYICON_VERSION_4), its callbacks
//! coming to the platform's hidden helper window (its hook: `kompoz_platform::backend::windows`). Its picture the icon drawn at the size the taskbar shows at its DPI
//! (the primary monitor's: a small icon's size, fitted from the sizes the core draws, made again as the DPI changes),
//! its tooltip the shell's own, its menu a popup menu built as a window's menu bar is (`menus`: mnemonics, shortcuts
//! written after a tab, checks, radio dots, submenus, icons: the core's `kompoz_platform::backend::windows_popup_menu`,
//! the app stepped meanwhile), an item's click a [`TrayEvent::MenuItem`].
//!
//! Clicks as Compose Desktop's Tray says for Windows (`notification_area`): a right click (the menu key, Shift+F10)
//! opens the menu, a double click (Enter) is its `on_action` ([`TrayEvent::Action`]), given the callback's point
//! (version 4's: the click's, the icon's for the keyboard's), a tray icon's panel's anchor.
//!
//! Notifications as AWT's `TrayIcon.displayMessage`: the icon's balloon (NIF_INFO: its title, its text, its type's
//! icon or the tray icon's picture), which Windows 10 and 11 show as a toast of the app's (and keep in the
//! notification center); a click on it is the tray icon's `on_action`, as AWT's ActionEvent. A notification sent
//! through no tray icon shown (none composed, or the taskbar refused it) puts up an icon of its own for it — the
//! program's icon, the app's title as its tooltip — taken away once the notification goes.
//!
//! Explorer restarted (its "TaskbarCreated" broadcast): the icons put in its notification area again.

pub(crate) mod notification_area;
mod sys;

use crate::{TrayBackend, TrayEvent, TrayIcon};
use ::windows::Win32::UI::WindowsAndMessaging as wm;
use kompoz_graphics::IntOffset;
use kompoz_notifications::{Notification, NotificationType};
use kompoz_platform::backend::fit_image;
use kompoz_platform_sys::system::log;
use notification_area::{self as area, Callback, Reaction};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use sys::{Hwnd, Icon, NotifyIcon};

/// The message the notification area's callbacks come as.
pub(crate) const WM_TRAY: u32 = wm::WM_APP + 0x63;

/// The timer that tries again to put in the icons the shell refused (a taskbar still starting: Explorer takes the
/// notification area's icons only once its own is ready).
pub(crate) const RETRY_TIMER: usize = 3;
const RETRY_MS: u32 = 2000;

/// The ids of the icons put up for notifications sent through no tray icon shown start here (the tray icons' below).
const PASSING_FIRST: u32 = 0x8000;

/// A tray icon in the notification area: its id there, what it was made from, whether the shell has it, the picture
/// it shows, its last notification's picture.
struct Shown {
    id: u32,
    icon: TrayIcon,
    added: bool,
    picture: Option<Icon>,
    balloon: Option<Icon>,
    /// (stage 19) When a single click last was its action (`action_on_single_click`): a double click's second
    /// click within the double click time does nothing more.
    clicked_at: Option<std::time::Instant>,
}

/// An icon put up for a notification sent through no tray icon shown: its id, its picture, the notification's.
struct Passing {
    id: u32,
    _picture: Option<Icon>,
    _balloon: Option<Icon>,
}

/// The app's icons in the notification area (the helper window's).
pub(crate) struct Trays {
    shown: RefCell<Vec<Shown>>,
    passing: RefCell<Vec<Passing>>,
    next: Cell<u32>,
    next_passing: Cell<u32>,
    /// "TaskbarCreated": Explorer (re)started.
    taskbar_created: u32,
    /// The DPI the pictures were made for.
    dpi: Cell<u32>,
}

impl Trays {
    pub(crate) fn new() -> Trays {
        Trays {
            shown: RefCell::new(Vec::new()),
            passing: RefCell::new(Vec::new()),
            next: Cell::new(1),
            next_passing: Cell::new(PASSING_FIRST),
            taskbar_created: sys::register_window_message("TaskbarCreated"),
            dpi: Cell::new(sys::primary_monitor_dpi()),
        }
    }

    /// The message Explorer broadcasts as its taskbar is made (0: none).
    pub(crate) fn taskbar_created(&self) -> u32 {
        self.taskbar_created
    }

    /// Whether a taskbar with its notification area is there (AWT's `SystemTray.isSupported`).
    pub(crate) fn supported(&self) -> bool {
        sys::window_of_class_exists("Shell_TrayWnd")
    }

    /// The tray icons as they are now: those gone taken out, new ones put in, changed ones told (their picture,
    /// their tooltip; their menus are built as they open).
    pub(crate) fn sync(&self, hwnd: Hwnd, trays: &[TrayIcon]) {
        let mut shown = self.shown.borrow_mut();
        shown.retain(|s| {
            let kept = trays.iter().any(|t| t.id == s.icon.id);
            if !kept && s.added {
                notify_icon(hwnd, s.id).delete();
            }
            kept
        });
        for tray in trays {
            match shown.iter_mut().find(|s| s.icon.id == tray.id) {
                Some(s) if s.icon == *tray && s.added => {}
                Some(s) => {
                    if s.icon.images != tray.images || s.picture.is_none() {
                        s.picture = self.picture(tray);
                    }
                    s.icon = tray.clone();
                    self.show(hwnd, s);
                }
                None => {
                    let id = self.next.get();
                    self.next.set(id + 1);
                    let mut s = Shown {
                        id,
                        icon: tray.clone(),
                        added: false,
                        picture: self.picture(tray),
                        balloon: None,
                        clicked_at: None,
                    };
                    self.show(hwnd, &mut s);
                    shown.push(s);
                }
            }
        }
    }

    /// Tray icon `tray`'s picture at the notification area's size (the program's icon where it has none).
    fn picture(&self, tray: &TrayIcon) -> Option<Icon> {
        let size = sys::system_metric_for_dpi(wm::SM_CXSMICON, self.dpi.get());
        fit_image(&tray.images, size)
            .and_then(|i| Icon::from_rgba(i.width, i.height, &i.rgba))
            .or_else(|| Icon::program(size))
    }

    /// `s` told to the shell: put in where it isn't yet, else changed.
    fn show(&self, hwnd: Hwnd, s: &mut Shown) {
        let tip = area::field(&s.icon.tooltip, area::TIP_UNITS);
        let n = NotifyIcon {
            hwnd,
            id: s.id,
            callback: Some(WM_TRAY),
            icon: s.picture.as_ref(),
            tip: Some(&tip),
            info: None,
        };
        if s.added {
            if !n.modify() {
                log(&format!("kompoz: Windows: a tray icon not changed ({})", sys::last_error()));
            }
        } else {
            s.added = n.add();
            if !s.added {
                log(&format!("kompoz: Windows: a tray icon not shown yet ({})", sys::last_error()));
                hwnd.set_timer(RETRY_TIMER, RETRY_MS);
            }
        }
    }

    /// The retry timer's turn: the icons the shell refused put in again, while there is a taskbar (the timer again
    /// for those it still refuses).
    pub(crate) fn retry(&self, hwnd: Hwnd) {
        hwnd.kill_timer(RETRY_TIMER);
        if !self.supported() {
            return; // (no taskbar: its "TaskbarCreated" puts them in when one comes)
        }
        for s in self.shown.borrow_mut().iter_mut().filter(|s| !s.added) {
            self.show(hwnd, s);
        }
    }

    /// A notification sent through tray icon `tray` (`app_title`: the tooltip of an icon put up for it where that
    /// one isn't shown): its balloon, a toast on Windows 10 and 11.
    pub(crate) fn notify(&self, hwnd: Hwnd, tray: &TrayIcon, n: &Notification, app_title: &str) {
        let (title, text) = area::notification_texts(n);
        let (title, text) = (area::field(title, area::INFO_TITLE_UNITS), area::field(text, area::INFO_UNITS));
        let large = sys::system_metric_for_dpi(wm::SM_CXICON, self.dpi.get());
        let balloon = (n.r#type == NotificationType::None)
            .then(|| fit_image(&tray.images, large))
            .flatten()
            .and_then(|i| Icon::from_rgba(i.width, i.height, &i.rgba));
        let flags = area::info_flags(n.r#type, balloon.is_some());
        let mut shown = self.shown.borrow_mut();
        if let Some(s) = shown.iter_mut().find(|s| s.icon.id == tray.id && s.added) {
            let info = NotifyIcon {
                hwnd,
                id: s.id,
                callback: None,
                icon: None,
                tip: None,
                info: Some((&title, &text, flags, balloon.as_ref())),
            };
            if !info.modify() {
                log(&format!("kompoz: Windows: a notification not shown ({})", sys::last_error()));
            }
            s.balloon = balloon;
            return;
        }
        drop(shown);
        // (No tray icon shown to send it through: an icon of its own, for as long as the notification is there.)
        let id = self.next_passing.get();
        self.next_passing.set(if id == u32::from(u16::MAX) { PASSING_FIRST } else { id + 1 });
        let size = sys::system_metric_for_dpi(wm::SM_CXSMICON, self.dpi.get());
        let picture = fit_image(&tray.images, size)
            .and_then(|i| Icon::from_rgba(i.width, i.height, &i.rgba))
            .or_else(|| Icon::program(size));
        let tip = area::field(app_title, area::TIP_UNITS);
        let icon =
            NotifyIcon { hwnd, id, callback: Some(WM_TRAY), icon: picture.as_ref(), tip: Some(&tip), info: None };
        if !icon.add() {
            log(&format!("kompoz: Windows: a notification not shown: no notification area ({})", sys::last_error()));
            return;
        }
        let info = NotifyIcon {
            info: Some((&title, &text, flags, balloon.as_ref())),
            callback: None,
            tip: None,
            icon: None,
            ..icon
        };
        if !info.modify() {
            log(&format!("kompoz: Windows: a notification not shown ({})", sys::last_error()));
            notify_icon(hwnd, id).delete();
            return;
        }
        self.passing.borrow_mut().push(Passing { id, _picture: picture, _balloon: balloon });
    }

    /// A callback of the notification area (`WM_TRAY`): what it is for the app — its tray icon's action, an item of
    /// its menu picked (the menu shown here, modal, the app stepped meanwhile by the window's timer) —; an icon put up
    /// for a notification taken away as the notification goes.
    pub(crate) fn message(&self, hwnd: Hwnd, w: usize, l: isize) -> Vec<TrayEvent> {
        let c = Callback::of(w, l);
        if c.icon >= PASSING_FIRST {
            if matches!(
                area::reaction(c.event, false, false),
                Reaction::NotificationClicked | Reaction::NotificationGone
            ) {
                self.passing.borrow_mut().retain(|p| p.id != c.icon);
                notify_icon(hwnd, c.icon).delete();
            }
            return Vec::new();
        }
        let mut shown = self.shown.borrow_mut();
        let Some(s) = shown.iter_mut().find(|s| s.id == c.icon) else { return Vec::new() };
        let (tray, menu, single_click) = (s.icon.id, s.icon.menu.clone(), s.icon.single_click);
        let mut reaction = area::reaction(c.event, !menu.is_empty(), single_click);
        // (a single click's action: a double click's second click nothing more)
        if single_click && c.event == area::NIN_SELECT && reaction == Reaction::Action {
            let now = std::time::Instant::now();
            let since = s.clicked_at.map(|t| now.saturating_duration_since(t).as_millis() as u64);
            if area::single_click_repeats(since, sys::double_click_time()) {
                reaction = Reaction::Nothing;
                s.clicked_at = None;
            } else {
                s.clicked_at = Some(now);
            }
        }
        drop(shown);
        match reaction {
            // (where: version 4's point, the click's — the icon's for the keyboard's —, a panel's anchor; a
            // notification's click says nothing of the icon)
            Reaction::Action => vec![TrayEvent::Action { tray, at: Some(IntOffset { x: c.x, y: c.y }) }],
            Reaction::NotificationClicked => vec![TrayEvent::Action { tray, at: None }],
            Reaction::Menu => {
                let picked = kompoz_platform::backend::windows_popup_menu(&menu, c.x, c.y);
                picked.map(|path| vec![TrayEvent::MenuItem { tray, path }]).unwrap_or_default()
            }
            Reaction::NotificationGone | Reaction::Nothing => Vec::new(),
        }
    }

    /// Explorer (re)started: the icons put in its new notification area (a notification's own gone with the old;
    /// any the shell still has taken out first: a broadcast of another app's).
    pub(crate) fn taskbar_made(&self, hwnd: Hwnd) {
        for p in self.passing.borrow_mut().drain(..) {
            notify_icon(hwnd, p.id).delete();
        }
        self.dpi.set(sys::primary_monitor_dpi());
        for s in self.shown.borrow_mut().iter_mut() {
            notify_icon(hwnd, s.id).delete();
            s.added = false;
            s.picture = self.picture(&s.icon);
            self.show(hwnd, s);
        }
    }

    /// The displays or their settings changed: the pictures made again at the notification area's DPI where it
    /// changed.
    pub(crate) fn displays_changed(&self, hwnd: Hwnd) {
        let dpi = sys::primary_monitor_dpi();
        if self.dpi.replace(dpi) == dpi {
            return;
        }
        for s in self.shown.borrow_mut().iter_mut().filter(|s| s.added) {
            s.picture = self.picture(&s.icon);
            self.show(hwnd, s);
        }
    }
}

/// Icon `id` of window `hwnd`, told nothing (what it is deleted by).
fn notify_icon(hwnd: Hwnd, id: u32) -> NotifyIcon<'static> {
    NotifyIcon { hwnd, id, callback: None, icon: None, tip: None, info: None }
}

kompoz_runtime::tls::thread_local! {
    /// The app's icons in the notification area, while the helper window is there (the UI thread's).
    static TRAYS: RefCell<Option<Rc<Trays>>> = const { RefCell::new(None) };
}

/// The helper window: where the icons' callbacks come (none: no Windows platform running).
fn helper() -> Option<Hwnd> {
    kompoz_platform::backend::windows::helper_window().map(Hwnd)
}

/// The platform's backend: the app's icons in the notification area, the helper window hearing their callbacks
/// (none before the platform made it).
pub(crate) fn backend() -> Option<Rc<dyn TrayBackend>> {
    let hwnd = helper()?;
    let trays = Rc::new(Trays::new());
    if trays.taskbar_created() != 0 {
        hwnd.allow_message(trays.taskbar_created());
    }
    TRAYS.with(|t| *t.borrow_mut() = Some(trays.clone()));
    kompoz_platform::backend::windows::on_message(message);
    Some(Rc::new(Backend(trays)))
}

/// The helper window's messages the icons hear: their callbacks (what the user did, told), the retry timer, the
/// displays changed, Explorer (re)started.
fn message(hwnd: isize, message: u32, w: usize, l: isize) -> Option<isize> {
    let trays = TRAYS.with(|t| t.borrow().clone())?;
    let hwnd = Hwnd(hwnd);
    match message {
        WM_TRAY => {
            for e in trays.message(hwnd, w, l) {
                crate::deliver(e);
            }
            Some(0)
        }
        wm::WM_TIMER if w == RETRY_TIMER => {
            trays.retry(hwnd);
            Some(0)
        }
        wm::WM_DISPLAYCHANGE | wm::WM_SETTINGCHANGE => {
            trays.displays_changed(hwnd);
            None
        }
        id if id != 0 && id == trays.taskbar_created() => {
            trays.taskbar_made(hwnd);
            Some(0)
        }
        _ => None,
    }
}

/// The notification area as the library's backend.
struct Backend(Rc<Trays>);

impl TrayBackend for Backend {
    fn supported(&self) -> bool {
        self.0.supported()
    }
    fn sync(&self, trays: &[TrayIcon]) {
        if let Some(hwnd) = helper() {
            self.0.sync(hwnd, trays);
        }
    }
    fn notify(&self, tray: &TrayIcon, notification: &Notification) {
        if let Some(hwnd) = helper() {
            self.0.notify(hwnd, tray, notification, &kompoz_platform_sys::system::app_name());
        }
    }
}
