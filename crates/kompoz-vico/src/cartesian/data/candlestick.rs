//! A candlestick layer's data (Vico's `CandlestickCartesianLayerModel`): each x's opening, closing, low and high
//! prices.

use super::model::{range_of, x_delta_gcd};
use super::{CartesianLayerModel, SeriesKey, SeriesValue};
use crate::common::ExtraStore;
use kompoz_runtime::{KotlinProperties, named};
use std::any::Any;
use std::sync::Arc;

/// How a price changed (Vico's `CandlestickCartesianLayerModel.Change`).
///
/// Kotlin: `CandlestickCartesianLayerModel.Change`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Change {
    Bullish,
    Bearish,
    Neutral,
}

impl Change {
    fn for_prices(old: f64, new: f64) -> Change {
        let (old, new) = (old as f32, new as f32);
        if new > old {
            Change::Bullish
        } else if new < old {
            Change::Bearish
        } else {
            Change::Neutral
        }
    }
}

/// A candle's prices (Vico's `CandlestickCartesianLayerModel.Entry`): the change from its opening to its closing
/// (absolute) and from the last closing to its (relative).
///
/// Kotlin: `CandlestickCartesianLayerModel.Entry`
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct CandlestickCartesianLayerModelEntry {
    pub x: f64,
    pub opening: f64,
    pub closing: f64,
    pub low: f64,
    pub high: f64,
    pub absolute_change: Change,
    pub relative_change: Change,
}

/// A candle's prices. Panics where `low` is over another price or `high` under the opening or the closing, as Vico
/// throws.
///
/// Kotlin: `CandlestickCartesianLayerModel.Entry(x: Number, opening: Number, closing: Number, low: Number, high: Number, absoluteChange: CandlestickCartesianLayerModel.Change, relativeChange: CandlestickCartesianLayerModel.Change)`
#[named(type)]
pub fn CandlestickCartesianLayerModelEntry(
    x: impl Into<SeriesValue>,
    opening: impl Into<SeriesValue>,
    closing: impl Into<SeriesValue>,
    low: impl Into<SeriesValue>,
    high: impl Into<SeriesValue>,
    absolute_change: Change,
    relative_change: Change,
) -> CandlestickCartesianLayerModelEntry {
    let [x, opening, closing, low, high] =
        [x.into(), opening.into(), closing.into(), low.into(), high.into()].map(SeriesValue::to_double);
    assert!(
        low <= opening && low <= closing && low <= high,
        "kompoz: CandlestickCartesianLayerModel.Entry: `low` can't be greater than `opening`, `closing`, or `high`"
    );
    assert!(
        high >= opening && high >= closing,
        "kompoz: CandlestickCartesianLayerModel.Entry: `high` can't be less than `opening` or `closing`"
    );
    CandlestickCartesianLayerModelEntry { x, opening, closing, low, high, absolute_change, relative_change }
}

#[derive(PartialEq, Debug)]
struct CandleData {
    series: Vec<CandlestickCartesianLayerModelEntry>,
    key: SeriesKey,
    x: (f64, f64),
    y: (f64, f64),
}

/// A candlestick layer's data (Vico's `CandlestickCartesianLayerModel`): its candles, sorted by x, and a key. Cloning
/// is cheap.
#[derive(Clone, PartialEq, Debug)]
pub struct CandlestickCartesianLayerModel {
    data: Arc<CandleData>,
    extra_store: ExtraStore,
}

pub(super) fn numbers<N: Into<SeriesValue>>(values: impl IntoIterator<Item = N>) -> Vec<f64> {
    values.into_iter().map(|v| v.into().to_double()).collect()
}

/// Candles of the prices, each changed relative to the closing before (the first to 0).
#[track_caller]
fn candles(
    x: &[f64],
    opening: &[f64],
    closing: &[f64],
    low: &[f64],
    high: &[f64],
) -> Vec<CandlestickCartesianLayerModelEntry> {
    let n = x.len();
    assert!(
        [opening.len(), closing.len(), low.len(), high.len()].iter().all(|&l| l == n),
        "kompoz: CandlestickCartesianLayerModel: as many prices of each kind as x-values"
    );
    let mut previous = 0.0;
    (0..n)
        .map(|i| {
            let entry = CandlestickCartesianLayerModelEntry(
                x[i],
                opening[i],
                closing[i],
                low[i],
                high[i],
                Change::for_prices(opening[i], closing[i]),
                Change::for_prices(previous, closing[i]),
            );
            previous = closing[i];
            entry
        })
        .collect()
}

impl CandlestickCartesianLayerModel {
    /// A model of `series` and `key` (Vico's constructor). Panics for no candles.
    ///
    /// Kotlin: `CandlestickCartesianLayerModel(series: List<CandlestickCartesianLayerModel.Entry>, key: Any = 0)`
    #[track_caller]
    pub fn new(
        mut series: Vec<CandlestickCartesianLayerModelEntry>,
        key: impl Into<SeriesKey>,
    ) -> CandlestickCartesianLayerModel {
        assert!(!series.is_empty(), "kompoz: CandlestickCartesianLayerModel: series can't be empty");
        series.sort_by(|a, b| a.x.total_cmp(&b.x));
        let x = (series[0].x, series[series.len() - 1].x);
        let y = range_of(series.iter().flat_map(|e| [e.low, e.high]));
        let data = CandleData { series, key: key.into(), x, y };
        CandlestickCartesianLayerModel { data: Arc::new(data), extra_store: ExtraStore::new() }
    }

    /// Its candles, sorted by x.
    pub fn series(&self) -> &[CandlestickCartesianLayerModelEntry] {
        &self.data.series
    }

    /// Its key: what its candle provider is given.
    pub fn key(&self) -> &SeriesKey {
        &self.data.key
    }
}

/// The key a candlestick model has where none is given: 0 (Kotlin's `key: Any = 0`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DefaultCandlestickKey;

impl From<DefaultCandlestickKey> for SeriesKey {
    fn from(_: DefaultCandlestickKey) -> SeriesKey {
        SeriesKey::Number(0)
    }
}

/// A model of the prices at `x` (Vico's `build`).
///
/// Kotlin: `CandlestickCartesianLayerModel.build(x: Collection<Number>, opening: Collection<Number>, closing: Collection<Number>, low: Collection<Number>, high: Collection<Number>, key: Any = 0)`
#[named]
pub fn candlestick_model_build<
    X: Into<SeriesValue>,
    O: Into<SeriesValue>,
    C: Into<SeriesValue>,
    L: Into<SeriesValue>,
    H: Into<SeriesValue>,
>(
    x: impl IntoIterator<Item = X>,
    opening: impl IntoIterator<Item = O>,
    closing: impl IntoIterator<Item = C>,
    low: impl IntoIterator<Item = L>,
    high: impl IntoIterator<Item = H>,
    #[default(DefaultCandlestickKey)] key: impl Into<SeriesKey>,
) -> CandlestickCartesianLayerModel {
    candles_model(Some(numbers(x)), numbers(opening), numbers(closing), numbers(low), numbers(high), key.into())
}

/// A model of the prices at x 0, 1, 2… (Vico's other `build`).
///
/// Kotlin: `CandlestickCartesianLayerModel.build(opening: Collection<Number>, closing: Collection<Number>, low: Collection<Number>, high: Collection<Number>, key: Any = 0)`
#[named]
pub fn candlestick_model_build_indexed<
    O: Into<SeriesValue>,
    C: Into<SeriesValue>,
    L: Into<SeriesValue>,
    H: Into<SeriesValue>,
>(
    opening: impl IntoIterator<Item = O>,
    closing: impl IntoIterator<Item = C>,
    low: impl IntoIterator<Item = L>,
    high: impl IntoIterator<Item = H>,
    #[default(DefaultCandlestickKey)] key: impl Into<SeriesKey>,
) -> CandlestickCartesianLayerModel {
    candles_model(None, numbers(opening), numbers(closing), numbers(low), numbers(high), key.into())
}

/// A model of the prices at `x` (at 0, 1, 2… for none).
#[track_caller]
pub(crate) fn candles_model(
    x: Option<Vec<f64>>,
    opening: Vec<f64>,
    closing: Vec<f64>,
    low: Vec<f64>,
    high: Vec<f64>,
    key: SeriesKey,
) -> CandlestickCartesianLayerModel {
    let x = x.unwrap_or_else(|| (0..opening.len()).map(|i| i as f64).collect());
    CandlestickCartesianLayerModel::new(candles(&x, &opening, &closing, &low, &high), key)
}

impl CartesianLayerModel for CandlestickCartesianLayerModel {
    fn min_x(&self) -> f64 {
        self.data.x.0
    }
    fn max_x(&self) -> f64 {
        self.data.x.1
    }
    fn min_y(&self) -> f64 {
        self.data.y.0
    }
    fn max_y(&self) -> f64 {
        self.data.y.1
    }
    fn extra_store(&self) -> ExtraStore {
        self.extra_store.clone()
    }
    fn get_x_delta_gcd(&self) -> f64 {
        x_delta_gcd(self.data.series.iter().map(|e| e.x))
    }
    fn with_extra_store(&self, extra_store: ExtraStore) -> Arc<dyn CartesianLayerModel> {
        Arc::new(CandlestickCartesianLayerModel { data: self.data.clone(), extra_store })
    }
    fn same_model(&self, other: &dyn CartesianLayerModel) -> bool {
        other.as_any().downcast_ref::<CandlestickCartesianLayerModel>().is_some_and(|o| {
            (Arc::ptr_eq(&self.data, &o.data) || self.data == o.data) && self.extra_store == o.extra_store
        })
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
