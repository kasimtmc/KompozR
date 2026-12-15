//! (stage 19) The content's own window taken full screen and back, from inside it (KompozR's own: Compose Desktop's
//! content sets its `WindowState`'s placement, which the main window of `App::run` has none of; Android's
//! `WindowInsetsControllerCompat.hide(systemBars())`; the web's Fullscreen API).
//!
//! ```text
//! val fullscreen = LocalWindowFullscreen.current
//! IconButton(onClick = { fullscreen.toggle() }) { Icon(if (fullscreen.isFullscreen) ExitIcon else EnterIcon) }
//! FullscreenEffect(enabled = playing)   // full screen while composed (and enabled), as it was after
//! ```
//!
//! [`LocalWindowFullscreen`] is the window the content is in — the app's main window, a `Window` of its (whose
//! `WindowState`'s placement it sets: the same state), a dialog's owner. Its state is read like any state (a read
//! recomposes when it changes); the window follows at its next frame, and what the user does (a desktop's F11, a
//! window manager's own fullscreen, Escape leaving the browser's, a swipe bringing Android's bars back for a while)
//! is read back into it. Each platform does it as it does: the window manager's fullscreen on X11 and Wayland, the
//! window's own fullscreen space on macOS, a borderless window over the monitor on Windows, the page's canvas in
//! the browser's fullscreen (which only follows a click or a key: the browser refuses it otherwise), Android's
//! system bars hidden (immersive: a swipe from the edge shows them for a while). Outside a platform's window (a
//! test rule's composition) it is a state of its own that nothing follows ([`WindowFullscreen::is_supported`]
//! false).

use super::application::{WindowPlacement, WindowState};
use kompoz_runtime::{DisposableEffect, KompozitionLocal, kompozable, on_dispose};
use std::cell::Cell;
use std::rc::Rc;

struct Inner {
    state: WindowState,
    /// The placement to go back to (what it was as it went full screen).
    restore: Cell<WindowPlacement>,
    supported: bool,
}

/// A window's full screen as its content asks for it ([`LocalWindowFullscreen`]). Clones are the same window's.
///
/// Kotlin: `WindowFullscreen`
#[derive(Clone)]
pub struct WindowFullscreen(Rc<Inner>);

impl PartialEq for WindowFullscreen {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for WindowFullscreen {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "WindowFullscreen({}, supported: {})",
            self.0.state.placement() == WindowPlacement::Fullscreen,
            self.0.supported
        )
    }
}

impl Default for WindowFullscreen {
    /// One that no window follows (outside a platform's window).
    fn default() -> WindowFullscreen {
        WindowFullscreen::new(WindowState::default(), false)
    }
}

impl WindowFullscreen {
    /// The full screen of the window whose state is `state` (its placement: what the app core gives the platform's
    /// window); `supported`: whether a window follows it.
    pub fn new(state: WindowState, supported: bool) -> WindowFullscreen {
        WindowFullscreen(Rc::new(Inner { state, restore: Cell::new(WindowPlacement::Floating), supported }))
    }

    /// Whether the window is full screen (a state: reading it recomposes as it changes).
    ///
    /// Kotlin: `isFullscreen`
    pub fn is_fullscreen(&self) -> bool {
        self.0.state.placement() == WindowPlacement::Fullscreen
    }

    /// Takes the window full screen, or back to how it was placed before (maximized, floating).
    ///
    /// Kotlin: `setFullscreen(fullscreen: Boolean)`
    pub fn set_fullscreen(&self, fullscreen: bool) {
        let now = self.0.state.placement();
        if fullscreen && now != WindowPlacement::Fullscreen {
            self.0.restore.set(now);
            self.0.state.set_placement(WindowPlacement::Fullscreen);
        } else if !fullscreen && now == WindowPlacement::Fullscreen {
            self.0.state.set_placement(self.0.restore.get());
        }
    }

    /// [`set_fullscreen`](Self::set_fullscreen) as Kotlin's property is set (`fullscreen.isFullscreen = true`).
    ///
    /// Kotlin: `isFullscreen` (its setter)
    pub fn set_is_fullscreen(&self, fullscreen: bool) {
        self.set_fullscreen(fullscreen);
    }

    /// Full screen if it isn't, back if it is.
    pub fn toggle(&self) {
        self.set_fullscreen(!self.is_fullscreen());
    }

    /// Whether a window follows it (false outside a platform's window: a test's composition).
    pub fn is_supported(&self) -> bool {
        self.0.supported
    }

    /// The window's state it sets the placement of.
    pub fn window_state(&self) -> WindowState {
        self.0.state.clone()
    }
}

/// The window the content is in, to take full screen and back (module docs). The app core provides each window's.
pub static LocalWindowFullscreen: KompozitionLocal<WindowFullscreen> =
    KompozitionLocal::new_static(WindowFullscreen::default);

/// Holds the window full screen while it is composed and `enabled` (a video playing full screen, a slideshow), and
/// takes it back to how it was when it leaves or `enabled` turns false — unless the user left full screen
/// meanwhile.
///
/// Kotlin: `FullscreenEffect(enabled: Boolean = true)`
#[kompozable]
pub fn FullscreenEffect(#[default(true)] enabled: bool) {
    let window = LocalWindowFullscreen.current();
    DisposableEffect((window.clone(), enabled), move || {
        let asked = enabled && !window.is_fullscreen();
        if asked {
            window.set_fullscreen(true);
        }
        let w = window.clone();
        on_dispose(move || {
            if asked {
                w.set_fullscreen(false);
            }
        })
    });
}
