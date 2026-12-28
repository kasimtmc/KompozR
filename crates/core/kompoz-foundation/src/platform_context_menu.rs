//! (stage 20, KompozR's own; Compose has none) The platform's own context menu for a part of the app:
//! [`Modifier.platform_context_menu`](PlatformContextMenuModifiers::platform_context_menu) opens it where the
//! platforms open theirs — a secondary click (a mouse's right button), a long press of a finger or a stylus, the
//! keyboard's Menu key or Shift+F10 while the part (or something in it) has the focus — with the items its builder
//! makes ([`MenuScope`]: Compose Desktop's menu items), through [`LocalPlatformContextMenu`]: Windows' popup menu,
//! macOS's `NSMenu`, Android's floating toolbar. Where the platform has none of its own (Linux, the web) its
//! `fallback` is called with where the menu was asked for, for the app to open its own (a `DropdownMenu`, a
//! [`ContextMenuArea`](crate::context_menu::ContextMenuArea)'s state). [`PlatformContextMenuRepresentation`] shows
//! the menus of `ContextMenuArea`s the same way.

use crate::context_menu::{ContextMenuItems, ContextMenuRepresentation, ContextMenuState, ContextMenuStatus};
use crate::gestures::{AwaitPointerEventScopeGestures as _, PointerInputScopeGestures as _};
use crate::layout::{Box, LayoutScopeModifiers as _};
use kompoz_graphics::{Offset, Rect};
use kompoz_runtime::{DisposableEffect, kompozable_block, named, on_dispose, remember};
use kompoz_ui::context_menu::{LocalPlatformContextMenu, PlatformContextMenu};
use kompoz_ui::input::{
    AwaitPointerEventScope, Key, KeyEvent, KeyEventType, KeyInputModifierNode, KeyModifiers, PointerEventPass,
    PointerInputScope, PointerType, SuspendingPointerInputModifierNode,
};
use kompoz_ui::layout::{GlobalPositionAwareModifierNode, LayoutCoordinates};
use kompoz_ui::modifier::DelegatedNode;
use kompoz_ui::window::{MenuItem, MenuScope, menu_items};
use kompoz_ui::{Modifier, ModifierNode, ModifierNodeElement, NodeCx, node_capabilities};
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;

/// (stage 20, KompozR's own; Compose has none) What a
/// [`platform_context_menu`](PlatformContextMenuModifiers::platform_context_menu)'s builder is.
pub type MenuItemsBuilder = Rc<dyn Fn(&MenuScope)>;

/// The platform's own context menu modifiers (KompozR's own; Compose has none).
#[named(trait PlatformContextMenuModifiers)]
impl Modifier {
    /// Opens the platform's own context menu for this part of the app (KompozR's own; Compose has none): on a
    /// secondary click (the mouse's right button: the press consumed), a long press of a finger or a stylus (the
    /// rest of its gesture consumed: no click after it), or the Menu key or Shift+F10 while it or something in it
    /// has the focus. The menu is what `items` makes ([`MenuScope`]'s `Item`, `CheckboxItem`, `RadioButtonItem`,
    /// `Separator`, `Menu`: texts, icons, checks, submenus; `placement` for Android's floating toolbar), made as it
    /// opens; an item picked runs its click. It opens at the pointer (the keyboard's: below the part), as the
    /// platform's own: Windows' popup menu, macOS's context menu, Android's floating toolbar. Where the platform
    /// has no menu of its own (Linux, the web) `fallback` is called with where it was asked for (in this part's
    /// coordinates: the pointer, or the part's bottom left for the keys) for the app to open its own. Not `enabled`:
    /// nothing.
    ///
    /// Menus inside one another (a folder's around its files'): the innermost under the pointer opens (or the
    /// focused part's nearest, for the keys), the others not. A click inside takes neither a secondary click nor
    /// the long press (a finger's press opens the menu once held); a long click inside (`combinedClickable`'s
    /// `onLongClick`, `detectTapGestures`' `onLongPress`, a drag after a long press, a text's selection) takes the
    /// long press, the menu then opening only on a secondary click. On one part the later modifier is the inner.
    ///
    /// Kotlin: `platformContextMenu(enabled: Boolean = true, fallback: ((Offset) -> Unit)? = null, items: MenuScope.() -> Unit)`
    fn platform_context_menu(
        self,
        #[default(true)] enabled: bool,
        #[default(None)] fallback: Option<Rc<dyn Fn(Offset)>>,
        items: impl Fn(&MenuScope) + 'static,
    ) -> Modifier {
        if !enabled {
            return self;
        }
        self.then_element(PlatformContextMenuElement { items: Rc::new(items), fallback })
    }
}

struct PlatformContextMenuElement {
    items: MenuItemsBuilder,
    fallback: Option<Rc<dyn Fn(Offset)>>,
}

impl PartialEq for PlatformContextMenuElement {
    /// The same builder and fallback (closures made anew each composition: the node takes the new ones).
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.items, &other.items)
            && match (&self.fallback, &other.fallback) {
                (Some(a), Some(b)) => Rc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
    }
}

impl ModifierNodeElement for PlatformContextMenuElement {
    type Node = PlatformContextMenuNode;
    fn create(&self) -> PlatformContextMenuNode {
        PlatformContextMenuNode {
            opener: Rc::new(Opener {
                items: RefCell::new(self.items.clone()),
                fallback: RefCell::new(self.fallback.clone()),
                menu: RefCell::new(None),
                coordinates: RefCell::new(None),
                keys: Cell::new(false),
            }),
            input: None,
        }
    }
    fn update(&self, node: &mut PlatformContextMenuNode) {
        *node.opener.items.borrow_mut() = self.items.clone();
        *node.opener.fallback.borrow_mut() = self.fallback.clone();
    }
    fn name(&self) -> &'static str {
        "platformContextMenu"
    }
}

/// What opens the menu: its builder and fallback, the platform's menu (the composition's, as the node is
/// attached), where the part is.
struct Opener {
    items: RefCell<MenuItemsBuilder>,
    fallback: RefCell<Option<Rc<dyn Fn(Offset)>>>,
    menu: RefCell<Option<Rc<PlatformContextMenu>>>,
    coordinates: RefCell<Option<LayoutCoordinates>>,
    /// The Menu key or Shift+F10 went down on it (its release then taken too).
    keys: Cell<bool>,
}

impl Opener {
    /// The menu opened at `at` (this part's coordinates), anchored at `anchor` (the same coordinates): the
    /// platform's, or the fallback.
    fn open(&self, at: Offset, anchor: Rect) {
        let coordinates = self.coordinates.borrow().clone().filter(LayoutCoordinates::is_attached);
        let menu = self.menu.borrow().clone();
        let shown = match (coordinates, menu) {
            (Some(c), Some(menu)) => {
                let items: Vec<MenuItem> = {
                    let build = self.items.borrow().clone();
                    menu_items(|scope| build(scope))
                };
                let (top_left, bottom_right) =
                    (c.local_to_window(anchor.top_left()), c.local_to_window(anchor.bottom_right()));
                menu.show(Rect::from_corners(top_left, bottom_right), items, || {})
            }
            _ => false,
        };
        if !shown {
            let fallback = self.fallback.borrow().clone();
            if let Some(fallback) = fallback {
                fallback(at);
            }
        }
    }

    /// Opened from the keyboard: below the part (its bottom left), anchored at its bounds.
    fn open_from_keys(&self) {
        let size = self.coordinates.borrow().as_ref().map_or(kompoz_graphics::Size::Zero, |c| c.size().to_size());
        self.open(Offset::new(0.0, size.height), Rect::from_offset_size(Offset::Zero, size));
    }
}

type InputBlock = Pin<Box<dyn Future<Output = ()>>>;

/// The node of `Modifier.platform_context_menu`: its pointer input (a delegate), its keys, where it is.
pub struct PlatformContextMenuNode {
    opener: Rc<Opener>,
    input: Option<DelegatedNode<SuspendingPointerInputModifierNode>>,
}

impl ModifierNode for PlatformContextMenuNode {
    node_capabilities!(global_position_aware, key_input);

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.opener.menu.borrow_mut() = Some(cx.current_value_of(&LocalPlatformContextMenu));
        if self.input.is_none() {
            let opener = self.opener.clone();
            let block = move |scope: PointerInputScope| -> InputBlock {
                let opener = opener.clone();
                Box::pin(async move {
                    scope
                        .await_each_gesture(move |s: AwaitPointerEventScope| {
                            let opener = opener.clone();
                            async move { gesture(&s, &opener).await }
                        })
                        .await
                })
            };
            self.input = Some(cx.delegate(SuspendingPointerInputModifierNode::new(block)));
        }
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.opener.menu.borrow_mut().take();
    }
}

/// A gesture over the part, seen in the main pass after what is inside it (the innermost menu opens, not the menus
/// around it): a secondary press (a mouse's right button, a stylus's) nothing inside took (a menu's, a text's: the
/// content's clicks take only a mouse's primary button) opens the menu at once, consumed; a finger's or a stylus's
/// press — taken by the
/// content's click or not — whose long press nothing inside took (a long click's, a menu's:
/// `PointerInputChange::claim_long_press_for_menu`) opens it once held for the long press timeout, the rest of the gesture
/// consumed (no click after it).
async fn gesture(s: &AwaitPointerEventScope, opener: &Opener) {
    // (every pointer of the event going down: Compose's `awaitEventFirstDown`, a finger's consumed by a click too)
    let event = loop {
        let event = s.await_pointer_event_with(PointerEventPass::Main).await;
        if event.changes.iter().all(|c| c.changed_to_down_ignore_consumed()) {
            break event;
        }
    };
    let Some(down) = event.changes.first().cloned() else { return };
    if event.buttons.is_secondary_pressed() && event.changes.iter().all(|c| !c.is_consumed()) {
        event.changes.iter().for_each(|c| c.consume());
        opener.open(down.position, Rect::from_center(down.position, 0.0));
        return;
    }
    if down.r#type == PointerType::Mouse || !down.claim_long_press_for_menu() {
        return;
    }
    let Some(held) = s.await_long_press_or_cancellation(down.id).await else { return };
    opener.open(held.position, Rect::from_center(held.position, 0.0));
    held.consume();
    loop {
        let event = s.await_pointer_event_with(PointerEventPass::Initial).await;
        event.changes.iter().for_each(|c| c.consume());
        if event.changes.iter().all(|c| !c.pressed) {
            break;
        }
    }
}

impl KeyInputModifierNode for PlatformContextMenuNode {
    /// The Menu key, or Shift+F10 (Windows' and GNOME's): the menu opened below the part as the key goes down, its
    /// release taken too.
    fn on_key_event(&mut self, event: &KeyEvent) -> bool {
        let menu_key = event.key == Key::Menu
            || (event.key == Key::F10
                && event.modifiers.contains(KeyModifiers::Shift)
                && !event.modifiers.contains(KeyModifiers::Ctrl)
                && !event.modifiers.contains(KeyModifiers::Alt)
                && !event.modifiers.contains(KeyModifiers::Meta));
        match event.r#type {
            KeyEventType::KeyDown if menu_key => {
                self.opener.keys.set(true);
                self.opener.open_from_keys();
                true
            }
            KeyEventType::KeyUp if menu_key || self.opener.keys.get() => self.opener.keys.replace(false),
            _ => false,
        }
    }

    fn on_pre_key_event(&mut self, _event: &KeyEvent) -> bool {
        false
    }
}

impl GlobalPositionAwareModifierNode for PlatformContextMenuNode {
    fn on_globally_positioned(&mut self, coordinates: &LayoutCoordinates) {
        *self.opener.coordinates.borrow_mut() = Some(coordinates.clone());
    }
}

// ---------------------------------------------------------------------------------------------------------------
// ContextMenuArea's menus as the platform's

/// (stage 20, KompozR's own; Compose has none) A context menu representation showing a
/// [`ContextMenuArea`](crate::context_menu::ContextMenuArea)'s menu (and a text's: its dropdown's) as the
/// platform's own ([`LocalPlatformContextMenu`]: Windows' popup menu, macOS's `NSMenu`, Android's floating
/// toolbar) at the click, its items' labels and enabled states; where the platform has none of its own (Linux, the
/// web) `fallback` shows it (by default KompozR's drawn one,
/// [`LightDefaultContextMenuRepresentation`](crate::context_menu::LightDefaultContextMenuRepresentation)). Provide
/// it to [`LocalContextMenuRepresentation`](crate::context_menu::LocalContextMenuRepresentation).
///
/// Kotlin: `PlatformContextMenuRepresentation(fallback: ContextMenuRepresentation = LightDefaultContextMenuRepresentation)`
#[derive(Clone)]
pub struct PlatformContextMenuRepresentation {
    pub fallback: Rc<dyn ContextMenuRepresentation>,
}

impl PlatformContextMenuRepresentation {
    /// Its fallback where the platform has no menu of its own.
    pub fn new(fallback: Rc<dyn ContextMenuRepresentation>) -> PlatformContextMenuRepresentation {
        PlatformContextMenuRepresentation { fallback }
    }
}

impl Default for PlatformContextMenuRepresentation {
    /// KompozR's drawn menu where the platform has none.
    fn default() -> Self {
        PlatformContextMenuRepresentation::new(Rc::new(crate::context_menu::LightDefaultContextMenuRepresentation))
    }
}

/// An area's menu shown as the platform's at `rect` (the area's coordinates), its items' labels and enabled states;
/// closed (picked or not): forgotten, the area's state closed. Whether the platform showed it.
fn show_area_menu(
    menu: &PlatformContextMenu,
    area: Option<LayoutCoordinates>,
    rect: Rect,
    items: Vec<crate::context_menu::ContextMenuItem>,
    state: &ContextMenuState,
    shown_for: &Rc<Cell<Option<Rect>>>,
) -> bool {
    let anchor = area.filter(LayoutCoordinates::is_attached).map_or(rect, |c| {
        Rect::from_corners(c.local_to_window(rect.top_left()), c.local_to_window(rect.bottom_right()))
    });
    let entries: Vec<MenuItem> = items
        .into_iter()
        .map(|item| {
            let on_click = item.on_click.clone();
            MenuItem::item(item.label, move || on_click()).with_enabled(item.enabled)
        })
        .collect();
    let (closed, forget) = (state.clone(), shown_for.clone());
    menu.show(anchor, entries, move || {
        forget.set(None);
        closed.set_status(ContextMenuStatus::Closed);
    })
}

impl ContextMenuRepresentation for PlatformContextMenuRepresentation {
    #[track_caller]
    fn representation(&self, state: &ContextMenuState, items: ContextMenuItems) {
        let fallback = self.fallback.clone();
        let state = state.clone();
        kompozable_block!({
            let menu = LocalPlatformContextMenu.current();
            let area: Rc<RefCell<Option<LayoutCoordinates>>> = remember(|| Rc::new(RefCell::new(None)));
            // (whether the platform has menus of its own: asked as the first menu opens, kept)
            let platform: Rc<Cell<Option<bool>>> = remember(|| Rc::new(Cell::new(None)));
            // (the menu shown, opened at: the platform's while it shows)
            let shown_for: Rc<Cell<Option<Rect>>> = remember(|| Rc::new(Cell::new(None)));
            let positioned = area.clone();
            // (where the area is: a box over it, as the representation is composed in the area's box)
            Box(
                modifier = Modifier
                    .match_parent_size()
                    .on_globally_positioned(move |c| *positioned.borrow_mut() = Some(c.clone())),
                content = || {},
            );
            // (the area gone while its menu shows: the menu closed)
            let (forget, gone) = (shown_for.clone(), menu.clone());
            DisposableEffect((), move || {
                on_dispose(move || {
                    if forget.take().is_some() {
                        gone.dismiss();
                    }
                })
            });
            if platform.get() != Some(false) {
                match state.status() {
                    ContextMenuStatus::Open(rect) if shown_for.get() != Some(rect) => {
                        let coordinates = area.borrow().clone();
                        if show_area_menu(&menu, coordinates, rect, items(), &state, &shown_for) {
                            shown_for.set(Some(rect));
                        } else {
                            platform.set(Some(false));
                        }
                    }
                    // (closed by the app while the platform's shows)
                    ContextMenuStatus::Closed if shown_for.take().is_some() => menu.dismiss(),
                    _ => {}
                }
            }
            if platform.get() == Some(false) {
                fallback.representation(&state, items.clone());
            }
        })
    }
}
