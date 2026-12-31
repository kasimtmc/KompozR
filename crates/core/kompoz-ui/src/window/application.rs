//! Windows of their own on the desktop and the application they belong to, as Compose Desktop's (CMP ui-desktop's
//! Window.desktop.kt, WindowState, WindowPosition, WindowPlacement, Application.desktop.kt):
//! [`Window`] is composed while the window should be open, its content composed in a composition of its own (the
//! platform's app core gives it a host of its own, a GPU device and a platform window) that shares the app's state
//! and sees the composition locals where `Window` is called (the theme, the app's own), the window's own locals
//! (its density, its focus, its lifecycle) over them; it closes as it leaves the composition.
//!
//! ```text
//! fn main() -> ExitCode {
//!     application(|app: &ApplicationScope| {
//!         let app = app.clone();
//!         Window(on_close_request = move || app.exit_application(), title = "KompozR".to_string(),
//!                content = |_: &FrameWindowScope| App());
//!     })
//! }
//! ```
//!
//! What a window asks for ([`WindowRequest`]) is registered with the host it is composed in ([`WindowRegistry`]):
//! the platform's app core opens, keeps up to date and closes the windows of every host it runs. With
//! `App::run` the app's own window is the main one (closing it ends the app); with `application { }`
//! the app's composition has no window of its own (Compose Desktop's), and ends with
//! [`ApplicationScope::exit_application`] or when nothing is left in it (no window, no effect's coroutine running —
//! Compose Desktop's active composition: a desktop portal's backend serving requests with none open —, no keep-alive
//! held: a tray icon's, [`WindowRegistry::keeps_alive`]).
//!
//! On Android and the web, which give an app one window, a `Window` isn't shown (the platforms report one window).

use super::backdrop::WindowBackdrop;
use super::foreign_parent::ForeignParent;
use super::frame_style::WindowFrameStyle;
use super::menu::{MenuBarScope, MenuItem, MenuItemKind, item_at, same_items, shortcut_item};
use crate::alignment::Alignment;
use crate::draw::Painter;
use crate::input::KeyEvent;
use crate::platform::LocalLayoutDirection;
use kompoz_graphics::{Dp, DpSize, IntOffset, LayoutDirection, Offset, ShapeShadow};
use kompoz_runtime::{
    DisposableEffect, KompozitionLocal, KompozitionLocalContext, MutableState, SavedValue, Saver, SideEffect,
    current_kompozition_local_context, kompozable, kompozable_block, mutable_confined_state_of,
    mutable_confined_state_of_with_policy, mutable_state_of, never_equal_policy, on_dispose, remember,
    remember_saveable_with,
};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::{Rc, Weak};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

/// A window of the app's, as the platform's app core knows it: the main one's ([`WindowId::MAIN`]), a [`Window`]'s
/// (its request's, for the window's life), or the app's composition without a window ([`WindowId::APPLICATION`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug, Default)]
pub struct WindowId(pub u64);

impl WindowId {
    /// The app's own window (`App::run`'s).
    pub const MAIN: WindowId = WindowId(0);
    /// The app's composition, which has no window (`application { }`'s).
    pub const APPLICATION: WindowId = WindowId(u64::MAX);

    /// A new id for a window of its own (never 0 nor the application's).
    pub fn next() -> WindowId {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        WindowId(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// How a window is placed on the screen (Compose Desktop's WindowPlacement).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum WindowPlacement {
    /// Where its position and size put it.
    #[default]
    Floating,
    /// As big as the screen leaves room for (its size and position are the system's while it is).
    Maximized,
    /// All of the screen, without decorations.
    Fullscreen,
}

/// Where a window is on the screen (Compose Desktop's WindowPosition): where the platform puts it, aligned in the
/// screen, or at a point (dp from the screen's top left).
#[derive(Clone, PartialEq, Debug, Default)]
pub enum WindowPosition {
    /// The platform's (Compose's `WindowPosition.PlatformDefault`).
    #[default]
    PlatformDefault,
    /// Aligned in the screen's area (Compose's `WindowPosition.Aligned`).
    Aligned(Alignment),
    /// At `x`, `y` dp from the screen's top left (Compose's `WindowPosition.Absolute`).
    Absolute { x: Dp, y: Dp },
}

impl WindowPosition {
    /// Its x (unspecified unless absolute).
    pub fn x(&self) -> Dp {
        match self {
            WindowPosition::Absolute { x, .. } => *x,
            _ => Dp::Unspecified,
        }
    }
    /// Its y (unspecified unless absolute).
    pub fn y(&self) -> Dp {
        match self {
            WindowPosition::Absolute { y, .. } => *y,
            _ => Dp::Unspecified,
        }
    }
    /// Whether it is a point (absolute).
    pub fn is_specified(&self) -> bool {
        matches!(self, WindowPosition::Absolute { .. })
    }
}

/// Compose Desktop's `WindowPosition(x, y)` and `WindowPosition(alignment)`: its overloads by their arguments.
#[allow(non_snake_case)]
pub fn WindowPosition(args: impl WindowPositionArgs) -> WindowPosition {
    args.position()
}

/// What [`WindowPosition()`](fn@WindowPosition) is given, each overload by its types.
pub trait WindowPositionArgs {
    fn position(self) -> WindowPosition;
}
/// Kotlin: `WindowPosition(x: Dp, y: Dp)`
impl WindowPositionArgs for (Dp, Dp) {
    fn position(self) -> WindowPosition {
        WindowPosition::Absolute { x: self.0, y: self.1 }
    }
}
/// Kotlin: `WindowPosition(alignment: Alignment)`
impl WindowPositionArgs for Alignment {
    fn position(self) -> WindowPosition {
        WindowPosition::Aligned(self)
    }
}

/// A window shown as a tray icon's panel ([`Window`]'s `popup`, as the panels' own applets are):
/// no title bar, above the other windows, out of the taskbar, placed next to `anchor` (screen coordinates as the
/// platform has them: the KompozR library kompoz-tray's `Tray`'s `on_action` gives them; none: where the platform
/// puts it). Its
/// `on_close_request` is called as Escape goes unused in it, and as it loses the keyboard's focus (a click elsewhere;
/// not in its first 300 ms, when the click on the icon that opened it may still be taking the focus) unless
/// `dismiss_on_focus_loss` is false (as Compose's `PopupProperties`' `dismissOnClickOutside`: a file dragged to it
/// from a file manager, whose click takes the focus, leaves it open; the app closes it itself, its icon clicked
/// again). `focus_on_hover` gives it the keyboard as the pointer comes over it, not only as it is clicked (its
/// shortcuts, Ctrl+V, without a click).
///
/// Wayland: a wlr-layer-shell surface on the anchor's output, at its edge nearer the anchor (the panel's), the
/// keyboard on demand — exclusive while the pointer is on it with `focus_on_hover` —; where the compositor has no
/// layer-shell (GNOME) a plain undecorated window, which can't take the keyboard on hover (the compositor gives it as
/// it is clicked). X11: an undecorated utility window kept above, out of the taskbar and the pager, in the anchor's
/// monitor's work area (the input focus set as the pointer enters). Windows: a `WS_POPUP` tool window, topmost, in
/// the work area (made the foreground window as the mouse comes). macOS: a window at the pop-up menus' level (the key
/// window, the app activated, as the pointer comes). Read as the window opens: a window given, losing or changing its
/// popup or its [`WindowLayer`] is opened again (one rule for the two roles).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WindowPopup {
    pub anchor: Option<IntOffset>,
    pub dismiss_on_focus_loss: bool,
    pub focus_on_hover: bool,
}

impl Default for WindowPopup {
    fn default() -> Self {
        WindowPopup { anchor: None, dismiss_on_focus_loss: true, focus_on_hover: false }
    }
}

/// A tray icon's panel's popup.
#[kompoz_runtime::named(type)]
pub fn WindowPopup(
    #[default(None)] anchor: Option<IntOffset>,
    #[default(true)] dismiss_on_focus_loss: bool,
    #[default(false)] focus_on_hover: bool,
) -> WindowPopup {
    WindowPopup { anchor, dismiss_on_focus_loss, focus_on_hover }
}

/// (stage 21, KompozR's own) Where a [`WindowLayer`] is attached on its screen, as Compose's `Alignment` and
/// `AbsoluteAlignment` name a side: three sets of names, on no side, the layout direction's and the screen's.
///
/// - On no side, the same in every direction: `Top` and `Bottom` stretch along that edge (the window's own size across
///   it), `Center` keeps the window's own size in the middle, `Fill` is the whole screen (on macOS its visible frame:
///   below the menu bar, beside the Dock).
/// - Relative, flipped right to left: `Start` and `End` stretch along the side edge where a line of text starts and
///   ends, as `Left` and `Right` do; the corners `TopStart`, `TopEnd`, `BottomStart` and `BottomEnd` keep the window's
///   own size. In a left-to-right layout `Start` is the left and `TopEnd` the top right; in a right-to-left one
///   `Start` is the right and `TopEnd` the top left.
/// - Physical, never flipped: `Left`, `Right` (along those edges), `TopLeft`, `TopRight`, `BottomLeft`, `BottomRight`.
///
/// The direction is the one at the `Window(…)` call site, as Compose Desktop's window takes it: a
/// `LocalLayoutDirection` provided around the window, else the system's language (or `KOMPOZ_LAYOUT_DIRECTION`). One
/// provided inside the window's content does not move the layer. As the direction changes while the window is open,
/// the window moves to the anchor it now names (it isn't opened again). `Top`, `Bottom`, `Start`, `End`, `Left` and
/// `Right` can reserve space (`reserve_space`).
///
/// [`WindowLayer`]'s `margin` keeps the window off every edge it is attached to: a `Top` panel of an 8 dp margin is
/// 8 dp from the screen's top, left and right edges; a corner is that far in from both its edges; `Fill` from all four;
/// `Center` from none.
// Adding a variant: extend `kompoz_platform::resolve_anchor` (its fallback is `Top`) and the platforms' placement.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
#[non_exhaustive]
pub enum LayerAnchor {
    #[default]
    Top,
    Bottom,
    Center,
    Fill,
    Start,
    End,
    TopStart,
    TopEnd,
    BottomStart,
    BottomEnd,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

/// (stage 21, KompozR's own) How far in front a [`WindowLayer`] is, as the desktop's own layers are ordered:
/// `Background` (a wallpaper) behind the windows' icons, `Bottom` behind the windows, `Top` (a panel) above them,
/// `Overlay` (a launcher) above all of it, full-screen windows too.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum LayerLevel {
    Background,
    Bottom,
    #[default]
    Top,
    Overlay,
}

/// (stage 21, KompozR's own) When a [`WindowLayer`] takes the keyboard: never with `LayerKeyboard::None` (a panel
/// that is only clicked), `OnDemand` as it is clicked (a launcher's search field), `Exclusive` as it opens (a lock
/// screen) — and keeps it until it closes on Wayland's `Top` and `Overlay` layers only; elsewhere (Wayland's lower
/// layers, X11, Windows, macOS) the user can click another window and take it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum LayerKeyboard {
    None,
    #[default]
    OnDemand,
    Exclusive,
}

/// (stage 21, KompozR's own: Compose Desktop has no layers) A window shown as a layer of the desktop ([`Window`]'s
/// `layer`): a panel, a launcher, an overlay. No title bar, no taskbar button; attached to `anchor` of a screen
/// ([`LayerAnchor`]: a relative one flipped right to left), `margin` away from every edge it is attached to, in front
/// or behind the other windows as `level` says, taking the keyboard as `keyboard` says. With `reserve_space` (an edge
/// anchor only: `Top`, `Bottom`, `Start`, `End`, `Left`, `Right`) the other windows keep out of its thickness (its size
/// across that edge), as of a panel's. The platform picks the screen. Built only through `WindowLayer(…)`. With
/// `close_on_escape` (a launcher's, a menu's) its `on_close_request` is called as the Escape key goes unused in it
/// where it has the keyboard (never with `LayerKeyboard::None`; `OnDemand` once it is clicked); without it (the
/// default: a panel) Escape is only its content's. A `Window` that isn't `focusable` takes the keyboard as
/// `LayerKeyboard::None` does, whatever `keyboard` says, on every platform.
///
/// Wayland: a wlr-layer-shell surface (the layers' levels, anchors, margins, exclusive zone and keyboard interactivity
/// as the protocol has them); where the compositor has no layer-shell (GNOME) a plain undecorated window of its own
/// size, which cannot reserve space or keep in front. X11: an undecorated window of the dock type on an edge whether or
/// not it reserves (a `Fill`, `Center` or corner one of the utility type), kept above or below the others as `level`
/// says, with a strut for `reserve_space` (none on an edge between two monitors, which EWMH cannot reserve alone), its
/// margin and size in pixels at the desktop's scale as it is now (`Xft.dpi` followed). Windows: a `WS_POPUP` tool
/// window, an appbar (`SHAppBarMessage`) for `reserve_space`, topmost for the levels above `Bottom` (a `Top` appbar
/// behind a full-screen app while one is up). macOS: a borderless window at a window level as `level` says (`Top` above
/// the app windows, below the Dock and the menu bar; `Overlay` above them), out of the Dock and Mission Control;
/// `reserve_space` has no system to ask and is ignored. Wayland's compositor can take a layer surface away (its output
/// gone): the window is opened again on the output the compositor picks (as soon as there is one), its content kept,
/// never closed by it. Read as the window opens (given, taken away or changed, the window is opened again, as for a
/// popup; a change of the layout direction at the `Window(…)` call, which a relative anchor follows, only moves it:
/// [`LayerAnchor`]). It is not closed as the focus goes elsewhere (a popup's). A window can't be both a popup and a
/// layer: `Window` panics given both. Undecorated and transparent, its corners and shadow follow the `Window`'s
/// `corner_radius` and `shadow` on every platform (its content clipped, its backdrop rounded; the shadow outside it,
/// the clicks there going to what is behind it), the layer itself where `margin` says and reserving its own thickness
/// alone; on an edge it is attached to the shadow reaches no farther than `margin` (none beyond the screen's edge).
#[derive(Clone, Copy, PartialEq, Debug)]
#[non_exhaustive]
pub struct WindowLayer {
    pub anchor: LayerAnchor,
    pub level: LayerLevel,
    pub keyboard: LayerKeyboard,
    /// Only for an edge anchor: keeps the other windows out of the window's thickness.
    pub reserve_space: bool,
    /// The distance from every edge it is attached to (none for `Center`).
    pub margin: Dp,
    /// Whether an Escape its content leaves unused calls the window's `on_close_request` (a launcher's, a menu's),
    /// where it has the keyboard; off by default (a panel isn't closed by a key).
    pub close_on_escape: bool,
}

impl Default for WindowLayer {
    fn default() -> Self {
        WindowLayer {
            anchor: LayerAnchor::Top,
            level: LayerLevel::Top,
            keyboard: LayerKeyboard::OnDemand,
            reserve_space: false,
            margin: Dp(0.0),
            close_on_escape: false,
        }
    }
}

/// (stage 21, KompozR's own) A window shown as a layer of the desktop.
#[kompoz_runtime::named(type)]
pub fn WindowLayer(
    #[default(LayerAnchor::Top)] anchor: LayerAnchor,
    #[default(LayerLevel::Top)] level: LayerLevel,
    #[default(LayerKeyboard::OnDemand)] keyboard: LayerKeyboard,
    #[default(false)] reserve_space: bool,
    #[default(Dp(0.0))] margin: Dp,
    #[default(false)] close_on_escape: bool,
) -> WindowLayer {
    WindowLayer { anchor, level, keyboard, reserve_space, margin, close_on_escape }
}

/// A window's state (Compose Desktop's WindowState), observable and set from code (the window follows at its next
/// frame) and by the user (the window's changes read back into it): how it is placed, whether it is minimized,
/// where it is, its size (dp); and [`to_front`](WindowState::to_front).
#[derive(Clone)]
pub struct WindowState {
    placement: MutableState<WindowPlacement>,
    is_minimized: MutableState<bool>,
    position: MutableState<WindowPosition>,
    size: MutableState<DpSize>,
    /// `to_front`s asked so far (the app core does each once).
    front_requests: MutableState<u64>,
}

impl PartialEq for WindowState {
    fn eq(&self, other: &Self) -> bool {
        self.size == other.size
    }
}

impl fmt::Debug for WindowState {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("WindowState")
            .field("placement", &self.placement.peek())
            .field("is_minimized", &self.is_minimized.peek())
            .field("position", &self.position.peek())
            .field("size", &self.size.peek())
            .finish()
    }
}

impl Default for WindowState {
    fn default() -> Self {
        WindowState::new(
            WindowPlacement::Floating,
            false,
            WindowPosition::PlatformDefault,
            DpSize(Dp(800.0), Dp(600.0)),
        )
    }
}

impl WindowState {
    pub fn new(placement: WindowPlacement, is_minimized: bool, position: WindowPosition, size: DpSize) -> WindowState {
        WindowState {
            placement: mutable_state_of(placement),
            is_minimized: mutable_state_of(is_minimized),
            position: mutable_confined_state_of(position),
            size: mutable_state_of(size),
            front_requests: mutable_state_of(0),
        }
    }

    pub fn placement(&self) -> WindowPlacement {
        self.placement.get()
    }
    pub fn set_placement(&self, placement: WindowPlacement) {
        self.placement.set(placement);
    }
    pub fn is_minimized(&self) -> bool {
        self.is_minimized.get()
    }
    pub fn set_is_minimized(&self, minimized: bool) {
        self.is_minimized.set(minimized);
    }
    pub fn position(&self) -> WindowPosition {
        self.position.get()
    }
    pub fn set_position(&self, position: WindowPosition) {
        self.position.set(position);
    }
    pub fn size(&self) -> DpSize {
        self.size.get()
    }
    pub fn set_size(&self, size: DpSize) {
        self.size.set(size);
    }

    /// The window to the front, restored if it is minimized, the keyboard's focus given to it
    /// (Compose Desktop's `window.toFront()`, [`KompozWindow::to_front`]). Wayland lets a
    /// window come forward only with an activation token (xdg-activation): the compositor may only mark it as
    /// wanting attention.
    pub fn to_front(&self) {
        self.is_minimized.set(false);
        self.front_requests.set(self.front_requests.peek() + 1);
    }

    /// The `to_front`s asked so far, read without observing (the platform's app core does each once).
    pub fn to_front_requests(&self) -> u64 {
        self.front_requests.peek()
    }

    /// What it holds, read without observing (the platform's app core's view of it).
    pub fn peek(&self) -> (WindowPlacement, bool, WindowPosition, DpSize) {
        (self.placement.peek(), self.is_minimized.peek(), self.position.peek(), self.size.peek())
    }

    /// Compose's `WindowStateImpl.Saver(unspecifiedPosition)`: its placement, whether it is minimized, its position
    /// (an unspecified one restored as `unspecified_position`), its size.
    pub fn saver(unspecified_position: WindowPosition) -> Saver<WindowState> {
        Saver::new(
            |s: &WindowState| {
                let (placement, minimized, position, size) = s.peek();
                let size_or_zero = if size.is_specified() { size } else { DpSize::Zero };
                SavedValue::list([
                    SavedValue::Int(placement as i64),
                    SavedValue::Bool(minimized),
                    SavedValue::Bool(position.is_specified()),
                    SavedValue::Double(position.x().0 as f64),
                    SavedValue::Double(position.y().0 as f64),
                    SavedValue::Double(size_or_zero.width.0 as f64),
                    SavedValue::Double(size_or_zero.height.0 as f64),
                    SavedValue::Bool(size.is_specified()),
                ])
            },
            move |saved: &SavedValue| {
                let l = saved.as_list()?;
                let placement = match l.first()?.as_int()? {
                    1 => WindowPlacement::Maximized,
                    2 => WindowPlacement::Fullscreen,
                    _ => WindowPlacement::Floating,
                };
                let float = |i: usize| l.get(i).and_then(SavedValue::as_f64).map(|v| Dp(v as f32));
                let position = if l.get(2)?.as_bool()? {
                    WindowPosition::Absolute { x: float(3)?, y: float(4)? }
                } else {
                    unspecified_position.clone()
                };
                let size = if l.get(7).and_then(SavedValue::as_bool) != Some(false) {
                    DpSize(float(5)?, float(6)?)
                } else {
                    DpSize::Unspecified
                };
                Some(WindowState::new(placement, l.get(1)?.as_bool()?, position, size))
            },
        )
    }
}

/// A window's state (Compose Desktop's `WindowState(placement, isMinimized, position, size)`), not remembered.
#[kompoz_runtime::named(type)]
pub fn WindowState(
    #[default(WindowPlacement::Floating)] placement: WindowPlacement,
    #[default(false)] is_minimized: bool,
    #[default(WindowPosition::PlatformDefault)] position: WindowPosition,
    #[default(DpSize(Dp(800.0), Dp(600.0)))] size: DpSize,
) -> WindowState {
    WindowState::new(placement, is_minimized, position, size)
}

/// A window's state remembered, and saved with the app's state (Compose Desktop's `rememberWindowState`).
#[kompozable]
pub fn remember_window_state(
    #[default(WindowPlacement::Floating)] placement: WindowPlacement,
    #[default(false)] is_minimized: bool,
    #[default(WindowPosition::PlatformDefault)] position: WindowPosition,
    #[default(DpSize(Dp(800.0), Dp(600.0)))] size: DpSize,
) -> WindowState {
    let saver = WindowState::saver(position.clone());
    remember_saveable_with(&saver, move || WindowState::new(placement, is_minimized, position, size))
}

/// What a window looks like and does, as its `Window` says (all but its state and content).
#[derive(Clone)]
pub struct WindowProperties {
    pub title: String,
    pub visible: bool,
    pub icon: Option<Rc<dyn Painter>>,
    pub undecorated: bool,
    pub transparent: bool,
    pub resizable: bool,
    /// (stage 20, KompozR's own) An undecorated transparent window's rounded corners (0: square).
    pub corner_radius: Dp,
    /// (stage 20, KompozR's own) The shadow around an undecorated transparent window, outside its bounds.
    pub shadow: Option<ShapeShadow>,
    /// (stage 20, KompozR's own) Whether KompozR's band inside an undecorated resizable window's edges resizes it
    /// (`WindowFrameStyle::resize_band`).
    pub resize_band: bool,
    pub enabled: bool,
    pub focusable: bool,
    pub always_on_top: bool,
    /// A tray icon's panel ([`WindowPopup`]; none: a window of its own). Read as it opens: given, taken away or
    /// changed, the window is opened again (as for `layer`).
    pub popup: Option<WindowPopup>,
    /// (stage 21, KompozR's own) A layer of the desktop ([`WindowLayer`]; none: a window of its own). Not with `popup`.
    /// Read as it opens: given, taken away or changed, the window is opened again (as for `popup`).
    pub layer: Option<WindowLayer>,
    /// (stage 20) What the system draws behind the transparent window ([`WindowBackdrop`], KompozR's).
    pub backdrop: WindowBackdrop,
    /// (stage 20, KompozR's own) Whether the window draws its own frame and title bar ([`own_frame`](super::own_frame)):
    /// its `Window` asked for it and the desktop wants it (or it is forced). Then `undecorated` and `transparent` are
    /// set, its corners and shadow the own frame's where its parameters give none.
    pub own_frame: bool,
    /// (stage 20, KompozR's own) Whether the window shows a Minimize button and the window manager minimizes it on
    /// the user's request (`Window(minimizable = false)`: a dialog's). The app's own `WindowState` still minimizes it.
    pub minimizable: bool,
    /// (stage 20, KompozR's own) Whether the window shows a Maximize button, and its title bar's double click and the
    /// window manager maximize it on the user's request (`Window(maximizable = false)`: a dialog's). The app's own
    /// `WindowState` still maximizes it.
    pub maximizable: bool,
    /// (stage 20, KompozR's own) The window of another process's it opens over, as its child ([`ForeignParent`]: a
    /// desktop portal's dialog's parent; none: a window of its own).
    pub foreign_parent: Option<ForeignParent>,
}

impl PartialEq for WindowProperties {
    fn eq(&self, o: &Self) -> bool {
        let icons = match (&self.icon, &o.icon) {
            (None, None) => true,
            (Some(a), Some(b)) => a.painter_eq(&**b),
            _ => false,
        };
        icons
            && self.title == o.title
            && self.visible == o.visible
            && self.undecorated == o.undecorated
            && self.transparent == o.transparent
            && self.resizable == o.resizable
            && self.corner_radius == o.corner_radius
            && self.shadow == o.shadow
            && self.resize_band == o.resize_band
            && self.enabled == o.enabled
            && self.focusable == o.focusable
            && self.always_on_top == o.always_on_top
            && self.popup == o.popup
            && self.layer == o.layer
            && self.backdrop == o.backdrop
            && self.own_frame == o.own_frame
            && self.minimizable == o.minimizable
            && self.maximizable == o.maximizable
            && self.foreign_parent == o.foreign_parent
    }
}

impl fmt::Debug for WindowProperties {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("WindowProperties")
            .field("title", &self.title)
            .field("visible", &self.visible)
            .field("icon", &self.icon.is_some())
            .field("undecorated", &self.undecorated)
            .field("transparent", &self.transparent)
            .field("resizable", &self.resizable)
            .field("corner_radius", &self.corner_radius)
            .field("shadow", &self.shadow)
            .field("resize_band", &self.resize_band)
            .field("enabled", &self.enabled)
            .field("focusable", &self.focusable)
            .field("always_on_top", &self.always_on_top)
            .field("popup", &self.popup)
            .field("layer", &self.layer)
            .field("backdrop", &self.backdrop)
            .field("own_frame", &self.own_frame)
            .field("minimizable", &self.minimizable)
            .field("maximizable", &self.maximizable)
            .field("foreign_parent", &self.foreign_parent)
            .finish()
    }
}

impl Default for WindowProperties {
    fn default() -> Self {
        WindowProperties {
            title: "Untitled".into(),
            visible: true,
            icon: None,
            undecorated: false,
            transparent: false,
            resizable: true,
            corner_radius: Dp(0.0),
            shadow: None,
            resize_band: true,
            enabled: true,
            focusable: true,
            always_on_top: false,
            popup: None,
            layer: None,
            backdrop: WindowBackdrop::None,
            own_frame: false,
            minimizable: true,
            maximizable: true,
            foreign_parent: None,
        }
    }
}

type KeyHandler = Rc<dyn Fn(&KeyEvent) -> bool>;
/// A window's content, given its scope.
pub type WindowContent = Rc<dyn Fn(&FrameWindowScope)>;

/// A window the composition asks for: what the platform's app core opens, keeps up to date
/// and closes. Its content is composed in a host of its own ([`KompozHost::new_window`](crate::KompozHost)), with the
/// caller's composition locals provided ([`locals`](WindowRequest::locals)), recomposed as its caller is.
pub struct WindowRequest {
    id: WindowId,
    properties: RefCell<WindowProperties>,
    state: RefCell<WindowState>,
    on_close_request: RefCell<Rc<dyn Fn()>>,
    on_preview_key_event: RefCell<KeyHandler>,
    on_key_event: RefCell<KeyHandler>,
    /// Its content, set as its caller recomposes (never equal: the window's composition composes it again).
    content: MutableState<WindowContent>,
    /// The composition locals where `Window` is called.
    locals: MutableState<KompozitionLocalContext>,
    /// Bumped as its properties change (the platform's window follows).
    version: Cell<u64>,
    menu_bar: MenuBarSlot,
    /// Moves its content asked for (`WindowDraggableArea`'s drags: where each began, px in the window), for the
    /// platform's app core to hand to the window manager once the host is done.
    moves: RefCell<Vec<Offset>>,
}

/// A window's menu bar ([`FrameWindowScope::MenuBar`]): its menus as last composed (their callbacks the latest),
/// what is shown (set only as what it shows changes: what the drawn bar reads), bumped as that changes, whose
/// `MenuBar` it is, and what the drawn bar does with the window's keys (before its focused path sees them: an open
/// menu's navigation; after: its mnemonics).
struct MenuBarSlot {
    latest: RefCell<Option<Vec<MenuItem>>>,
    shown: MutableState<Option<Rc<Vec<MenuItem>>>>,
    version: Cell<u64>,
    owner: Cell<u64>,
    keys: RefCell<Option<(KeyHandler, KeyHandler)>>,
}

impl MenuBarSlot {
    fn new() -> MenuBarSlot {
        MenuBarSlot {
            latest: RefCell::new(None),
            shown: mutable_confined_state_of_with_policy(None, never_equal_policy()),
            version: Cell::new(0),
            owner: Cell::new(0),
            keys: RefCell::new(None),
        }
    }
}

impl WindowRequest {
    /// A request with `properties` and `state`, its content `content`, the locals `locals` (a test's, or a
    /// platform's own window made from code).
    pub fn new(
        properties: WindowProperties,
        state: WindowState,
        on_close_request: Rc<dyn Fn()>,
        content: WindowContent,
        locals: KompozitionLocalContext,
    ) -> WindowRequest {
        let no_key: KeyHandler = Rc::new(|_: &KeyEvent| false);
        WindowRequest {
            id: WindowId::next(),
            properties: RefCell::new(properties),
            state: RefCell::new(state),
            on_close_request: RefCell::new(on_close_request),
            on_preview_key_event: RefCell::new(no_key.clone()),
            on_key_event: RefCell::new(no_key),
            content: mutable_confined_state_of_with_policy(content, never_equal_policy()),
            locals: mutable_confined_state_of(locals),
            version: Cell::new(0),
            menu_bar: MenuBarSlot::new(),
            moves: RefCell::new(Vec::new()),
        }
    }

    pub fn id(&self) -> WindowId {
        self.id
    }
    /// What it looks like and does now.
    pub fn properties(&self) -> WindowProperties {
        self.properties.borrow().clone()
    }
    /// Its title now.
    pub fn title(&self) -> String {
        self.properties.borrow().title.clone()
    }
    pub fn visible(&self) -> bool {
        self.properties.borrow().visible
    }
    /// Its state (the one its `Window` was given last).
    pub fn state(&self) -> WindowState {
        self.state.borrow().clone()
    }
    /// The user closing it (its title bar's ×, Alt+F4): its `on_close_request`.
    pub fn close_requested(&self) {
        let f = self.on_close_request.borrow().clone();
        f();
    }
    /// Its key handlers (Compose Desktop's window's `onPreviewKeyEvent`, `onKeyEvent`): before the focused path
    /// sees a key and after it left it.
    pub fn on_preview_key_event(&self, event: &KeyEvent) -> bool {
        let f = self.on_preview_key_event.borrow().clone();
        f(event)
    }
    pub fn on_key_event(&self, event: &KeyEvent) -> bool {
        let f = self.on_key_event.borrow().clone();
        f(event)
    }
    /// Its content, read (by the window's composition: it composes again as the caller does).
    pub fn content(&self) -> WindowContent {
        self.content.get()
    }
    /// The locals where it is composed, read (by the window's host: it provides them again as they change).
    pub fn locals(&self) -> MutableState<KompozitionLocalContext> {
        self.locals.clone()
    }
    /// Bumped as its properties change.
    pub fn version(&self) -> u64 {
        self.version.get()
    }
    /// The window to be moved by the window manager with the pointer (or finger) that pressed on it, a drag having
    /// begun at `at` (px in the window): what `WindowDraggableArea` asks (Compose Desktop moves an AWT window by
    /// hand; a window manager's move is what every platform here offers, and the only one Wayland's has).
    pub fn request_move(&self, at: Offset) {
        self.moves.borrow_mut().push(at);
    }
    /// The moves asked since the last call (the app core's, after the host's events).
    pub fn take_moves(&self) -> Vec<Offset> {
        std::mem::take(&mut *self.moves.borrow_mut())
    }

    // ---- Its menu bar ----

    /// The menus of `owner`'s `MenuBar` (none: it left the composition), as it composed them: kept for their
    /// clicks; shown again where what they show changed.
    pub fn set_menu_bar(&self, owner: u64, menus: Option<Vec<MenuItem>>) {
        let slot = &self.menu_bar;
        if menus.is_none() && slot.owner.get() != owner {
            return; // (another MenuBar took the window's since)
        }
        slot.owner.set(owner);
        let changed = match (&*slot.latest.borrow(), &menus) {
            (None, None) => false,
            (Some(a), Some(b)) => !same_items(a, b),
            _ => true,
        };
        *slot.latest.borrow_mut() = menus.clone();
        if changed {
            slot.version.set(slot.version.get() + 1);
            slot.shown.set(menus.map(Rc::new));
        }
    }

    /// Its menu bar's menus as shown, read (what reads them composes again as they change).
    pub fn menu_bar(&self) -> Option<Rc<Vec<MenuItem>>> {
        self.menu_bar.shown.get()
    }

    /// Its menu bar's menus as last composed, not observed (the platform's view, a click's).
    pub fn menu_bar_menus(&self) -> Option<Vec<MenuItem>> {
        self.menu_bar.latest.borrow().clone()
    }

    /// Bumped as what its menu bar shows changes (the platform shows it again).
    pub fn menu_bar_version(&self) -> u64 {
        self.menu_bar.version.get()
    }

    /// The menu bar's item at `path` (a menu's index, then its items' and its submenus') clicked: its `on_click`
    /// (a checkbox's `on_checked_change`), as it was last composed. False if there is none there.
    pub fn click_menu_bar_item(&self, path: &[usize]) -> bool {
        let item = self.menu_bar.latest.borrow().as_deref().and_then(|menus| item_at(menus, path));
        match item {
            Some(item) if item.enabled && !matches!(item.kind, MenuItemKind::Menu | MenuItemKind::Separator) => {
                item.click();
                true
            }
            _ => false,
        }
    }

    /// A key down the window's focused path left: the menu bar's item whose shortcut it is clicked (Swing's
    /// accelerators, Compose Desktop's menus' `shortcut`), else what the drawn bar does with it (Alt and a menu's
    /// mnemonic, F10). Whether it was taken. `accelerators`: whether shortcuts are KompozR's to run (not where the
    /// platform's own menu runs them).
    pub fn menu_bar_key(&self, event: &KeyEvent, accelerators: bool) -> bool {
        if accelerators {
            let path = self.menu_bar.latest.borrow().as_deref().and_then(|menus| shortcut_item(menus, event));
            if let Some(path) = path {
                return self.click_menu_bar_item(&path);
            }
        }
        let keys = self.menu_bar.keys.borrow().as_ref().map(|k| k.1.clone());
        keys.is_some_and(|k| k(event))
    }

    /// A key before the window's focused path sees it: what the drawn menu bar's open menu does with it (its
    /// navigation: an open menu has the keyboard, Swing's). Whether it was taken.
    pub fn menu_bar_preview_key(&self, event: &KeyEvent) -> bool {
        let keys = self.menu_bar.keys.borrow().as_ref().map(|k| k.0.clone());
        keys.is_some_and(|k| k(event))
    }

    /// What the drawn menu bar does with the window's keys, before its focused path and after it (none: it isn't
    /// drawn).
    pub fn set_menu_bar_keys(&self, keys: Option<(KeyHandler, KeyHandler)>) {
        *self.menu_bar.keys.borrow_mut() = keys;
    }

    /// The window's key handlers around its focused path, as its host takes them
    /// ([`KompozHost::set_window_key_handlers`](crate::host::KompozHost::set_window_key_handlers)): before it, an
    /// open menu of the drawn menu bar (it has the keyboard), then the window's `onPreviewKeyEvent`; after it — a key
    /// the focused path left, a text field's Ctrl+A being its own —, the window's `onKeyEvent`, then the menu bar's
    /// shortcuts (while `accelerators` says they are KompozR's to run) and mnemonics.
    pub fn key_handlers(this: &Rc<Self>, accelerators: impl Fn() -> bool + 'static) -> crate::host::WindowKeyHandlers {
        let (preview, after) = (Rc::downgrade(this), Rc::downgrade(this));
        (
            Rc::new(move |e: &KeyEvent| {
                preview.upgrade().is_some_and(|r| r.menu_bar_preview_key(e) || r.on_preview_key_event(e))
            }),
            Rc::new(move |e: &KeyEvent| {
                after.upgrade().is_some_and(|r| r.on_key_event(e) || r.menu_bar_key(e, accelerators()))
            }),
        )
    }
}

impl fmt::Debug for WindowRequest {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.debug_struct("WindowRequest").field("id", &self.id).field("properties", &self.properties.borrow()).finish()
    }
}

/// The windows a host's composition asks for, in the order they came (the platform's app core reads them after each
/// frame), what keeps the app running besides them (its keep-alive: a tray icon's), and what wakes the platform's
/// loop for them.
#[derive(Clone, Default)]
pub struct WindowRegistry(Rc<RegistryState>);

#[derive(Default)]
struct RegistryState {
    windows: RefCell<Vec<Rc<WindowRequest>>>,
    /// (stage 20 WP4c) What keeps an `application { }` running without a window, by its holder's id: a tray icon's
    /// (the KompozR library kompoz-tray's `Tray`, while it is composed).
    keep_alive: RefCell<Vec<u64>>,
    /// Bumped as a request comes, goes or changes.
    version: Cell<u64>,
    wake: RefCell<Option<Arc<dyn Fn() + Send + Sync>>>,
}

impl PartialEq for WindowRegistry {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl WindowRegistry {
    /// The windows asked for, in the order they came.
    pub fn windows(&self) -> Vec<Rc<WindowRequest>> {
        self.0.windows.borrow().clone()
    }
    /// (stage 20 WP4c) Whether something of the composition keeps the app running without a window (Compose
    /// Desktop's `application { }` goes on while a `Tray` is composed): a library's composable holds it
    /// ([`hold_keep_alive`](Self::hold_keep_alive)) while it is composed.
    pub fn keeps_alive(&self) -> bool {
        !self.0.keep_alive.borrow().is_empty()
    }
    /// (stage 20 WP4c) The app kept running by `holder` (an id of the library's own) until it lets go
    /// ([`release_keep_alive`](Self::release_keep_alive)); the platform's loop woken to see it.
    pub fn hold_keep_alive(&self, holder: u64) {
        self.0.keep_alive.borrow_mut().push(holder);
        self.changed();
    }
    /// (stage 20 WP4c) `holder`'s hold let go: the app ends with its last window then (`application { }`), once its effects are done.
    pub fn release_keep_alive(&self, holder: u64) {
        self.0.keep_alive.borrow_mut().retain(|h| *h != holder);
        self.changed();
    }
    /// Bumped as a request comes, goes or changes.
    pub fn version(&self) -> u64 {
        self.0.version.get()
    }
    /// What asks the platform for a frame (the host's waker).
    pub fn set_wake(&self, wake: Option<Arc<dyn Fn() + Send + Sync>>) {
        *self.0.wake.borrow_mut() = wake;
    }
    /// Something changed: the platform's loop woken for its next frame (where the app core syncs).
    pub fn changed(&self) {
        self.0.version.set(self.0.version.get() + 1);
        let wake = self.0.wake.borrow().clone();
        if let Some(w) = wake {
            w();
        }
    }
    pub fn add_window(&self, request: Rc<WindowRequest>) {
        self.0.windows.borrow_mut().push(request);
        self.changed();
    }
    pub fn remove_window(&self, id: WindowId) {
        self.0.windows.borrow_mut().retain(|r| r.id != id);
        self.changed();
    }
}

/// The host's registry, provided at its root (each window's host its own: a `Window` composed in a window is that
/// window's).
pub static LocalWindowRegistry: KompozitionLocal<Option<WindowRegistry>> = KompozitionLocal::new_static(|| None);

/// What a window's content is given (Compose Desktop's FrameWindowScope): its window.
#[derive(Clone)]
pub struct FrameWindowScope {
    window: KompozWindow,
}

impl FrameWindowScope {
    pub fn new(window: KompozWindow) -> FrameWindowScope {
        FrameWindowScope { window }
    }
    /// The window (Compose Desktop's `window`, an AWT KompozWindow there).
    pub fn window(&self) -> KompozWindow {
        self.window.clone()
    }

    /// The window's menu bar (Compose Desktop's `FrameWindowScope.MenuBar`): `content` makes its menus
    /// ([`MenuBarScope::Menu`]), made again as what they read changes; the bar is the window's while this is
    /// composed (the last composed, if more are). On Linux KompozR draws it at the window's top (as Compose Desktop's
    /// Swing JMenuBar is: keyboard navigation, mnemonics, the items' shortcuts working in the window), or the
    /// desktop's global menu shows it (KDE's, through `com.canonical.dbusmenu`); Windows' and macOS's own menus in
    /// their platforms. Composable.
    #[track_caller]
    pub fn MenuBar(&self, content: impl Fn(&MenuBarScope) + 'static) {
        let request = self.window.request();
        kompozable_block!({
            let Some(request) = request.clone() else { return };
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let owner = remember(|| NEXT.fetch_add(1, Ordering::Relaxed));
            // (Made as this composes: what the menus read composes this again.)
            let scope = MenuBarScope::new();
            content(&scope);
            let menus = scope.take_menus();
            {
                let request = request.clone();
                SideEffect(move || request.set_menu_bar(owner, Some(menus.clone())));
            }
            DisposableEffect((), move || {
                let request = request.clone();
                on_dispose(move || request.set_menu_bar(owner, None))
            });
        });
    }
}

/// Compose Desktop's WindowScope (`FrameWindowScope`'s supertype): the same scope.
pub type WindowScope = FrameWindowScope;

/// A window of the app's as its content reaches it (Compose Desktop's KompozWindow, as far as a platform window is
/// the app's to move): its title, bringing it to the front.
#[derive(Clone)]
pub struct KompozWindow {
    request: Weak<WindowRequest>,
}

impl KompozWindow {
    pub fn new(request: &Rc<WindowRequest>) -> KompozWindow {
        KompozWindow { request: Rc::downgrade(request) }
    }
    /// Its request (none: the window went).
    pub fn request(&self) -> Option<Rc<WindowRequest>> {
        self.request.upgrade()
    }
    /// Its title.
    pub fn title(&self) -> String {
        self.request.upgrade().map(|r| r.title()).unwrap_or_default()
    }
    /// Its id (the platform's app core's).
    pub fn id(&self) -> Option<WindowId> {
        self.request.upgrade().map(|r| r.id)
    }
    /// The window to the front, restored and given the focus (AWT's `toFront`): [`WindowState::to_front`].
    pub fn to_front(&self) {
        if let Some(r) = self.request.upgrade() {
            r.state().to_front();
        }
    }
}

/// The direction a window's content is laid out in, and its layer's relative anchor resolved by (one decision for
/// the two, so they never differ): the `LocalLayoutDirection` provided where its `Window(…)` is called (`locals`, the
/// call site's: Compose Desktop's window takes its orientation from it), else `system` (the system's language, or
/// `KOMPOZ_LAYOUT_DIRECTION`: Compose's fallback to the locale). For the window's host and the platform, not the
/// API's.
#[doc(hidden)]
pub fn window_layout_direction(locals: &KompozitionLocalContext, system: LayoutDirection) -> LayoutDirection {
    if locals.provides(&LocalLayoutDirection) { locals.get(&LocalLayoutDirection) } else { system }
}

/// A window of the app's own on the desktop (Compose Desktop's Window): open while it is composed (and `visible`),
/// its `content` composed in a composition of its own that sees the locals where it is called. `on_close_request`
/// runs as the user closes it (the window stays open until the app takes it out of the composition, Compose's).
/// `state` is followed both ways: what the app sets the window does at its next frame, what the user does is read
/// back. `visible = false` hides the window, its composition and state kept (its GPU device and platform window let
/// go meanwhile). `enabled = false` takes no input; `focusable = false` asks the window manager not to give it the
/// keyboard (X11; macOS: it never becomes key; Windows: not activated by a click, still on the taskbar);
/// `always_on_top` keeps it above the others (X11, macOS's floating level, Windows' topmost windows; Wayland has no
/// protocol for it); `resizable`
/// lets the user resize it; `undecorated` leaves the frame out (KompozR's own title bar isn't drawn either);
/// `transparent` shows what is behind the window where its content draws nothing or draws translucently (read as
/// the window opens: an X11 window of a 32-bit visual, a Wayland surface's alpha, presented premultiplied; Compose
/// Desktop asks for it undecorated, KompozR draws its own title bar over it too where the window has one); `icon` is
/// the window's (X11's `_NET_WM_ICON`; Wayland's xdg-toplevel-icon, else the app's by its desktop entry; macOS's Dock
/// shows the main window's, else the first window's that has one; Windows: its taskbar button's, its caption's and
/// Alt+Tab's, at the sizes of the window's DPI).
/// (stage 20, KompozR's own) `corner_radius` and `shadow` shape an undecorated transparent window (an app drawing
/// its own title bar and frame): its content clipped to corners rounded by `corner_radius`, `shadow` (Compose's
/// `Shadow` of `Modifier.dropShadow`) around it outside its bounds — the room for it kept around the window while it
/// floats, outside its geometry (what the window manager places, snaps and resizes) and its input (the clicks there
/// going to what is behind it); on macOS the system's own shadow instead. Ignored on other windows.
/// An undecorated resizable window is resized from a band 8 dp inside its edges (Compose Desktop's
/// `UndecoratedWindowResizer`), reaching as far out into its shadow where it has one; `Modifier.window_resize_handle`
/// places handles of the app's own.
/// `popup` makes it a tray icon's panel, at the point the icon was clicked ([`WindowPopup`]: no title bar, above the
/// others, closed as Escape goes unused or the focus goes elsewhere).
/// `layer` (stage 21, KompozR's own) makes it a layer of the desktop instead ([`WindowLayer`]: a panel, a launcher,
/// an overlay); given together with `popup` it panics (a window can't be both). An undecorated transparent layer's
/// corners and shadow follow `corner_radius` and `shadow` as a floating window's do (see [`WindowLayer`]).
/// (stage 20) `backdrop` (KompozR's) has the system blur what is behind a `transparent` window, where its content
/// leaves it translucent ([`WindowBackdrop`]: a material behind all of the content — a decorated window's client
/// area, the system's frame and title bar kept —, an undecorated one's corners its `corner_radius`; what the system
/// did, followed live: [`LocalWindowBackdrop`](super::LocalWindowBackdrop)); nothing where the platform can't.
/// (stage 20) `frame_style` (KompozR's) gives an undecorated transparent window's own frame as one value
/// ([`WindowFrameStyle`]: `WindowFrameStyle(corner_radius, shadow, backdrop, resize_band)`), each part it gives over
/// the parameter of its own (`corner_radius`, `shadow`, `backdrop`); [`WindowFrameStyle::None`], the default, gives none.
/// (stage 20) `own_frame` (KompozR's) asks for the window's own frame where the desktop wants apps to draw one, the
/// Yurt desktop's (`KOMPOZ_OWN_FRAME=1` or `0` forcing it on or off: [`own_frame`](super::own_frame)): the window
/// undecorated and transparent, its corners rounded by 12 dp and a shadow around it unless its other parameters give
/// their own, its backdrop kept, a thin light edge, and KompozR's title bar at its top (foundation's `WindowTitleBar`:
/// part of the glass, Minimize, Maximize and Close at its end — Close its `on_close_request`); elsewhere nothing
/// changes. Not for a `popup` or a `layer` (ignored there). The frame is drawn by the window-frame library
/// (`kompoz-window-frame`, feature `window-frame` of `kompoz`): without it nothing changes either.
/// (stage 20) `minimizable` and `maximizable` (KompozR's) leave the Minimize and the Maximize button out of the
/// window's title bar — both false, a dialog's: Close alone —, and the window manager doesn't minimize or maximize it
/// on the user's request (a title bar's double click, a shortcut, a snap); the app's own `state` still does. Every
/// frame KompozR draws follows them (its own frame's bar, Wayland's and Windows' title bars of its own), and the
/// system's frame where it can: X11's Motif hints (the window manager's buttons and functions), Windows'
/// `WS_MINIMIZEBOX` and `WS_MAXIMIZEBOX`, macOS's miniaturizable style and zoom button; a Wayland compositor's own
/// frame (xdg-decoration's server side) has no way to be told and keeps its buttons.
/// (stage 20) `foreign_parent` (KompozR's) opens the window over a window of another process's, as its child: a
/// desktop portal's dialog over the app that asked for it ([`ForeignParent`]: `ForeignParent::parse` of the portal's
/// `parent_window`; Wayland's xdg-foreign, X11's `WM_TRANSIENT_FOR`; elsewhere ignored). A parent the platform can't
/// use, or one that goes, leaves the window unparented, open. Not for a `popup` or a `layer` (ignored there).
/// `on_preview_key_event` and `on_key_event` see the window's keys before and after its focused path. Its menu bar:
/// [`FrameWindowScope::MenuBar`].
#[kompozable]
pub fn Window(
    on_close_request: impl Fn() + 'static,
    #[default(remember_window_state())] state: WindowState,
    #[default(true)] visible: bool,
    #[default("Untitled".to_string())] title: String,
    #[default(None)] icon: Option<Rc<dyn Painter>>,
    #[default(false)] undecorated: bool,
    #[default(false)] transparent: bool,
    #[default(true)] resizable: bool,
    #[default(Dp(0.0))] corner_radius: Dp,
    #[default(None)] shadow: Option<ShapeShadow>,
    #[default(true)] enabled: bool,
    #[default(true)] focusable: bool,
    #[default(false)] always_on_top: bool,
    #[default(None)] popup: Option<WindowPopup>,
    #[default(None)] layer: Option<WindowLayer>,
    #[default(WindowBackdrop::None)] backdrop: WindowBackdrop,
    #[default(WindowFrameStyle::None)] frame_style: WindowFrameStyle,
    #[default(false)] own_frame: bool,
    #[default(true)] minimizable: bool,
    #[default(true)] maximizable: bool,
    #[default(None)] foreign_parent: Option<ForeignParent>,
    #[default(|_: &KeyEvent| false)] on_preview_key_event: impl Fn(&KeyEvent) -> bool + 'static,
    #[default(|_: &KeyEvent| false)] on_key_event: impl Fn(&KeyEvent) -> bool + 'static,
    content: impl Fn(&FrameWindowScope) + 'static,
) {
    assert!(popup.is_none() || layer.is_none(), "kompoz: a Window can't be both a popup and a layer");
    let Some(registry) = LocalWindowRegistry.current() else { return };
    let (corner_radius, shadow, backdrop, resize_band) = frame_style.applied_to(corner_radius, shadow, backdrop);
    // (stage 20) The window's own frame, where the desktop wants it (read as each composition makes the properties).
    let own_frame = own_frame && popup.is_none() && layer.is_none() && super::own_frame::own_frame_wanted_here();
    let (undecorated, transparent, corner_radius, shadow) =
        own_frame_applied(own_frame, undecorated, transparent, corner_radius, shadow);
    // (stage 20) A foreign parent is a window's of its own: none for a popup or a layer.
    let foreign_parent = foreign_parent.filter(|_| popup.is_none() && layer.is_none());
    let properties = WindowProperties {
        title,
        visible,
        icon,
        undecorated,
        transparent,
        resizable,
        corner_radius,
        shadow,
        resize_band,
        enabled,
        focusable,
        always_on_top,
        popup,
        layer,
        backdrop,
        own_frame,
        minimizable,
        maximizable,
        foreign_parent,
    };
    let content: WindowContent = Rc::new(content);
    let locals = current_kompozition_local_context();
    let request = remember({
        let (properties, state, content, locals) = (properties.clone(), state.clone(), content.clone(), locals.clone());
        move || Rc::new(WindowRequest::new(properties, state, Rc::new(|| {}), content, locals))
    });
    // Kept up to date as the caller recomposes: the latest callbacks always, the content and the locals for the
    // window's composition (after this one is applied), the version bumped when what the platform shows changed.
    *request.on_close_request.borrow_mut() = Rc::new(on_close_request);
    *request.on_preview_key_event.borrow_mut() = Rc::new(on_preview_key_event);
    *request.on_key_event.borrow_mut() = Rc::new(on_key_event);
    let changed = *request.properties.borrow() != properties || *request.state.borrow() != state;
    let icon = properties.icon.clone();
    *request.properties.borrow_mut() = properties;
    *request.state.borrow_mut() = state;
    {
        let (request, registry) = (request.clone(), registry.clone());
        SideEffect(move || {
            // (stage 20) Its icon the app's as it is composed (before it is drawn, hidden too): the system services'
            // where the app gives none of its own (super::app_icon).
            super::app_icon::set_app_icon_painter(super::app_icon::AppIconSource::Window, request.id.0, icon);
            request.content.set(content);
            if request.locals.peek() != locals {
                request.locals.set(locals);
            }
            if changed {
                request.version.set(request.version.get() + 1);
                registry.changed();
            }
        });
    }
    let id = request.id;
    DisposableEffect((), move || {
        registry.add_window(request);
        on_dispose(move || {
            registry.remove_window(id);
            super::app_icon::set_app_icon_painter(super::app_icon::AppIconSource::Window, id.0, None);
        })
    });
}

/// A window's parts with its own frame drawn (`own`) over them: undecorated, transparent, its corners
/// [`OWN_FRAME_CORNER_RADIUS`](super::OWN_FRAME_CORNER_RADIUS) where `corner_radius` gives none, the frame's default
/// shadow where `shadow` gives none; as they are without it.
pub fn own_frame_applied(
    own: bool,
    undecorated: bool,
    transparent: bool,
    corner_radius: Dp,
    shadow: Option<ShapeShadow>,
) -> (bool, bool, Dp, Option<ShapeShadow>) {
    if !own {
        return (undecorated, transparent, corner_radius, shadow);
    }
    let radius = if corner_radius.0 > 0.0 { corner_radius } else { super::OWN_FRAME_CORNER_RADIUS };
    (true, true, radius, shadow.or_else(|| Some(WindowFrameStyle::default_shadow())))
}

/// What the app's composition is given in `application { }` (Compose Desktop's ApplicationScope): ending the app.
#[derive(Clone)]
pub struct ApplicationScope {
    exit: Rc<dyn Fn()>,
}

impl ApplicationScope {
    /// A scope whose `exit_application` runs `exit` (the platform's app core's).
    pub fn new(exit: Rc<dyn Fn()>) -> ApplicationScope {
        ApplicationScope { exit }
    }
    /// Closes all the app's windows and ends it (Compose Desktop's `exitApplication`): its effects stopped, its
    /// loop done after this frame.
    pub fn exit_application(&self) {
        (self.exit)();
    }
}

impl fmt::Debug for ApplicationScope {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("ApplicationScope")
    }
}

/// What a single window app's content is given (Compose Desktop's SingleWindowApplicationScope, `singleWindowApplication`'s
/// receiver): the application's scope (its [`exit_application`](SingleWindowApplicationScope::exit_application))
/// and its window's ([`FrameWindowScope`], which it derefs to: its `window`, its `MenuBar`).
#[derive(Clone)]
pub struct SingleWindowApplicationScope {
    application: ApplicationScope,
    frame: FrameWindowScope,
}

impl SingleWindowApplicationScope {
    pub fn new(application: ApplicationScope, frame: FrameWindowScope) -> SingleWindowApplicationScope {
        SingleWindowApplicationScope { application, frame }
    }
    /// Closes the window and ends the app (Compose Desktop's `exitApplication`).
    pub fn exit_application(&self) {
        self.application.exit_application();
    }
    /// The window (Compose Desktop's `window`).
    pub fn window(&self) -> KompozWindow {
        self.frame.window()
    }
    /// The application's scope alone.
    pub fn application_scope(&self) -> ApplicationScope {
        self.application.clone()
    }
}

impl std::ops::Deref for SingleWindowApplicationScope {
    type Target = FrameWindowScope;
    fn deref(&self) -> &FrameWindowScope {
        &self.frame
    }
}

impl fmt::Debug for SingleWindowApplicationScope {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("SingleWindowApplicationScope")
    }
}

/// What the platform's app core does for the calls below (set while it runs, on its thread).
pub trait ApplicationControl {
    /// The app ends after this frame.
    fn exit(&self);
}

kompoz_runtime::tls::thread_local! {
    static CONTROL: RefCell<Option<Rc<dyn ApplicationControl>>> = const { RefCell::new(None) };
}

/// The platform's app core's control of the app (none: there is no app running on this thread).
pub fn set_application_control(control: Option<Rc<dyn ApplicationControl>>) {
    CONTROL.with(|c| *c.borrow_mut() = control);
}

fn control() -> Option<Rc<dyn ApplicationControl>> {
    CONTROL.try_with(|c| c.borrow().clone()).ok().flatten()
}

/// The app ends (Compose Desktop's is [`ApplicationScope::exit_application`], which this
/// is from anywhere on the app's thread: a tray menu's item in an `App::run` app). Nothing where no app runs.
pub fn exit_application() {
    if let Some(c) = control() {
        c.exit();
    }
}

#[cfg(test)]
mod layer_tests {
    use super::*;

    #[test]
    fn window_layer_defaults_are_a_top_panel() {
        let l = WindowLayer();
        assert_eq!(l.anchor, LayerAnchor::Top);
        assert_eq!(l.level, LayerLevel::Top);
        assert_eq!(l.keyboard, LayerKeyboard::OnDemand);
        assert!(!l.reserve_space);
        assert_eq!(l.margin, Dp(0.0));
        assert_eq!(l, WindowLayer::default());
    }

    #[test]
    fn an_own_frame_is_undecorated_transparent_rounded_and_shadowed() {
        let own = ShapeShadow::new(
            Dp(4.0),
            Dp(0.0),
            kompoz_graphics::DpOffset::Zero,
            kompoz_graphics::Color::Black,
            None,
            1.0,
            kompoz_graphics::BlendMode::SrcOver,
        );
        assert_eq!(own_frame_applied(false, false, false, Dp(0.0), None), (false, false, Dp(0.0), None));
        assert_eq!(
            own_frame_applied(true, false, false, Dp(0.0), None),
            (true, true, Dp(12.0), Some(WindowFrameStyle::default_shadow()))
        );
        // (the window's own radius and shadow kept)
        assert_eq!(own_frame_applied(true, false, true, Dp(8.0), Some(own.clone())), (true, true, Dp(8.0), Some(own)));
    }

    #[test]
    fn layer_is_a_window_property() {
        let a = WindowProperties::default();
        let b = WindowProperties { layer: Some(WindowLayer::default()), ..WindowProperties::default() };
        let c = WindowProperties {
            layer: Some(WindowLayer { reserve_space: true, ..WindowLayer::default() }),
            ..WindowProperties::default()
        };
        assert_ne!(a, b);
        assert_ne!(b, c);
        assert_eq!(b, b.clone());
    }
}
