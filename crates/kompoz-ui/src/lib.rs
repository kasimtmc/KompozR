//! KompozR's UI core, as Jetpack Compose's `androidx.compose.ui`: layout nodes measured and placed through the
//! coordinators of their modifiers' nodes (`Modifier.Node` chains, diffed as Compose's), incremental measure and
//! layout with real intrinsics and alignment lines, drawing through a [`GraphicsContext`](graphics_context), the
//! semantics tree, and the host that drives a composition frame by frame.
//!
//! Lengths are pixels (whole ones for layout); what an app writes in dp becomes pixels through `LocalDensity`.
//! Single-threaded: the tree is `Rc` and lives on the UI thread; other threads write states (snapshots) or post to
//! the host.

#![allow(non_upper_case_globals, non_snake_case)]

pub mod alignment;
pub mod autofill;
pub mod back;
pub mod clipboard;
// (stage 15 closing) Android's Configuration and Context, LocalConfiguration and LocalContext, on every platform.
pub mod configuration;
pub mod display_list;
pub mod draganddrop;
pub mod draw;
// (stage 16) What a file dialog is asked and gives back: FileKit's types, the platform's contract (kompoz-filekit).
pub mod file_dialog;
pub mod focus;
pub mod graphics_context;
pub mod host;
pub mod idle;
pub mod infinite_animation_policy;
pub mod input;
pub mod layout;
pub mod media_query;
pub mod modifier;
pub mod motion_duration_scale;
pub(crate) mod navigationevent;
pub mod node;
pub mod platform;
pub mod platform_text_input;
pub mod platform_text_layout;
pub mod semantics;
pub mod spatial;
pub mod state;
pub mod strings;
pub mod text;
pub mod text_input;
// (WP4a: tooling preview)
pub mod tooling;
pub mod unit;
pub mod util;
pub mod window;

pub use alignment::{
    AbsoluteAlignment, Alignment, BiasAbsoluteAlignment, BiasAlignment, HorizontalAlignment, VerticalAlignment,
};
pub use display_list::{DisplayFrame, DisplayList};
pub use host::{HostHandle, KompozHost};
pub use idle::{IdleScope, IdleWorkQueue, LocalIdleWorkQueue};
pub use infinite_animation_policy::InfiniteAnimationPolicy;
pub use layout::{
    AlignmentLine, ApproachIntrinsicMeasureScope, ApproachLayoutModifierNode, ApproachMeasureScope, FirstBaseline,
    IntrinsicMeasurable, IntrinsicMeasureScope, LastBaseline, Layout, LayoutCoordinates, LookaheadScope, Measurable,
    MeasurePolicy, MeasureResult, MeasureScope, MultiMeasureLayout, Placeable, PlacementScope, PrecomposedSlotHandle,
    SubcomposeLayout, SubcomposeLayoutState, SubcomposeMeasureScope, SubcomposeSlotReusePolicy, measure_policy,
};
pub use modifier::{
    Modifier, ModifierNode, ModifierNodeBase, ModifierNodeElement, ModifierNodeImpl, NodeCx, NodeHandle, NodeKind,
};
pub use motion_duration_scale::MotionDurationScale;
pub use node::LayoutNode;
pub use unit::Constraints;
