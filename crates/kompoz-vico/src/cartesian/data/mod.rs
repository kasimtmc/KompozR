//! A cartesian chart's data (Vico's `cartesian.data`): its model and what produces it, the ranges drawn, how values
//! become labels.

mod candlestick;
mod drawing;
mod formatter;
mod model;
mod producer;
mod ranges;

pub use candlestick::{
    CandlestickCartesianLayerModel, CandlestickCartesianLayerModelEntry, Change, DefaultCandlestickKey,
    candlestick_model_build, candlestick_model_build_indexed,
};
pub use drawing::*;
pub(crate) use formatter::format_for_axis;
pub use formatter::{CartesianValueFormatter, decimal_value_formatter, y_percent_value_formatter};
pub use model::{
    CartesianChartModel, CartesianLayerModel, ColumnCartesianLayerModel, ColumnCartesianLayerModelEntry,
    IndexSeriesKey, LineCartesianLayerModel, LineCartesianLayerModelEntry, SeriesKey, SeriesModelScope, SeriesValue,
};
pub(crate) use model::{aggregate_range, gcd_of, range_of};
pub use producer::{CartesianChartModelProducer, CartesianChartModelTransaction};
pub use ranges::{
    CartesianChartRanges, CartesianLayerRangeProvider, ChartYRange, IntrinsicRangeProvider, auto_range_provider,
    fixed_range_provider,
};
