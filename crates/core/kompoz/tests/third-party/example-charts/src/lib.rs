//! A third party's library, as KompozR's tests have one: a line chart ([`LineChart`]), its style ([`ChartStyle`]),
//! a function ([`nice_step`]), a badge whose name Material 3 has too ([`Badge`]) and, in a module that is a Kotlin
//! package of its own, an axis' style ([`axis::AxisStyle`]). Its Kotlin package is `com.example.charts`
//! (`kompoz-index/kotlin.txt` declares it, and `com.example.charts.axis` for [`axis`]): what a `.kr` file imports
//! its names by.

#![allow(non_snake_case)]

pub mod axis;
mod chart;

pub use chart::{Badge, ChartStyle, LineChart, nice_step};

/// What an app's Rust code writes with.
pub mod prelude {
    pub use crate::axis::AxisStyle;
    pub use crate::chart::{ChartStyle, LineChart, nice_step};
}
