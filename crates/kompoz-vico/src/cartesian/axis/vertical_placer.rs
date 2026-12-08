//! Which y-values a vertical axis labels.

use super::AxisPositionVertical;
use crate::cartesian::context::{CartesianDrawingContext, CartesianMeasuringContext};
use crate::cartesian::data::ChartYRange;
use crate::common::{ExtraLambda, ExtraStore, PositionVertical, SameValue, extra_lambda, interface_eq};
use kompoz_runtime::named;
use std::rc::Rc;

/// Which y-values a vertical axis labels, ticks and draws guidelines at (Vico's `VerticalAxis.ItemPlacer`): some
/// distance apart ([`step_item_placer`]), so many ([`count_item_placer`]), or an app's own.
///
/// Kotlin: `VerticalAxis.ItemPlacer`
pub trait VerticalAxisItemPlacer {
    /// Whether the lines at the greatest y are over it, the others under theirs.
    fn get_shift_top_lines(&self, context: &CartesianDrawingContext<'_, '_>) -> bool {
        let _ = context;
        true
    }
    /// The y-values labeled.
    fn get_label_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        axis_height: f32,
        max_label_height: f32,
        position: AxisPositionVertical,
    ) -> Vec<f64>;
    /// Those whose labels' widths make the axis's.
    fn get_width_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        axis_height: f32,
        max_label_height: f32,
        position: AxisPositionVertical,
    ) -> Vec<f64>;
    /// Those whose labels' heights say how many fit.
    fn get_height_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        position: AxisPositionVertical,
    ) -> Vec<f64>;
    /// The guidelines' y-values, where they aren't the labels'.
    fn get_line_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        axis_height: f32,
        max_label_height: f32,
        position: AxisPositionVertical,
    ) -> Option<Vec<f64>> {
        let _ = (context, axis_height, max_label_height, position);
        None
    }
    /// The room needed over the layers.
    fn get_top_layer_margin(
        &self,
        context: &CartesianMeasuringContext,
        vertical_label_position: PositionVertical,
        max_label_height: f32,
        max_line_thickness: f32,
    ) -> f32;
    /// The room needed under them.
    fn get_bottom_layer_margin(
        &self,
        context: &CartesianMeasuringContext,
        vertical_label_position: PositionVertical,
        max_label_height: f32,
        max_line_thickness: f32,
    ) -> f32;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(VerticalAxisItemPlacer);

fn top_margin(shift_top_lines: bool, position: PositionVertical, label_height: f32, line_thickness: f32) -> f32 {
    let shifted = if shift_top_lines { line_thickness } else { -line_thickness };
    match position {
        PositionVertical::Top => label_height + shifted / 2.0,
        PositionVertical::Center => (label_height.max(line_thickness) + shifted) / 2.0,
        PositionVertical::Bottom => shifted.max(0.0),
    }
}

fn bottom_margin(position: PositionVertical, label_height: f32, line_thickness: f32) -> f32 {
    match position {
        PositionVertical::Top => line_thickness,
        PositionVertical::Center => (label_height.max(line_thickness) + line_thickness) / 2.0,
        PositionVertical::Bottom => label_height + line_thickness / 2.0,
    }
}

fn height_measurement_values(r: ChartYRange) -> Vec<f64> {
    vec![r.min_y, (r.min_y + r.max_y) / 2.0, r.max_y]
}

/// `v`, a whole number where only rounding keeps it from one (0.3 / 0.1).
fn whole(v: f64) -> f64 {
    if (v - v.round()).abs() <= 1e-9 * v.abs() { v.round() } else { v }
}

// ---- A step apart ----------------------------------------------------------------------------------------------------

#[derive(PartialEq)]
struct StepItemPlacer {
    step: ExtraLambda<Option<f64>>,
    shift_top_lines: bool,
}

/// The smallest divisor of `n` (not `n` itself) that is at least `min`.
fn divisor_from(n: u64, min: f64) -> Option<u64> {
    let mut found: Option<u64> = None;
    let mut consider = |d: u64| {
        if d != n && d as f64 >= min && found.is_none_or(|f| d < f) {
            found = Some(d);
        }
    };
    let mut d = 1;
    while d * d <= n {
        if n.is_multiple_of(d) {
            consider(d);
            consider(n / d);
        }
        d += 1;
    }
    found
}

/// The values over `min_y` to `max_y` (neither under 0), as far apart as `step` or the labels say, in `height` px.
fn steps(step: Option<f64>, min_y: f64, max_y: f64, height: f32, label_height: f32) -> Vec<f64> {
    let length = max_y - min_y;
    if length.is_nan() || length <= 0.0 {
        return Vec::new();
    }
    let base = step.unwrap_or_else(|| 10f64.powf(max_y.log10().floor() - 1.0));
    // (without labels, no closer than the pixels)
    let min_step = length / f64::from(height / label_height.max(1.0)).floor();
    let count = whole(length / base);
    let min_count = whole(min_step / base);
    let divisor =
        (count.fract() == 0.0 && (1.0..1e9).contains(&count)).then(|| divisor_from(count as u64, min_count)).flatten();
    let step = base * divisor.map_or_else(|| min_count.ceil().max(1.0), |d| d as f64);
    let n = whole(length / step).floor();
    (1..=n as u64)
        .map(|i| if i as f64 * step >= length * (1.0 - 1e-9) { max_y } else { min_y + i as f64 * step })
        .collect()
}

impl StepItemPlacer {
    #[track_caller]
    fn values(&self, extras: &ExtraStore, r: ChartYRange, height: f32, label_height: f32) -> Vec<f64> {
        let step = (self.step.f)(extras);
        assert!(
            step.is_none_or(|s| s > 0.0),
            "kompoz: VerticalAxis.ItemPlacer.step: `step` must return a positive value"
        );
        let negative = |values: Vec<f64>| values.into_iter().map(|v| -v).collect::<Vec<_>>();
        if r.min_y >= 0.0 {
            let mut values = steps(step, r.min_y, r.max_y, height, label_height);
            values.push(r.min_y);
            values
        } else if r.max_y <= 0.0 {
            let mut values = negative(steps(step, -r.max_y, -r.min_y, height, label_height));
            values.push(r.max_y);
            values
        } else {
            let mut values = steps(step, 0.0, r.max_y, r.share(r.max_y) * height, label_height);
            values.extend(negative(steps(step, 0.0, -r.min_y, r.share(-r.min_y) * height, label_height)));
            values.push(0.0);
            values
        }
    }
}

impl VerticalAxisItemPlacer for StepItemPlacer {
    fn get_shift_top_lines(&self, _: &CartesianDrawingContext<'_, '_>) -> bool {
        self.shift_top_lines
    }
    fn get_label_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        axis_height: f32,
        max_label_height: f32,
        position: AxisPositionVertical,
    ) -> Vec<f64> {
        self.get_width_measurement_label_values(context, axis_height, max_label_height, position)
    }
    fn get_width_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        axis_height: f32,
        max_label_height: f32,
        position: AxisPositionVertical,
    ) -> Vec<f64> {
        self.values(&context.extra_store, context.ranges.get_y_range(Some(position)), axis_height, max_label_height)
    }
    fn get_height_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        position: AxisPositionVertical,
    ) -> Vec<f64> {
        height_measurement_values(context.ranges.get_y_range(Some(position)))
    }
    fn get_top_layer_margin(
        &self,
        _: &CartesianMeasuringContext,
        vertical_label_position: PositionVertical,
        max_label_height: f32,
        max_line_thickness: f32,
    ) -> f32 {
        top_margin(self.shift_top_lines, vertical_label_position, max_label_height, max_line_thickness)
    }
    fn get_bottom_layer_margin(
        &self,
        _: &CartesianMeasuringContext,
        vertical_label_position: PositionVertical,
        max_label_height: f32,
        max_line_thickness: f32,
    ) -> f32 {
        bottom_margin(vertical_label_position, max_label_height, max_line_thickness)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Labels multiples of `step` apart, the fewest steps that leave them room (Vico's `VerticalAxis.ItemPlacer.step`, the
/// default); `None`: a tenth of the values' magnitude.
///
/// Kotlin: `VerticalAxis.ItemPlacer.step(step: (ExtraStore) -> Double? = { null }, shiftTopLines: Boolean = true)`
#[named]
pub fn step_item_placer(
    #[default(|_: &ExtraStore| None)] step: impl Fn(&ExtraStore) -> Option<f64> + 'static,
    #[default(true)] shift_top_lines: bool,
) -> Rc<dyn VerticalAxisItemPlacer> {
    Rc::new(StepItemPlacer { step: extra_lambda(step), shift_top_lines })
}

// ---- So many ---------------------------------------------------------------------------------------------------------

#[derive(PartialEq)]
struct CountItemPlacer {
    count: ExtraLambda<Option<i32>>,
    shift_top_lines: bool,
}

/// `n` values after `from`, the last one `to`.
fn divided(from: f64, to: f64, n: i32) -> impl Iterator<Item = f64> {
    (1..=n).map(move |i| if i == n { to } else { from + f64::from(i) * ((to - from) / f64::from(n)) })
}

/// The values of `requested` labels (none: as many as fit), 0 one of them where the range has it inside.
fn counted(requested: Option<i32>, r: ChartYRange, height: f32, label_height: f32) -> Vec<f64> {
    if requested == Some(0) {
        return Vec::new();
    }
    let mixed = r.min_y < 0.0 && r.max_y > 0.0;
    let mut values = vec![if mixed { 0.0 } else { r.min_y }];
    if requested == Some(1) || r.length() == 0.0 {
        return values;
    }
    if label_height == 0.0 {
        if mixed {
            values.push(r.min_y);
        }
        values.push(r.max_y);
        return values;
    }
    if !mixed {
        let fit = (height / label_height) as i32;
        values.extend(divided(r.min_y, r.max_y, requested.map_or(fit, |n| fit.min(n - 1))));
        return values;
    }
    // (over and under 0 by their heights; the one left over where it is sparser)
    let (top_height, bottom_height) = (r.share(r.max_y) * height, r.share(-r.min_y) * height);
    let (top_fit, bottom_fit) = (top_height / label_height, bottom_height / label_height);
    let cap = |fit: f32, part: f32| requested.map_or(fit, |n| fit.min((n - 1) as f32 * part / height)) as i32;
    let (mut top, mut bottom) = (cap(top_fit, top_height), cap(bottom_fit, bottom_height));
    if requested.is_none_or(|n| top + bottom + 1 < n) {
        let top_not_denser = top as f32 / top_height <= bottom as f32 / bottom_height;
        let (top_fillable, bottom_fillable) = (top_fit - top as f32 >= 1.0, bottom_fit - bottom as f32 >= 1.0);
        if top_fillable && (top_not_denser || !bottom_fillable) {
            top += 1;
        } else if bottom_fillable {
            bottom += 1;
        }
    }
    values.extend(divided(0.0, r.max_y, top));
    values.extend(divided(0.0, r.min_y, bottom));
    values
}

impl CountItemPlacer {
    #[track_caller]
    fn count(&self, extras: &ExtraStore) -> Option<i32> {
        let count = (self.count.f)(extras);
        assert!(
            count.is_none_or(|n| n >= 0),
            "kompoz: VerticalAxis.ItemPlacer.count: `count` must return a nonnegative value"
        );
        count
    }
}

impl VerticalAxisItemPlacer for CountItemPlacer {
    fn get_shift_top_lines(&self, _: &CartesianDrawingContext<'_, '_>) -> bool {
        self.shift_top_lines
    }
    fn get_label_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        axis_height: f32,
        max_label_height: f32,
        position: AxisPositionVertical,
    ) -> Vec<f64> {
        self.get_width_measurement_label_values(context, axis_height, max_label_height, position)
    }
    fn get_width_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        axis_height: f32,
        max_label_height: f32,
        position: AxisPositionVertical,
    ) -> Vec<f64> {
        let r = context.ranges.get_y_range(Some(position));
        counted(self.count(&context.extra_store), r, axis_height, max_label_height)
    }
    fn get_height_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        position: AxisPositionVertical,
    ) -> Vec<f64> {
        height_measurement_values(context.ranges.get_y_range(Some(position)))
    }
    fn get_top_layer_margin(
        &self,
        context: &CartesianMeasuringContext,
        vertical_label_position: PositionVertical,
        max_label_height: f32,
        max_line_thickness: f32,
    ) -> f32 {
        if self.count(&context.extra_store) == Some(0) {
            return 0.0;
        }
        top_margin(self.shift_top_lines, vertical_label_position, max_label_height, max_line_thickness)
    }
    fn get_bottom_layer_margin(
        &self,
        context: &CartesianMeasuringContext,
        vertical_label_position: PositionVertical,
        max_label_height: f32,
        max_line_thickness: f32,
    ) -> f32 {
        if self.count(&context.extra_store) == Some(0) {
            return 0.0;
        }
        bottom_margin(vertical_label_position, max_label_height, max_line_thickness)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// `count` labels at most, evenly apart (Vico's `VerticalAxis.ItemPlacer.count`); `None`: as many as fit.
///
/// Kotlin: `VerticalAxis.ItemPlacer.count(count: (ExtraStore) -> Int? = { null }, shiftTopLines: Boolean = true)`
#[named]
pub fn count_item_placer(
    #[default(|_: &ExtraStore| None)] count: impl Fn(&ExtraStore) -> Option<i32> + 'static,
    #[default(true)] shift_top_lines: bool,
) -> Rc<dyn VerticalAxisItemPlacer> {
    Rc::new(CountItemPlacer { count: extra_lambda(count), shift_top_lines })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn range(min_y: f64, max_y: f64) -> ChartYRange {
        ChartYRange { min_y, max_y }
    }

    fn sorted(mut v: Vec<f64>) -> Vec<f64> {
        v.sort_by(f64::total_cmp);
        v
    }

    fn step(requested: Option<f64>, r: ChartYRange, height: f32, label: f32) -> Vec<f64> {
        let placer = StepItemPlacer { step: extra_lambda(move |_| requested), shift_top_lines: true };
        sorted(placer.values(&ExtraStore::new(), r, height, label))
    }

    #[test]
    fn steps_leave_labels_room() {
        // (15 in steps of 1: 10 fit, the divisors 1, 3, 5 of 15)
        assert_eq!(step(None, range(0.0, 15.0), 100.0, 10.0), [0.0, 3.0, 6.0, 9.0, 12.0, 15.0]);
        assert_eq!(step(None, range(0.0, 15.0), 200.0, 10.0).len(), 16);
        assert_eq!(step(Some(5.0), range(0.0, 15.0), 200.0, 10.0), [0.0, 5.0, 10.0, 15.0]);
        // (17 is prime: every other one, none at the top)
        assert_eq!(step(None, range(0.0, 17.0), 100.0, 10.0).last(), Some(&16.0));
        // (0.3 / 0.1 is under 3)
        assert_eq!(step(Some(0.1), range(0.0, 0.3), 100.0, 10.0).last(), Some(&0.3));
        assert_eq!(step(None, range(0.0, 15.0), 5.0, 10.0), [0.0]);
    }

    #[test]
    fn steps_of_negative_values() {
        assert_eq!(step(None, range(-20.0, 0.0), 45.0, 10.0), [-20.0, -15.0, -10.0, -5.0, 0.0]);
        assert_eq!(step(Some(10.0), range(-10.0, 20.0), 90.0, 10.0), [-10.0, 0.0, 10.0, 20.0]);
        assert_eq!(step(None, range(0.0, 0.0), 90.0, 10.0), [0.0]);
    }

    #[test]
    fn steps_without_labels_end() {
        assert!(step(Some(1e-9), range(0.0, 1e9), 100.0, 0.0).len() <= 101);
    }

    #[test]
    fn counts() {
        assert_eq!(counted(Some(3), range(0.0, 10.0), 100.0, 10.0), [0.0, 5.0, 10.0]);
        assert_eq!(counted(None, range(0.0, 10.0), 50.0, 10.0).len(), 6);
        assert_eq!(counted(Some(0), range(0.0, 10.0), 50.0, 10.0), []);
        assert_eq!(counted(Some(1), range(2.0, 10.0), 50.0, 10.0), [2.0]);
        assert_eq!(sorted(counted(Some(4), range(-10.0, 20.0), 90.0, 10.0)), [-10.0, 0.0, 10.0, 20.0]);
        assert_eq!(sorted(counted(Some(9), range(-10.0, 20.0), 90.0, 0.0)), [-10.0, 0.0, 20.0]);
    }
}
