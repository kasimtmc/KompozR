//! (stage 20) A window's own frame where the desktop asks apps for one (KompozR's own: Compose for Desktop has none;
//! Jewel's `DecoratedWindow` is the nearest): `Window(ownFrame = true)` asks for it, and it is drawn only where the
//! session wants windows to draw their own frame — the Yurt desktop's (`XDG_CURRENT_DESKTOP`, a list split by `:`,
//! naming `Yurt`), or wherever `KOMPOZ_OWN_FRAME=1` forces it (`KOMPOZ_OWN_FRAME=0` forces it off, Yurt's too).
//! Elsewhere the window is what its other parameters say, as without the option.
//!
//! ```text
//! Window(
//!     onCloseRequest = ::exitApplication,
//!     title = "Tını",
//!     transparent = true,
//!     backdrop = WindowBackdrop.Blur,
//!     ownFrame = true,
//! ) {
//!     val frame = LocalWindowFrame.current
//!     if (frame.isTitleBarShown) { /* KompozR's bar is above the content, frame.titleBarHeight tall */ }
//! }
//! ```
//!
//! While it is drawn the window is undecorated and transparent, its corners rounded by 12 dp (its `cornerRadius` or
//! `frameStyle`'s where they give one) with a shadow around it (theirs where they give one), its backdrop kept; and
//! KompozR draws a title bar 40 dp tall at its top ([`OWN_TITLE_BAR_HEIGHT`]: foundation's `WindowTitleBar`) — part
//! of the window's glass, the window's buttons at its end, no name or icon — above the content, unless the content
//! places a `WindowTitleBar` of its own (in its theme, its own items in the bar: then that one is the bar); a hairline
//! along the window's edge. Maximized its corners are square and it has no shadow or edge; full screen it has no bar.
//! [`LocalWindowFrame`] tells the content what it got.

use super::application::WindowPlacement;
use crate::Modifier;
use kompoz_graphics::{Color, Dp};
use kompoz_runtime::{
    DisposableEffect, KompozitionLocal, MutableState, SideEffect, kompozable, mutable_confined_state_of, on_dispose,
};
use std::fmt;
use std::rc::Rc;
use std::sync::OnceLock;

/// The environment variable that forces a window's own frame on (`1`) or off (`0`) wherever the app asks for it
/// (`Window(ownFrame = true)`), the desktop's wish left aside: for trying it out and finding faults.
pub const OWN_FRAME_ENV: &str = "KOMPOZ_OWN_FRAME";

/// The desktop whose sessions want windows to draw their own frame (as `XDG_CURRENT_DESKTOP` names it).
pub const OWN_FRAME_DESKTOP: &str = "Yurt";

/// How tall the own frame's title bar is.
pub const OWN_TITLE_BAR_HEIGHT: Dp = Dp(40.0);

/// How round an own frame's corners are where the window's parameters give no radius of their own.
pub const OWN_FRAME_CORNER_RADIUS: Dp = Dp(12.0);

/// Whether a window asking for its own frame draws it: `force` is [`OWN_FRAME_ENV`]'s value (`1`, `true`, `on` or
/// `yes`: drawn; `0`, `false`, `off` or `no`: not; anything else, or none: as the desktop says), `desktops`
/// `XDG_CURRENT_DESKTOP`'s (a list split by `:`: drawn where one of them is [`OWN_FRAME_DESKTOP`], its case aside).
pub fn own_frame_wanted(force: Option<&str>, desktops: Option<&str>) -> bool {
    match force.map(|f| f.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "true" | "on" | "yes") => return true,
        Some("0" | "false" | "off" | "no") => return false,
        _ => {}
    }
    desktops.is_some_and(|d| d.split(':').any(|name| name.trim().eq_ignore_ascii_case(OWN_FRAME_DESKTOP)))
}

/// What draws a window's own frame: the window-frame library's (`kompoz-window-frame`, the umbrella's `window-frame`
/// feature), given as it starts ([`set_own_frame_drawing`]). Without it a window asking for its own frame is what its
/// other parameters say (told once on the standard error where the desktop wants one), and an app carries nothing of
/// the frame's drawing: the bar, the edge.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub struct OwnFrameDrawing {
    /// KompozR's bar above the content (where the content places none of its own), with the platform's modifier.
    pub title_bar: fn(Modifier),
    /// The window's edge laid on its framed content (`modifier`), its corners `corner_radius` round: in a
    /// composition, as the frame is now (none maximized).
    pub edge: fn(Modifier, Dp) -> Modifier,
}

static DRAWING: OnceLock<OwnFrameDrawing> = OnceLock::new();

/// The window-frame library's drawing given to the core (its installer's, as the platform starts; a test's). Only
/// the first is kept.
#[doc(hidden)]
pub fn set_own_frame_drawing(drawing: OwnFrameDrawing) {
    let _ = DRAWING.set(drawing);
}

/// What draws a window's own frame, where the window-frame library gave it.
#[doc(hidden)]
pub fn own_frame_drawing() -> Option<OwnFrameDrawing> {
    DRAWING.get().copied()
}

/// [`own_frame_wanted`] as this process's environment says, where the window-frame library draws the frame
/// ([`own_frame_drawing`]).
pub fn own_frame_wanted_here() -> bool {
    let force = std::env::var(OWN_FRAME_ENV).ok();
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").ok();
    let wanted = own_frame_wanted(force.as_deref(), desktops.as_deref());
    if wanted && own_frame_drawing().is_none() {
        static TOLD: std::sync::Once = std::sync::Once::new();
        TOLD.call_once(|| {
            eprintln!(
                "kompoz: Window(own_frame = true) where the desktop wants windows' own frames, but the app hasn't the \
                 window-frame library (feature `window-frame` of `kompoz`): the window keeps the frame its other \
                 parameters say"
            )
        });
        return false;
    }
    wanted
}

struct Inner {
    active: MutableState<bool>,
    placement: MutableState<WindowPlacement>,
    can_minimize: MutableState<bool>,
    can_maximize: MutableState<bool>,
    /// The content color of the bar the content places (its edge drawn in a light tint of it); unspecified: none
    /// placed, or the system theme's.
    content_color: MutableState<Color>,
    /// The app's theme's content and background colors (its outermost theme's, as it tells them:
    /// [`WindowFrameTheme`]); unspecified: no theme told them.
    theme_colors: MutableState<(Color, Color)>,
    /// How many title bars the content places itself (foundation's `WindowTitleBar`): KompozR's own above the content
    /// only while none.
    placed: MutableState<u32>,
}

/// What a window's own frame is now ([`LocalWindowFrame`]): whether it is drawn, whether its title bar is shown and
/// how tall it is, and what the bar shows (the window's maximized state, the buttons the window asks for and the
/// window manager has). Each a state, read as any state (a read recomposes as it changes). Clones are the same
/// window's.
///
/// Kotlin: `WindowFrameInfo`
#[derive(Clone)]
pub struct WindowFrameInfo(Rc<Inner>);

impl WindowFrameInfo {
    /// A window's, no frame of its own yet (the app core's, which follows the window).
    pub fn new() -> WindowFrameInfo {
        WindowFrameInfo(Rc::new(Inner {
            active: mutable_confined_state_of(false),
            placement: mutable_confined_state_of(WindowPlacement::Floating),
            can_minimize: mutable_confined_state_of(true),
            can_maximize: mutable_confined_state_of(true),
            content_color: mutable_confined_state_of(Color::Unspecified),
            theme_colors: mutable_confined_state_of((Color::Unspecified, Color::Unspecified)),
            placed: mutable_confined_state_of(0),
        }))
    }

    /// Whether the window draws its own frame (it asked for it, and the desktop wants it or it is forced:
    /// [`own_frame_wanted`]).
    ///
    /// Kotlin: `isActive`
    pub fn is_active(&self) -> bool {
        self.0.active.get()
    }

    /// Whether its title bar is shown: its own frame drawn and the window not full screen.
    ///
    /// Kotlin: `isTitleBarShown`
    pub fn is_title_bar_shown(&self) -> bool {
        self.is_active() && self.0.placement.get() != WindowPlacement::Fullscreen
    }

    /// How tall its title bar is ([`OWN_TITLE_BAR_HEIGHT`]; 0 while it isn't shown).
    ///
    /// Kotlin: `titleBarHeight`
    pub fn title_bar_height(&self) -> Dp {
        if self.is_title_bar_shown() { OWN_TITLE_BAR_HEIGHT } else { Dp(0.0) }
    }

    /// Whether the window is maximized (its corners square, no shadow; Maximize restores it).
    ///
    /// Kotlin: `isMaximized`
    pub fn is_maximized(&self) -> bool {
        self.0.placement.get() == WindowPlacement::Maximized
    }

    /// Whether the window is minimized from its bar: the window asks for it (`Window(minimizable)`, true unless it
    /// says otherwise) and the window manager minimizes it (Wayland's `xdg_toplevel.wm_capabilities`, where the
    /// compositor tells it; else true). The bar's Minimize shown only then.
    ///
    /// Kotlin: `canMinimize`
    pub fn can_minimize(&self) -> bool {
        self.0.can_minimize.get()
    }

    /// Whether the window is maximized from its bar (`Window(maximizable)` and the window manager, as
    /// [`can_minimize`](Self::can_minimize)): the bar's Maximize shown, and its double click maximizing, only then.
    ///
    /// Kotlin: `canMaximize`
    pub fn can_maximize(&self) -> bool {
        self.0.can_maximize.get()
    }

    /// Whether the content places a title bar of its own (foundation's `WindowTitleBar`): KompozR's isn't drawn above
    /// it then.
    ///
    /// Kotlin: `isTitleBarPlacedByContent`
    pub fn is_title_bar_placed_by_content(&self) -> bool {
        self.0.placed.get() > 0
    }

    /// A title bar of the content's own came (`true`) or went (foundation's `WindowTitleBar`, as it enters and leaves
    /// the composition).
    #[doc(hidden)]
    pub fn title_bar_placed(&self, placed: bool) {
        let n = self.0.placed.peek();
        self.0.placed.set(if placed { n + 1 } else { n.saturating_sub(1) });
    }

    /// The content color of the title bar the content places (unspecified: none, or the system theme's): the
    /// window's edge is drawn in a light tint of it.
    #[doc(hidden)]
    pub fn title_bar_content_color(&self) -> Color {
        self.0.content_color.get()
    }

    /// The content's title bar's content color (foundation's `WindowTitleBar`, as it is composed).
    #[doc(hidden)]
    pub fn set_title_bar_content_color(&self, color: Color) {
        if self.0.content_color.peek() != color {
            self.0.content_color.set(color);
        }
    }

    /// The app's theme's content color, as its outermost theme told it ([`WindowFrameTheme`]; unspecified: none
    /// did): the bar's glyphs and the window's edge follow it where the bar is given no color of its own.
    #[doc(hidden)]
    pub fn theme_content_color(&self) -> Color {
        self.0.theme_colors.get().0
    }

    /// The app's theme's background color, as its outermost theme told it (unspecified: none did): the bar's shade
    /// is a dark theme's over a dark one.
    #[doc(hidden)]
    pub fn theme_background_color(&self) -> Color {
        self.0.theme_colors.get().1
    }

    /// The app's theme's colors (content, background), told by its outermost theme ([`WindowFrameTheme`]).
    #[doc(hidden)]
    pub fn set_theme_colors(&self, colors: (Color, Color)) {
        if self.0.theme_colors.peek() != colors {
            self.0.theme_colors.set(colors);
        }
    }

    /// What the window is now (the app core's, between frames): set where it changed.
    pub fn update(&self, active: bool, placement: WindowPlacement, (can_minimize, can_maximize): (bool, bool)) {
        fn set<T: PartialEq + Clone + 'static>(state: &MutableState<T>, value: T) {
            if state.peek() != value {
                state.set(value);
            }
        }
        set(&self.0.active, active);
        set(&self.0.placement, placement);
        set(&self.0.can_minimize, can_minimize);
        set(&self.0.can_maximize, can_maximize);
    }
}

impl Default for WindowFrameInfo {
    /// One that no window follows: no frame of its own.
    fn default() -> WindowFrameInfo {
        WindowFrameInfo::new()
    }
}

impl PartialEq for WindowFrameInfo {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for WindowFrameInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "WindowFrameInfo(active: {}, {:?}, placed: {})",
            self.0.active.peek(),
            self.0.placement.peek(),
            self.0.placed.peek()
        )
    }
}

/// The window's own frame as it is now (KompozR's own; module docs). The app core provides each window's; outside a
/// platform's window there is none.
pub static LocalWindowFrame: KompozitionLocal<WindowFrameInfo> = KompozitionLocal::new_static(WindowFrameInfo::default);

/// Whether a theme around has told the window's own frame its colors ([`WindowFrameTheme`]): a theme provides
/// `true` to what is inside it, so only the window's outermost theme tells them.
#[doc(hidden)]
pub static LocalWindowFrameThemed: KompozitionLocal<bool> = KompozitionLocal::new_static(|| false);

/// A theme's colors told to the window's own frame (KompozR's own; a theme's to call, as kompoz-material3's
/// `MaterialTheme` does, providing [`LocalWindowFrameThemed`] `true` to its content): where the window draws its own
/// frame and no theme around has told them, its title bar (glyphs, shade) and its edge follow `content_color` and
/// `background` — the app's own colors without the app placing a `WindowTitleBar` — until the theme leaves. Nothing
/// where the window has no frame of its own, nor inside another theme (the outermost theme of the window wins).
#[kompozable]
pub fn WindowFrameTheme(content_color: Color, background: Color) {
    if own_frame_drawing().is_none() || LocalWindowFrameThemed.current() {
        return;
    }
    let frame = LocalWindowFrame.current();
    if !frame.is_active() {
        return;
    }
    let told = frame.clone();
    SideEffect(move || told.set_theme_colors((content_color, background)));
    let gone = frame.clone();
    DisposableEffect(frame, move || {
        on_dispose(move || gone.set_theme_colors((Color::Unspecified, Color::Unspecified)))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_nothing_draws_is_never_drawn() {
        // (forced on: drawn only where the window-frame library gave its drawing, none in this crate's tests)
        // SAFETY: no other test of this crate reads or writes the variable.
        unsafe { std::env::set_var(OWN_FRAME_ENV, "1") };
        let wanted = own_frame_wanted_here();
        unsafe { std::env::remove_var(OWN_FRAME_ENV) };
        assert!(own_frame_drawing().is_none());
        assert!(!wanted);
    }

    #[test]
    fn the_frame_is_yurt_s_or_forced() {
        // (no wish, no Yurt: none)
        assert!(!own_frame_wanted(None, None));
        assert!(!own_frame_wanted(None, Some("KDE")));
        assert!(!own_frame_wanted(None, Some("ubuntu:GNOME")));
        assert!(!own_frame_wanted(None, Some("Yurtish")));
        // (Yurt anywhere in the list, its case aside)
        assert!(own_frame_wanted(None, Some("Yurt")));
        assert!(own_frame_wanted(None, Some("yurt")));
        assert!(own_frame_wanted(None, Some("COSMIC:Yurt")));
        assert!(own_frame_wanted(None, Some("Yurt:GNOME")));
        // (forced on, off; anything else: the desktop's)
        assert!(own_frame_wanted(Some("1"), Some("KDE")));
        assert!(own_frame_wanted(Some("true"), None));
        assert!(own_frame_wanted(Some(" ON "), None));
        assert!(!own_frame_wanted(Some("0"), Some("Yurt")));
        assert!(!own_frame_wanted(Some("off"), Some("Yurt")));
        assert!(own_frame_wanted(Some(""), Some("Yurt")));
        assert!(!own_frame_wanted(Some("maybe"), Some("KDE")));
    }

    #[test]
    fn the_bar_is_shown_unless_full_screen() {
        let info = WindowFrameInfo::new();
        assert!(!info.is_active() && !info.is_title_bar_shown());
        assert_eq!(info.title_bar_height(), Dp(0.0));
        info.update(true, WindowPlacement::Floating, (true, false));
        assert!(info.is_title_bar_shown() && !info.is_maximized());
        assert_eq!(info.title_bar_height(), OWN_TITLE_BAR_HEIGHT);
        assert!(info.can_minimize() && !info.can_maximize());
        info.update(true, WindowPlacement::Maximized, (true, true));
        assert!(info.is_title_bar_shown() && info.is_maximized());
        info.update(true, WindowPlacement::Fullscreen, (true, true));
        assert!(info.is_active() && !info.is_title_bar_shown());
        assert_eq!(info.title_bar_height(), Dp(0.0));
    }

    #[test]
    fn the_content_s_bars_are_counted() {
        let info = WindowFrameInfo::new();
        assert!(!info.is_title_bar_placed_by_content());
        info.title_bar_placed(true);
        info.title_bar_placed(true);
        info.title_bar_placed(false);
        assert!(info.is_title_bar_placed_by_content());
        info.title_bar_placed(false);
        info.title_bar_placed(false);
        assert!(!info.is_title_bar_placed_by_content());
        assert_eq!(info.clone(), info);
        assert_ne!(info, WindowFrameInfo::new());
    }
}
