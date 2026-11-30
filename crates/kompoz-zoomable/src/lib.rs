//! Zooming and panning content (photos, maps, documents), as saket's telephoto (its zoomable module) gives it to
//! Compose — Compose's own `Modifier.transformable` only reports the fingers; the C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! val zoomableState = rememberZoomableState(zoomSpec = ZoomSpec(maxZoomFactor = 4f))
//! Image(painter, contentDescription = null, contentScale = ContentScale.Inside,
//!       modifier = Modifier.fillMaxSize().zoomable(zoomableState))
//! zoomableState.setContentLocation(ZoomableContentLocation.scaledInsideAndCenterAligned(painter.intrinsicSize))
//! ```
//!
//! It keeps the content within its bounds, zooms within limits (rubber banding past them), and has the gestures a
//! photo viewer has: pinch to zoom (and pan with two fingers), pan with one once zoomed in (else the drag is left to
//! what is around it: a pager), fling, double-tap to zoom in and out ([`DoubleClickToZoomListener`]), double-tap and
//! drag up or down to zoom with one finger (quick zoom), haptic feedback at the limits; `on_click` and
//! `on_long_click` in place of `clickable` (which zoomable's gestures leave no room for); the keyboard (Ctrl and
//! =/+/-, the arrows) and the mouse (Alt and the wheel; a touchpad's pinch, Ctrl and the wheel) while focused; the
//! zoom and pan saved with `remember_saveable`'s state.
//!
//! The content is drawn scaled and moved ([`ZoomableState::content_transformation`]), unless
//! `auto_apply_transformations` is turned off for content that does it itself. Sizes and offsets are px, as
//! telephoto's. Its experimental coordinate system (coordinateSystem, SpatialOffset, ZoomFocalPoint) is not part of
//! it.

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

mod gestures;
mod spec;
mod state;

pub use gestures::ZoomableModifiers;
pub use spec::{
    DoubleClickToZoomListener, DynamicZoomSpec, DynamicZoomSpecInputs, EnabledZoomGestures, HardwareShortcutDetector,
    HardwareShortcutsSpec, OverzoomEffect, PanDirection, ShortcutEvent, ZoomDirection, ZoomLimit, ZoomSpec,
    ZoomableContentLocation, ZoomableContentTransformation,
};
pub use state::{ZoomableState, remember_zoomable_state, remember_zoomable_state_dynamic};

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        DoubleClickToZoomListener, DynamicZoomSpec, DynamicZoomSpecInputs, EnabledZoomGestures,
        HardwareShortcutDetector, HardwareShortcutsSpec, OverzoomEffect, ZoomLimit, ZoomSpec, ZoomableContentLocation,
        ZoomableContentTransformation, ZoomableModifiers, ZoomableState, remember_zoomable_state,
        remember_zoomable_state_dynamic,
    };
}
