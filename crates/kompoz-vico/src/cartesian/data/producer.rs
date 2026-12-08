use super::{
    CartesianChartModel, CartesianLayerModel, ColumnCartesianLayerModel, LineCartesianLayerModel, SeriesModelScope,
};
use crate::common::ExtraStore;
use kompoz_runtime::{MutableState, mutable_state_of};
use std::fmt;
use std::sync::Arc;

/// What gives a chart its data (Vico's `CartesianChartModelProducer`): each transaction the whole of it, shown by the
/// [`CartesianChartHost`](crate::CartesianChartHost)s it is given to. Clones are the same producer; transactions may
/// run on any thread.
#[derive(Clone)]
pub struct CartesianChartModelProducer {
    model: MutableState<Option<CartesianChartModel>>,
}

impl PartialEq for CartesianChartModelProducer {
    fn eq(&self, other: &Self) -> bool {
        self.model == other.model
    }
}

impl fmt::Debug for CartesianChartModelProducer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CartesianChartModelProducer")
    }
}

impl Default for CartesianChartModelProducer {
    fn default() -> Self {
        CartesianChartModelProducer::new()
    }
}

impl CartesianChartModelProducer {
    /// One without data.
    ///
    /// Kotlin: `CartesianChartModelProducer()`
    pub fn new() -> CartesianChartModelProducer {
        CartesianChartModelProducer { model: mutable_state_of(None) }
    }

    /// Replaces the data by what `block` adds (Vico's `runTransaction`); without a layer's data, the chart shows its
    /// placeholder. The same data again changes nothing.
    pub async fn run_transaction(&self, block: impl FnOnce(&mut CartesianChartModelTransaction)) {
        self.transact(block);
    }

    /// [`run_transaction`](Self::run_transaction) for plain code (a first frame with its data: nothing in it
    /// suspends).
    pub fn transact(&self, block: impl FnOnce(&mut CartesianChartModelTransaction)) {
        let mut transaction = CartesianChartModelTransaction { models: Vec::new(), extra_store: ExtraStore::new() };
        block(&mut transaction);
        let CartesianChartModelTransaction { models, extra_store } = transaction;
        self.model.set((!models.is_empty()).then(|| CartesianChartModel::new(models, extra_store)));
    }

    /// The data now. Observable.
    pub fn model(&self) -> Option<CartesianChartModel> {
        self.model.get()
    }
}

/// What a transaction adds (Vico's `CartesianChartModelProducer.Transaction`): the layers' models, in the order of
/// the layers of their kind, and extras.
///
/// Kotlin: `CartesianChartModelProducer.Transaction`
pub struct CartesianChartModelTransaction {
    models: Vec<Arc<dyn CartesianLayerModel>>,
    extra_store: ExtraStore,
}

impl CartesianChartModelTransaction {
    /// Adds a layer's data.
    pub fn add(&mut self, model: Arc<dyn CartesianLayerModel>) {
        self.models.push(model);
    }

    /// Adds a line layer's data (Vico's `lineModel { series(…) }`).
    #[track_caller]
    pub fn line_model(&mut self, block: impl FnOnce(&mut SeriesModelScope)) {
        self.add(Arc::new(LineCartesianLayerModel::build(block)));
    }

    /// [`line_model`](Self::line_model) by its name before Vico 3.2.
    #[track_caller]
    pub fn line_series(&mut self, block: impl FnOnce(&mut SeriesModelScope)) {
        self.line_model(block);
    }

    /// Adds a column layer's data (Vico's `columnModel { series(…) }`).
    #[track_caller]
    pub fn column_model(&mut self, block: impl FnOnce(&mut SeriesModelScope)) {
        self.add(Arc::new(ColumnCartesianLayerModel::build(block)));
    }

    /// [`column_model`](Self::column_model) by its name before Vico 3.2.
    #[track_caller]
    pub fn column_series(&mut self, block: impl FnOnce(&mut SeriesModelScope)) {
        self.column_model(block);
    }

    /// Values kept beside the data (Vico's `extras { it[key] = value }`).
    pub fn extras(&mut self, block: impl FnOnce(&mut ExtraStore)) {
        block(&mut self.extra_store);
    }
}
