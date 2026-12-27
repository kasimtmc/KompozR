//! A navigation that changes form with the window (stage 19, WP-N2; KompozR's own): the type of a
//! `NavigationSuiteScaffold`'s navigation component as Compose picks it — a bar on a compact window, a rail on a
//! wider one — with the size classes' hysteresis, an expanded rail where the window is expanded, and a rail only where
//! the content fits beside it, so nothing wraps as a rail comes in; under a [`SmoothScaling`](crate::SmoothScaling)
//! the change of form glides and the window's least size is the narrowest form's.

use crate::hysteresis::current_smooth_window_size_class;
use crate::scaling::{LocalSmoothScaling, window_size_dp};
use kompoz_graphics::Dp;
use kompoz_material3_adaptive::{Posture, WindowSizeClass};
use kompoz_material3_adaptive_navigation_suite::NavigationSuiteType;
use kompoz_runtime::{derived_state_of, kompozable, remember_keyed};
use std::cell::Cell;
use std::rc::Rc;

/// Whether a type is one of the bars.
trait IsBar {
    fn is_bar(&self) -> bool;
}

impl IsBar for NavigationSuiteType {
    fn is_bar(&self) -> bool {
        *self == NavigationSuiteType::ShortNavigationBarCompact
            || *self == NavigationSuiteType::ShortNavigationBarMedium
            || *self == NavigationSuiteType::NavigationBar
    }
}

/// A short navigation bar's height (Material 3's `ShortNavigationBar`, the navigation suite's bars): the room the
/// narrowest form takes along the window's bottom.
pub(crate) const BarHeight: Dp = Dp(64.0);
/// A collapsed wide rail's width (Material 3's `WideNavigationRail`, collapsed).
pub(crate) const RailWidth: Dp = Dp(96.0);
/// An expanded wide rail's least width (its items' labels may make it wider: up to 360 dp).
pub(crate) const ExpandedRailWidth: Dp = Dp(220.0);

/// The type of a navigation suite's component for the window, as a smoothly scaling UI wants it (KompozR's own; pass
/// it as `NavigationSuiteScaffold`'s `navigationSuiteType`): Compose's choice
/// (`NavigationSuiteScaffoldDefaults.navigationSuiteType`) — a short bar on a compact width, a short bar with its
/// labels beside the icons where the height is compact or the device is half-folded (`window_posture`: the default, as on the desktop: none),
/// a collapsed wide rail otherwise — with three changes:
/// - the size classes change with the [`SmoothScaling`](crate::SmoothScaling)'s hysteresis (no flapping at 600 dp);
/// - an expanded width (840 dp and over) gets the expanded wide rail (the permanent drawer's place in Material 3);
/// - a rail is shown only where the content fits beside it ([`SmoothScalingInfo::content_width`]
///   (crate::SmoothScalingInfo::content_width), its labels whole): a narrower window keeps the bar (an expanded rail
///   that doesn't fit is collapsed first), coming back the hysteresis' margin over that width.
///
/// It tells the `SmoothScaling` its narrowest form (a bar 64 dp tall): the window's least size is worked out for the
/// bar, wherever the component is now. Under a `SmoothScaling` a `NavigationSuiteScaffold` animates the change of form.
///
/// It takes the window's posture, not Compose's `WindowAdaptiveInfo`: that one reads the window's size where it is
/// asked, and what asks would be composed again at each pixel of a drag; this one reads it in a derived state.
///
/// Kotlin: `smoothNavigationSuiteType(windowPosture: Posture = Posture()): NavigationSuiteType`
#[kompozable]
pub fn smooth_navigation_suite_type(#[default(Posture::default())] window_posture: Posture) -> NavigationSuiteType {
    let info = LocalSmoothScaling.current();
    if let Some(info) = &info {
        info.set_narrowest_navigation(Dp(0.0), BarHeight);
    }
    let class = current_smooth_window_size_class();
    let tabletop = window_posture.is_tabletop;
    let base = if !class.is_width_at_least_breakpoint(WindowSizeClass::WIDTH_DP_MEDIUM_LOWER_BOUND) {
        NavigationSuiteType::ShortNavigationBarCompact
    } else if tabletop || !class.is_height_at_least_breakpoint(WindowSizeClass::HEIGHT_DP_MEDIUM_LOWER_BOUND) {
        NavigationSuiteType::ShortNavigationBarMedium
    } else if class.is_width_at_least_breakpoint(WindowSizeClass::WIDTH_DP_EXPANDED_LOWER_BOUND) {
        NavigationSuiteType::WideNavigationRailExpanded
    } else {
        NavigationSuiteType::WideNavigationRailCollapsed
    };
    // A rail where the content fits beside it: a derived state (what reads it is composed again as the type changes,
    // not at every pixel of a drag).
    let hysteresis = info.as_ref().map_or(24.0, |i| i.policy().hysteresis.0);
    let size = window_size_dp();
    let last = remember_keyed((), || Rc::new(Cell::new(None::<NavigationSuiteType>)));
    let chosen = remember_keyed((base, hysteresis.to_bits(), info.clone(), size.clone()), move || {
        let (info, last) = (info.clone(), last.clone());
        derived_state_of(move || {
            if base.is_bar() {
                last.set(Some(base));
                return base;
            }
            let content = info.as_ref().and_then(|i| i.content_width());
            let width = size.width();
            let fits = |t: NavigationSuiteType, rail: Dp| {
                let margin = if last.get() == Some(t) { hysteresis } else { 0.0 };
                content.is_none_or(|c| width >= c + rail.0 - margin)
            };
            let t = if base == NavigationSuiteType::WideNavigationRailExpanded
                && fits(NavigationSuiteType::WideNavigationRailExpanded, ExpandedRailWidth)
            {
                NavigationSuiteType::WideNavigationRailExpanded
            } else if fits(NavigationSuiteType::WideNavigationRailCollapsed, RailWidth) {
                NavigationSuiteType::WideNavigationRailCollapsed
            } else {
                NavigationSuiteType::ShortNavigationBarMedium
            };
            last.set(Some(t));
            t
        })
    });
    chosen.get()
}
