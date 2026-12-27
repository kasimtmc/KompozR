//! (stage 20, KompozR's own; Compose has none) The app's own light or dark choice for what the platform draws, as
//! AndroidX AppCompat's `AppCompatDelegate.setDefaultNightMode` sets an Android app's: [`set_default_night_mode`]
//! with [`NightMode::Yes`] or [`NightMode::No`] makes the app dark or light whatever the system's theme is,
//! [`NightMode::FollowSystem`] (the default) follows the system's again.
//!
//! The night mode is the app's: [`is_system_in_dark_theme`](crate::platform::is_system_in_dark_theme) answers it
//! (as Compose's `isSystemInDarkTheme` does on Android under AppCompat's night mode, the configuration's `uiMode`
//! being the app's), `LocalConfiguration`'s `uiMode` has its night bits, and every piece of UI the platform draws for
//! the app takes its light or dark form from it:
//!
//! - Android: the app's night mode (`UiModeManager.setApplicationNightMode` from Android 12, which the system keeps
//!   across launches; the activity's own configuration on Android 10 and 11), so its configuration, its theme (a
//!   DayNight one), the system bars' icons, the floating toolbar of the platform's context menus and of the text
//!   selection, and what else the system draws in the app's theme follow it;
//! - Windows: the windows' frames (DWM's `DWMWA_USE_IMMERSIVE_DARK_MODE`, the caption's colors), the popup menus
//!   (context menus, the menu bar's, the tray icons', the system menu: uxtheme's preferred app mode);
//! - macOS: the app's appearance (`NSApp.appearance`: Aqua or Dark Aqua; nil follows the system), so its windows'
//!   frames, its menus, alerts and panels;
//! - X11: the windows' frames as GNOME's and Xfce's window managers draw them (`_GTK_THEME_VARIANT`);
//! - the web: the page's `color-scheme`, what the browser draws in it (scroll bars, form controls) light or dark;
//! - KompozR's own title bar and menu bar, which read `is_system_in_dark_theme`.
//!
//! An app with a theme setting of its own (System, Light, Dark) sets the night mode from it as it changes, and draws
//! its theme from `is_system_in_dark_theme()` (which then answers the app's choice):
//!
//! ```text
//! LaunchedEffect(choice) {
//!     setDefaultNightMode(when (choice) {
//!         Theme.System -> NightMode.FollowSystem
//!         Theme.Light -> NightMode.No
//!         Theme.Dark -> NightMode.Yes
//!     })
//! }
//! MaterialTheme(colorScheme = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()) { … }
//! ```
//!
//! The night mode is the UI thread's (every host of it, every window of the app's); set on another thread it is that
//! thread's alone.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// (stage 20, KompozR's own; Compose has none) The app's night mode (AppCompat's `MODE_NIGHT_*`): following the
/// system's theme, or light or dark whatever it is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum NightMode {
    /// The system's theme (AppCompat's `MODE_NIGHT_FOLLOW_SYSTEM`).
    #[default]
    FollowSystem,
    /// Light, the night mode off (AppCompat's `MODE_NIGHT_NO`).
    No,
    /// Dark, the night mode on (AppCompat's `MODE_NIGHT_YES`).
    Yes,
}

impl NightMode {
    /// Whether the app is dark in this night mode, the system's theme dark or not (`system_dark`).
    ///
    /// Kotlin: `isDark(systemDark)`
    pub fn is_dark(self, system_dark: bool) -> bool {
        match self {
            NightMode::FollowSystem => system_dark,
            NightMode::No => false,
            NightMode::Yes => true,
        }
    }
}

/// What hears the night mode set: a host's (its platform told).
pub(crate) type NightModeListener = Rc<dyn Fn(NightMode)>;

kompoz_runtime::tls::thread_local! {
    /// The night mode of this (UI) thread, and whether the app set it.
    static MODE: Cell<(NightMode, bool)> = const { Cell::new((NightMode::FollowSystem, false)) };
    /// The hosts' listeners (each kept by its host).
    static LISTENERS: RefCell<Vec<Weak<dyn Fn(NightMode)>>> = const { RefCell::new(Vec::new()) };
}

/// (stage 20, KompozR's own; Compose has none) Sets the app's night mode (AppCompat's
/// `AppCompatDelegate.setDefaultNightMode`): every host of this (UI) thread composes again with it
/// (`is_system_in_dark_theme`, `LocalConfiguration`'s `uiMode`), and each one's platform draws its own UI (context
/// menus, frames, system bars, …) light or dark with it. Each call is told to the platforms, the same mode again
/// too (Android 12 and later keep the app's last one across launches: [`NightMode::FollowSystem`] gives it back to
/// the system).
///
/// Kotlin: `setDefaultNightMode(mode)`
pub fn set_default_night_mode(mode: NightMode) {
    MODE.with(|m| m.set((mode, true)));
    let listeners: Vec<NightModeListener> = LISTENERS.with(|l| {
        let mut l = l.borrow_mut();
        l.retain(|w| w.strong_count() > 0);
        l.iter().filter_map(Weak::upgrade).collect()
    });
    for listener in listeners {
        listener(mode);
    }
}

/// (stage 20, KompozR's own; Compose has none) The app's night mode as last set on this thread
/// ([`NightMode::FollowSystem`] until set; AppCompat's `AppCompatDelegate.getDefaultNightMode`).
///
/// Kotlin: `getDefaultNightMode()`
pub fn default_night_mode() -> NightMode {
    MODE.with(|m| m.get().0)
}

/// The night mode, if the app set it on this thread (what a platform attached later is told).
pub(crate) fn night_mode_set() -> Option<NightMode> {
    MODE.with(|m| {
        let (mode, set) = m.get();
        set.then_some(mode)
    })
}

/// `listener` hears each night mode set on this thread from now on, while it is kept.
pub(crate) fn add_night_mode_listener(listener: &NightModeListener) {
    LISTENERS.with(|l| l.borrow_mut().push(Rc::downgrade(listener)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dark as the mode says, or as the system is; the mode as set, told to each listener kept (each call).
    #[test]
    fn the_night_mode_is_set_and_told() {
        assert_eq!(default_night_mode(), NightMode::FollowSystem);
        assert_eq!(night_mode_set(), None);
        assert!(NightMode::FollowSystem.is_dark(true) && !NightMode::FollowSystem.is_dark(false));
        assert!(NightMode::Yes.is_dark(false) && !NightMode::No.is_dark(true));
        let heard = Rc::new(RefCell::new(Vec::new()));
        let kept: NightModeListener = {
            let heard = heard.clone();
            Rc::new(move |mode| heard.borrow_mut().push(mode))
        };
        add_night_mode_listener(&kept);
        {
            let dropped: NightModeListener = Rc::new(|_| panic!("dropped"));
            add_night_mode_listener(&dropped);
        }
        set_default_night_mode(NightMode::Yes);
        set_default_night_mode(NightMode::Yes);
        set_default_night_mode(NightMode::FollowSystem);
        assert_eq!(*heard.borrow(), [NightMode::Yes, NightMode::Yes, NightMode::FollowSystem]);
        assert_eq!(default_night_mode(), NightMode::FollowSystem);
        assert_eq!(night_mode_set(), Some(NightMode::FollowSystem));
        assert_eq!(LISTENERS.with(|l| l.borrow().len()), 1);
    }
}
