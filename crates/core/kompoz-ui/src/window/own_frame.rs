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
//! KompozR draws a title bar 40 dp tall at its top ([`OWN_TITLE_BAR_HEIGHT`]: foundation's `WindowTitleBar`) — the
//! app's icon and name at the start, the window's buttons at the end — above the content, unless the content places
//! a `WindowTitleBar` of its own (in its theme, on its own ground, with its own items in the bar's middle: then
//! that one is the bar). Maximized its corners are square and it has no shadow; full screen it has no bar.
//! [`LocalWindowFrame`] tells the content what it got.

use super::application::WindowPlacement;
use crate::draw::Painter;
use kompoz_graphics::Dp;
use kompoz_runtime::{
    KompozitionLocal, MutableState, mutable_confined_state_of, mutable_confined_state_of_with_policy,
    never_equal_policy,
};
use std::fmt;
use std::rc::Rc;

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

/// [`own_frame_wanted`] as this process's environment says.
pub fn own_frame_wanted_here() -> bool {
    let force = std::env::var(OWN_FRAME_ENV).ok();
    let desktops = std::env::var("XDG_CURRENT_DESKTOP").ok();
    own_frame_wanted(force.as_deref(), desktops.as_deref())
}

struct Inner {
    active: MutableState<bool>,
    placement: MutableState<WindowPlacement>,
    can_minimize: MutableState<bool>,
    can_maximize: MutableState<bool>,
    title: MutableState<String>,
    icon: MutableState<Option<Rc<dyn Painter>>>,
    /// How many title bars the content places itself (foundation's `WindowTitleBar`): KompozR's own above the content
    /// only while none.
    placed: MutableState<u32>,
}

/// What a window's own frame is now ([`LocalWindowFrame`]): whether it is drawn, whether its title bar is shown and
/// how tall it is, and what the bar shows (the window's maximized state, the buttons the window manager has, the
/// app's name and icon). Each a state, read as any state (a read recomposes as it changes). Clones are the same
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
            title: mutable_confined_state_of(String::new()),
            icon: mutable_confined_state_of_with_policy(None, never_equal_policy()),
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

    /// Whether the window manager minimizes the window (Wayland's `xdg_toplevel.wm_capabilities`, where the
    /// compositor tells it; else true): the bar's Minimize shown only then.
    ///
    /// Kotlin: `canMinimize`
    pub fn can_minimize(&self) -> bool {
        self.0.can_minimize.get()
    }

    /// Whether the window manager maximizes the window (as [`can_minimize`](Self::can_minimize)): the bar's Maximize
    /// shown, and its double click maximizing, only then.
    ///
    /// Kotlin: `canMaximize`
    pub fn can_maximize(&self) -> bool {
        self.0.can_maximize.get()
    }

    /// The window's title: the app's name the bar shows.
    ///
    /// Kotlin: `title`
    pub fn title(&self) -> String {
        self.0.title.get()
    }

    /// The window's icon, else the app's (none: the bar shows no icon).
    ///
    /// Kotlin: `icon`
    pub fn icon(&self) -> Option<Rc<dyn Painter>> {
        self.0.icon.get()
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

    /// What the window is now (the app core's, between frames): set where it changed.
    pub fn update(
        &self,
        active: bool,
        placement: WindowPlacement,
        (can_minimize, can_maximize): (bool, bool),
        title: &str,
        icon: Option<Rc<dyn Painter>>,
    ) {
        fn set<T: PartialEq + Clone + 'static>(state: &MutableState<T>, value: T) {
            if state.peek() != value {
                state.set(value);
            }
        }
        set(&self.0.active, active);
        set(&self.0.placement, placement);
        set(&self.0.can_minimize, can_minimize);
        set(&self.0.can_maximize, can_maximize);
        if self.0.title.peek() != title {
            self.0.title.set(title.to_string());
        }
        let same = match (&self.0.icon.peek(), &icon) {
            (None, None) => true,
            (Some(a), Some(b)) => a.painter_eq(&**b),
            _ => false,
        };
        if !same {
            self.0.icon.set(icon);
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
        info.update(true, WindowPlacement::Floating, (true, false), "Tını", None);
        assert!(info.is_title_bar_shown() && !info.is_maximized());
        assert_eq!(info.title_bar_height(), OWN_TITLE_BAR_HEIGHT);
        assert!(info.can_minimize() && !info.can_maximize());
        assert_eq!(info.title(), "Tını");
        info.update(true, WindowPlacement::Maximized, (true, true), "Tını", None);
        assert!(info.is_title_bar_shown() && info.is_maximized());
        info.update(true, WindowPlacement::Fullscreen, (true, true), "Tını", None);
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
