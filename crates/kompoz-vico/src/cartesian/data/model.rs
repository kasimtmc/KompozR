//! The layers' data: series of entries, sorted by x, with the ranges they span.

use crate::common::ExtraStore;
use kompoz_runtime::{KotlinProperties, named};
use std::any::Any;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

// ---- Values and keys -------------------------------------------------------------------------------------------------

/// A number given to a series (Kotlin's `Number`), or none: a missing one (`None`, Kotlin's `null`, a NaN) is a gap —
/// the line breaks there, no column is drawn.
#[derive(Clone, Copy, Debug)]
pub struct SeriesValue(f64);

impl SeriesValue {
    /// No value.
    pub const Gap: SeriesValue = SeriesValue(f64::NAN);

    /// Its value, NaN for none.
    pub fn to_double(self) -> f64 {
        self.0
    }
}

macro_rules! numbers {
    ($($t:ty),*) => {$(
        impl From<$t> for SeriesValue {
            fn from(v: $t) -> SeriesValue {
                SeriesValue(v as f64)
            }
        }
        impl From<&$t> for SeriesValue {
            fn from(v: &$t) -> SeriesValue {
                SeriesValue(*v as f64)
            }
        }
    )*};
}
numbers!(i8, i16, i32, i64, u8, u16, u32, u64, usize, f32, f64);

impl<T: Into<SeriesValue>> From<Option<T>> for SeriesValue {
    fn from(v: Option<T>) -> SeriesValue {
        v.map_or(SeriesValue::Gap, Into::into)
    }
}

/// A series' key (Vico's `Any`): a text, a number or Unit; its place among the series where none is given. A column
/// layer's [`StackKeyProvider`](crate::StackKeyProvider) stacks the series by theirs.
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum SeriesKey {
    /// The series' place (what a built model has as a [`Number`](SeriesKey::Number)).
    Index,
    Unit,
    Number(i64),
    Text(String),
}

/// The key a series has where none is given: its place (Kotlin's `SeriesKey.Index`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct IndexSeriesKey;

impl From<IndexSeriesKey> for SeriesKey {
    fn from(_: IndexSeriesKey) -> SeriesKey {
        SeriesKey::Index
    }
}
impl From<()> for SeriesKey {
    fn from((): ()) -> SeriesKey {
        SeriesKey::Unit
    }
}
impl From<i32> for SeriesKey {
    fn from(n: i32) -> SeriesKey {
        SeriesKey::Number(n.into())
    }
}
impl From<i64> for SeriesKey {
    fn from(n: i64) -> SeriesKey {
        SeriesKey::Number(n)
    }
}
impl From<String> for SeriesKey {
    fn from(s: String) -> SeriesKey {
        SeriesKey::Text(s)
    }
}
impl From<&str> for SeriesKey {
    fn from(s: &str) -> SeriesKey {
        SeriesKey::Text(s.to_string())
    }
}
impl From<&SeriesKey> for SeriesKey {
    fn from(k: &SeriesKey) -> SeriesKey {
        k.clone()
    }
}

// ---- The x-values' step ----------------------------------------------------------------------------------------------

const GCD_DECIMALS: i32 = 4;
const TOO_PRECISE: &str =
    "kompoz: CartesianChart: the x-values are too precise: they may have four decimal places at most";

/// The greatest common divisor of two positive numbers, to four decimals (Vico's `gcdWith`).
fn gcd(a: f64, b: f64) -> f64 {
    let (mut a, mut b) = if a < b { (b, a) } else { (a, b) };
    let threshold = 10f64.powi(-GCD_DECIMALS - 1);
    while b.abs() >= threshold {
        (a, b) = (b, a - (a / b).floor() * b);
        if a < b {
            (a, b) = (b, a);
        }
    }
    let scale = 10f64.powi(GCD_DECIMALS);
    (a * scale).round() / scale
}

/// [`gcd`], panicking where there is none.
#[track_caller]
pub(crate) fn gcd_of(a: f64, b: f64) -> f64 {
    let g = gcd(a, b);
    assert!(g != 0.0, "{TOO_PRECISE}");
    g
}

/// The greatest common divisor of the differences between consecutive x-values; 1 where there is none.
#[track_caller]
pub(super) fn x_delta_gcd(xs: impl Iterator<Item = f64>) -> f64 {
    let mut previous = None;
    let mut found: Option<f64> = None;
    for x in xs {
        let delta = previous.replace(x).map_or(0.0, |p: f64| (x - p).abs());
        // (the gcd itself again, as evenly spaced values are: nothing to work out)
        if delta != 0.0 && found != Some(delta) {
            found = Some(found.map_or(delta, |g| gcd_of(g, delta)));
        }
    }
    found.unwrap_or(1.0)
}

// ---- Models ----------------------------------------------------------------------------------------------------------

/// A layer's data (Vico's `CartesianLayerModel`): the chart gives each [`CartesianLayer`](crate::CartesianLayer) the
/// first one of its kind not yet taken.
pub trait CartesianLayerModel: Any + Send + Sync + fmt::Debug {
    fn min_x(&self) -> f64;
    fn max_x(&self) -> f64;
    fn min_y(&self) -> f64;
    fn max_y(&self) -> f64;
    fn extra_store(&self) -> ExtraStore;
    /// The greatest common divisor of the differences between the x-values.
    fn get_x_delta_gcd(&self) -> f64;
    /// This with other extras (a transaction's).
    fn with_extra_store(&self, extra_store: ExtraStore) -> Arc<dyn CartesianLayerModel>;
    /// Whether `other` is the same data.
    fn same_model(&self, other: &dyn CartesianLayerModel) -> bool;
    /// This, for a layer to read as the type it draws.
    fn as_any(&self) -> &dyn Any;
}

impl PartialEq for dyn CartesianLayerModel {
    fn eq(&self, other: &dyn CartesianLayerModel) -> bool {
        self.same_model(other)
    }
}

/// The least and the greatest of the values there are, 0 and 0 without any.
pub(crate) fn range_of(values: impl Iterator<Item = f64>) -> (f64, f64) {
    let (min, max) = values
        .filter(|v| !v.is_nan())
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), v| (min.min(v), max.max(v)));
    if min > max { (0.0, 0.0) } else { (min, max) }
}

/// The sums of the negative and of the positive values at each x, their reach (a stack's).
pub(crate) fn aggregate_range(entries: impl Iterator<Item = (f64, f64)>) -> (f64, f64) {
    let mut sums: BTreeMap<u64, (f64, f64)> = BTreeMap::new();
    for (x, y) in entries.filter(|(_, y)| !y.is_nan()) {
        // (0 and -0 are one x)
        let sum = sums.entry((x + 0.0).to_bits()).or_default();
        if y < 0.0 {
            sum.0 += y;
        } else {
            sum.1 += y;
        }
    }
    range_of(sums.into_values().flat_map(|(negative, positive)| [negative, positive]))
}

/// A layer's entry.
trait SeriesEntry: PartialEq + fmt::Debug + Send + Sync {
    fn new(x: f64, y: f64, series_key: SeriesKey, series_index: i32) -> Self;
    fn at(&self) -> (f64, f64);
}

/// What line and column models are made of.
#[derive(PartialEq, Debug)]
struct SeriesData<E> {
    series: Vec<Vec<E>>,
    series_keys: Vec<SeriesKey>,
    x: (f64, f64),
    y: (f64, f64),
}

impl<E: SeriesEntry> SeriesData<E> {
    #[track_caller]
    fn build(block: impl FnOnce(&mut SeriesModelScope)) -> Arc<SeriesData<E>> {
        let mut scope = SeriesModelScope { series: Vec::new() };
        block(&mut scope);
        assert!(!scope.series.is_empty(), "kompoz: CartesianLayerModel: at least one series should be added");
        let mut series: Vec<Vec<E>> = Vec::with_capacity(scope.series.len());
        let mut series_keys: Vec<SeriesKey> = Vec::with_capacity(scope.series.len());
        for (i, (mut entries, key)) in scope.series.into_iter().enumerate() {
            assert!(!entries.is_empty(), "kompoz: CartesianLayerModel: series can't be empty");
            assert!(entries.iter().all(|e| e.0.is_finite()), "kompoz: CartesianLayerModel: x-values must be finite");
            let key = if key == SeriesKey::Index { SeriesKey::Number(i as i64) } else { key };
            assert!(!series_keys.contains(&key), "kompoz: CartesianLayerModel: series keys must be unique");
            entries.sort_by(|a, b| a.0.total_cmp(&b.0));
            let entry = |(x, y): (f64, f64)| E::new(x, if y.is_finite() { y } else { f64::NAN }, key.clone(), i as i32);
            series.push(entries.into_iter().map(entry).collect());
            series_keys.push(key);
        }
        let all = || series.iter().flatten().map(E::at);
        let (x, y) = (range_of(all().map(|e| e.0)), range_of(all().map(|e| e.1)));
        Arc::new(SeriesData { x, y, series_keys, series })
    }
}

macro_rules! entry_and_model {
    ($entry:ident, $model:ident) => {
        impl PartialEq for $entry {
            fn eq(&self, o: &Self) -> bool {
                // (a gap is a gap)
                self.x == o.x
                    && (self.y == o.y || (self.y.is_nan() && o.y.is_nan()))
                    && self.series_index == o.series_index
                    && self.series_key == o.series_key
            }
        }
        impl SeriesEntry for $entry {
            fn new(x: f64, y: f64, series_key: SeriesKey, series_index: i32) -> Self {
                $entry { x, y, series_key, series_index }
            }
            fn at(&self) -> (f64, f64) {
                (self.x, self.y)
            }
        }
        impl CartesianLayerModel for $model {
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
                x_delta_gcd(self.data.series.iter().flatten().map(|e| e.x))
            }
            fn with_extra_store(&self, extra_store: ExtraStore) -> Arc<dyn CartesianLayerModel> {
                Arc::new($model { data: self.data.clone(), extra_store })
            }
            fn same_model(&self, other: &dyn CartesianLayerModel) -> bool {
                other.as_any().downcast_ref::<$model>().is_some_and(|o| {
                    (Arc::ptr_eq(&self.data, &o.data) || self.data == o.data) && self.extra_store == o.extra_store
                })
            }
            fn as_any(&self) -> &dyn Any {
                self
            }
        }
    };
}

/// A line layer's value (Vico's `LineCartesianLayerModel.Entry`): its key and index its series'. A gap's `y` is NaN.
///
/// Kotlin: `LineCartesianLayerModel.Entry`
#[derive(Clone, Debug, KotlinProperties)]
pub struct LineCartesianLayerModelEntry {
    pub x: f64,
    pub y: f64,
    pub series_key: SeriesKey,
    pub series_index: i32,
}

/// A line layer's data (Vico's `LineCartesianLayerModel`). Cloning is cheap.
#[derive(Clone, PartialEq, Debug)]
pub struct LineCartesianLayerModel {
    data: Arc<SeriesData<LineCartesianLayerModelEntry>>,
    extra_store: ExtraStore,
}

entry_and_model!(LineCartesianLayerModelEntry, LineCartesianLayerModel);

impl LineCartesianLayerModel {
    /// A model of the series `block` adds (Vico's `build`).
    #[track_caller]
    pub fn build(block: impl FnOnce(&mut SeriesModelScope)) -> LineCartesianLayerModel {
        LineCartesianLayerModel { data: SeriesData::build(block), extra_store: ExtraStore::new() }
    }
    /// Its series, each sorted by x.
    pub fn series(&self) -> &[Vec<LineCartesianLayerModelEntry>] {
        &self.data.series
    }
    pub fn series_keys(&self) -> &[SeriesKey] {
        &self.data.series_keys
    }
}

/// A column layer's value (Vico's `ColumnCartesianLayerModel.Entry`): its key and index its series'. A missing one's
/// `y` is NaN.
///
/// Kotlin: `ColumnCartesianLayerModel.Entry`
#[derive(Clone, Debug, KotlinProperties)]
pub struct ColumnCartesianLayerModelEntry {
    pub x: f64,
    pub y: f64,
    pub series_key: SeriesKey,
    pub series_index: i32,
}

/// A column layer's data (Vico's `ColumnCartesianLayerModel`). Cloning is cheap.
#[derive(Clone, PartialEq, Debug)]
pub struct ColumnCartesianLayerModel {
    data: Arc<SeriesData<ColumnCartesianLayerModelEntry>>,
    extra_store: ExtraStore,
}

entry_and_model!(ColumnCartesianLayerModelEntry, ColumnCartesianLayerModel);

impl ColumnCartesianLayerModel {
    /// A model of the series `block` adds (Vico's `build`).
    #[track_caller]
    pub fn build(block: impl FnOnce(&mut SeriesModelScope)) -> ColumnCartesianLayerModel {
        ColumnCartesianLayerModel { data: SeriesData::build(block), extra_store: ExtraStore::new() }
    }
    /// Its series, each sorted by x.
    pub fn series(&self) -> &[Vec<ColumnCartesianLayerModelEntry>] {
        &self.data.series
    }
    pub fn series_keys(&self) -> &[SeriesKey] {
        &self.data.series_keys
    }
}

/// What a line or column model's series are added with (Vico's `BuilderScope`).
pub struct SeriesModelScope {
    series: Vec<(Vec<(f64, f64)>, SeriesKey)>,
}

#[named]
impl SeriesModelScope {
    /// A series of `y`-values at x 0, 1, 2…; a missing one (`None`) is a gap.
    ///
    /// Kotlin: `series(y: Collection<Number>, key: Any = SeriesKey.Index)`
    pub fn series<Y: Into<SeriesValue>>(
        &mut self,
        y: impl IntoIterator<Item = Y>,
        #[default(IndexSeriesKey)] key: impl Into<SeriesKey>,
    ) {
        let entries = y.into_iter().enumerate().map(|(i, y)| (i as f64, y.into().to_double())).collect();
        self.series.push((entries, key.into()));
    }

    /// A series of `y`-values, each at its `x`.
    ///
    /// Kotlin: `series(x: Collection<Number>, y: Collection<Number>, key: Any = SeriesKey.Index)`
    pub fn series_xy<X: Into<SeriesValue>, Y: Into<SeriesValue>>(
        &mut self,
        x: impl IntoIterator<Item = X>,
        y: impl IntoIterator<Item = Y>,
        #[default(IndexSeriesKey)] key: impl Into<SeriesKey>,
    ) {
        let x: Vec<f64> = x.into_iter().map(|x| x.into().to_double()).collect();
        let y: Vec<f64> = y.into_iter().map(|y| y.into().to_double()).collect();
        assert!(x.len() == y.len(), "kompoz: series: as many y-values as x-values");
        self.series.push((x.into_iter().zip(y).collect(), key.into()));
    }

    /// Numbers of any types (Kotlin's `series(13, 8, 7.5, null)`).
    ///
    /// Kotlin: `series(vararg y: Number, key: Any = SeriesKey.Index)`
    pub fn series_of(
        &mut self,
        y: impl IntoIterator<Item = SeriesValue>,
        #[default(IndexSeriesKey)] key: impl Into<SeriesKey>,
    ) {
        let entries = y.into_iter().enumerate().map(|(i, y)| (i as f64, y.to_double())).collect();
        self.series.push((entries, key.into()));
    }
}

// ---- The chart's -----------------------------------------------------------------------------------------------------

/// A chart's data (Vico's `CartesianChartModel`): its layers' models in order, and the extras. Cloning is cheap.
#[derive(Clone, Debug)]
pub struct CartesianChartModel {
    models: Arc<Vec<Arc<dyn CartesianLayerModel>>>,
    extra_store: ExtraStore,
}

impl PartialEq for CartesianChartModel {
    fn eq(&self, o: &Self) -> bool {
        self.extra_store == o.extra_store
            && (Arc::ptr_eq(&self.models, &o.models)
                || (self.models.len() == o.models.len()
                    && self.models.iter().zip(o.models.iter()).all(|(a, b)| Arc::ptr_eq(a, b) || a.same_model(&**b))))
    }
}

impl CartesianChartModel {
    /// A chart's data of its layers' models.
    ///
    /// Kotlin: `CartesianChartModel(models: List<CartesianLayerModel>, extraStore: ExtraStore = ExtraStore())`
    pub fn new(models: Vec<Arc<dyn CartesianLayerModel>>, extra_store: ExtraStore) -> CartesianChartModel {
        let models = models.iter().map(|m| m.with_extra_store(extra_store.clone())).collect();
        CartesianChartModel { models: Arc::new(models), extra_store }
    }

    /// A chart's data of its layers' models, without extras.
    ///
    /// Kotlin: `CartesianChartModel(vararg models: CartesianLayerModel)`
    pub fn of(models: Vec<Arc<dyn CartesianLayerModel>>) -> CartesianChartModel {
        CartesianChartModel::new(models, ExtraStore::new())
    }

    pub fn models(&self) -> &[Arc<dyn CartesianLayerModel>] {
        &self.models
    }
    pub fn extra_store(&self) -> ExtraStore {
        self.extra_store.clone()
    }
    /// The least x of its layers, 0 without any.
    pub fn min_x(&self) -> f64 {
        range_of(self.models.iter().map(|m| m.min_x())).0
    }
    /// The greatest x of its layers, 0 without any.
    pub fn max_x(&self) -> f64 {
        range_of(self.models.iter().map(|m| m.max_x())).1
    }
    /// The x-values' extent.
    pub fn width(&self) -> f64 {
        self.max_x() - self.min_x()
    }
    /// The greatest common divisor of the differences between the x-values.
    pub fn get_x_delta_gcd(&self) -> f64 {
        self.models.iter().map(|m| m.get_x_delta_gcd()).reduce(gcd_of).unwrap_or(1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(block: impl FnOnce(&mut SeriesModelScope)) -> LineCartesianLayerModel {
        LineCartesianLayerModel::build(block)
    }

    #[test]
    fn series_are_sorted_and_keyed() {
        let m = line(|s| {
            s.series([13, 8, 7]);
            s.series_xy([3.0, 1.0], [1, 2]);
            kompoz_runtime::named_args!(s.series([1.5f32], key = "last"));
        });
        assert_eq!((m.min_x(), m.max_x(), m.min_y(), m.max_y()), (0.0, 3.0, 1.0, 13.0));
        assert_eq!(m.series()[1].iter().map(|e| (e.x, e.y)).collect::<Vec<_>>(), [(1.0, 2.0), (3.0, 1.0)]);
        assert_eq!(m.series_keys(), [SeriesKey::Number(0), SeriesKey::Number(1), "last".into()]);
        assert_eq!(m.series()[2][0].series_index, 2);
    }

    #[test]
    fn gaps_are_out_of_the_ranges() {
        let m = line(|s| s.series([Some(4.0), None, Some(f64::NAN), Some(6.0)]));
        assert_eq!((m.min_y(), m.max_y(), m.max_x()), (4.0, 6.0, 3.0));
        assert!(m.series()[0][1].y.is_nan() && m == m.clone());
        assert_eq!(m, line(|s| s.series([Some(4.0), None, None, Some(6.0)])));
        let none = line(|s| s.series([None::<f64>, None]));
        assert_eq!((none.min_y(), none.max_y()), (0.0, 0.0));
    }

    #[test]
    fn aggregates_are_by_x() {
        let entries = [(0.0, 3.0), (1.0, -2.0), (2.0, 1.0), (0.0, 4.0), (1.0, -5.0), (2.0, -1.0)];
        assert_eq!(aggregate_range(entries.into_iter()), (-7.0, 7.0));
    }

    #[test]
    fn the_x_step() {
        assert_eq!(x_delta_gcd([0.0, 4.0, 10.0].into_iter()), 2.0);
        assert_eq!(x_delta_gcd([0.0, 0.1, 0.30000000000000004].into_iter()), 0.1);
        assert_eq!(x_delta_gcd([0.0, 0.25, 1.0].into_iter()), 0.25);
        assert_eq!(x_delta_gcd([7.0].into_iter()), 1.0);
        let m = CartesianChartModel::new(
            vec![Arc::new(line(|s| s.series_xy([0, 4], [1, 1]))), Arc::new(line(|s| s.series_xy([0, 6], [1, 1])))],
            ExtraStore::new(),
        );
        assert_eq!((m.get_x_delta_gcd(), m.width()), (2.0, 6.0));
    }

    #[test]
    #[should_panic(expected = "too precise")]
    fn too_precise_x() {
        x_delta_gcd([0.0, 1.0, 1.0 + 1e-5 * 3.0].into_iter());
    }

    #[test]
    #[should_panic(expected = "unique")]
    fn keys_twice() {
        line(|s| {
            kompoz_runtime::named_args!(s.series([1], key = "a"));
            kompoz_runtime::named_args!(s.series([2], key = "a"));
        });
    }
}
