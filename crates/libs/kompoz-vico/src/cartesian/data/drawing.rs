//! Drawing models (Vico's `CartesianLayerDrawingModel`s and their interpolators): what a layer draws of its data, as
//! fractions of the layers' height, between which a change of the data is animated.

use super::SeriesKey;
use crate::common::SameValue;
use std::cell::RefCell;
use std::fmt;

/// A series' drawing entries by x, in order of x.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct DrawingEntries<E> {
    entries: Vec<(f64, E)>,
}

impl<E> DrawingEntries<E> {
    /// Entries in any order.
    pub fn new(mut entries: Vec<(f64, E)>) -> DrawingEntries<E> {
        entries.sort_by(|a, b| a.0.total_cmp(&b.0));
        DrawingEntries { entries }
    }

    /// The entry at `x`.
    pub fn get(&self, x: f64) -> Option<&E> {
        let i = self.entries.binary_search_by(|e| e.0.total_cmp(&(x + 0.0))).ok()?;
        Some(&self.entries[i].1)
    }

    pub fn iter(&self) -> impl Iterator<Item = &(f64, E)> {
        self.entries.iter()
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A line's point (Vico's `LineCartesianLayerDrawingModel.Entry`): its y, a fraction of the height from the bottom.
///
/// Kotlin: `LineCartesianLayerDrawingModel.Entry`
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct LineCartesianLayerDrawingModelEntry {
    pub y: f32,
}

/// What a line layer draws (Vico's `LineCartesianLayerDrawingModel`): each series' points, how opaque the layer is,
/// how much of it is swept in.
#[derive(Clone, PartialEq, Debug)]
pub struct LineCartesianLayerDrawingModel {
    pub entries: Vec<DrawingEntries<LineCartesianLayerDrawingModelEntry>>,
    pub series_keys: Vec<SeriesKey>,
    pub opacity: f32,
    pub sweep_fraction: f32,
}

/// A column (Vico's `ColumnCartesianLayerDrawingModel.Entry`): its height, a fraction of the layers'.
///
/// Kotlin: `ColumnCartesianLayerDrawingModel.Entry`
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ColumnCartesianLayerDrawingModelEntry {
    pub height: f32,
}

/// What a column layer draws (Vico's `ColumnCartesianLayerDrawingModel`).
#[derive(Clone, PartialEq, Debug)]
pub struct ColumnCartesianLayerDrawingModel {
    pub entries: Vec<DrawingEntries<ColumnCartesianLayerDrawingModelEntry>>,
    pub series_keys: Vec<SeriesKey>,
    pub opacity: f32,
}

/// A candle (Vico's `CandlestickCartesianLayerDrawingModel.Entry`): its body's and wicks' ends, fractions of the
/// height from the bottom.
///
/// Kotlin: `CandlestickCartesianLayerDrawingModel.Entry`
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct CandlestickCartesianLayerDrawingModelEntry {
    pub body_bottom_y: f32,
    pub body_top_y: f32,
    pub bottom_wick_y: f32,
    pub top_wick_y: f32,
}

/// What a candlestick layer draws (Vico's `CandlestickCartesianLayerDrawingModel`).
#[derive(Clone, PartialEq, Debug)]
pub struct CandlestickCartesianLayerDrawingModel {
    pub entries: DrawingEntries<CandlestickCartesianLayerDrawingModelEntry>,
    pub model_key: SeriesKey,
    pub opacity: f32,
}

fn lerp(a: f32, b: f32, fraction: f32) -> f32 {
    a + (b - a) * fraction
}

/// What finds the drawing models between the one drawn and the one of new data (Vico's
/// `CartesianLayerDrawingModelInterpolator`): [`line_drawing_model_interpolator`],
/// [`column_drawing_model_interpolator`], [`candlestick_drawing_model_interpolator`], or an app's own.
///
/// Kotlin: `CartesianLayerDrawingModelInterpolator`
pub trait CartesianLayerDrawingModelInterpolator<R> {
    /// The model drawn (none: nothing yet) and the new data's (none: no data).
    fn set_models(&self, old: Option<R>, new: Option<R>);
    /// The model `fraction` of the way (none: nothing is drawn of it).
    fn transform(&self, fraction: f32) -> Option<R>;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

impl<R> PartialEq for dyn CartesianLayerDrawingModelInterpolator<R> {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::addr_eq(self, other) || crate::common::same(self.__same(), other.__same())
    }
}

impl<R> fmt::Debug for dyn CartesianLayerDrawingModelInterpolator<R> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("CartesianLayerDrawingModelInterpolator")
    }
}

/// The models an interpolator is between.
struct Models<R>(RefCell<(Option<R>, Option<R>)>);

impl<R> Default for Models<R> {
    fn default() -> Self {
        Models(RefCell::new((None, None)))
    }
}

/// Each new series' entries from the old series of its key's (none for a new series or x).
fn by_key<'a, E: Copy>(
    old: Option<(&'a [SeriesKey], &'a [DrawingEntries<E>])>,
    key: &SeriesKey,
) -> Option<&'a DrawingEntries<E>> {
    let (keys, entries) = old?;
    keys.iter().position(|k| k == key).map(|i| &entries[i])
}

/// Lines between their models (Vico's `LineCartesianLayerDrawingModelInterpolator`): each point from its y before (0
/// where it is new); the layer fades in where there was none, or (`sweep`) is swept in from the start.
pub struct LineDrawingModelInterpolator {
    sweep: bool,
    models: Models<LineCartesianLayerDrawingModel>,
}

impl PartialEq for LineDrawingModelInterpolator {
    fn eq(&self, o: &Self) -> bool {
        self.sweep == o.sweep
    }
}

impl CartesianLayerDrawingModelInterpolator<LineCartesianLayerDrawingModel> for LineDrawingModelInterpolator {
    fn set_models(&self, old: Option<LineCartesianLayerDrawingModel>, new: Option<LineCartesianLayerDrawingModel>) {
        *self.models.0.borrow_mut() = (old, new);
    }
    fn transform(&self, fraction: f32) -> Option<LineCartesianLayerDrawingModel> {
        let models = self.models.0.borrow();
        let (old, new) = (&models.0, models.1.as_ref()?);
        let swept = self.sweep && old.is_none();
        let old_entries = old.as_ref().map(|o| (&o.series_keys[..], &o.entries[..]));
        let entries = new
            .series_keys
            .iter()
            .zip(&new.entries)
            .map(|(key, entries)| {
                let before = by_key(old_entries, key);
                let entries = entries.iter().map(|&(x, e)| {
                    let from = if swept { e.y } else { before.and_then(|b| b.get(x)).map_or(0.0, |b| b.y) };
                    (x, LineCartesianLayerDrawingModelEntry { y: lerp(from, e.y, fraction) })
                });
                DrawingEntries { entries: entries.collect() }
            })
            .collect();
        let opacity_from = if swept { new.opacity } else { old.as_ref().map_or(0.0, |o| o.opacity) };
        let sweep_from = if swept { 0.0 } else { old.as_ref().map_or(1.0, |o| o.sweep_fraction) };
        Some(LineCartesianLayerDrawingModel {
            entries,
            series_keys: new.series_keys.clone(),
            opacity: lerp(opacity_from, new.opacity, fraction),
            sweep_fraction: lerp(sweep_from, new.sweep_fraction, fraction),
        })
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Lines' interpolator (Vico's `CartesianLayerDrawingModelInterpolator.line`).
///
/// Kotlin: `CartesianLayerDrawingModelInterpolator.line(sweep: Boolean = false)`
#[kompoz_runtime::named]
pub fn line_drawing_model_interpolator(
    #[default(false)] sweep: bool,
) -> std::rc::Rc<dyn CartesianLayerDrawingModelInterpolator<LineCartesianLayerDrawingModel>> {
    std::rc::Rc::new(LineDrawingModelInterpolator { sweep, models: Models::default() })
}

/// Columns between their models (Vico's `ColumnCartesianLayerDrawingModelInterpolator`): each from its height before
/// (0 where it is new); the layer fades in where there was none.
#[derive(Default)]
pub struct ColumnDrawingModelInterpolator {
    models: Models<ColumnCartesianLayerDrawingModel>,
}

impl PartialEq for ColumnDrawingModelInterpolator {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl CartesianLayerDrawingModelInterpolator<ColumnCartesianLayerDrawingModel> for ColumnDrawingModelInterpolator {
    fn set_models(&self, old: Option<ColumnCartesianLayerDrawingModel>, new: Option<ColumnCartesianLayerDrawingModel>) {
        *self.models.0.borrow_mut() = (old, new);
    }
    fn transform(&self, fraction: f32) -> Option<ColumnCartesianLayerDrawingModel> {
        let models = self.models.0.borrow();
        let (old, new) = (&models.0, models.1.as_ref()?);
        let old_entries = old.as_ref().map(|o| (&o.series_keys[..], &o.entries[..]));
        let entries = new
            .series_keys
            .iter()
            .zip(&new.entries)
            .map(|(key, entries)| {
                let before = by_key(old_entries, key);
                let entries = entries.iter().map(|&(x, e)| {
                    let from = before.and_then(|b| b.get(x)).map_or(0.0, |b| b.height);
                    (x, ColumnCartesianLayerDrawingModelEntry { height: lerp(from, e.height, fraction) })
                });
                DrawingEntries { entries: entries.collect() }
            })
            .collect();
        Some(ColumnCartesianLayerDrawingModel {
            entries,
            series_keys: new.series_keys.clone(),
            opacity: lerp(old.as_ref().map_or(0.0, |o| o.opacity), new.opacity, fraction),
        })
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Columns' interpolator (Vico's `CartesianLayerDrawingModelInterpolator.column`).
///
/// Kotlin: `CartesianLayerDrawingModelInterpolator.column()`
pub fn column_drawing_model_interpolator()
-> std::rc::Rc<dyn CartesianLayerDrawingModelInterpolator<ColumnCartesianLayerDrawingModel>> {
    std::rc::Rc::new(ColumnDrawingModelInterpolator::default())
}

/// Candles between their models (Vico's `CandlestickCartesianLayerDrawingModelInterpolator`): each from where it was
/// (from 0 where it is new); the layer fades in where there was none.
#[derive(Default)]
pub struct CandlestickDrawingModelInterpolator {
    models: Models<CandlestickCartesianLayerDrawingModel>,
}

impl PartialEq for CandlestickDrawingModelInterpolator {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl CartesianLayerDrawingModelInterpolator<CandlestickCartesianLayerDrawingModel>
    for CandlestickDrawingModelInterpolator
{
    fn set_models(
        &self,
        old: Option<CandlestickCartesianLayerDrawingModel>,
        new: Option<CandlestickCartesianLayerDrawingModel>,
    ) {
        *self.models.0.borrow_mut() = (old, new);
    }
    fn transform(&self, fraction: f32) -> Option<CandlestickCartesianLayerDrawingModel> {
        let models = self.models.0.borrow();
        let (old, new) = (&models.0, models.1.as_ref()?);
        let before = old.as_ref().filter(|o| o.model_key == new.model_key).map(|o| &o.entries);
        let zero = CandlestickCartesianLayerDrawingModelEntry {
            body_bottom_y: 0.0,
            body_top_y: 0.0,
            bottom_wick_y: 0.0,
            top_wick_y: 0.0,
        };
        let entries = new.entries.iter().map(|&(x, e)| {
            let from = before.and_then(|b| b.get(x)).copied().unwrap_or(zero);
            let entry = CandlestickCartesianLayerDrawingModelEntry {
                body_bottom_y: lerp(from.body_bottom_y, e.body_bottom_y, fraction),
                body_top_y: lerp(from.body_top_y, e.body_top_y, fraction),
                bottom_wick_y: lerp(from.bottom_wick_y, e.bottom_wick_y, fraction),
                top_wick_y: lerp(from.top_wick_y, e.top_wick_y, fraction),
            };
            (x, entry)
        });
        Some(CandlestickCartesianLayerDrawingModel {
            entries: DrawingEntries { entries: entries.collect() },
            model_key: new.model_key.clone(),
            opacity: lerp(old.as_ref().map_or(0.0, |o| o.opacity), new.opacity, fraction),
        })
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Candles' interpolator (Vico's `CartesianLayerDrawingModelInterpolator.candlestick`).
///
/// Kotlin: `CartesianLayerDrawingModelInterpolator.candlestick()`
pub fn candlestick_drawing_model_interpolator()
-> std::rc::Rc<dyn CartesianLayerDrawingModelInterpolator<CandlestickCartesianLayerDrawingModel>> {
    std::rc::Rc::new(CandlestickDrawingModelInterpolator::default())
}
