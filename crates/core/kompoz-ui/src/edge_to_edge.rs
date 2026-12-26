//! Edge to edge, as androidx.activity's EdgeToEdge.kt: the activity's window drawn behind the system bars, each
//! bar's scrim and the look of its icons ([`SystemBarStyle`]: from the night mode, or the app's own theme through
//! its `detect_dark_mode`) set by [`enable_edge_to_edge`](EnableEdgeToEdge::enable_edge_to_edge) and worked out
//! again as the configuration changes. KompozR's activity is edge to edge from the start with the default styles
//! (androidx's `enableEdgeToEdge()`); an app whose theme isn't the system's — a dark switch of its own — calls it
//! with styles that follow its theme, as Compose's apps do:
//!
//! ```text
//! val activity = LocalActivity.current
//! DisposableEffect(activity, darkTheme) {
//!     activity?.enableEdgeToEdge(
//!         statusBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT) { darkTheme },
//!         navigationBarStyle = SystemBarStyle.auto(DefaultLightScrim, DefaultDarkScrim) { darkTheme },
//!     )
//!     onDispose {}
//! }
//! ```
//!
//! The system bars are Android's: the platform's [`enable_edge_to_edge`](crate::platform::PlatformCallbacks::enable_edge_to_edge)
//! sets them there, the desktops and the web have none (the call changes nothing there).

use crate::configuration::{Configuration, Resources};
use kompoz_lifecycle::ComponentActivity;
use std::fmt;
use std::rc::Rc;

/// The scrim the platform puts behind a light navigation bar of three buttons (androidx.activity's
/// `DefaultLightScrim`, Android's DecorView's: white at 90 %), ARGB.
pub const DefaultLightScrim: i32 = 0xe6ff_ffff_u32 as i32;

/// The scrim behind a dark one (androidx.activity's `DefaultDarkScrim`, Android's
/// `system_bar_background_semi_transparent`: #1b1b1b at 50 %), ARGB.
pub const DefaultDarkScrim: i32 = 0x801b_1b1b_u32 as i32;

/// Android's `Color.TRANSPARENT`, ARGB.
const TRANSPARENT: i32 = 0;

// UiModeManager's night modes (what a style is made for).
const MODE_NIGHT_AUTO: i32 = 0;
const MODE_NIGHT_NO: i32 = 1;
const MODE_NIGHT_YES: i32 = 2;

/// How a system bar looks edge to edge (androidx.activity's `SystemBarStyle`): its scrims (ARGB, Android's
/// `@ColorInt`) for a light and a dark look, which of them it takes, and whether its icons are dark (over a light
/// look) or light.
#[derive(Clone)]
pub struct SystemBarStyle {
    light_scrim: i32,
    dark_scrim: i32,
    night_mode: i32,
    detect_dark_mode: Rc<dyn Fn(&Resources) -> bool>,
}

impl SystemBarStyle {
    /// A bar that looks light or dark as `detect_dark_mode` says (by default the night mode: the configuration's
    /// `UI_MODE_NIGHT_YES`), transparent — the system keeps a scrim of its own behind a navigation bar of three
    /// buttons for its contrast — with `light_scrim` or `dark_scrim` where the system has no contrast of its own to
    /// keep (androidx.activity's `SystemBarStyle.auto`).
    ///
    /// Kotlin: `auto(lightScrim: Int, darkScrim: Int)`
    pub fn auto(light_scrim: i32, dark_scrim: i32) -> SystemBarStyle {
        SystemBarStyle::auto_with(light_scrim, dark_scrim, |resources: &Resources| {
            resources.configuration().ui_mode() & Configuration::UI_MODE_NIGHT_MASK == Configuration::UI_MODE_NIGHT_YES
        })
    }

    /// [`auto`](Self::auto) dark where `detect_dark_mode` says (the app's theme: `{ darkTheme }`).
    ///
    /// Kotlin: `auto(lightScrim: Int, darkScrim: Int, detectDarkMode: (Resources) -> Boolean)`
    pub fn auto_with(
        light_scrim: i32,
        dark_scrim: i32,
        detect_dark_mode: impl Fn(&Resources) -> bool + 'static,
    ) -> SystemBarStyle {
        SystemBarStyle {
            light_scrim,
            dark_scrim,
            night_mode: MODE_NIGHT_AUTO,
            detect_dark_mode: Rc::new(detect_dark_mode),
        }
    }

    /// A dark bar, light icons over `scrim` (androidx.activity's `SystemBarStyle.dark`).
    ///
    /// Kotlin: `dark(scrim: Int)`
    pub fn dark(scrim: i32) -> SystemBarStyle {
        SystemBarStyle {
            light_scrim: scrim,
            dark_scrim: scrim,
            night_mode: MODE_NIGHT_YES,
            detect_dark_mode: Rc::new(|_| true),
        }
    }

    /// A light bar, dark icons over `scrim` (`dark_scrim` where the system can't make the icons dark: before
    /// Android 8, not KompozR's) (androidx.activity's `SystemBarStyle.light`).
    ///
    /// Kotlin: `light(scrim: Int, darkScrim: Int)`
    pub fn light(scrim: i32, dark_scrim: i32) -> SystemBarStyle {
        SystemBarStyle {
            light_scrim: scrim,
            dark_scrim,
            night_mode: MODE_NIGHT_NO,
            detect_dark_mode: Rc::new(|_| false),
        }
    }

    /// Whether it looks dark for these resources (androidx's `detectDarkMode`).
    fn is_dark(&self, resources: &Resources) -> bool {
        (self.detect_dark_mode)(resources)
    }

    /// The scrim drawn behind it (androidx's `getScrimWithEnforcedContrast`): none for an automatic one (the
    /// system's contrast), else the light or the dark one.
    fn scrim_with_enforced_contrast(&self, is_dark: bool) -> i32 {
        if self.night_mode == MODE_NIGHT_AUTO {
            TRANSPARENT
        } else if is_dark {
            self.dark_scrim
        } else {
            self.light_scrim
        }
    }
}

impl fmt::Debug for SystemBarStyle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SystemBarStyle")
            .field("light_scrim", &format_args!("{:#010x}", self.light_scrim))
            .field("dark_scrim", &format_args!("{:#010x}", self.dark_scrim))
            .field("night_mode", &self.night_mode)
            .finish_non_exhaustive()
    }
}

/// What the platform sets the window's system bars to (androidx.activity's EdgeToEdge on Android 10 and later,
/// worked out from the two styles for the resources now): the window laid out behind the bars, each bar's scrim
/// (ARGB; transparent for an automatic style), whether the system keeps its own contrast behind the navigation bar
/// (an automatic style's), and whether each bar's icons are dark (over a light bar).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct EdgeToEdgeStyle {
    pub status_bar_scrim: i32,
    pub navigation_bar_scrim: i32,
    pub navigation_bar_contrast_enforced: bool,
    pub light_status_bars: bool,
    pub light_navigation_bars: bool,
}

impl EdgeToEdgeStyle {
    /// The styles' look for `resources` (androidx's `EdgeToEdgeApi29.setUp` and later, the bars' darkness detected
    /// for these resources).
    pub fn of(status_bar_style: &SystemBarStyle, navigation_bar_style: &SystemBarStyle, resources: &Resources) -> Self {
        let status_bar_is_dark = status_bar_style.is_dark(resources);
        let navigation_bar_is_dark = navigation_bar_style.is_dark(resources);
        EdgeToEdgeStyle {
            status_bar_scrim: status_bar_style.scrim_with_enforced_contrast(status_bar_is_dark),
            navigation_bar_scrim: navigation_bar_style.scrim_with_enforced_contrast(navigation_bar_is_dark),
            navigation_bar_contrast_enforced: navigation_bar_style.night_mode == MODE_NIGHT_AUTO,
            light_status_bars: !status_bar_is_dark,
            light_navigation_bars: !navigation_bar_is_dark,
        }
    }
}

/// Edge to edge for an activity (androidx.activity's `ComponentActivity.enableEdgeToEdge` extension).
pub trait EnableEdgeToEdge {
    /// The activity's window drawn behind the system bars, each bar looking as its style says for the resources now
    /// and again as the configuration changes (the night mode, or what the style's `detect_dark_mode` reads). The
    /// host's activity's window on Android; nothing for an activity of no window, or where there are no system bars.
    /// Kotlin's arguments left out are `SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT)` and
    /// `SystemBarStyle.auto(DefaultLightScrim, DefaultDarkScrim)`, what KompozR's activity starts with.
    ///
    /// Kotlin: `enableEdgeToEdge(statusBarStyle: SystemBarStyle = SystemBarStyle.auto(Color.TRANSPARENT, Color.TRANSPARENT), navigationBarStyle: SystemBarStyle = SystemBarStyle.auto(DefaultLightScrim, DefaultDarkScrim))`
    fn enable_edge_to_edge(&self, status_bar_style: SystemBarStyle, navigation_bar_style: SystemBarStyle);
}

impl<T: ComponentActivity + ?Sized> EnableEdgeToEdge for T {
    fn enable_edge_to_edge(&self, status_bar_style: SystemBarStyle, navigation_bar_style: SystemBarStyle) {
        let Some(window) = self.component_activity_impl().window() else { return };
        if let Some(host) = window.as_any().and_then(|w| w.downcast_ref::<crate::activity_window::HostWindow>()) {
            host.enable_edge_to_edge(status_bar_style, navigation_bar_style);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::configuration::{ConfigurationValues, Context, DisplayMetrics};

    fn resources(night: bool) -> Resources {
        let mut values = ConfigurationValues::defaults();
        values.ui_mode = Configuration::UI_MODE_TYPE_NORMAL
            | if night { Configuration::UI_MODE_NIGHT_YES } else { Configuration::UI_MODE_NIGHT_NO };
        Context::new(Configuration::of_values(values), DisplayMetrics::default()).resources()
    }

    #[test]
    fn the_default_styles_follow_the_night_mode() {
        let status = SystemBarStyle::auto(TRANSPARENT, TRANSPARENT);
        let navigation = SystemBarStyle::auto(DefaultLightScrim, DefaultDarkScrim);
        let day = EdgeToEdgeStyle::of(&status, &navigation, &resources(false));
        assert_eq!(
            day,
            EdgeToEdgeStyle {
                status_bar_scrim: 0,
                navigation_bar_scrim: 0,
                navigation_bar_contrast_enforced: true,
                light_status_bars: true,
                light_navigation_bars: true,
            }
        );
        let night = EdgeToEdgeStyle::of(&status, &navigation, &resources(true));
        assert!(!night.light_status_bars && !night.light_navigation_bars && night.navigation_bar_contrast_enforced);
    }

    #[test]
    fn the_apps_theme_and_fixed_styles() {
        // The app's dark theme on a light system: light icons over dark bars.
        let dark_theme = SystemBarStyle::auto_with(TRANSPARENT, TRANSPARENT, |_| true);
        let navigation = SystemBarStyle::auto_with(DefaultLightScrim, DefaultDarkScrim, |_| true);
        let style = EdgeToEdgeStyle::of(&dark_theme, &navigation, &resources(false));
        assert!(!style.light_status_bars && !style.light_navigation_bars);
        assert_eq!((style.status_bar_scrim, style.navigation_bar_scrim), (0, 0));
        // Fixed ones: their scrims drawn, the system's contrast off.
        let light = SystemBarStyle::light(0x11223344, 0x55667788);
        let dark = SystemBarStyle::dark(0x7f000000);
        let style = EdgeToEdgeStyle::of(&light, &dark, &resources(true));
        assert_eq!(
            style,
            EdgeToEdgeStyle {
                status_bar_scrim: 0x11223344,
                navigation_bar_scrim: 0x7f000000,
                navigation_bar_contrast_enforced: false,
                light_status_bars: true,
                light_navigation_bars: false,
            }
        );
        assert_eq!(DefaultLightScrim as u32, 0xe6ffffff);
        assert_eq!(DefaultDarkScrim as u32, 0x801b1b1b);
    }
}
