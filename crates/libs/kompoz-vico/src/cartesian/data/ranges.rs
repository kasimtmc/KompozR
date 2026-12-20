use super::{CartesianChartModel, gcd_of};
use crate::cartesian::axis::AxisPositionVertical;
use crate::common::{ExtraStore, SameValue, interface_eq};
use kompoz_runtime::{KotlinProperties, named};
use std::rc::Rc;

/// The y-values drawn (Vico's `CartesianChartRanges.YRange`).
///
/// Kotlin: `CartesianChartRanges.YRange`
#[derive(Clone, Copy, PartialEq, Debug, Default, KotlinProperties)]
pub struct ChartYRange {
    pub min_y: f64,
    pub max_y: f64,
}

impl ChartYRange {
    /// Its extent.
    pub fn length(&self) -> f64 {
        self.max_y - self.min_y
    }

    /// Where `y` is from its bottom, 0, to its top, 1 (an empty range's values at its bottom).
    pub(crate) fn fraction(&self, y: f64) -> f32 {
        self.share(y - self.min_y)
    }

    /// The part of it `length` is.
    pub(crate) fn share(&self, length: f64) -> f32 {
        if self.length() == 0.0 { 0.0 } else { (length / self.length()) as f32 }
    }

    fn union(self, o: ChartYRange) -> ChartYRange {
        ChartYRange { min_y: self.min_y.min(o.min_y), max_y: self.max_y.max(o.max_y) }
    }
}

/// The values a chart draws (Vico's `CartesianChartRanges`): x from `min_x` to `max_x`, `x_step` apart; y for each
/// vertical axis.
#[derive(Clone, PartialEq, Debug, KotlinProperties)]
pub struct CartesianChartRanges {
    pub min_x: f64,
    pub max_x: f64,
    pub x_step: f64,
    #[kotlin(skip)]
    pub(crate) y: Option<ChartYRange>,
    #[kotlin(skip)]
    pub(crate) start_y: Option<ChartYRange>,
    #[kotlin(skip)]
    pub(crate) end_y: Option<ChartYRange>,
}

impl Default for CartesianChartRanges {
    fn default() -> Self {
        CartesianChartRanges { min_x: 0.0, max_x: 0.0, x_step: 1.0, y: None, start_y: None, end_y: None }
    }
}

impl CartesianChartRanges {
    /// The x-values' extent.
    pub fn x_length(&self) -> f64 {
        self.max_x - self.min_x
    }

    /// The y-values drawn by the layers of a vertical axis; every layer's where it has none of its own, or for no
    /// axis.
    pub fn get_y_range(&self, axis_position: Option<AxisPositionVertical>) -> ChartYRange {
        match axis_position {
            Some(AxisPositionVertical::Start) => self.start_y,
            Some(AxisPositionVertical::End) => self.end_y,
            None => None,
        }
        .or(self.y)
        .unwrap_or_default()
    }

    /// Widens them to a layer's values (Vico's `tryUpdate`).
    pub fn try_update(
        &mut self,
        min_x: f64,
        max_x: f64,
        min_y: f64,
        max_y: f64,
        axis_position: Option<AxisPositionVertical>,
    ) {
        let first = self.y.is_none();
        self.min_x = if first { min_x } else { self.min_x.min(min_x) };
        self.max_x = if first { max_x } else { self.max_x.max(max_x) };
        let y = ChartYRange { min_y, max_y };
        let widen = |r: &mut Option<ChartYRange>| *r = Some(r.map_or(y, |r| r.union(y)));
        widen(&mut self.y);
        match axis_position {
            Some(AxisPositionVertical::Start) => widen(&mut self.start_y),
            Some(AxisPositionVertical::End) => widen(&mut self.end_y),
            None => {}
        }
    }

    /// The step the x-values have by default: the greatest common divisor of the differences between them, and of
    /// how far the first is from `min_x`.
    pub(crate) fn default_x_step(model: &CartesianChartModel, min_x: f64) -> f64 {
        let gcd = model.get_x_delta_gcd();
        let offset = (model.min_x() - min_x).abs();
        if offset == 0.0 { gcd } else { gcd_of(gcd, offset) }
    }
}

/// How the values a layer draws come from its data's (Vico's `CartesianLayerRangeProvider`): rounded, with 0 in
/// them ([`auto_range_provider`]), some of them fixed ([`fixed_range_provider`]), its data's own
/// ([`IntrinsicRangeProvider`]), or an app's own, what it doesn't give as a fixed provider without values.
pub trait CartesianLayerRangeProvider {
    fn get_min_x(&self, min_x: f64, max_x: f64, extra_store: &ExtraStore) -> f64 {
        let _ = (max_x, extra_store);
        min_x
    }
    fn get_max_x(&self, min_x: f64, max_x: f64, extra_store: &ExtraStore) -> f64 {
        let _ = (min_x, extra_store);
        max_x
    }
    fn get_min_y(&self, min_y: f64, max_y: f64, extra_store: &ExtraStore) -> f64 {
        let _ = (max_y, extra_store);
        min_y.min(0.0)
    }
    fn get_max_y(&self, min_y: f64, max_y: f64, extra_store: &ExtraStore) -> f64 {
        let _ = extra_store;
        if min_y == 0.0 && max_y == 0.0 { 1.0 } else { max_y.max(0.0) }
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CartesianLayerRangeProvider);

/// `v` away from zero to a tenth of the magnitude of the larger of the two.
fn round_out(v: f64, other: f64) -> f64 {
    let base = 10f64.powf(v.abs().max(other.abs()).log10().floor() - 1.0);
    // (a value that is a multiple already stays: 0.3 / 0.01 is a little over 30)
    let steps = v.abs() / base;
    let steps = if (steps - steps.round()).abs() < 1e-9 * steps { steps.round() } else { steps.ceil() };
    if v < 0.0 { -steps * base } else { steps * base }
}

#[derive(PartialEq)]
struct AutoRangeProvider;

impl CartesianLayerRangeProvider for AutoRangeProvider {
    fn get_min_y(&self, min_y: f64, max_y: f64, _: &ExtraStore) -> f64 {
        if min_y >= 0.0 { 0.0 } else { round_out(min_y, max_y) }
    }
    fn get_max_y(&self, min_y: f64, max_y: f64, _: &ExtraStore) -> f64 {
        if min_y == 0.0 && max_y == 0.0 {
            1.0
        } else if max_y <= 0.0 {
            0.0
        } else {
            round_out(max_y, min_y)
        }
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// The data's x-values; its y-values rounded, with 0 in them (Vico's `CartesianLayerRangeProvider.auto`, the
/// default).
///
/// Kotlin: `CartesianLayerRangeProvider.auto()`
pub fn auto_range_provider() -> Rc<dyn CartesianLayerRangeProvider> {
    Rc::new(AutoRangeProvider)
}

#[derive(PartialEq)]
struct FixedRangeProvider {
    min_x: Option<f64>,
    max_x: Option<f64>,
    min_y: Option<f64>,
    max_y: Option<f64>,
}

/// What a provider gives without a word.
struct DefaultRangeProvider;
impl CartesianLayerRangeProvider for DefaultRangeProvider {}

impl CartesianLayerRangeProvider for FixedRangeProvider {
    fn get_min_x(&self, min_x: f64, _: f64, _: &ExtraStore) -> f64 {
        self.min_x.unwrap_or(min_x)
    }
    fn get_max_x(&self, _: f64, max_x: f64, _: &ExtraStore) -> f64 {
        self.max_x.unwrap_or(max_x)
    }
    fn get_min_y(&self, min_y: f64, max_y: f64, extra_store: &ExtraStore) -> f64 {
        self.min_y.unwrap_or_else(|| DefaultRangeProvider.get_min_y(min_y, max_y, extra_store))
    }
    fn get_max_y(&self, min_y: f64, max_y: f64, extra_store: &ExtraStore) -> f64 {
        self.max_y.unwrap_or_else(|| DefaultRangeProvider.get_max_y(min_y, max_y, extra_store))
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// The values given, the data's for the others, its y-values with 0 in them (Vico's
/// `CartesianLayerRangeProvider.fixed`).
///
/// Kotlin: `CartesianLayerRangeProvider.fixed(minX: Double? = null, maxX: Double? = null, minY: Double? = null, maxY: Double? = null)`
#[named]
pub fn fixed_range_provider(
    #[default(None)] min_x: Option<f64>,
    #[default(None)] max_x: Option<f64>,
    #[default(None)] min_y: Option<f64>,
    #[default(None)] max_y: Option<f64>,
) -> Rc<dyn CartesianLayerRangeProvider> {
    Rc::new(FixedRangeProvider { min_x, max_x, min_y, max_y })
}

/// The data's own values, as they are (Vico's `CartesianLayerRangeProvider.Intrinsic`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct IntrinsicRangeProvider;

impl CartesianLayerRangeProvider for IntrinsicRangeProvider {
    fn get_min_y(&self, min_y: f64, _: f64, _: &ExtraStore) -> f64 {
        min_y
    }
    fn get_max_y(&self, _: f64, max_y: f64, _: &ExtraStore) -> f64 {
        max_y
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

impl dyn CartesianLayerRangeProvider {
    pub const Intrinsic: IntrinsicRangeProvider = IntrinsicRangeProvider;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn y(p: &dyn CartesianLayerRangeProvider, min_y: f64, max_y: f64) -> (f64, f64) {
        let extras = ExtraStore::new();
        (p.get_min_y(min_y, max_y, &extras), p.get_max_y(min_y, max_y, &extras))
    }

    #[test]
    fn auto_rounds_out_with_zero() {
        let auto = auto_range_provider();
        assert_eq!(y(&*auto, 0.0, 0.0), (0.0, 1.0));
        assert_eq!(y(&*auto, 3.0, 15.0), (0.0, 15.0));
        assert_eq!(y(&*auto, 3.0, 153.0), (0.0, 160.0));
        assert_eq!(y(&*auto, -153.0, -3.0), (-160.0, 0.0));
        assert_eq!(y(&*auto, -4.2, 153.0), (-10.0, 160.0));
        assert!((y(&*auto, 0.1, 0.3).1 - 0.3).abs() < 1e-12);
    }

    #[test]
    fn fixed_and_intrinsic() {
        let fixed = kompoz_runtime::named_args!(fixed_range_provider(max_y = Some(100.0)));
        assert_eq!(y(&*fixed, 3.0, 15.0), (0.0, 100.0));
        assert_eq!(y(&*fixed, -3.0, 15.0), (-3.0, 100.0));
        assert_eq!(y(&IntrinsicRangeProvider, 3.0, 15.0), (3.0, 15.0));
        assert!(*auto_range_provider() == *auto_range_provider() && *fixed != *auto_range_provider());
    }

    #[test]
    fn ranges_by_axis() {
        let mut r = CartesianChartRanges::default();
        r.try_update(0.0, 4.0, 0.0, 10.0, Some(AxisPositionVertical::Start));
        r.try_update(2.0, 6.0, -5.0, 3.0, Some(AxisPositionVertical::End));
        assert_eq!((r.min_x, r.max_x), (0.0, 6.0));
        let of = |p| (r.get_y_range(p).min_y, r.get_y_range(p).max_y);
        assert_eq!(of(Some(AxisPositionVertical::Start)), (0.0, 10.0));
        assert_eq!(of(Some(AxisPositionVertical::End)), (-5.0, 3.0));
        assert_eq!(of(None), (-5.0, 10.0));
    }
}
