//! A breadcrumb bar: the path to where the user is (Home › Documents › Design), each crumb a link back up, as
//! compose-fluent-ui gives it (the one Compose library that has one; Material has none) — drawn here in Material's
//! look; the C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! BreadcrumbBar {
//!     items(path.size) { index ->
//!         if (isOverflow) OverflowBreadcrumbBarItem(onClick = { open(index) }) { Text(path[index]) }
//!         else BreadcrumbBarItem(onClick = { open(index) }, chevronVisible = index < path.lastIndex) { Text(path[index]) }
//!     }
//! }
//! ```
//!
//! It keeps the crumbs at one side and folds those that don't fit into a "…" tag, which opens them in a menu. Its look
//! is Material's: the theme's text colors for its states, its body (large: headline) text, Material's chevron and
//! more icons, Material's menu for the folded crumbs.

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

mod breadcrumb;

pub use breadcrumb::*;

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        BreadcrumbBar, BreadcrumbBarDefaults, BreadcrumbBarItem, FlyoutContainerScope, LargeBreadcrumbBarItem,
        OverflowActionScope, OverflowBreadcrumbBarItem, OverflowPosition, OverflowRowItemScope, OverflowRowScope,
        PentaVisualScheme, VisualState, VisualStateScheme, collect_visual_state,
    };
}
