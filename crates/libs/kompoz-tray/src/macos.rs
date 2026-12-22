//! The app's tray icons on macOS: an NSStatusItem each in the menu bar's status area (Compose Desktop's AWT
//! TrayIcon there; stage 20 WP4c: the core platform's before). Its picture the icon drawn at the trays' sizes, AppKit
//! picking the one for the display's scale (18 points tall, the status bar's); its tooltip; its menu an NSMenu built
//! as the menu bar's (`kompoz_platform::backend::macos::menu_item`: key equivalents shown, checked items, submenus,
//! icons), each item's click a [`TrayEvent::MenuItem`]. Its notifications go through kompoz-notifications' Notification
//! Center (`kompoz_notifications::macos_center`), a click on one its tray icon's `on_action`.
//!
//! Clicks as Compose Desktop's Tray says for macOS: a left click opens the menu, a right click (or a Control-click)
//! is its `on_action` ([`TrayEvent::Action`], given where the status item is: its bottom's middle, a tray icon's
//! panel's anchor); a tray icon without a menu gives `on_action` to the left click too (a
//! click that would do nothing otherwise). Pressed without the mouse (VoiceOver, Full Keyboard Access) it acts as a
//! left click. The menu is also the button's contextual menu: what assistive technologies' "show menu" opens.
//!
//! The status items stay in place as their tray icons change (their order in the status bar the user's to change, as
//! macOS keeps it): a picture shown again only where it changed, the menus built again (their items numbered
//! together).

#![allow(unsafe_code)]

use crate::macos_click::{Press, TrayClick, tray_click};
use crate::{TrayBackend, TrayEvent, TrayIcon};
use kompoz_graphics::IntOffset;
use kompoz_notifications::Notification;
use kompoz_platform::app::TrayMenuItem;
use kompoz_platform::backend::macos as services;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, Sel};
use objc2::{MainThreadMarker, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSAccessibility, NSApplication, NSEventMask, NSEventModifierFlags, NSEventType, NSMenu, NSMenuItem, NSStatusBar,
    NSStatusBarButton, NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::NSString;
use std::cell::RefCell;
use std::rc::Rc;

define_class!(
    // SAFETY: NSObject has no subclassing requirements; the target has no state and implements no Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "KompozTrayTarget"]
    struct TrayTarget;

    impl TrayTarget {
        /// A tray icon's status item pressed (its button's tag the tray icon's id).
        #[unsafe(method(statusItemClicked:))]
        fn status_item_clicked(&self, button: &NSStatusBarButton) {
            if let Some(mac) = mac() {
                mac.trays.clicked(&mac.shared, button.tag() as u64);
            }
        }

        /// An item of a tray icon's menu clicked.
        #[unsafe(method(trayMenuItemClicked:))]
        fn tray_menu_item_clicked(&self, item: &NSMenuItem) {
            if let Some(mac) = mac() {
                mac.trays.menu_clicked(item.tag());
            }
        }
    }
);

impl TrayTarget {
    fn new(mtm: MainThreadMarker) -> Retained<TrayTarget> {
        // SAFETY: NSObject's `init` on a freshly allocated object.
        unsafe { msg_send![TrayTarget::alloc(mtm), init] }
    }
}

/// What the status items share: the main thread, the application (its current event: how a button was pressed), the
/// target of their buttons and menus' items.
pub(crate) struct Shared {
    mtm: MainThreadMarker,
    app: Retained<NSApplication>,
    target: Retained<TrayTarget>,
}

impl Shared {
    /// The target of AppKit's controls (the status items' buttons).
    fn delegate(&self) -> &AnyObject {
        &self.target
    }

    /// A tray icon's menu's item, as the menu bar's are built, sending `action` to the target.
    fn menu_item(
        &self,
        item: &TrayMenuItem,
        path: &[usize],
        action: Sel,
        tag_of: &mut dyn FnMut(&[usize]) -> isize,
    ) -> Retained<NSMenuItem> {
        services::menu_item(self.mtm, self.delegate(), item, path, action, tag_of)
    }
}

/// The macOS backend: the status items and what they share.
struct Mac {
    shared: Shared,
    trays: Trays,
}

kompoz_runtime::tls::thread_local! {
    /// The backend, made on the main thread as the library starts (what the target's clicks reach).
    static MAC: RefCell<Option<Rc<Mac>>> = const { RefCell::new(None) };
}

/// The backend, where it was made (on the main thread).
fn mac() -> Option<Rc<Mac>> {
    MAC.with(|m| m.borrow().clone())
}

/// The platform's backend: the status bar's items, a notification's click (the Notification Center's, from whichever
/// thread it tells it) its tray icon's action.
pub(crate) fn backend() -> Option<Rc<dyn TrayBackend>> {
    let mtm = MainThreadMarker::new()?;
    let shared = Shared { mtm, app: NSApplication::sharedApplication(mtm), target: TrayTarget::new(mtm) };
    let one = Rc::new(Mac { shared, trays: Trays::default() });
    MAC.with(|m| *m.borrow_mut() = Some(one.clone()));
    // (The center's delegate set from the start where the app runs from its bundle: a click on a notification still
    // in the Notification Center from before reaches its tray icon.)
    kompoz_notifications::macos_center::prepare();
    kompoz_notifications::macos_center::set_tray_click_handler(Some(|tray| {
        crate::deliver(TrayEvent::Action { tray, at: None });
    }));
    Some(Rc::new(Backend(one)))
}

/// The status bar as the library's backend.
struct Backend(Rc<Mac>);

impl TrayBackend for Backend {
    /// The status bar is always there.
    fn supported(&self) -> bool {
        true
    }
    fn sync(&self, trays: &[TrayIcon]) {
        self.0.trays.sync(&self.0.shared, trays);
    }
    /// Through the Notification Center.
    fn notify(&self, tray: &TrayIcon, notification: &Notification) {
        kompoz_notifications::macos_center::notify_tray(tray.id, notification);
    }
}

/// How tall a tray icon is drawn in the status bar, points (AppKit's status bar is 22; its icons 16–18).
const ICON_POINTS: f64 = 18.0;

/// A tray icon in the status bar: what it was made from, its item, its menu (none: it has no items).
struct Shown {
    icon: TrayIcon,
    item: Retained<NSStatusItem>,
    menu: Option<Retained<NSMenu>>,
}

/// The app's status items, and their menus' items by their tags (the tag less one: the tray icon and the path).
#[derive(Default)]
pub(crate) struct Trays {
    shown: RefCell<Vec<Shown>>,
    items: RefCell<Vec<(u64, Vec<usize>)>>,
}

impl Trays {
    /// The tray icons as they are now: those gone taken out of the status bar, new ones put in it, changed ones
    /// made again in place (their picture, tooltip and menu); the menus' tags numbered afresh.
    pub(crate) fn sync(&self, shared: &Shared, trays: &[TrayIcon]) {
        let bar = NSStatusBar::systemStatusBar();
        let mut shown = self.shown.borrow_mut();
        shown.retain(|s| {
            let kept = trays.iter().any(|t| t.id == s.icon.id);
            if !kept {
                bar.removeStatusItem(&s.item);
            }
            kept
        });
        let mut table = Vec::new();
        for tray in trays {
            let at = match shown.iter().position(|s| s.icon.id == tray.id) {
                Some(i) => i,
                None => {
                    let item = bar.statusItemWithLength(NSVariableStatusItemLength);
                    if let Some(button) = item.button(shared.mtm) {
                        // SAFETY: the target implements `statusItemClicked:` taking the button; it outlives the
                        // status items (both the backend's, kept for the process's life).
                        unsafe {
                            button.setTarget(Some(shared.delegate()));
                            button.setAction(Some(sel!(statusItemClicked:)));
                        }
                        button.sendActionOn(NSEventMask::LeftMouseDown | NSEventMask::RightMouseDown);
                        button.setTag(tray.id as isize);
                    }
                    shown.push(Shown { icon: TrayIcon { id: tray.id, ..TrayIcon::default() }, item, menu: None });
                    shown.len() - 1
                }
            };
            let s = &mut shown[at];
            if s.icon != *tray {
                s.icon = tray.clone();
                if let Some(button) = s.item.button(shared.mtm) {
                    show_icon(&button, tray);
                }
            }
            // (Every menu built again, its items' tags fresh: the table is the menus' together.)
            let mut tag_of = |path: &[usize]| {
                table.push((tray.id, path.to_vec()));
                table.len() as isize
            };
            let menu = (!tray.menu.is_empty()).then(|| {
                let menu = NSMenu::initWithTitle(NSMenu::alloc(shared.mtm), &NSString::from_str(&tray.tooltip));
                menu.setAutoenablesItems(false);
                for (i, item) in tray.menu.iter().enumerate() {
                    menu.addItem(&shared.menu_item(item, &[i], sel!(trayMenuItemClicked:), &mut tag_of));
                }
                menu
            });
            if let Some(button) = s.item.button(shared.mtm) {
                // SAFETY: an NSMenu (or none), as a view's contextual menu may be.
                unsafe { button.setMenu(menu.as_deref()) };
            }
            s.menu = menu;
        }
        *self.items.borrow_mut() = table;
    }

    /// Tray icon `id`'s button pressed (`statusItemClicked:`): its menu opened, or its action, as the click was.
    pub(crate) fn clicked(&self, shared: &Shared, id: u64) {
        let (item, menu) = {
            let shown = self.shown.borrow();
            let Some(s) = shown.iter().find(|s| s.icon.id == id) else { return };
            (s.item.clone(), s.menu.clone())
        };
        let press = match shared.app.currentEvent() {
            Some(e) => match e.r#type() {
                NSEventType::RightMouseDown | NSEventType::RightMouseUp => Press::Secondary,
                NSEventType::LeftMouseDown | NSEventType::LeftMouseUp
                    if e.modifierFlags().contains(NSEventModifierFlags::Control) =>
                {
                    Press::Secondary
                }
                NSEventType::LeftMouseDown | NSEventType::LeftMouseUp => Press::Primary,
                _ => Press::Other,
            },
            None => Press::Other,
        };
        match (tray_click(press, menu.is_some()), menu) {
            // The menu, under the item, as AppKit opens a status item's own (its menu set for this click only:
            // a menu kept on the item would take the right click too); back when it closes.
            (TrayClick::Menu, Some(menu)) => {
                item.setMenu(Some(&menu));
                if let Some(button) = item.button(shared.mtm) {
                    // SAFETY: the button's own click, which opens the item's menu now that it has one.
                    unsafe { button.performClick(None) };
                }
                item.setMenu(None);
            }
            _ => {
                let at = status_item_anchor(shared, &item);
                crate::deliver(TrayEvent::Action { tray: id, at });
            }
        }
    }

    /// An item of a tray icon's menu clicked (`trayMenuItemClicked:`, its tag): to the tray's request.
    pub(crate) fn menu_clicked(&self, tag: isize) {
        let found = usize::try_from(tag - 1).ok().and_then(|i| self.items.borrow().get(i).cloned());
        if let Some((tray, path)) = found {
            crate::deliver(TrayEvent::MenuItem { tray, path });
        }
    }
}

/// Where a status item is, for a panel opened at it (`WindowPopup`'s anchor): the middle of its bottom edge, points
/// of the desktop's space (from the first screen's top left, down: what `Platform::set_position` takes); none where
/// its button has no window, or its window isn't wholly on a screen (an item the menu bar has no room for — a
/// crowded or notched one, a virtual Mac's — AppKit keeps at the bottom left of the screens, only its top few
/// points over the first one — (0, -26) for a 30-point bar —, until it lays the menu bar out: nowhere to open a
/// panel at). Read at the click, as AppKit has it then: an item whose window AppKit is placing again just then (as
/// the menu bar is laid out again: macOS 26's, around a pressed item, CI saw (0, -26) at the press and the menu bar's
/// place before and after) gives none too — a stale place could be one the item has left; the panel then opens
/// where windows open (`WindowPopup`'s "none: where the platform puts it").
fn status_item_anchor(shared: &Shared, item: &NSStatusItem) -> Option<IntOffset> {
    let button = item.button(shared.mtm)?;
    let frame = button.window()?.frame();
    let shown = objc2_app_kit::NSScreen::screens(shared.mtm).iter().any(|s| status_item_on(frame, s.frame()));
    if !shown {
        return None;
    }
    let top = services::primary_screen_height(shared.mtm);
    let x = frame.origin.x + frame.size.width / 2.0;
    Some(IntOffset { x: x.round() as i32, y: (top - frame.origin.y).round() as i32 })
}

/// Whether a status item's window (`item`) is on the menu bar of the screen whose frame is `screen`: wholly on it
/// (a point's rounding let through), as AppKit places an item it has laid out.
fn status_item_on(item: objc2_foundation::NSRect, screen: objc2_foundation::NSRect) -> bool {
    item.origin.x >= screen.origin.x - 1.0
        && item.origin.y >= screen.origin.y - 1.0
        && item.origin.x + item.size.width <= screen.origin.x + screen.size.width + 1.0
        && item.origin.y + item.size.height <= screen.origin.y + screen.size.height + 1.0
}

/// The button showing tray icon `tray`: its picture (its tooltip as text where it has none), its tooltip, what
/// assistive technologies call it.
fn show_icon(button: &NSStatusBarButton, tray: &TrayIcon) {
    let sizes: Vec<(i32, i32, &[u8])> = tray.images.iter().map(|i| (i.width, i.height, i.rgba.as_slice())).collect();
    let image = services::image_of_sizes(&sizes, ICON_POINTS);
    button.setImage(image.as_deref());
    let text = if image.is_none() { tray.tooltip.as_str() } else { "" };
    button.setTitle(&NSString::from_str(text));
    let tooltip = (!tray.tooltip.is_empty()).then(|| NSString::from_str(&tray.tooltip));
    button.setToolTip(tooltip.as_deref());
    button.setAccessibilityLabel(tooltip.as_deref());
}
