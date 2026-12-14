//! KompozR's own motion components — not Compose's, KompozR's additions beside its Material 3 (Kotlin's package
//! `dev.kompozr.motion`):
//!
//! ```text
//! StripedLinearProgressIndicator(progress = { 0.6f })
//! SegmentedLinearProgressIndicator(modifier = Modifier.width(200.dp), segments = 4)
//! GradientCircularProgressIndicator(progress = { done })
//! DotsProgressIndicator(modifier = Modifier.padding(8.dp))
//!
//! Slider(state, thumb = { SunThumb(source, rayMotion = SunRayMotion.Rotate) },
//!     track = { SliderDefaults.MarkedTrack(it, SliderMarks.evenly(4)) })
//! ```
//!
//! - [`indicators`]: animated progress indicators — a striped bar, a segmented one, a pulsing one, a ring drawn with
//!   a sweep gradient and a row of dots; each determinate (a progress read as it draws) and indeterminate (its
//!   `Indeterminate…` form, Kotlin's overload without `progress`), in the theme's colors by default.
//! - [`thumbs`]: animated slider thumbs for a slider's `thumb` slot — a sun with rays that turn and pulse, a dot with
//!   a rippling halo, a turning Material shape that morphs while held —, each reacting to its interaction source.
//! - [`marks`]: marks on a slider's track without steps, `SliderDefaults.MarkedTrack` (Compose's
//!   `SliderDefaults.Track` itself unchanged).
//!
//! Their animations are infinite transitions': where the system's animations are off (a
//! [`MotionDurationScale`](kompoz_ui::MotionDurationScale) of 0, Android's animator duration scale 0) each stands
//! still in its resting pose.

#![allow(non_snake_case)]

pub mod indicators;
// (Kotlin's toString() of its enums: `cargo xtask kotlin-index` writes it)
mod kotlin_names;
pub mod marks;
pub mod thumbs;

pub use indicators::{
    DotsProgressIndicator, GradientCircularProgressIndicator, IndeterminateDotsProgressIndicator,
    IndeterminateGradientCircularProgressIndicator, IndeterminatePulsingLinearProgressIndicator,
    IndeterminateSegmentedLinearProgressIndicator, IndeterminateStripedLinearProgressIndicator,
    MotionIndicatorDefaults, PulsingLinearProgressIndicator, SegmentedLinearProgressIndicator,
    StripedLinearProgressIndicator,
};
pub use marks::{SliderDefaultsMarks, SliderMarks};
pub use thumbs::{HaloThumb, MorphThumb, MotionThumbDefaults, SunRayMotion, SunThumb};

/// What `use kompoz::prelude::*` brings of this crate (Kotlin's `dev.kompozr.motion.*`).
pub mod prelude {
    pub use crate::{
        DotsProgressIndicator, GradientCircularProgressIndicator, HaloThumb, IndeterminateDotsProgressIndicator,
        IndeterminateGradientCircularProgressIndicator, IndeterminatePulsingLinearProgressIndicator,
        IndeterminateSegmentedLinearProgressIndicator, IndeterminateStripedLinearProgressIndicator, MorphThumb,
        MotionIndicatorDefaults, MotionThumbDefaults, PulsingLinearProgressIndicator, SegmentedLinearProgressIndicator,
        SliderDefaultsMarks, SliderMarks, StripedLinearProgressIndicator, SunRayMotion, SunThumb,
    };
}
