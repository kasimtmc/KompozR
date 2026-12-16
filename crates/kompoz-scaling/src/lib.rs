//! Smooth scaling (stage 19; KompozR's own — Compose has none): one API on every platform for a UI that follows its
//! window as it is resized, built on Compose's own pieces (size classes, lookahead, intrinsic sizes, `LocalDensity`
//! and the font scale), Compose's own API left as it is.
//!
//! ```text
//! SmoothScaling(policy = SmoothScalingDefaults.standard()) {
//!     Text("Title", fontSize = fluid(18.sp, 28.sp))
//!     Spacer(Modifier.height(fluid(8.dp, 24.dp)))
//!     AdaptiveRow(overflow = Overflow.Menu) {
//!         Button(onClick = {}, Modifier.overflowPriority(1)) { Text("Save") }
//!         Button(onClick = {}) { Text("Share") }
//!     }
//! }
//! ```
//!
//! - Fluid values ([`fluid`], [`fluid_sp`]): a size, a spacing or a text size between its least and its most,
//!   following the window's width as CSS's `clamp()` does, within KompozR's standard floors (text never under 12 sp;
//!   the system's font scale applied after, so the user's text size always wins).
//! - Reflows that don't jump: [`current_smooth_window_size_class`] goes back down a size class only once the window
//!   is a margin under its breakpoint (no flapping on it); [`smooth_reflow`](ReflowModifiers::smooth_reflow) and
//!   [`AdaptiveRow`]'s items glide to the places a reflow gives them, and follow a drag of the window at once.
//! - Nothing disappears: [`SmoothScaling`] makes what its content needs the window's least size where the platform
//!   has one, and lets its content scroll where the window is still smaller; [`AdaptiveRow`] wraps, scrolls, folds
//!   into a menu or hides by priority, as its developer chooses ([`Overflow`]).
//! - Readable and usable at any width: [`readable_width`](TargetModifiers::readable_width) (75 characters a line),
//!   [`minimum_target_size`](TargetModifiers::minimum_target_size) (48 dp for a finger, 24 dp for a mouse, following
//!   the pointer).
//! - Profiles ([`SmoothScalingDefaults`]): standard, phone, desktop and dense, each value of them the app's to change
//!   ([`SmoothScalingPolicy`]).

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

mod adaptive_row;
mod fluid_values;
mod hysteresis;
// (Kotlin's toString() of its enums: `cargo xtask kotlin-index` writes it)
mod kotlin_names;
mod navigation;
mod policy;
mod reflow;
mod scaling;
mod targets;

pub use adaptive_row::{AdaptiveRow, Overflow, items_to_hide, wrap_lines};
pub use fluid_values::{fluid, fluid_dp_at, fluid_fraction, fluid_sp, fluid_sp_at, fluid_value};
pub use hysteresis::{BreakpointHysteresis, current_smooth_window_size_class, remember_breakpoint_index};
pub use navigation::smooth_navigation_suite_type;
pub use policy::{SmoothScalingDefaults, SmoothScalingPolicy, TargetInput, WindowMinSize};
pub use reflow::{ReflowModifiers, is_reflow_jump};
pub use scaling::{LocalSmoothScaling, SmoothScaling, SmoothScalingInfo};
pub use targets::{OverflowPriority, TargetModifiers};

/// What an app of smooth scaling uses.
pub mod prelude {
    pub use crate::{
        AdaptiveRow, LocalSmoothScaling, Overflow, ReflowModifiers, SmoothScaling, SmoothScalingDefaults,
        SmoothScalingPolicy, TargetInput, TargetModifiers, WindowMinSize, current_smooth_window_size_class, fluid,
        fluid_sp, remember_breakpoint_index, smooth_navigation_suite_type,
    };
}
