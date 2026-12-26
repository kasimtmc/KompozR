//! (stage 20) A transparent window's backdrop: what the system draws behind it, blurred, where its content leaves it
//! translucent (frosted glass). KompozR's own: Compose for Desktop has no such parameter (its windows show what is
//! behind them unblurred, through `transparent = true` alone).
//!
//! ```text
//! Window(
//!     onCloseRequest = ::exitApplication,
//!     transparent = true,
//!     backdrop = WindowBackdrop.Blur,
//! ) {
//!     val blurred = LocalWindowBackdrop.current.isBlurred
//!     Box(Modifier.fillMaxSize().background(Color.White.copy(alpha = if (blurred) 0.6f else 0.95f)))
//! }
//! ```
//!
//! [`WindowBackdrop`] is the `Window`'s (and `singleWindowApplication`'s) `backdrop`: a material behind the window's
//! content — all of it: with the system's title bar and frame (a decorated window) its client area, the frame the
//! system's own; an undecorated window's the window itself, its corners the window's `cornerRadius` (square while it
//! is maximized or full screen), never the room an undecorated window keeps around itself for its shadow. Each
//! platform asks its compositor for it as it can:
//!
//! - Wayland: ext-background-effect-v1's blur region where the compositor offers it, else KDE's
//!   `org_kde_kwin_blur` (the region a set of rectangles, rounded corners stepped a pixel row at a time:
//!   [`WindowShape::window`](super::WindowShape::window));
//! - X11: KWin's `_KDE_NET_WM_BLUR_BEHIND_REGION` property on the app's own X window (inside the frame KWin
//!   reparents it into), the same rectangles;
//! - Windows 11 (22H2 on): DWM's system backdrop (`DWMWA_SYSTEMBACKDROP_TYPE`: Mica, Mica Alt, Acrylic) behind the
//!   window's DirectComposition content, DWM's frame extended over the client area (under the system's title bar
//!   too); an undecorated window's corners DWM's round or small round ones (`DWMWA_WINDOW_CORNER_PREFERENCE`: the
//!   nearest to its `cornerRadius`) and its shadow DWM's;
//! - macOS: an `NSVisualEffectView` behind the content (blending what is behind the window) of the material, an
//!   undecorated window's corners its `cornerRadius`;
//! - elsewhere (GNOME's Mutter, Weston, Windows 10, wine, the web, Android) nothing: the window stays transparent.
//!
//! Every material blurs where the platform has only a plain blur (Linux); a portable material is the nearest of each
//! platform's ([`WindowBackdropMaterial`]). A backdrop needs the window `transparent` (a window that isn't draws its
//! own opaque background over it): an opaque window's is left out.
//!
//! [`LocalWindowBackdrop`] tells the content what it got: whether the system blurs behind it now
//! ([`WindowBackdropInfo::is_blurred`], a state read as any state: a read recomposes as it changes), followed while
//! the window is open — the compositor's blur turned off or on (KWin's blur effect toggled, Windows' transparency
//! effects, macOS's Reduce Transparency) changes it —, so the app can make its surfaces more opaque where nothing
//! blurs behind them.

use kompoz_runtime::{KompozitionLocal, MutableState, mutable_state_of};
use std::fmt;
use std::rc::Rc;

/// What a window's backdrop looks like (KompozR's own). The portable ones first, each the nearest of the platform's
/// where it has several: Linux has a plain blur only (every material is that blur there); Windows 11 has Mica
/// (`DWMSBT_MAINWINDOW`), Mica Alt (`DWMSBT_TABBEDWINDOW`) and Acrylic (`DWMSBT_TRANSIENTWINDOW`); macOS has
/// `NSVisualEffectView`'s materials, each of which is one here too (on Windows the nearest of its three).
///
/// | material | Windows 11 | macOS |
/// |---|---|---|
/// | `Blur` | Acrylic | `underWindowBackground` |
/// | `Acrylic` | Acrylic | `hudWindow` |
/// | `Mica` | Mica | `windowBackground` |
/// | `MicaAlt` | Mica Alt | `underPageBackground` |
/// | `Sidebar`, `WindowBackground`, `ContentBackground`, `UnderWindowBackground`, `UnderPageBackground` | Mica | its own |
/// | `Titlebar`, `HeaderView` | Mica Alt | its own |
/// | `Menu`, `Popover`, `HudWindow`, `Sheet`, `ToolTip`, `FullScreenUi` | Acrylic | its own |
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WindowBackdropMaterial {
    /// A plain blur of what is behind the window (the default: Linux's blur, Windows' Acrylic).
    Blur,
    /// A strong frosted blur with the system's tint, for transient surfaces (Windows' Acrylic, macOS's HUD
    /// window).
    Acrylic,
    /// The desktop's wallpaper, blurred and tinted, for a long-lived main window (Windows 11's Mica, macOS's window
    /// background).
    Mica,
    /// Mica's stronger tint, for a window with tabs in its title bar (Windows 11's Mica Alt).
    MicaAlt,
    /// macOS's title bar material (`NSVisualEffectView.Material.titlebar`).
    Titlebar,
    /// macOS's menu material.
    Menu,
    /// macOS's popover material.
    Popover,
    /// macOS's sidebar material.
    Sidebar,
    /// macOS's inline header or footer material.
    HeaderView,
    /// macOS's sheet material.
    Sheet,
    /// macOS's window background material.
    WindowBackground,
    /// macOS's heads-up display material.
    HudWindow,
    /// macOS's full-screen modal interface material.
    FullScreenUi,
    /// macOS's tooltip material.
    ToolTip,
    /// macOS's opaque content background material.
    ContentBackground,
    /// macOS's material under a window's background.
    UnderWindowBackground,
    /// macOS's material behind a document's pages.
    UnderPageBackground,
}

/// A window's backdrop (KompozR's own: `Window`'s and `singleWindowApplication`'s `backdrop`): what the system draws
/// behind the transparent window — `material` (none: nothing, [`WindowBackdrop::None`]) behind all of its content,
/// shaped as the window is (an undecorated window's corners its `Window(cornerRadius)`: the one radius its shadow,
/// its input and its backdrop follow). Module docs: [`super::backdrop`].
///
/// Kotlin: `WindowBackdrop`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WindowBackdrop {
    pub material: Option<WindowBackdropMaterial>,
}

#[allow(non_upper_case_globals)]
impl WindowBackdrop {
    /// No backdrop: what is behind a transparent window shows as it is (the default).
    pub const None: WindowBackdrop = WindowBackdrop { material: None };
    /// A plain blur behind the whole window.
    pub const Blur: WindowBackdrop = WindowBackdrop { material: Some(WindowBackdropMaterial::Blur) };
    /// Acrylic behind the whole window.
    pub const Acrylic: WindowBackdrop = WindowBackdrop { material: Some(WindowBackdropMaterial::Acrylic) };
    /// Mica behind the whole window.
    pub const Mica: WindowBackdrop = WindowBackdrop { material: Some(WindowBackdropMaterial::Mica) };
    /// Mica Alt behind the whole window.
    pub const MicaAlt: WindowBackdrop = WindowBackdrop { material: Some(WindowBackdropMaterial::MicaAlt) };

    /// Whether it asks for nothing (no material).
    pub fn is_none(&self) -> bool {
        self.material.is_none()
    }
}

#[kompoz_runtime::named]
impl WindowBackdrop {
    /// Its material changed, its own unless given (Kotlin's data class `copy`:
    /// `WindowBackdrop.Blur.copy(material = WindowBackdropMaterial.Sidebar)`).
    pub fn copy(&self, #[default(self.material)] material: Option<WindowBackdropMaterial>) -> WindowBackdrop {
        WindowBackdrop { material }
    }
}

impl Default for WindowBackdrop {
    fn default() -> WindowBackdrop {
        WindowBackdrop::None
    }
}

/// A window's backdrop of `material` (none: none).
#[kompoz_runtime::named(type)]
pub fn WindowBackdrop(material: Option<WindowBackdropMaterial>) -> WindowBackdrop {
    WindowBackdrop { material }
}

struct Inner {
    backdrop: MutableState<WindowBackdrop>,
    blurred: MutableState<bool>,
}

/// What a window's backdrop is now ([`LocalWindowBackdrop`]): the one its `Window` asks for and whether the system
/// blurs behind the window now. Clones are the same window's.
///
/// Kotlin: `WindowBackdropInfo`
#[derive(Clone)]
pub struct WindowBackdropInfo(Rc<Inner>);

impl WindowBackdropInfo {
    /// A window's, nothing asked for yet, nothing blurred (the app core's, which follows the platform).
    pub fn new() -> WindowBackdropInfo {
        WindowBackdropInfo(Rc::new(Inner {
            backdrop: mutable_state_of(WindowBackdrop::None),
            blurred: mutable_state_of(false),
        }))
    }

    /// Whether the system blurs behind the window now (its backdrop asked for, the window transparent, the platform
    /// and its compositor able, their blur on): a state, read as any state (a read recomposes as it changes).
    ///
    /// Kotlin: `isBlurred`
    pub fn is_blurred(&self) -> bool {
        self.0.blurred.get()
    }

    /// The backdrop the window asks for (none outside a platform's window, or where the window isn't transparent):
    /// a state.
    pub fn backdrop(&self) -> WindowBackdrop {
        self.0.backdrop.get()
    }

    /// What the platform did (the app core's, between frames): set where it changed.
    pub fn update(&self, backdrop: WindowBackdrop, blurred: bool) {
        if self.0.backdrop.peek() != backdrop {
            self.0.backdrop.set(backdrop);
        }
        if self.0.blurred.peek() != blurred {
            self.0.blurred.set(blurred);
        }
    }
}

impl Default for WindowBackdropInfo {
    /// One that no window follows: nothing asked, nothing blurred.
    fn default() -> WindowBackdropInfo {
        WindowBackdropInfo::new()
    }
}

impl PartialEq for WindowBackdropInfo {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for WindowBackdropInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "WindowBackdropInfo({:?}, blurred: {})", self.0.backdrop.peek(), self.0.blurred.peek())
    }
}

/// The window's backdrop as the system shows it (KompozR's own; module docs). The app core provides each window's;
/// outside a platform's window nothing is blurred.
pub static LocalWindowBackdrop: KompozitionLocal<WindowBackdropInfo> =
    KompozitionLocal::new_static(WindowBackdropInfo::default);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backdrops_are_built_as_kotlin_writes_them() {
        assert!(WindowBackdrop::None.is_none() && WindowBackdrop::default().is_none());
        let mica = kompoz_runtime::named_args!(WindowBackdrop(Some(WindowBackdropMaterial::Mica)));
        assert_eq!(mica, WindowBackdrop::Mica);
        let blur = kompoz_runtime::named_args!(mica.copy(material = Some(WindowBackdropMaterial::Blur)));
        assert_eq!(blur, WindowBackdrop::Blur);
        assert_eq!(kompoz_runtime::named_args!(mica.copy()), mica);
        assert_eq!(
            kompoz_runtime::named_args!(WindowBackdrop(Some(WindowBackdropMaterial::Blur))),
            WindowBackdrop::Blur
        );
        assert!(!WindowBackdrop::Acrylic.is_none());
    }

    #[test]
    fn the_info_is_set_where_it_changed() {
        let info = WindowBackdropInfo::new();
        assert!(!info.0.blurred.peek());
        info.update(WindowBackdrop::Blur, true);
        assert!(info.0.blurred.peek());
        assert_eq!(info.0.backdrop.peek(), WindowBackdrop::Blur);
        assert_eq!(info.clone(), info);
        assert_ne!(info, WindowBackdropInfo::new());
    }
}
