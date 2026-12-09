//! Charts with the API of Vico (patrykandpatrick/vico 3.4, its Compose Multiplatform module): lines, columns and
//! candlesticks, alone or together, between axes; and pies.
//!
//! ```text
//! val modelProducer = remember { CartesianChartModelProducer() }
//! LaunchedEffect(Unit) {
//!     modelProducer.runTransaction {
//!         columnSeries { series(5, 6, 5, 2, 11, 8, 5, 2, 15, 11) }
//!         lineSeries { series(13, 8, 7, 12, 0, 1, 15, 14, 0, 11) }
//!     }
//! }
//! CartesianChartHost(
//!     rememberCartesianChart(
//!         rememberColumnCartesianLayer(),
//!         rememberLineCartesianLayer(),
//!         startAxis = VerticalAxis.rememberStart(),
//!         bottomAxis = HorizontalAxis.rememberBottom(),
//!     ),
//!     modelProducer,
//! )
//! ```
//!
//! In Rust the same names in snake case, what Vico has in companions and nested types as functions and types of their
//! own: [`remember_start_axis`] is `VerticalAxis.rememberStart`, [`single_line_fill`] is
//! `LineCartesianLayer.LineFill.single`. Vico's `Fill` and `Insets` are [`Fill`] and [`Insets`] here, and
//! [`VicoFill`] and [`VicoInsets`] in the prelude, beside Compose's `Fill` (the draw style) and `Insets`.
//!
//! Vico's interfaces are traits: what takes a formatter, a placer, a provider or a component takes an app's own too.
//! Beyond Vico, a value may be missing (`None`, Kotlin's `null`): the line has a gap there.
//!
//! A chart scrolls and zooms ([`VicoScrollState`], [`VicoZoomState`]: drags, flings, pinches, the mouse wheel), shows
//! a marker where it is pressed, hovered or tapped ([`DefaultCartesianMarker`], [`CartesianMarkerController`]) and
//! where the app says (persistent markers), a legend, decorations and faded edges; its data's changes are animated.
//! A pie ([`PieChartHost`], [`remember_pie_chart`]) has slices, labels in and out of them, a hole, and turns.

#![allow(non_snake_case, non_upper_case_globals)]

mod cartesian;
mod common;
mod kotlin_names;
mod pie;

pub use cartesian::axis::*;
pub use cartesian::chart::{CartesianChart, remember_cartesian_chart};
pub use cartesian::context::{
    CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianLayerPadding,
    CartesianMeasuringContext,
};
pub use cartesian::data::*;
pub use cartesian::decoration::*;
pub use cartesian::fading_edges::*;
pub use cartesian::host::{CartesianChartHost, CartesianChartHostOfModel};
pub use cartesian::layer::*;
pub use cartesian::marker::*;
pub use cartesian::scroll::*;
pub use cartesian::zoom::*;
pub use common::*;
pub use common::{VicoFill as Fill, VicoInsets as Insets};
pub use pie::*;

/// Everything an app uses, Vico's `Fill` and `Insets` by their own names here.
pub mod prelude {
    pub use crate::cartesian::axis::*;
    pub use crate::cartesian::chart::{CartesianChart, remember_cartesian_chart};
    pub use crate::cartesian::context::{
        CartesianDrawingContext, CartesianLayerDimensions, CartesianLayerMargins, CartesianLayerPadding,
        CartesianMeasuringContext,
    };
    pub use crate::cartesian::data::*;
    pub use crate::cartesian::decoration::*;
    pub use crate::cartesian::fading_edges::*;
    pub use crate::cartesian::host::{CartesianChartHost, CartesianChartHostOfModel};
    pub use crate::cartesian::layer::*;
    pub use crate::cartesian::marker::*;
    pub use crate::cartesian::scroll::*;
    pub use crate::cartesian::zoom::*;
    pub use crate::common::*;
    pub use crate::pie::*;
}
