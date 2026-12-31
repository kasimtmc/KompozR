//! Windows of the UI's own, as Compose's `androidx.compose.ui.window` ([`Popup`], [`Dialog`]) with an overlay
//! mechanism of KompozR's: a popup's root layout node is emitted inline where it is composed (so composition locals
//! flow into it), split out of its anchor's children into the anchor's overlays, laid out against the host's window
//! after the main tree (its position worked out from its anchor's bounds), drawn after the main tree and hit first. A
//! focusable popup or a dialog on top takes the keys (to its own focus), the back handlers and the accessibility tree;
//! a press outside it dismisses it (if it says so) and goes nowhere else. A non-focusable popup lets input outside it
//! through (a press outside still dismisses it).
//!
//! A popup's coordinates are the host window's: its content's `bounds_in_root` are where it is on the
//! window.
//!
//! Each popup and dialog has its own focus, as each of Compose's windows has its owner (see [`crate::focus`]).
//! (stage 19) Following Android, each has its own `LocalWindowInfo` too: `is_window_focused` true only in the topmost
//! focusable popup or dialog (false under it, and in a non-focusable popup) while the host's window has the focus; on
//! the desktops a popup or a dialog is a layer of its window, whose focus its content reads.
//! Where Compose's platforms differ, a popup or a dialog follows the one [`LocalWindowBehavior`] says (Android's on
//! Android, the desktop's elsewhere): on Android a focusable popup takes Back and Escape before its content (its
//! window's `dispatchKeyEvent`, dismissed on the key's release) and back (its window's overlay back callback), its
//! content's back handlers belonging to the window below; a dialog dismissed by an Escape its content leaves (the
//! dialog's `onKeyUp`), not through its back handlers; a focusable popup that isn't touch modal
//! ([`PopupProperties::touch_modal`]) lets a press outside it through.
//!
//! Windows of the desktop's (Compose Desktop's `Window`, `WindowState`, `application`'s `ApplicationScope`:
//! [`application`]; `singleWindowApplication`'s scope), their menus (a tray icon's: stage 20 WP4c, the KompozR
//! library kompoz-tray's) and a window's menu bar ([`menu`], [`FrameWindowScope::MenuBar`]) are asked for here and shown by the platform's app
//! core; a tray icon's panel too (`Window(popup = WindowPopup(anchor = at))` at the point its `on_action` is given:
//! [`WindowPopup`], KompozR's); (stage 20) a transparent window's backdrop blurred by the system behind it
//! (`Window(backdrop = WindowBackdrop.Blur)`: [`backdrop`], KompozR's); an undecorated window's own frame — rounded
//! corners, a shadow, a backdrop and the band resizing it as one value (`Window(frameStyle =
//! WindowFrameStyle(…))`: [`frame_style`], KompozR's); a window's own frame and title bar where the desktop asks
//! apps for one, the Yurt desktop's (`Window(ownFrame = true)`: [`own_frame`], KompozR's); a window opened over another
//! process's, a desktop portal's dialog over the app that asked for it (`Window(foreignParent =
//! ForeignParent.parse(parentWindow))`: [`foreign_parent`], KompozR's).

pub mod app_icon;
pub mod application;
pub mod backdrop;
pub mod chrome;
mod desktop_popup;
mod dialog;
pub mod foreign_parent;
pub mod frame_style;
pub mod fullscreen;
pub mod menu;
pub mod own_frame;
mod popup;

pub use app_icon::{
    AppIconListener, AppIconSource, app_icon_painter, current_app_icon_painter, next_app_icon_holder,
    set_app_icon_listener, set_app_icon_painter,
};
pub use application::{
    ApplicationControl, ApplicationScope, FrameWindowScope, KompozWindow, LayerAnchor, LayerKeyboard, LayerLevel,
    LocalWindowRegistry, SingleWindowApplicationScope, Window, WindowContent, WindowId, WindowLayer, WindowPlacement,
    WindowPopup, WindowPosition, WindowPositionArgs, WindowProperties, WindowRegistry, WindowRequest, WindowScope,
    WindowState, exit_application, own_frame_applied, remember_window_state, set_application_control,
    window_layout_direction,
};
pub use menu::{
    KeyShortcut, MenuBarScope, MenuItem, MenuItemKind, MenuItemPlacement, MenuItemRole, MenuScope, item_at, menu_items,
    same_items, shortcut_item, shortcut_matches,
};

pub use backdrop::{LocalWindowBackdrop, WindowBackdrop, WindowBackdropInfo, WindowBackdropMaterial};
pub use chrome::{
    RESIZER_THICKNESS, ResizeEdge, WindowAction, WindowButton, WindowHitArea, WindowShape, window_shadow_insets,
};
pub use desktop_popup::{
    PopupPositionProviderAtPosition, remember_component_rect_position_provider, remember_cursor_position_provider,
    remember_popup_position_provider_at_position,
};
pub use dialog::{Dialog, DialogProperties};
pub use foreign_parent::ForeignParent;
pub use frame_style::WindowFrameStyle;
pub use fullscreen::{FullscreenEffect, LocalWindowFullscreen, WindowFullscreen};
pub use own_frame::{
    LocalWindowFrame, LocalWindowFrameThemed, OWN_FRAME_CORNER_RADIUS, OWN_FRAME_DESKTOP, OWN_FRAME_ENV,
    OWN_TITLE_BAR_HEIGHT, OwnFrameDrawing, WindowFrameInfo, WindowFrameTheme, own_frame_drawing, own_frame_wanted,
    own_frame_wanted_here, set_own_frame_drawing,
};
pub use popup::{AlignmentOffsetPositionProvider, Popup, PopupPositionProvider, PopupProperties};

use crate::graphics_context::GraphicsContext;
use crate::host::KompozHost;
use crate::input::{Key, KeyEvent, KeyEventType};
use crate::node::{LayoutNode, Owner};
use crate::unit::Constraints;
use kompoz_graphics::{IntOffset, IntRect, IntSize, LayoutDirection, Offset, Rect};
use kompoz_runtime::KompozitionLocal;
use std::rc::{Rc, Weak};

/// What a popup root is: a popup placed by its provider, or a dialog over the whole window;
/// what dismisses it; the back scope of its handlers.
pub(crate) struct PopupSpec {
    pub(crate) kind: PopupKind,
    /// Whose Compose it follows where they differ (as composed).
    pub(crate) behavior: WindowBehavior,
    pub(crate) on_dismiss_request: Rc<dyn Fn()>,
    /// Its window's navigation (a focusable popup's, a dialog's): where back goes while it is on top.
    pub(crate) navigation: Option<Rc<crate::navigationevent::WindowNavigation>>,
    /// The layout direction where it was composed (its provider's).
    pub(crate) layout_direction: LayoutDirection,
    /// Its window's focus (Compose's owner per window): what its content focuses, kept apart from the windows
    /// below; remembered while it is composed.
    pub(crate) focus: Rc<crate::focus::FocusOwner>,
    /// (stage 19) What its content reads as LocalWindowInfo (its own window's following Android).
    pub(crate) window_info: crate::platform::WindowInfo,
}

pub(crate) enum PopupKind {
    Popup { provider: Rc<dyn PopupPositionProvider>, properties: PopupProperties },
    Dialog { properties: DialogProperties },
}

impl PopupSpec {
    /// Whether it takes the focus, the keys and back while on top (a focusable popup, a dialog).
    pub(crate) fn focusable(&self) -> bool {
        match &self.kind {
            PopupKind::Popup { properties, .. } => properties.focusable,
            PopupKind::Dialog { .. } => true,
        }
    }
    /// Whether a press outside it goes nowhere else (a dialog; a focusable popup that is touch modal: Android's
    /// window without FLAG_NOT_TOUCH_MODAL, Compose for desktop's focused layer).
    pub(crate) fn blocks_input_outside(&self) -> bool {
        match &self.kind {
            PopupKind::Popup { properties, .. } => properties.focusable && properties.touch_modal,
            PopupKind::Dialog { .. } => true,
        }
    }
    fn dismiss_on_back_press(&self) -> bool {
        match &self.kind {
            PopupKind::Popup { properties, .. } => properties.dismiss_on_back_press,
            PopupKind::Dialog { properties } => properties.dismiss_on_back_press,
        }
    }
    pub(crate) fn dismiss_on_click_outside(&self) -> bool {
        match &self.kind {
            PopupKind::Popup { properties, .. } => properties.dismiss_on_click_outside,
            PopupKind::Dialog { properties } => properties.dismiss_on_click_outside,
        }
    }
    fn is_dialog(&self) -> bool {
        matches!(self.kind, PopupKind::Dialog { .. })
    }
}

/// Whose Compose a popup or a dialog follows where Compose's platforms differ (its androidMain window actuals —
/// AndroidPopup's PopupLayout, AndroidDialog's DialogWrapper, material3's Android menus — or its skikoMain ones).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WindowBehavior {
    Android,
    Desktop,
}

impl WindowBehavior {
    /// The platform's: Android's on Android, the desktop's elsewhere (the web's Compose is skiko's too).
    pub fn current() -> WindowBehavior {
        if cfg!(target_os = "android") { WindowBehavior::Android } else { WindowBehavior::Desktop }
    }
}

/// Whose Compose the popups and dialogs below follow ([`WindowBehavior::current`] unless provided: a test of the
/// other platform's provides it).
pub static LocalWindowBehavior: KompozitionLocal<WindowBehavior> =
    KompozitionLocal::new_static(WindowBehavior::current);

/// The overlays of a host: the roots of its popups and dialogs, bottom first.
pub struct Overlays {
    pub(crate) owner: Weak<Owner>,
}

impl Overlays {
    /// The overlays' roots that are in the tree, bottom first (a popup above the window it was opened from, each
    /// after the popups of its anchor's subtree).
    pub fn roots(&self) -> Vec<Rc<LayoutNode>> {
        self.owner.upgrade().map(|o| o.popup_roots()).unwrap_or_default()
    }

    /// How many there are.
    pub fn len(&self) -> usize {
        self.roots().len()
    }

    pub fn is_empty(&self) -> bool {
        self.roots().is_empty()
    }

    /// Draws them over the main tree, bottom first.
    pub(crate) fn draw(&self, canvas: &mut dyn GraphicsContext) {
        for root in self.roots() {
            if root.is_placed() {
                root.draw(canvas);
            }
        }
    }
}

impl LayoutNode {
    /// Whether it is a popup's or a dialog's root.
    pub fn is_popup_root(&self) -> bool {
        self.popup.borrow().is_some()
    }

    /// Whether it is the root of a dialog or a focusable popup that is touch modal (what is below it gets no
    /// pointer input).
    pub fn is_modal_popup_root(&self) -> bool {
        self.popup.borrow().as_ref().is_some_and(|s| s.blocks_input_outside())
    }

    /// The node it is a popup of (the node it was composed in), if it is a popup's root.
    pub fn anchor(&self) -> Option<Rc<LayoutNode>> {
        self.anchor.borrow().upgrade()
    }

    /// The roots of the popups composed in it (not its children).
    pub fn overlays(&self) -> Vec<Rc<LayoutNode>> {
        self.overlays.borrow().clone()
    }

    pub(crate) fn popup_spec(&self) -> Option<Rc<PopupSpec>> {
        self.popup.borrow().clone()
    }

    pub(crate) fn set_popup_spec(&self, spec: Rc<PopupSpec>) {
        *self.popup.borrow_mut() = Some(spec);
        self.request_relayout();
    }

    /// The root of the window it is in: the host's root, or a popup's root.
    pub fn window_root(self: &Rc<Self>) -> Rc<LayoutNode> {
        let mut n = self.clone();
        while let Some(p) = n.parent() {
            n = p;
        }
        n
    }

    /// The path from the host's root to it through anchors: children `(0, index)`, popups `(1, index)` (what orders
    /// the overlays).
    fn tree_path(self: &Rc<Self>) -> Vec<(u8, usize)> {
        let mut path = Vec::new();
        let mut n = self.clone();
        loop {
            if let Some(p) = n.parent() {
                let i = p.children().iter().position(|c| Rc::ptr_eq(c, &n)).unwrap_or(0);
                path.push((0, i));
                n = p;
            } else if let Some(a) = n.anchor() {
                let i = a.overlays().iter().position(|c| Rc::ptr_eq(c, &n)).unwrap_or(0);
                path.push((1, i));
                n = a;
            } else {
                break;
            }
        }
        path.reverse();
        path
    }

    /// Splits the nodes emitted below it: popup roots go to its overlays (attached and detached with it, their
    /// anchor this), the rest are its children (what `set_children` then takes).
    pub(crate) fn split_overlays(self: &Rc<Self>, emitted: Vec<Rc<LayoutNode>>) -> Vec<Rc<LayoutNode>> {
        let (popups, children): (Vec<_>, Vec<_>) = emitted.into_iter().partition(|n| n.is_popup_root());
        if popups.is_empty() && self.overlays.borrow().is_empty() {
            return children;
        }
        let old = self.overlays();
        for o in &old {
            if !popups.iter().any(|p| Rc::ptr_eq(p, o)) {
                if o.is_attached() {
                    o.detach();
                }
                *o.anchor.borrow_mut() = Weak::new();
            }
        }
        *self.overlays.borrow_mut() = popups.clone();
        for p in &popups {
            if !old.iter().any(|o| Rc::ptr_eq(o, p)) {
                *p.anchor.borrow_mut() = Rc::downgrade(self);
                if let Some(owner) = self.owner() {
                    p.attach(&owner);
                }
            }
        }
        if let Some(owner) = self.owner() {
            owner.sort_popups();
        }
        children
    }
}

impl Owner {
    /// The popup roots attached to it, bottom first.
    pub(crate) fn popup_roots(&self) -> Vec<Rc<LayoutNode>> {
        self.popups.borrow().iter().filter_map(Weak::upgrade).filter(|n| n.is_attached()).collect()
    }

    pub(crate) fn has_popups(&self) -> bool {
        !self.popups.borrow().is_empty()
    }

    /// A popup root came into the tree.
    pub(crate) fn register_popup(&self, node: &Rc<LayoutNode>) {
        if let Some(spec) = node.popup_spec() {
            *spec.focus.window_root.borrow_mut() = Rc::downgrade(node);
        }
        self.popups.borrow_mut().push(Rc::downgrade(node));
        self.sort_popups();
        self.semantics_changed();
    }

    /// A popup root left.
    pub(crate) fn unregister_popup(&self, node: &LayoutNode) {
        self.popups.borrow_mut().retain(|w| w.strong_count() > 0 && !std::ptr::eq(w.as_ptr(), node));
        self.request_draw();
        self.semantics_changed();
    }

    /// Orders the popup roots bottom first (by their paths through their anchors).
    pub(crate) fn sort_popups(&self) {
        let mut roots: Vec<(Vec<(u8, usize)>, Rc<LayoutNode>)> =
            self.popup_roots().into_iter().map(|n| (n.tree_path(), n)).collect();
        roots.sort_by(|a, b| a.0.cmp(&b.0));
        *self.popups.borrow_mut() = roots.into_iter().map(|(_, n)| Rc::downgrade(&n)).collect();
    }

    /// The topmost focusable popup's or dialog's root.
    pub(crate) fn top_focusable_popup(&self) -> Option<Rc<LayoutNode>> {
        self.popup_roots().into_iter().rev().find(|r| r.popup_spec().is_some_and(|s| s.focusable()))
    }

    /// The window's size: what the root is measured within.
    pub(crate) fn window_size(&self) -> IntSize {
        self.root_constraints().map_or(IntSize::Zero, |c| IntSize::new(c.max_width, c.max_height))
    }

    /// The constraints a popup root is measured with: the window's (a dialog: exactly).
    pub(crate) fn popup_constraints(&self, node: &LayoutNode) -> Option<Constraints> {
        let spec = node.popup_spec()?;
        let w = self.window_size();
        Some(if spec.is_dialog() {
            Constraints::fixed(w.width, w.height)
        } else {
            Constraints::new(0, w.width, 0, w.height)
        })
    }

    /// Lays the popups out after the main tree, bottom first: each measured in the
    /// window, placed where its provider puts it by its anchor's bounds in the window (what the provider reads
    /// observed: a change places it again), kept in the window when it clips.
    pub(crate) fn layout_popups(&self) {
        for popup in self.popup_roots() {
            let Some(spec) = popup.popup_spec() else { continue };
            let Some(constraints) = self.popup_constraints(&popup) else { continue };
            if popup.measure_pending.get() || popup.last_constraints.get() != Some(constraints) {
                self.remeasure_popup(&popup, constraints);
            }
            let size = popup.measured_size.get();
            let position = match &spec.kind {
                PopupKind::Dialog { .. } => IntOffset::Zero,
                PopupKind::Popup { provider, properties } => {
                    // (the anchor's content: Compose's popup takes its parent layout coordinates)
                    let anchor_bounds = popup.anchor().filter(|a| a.is_attached() && a.is_placed()).map(|a| {
                        let c = a.inner_coordinates();
                        let at = c.position_in_root();
                        IntRect::from_offset_size(IntOffset::new(at.x.round() as i32, at.y.round() as i32), c.size())
                    });
                    let Some(anchor_bounds) = anchor_bounds else { continue };
                    let window = self.window_size();
                    let provider = provider.clone();
                    let direction = spec.layout_direction;
                    let scope = popup.reader_scope(&popup.layout_reads, |n| n.request_relayout());
                    let mut p = self
                        .snapshot_observer()
                        .observe(&scope, || provider.calculate_position(anchor_bounds, window, direction, size));
                    if properties.clipping_enabled {
                        p.x = p.x.min(window.width - size.width).max(0);
                        p.y = p.y.min(window.height - size.height).max(0);
                    }
                    p
                }
            };
            if popup.layout_pending.get() || !popup.placed_once.get() || popup.last_position.get() != position {
                popup.is_placed_by_parent.set(true);
                popup.place_outer_coordinator(position, 0.0, None);
                self.relaid_out.set(self.relaid_out.get() + 1);
                self.request_on_positioned_callback(&popup);
                self.semantics_bounds_changed();
            }
        }
    }
}

/// Whether a press at `position` (the host's window) is outside the popups on top, Compose's way (Compose for
/// desktop's `CanvasLayersComposeScene.processPress`; Android's input dispatcher, which sends ACTION_OUTSIDE to the
/// FLAG_WATCH_OUTSIDE_TOUCH windows above the one touched): going down from the top, each popup the press is
/// outside of is told (dismissed if it says so); the first popup it is inside of, focusable or not, takes it and
/// the ones below are told nothing; the first touch-modal popup it is outside of (a focusable one: Compose for
/// desktop's focused layer, Android's window without FLAG_NOT_TOUCH_MODAL; a dialog too) is dismissed if it says so
/// and the press goes nowhere else (true). A non-focusable popup, or a focusable one that isn't touch modal, lets
/// the press through as it is dismissed. Nothing keeps a popup open for a press on its anchor:
/// Compose has no such rule; a focusable menu's anchor pressed closes the menu and the
/// press goes no further.
pub(crate) fn press_outside_popup(host: &KompozHost, position: Offset) -> bool {
    let roots = host.overlays.roots();
    for root in roots.into_iter().rev() {
        let Some(spec) = root.popup_spec() else { continue };
        if !root.is_placed() {
            continue;
        }
        if dismiss_bounds(&root, &spec).contains(position) {
            // Compose's `layer.contains(position)`: the press is this popup's (hit first); the ones below don't hear
            // of it, a focusable one below included.
            return false;
        }
        if spec.blocks_input_outside() {
            if spec.dismiss_on_click_outside() {
                let dismiss = spec.on_dismiss_request.clone();
                dismiss();
            }
            return true;
        }
        if spec.dismiss_on_click_outside() {
            let dismiss = spec.on_dismiss_request.clone();
            dismiss();
        }
    }
    false
}

/// The window a gesture whose first finger goes down at `position` belongs to, where the desktop gives a gesture to
/// one window (Compose for desktop's `processPress`: the topmost layer containing the press, else the main one, is
/// the `gestureOwner` every finger joining it goes to): the popup's root or the main tree's. None following Android,
/// where each finger goes to the window under it (split touch), or with no popup (one window: nothing to choose).
pub(crate) fn gesture_owner(host: &KompozHost, position: Offset) -> Option<Rc<LayoutNode>> {
    let mut behavior = None;
    for root in host.overlays.roots().into_iter().rev() {
        let Some(spec) = root.popup_spec() else { continue };
        if !root.is_placed() {
            continue;
        }
        behavior.get_or_insert(spec.behavior);
        if dismiss_bounds(&root, &spec).contains(position) {
            return (spec.behavior == WindowBehavior::Desktop).then_some(root);
        }
        if spec.blocks_input_outside() {
            return None; // (the press went nowhere: press_outside_popup)
        }
    }
    (behavior == Some(WindowBehavior::Desktop)).then(|| host.root().clone())
}

/// The keys a window on top takes before its content, Android's way (AndroidPopup's PopupLayout
/// `dispatchKeyEvent`, from PopupWindow): a focusable popup on top that is dismissed by back, following Android,
/// takes Back and Escape going down (a repeat goes on to its content) and is dismissed as the key comes up.
/// Whether the key was taken.
pub(crate) fn window_takes_key_first(host: &KompozHost, event: &KeyEvent) -> bool {
    let Some(root) = host.overlays.owner.upgrade().and_then(|o| o.top_focusable_popup()) else { return false };
    let Some(spec) = root.popup_spec() else { return false };
    let PopupKind::Popup { .. } = spec.kind else { return false };
    if spec.behavior != WindowBehavior::Android || !spec.dismiss_on_back_press() {
        return false;
    }
    if event.key != Key::Back && event.key != Key::Escape {
        return false;
    }
    track_window_key(host, &root, &spec, event)
}

/// A key the content of the window on top left, Android's way: whether it was taken, none if it goes back as on the
/// desktop (Escape and Back going down: the window's back handlers). A dialog on top that is dismissed by back
/// (AndroidDialog's DialogWrapper `onKeyUp`, Android's `Dialog.onKeyDown`) tracks an Escape going down and is
/// dismissed as it comes up — directly, its back handlers left out (Back goes back as on the desktop:
/// `onBackPressed`, its handlers first). A focusable popup on top (PopupLayout, a window of its own) leaves it to
/// nothing: its back is its window's back callback, which keys don't reach (what it takes of them it took first).
pub(crate) fn window_takes_unused_key(host: &KompozHost, event: &KeyEvent) -> Option<bool> {
    let root = host.overlays.owner.upgrade().and_then(|o| o.top_focusable_popup())?;
    let spec = root.popup_spec()?;
    if spec.behavior != WindowBehavior::Android {
        return None;
    }
    match spec.kind {
        PopupKind::Popup { .. } => Some(false),
        PopupKind::Dialog { .. } if spec.dismiss_on_back_press() && event.key == Key::Escape => {
            Some(track_window_key(host, &root, &spec, event))
        }
        PopupKind::Dialog { .. } => None,
    }
}

/// Android's key tracking (`KeyEvent.DispatcherState`): a key going down starts being tracked by the window (taken;
/// one already tracked is a repeat, which goes on), its release while tracked dismisses it (taken).
fn track_window_key(host: &KompozHost, root: &Rc<LayoutNode>, spec: &PopupSpec, event: &KeyEvent) -> bool {
    let input = host.input.borrow();
    let tracked =
        input.window_key.borrow().as_ref().is_some_and(|(w, k)| *k == event.key && w.as_ptr() == Rc::as_ptr(root));
    match event.r#type {
        KeyEventType::KeyDown => {
            if tracked {
                return false;
            }
            *input.window_key.borrow_mut() = Some((Rc::downgrade(root), event.key));
            true
        }
        KeyEventType::KeyUp => {
            if !tracked {
                return false;
            }
            *input.window_key.borrow_mut() = None;
            drop(input);
            let dismiss = spec.on_dismiss_request.clone();
            dismiss();
            true
        }
        KeyEventType::Unknown => false,
    }
}

/// What counts as inside a popup: its bounds; a dialog's, its content's.
fn dismiss_bounds(root: &Rc<LayoutNode>, spec: &PopupSpec) -> Rect {
    let node = if spec.is_dialog() { root.children().into_iter().next() } else { Some(root.clone()) };
    match node {
        Some(n) if n.is_placed() => n.coordinates().bounds_in_root(),
        _ => Rect::Zero,
    }
}

impl Owner {
    fn remeasure_popup(&self, popup: &Rc<LayoutNode>, constraints: Constraints) {
        if popup.intrinsics_usage_by_parent.get() == crate::node::UsageByParent::NotUsed {
            popup.clear_subtree_intrinsics_usage();
        }
        popup.remeasure(constraints);
        self.relaid_out.set(self.relaid_out.get() + 1);
    }
}
