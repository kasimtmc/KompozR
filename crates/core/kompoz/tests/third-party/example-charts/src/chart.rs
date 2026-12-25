//! The chart, its style, its badge and the step between its grid lines.

use crate::axis::AxisStyle;
use kompoz::prelude::*;

/// How a chart is drawn: its line's width and its axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartStyle {
    pub stroke: f32,
    pub axis: AxisStyle,
}

/// A chart's style.
///
/// Kotlin: `ChartStyle(stroke: Float = 2f, axis: AxisStyle = AxisStyle())`
#[named(type)]
pub fn ChartStyle(
    #[default(2.0)] stroke: f32,
    #[default(AxisStyle { ticks: 5, labels: true })] axis: AxisStyle,
) -> ChartStyle {
    ChartStyle { stroke, axis }
}

impl ChartStyle {
    /// The style with a wider line.
    pub fn thicker(&self, by: f32) -> ChartStyle {
        ChartStyle { stroke: self.stroke + by, ..*self }
    }
}

/// The step between a chart's grid lines for values spanning `range`: 1, 2 or 5 times a power of ten, about five
/// lines.
pub fn nice_step(range: f32) -> f32 {
    if range.partial_cmp(&0.0) != Some(std::cmp::Ordering::Greater) {
        return 1.0;
    }
    let raw = range / 5.0;
    let power = 10f32.powf(raw.log10().floor());
    match raw / power {
        r if r < 1.5 => power,
        r if r < 3.5 => 2.0 * power,
        r if r < 7.5 => 5.0 * power,
        _ => 10.0 * power,
    }
}

/// A line chart of `points`: what it shows is its label, the number of its points, its grid's step and its style
/// (a text: the tests read it).
///
/// Kotlin: `LineChart(points: List<Float>, modifier: Modifier = Modifier, label: String = "", style: ChartStyle = ChartStyle())`
#[kompozable]
pub fn LineChart(
    points: Vec<f32>,
    #[default(Modifier)] modifier: Modifier,
    #[default(String::new())] label: String,
    #[default(ChartStyle { stroke: 2.0, axis: AxisStyle { ticks: 5, labels: true } })] style: ChartStyle,
) {
    let low = points.iter().copied().fold(f32::INFINITY, f32::min);
    let high = points.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let step = if points.is_empty() { 1.0 } else { nice_step(high - low) };
    let text =
        format!("{label}: {} points, step {step}, stroke {}, {}", points.len(), style.stroke, style.axis.describe());
    Box(
        modifier = modifier,
        content = {
            BasicText(text);
        },
    );
}

/// The chart's badge: a count beside a chart's title (Material 3 has a `Badge` too: a Kotlin file means this one by
/// its import, `import com.example.charts.Badge`).
///
/// Kotlin: `Badge(count: Int, modifier: Modifier = Modifier)`
#[kompozable]
pub fn Badge(count: i32, #[default(Modifier)] modifier: Modifier) {
    Box(
        modifier = modifier,
        content = {
            BasicText(format!("chart badge {count}"));
        },
    );
}
