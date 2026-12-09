//! A pie chart's data (Vico's `pie.data`): its values, what produces them, how they become labels.

use crate::cartesian::data::SeriesValue;
use crate::common::{DecimalFormat, ExtraStore, SameValue, format_value, interface_eq};
use crate::pie::PieChartMeasuringContext;
use kompoz_runtime::{KotlinProperties, MutableState, mutable_state_of, named};
use kompoz_text::AnnotatedString;
use std::fmt;
use std::sync::Arc;

/// A slice's value (Vico's `PieChartModel.Entry`). Nonnegative.
///
/// Kotlin: `PieChartModel.Entry`
#[derive(Clone, Copy, PartialEq, Debug, KotlinProperties)]
pub struct PieChartModelEntry {
    pub value: f32,
}

/// A slice's value. Panics for a negative one, as Vico throws.
///
/// Kotlin: `PieChartModel.Entry(value: Float)`
#[named(type)]
pub fn PieChartModelEntry(value: f32) -> PieChartModelEntry {
    assert!(value >= 0.0, "kompoz: PieChartModel.Entry: pie entry values must be nonnegative");
    PieChartModelEntry { value }
}

fn entries<V: Into<SeriesValue>>(values: impl IntoIterator<Item = V>) -> Vec<PieChartModelEntry> {
    values.into_iter().map(|v| PieChartModelEntry(v.into().to_double() as f32)).collect()
}

/// A pie chart's data (Vico's `PieChartModel`): its values and the extras. Cloning is cheap.
#[derive(Clone, PartialEq, Debug)]
pub struct PieChartModel {
    entries: Arc<Vec<PieChartModelEntry>>,
    extra_store: ExtraStore,
}

impl PieChartModel {
    /// A model of `values` without extras (Vico's `PieChartModel.build`).
    ///
    /// Kotlin: `PieChartModel.build(vararg values: Number)`
    #[track_caller]
    pub fn build<V: Into<SeriesValue>>(values: impl IntoIterator<Item = V>) -> PieChartModel {
        PieChartModel { entries: Arc::new(entries(values)), extra_store: ExtraStore::new() }
    }

    /// A model of `values` the extras are given to later (Vico's `PieChartModel.partial`).
    ///
    /// Kotlin: `PieChartModel.partial(vararg values: Number)`
    #[track_caller]
    pub fn partial<V: Into<SeriesValue>>(values: impl IntoIterator<Item = V>) -> PieChartModelPartial {
        PieChartModelPartial { entries: entries(values) }
    }

    pub fn entries(&self) -> &[PieChartModelEntry] {
        &self.entries
    }
    pub fn extra_store(&self) -> ExtraStore {
        self.extra_store.clone()
    }
    /// The values' sum.
    pub fn sum(&self) -> f32 {
        self.entries.iter().map(|e| f64::from(e.value)).sum::<f64>() as f32
    }
    /// This with `extra_store`.
    pub fn copy(&self, extra_store: ExtraStore) -> PieChartModel {
        PieChartModel { entries: self.entries.clone(), extra_store }
    }
}

/// A model without its extras (Vico's `PieChartModel.Partial`).
///
/// Kotlin: `PieChartModel.Partial`
#[derive(Clone, PartialEq, Debug)]
pub struct PieChartModelPartial {
    entries: Vec<PieChartModelEntry>,
}

impl PieChartModelPartial {
    /// The model, `extra_store` its extras.
    pub fn complete(&self, extra_store: ExtraStore) -> PieChartModel {
        PieChartModel { entries: Arc::new(self.entries.clone()), extra_store }
    }
}

/// What a transaction's `pie_model` adds the values with (Vico's `PieChartModel.Builder`).
///
/// Kotlin: `PieChartModel.Builder`
#[derive(Default)]
pub struct PieChartModelBuilder {
    entries: Vec<PieChartModelEntry>,
}

impl PieChartModelBuilder {
    /// The values (the last call's).
    ///
    /// Kotlin: `series(values: Iterable<Number>)`
    #[track_caller]
    pub fn series<V: Into<SeriesValue>>(&mut self, values: impl IntoIterator<Item = V>) {
        self.entries = entries(values);
    }

    /// Numbers of any types (Kotlin's `series(13, 8, 7.5)`).
    ///
    /// Kotlin: `series(vararg values: Number)`
    #[track_caller]
    pub fn series_of(&mut self, values: impl IntoIterator<Item = SeriesValue>) {
        self.entries = entries(values);
    }
}

/// What gives a pie chart its data (Vico's `PieChartModelProducer`): each transaction the whole of it. Clones are the
/// same producer.
#[derive(Clone)]
pub struct PieChartModelProducer {
    model: MutableState<Option<PieChartModel>>,
}

impl PartialEq for PieChartModelProducer {
    fn eq(&self, other: &Self) -> bool {
        self.model == other.model
    }
}

impl fmt::Debug for PieChartModelProducer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("PieChartModelProducer")
    }
}

impl Default for PieChartModelProducer {
    fn default() -> Self {
        PieChartModelProducer::new()
    }
}

impl PieChartModelProducer {
    /// One without data.
    ///
    /// Kotlin: `PieChartModelProducer()`
    pub fn new() -> PieChartModelProducer {
        PieChartModelProducer { model: mutable_state_of(None) }
    }

    /// Replaces the data by what `block` sets (Vico's `runTransaction`); without values, the chart shows its
    /// placeholder.
    pub async fn run_transaction(&self, block: impl FnOnce(&mut PieChartModelTransaction)) {
        self.transact(block);
    }

    /// [`run_transaction`](Self::run_transaction) for plain code.
    pub fn transact(&self, block: impl FnOnce(&mut PieChartModelTransaction)) {
        let mut transaction = PieChartModelTransaction { partial: None, extra_store: ExtraStore::new() };
        block(&mut transaction);
        let PieChartModelTransaction { partial, extra_store } = transaction;
        self.model.set(partial.map(|p| p.complete(extra_store)));
    }

    /// The data now. Observable.
    pub fn model(&self) -> Option<PieChartModel> {
        self.model.get()
    }
}

/// What a transaction sets (Vico's `PieChartModelProducer.Transaction`): the values and extras.
///
/// Kotlin: `PieChartModelProducer.Transaction`
pub struct PieChartModelTransaction {
    partial: Option<PieChartModelPartial>,
    extra_store: ExtraStore,
}

impl PieChartModelTransaction {
    /// The values `block` adds (Vico's `pieModel`).
    ///
    /// Kotlin: `pieModel(block: PieChartModel.Builder.() -> Unit)`
    pub fn pie_model(&mut self, block: impl FnOnce(&mut PieChartModelBuilder)) {
        let mut builder = PieChartModelBuilder::default();
        block(&mut builder);
        self.partial = Some(PieChartModelPartial { entries: builder.entries });
    }

    /// [`pie_model`](Self::pie_model) by its name before Vico 3.2.
    ///
    /// Kotlin: `pieSeries(block: PieChartModel.Builder.() -> Unit)`
    pub fn pie_series(&mut self, block: impl FnOnce(&mut PieChartModelBuilder)) {
        self.pie_model(block);
    }

    /// Values kept beside the data (Vico's `extras { it[key] = value }`).
    pub fn extras(&mut self, block: impl FnOnce(&mut ExtraStore)) {
        block(&mut self.extra_store);
    }
}

// ---- Formatting ------------------------------------------------------------------------------------------------------

/// What a slice's label says (Vico's `fun interface PieValueFormatter`): [`ValuePieValueFormatter`] (the value), or
/// any closure `(context, value, index) -> text` (a `String`, an `AnnotatedString`).
pub trait PieValueFormatter {
    fn format(&self, context: &PieChartMeasuringContext, value: f32, index: i32) -> AnnotatedString;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(PieValueFormatter);

impl<F: Fn(&PieChartMeasuringContext, f32, i32) -> R, R: Into<AnnotatedString>> PieValueFormatter for F {
    fn format(&self, context: &PieChartMeasuringContext, value: f32, index: i32) -> AnnotatedString {
        self(context, value, index).into()
    }
}

/// The value, two decimals at most (Vico's `PieValueFormatter.Value`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ValuePieValueFormatter;

impl PieValueFormatter for ValuePieValueFormatter {
    fn format(&self, _: &PieChartMeasuringContext, value: f32, _: i32) -> AnnotatedString {
        let format = DecimalFormat {
            decimal_count: 2,
            decimal_separator: ".".into(),
            thousands_separator: String::new(),
            prefix: String::new(),
            suffix: String::new(),
        };
        AnnotatedString::from(format_value(f64::from(value), &format))
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl dyn PieValueFormatter {
    /// The value (Vico's `PieValueFormatter.Value`).
    pub const Value: ValuePieValueFormatter = ValuePieValueFormatter;
}
