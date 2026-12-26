//! (stage 20, KompozR's own; Compose has none) The platform's own context menu for a part of the app: a file's row,
//! a picture, anything an app offers actions on. [`LocalPlatformContextMenu`]'s [`PlatformContextMenu`] hands a
//! menu of [`MenuItem`]s (Compose Desktop's menu items: texts, icons, checks, separators, submenus — built with a
//! [`MenuScope`](crate::window::MenuScope) through [`menu_items`](crate::window::menu_items)) to the platform
//! ([`PlatformCallbacks::show_context_menu`]), which shows it at an anchor in the window as its own menus show —
//! Windows' popup menu (`TrackPopupMenuEx`), macOS's `NSMenu`, Android's floating toolbar (a floating
//! `ActionMode`) — and tells the host which item was picked, or none, once it closes
//! ([`KompozHost::platform_context_menu_closed`](crate::KompozHost::platform_context_menu_closed)): the item's
//! click runs, then the menu's `on_dismiss`. Where the platform has no menu of its own to show (Linux, the web, a
//! headless host) `show` says so, and the app shows its own (foundation's `Modifier.platform_context_menu` calls
//! its `fallback` then).
//!
//! One menu shows at a time: a new one closes the one shown (its `on_dismiss` told). A floating toolbar
//! ([`PlatformContextMenuStyle::FloatingToolbar`]: a text selection's, Android's) stays shown while it is shown
//! again — over the new anchor, with the new items —, so that what follows a selection can show it as the selection
//! moves.

use crate::platform::{PlatformCallbacks, PlatformHandle};
use crate::window::menu::{MenuItem, item_at};
use kompoz_graphics::Rect;
use kompoz_runtime::KompozitionLocal;
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

/// (stage 20, KompozR's own) How the platform shows a context menu.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PlatformContextMenuStyle {
    /// A menu at the anchor, closed by a pick or a press outside it (Windows' popup menu, macOS's context menu,
    /// Android's floating toolbar closing as the screen is touched elsewhere).
    #[default]
    Menu,
    /// A floating toolbar over the anchor (a text selection's), shown until it is dismissed or an item closes it,
    /// moving as it is shown again: Android's floating `ActionMode` alone (elsewhere `show` says no).
    FloatingToolbar,
}

/// (stage 20) A context menu as the platform is handed it ([`PlatformCallbacks::show_context_menu`]): its number
/// (the one the platform tells back as it closes, the same while a floating toolbar is shown again), its anchor (px
/// in the window: a point's zero-size rectangle, or a part's bounds), its items and its style.
#[derive(Clone, Copy, Debug)]
pub struct PlatformContextMenuRequest<'a> {
    pub id: u64,
    pub anchor: Rect,
    pub items: &'a [MenuItem],
    pub style: PlatformContextMenuStyle,
}

/// The menu shown: its number, items, style and what its closing tells.
struct Open {
    id: u64,
    items: Vec<MenuItem>,
    style: PlatformContextMenuStyle,
    on_dismiss: Rc<dyn Fn()>,
}

/// (stage 20, KompozR's own; Compose has none) The platform's own context menu, as the host hands it to the platform
/// ([`LocalPlatformContextMenu`]): [`show`](Self::show) a menu at an anchor, [`dismiss`](Self::dismiss) it.
pub struct PlatformContextMenu {
    platform: PlatformHandle,
    open: RefCell<Option<Open>>,
    next_id: Cell<u64>,
}

impl PlatformContextMenu {
    /// The context menu of the platform `platform` is (the host's; a default handle's: none, `show` says no).
    pub fn new(platform: PlatformHandle) -> PlatformContextMenu {
        PlatformContextMenu { platform, open: RefCell::new(None), next_id: Cell::new(1) }
    }

    /// Shows `items` as the platform's own context menu at `anchor` (px in the window: a point's zero-size
    /// rectangle — a click's, a long press's —, or the bounds of the part it is for, the menu beside them): whether
    /// the platform shows it (none where it has no menu of its own: Linux, the web — the app shows its own). An item
    /// picked runs its click; then, however the menu closes (an item picked, a press outside it, Escape, another
    /// menu shown), `on_dismiss` is called. The menu shown before is closed first.
    ///
    /// Kotlin: `show(anchor, items, onDismiss)`
    pub fn show(&self, anchor: Rect, items: Vec<MenuItem>, on_dismiss: impl Fn() + 'static) -> bool {
        self.show_styled(anchor, items, PlatformContextMenuStyle::Menu, Rc::new(on_dismiss))
    }

    /// Shows `items` as the platform's floating toolbar over `anchor` (a text selection's: Android's floating
    /// `ActionMode`), or moves the one shown there with these items: whether the platform shows one (none but
    /// Android's). It stays until [`dismiss`](Self::dismiss) is called, an item's click dismisses it, or another menu
    /// is shown; `on_dismiss` is then called (the last one given).
    ///
    /// Kotlin: `showFloatingToolbar(anchor, items, onDismiss)`
    pub fn show_floating_toolbar(&self, anchor: Rect, items: Vec<MenuItem>, on_dismiss: impl Fn() + 'static) -> bool {
        self.show_styled(anchor, items, PlatformContextMenuStyle::FloatingToolbar, Rc::new(on_dismiss))
    }

    fn show_styled(
        &self,
        anchor: Rect,
        items: Vec<MenuItem>,
        style: PlatformContextMenuStyle,
        on_dismiss: Rc<dyn Fn()>,
    ) -> bool {
        let platform = self.platform.get();
        // (A floating toolbar shown again: the same one, moved, its items the new ones.)
        let kept = self
            .open
            .borrow()
            .as_ref()
            .filter(|o| style == PlatformContextMenuStyle::FloatingToolbar && o.style == style)
            .map(|o| o.id);
        if kept.is_none() {
            self.close_shown(&*platform);
        }
        let id = kept.unwrap_or_else(|| {
            let id = self.next_id.get();
            self.next_id.set(id + 1);
            id
        });
        let shown = platform.show_context_menu(&PlatformContextMenuRequest { id, anchor, items: &items, style });
        if shown {
            *self.open.borrow_mut() = Some(Open { id, items, style, on_dismiss });
        } else if let Some(open) = self.open.borrow_mut().take_if(|o| o.id == id) {
            // (the platform refused to show it again: it is gone)
            drop(open);
            on_dismiss();
        }
        shown
    }

    /// Closes the menu shown, if any (its `on_dismiss` called).
    ///
    /// Kotlin: `dismiss()`
    pub fn dismiss(&self) {
        self.close_shown(&*self.platform.get());
    }

    /// Whether a menu is shown.
    ///
    /// Kotlin: `isShown`
    pub fn is_shown(&self) -> bool {
        self.open.borrow().is_some()
    }

    /// The menu shown closed by the app: the platform told, its `on_dismiss` called.
    fn close_shown(&self, platform: &dyn PlatformCallbacks) {
        let open = self.open.borrow_mut().take();
        if let Some(open) = open {
            platform.dismiss_context_menu(open.id);
            (open.on_dismiss)();
        }
    }

    /// The platform closed menu `id`: the item at `picked` (its path in the menu: an index at each level) picked, or
    /// none. Its click runs, then the menu's `on_dismiss`; a menu no longer shown (closed by the app, or replaced)
    /// is left out.
    pub fn closed(&self, id: u64, picked: Option<&[usize]>) {
        let open = self.open.borrow_mut().take_if(|o| o.id == id);
        let Some(open) = open else { return };
        if let Some(item) = picked.and_then(|path| item_at(&open.items, path)) {
            item.click();
        }
        (open.on_dismiss)();
    }
}

impl PartialEq for PlatformContextMenu {
    /// The same menu.
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}

impl fmt::Debug for PlatformContextMenu {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        let open = self.open.borrow();
        f.debug_struct("PlatformContextMenu")
            .field("shown", &open.as_ref().map(|o| (o.id, o.style, o.items.len())))
            .finish()
    }
}

/// (stage 20, KompozR's own; Compose has none) The platform's own context menu (the host's, which hands it to the
/// platform): [`PlatformContextMenu::show`] a menu of items at an anchor in the window.
pub static LocalPlatformContextMenu: KompozitionLocal<Rc<PlatformContextMenu>> =
    KompozitionLocal::new(|| Rc::new(PlatformContextMenu::new(PlatformHandle::default())));
