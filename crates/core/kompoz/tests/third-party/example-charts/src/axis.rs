//! The chart's axes (Kotlin's package `com.example.charts.axis`).

/// How an axis is drawn: its ticks' count and whether it has labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AxisStyle {
    pub ticks: i32,
    pub labels: bool,
}

/// An axis' style.
///
/// Kotlin: `AxisStyle(ticks: Int = 5, labels: Boolean = true)`
#[kompoz::runtime::named(type)]
pub fn AxisStyle(#[default(5)] ticks: i32, #[default(true)] labels: bool) -> AxisStyle {
    AxisStyle { ticks, labels }
}

impl AxisStyle {
    /// What the axis says of itself (`5 ticks, labelled`).
    pub fn describe(&self) -> String {
        format!("{} ticks, {}", self.ticks, if self.labels { "labelled" } else { "bare" })
    }
}
