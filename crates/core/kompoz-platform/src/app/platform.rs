//! What a KompozR app asks of the platform it runs on, and what the platform asks of the app core: a
//! window, its events turned into [`Event`]s, its frames on the display's beat, and what it adds to
//! the host (text input, the clipboard, cursors, insets, screen readers).
//!
//! A [`Platform`] is one window's (each app core has its own: the main window's, a `Window`'s, the app's
//! composition's that has none): the platform's windows by their [`WindowId`], the display's connection shared
//! between them (Wayland's, X11's: each window's `Platform` a handle on it and its own window), the events it reads
//! routed to the core of the window they are for ([`AppWindows`](super::AppWindows)). Each platform has its own; it
//! lives on the UI thread (not `Send`). Platforms that give an app one window (Android, the web) make none for a
//! `Window` (their factory makes no `Platform`).

use super::Event;
use kompoz_gpu::device::{Backend, Surface};
use kompoz_graphics::{Dp, IntOffset, IntRect, IntSize, LayoutDirection, Rect};
use kompoz_ui::KompozHost;
use kompoz_ui::clipboard::ClipEntry;
use kompoz_ui::context_menu::PlatformContextMenuStyle;
use kompoz_ui::input::KeyModifiers;
use kompoz_ui::media_query::MediaInfo;
use kompoz_ui::motion_duration_scale::MotionDurationScale;
use kompoz_ui::platform::PlatformCallbacks;
use kompoz_ui::window::{
    ForeignParent, LayerAnchor, LayerKeyboard, LayerLevel, MenuItemKind, MenuItemPlacement, MenuItemRole,
    WindowBackdrop, WindowId, WindowLayer, WindowPlacement, WindowPopup,
};
use std::rc::Rc;

/// A window as it is opened (the app's from its configuration, a `Window`'s from its request and state): its
/// title, its size in dp, where it goes (none: where the platform puts it; dp from the screen's top left), how it is
/// placed, whether it starts minimized, and what it is ([`Window`](kompoz_ui::window::Window)'s parameters).
#[derive(Clone, PartialEq, Debug)]
pub struct WindowSpec {
    pub id: WindowId,
    pub title: String,
    pub width: Dp,
    pub height: Dp,
    /// Where on the screen, dp from its top left (none: the platform's place; an aligned one is worked out by the
    /// app core where the platform tells the screen's size: [`Platform::screen_size`]).
    pub position: Option<(Dp, Dp)>,
    pub placement: WindowPlacement,
    pub minimized: bool,
    pub undecorated: bool,
    /// What is behind the window shows where its pixels aren't opaque (an ARGB visual on X11, the surface's alpha on
    /// Wayland; presented premultiplied: `Surface::transparent`). Read as it opens.
    pub transparent: bool,
    pub resizable: bool,
    /// (stage 20, KompozR's own) An undecorated window's corners rounded by this much (the content clipped to them,
    /// the shadow following them; 0: square). Read as it opens; only for an undecorated transparent window.
    pub corner_radius: Dp,
    /// (stage 20, KompozR's own) The shadow around an undecorated transparent window, outside its bounds: the room for
    /// it kept around the window while it floats ([`window_shadow_insets`](kompoz_ui::window::window_shadow_insets)),
    /// outside its geometry and input (the clicks there going to what is behind it), KompozR drawing it there; macOS
    /// the system's own shadow instead. None: no shadow. Read as it opens.
    pub shadow: Option<kompoz_graphics::ShapeShadow>,
    /// (stage 20, KompozR's own) Whether KompozR's band inside an undecorated resizable window's edges resizes it
    /// (`WindowFrameStyle::resize_band`): the input reaching as far into the room for its shadow as the band does. Read as
    /// it opens.
    pub resize_band: bool,
    pub focusable: bool,
    pub always_on_top: bool,
    /// A tray icon's panel (`Window`'s `popup`): no title bar, above the others, out of the taskbar, placed at its
    /// anchor (a Wayland layer surface, an X11 utility window, a Windows `WS_POPUP` tool window, a macOS window at the
    /// pop-up menus' level); keyboard focus taken on hover where it says. Read as it opens: a window given, losing or
    /// changing its popup or layer is opened again (one rule for the roles).
    pub popup: Option<WindowPopup>,
    /// A layer of the desktop (`Window`'s `layer`: a panel, a launcher, an overlay), where the platform has layers:
    /// where it is attached (its anchor resolved by its content's layout direction: [`LayerSpec`]), at what level,
    /// whether it takes the keyboard and keeps other windows out of its thickness. Read as it opens: a window given,
    /// losing or changing its popup or layer is opened again (one rule for the roles); its resolved anchor changing
    /// alone (the layout direction's) moves it ([`Platform::place_layer`]). Never with `popup`.
    pub layer: Option<LayerSpec>,
    /// The app's name (its cache directory's, its window class's): the app's title, whichever window this is.
    pub app_title: String,
    /// (stage 19) The window opened as the activity's picture-in-picture (where the platform makes it anew for it:
    /// [`PipChange::Reopen`]): small, above the others where the platform can keep it there, out of the taskbar,
    /// undecorated, as [`PipWindow`] says. Read as it opens.
    pub picture_in_picture: Option<PipWindow>,
    /// (stage 20) What the system draws behind the window (`Window`'s `backdrop`, KompozR's; none where it isn't
    /// `transparent`), applied as it opens; changed later by [`Platform::set_backdrop`].
    pub backdrop: WindowBackdrop,
    /// (stage 20, KompozR's own) Whether the user minimizes it (a Minimize button, the window manager's own ways): false
    /// for a dialog's Close alone (`Window(minimizable = false)`). Applied as it opens; changed later by
    /// [`Platform::set_window_buttons`].
    pub minimizable: bool,
    /// (stage 20, KompozR's own) Whether the user maximizes it (a Maximize button, the title bar's double click, the
    /// window manager's own ways), as `minimizable`.
    pub maximizable: bool,
    /// (stage 20, KompozR's own) The window of another process's it opens over as its child (`Window(foreign_parent)`:
    /// a desktop portal's dialog's parent): applied as it opens, before it is shown; changed later by
    /// [`Platform::set_foreign_parent`]. Only a toplevel's (none for a popup or a layer).
    pub foreign_parent: Option<ForeignParent>,
}

/// A layer window's anchor as the platform places it: an edge or corner of the screen, never a side named by the layout
/// direction (its [`LayerAnchor`] resolved by [`resolve_anchor`]). `Top`, `Bottom`, `Left` and `Right` stretch along
/// that edge; the corners and `Center` keep the window's size; `Fill` is the whole screen (macOS: its visible frame,
/// below the menu bar and beside the Dock). The layer's margin keeps it off every edge it is attached to (a corner's
/// two, `Fill`'s four, `Center`'s none). Exhaustive on purpose: every backend places each anchor, so a variant added is
/// a breaking change for any code matching on it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PhysicalAnchor {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Center,
    Fill,
}

/// Which of a layer window's sizes is its thickness, the one across the edge it is attached to
/// (`PhysicalAnchor::thickness`). For the platforms' own code, not the API's.
#[doc(hidden)]
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum LayerThickness {
    Height,
    Width,
}

impl PhysicalAnchor {
    /// The size across the edge it is attached to: `Height` for `Top` and `Bottom`, `Width` for `Left` and `Right`,
    /// none for the others (which cannot reserve space).
    #[doc(hidden)]
    pub fn thickness(self) -> Option<LayerThickness> {
        match self {
            PhysicalAnchor::Top | PhysicalAnchor::Bottom => Some(LayerThickness::Height),
            PhysicalAnchor::Left | PhysicalAnchor::Right => Some(LayerThickness::Width),
            _ => None,
        }
    }
}

/// `anchor` in a layout of `direction`: a relative one's start the left left to right, the right right to left (`End`
/// the other); the physical ones and those on no side as they are.
pub fn resolve_anchor(anchor: LayerAnchor, direction: LayoutDirection) -> PhysicalAnchor {
    use PhysicalAnchor as P;
    let rtl = direction == LayoutDirection::Rtl;
    let (start, end) = if rtl { (P::Right, P::Left) } else { (P::Left, P::Right) };
    let (top_start, top_end) = if rtl { (P::TopRight, P::TopLeft) } else { (P::TopLeft, P::TopRight) };
    let (bottom_start, bottom_end) =
        if rtl { (P::BottomRight, P::BottomLeft) } else { (P::BottomLeft, P::BottomRight) };
    match anchor {
        LayerAnchor::Top => P::Top,
        LayerAnchor::Bottom => P::Bottom,
        LayerAnchor::Center => P::Center,
        LayerAnchor::Fill => P::Fill,
        LayerAnchor::Start => start,
        LayerAnchor::End => end,
        LayerAnchor::TopStart => top_start,
        LayerAnchor::TopEnd => top_end,
        LayerAnchor::BottomStart => bottom_start,
        LayerAnchor::BottomEnd => bottom_end,
        LayerAnchor::Left => P::Left,
        LayerAnchor::Right => P::Right,
        LayerAnchor::TopLeft => P::TopLeft,
        LayerAnchor::TopRight => P::TopRight,
        LayerAnchor::BottomLeft => P::BottomLeft,
        LayerAnchor::BottomRight => P::BottomRight,
        // (an anchor kompoz-ui adds later: where a panel goes by default)
        _ => P::Top,
    }
}

/// A [`WindowLayer`] as the platform is given it ([`WindowSpec::layer`]): its anchor resolved by its content's
/// layout direction, the rest as the app asked.
#[derive(Clone, Copy, PartialEq, Debug)]
#[non_exhaustive]
pub struct LayerSpec {
    pub anchor: PhysicalAnchor,
    pub level: LayerLevel,
    pub keyboard: LayerKeyboard,
    /// Only for an edge anchor: keeps the other windows out of the window's thickness.
    pub reserve_space: bool,
    /// The distance from every edge it is attached to (dp).
    pub margin: Dp,
}

impl LayerSpec {
    /// `layer` for a window whose content is laid out in `direction`.
    pub fn resolved(layer: &WindowLayer, direction: LayoutDirection) -> LayerSpec {
        LayerSpec {
            anchor: resolve_anchor(layer.anchor, direction),
            level: layer.level,
            keyboard: layer.keyboard,
            reserve_space: layer.reserve_space,
            margin: layer.margin,
        }
    }

    /// (stage 21) The layer of a window that is `focusable` or not: one that isn't takes no keyboard, whatever the
    /// layer asks (`LayerKeyboard::None`: `focusable = false` wins on every platform). The app core gives the
    /// platforms their layers so; each backend reads a [`WindowSpec`]'s through [`WindowSpec::layer_shown`] as well.
    pub fn of_focusable(self, focusable: bool) -> LayerSpec {
        let keyboard = if focusable { self.keyboard } else { LayerKeyboard::None };
        LayerSpec { keyboard, ..self }
    }

    /// Its thickness (`PhysicalAnchor::thickness`).
    #[doc(hidden)]
    pub fn thickness(&self) -> Option<LayerThickness> {
        self.anchor.thickness()
    }

    /// (stage 21) The edges it is attached to (left, top, right, bottom): an edge anchor's three, a corner's two,
    /// `Fill`'s four, `Center`'s none (wlr-layer-shell's anchors, what its margin keeps it off).
    #[doc(hidden)]
    pub fn attached_edges(&self) -> [bool; 4] {
        use PhysicalAnchor as P;
        let (left, top, right, bottom) = match self.anchor {
            P::Top => (true, true, true, false),
            P::Bottom => (true, false, true, true),
            P::Left => (true, true, false, true),
            P::Right => (false, true, true, true),
            P::TopLeft => (true, true, false, false),
            P::TopRight => (false, true, true, false),
            P::BottomLeft => (true, false, false, true),
            P::BottomRight => (false, false, true, true),
            P::Center => (false, false, false, false),
            P::Fill => (true, true, true, true),
        };
        [left, top, right, bottom]
    }

    /// (stage 21) The room a layer window keeps around itself for its shadow where the platform's window holds it
    /// (left, top, right, bottom), for its shadow's `insets` and its `margin`, both in the platform's units: the
    /// shadow's own on an edge it isn't attached to; on one it is, no more than the margin there (the window itself
    /// stays `margin` from that edge, the shadow cut at the screen's edge: never moved over it); along an axis it is
    /// attached on neither side of (`Center`'s), the larger side's on both, so that the window stays centered.
    #[doc(hidden)]
    pub fn shadow_room(&self, insets: [i32; 4], margin: i32) -> [i32; 4] {
        let (m, attached) = (margin.max(0), self.attached_edges());
        let mut room = [0; 4];
        for i in 0..4 {
            let inset = insets[i].max(0);
            room[i] = if attached[i] { inset.min(m) } else { inset };
        }
        // (an axis free on both sides: the larger side's on both, centered)
        for (a, b) in [(0, 2), (1, 3)] {
            if !attached[a] && !attached[b] {
                let larger = room[a].max(room[b]);
                (room[a], room[b]) = (larger, larger);
            }
        }
        room
    }

    /// (stage 21) Its margin from each edge (left, top, right, bottom) for its window with `room` around it
    /// ([`shadow_room`](Self::shadow_room)'s): `margin` less the room on an edge it is attached to (the window
    /// itself still `margin` away), `margin` on the others (where no margin applies).
    #[doc(hidden)]
    pub fn margins_with_room(&self, room: [i32; 4], margin: i32) -> [i32; 4] {
        let (m, attached) = (margin.max(0), self.attached_edges());
        std::array::from_fn(|i| if attached[i] { (m - room[i]).max(0) } else { m })
    }
}

/// (stage 19) The window as the activity's picture-in-picture on a desktop (Android's small window in a corner of
/// the screen): its size and where it goes, the screen's points as [`Platform::screen_area`] has them (none: where
/// the platform puts it — at the bottom right of the screen —); the aspect ratio its resizing keeps.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PipWindow {
    pub position: Option<(i32, i32)>,
    pub width: i32,
    pub height: i32,
    /// Width to height (none: any).
    pub aspect: Option<(i32, i32)>,
}

/// (stage 19) How the platform turns its window into picture-in-picture ([`Platform::set_picture_in_picture`]).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PipChange {
    /// It has none (the app's composition without a window; a platform of no windows of its own).
    #[default]
    Unsupported,
    /// The same window, changed (X11's, Windows', macOS's: undecorated, above the others, out of the taskbar,
    /// moved and resized; back as it was after).
    InPlace,
    /// The window made anew for it (closed and opened again with [`WindowSpec::picture_in_picture`]: Wayland's, whose
    /// toplevel can't become a layer surface — what keeps it above the others —, nor be restored from minimized by
    /// the app); back again the same way.
    Reopen,
}

/// (stage 20: kompoz-ui's, where an app's own chrome asks for them too) The edge or corner a window is resized from,
/// a title bar's button, what a title bar or a frame asks of the window.
pub use kompoz_ui::window::{ResizeEdge, WindowAction, WindowButton};

impl WindowSpec {
    /// (stage 21) Its layer as the platform shows it: taking no keyboard where the window isn't `focusable`
    /// ([`LayerSpec::of_focusable`]).
    pub fn layer_shown(&self) -> Option<LayerSpec> {
        self.layer.map(|l| l.of_focusable(self.focusable))
    }

    /// The main window of the app titled `title`, `width` by `height` dp.
    pub fn main(title: &str, width: Dp, height: Dp) -> WindowSpec {
        WindowSpec {
            id: WindowId::MAIN,
            title: title.to_string(),
            width,
            height,
            position: None,
            placement: WindowPlacement::Floating,
            minimized: false,
            undecorated: false,
            transparent: false,
            resizable: true,
            corner_radius: Dp(0.0),
            resize_band: true,
            shadow: None,
            focusable: true,
            always_on_top: false,
            popup: None,
            layer: None,
            app_title: title.to_string(),
            picture_in_picture: None,
            backdrop: WindowBackdrop::None,
            minimizable: true,
            maximizable: true,
            foreign_parent: None,
        }
    }
}

/// Where a tray icon's panel (`WindowSpec::popup`) of `size` goes for its `anchor` on a monitor of `monitor`'s
/// rectangle and `work` area (the taskbar's and the panels' room left out; all in the same pixels or points, y down):
/// at the work area's top or bottom on that monitor — whichever the anchor is nearer: where the panel or the taskbar
/// is —, along it centered on the anchor, kept on it (on X11, Windows and macOS). A work area too
/// small for it (or none on the monitor): the monitor's whole rectangle.
pub fn popup_position(anchor: IntOffset, monitor: IntRect, work: IntRect, size: IntSize) -> IntOffset {
    let shared = monitor.intersect(work);
    let area = if shared.is_empty() || shared.height() < size.height { monitor } else { shared };
    let x = (anchor.x - size.width / 2).clamp(area.left, area.left.max(area.right - size.width));
    let top = anchor.y - monitor.top < monitor.height() / 2;
    let y = if top { area.top } else { area.top.max(area.bottom - size.height) };
    IntOffset { x, y }
}

/// A tray icon's picture, RGBA (straight), the top row first.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TrayImage {
    pub width: i32,
    pub height: i32,
    pub rgba: Vec<u8>,
}

/// Who shows a window's menu bar ([`Platform::set_menu_bar`]'s answer).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum MenuBarShown {
    /// KompozR, at the window's top (its keys, mnemonics and the items' shortcuts KompozR's).
    #[default]
    Drawn,
    /// The desktop, somewhere of its own (KDE's global menu through dbusmenu): not drawn in the window; the items'
    /// shortcuts still KompozR's to run (the desktop only shows them).
    Exported,
    /// The platform's own menu (Windows' HMENU, macOS's NSMenu): not drawn; the items' shortcuts the platform's
    /// (its accelerator table, its key equivalents), a click an [`Event::MenuBarItem`].
    Native,
}

/// A menu's item as the platform shows it: a tray icon's, a window's menu bar's (a `MenuItem` without its
/// callbacks: a click comes back as an [`Event::TrayMenuItem`] or [`Event::MenuBarItem`] by where it is).
#[derive(Clone, PartialEq, Debug)]
pub struct TrayMenuItem {
    pub kind: MenuItemKind,
    pub text: String,
    pub enabled: bool,
    pub mnemonic: Option<char>,
    /// Its shortcut's keys: the modifiers held, and the key's name (xkb's: "q", "F4", "Delete").
    pub shortcut: Option<(KeyModifiers, String)>,
    pub icon: Option<TrayImage>,
    pub items: Vec<TrayMenuItem>,
    /// (stage 20) Where it goes in Android's floating toolbar (a context menu's), and the text action it is where
    /// the platform labels those itself.
    pub placement: MenuItemPlacement,
    pub role: Option<MenuItemRole>,
}

/// The title bar KompozR draws above the app where the platform leaves the window undecorated (Wayland without the
/// compositor's decorations, as on GNOME; Windows with `KOMPOZ_DECORATIONS=kompoz`): its buttons on each side, in
/// order, those the window manager has (the desktop's layout: GNOME's has only Close), whether the window is
/// maximized, and the desktop's look.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct TitleBar {
    pub start: Vec<WindowButton>,
    pub end: Vec<WindowButton>,
    pub maximized: bool,
    pub style: TitleBarStyle,
}

/// How KompozR's title bar looks: the desktop's own title bars'.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum TitleBarStyle {
    /// GNOME's (libadwaita's): 40 dp, the title in the middle, round buttons with a gap between them.
    #[default]
    Round,
    /// Windows 11's caption: 32 dp, the title at the start, the buttons 46 by 32 dp rectangles against the end (left to
    /// right as Windows lays them out), shown only as the pointer is over them (Close in red), so that the platform
    /// can tell Windows where they are ([`caption_part`](super::title_bar::caption_part): its snap layouts over
    /// Maximize).
    Windows,
}

/// The window's measures, as the app lays out and draws by them (in px).
#[derive(Clone, PartialEq, Debug)]
pub struct Metrics {
    /// The drawable's size, px.
    pub pixel_width: i32,
    pub pixel_height: i32,
    /// The window's size in the points its events' positions are in.
    pub point_width: i32,
    pub point_height: i32,
    /// px per dp (the density).
    pub scale: f32,
    /// px per point (the window's events in px).
    pub point_to_px: f32,
    /// The system's text size.
    pub font_scale: f32,
    /// The display's refresh rate, a second.
    pub refresh_rate: f32,
    /// Where the system leaves the window's content (a desktop's or an iPhone's safe area), in points; none where
    /// the insets come otherwise (Android's, set on the host by the platform).
    pub safe_area: Option<Rect>,
    /// The system's theme.
    pub dark_theme: bool,
    /// The preferred language ("tr", "en"; empty: none).
    pub language: String,
    /// Drawn by KompozR at the top of the window; none: the system's, or none at all.
    pub title_bar: Option<TitleBar>,
    /// (stage 20) The transparent room the window keeps around itself now for its shadow
    /// ([`WindowSpec::shadow`]), points: left, top, right, bottom (none while it is maximized, full screen or tiled,
    /// nor where the system draws the shadow). The point and pixel sizes are the drawable's, the room included; the
    /// window itself — its size as the app's state has it — is what it leaves.
    pub shadow_margin: [i32; 4],
}

impl Default for Metrics {
    fn default() -> Self {
        Metrics {
            pixel_width: 1,
            pixel_height: 1,
            point_width: 1,
            point_height: 1,
            scale: 1.0,
            point_to_px: 1.0,
            font_scale: 1.0,
            refresh_rate: 60.0,
            safe_area: None,
            dark_theme: false,
            language: String::new(),
            title_bar: None,
            shadow_margin: [0; 4],
        }
    }
}

/// A platform, as the app core uses it. Its event loop is its own: it gives the core the events it
/// gathered ([`AppCore::handle`](super::AppCore::handle)) and asks it for frames ([`AppCore::frame`]).
///
/// Re-entrancy: the core calls these between its own work, never from inside the host; the callbacks the platform
/// gives the host ([`attach`](Platform::attach)) keep their state apart from the platform's, so that the host can
/// call them while the platform is being used.
///
/// [`AppCore::frame`]: super::AppCore::frame
pub trait Platform {
    /// A setting from outside the app (`KOMPOZ_PROFILE`, `KOMPOZ_GPU`): an environment variable, or where an app has
    /// none (Android) what the platform keeps for it. None: not set.
    fn option(&self, name: &str) -> Option<String>;
    /// A line into the platform's log.
    fn log(&self, message: &str);
    /// Now, ns, on the clock the events' times are on.
    fn now(&self) -> i64;
    /// The GPU backends `KOMPOZ_GPU=auto` tries here, the best first.
    fn backends(&self) -> Vec<Backend>;
    /// The window, as `window` says, made to be drawn into with `backend`: what the device needs of it (the surface;
    /// its pipeline cache is the core's); why not if it can't be. Once only, or after `close_window` (a window
    /// hidden and shown again).
    fn open_window(&mut self, window: &WindowSpec, backend: Backend) -> Result<Surface, String>;
    /// The window goes (after the device drawing into it is gone).
    fn close_window(&mut self);
    /// What ended the app, to the user.
    fn show_error(&mut self, message: &str);
    fn metrics(&self) -> Metrics;
    /// The drawable's size, px, as `metrics` has it (cheaper: asked each frame).
    fn pixel_size(&self) -> (i32, i32);
    /// Resizes the window (in points).
    fn set_window_size(&mut self, width: i32, height: i32);
    /// What KompozR's title bar asks ([`Metrics::title_bar`]), or a `WindowDraggableArea` (a move); (x, y): where, in
    /// points. (None on the platforms of one window the app doesn't move: Android, the web.)
    fn window_action(&mut self, action: WindowAction, x: f32, y: f32) {
        let _ = (action, x, y);
    }
    /// (stage 20) What a title bar's double click does here ([`WindowAction::CaptionDoubleClick`], never itself): the
    /// desktop's setting (KDE's `TitlebarDoubleClickCommand`, GNOME's `action-double-click-titlebar`, macOS's
    /// `AppleActionOnDoubleClick`); none: nothing (the desktop says so). By default maximizing or restoring the window
    /// (Windows', which has no setting).
    fn caption_double_click(&self) -> Option<WindowAction> {
        Some(WindowAction::ToggleMaximize)
    }
    /// (stage 20) Whether the window manager minimizes and maximizes the window (Wayland's
    /// `xdg_toplevel.wm_capabilities`, where the compositor tells them): what a window's own title bar shows buttons
    /// for. By default both.
    fn window_capabilities(&self) -> (bool, bool) {
        (true, true)
    }
    /// (stage 20) What the parts of the window's own chrome are to the window system, where each is (px in the
    /// drawable): an undecorated window's title bar buttons and resize handles
    /// (`Modifier.window_caption_button`, `Modifier.window_resize_handle`, KompozR's own band inside its edges), told
    /// as they change after a frame. Windows answers its hit test by them; elsewhere nothing needs them.
    fn set_window_hit_areas(&mut self, areas: &[(kompoz_ui::window::WindowHitArea, IntRect)]) {
        let _ = areas;
    }
    /// The pointer and the keyboard; with `probe` (after the first frame: what tells may take a few tens of
    /// milliseconds to start) a microphone and a camera looked for too, kept after.
    fn media(&mut self, probe: bool) -> MediaInfo;
    /// The window's folds and hinges (a foldable's: Android's WindowManager extensions), read with the media: none
    /// where the platform has none.
    fn folding_features(&mut self) -> Vec<kompoz_ui::window_layout::FoldingFeature> {
        Vec::new()
    }
    /// The host made: what the platform gives it (waking, text input, the clipboard, cursors, links), as callbacks
    /// (the core serves images, bitmaps and assets itself and passes the rest on to these).
    fn attach(&mut self, host: &KompozHost) -> Rc<dyn PlatformCallbacks>;
    /// The host given its callbacks (and a state file's state): what the platform starts on it (a phone's saved
    /// state back, a deep link it was given).
    fn started(&mut self, host: &KompozHost) {
        let _ = host;
    }
    /// The metrics read again: what the platform sets on the host besides (a phone's palettes).
    fn metrics_updated(&mut self, host: &KompozHost) {
        let _ = host;
    }
    /// An event the core handled: what the platform does after it (the accent color's palette, an assistive
    /// technology's requests).
    fn handled(&mut self, host: &KompozHost, event: &Event) {
        let _ = (host, event);
    }
    /// After a frame's composition: what the platform takes from the host (the semantics tree for screen readers,
    /// the frame rate, the screen kept on).
    fn composed(&mut self, host: &KompozHost, redraw: bool, frame_time: i64);
    /// What a drop the platform reported (its `Event::DropData`) carries: all it offers, read from its source as a
    /// target asks for it until the drop is done (`drop_done`). Taken once.
    fn take_drop_entry(&mut self) -> Option<ClipEntry> {
        None
    }
    /// Whether a drag from another app (or the app's own, back over the window), where it is now (the core handled
    /// its `DropMove`), is over a target that wants it: what a platform whose drag source asks as it moves is told
    /// (OLE's DragOver effect: none where nothing would take it).
    fn drop_over(&mut self, wanted: bool) {
        let _ = wanted;
    }
    /// A drop the platform reported (its `DropComplete`) handled: whether a target in the app took it — what the
    /// platform tells the drag's source (XDND's `XdndFinished`, a Wayland offer finished or let go).
    fn drop_done(&mut self, taken: bool) {
        let _ = taken;
    }
    /// (stage 19) The window out of sight as far as the platform can tell, though it wasn't said to be minimized or
    /// hidden (Wayland: its frame callbacks no longer come — a compositor tells nothing of a window's minimizing —
    /// or it is suspended): its frames composed, not drawn, until it shows again (an `Event::Exposed` then). Asked
    /// each frame.
    fn out_of_sight(&self) -> bool {
        false
    }
    /// A frame more wanted for the platform's own sake (a semantics tree still to publish).
    /// (stage 19 WP-N) A frame is done: `drawn` (presented, if the frames are waited for, as while the window is
    /// resized) or nothing new to draw. X11's tells a window manager pacing a resize by the app's frames
    /// (`_NET_WM_SYNC_REQUEST`).
    fn frame_done(&mut self, drawn: bool) {
        let _ = drawn;
    }
    /// (stage 20) The frame just recorded for the window, handed to the render thread with this call: what the
    /// window paints, for a platform that asks where that is (Windows' transparent window shown through
    /// DirectComposition passes the pointer's clicks over what it doesn't paint to the window behind, as a layered
    /// window does).
    fn frame_recorded(&mut self, frame: &kompoz_ui::DisplayFrame) {
        let _ = frame;
    }

    fn wants_frames(&self) -> bool {
        false
    }
    /// A frame's own work (its waits left out), for a system that wants it (Android's ADPF): the UI thread's and
    /// the render thread's.
    fn frame_work(&mut self, ns: i64) {
        let _ = ns;
    }
    /// The render thread's id (the system's: Linux's and Android's tid), where the frames' work is done besides the
    /// UI thread (Android's performance hints are for both, as HWUI's session has its RenderThread).
    fn render_thread(&mut self, tid: i32) {
        let _ = tid;
    }
    /// (stage 20) Where the window's frames are presented while its GPU device lives: given just after the device
    /// started on the window `open_window` made, taken back (`None`) once the device is let go — its frames done —
    /// before `close_window`. A platform whose window surface the presenting code commits (Wayland's: the driver's
    /// WSI) makes its own commits of that surface there, between the frames ([`PresentThread`]).
    fn presenting(&mut self, thread: Option<super::PresentThread>) {
        let _ = thread;
    }
    /// Back went unused: the system's own (Android leaves the app).
    fn leave_app(&mut self) {}
    /// How long the app's animations take as the system asks (a window's `MotionDurationScale`, read as each
    /// animation asks: macOS's and the web's reduced motion end them at once); none: the system says nothing (they
    /// play in real time). Asked once, as the host is made.
    fn motion_duration_scale(&self) -> Option<MotionDurationScale> {
        None
    }
    /// Whether the window shows the frames' pixels the core hands it ([`present_pixels`](Platform::present_pixels))
    /// rather than a swapchain of the device's (a layered window on Windows: a transparent one where DirectComposition
    /// can't be had, Vulkan's win32 swapchains being opaque there). Asked each frame.
    fn presents_pixels(&self) -> bool {
        false
    }
    /// (stage 17 V7) The window turned to an HDR color space (an HDR video showing on an HDR display) or back: what
    /// a system needs told beside the swapchain's color space (Android's window color mode); `wide`: without HDR, in a
    /// wide gamut (`Modifier.window_color_mode`).
    fn set_window_hdr(&mut self, on: bool, wide: bool) {
        let _ = (on, wide);
    }
    /// Whether the window's display shows a wide gamut and the system shows windows in Display P3 with sRGB content
    /// as it is: read with the metrics.
    fn wide_color_gamut(&self) -> bool {
        false
    }
    /// The window kept out of screenshots, recordings and the system's pictures of it (`Modifier.secure_window`), or
    /// no longer: told as it changes, before the frame that shows what is to be kept; a window just opened isn't.
    /// Nothing where the system has no such thing.
    fn set_window_secure(&mut self, on: bool) {
        let _ = on;
    }
    /// (stage 17 V7) What HDR the window's display shows (LocalHdrCapabilities; HDR video shown as HDR there): read
    /// with the metrics. By default SDR, or with `KOMPOZ_HDR=1` an HDR display of 1000 cd/m² with SDR white at
    /// BT.2408's 203 (where the compositor manages HDR and says nothing: a Wayland compositor's HDR output).
    fn hdr_capabilities(&self) -> kompoz_ui::platform::HdrCapabilities {
        if self.option("KOMPOZ_HDR").as_deref() == Some("1") {
            kompoz_ui::platform::HdrCapabilities::hdr(1000.0, 203.0)
        } else {
            kompoz_ui::platform::HdrCapabilities::default()
        }
    }
    /// A frame shown: `width` by `height` pixels, RGBA premultiplied (a transparent window's alpha), the top row
    /// first — the kept frame, read back after a frame that changed it.
    fn present_pixels(&mut self, width: i32, height: i32, rgba: &[u8]) {
        let _ = (width, height, rgba);
    }
    /// A file the app writes (a script's screenshot): `bytes` at `path`; whether it was. Where the app has no files
    /// (the web), what the platform does with it instead (the page's: a download, a test runner's).
    fn write_file(&mut self, path: &str, bytes: &[u8]) -> bool {
        std::fs::write(path, bytes).is_ok()
    }

    // ---- The window as the app sets it (a `Window`'s state and parameters; the app core calls these between
    // frames where they changed) ----

    /// Its title.
    fn set_title(&mut self, title: &str) {
        let _ = title;
    }
    /// Maximized, full screen or neither.
    fn set_placement(&mut self, placement: WindowPlacement) {
        let _ = placement;
    }
    /// (stage 20) A script's clipboard commands (`clipfiles`, `cliptext`, `cliphtml`, `clipclear`): `entry` on the
    /// clipboard as another app would put it (none: cleared), the app told if it follows the clipboard. Only a
    /// platform whose clipboard is its own does it (the headless one); one with the system's refuses (false), so a
    /// script never writes over what the user copied.
    fn set_clip_entry_from_another_app(&mut self, entry: Option<ClipEntry>) -> bool {
        let _ = entry;
        false
    }
    /// Minimized or restored. (Wayland can't restore a window from the app: only bring it forward, `to_front`.)
    fn set_minimized(&mut self, minimized: bool) {
        let _ = minimized;
    }
    /// Moved to `x`, `y` on the screen, its points (where the platform lets an app place its windows: not Wayland).
    fn set_position(&mut self, x: i32, y: i32) {
        let _ = (x, y);
    }
    /// To the front, given the keyboard's focus (Wayland: through an xdg-activation token).
    fn to_front(&mut self) {}
    /// (stage 19) A later launch of the app (a single instance's) handed it `token`, its launcher's (Wayland's
    /// xdg-activation token, X11's startup notification id): what the next `to_front` of any of the app's windows
    /// takes the focus with, for a while (the platform's own token, asked for with the last input, wouldn't be the
    /// launch's: the compositor would refuse the focus). Nothing where the platform needs none.
    fn set_activation_token(&mut self, token: &str) {
        let _ = token;
    }
    /// Whether the user can resize it.
    fn set_resizable(&mut self, resizable: bool) {
        let _ = resizable;
    }
    /// (stage 19) The least size the user can resize it to, in points, its content's (the window's frame added by
    /// the platform where it has one): what its content needs (`SmoothScaling`'s); none: no least size of the app's.
    /// A window that isn't resizable keeps its size. Nothing where the system sizes the window (Android) or the
    /// user's browser does (the web: the canvas fills the page whatever its size, and a `SmoothScaling` lays its
    /// content out at what it needs and scrolls it where the page is smaller — a canvas kept wider than a phone's
    /// page would scroll the whole page sideways).
    fn set_min_size(&mut self, size: Option<(i32, i32)>) {
        let _ = size;
    }
    /// (stage 19) Whether a floating window smaller than the least size just given is grown to it by the app core
    /// (`set_window_size`): a desktop's (no system grows a window by its minimum alone); not a headless one, whose
    /// size its tests and scripts set, nor the web's (the page scrolls its canvas).
    fn grows_to_min_size(&self) -> bool {
        false
    }
    /// Kept above the others.
    fn set_always_on_top(&mut self, on_top: bool) {
        let _ = on_top;
    }
    /// (stage 20) Whether the user minimizes and maximizes it ([`WindowSpec::minimizable`], `maximizable`): the
    /// buttons of the frame the system draws, and what its window manager does on the user's request, where the
    /// platform can say (the title bar KompozR draws follows the app core's [`Platform::window_capabilities`] and
    /// these together).
    fn set_window_buttons(&mut self, minimizable: bool, maximizable: bool) {
        let _ = (minimizable, maximizable);
    }
    /// (stage 20) The window of another process's it is the child of ([`WindowSpec::foreign_parent`]; none: no
    /// parent), where the platform has such parents (Wayland's xdg-foreign, X11's `WM_TRANSIENT_FOR`). One it can't
    /// use leaves the window unparented.
    fn set_foreign_parent(&mut self, parent: Option<&ForeignParent>) {
        let _ = parent;
    }
    /// A layer window ([`WindowSpec::layer`]) placed again as `layer` says, the window kept: its anchor resolved anew
    /// as its content's layout direction changed (Wayland's anchor set and committed, X11's place and strut, Windows'
    /// place and appbar edge, macOS's frame). Nothing for a window that isn't a layer.
    fn place_layer(&mut self, layer: &LayerSpec) {
        let _ = layer;
    }
    /// (stage 20) What the system draws behind the transparent window as its `Window` asks now (KompozR's
    /// [`WindowBackdrop`]; [`WindowBackdrop::None`]: nothing): told as it changes after the window opened (as it opens:
    /// [`WindowSpec::backdrop`]). The platform keeps its region as the window's size and placement change (its corners
    /// square while maximized or full screen: [`super::backdrop`]). Nothing where the system has no such thing.
    fn set_backdrop(&mut self, backdrop: &WindowBackdrop) {
        let _ = backdrop;
    }
    /// (stage 20) Whether the system blurs behind the window now: its backdrop asked for and shown (the compositor
    /// offering it and its blur on). Asked between frames: what the content reads (`LocalWindowBackdrop`), followed
    /// as the compositor's support comes and goes.
    fn backdrop_shown(&self) -> bool {
        false
    }
    /// (stage 19) How this platform turns its window into the activity's picture-in-picture
    /// ([`set_picture_in_picture`](Platform::set_picture_in_picture)); asked once, as the core starts.
    fn picture_in_picture_support(&self) -> PipChange {
        PipChange::Unsupported
    }
    /// (stage 19) The window as the activity's picture-in-picture (Android's, on a desktop): `Some` — undecorated,
    /// above the other windows, out of the taskbar and the window switcher, on every workspace where the platform has
    /// such things, of `pip`'s size and place (from minimized or maximized too); its resizing keeping `pip`'s aspect
    /// ratio where the platform can —, again while it is in it (a new size); `None`: back as it was before (its
    /// decorations, place, size, placement and stacking). Only where [`picture_in_picture_support`] says
    /// [`PipChange::InPlace`] (a [`PipChange::Reopen`] platform's window is opened anew instead: told again with a
    /// size only while it is open as one).
    ///
    /// [`picture_in_picture_support`]: Platform::picture_in_picture_support
    fn set_picture_in_picture(&mut self, pip: Option<&PipWindow>) {
        let _ = pip;
    }
    /// (stage 19) The activity's picture-in-picture entered by the platform itself (the web's media session's) at
    /// `pip`'s size while its parameters say so (Android's auto-enter); `None`: not. Where the core enters it by
    /// itself (the window minimized), nothing.
    fn set_picture_in_picture_auto(&mut self, pip: Option<&PipWindow>) {
        let _ = pip;
    }
    /// Its icon (none: the app's).
    fn set_icon(&mut self, icon: Option<&TrayImage>) {
        let _ = icon;
    }
    /// Its menu bar's menus as they are now (each a `Menu` item with its items; none: it has none any more): what
    /// shows it. The platform's own menu (Windows' HMENU, macOS's main NSMenu while the window is key) answers
    /// [`MenuBarShown::Native`], the desktop's global menu (Linux's dbusmenu export) [`MenuBarShown::Exported`]; by
    /// default KompozR draws it at the window's top ([`MenuBarShown::Drawn`], as Compose Desktop's Swing JMenuBar
    /// on Linux). Clicks on a platform's menu come back as [`Event::MenuBarItem`]. Asked again as the menus change
    /// and after [`Event::MenuBarHostChanged`].
    fn set_menu_bar(&mut self, menus: Option<&[TrayMenuItem]>) -> MenuBarShown {
        let _ = menus;
        MenuBarShown::Drawn
    }
    /// (stage 20) Whether the platform shows context menus of its own of `style`
    /// ([`show_context_menu`](Platform::show_context_menu)): Windows' and macOS's menus, Android's floating toolbar
    /// (of both styles); none by default (Linux, the web: the app draws its own).
    fn shows_context_menus(&self, style: PlatformContextMenuStyle) -> bool {
        let _ = style;
        false
    }
    /// (stage 20) The size (px) a context menu's items' icons are drawn at for the platform (its small icons': 16
    /// points by default, as the menu bar's).
    fn context_menu_icon_size(&self) -> i32 {
        16
    }
    /// (stage 20) Shows `items` as the platform's own context menu `id` of `style` at `anchor` (points in the
    /// window: a point's zero-size rectangle, or a part's bounds, the menu beside them), or — the same `id` again, a
    /// floating toolbar shown — moves it and shows these items; once it closes, however it closes but by
    /// [`dismiss_context_menu`](Platform::dismiss_context_menu), [`Event::ContextMenuClosed`] tells with its `id`
    /// which item was picked (its path in `items`), if any. Asked only of the styles
    /// [`shows_context_menus`](Platform::shows_context_menus) answers for, after the host's events are handled (a
    /// modal menu's loop out of the app's step). Shown in its dark form or its light one as `dark` says (the app's:
    /// its night mode applied, `PlatformContextMenuRequest::dark`), whatever the system's theme is.
    fn show_context_menu(
        &mut self,
        id: u64,
        anchor: Rect,
        style: PlatformContextMenuStyle,
        dark: bool,
        items: &[TrayMenuItem],
    ) {
        let _ = (id, anchor, style, dark, items);
    }
    /// (stage 20) Closes context menu `id` if it is still shown (nothing told back).
    fn dismiss_context_menu(&mut self, id: u64) {
        let _ = id;
    }
    /// Where it is on the screen, its points (none: not told, as on Wayland).
    fn window_position(&self) -> Option<(i32, i32)> {
        None
    }
    /// How the window manager placed it, as it last said (none: not told).
    fn window_placement(&self) -> Option<WindowPlacement> {
        None
    }
    /// The size of the screen it is on, its points (none: not told): what an aligned position is worked out in.
    fn screen_size(&self) -> Option<(i32, i32)> {
        None
    }
    /// The part of that screen windows are placed in (its menu bar, Dock or panels left out: Compose Desktop's
    /// screen bounds less the screen's insets), its points, from the top left of the space positions are in: x, y,
    /// width, height (none: not told). An aligned position is worked out in it. By default all of
    /// [`screen_size`](Platform::screen_size) from its top left.
    fn screen_area(&self) -> Option<(i32, i32, i32, i32)> {
        self.screen_size().map(|(w, h)| (0, 0, w, h))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_edge_anchors_have_a_thickness() {
        assert_eq!(PhysicalAnchor::Top.thickness(), Some(LayerThickness::Height));
        assert_eq!(PhysicalAnchor::Bottom.thickness(), Some(LayerThickness::Height));
        assert_eq!(PhysicalAnchor::Left.thickness(), Some(LayerThickness::Width));
        assert_eq!(PhysicalAnchor::Right.thickness(), Some(LayerThickness::Width));
        for corner in
            [PhysicalAnchor::TopLeft, PhysicalAnchor::BottomRight, PhysicalAnchor::Center, PhysicalAnchor::Fill]
        {
            assert_eq!(corner.thickness(), None, "{corner:?}");
        }
        // (a relative edge resolves to an edge in both directions: it keeps its thickness)
        for direction in [LayoutDirection::Ltr, LayoutDirection::Rtl] {
            assert_eq!(resolve_anchor(LayerAnchor::Start, direction).thickness(), Some(LayerThickness::Width));
            assert_eq!(resolve_anchor(LayerAnchor::End, direction).thickness(), Some(LayerThickness::Width));
        }
    }

    fn layer(anchor: PhysicalAnchor) -> LayerSpec {
        let asked = kompoz_ui::window::WindowLayer();
        LayerSpec { anchor, ..LayerSpec::resolved(&asked, LayoutDirection::Ltr) }
    }

    /// (stage 21) A window that isn't focusable shows its layer taking no keyboard, whatever it asks; a focusable one
    /// as it asks.
    #[test]
    fn a_layer_of_a_window_that_isnt_focusable_takes_no_keyboard() {
        for keyboard in [LayerKeyboard::None, LayerKeyboard::OnDemand, LayerKeyboard::Exclusive] {
            let asked = LayerSpec { keyboard, ..layer(PhysicalAnchor::Top) };
            assert_eq!(asked.of_focusable(false).keyboard, LayerKeyboard::None, "{keyboard:?}");
            assert_eq!(asked.of_focusable(true), asked, "{keyboard:?}");
            let mut spec = WindowSpec::main("Layer", kompoz_graphics::Dp(10.0), kompoz_graphics::Dp(10.0));
            spec.layer = Some(asked);
            spec.focusable = false;
            assert_eq!(spec.layer_shown().map(|l| l.keyboard), Some(LayerKeyboard::None));
        }
    }

    /// (stage 21) The margin keeps a layer off the edges it is attached to: an edge's three, a corner's two, `Fill`'s
    /// four, `Center`'s none.
    #[test]
    fn a_layer_is_attached_to_its_anchors_edges() {
        use PhysicalAnchor as P;
        for (anchor, edges) in [
            (P::Top, [true, true, true, false]),
            (P::Bottom, [true, false, true, true]),
            (P::Left, [true, true, false, true]),
            (P::Right, [false, true, true, true]),
            (P::TopLeft, [true, true, false, false]),
            (P::BottomRight, [false, false, true, true]),
            (P::Center, [false; 4]),
            (P::Fill, [true; 4]),
        ] {
            assert_eq!(layer(anchor).attached_edges(), edges, "{anchor:?}");
        }
    }

    /// (stage 21) A layer's room for its shadow: its shadow's own where it isn't attached, cut to its margin where it
    /// is (the window stays at its margin, the shadow cut at the screen's edge), the larger side's on both sides of an
    /// axis it isn't attached on at all (kept centered); its margins to the window system the margin less that room.
    #[test]
    fn a_layers_shadow_room_keeps_it_at_its_margin() {
        use PhysicalAnchor as P;
        // (a shadow 12 round, 4 down: 12 left and right, 8 above, 16 below)
        let insets = [12, 8, 12, 16];
        // A top panel without a margin: no room above it, left or right (the screen's edges), all of it below.
        let top = layer(P::Top);
        assert_eq!(top.shadow_room(insets, 0), [0, 0, 0, 16]);
        assert_eq!(top.margins_with_room([0, 0, 0, 16], 0), [0, 0, 0, 0]);
        // 10 from the edges: the room above it 8 (its shadow's), beside it 10 (cut), the margins what is left.
        assert_eq!(top.shadow_room(insets, 10), [10, 8, 10, 16]);
        assert_eq!(top.margins_with_room([10, 8, 10, 16], 10), [0, 2, 0, 10]);
        // A bottom panel 20 up: its shadow's room on every side, the margins 8 left and right, 4 below.
        let bottom = layer(P::Bottom);
        assert_eq!(bottom.shadow_room(insets, 20), insets);
        assert_eq!(bottom.margins_with_room(insets, 20), [8, 20, 8, 4]);
        // A corner: cut on its two edges only.
        assert_eq!(layer(P::BottomRight).shadow_room(insets, 4), [12, 8, 4, 4]);
        // `Center`: the larger side's on both sides of each axis, the window kept in the middle.
        assert_eq!(layer(P::Center).shadow_room(insets, 0), [12, 16, 12, 16]);
        // `Fill`: cut on all four.
        assert_eq!(layer(P::Fill).shadow_room(insets, 6), [6, 6, 6, 6]);
        // (no shadow: no room, the margin as it is)
        assert_eq!(top.shadow_room([0; 4], 10), [0; 4]);
        assert_eq!(top.margins_with_room([0; 4], 10), [10, 10, 10, 10]);
        // (a negative margin is none)
        assert_eq!(top.shadow_room(insets, -5), [0, 0, 0, 16]);
    }

    /// A panel at the anchor's monitor's work area's edge nearer the anchor, centered on it along that edge, kept in
    /// it: a taskbar below (Windows'), a panel above (KDE's), two monitors.
    #[test]
    fn a_panel_goes_to_the_work_areas_edge_nearer_its_anchor() {
        let size = IntSize::new(380, 560);
        let monitor = IntRect::new(0, 0, 1920, 1080);
        // (the taskbar's 48 px at the bottom: the click on its icon near the right)
        let work = IntRect::new(0, 0, 1920, 1032);
        assert_eq!(popup_position(IntOffset { x: 1800, y: 1060 }, monitor, work, size), IntOffset { x: 1540, y: 472 });
        // (a panel's 32 px at the top: the icon in its middle, one at its left end)
        let work = IntRect::new(0, 32, 1920, 1080);
        assert_eq!(popup_position(IntOffset { x: 960, y: 10 }, monitor, work, size), IntOffset { x: 770, y: 32 });
        assert_eq!(popup_position(IntOffset { x: 5, y: 10 }, monitor, work, size), IntOffset { x: 0, y: 32 });
        // A second monitor right of the first, the work area the whole desktop's (X11's _NET_WORKAREA): its own part.
        let right = IntRect::new(1920, 0, 3840, 1080);
        let desktop = IntRect::new(0, 32, 3840, 1080);
        assert_eq!(popup_position(IntOffset { x: 3830, y: 5 }, right, desktop, size), IntOffset { x: 3460, y: 32 });
        // A work area too small for it: the monitor's.
        let small = IntRect::new(0, 600, 1920, 1080);
        assert_eq!(popup_position(IntOffset { x: 960, y: 1070 }, monitor, small, size), IntOffset { x: 770, y: 520 });
    }
}
