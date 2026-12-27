//! KompozR's Material 3 navigation suite, as Jetpack Compose's
//! `androidx.compose.material3.adaptive.navigationsuite` (material3-adaptive-navigation-suite 1.6.0-alpha01): a
//! scaffold whose navigation is a bar, a rail or a drawer to suit the window.
//!
//! - [`NavigationSuiteScaffold`]: the screen and its navigation component of a [`NavigationSuiteType`] (by default
//!   the one the window suits, [`NavigationSuiteScaffoldDefaults::navigation_suite_type`]) holding
//!   [`NavigationSuiteItem`]s, an optional primary action, hidden and shown by a [`NavigationSuiteScaffoldState`]
//!   ([`remember_navigation_suite_scaffold_state`]);
//! - its parts: [`NavigationSuiteScaffoldLayout`], [`NavigationSuite`], [`NavigationSuiteItem`];
//! - the older API of items given to a [`NavigationSuiteScope`] by a layout type ([`NavigationSuiteScaffoldWithLayoutType`],
//!   [`NavigationSuiteScaffoldLayoutWithLayoutType`], [`NavigationSuiteWithLayoutType`],
//!   [`NavigationSuiteScaffoldDefaults::calculate_from_adaptive_info`]);
//! - colors ([`NavigationSuiteDefaults`], [`NavigationSuiteColors`], [`NavigationSuiteItemColors`]) (1.6 removed
//!   the experimental override API).
//!
//! Some of these APIs are experimental in Jetpack Compose (`@ExperimentalMaterial3AdaptiveNavigationSuiteApi`); in
//! KompozR they need no opt-in: KompozR has no opt-in markers, and the Kotlin syntax accepts and ignores a ported
//! `@OptIn(…)`.

#![allow(non_upper_case_globals, non_snake_case)]

mod navigation_suite_scaffold;
mod window_size_class_helper;

#[doc(hidden)]
pub use navigation_suite_scaffold::{LocalNavigationSuiteFormTransition, NavigationSuiteFormTransition};
pub use navigation_suite_scaffold::{
    NavigationSuite, NavigationSuiteColors, NavigationSuiteDefaults, NavigationSuiteItem, NavigationSuiteItemColors,
    NavigationSuiteScaffold, NavigationSuiteScaffoldDefaults, NavigationSuiteScaffoldLayout,
    NavigationSuiteScaffoldLayoutWithLayoutType, NavigationSuiteScaffoldState, NavigationSuiteScaffoldValue,
    NavigationSuiteScaffoldWithLayoutType, NavigationSuiteScope, NavigationSuiteType, NavigationSuiteWithLayoutType,
    remember_navigation_suite_scaffold_state,
};

/// What an app using the navigation suite imports (Compose's `androidx.compose.material3.adaptive.navigationsuite`).
pub mod prelude {
    pub use crate::{
        NavigationSuite, NavigationSuiteColors, NavigationSuiteDefaults, NavigationSuiteItem,
        NavigationSuiteItemColors, NavigationSuiteScaffold, NavigationSuiteScaffoldDefaults,
        NavigationSuiteScaffoldLayout, NavigationSuiteScaffoldLayoutWithLayoutType, NavigationSuiteScaffoldState,
        NavigationSuiteScaffoldValue, NavigationSuiteScaffoldWithLayoutType, NavigationSuiteScope, NavigationSuiteType,
        NavigationSuiteWithLayoutType, remember_navigation_suite_scaffold_state,
    };
}
