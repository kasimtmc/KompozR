//! The app's tray icons on macOS: an NSStatusItem each in the menu bar's status area (Compose Desktop's AWT
//! TrayIcon there, as the core gives them: `Platform::sync_trays`). Its picture the icon drawn at the sizes the core
//! draws, AppKit picking the one for the display's scale (18 points tall, the status bar's); its tooltip; its menu an
//! NSMenu built as the menu bar's (key equivalents shown, checked items, submenus, icons), each item's click an
//! [`Event::TrayMenuItem`].
//!
//! Clicks as Compose Desktop's Tray says for macOS: a left click opens the menu, a right click (or a Control-click)
//! is its `on_action` ([`Event::TrayAction`], given where the status item is: its bottom's middle, a tray icon's
//! panel's anchor); a tray icon without a menu gives `on_action` to the left click too (a
//! click that would do nothing otherwise). Pressed without the mouse (VoiceOver, Full Keyboard Access) it acts as a
//! left click. The menu is also the button's contextual menu: what assistive technologies' "show menu" opens.
//!
//! The status items stay in place as their tray icons change (their order in the status bar the user's to change, as
//! macOS keeps it): a picture shown again only where it changed, the menus built again (their items numbered
//! together).

#![allow(unsafe_code)]

use super::app::{Shared, wake_loop};
use super::desktop::{Press, TrayClick, tray_click};
use super::{Route, services};
use crate::app::{Event, TrayIcon};
use kompoz_graphics::IntOffset;
use objc2::rc::Retained;
use objc2::{MainThreadOnly, sel};
use objc2_app_kit::{
    NSAccessibility, NSEventMask, NSEventModifierFlags, NSEventType, NSMenu, NSStatusBar, NSStatusBarButton,
    NSStatusItem, NSVariableStatusItemLength,
};
use objc2_foundation::NSString;
use std::cell::RefCell;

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
pub struct Trays {
    shown: RefCell<Vec<Shown>>,
    items: RefCell<Vec<(u64, Vec<usize>)>>,
}

impl Trays {
    /// The tray icons as they are now: those gone taken out of the status bar, new ones put in it, changed ones
    /// made again in place (their picture, tooltip and menu); the menus' tags numbered afresh.
    pub fn sync(&self, shared: &Shared, trays: &[TrayIcon]) {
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
                        // SAFETY: the delegate implements `statusItemClicked:` taking the button; it outlives the
                        // status items (taken out of the bar before it goes: `clear`).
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

    /// All taken out of the status bar (the platform going).
    pub fn clear(&self) {
        let bar = NSStatusBar::systemStatusBar();
        for s in self.shown.borrow_mut().drain(..) {
            bar.removeStatusItem(&s.item);
        }
        self.items.borrow_mut().clear();
    }

    /// Tray icon `id`'s button pressed (`statusItemClicked:`): its menu opened, or its action, as the click was.
    pub fn clicked(&self, shared: &Shared, id: u64) {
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
                shared.push(Route::App, Event::TrayAction { tray: id, at });
                wake_loop();
            }
        }
    }

    /// An item of a tray icon's menu clicked (`trayMenuItemClicked:`, its tag): to the tray's request.
    pub fn menu_clicked(&self, shared: &Shared, tag: isize) {
        let found = usize::try_from(tag - 1).ok().and_then(|i| self.items.borrow().get(i).cloned());
        if let Some((tray, path)) = found {
            shared.push(Route::App, Event::TrayMenuItem { tray, path });
            wake_loop();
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
