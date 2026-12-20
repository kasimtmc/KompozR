//! Which x-values a horizontal axis labels.

use crate::cartesian::context::{CartesianDrawingContext, CartesianLayerDimensions, CartesianMeasuringContext};
use crate::cartesian::data::CartesianChartRanges;
use crate::common::{ExtraLambda, ExtraStore, SameValue, extra_lambda, interface_eq};
use kompoz_runtime::named;
use std::ops::RangeInclusive;
use std::rc::Rc;

/// Which x-values a horizontal axis labels, ticks and draws guidelines at (Vico's `HorizontalAxis.ItemPlacer`): under
/// the data's ([`aligned_item_placer`]), the lines between them ([`segmented_item_placer`]), the ends
/// ([`extremes_item_placer`]), or an app's own.
///
/// Kotlin: `HorizontalAxis.ItemPlacer`
pub trait HorizontalAxisItemPlacer {
    /// Whether the lines at the content's ends are beyond it.
    fn get_shift_extreme_lines(&self, context: &CartesianDrawingContext<'_, '_>) -> bool {
        let _ = context;
        true
    }
    /// Whether the first and the last label are within the labels' ends, not centered there.
    fn get_shift_extreme_labels(&self, context: &CartesianMeasuringContext) -> bool {
        let _ = context;
        false
    }
    /// The first x-value labeled, where room is made for half its label.
    fn get_first_label_value(&self, context: &CartesianMeasuringContext, max_label_width: f32) -> Option<f64> {
        let _ = (context, max_label_width);
        None
    }
    /// The last x-value labeled, where room is made for half its label.
    fn get_last_label_value(&self, context: &CartesianMeasuringContext, max_label_width: f32) -> Option<f64> {
        let _ = (context, max_label_width);
        None
    }
    /// The x-values labeled.
    fn get_label_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        visible_x_range: RangeInclusive<f64>,
        full_x_range: RangeInclusive<f64>,
        max_label_width: f32,
    ) -> Vec<f64>;
    /// Those whose labels' widths say how many fit.
    fn get_width_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        full_x_range: RangeInclusive<f64>,
    ) -> Vec<f64>;
    /// Those whose labels' heights make the axis's.
    fn get_height_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        full_x_range: RangeInclusive<f64>,
        max_label_width: f32,
    ) -> Vec<f64>;
    /// The ticks' and guidelines' x-values, where they aren't the labels'.
    fn get_line_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        visible_x_range: RangeInclusive<f64>,
        full_x_range: RangeInclusive<f64>,
        max_label_width: f32,
    ) -> Option<Vec<f64>> {
        let _ = (context, visible_x_range, full_x_range, max_label_width);
        None
    }
    /// The room needed before the layers.
    fn get_start_layer_margin(
        &self,
        context: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        tick_thickness: f32,
        max_label_width: f32,
    ) -> f32;
    /// The room needed after them.
    fn get_end_layer_margin(
        &self,
        context: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        tick_thickness: f32,
        max_label_width: f32,
    ) -> f32;
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(HorizontalAxisItemPlacer);

/// The x-values whose labels are measured: the first, the last and the middle one.
fn measured_values(r: &CartesianChartRanges) -> Vec<f64> {
    let steps = (r.x_length() / r.x_step + 1e-9).floor();
    let mut values = vec![r.min_x];
    if steps >= 1.0 {
        values.push(r.min_x + steps * r.x_step);
    }
    if steps >= 2.0 {
        values.push(r.min_x + (steps / 2.0).round() * r.x_step);
    }
    values
}

/// The x-values `offset` steps from the first and then `spacing` steps apart, those in view and one more on each side;
/// with `ends`, those at the content's very ends too. None closer than a pixel.
fn values_in(
    r: &CartesianChartRanges,
    x_spacing: f32,
    visible: &RangeInclusive<f64>,
    full: &RangeInclusive<f64>,
    (offset, spacing): (i32, i32),
    ends: bool,
) -> Vec<f64> {
    let spacing = f64::from(spacing);
    let spacing = spacing * (1.0 / (f64::from(x_spacing) * spacing)).ceil().max(1.0);
    let offset = f64::from(offset);
    // (counted from the first x-value: no value is a sum of rounded ones)
    let steps_to = |x: f64| ((x - r.min_x) / r.x_step - offset) / spacing;
    let first = (steps_to(*visible.start()).ceil() - 1.0).max(0.0);
    let last = (steps_to(*visible.end()).floor() + 1.0).min((steps_to(r.max_x) + 1e-9).floor());
    let mut values = Vec::new();
    let mut i = first;
    while i <= last {
        let x = r.min_x + (offset + i * spacing) * r.x_step;
        let x = if (x - r.max_x).abs() < 1e-9 * r.x_step { r.max_x } else { x };
        if ends || (x != *full.start() && x != *full.end()) {
            values.push(x);
        }
        i += 1.0;
    }
    values
}

/// `spacing`, or the multiple of it that leaves labels `label_width` wide room.
fn fitting(spacing: i32, x_spacing: f32, label_width: f32) -> i32 {
    spacing.saturating_mul((label_width / (x_spacing * spacing as f32)).ceil().max(1.0) as i32)
}

fn extreme_margin(shift: bool, tick_thickness: f32) -> f32 {
    if shift { tick_thickness } else { tick_thickness / 2.0 }
}

// ---- Under the data --------------------------------------------------------------------------------------------------

#[derive(PartialEq)]
struct AlignedItemPlacer {
    spacing: ExtraLambda<i32>,
    offset: ExtraLambda<i32>,
    shift_extreme_lines: bool,
    add_extreme_label_padding: bool,
    shift_extreme_labels: bool,
}

impl AlignedItemPlacer {
    #[track_caller]
    fn spacing(&self, context: &CartesianMeasuringContext) -> i32 {
        let spacing = (self.spacing.f)(&context.extra_store);
        assert!(spacing > 0, "kompoz: HorizontalAxis.ItemPlacer.aligned: `spacing` must return a positive value");
        spacing
    }
    #[track_caller]
    fn offset(&self, context: &CartesianMeasuringContext) -> i32 {
        let offset = (self.offset.f)(&context.extra_store);
        assert!(offset >= 0, "kompoz: HorizontalAxis.ItemPlacer.aligned: `offset` must return a nonnegative value");
        offset
    }
}

impl HorizontalAxisItemPlacer for AlignedItemPlacer {
    fn get_shift_extreme_lines(&self, _: &CartesianDrawingContext<'_, '_>) -> bool {
        self.shift_extreme_lines
    }
    fn get_shift_extreme_labels(&self, _: &CartesianMeasuringContext) -> bool {
        self.shift_extreme_labels
    }
    fn get_first_label_value(&self, context: &CartesianMeasuringContext, _: f32) -> Option<f64> {
        let r = &context.ranges;
        self.add_extreme_label_padding.then(|| r.min_x + f64::from(self.offset(context)) * r.x_step)
    }
    fn get_last_label_value(&self, context: &CartesianMeasuringContext, _: f32) -> Option<f64> {
        let r = &context.ranges;
        self.add_extreme_label_padding.then(|| {
            let (offset, spacing) = (f64::from(self.offset(context)), f64::from(self.spacing(context)));
            let labels = ((r.x_length() / r.x_step - offset) / spacing + 1e-9).floor().max(0.0);
            (r.min_x + (offset + labels * spacing) * r.x_step).min(r.max_x)
        })
    }
    fn get_label_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        visible_x_range: RangeInclusive<f64>,
        full_x_range: RangeInclusive<f64>,
        max_label_width: f32,
    ) -> Vec<f64> {
        let (spacing, x_spacing) = (self.spacing(context), context.layer_dimensions.x_spacing);
        let placed = (self.offset(context), fitting(spacing, x_spacing, max_label_width));
        let ends = self.shift_extreme_labels;
        values_in(&context.ranges, x_spacing, &visible_x_range, &full_x_range, placed, ends)
    }
    fn get_width_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        _: RangeInclusive<f64>,
    ) -> Vec<f64> {
        // (without scrolling, the content fitted to the width, labels are left out where they wouldn't fit)
        if self.add_extreme_label_padding || !context.scroll_enabled {
            measured_values(&context.ranges)
        } else {
            Vec::new()
        }
    }
    fn get_height_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        _: RangeInclusive<f64>,
        _: f32,
    ) -> Vec<f64> {
        measured_values(&context.ranges)
    }
    fn get_start_layer_margin(
        &self,
        _: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        tick_thickness: f32,
        _: f32,
    ) -> f32 {
        let margin = extreme_margin(self.shift_extreme_lines, tick_thickness);
        (margin - layer_dimensions.unscalable_start_padding).max(0.0)
    }
    fn get_end_layer_margin(
        &self,
        _: &CartesianMeasuringContext,
        layer_dimensions: &CartesianLayerDimensions,
        tick_thickness: f32,
        _: f32,
    ) -> f32 {
        let margin = extreme_margin(self.shift_extreme_lines, tick_thickness);
        (margin - layer_dimensions.unscalable_end_padding).max(0.0)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Labels, ticks and guidelines at the x-values (Vico's `HorizontalAxis.ItemPlacer.aligned`, the default): from the
/// one at `offset`, each `spacing`th, fewer where they wouldn't fit. With `add_extreme_label_padding` the first and
/// the last have the room they need; with `shift_extreme_labels` they are within the content's ends.
///
/// Kotlin: `HorizontalAxis.ItemPlacer.aligned(spacing: (ExtraStore) -> Int = { 1 }, offset: (ExtraStore) -> Int = { 0 }, shiftExtremeLines: Boolean = true, addExtremeLabelPadding: Boolean = true, shiftExtremeLabels: Boolean = false)`
#[named]
pub fn aligned_item_placer(
    #[default(|_: &ExtraStore| 1)] spacing: impl Fn(&ExtraStore) -> i32 + 'static,
    #[default(|_: &ExtraStore| 0)] offset: impl Fn(&ExtraStore) -> i32 + 'static,
    #[default(true)] shift_extreme_lines: bool,
    #[default(true)] add_extreme_label_padding: bool,
    #[default(false)] shift_extreme_labels: bool,
) -> Rc<dyn HorizontalAxisItemPlacer> {
    Rc::new(AlignedItemPlacer {
        spacing: extra_lambda(spacing),
        offset: extra_lambda(offset),
        shift_extreme_lines,
        add_extreme_label_padding,
        shift_extreme_labels,
    })
}

// ---- Between the lines -----------------------------------------------------------------------------------------------

#[derive(PartialEq)]
struct SegmentedItemPlacer {
    shift_extreme_lines: bool,
}

impl HorizontalAxisItemPlacer for SegmentedItemPlacer {
    fn get_shift_extreme_lines(&self, _: &CartesianDrawingContext<'_, '_>) -> bool {
        self.shift_extreme_lines
    }
    fn get_label_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        visible_x_range: RangeInclusive<f64>,
        full_x_range: RangeInclusive<f64>,
        max_label_width: f32,
    ) -> Vec<f64> {
        let x_spacing = context.layer_dimensions.x_spacing;
        let (r, spacing) = (&context.ranges, fitting(1, x_spacing, max_label_width));
        // (fewer labels than segments: each in the middle of those it has the room of, none cut at the ends)
        let steps = (r.x_length() / r.x_step).round();
        let offset = f64::from(spacing / 2).min((steps / 2.0).floor()) as i32;
        let mut labels = values_in(r, x_spacing, &visible_x_range, &full_x_range, (offset, spacing), false);
        let (first, room) = (r.min_x + f64::from(offset) * r.x_step, f64::from(spacing) / 2.0 - 0.5);
        labels.retain(|x| *x <= first || (r.max_x - x) / r.x_step + 1e-6 >= room);
        labels
    }
    fn get_width_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        _: RangeInclusive<f64>,
    ) -> Vec<f64> {
        // (as the aligned placer's)
        if context.scroll_enabled { Vec::new() } else { measured_values(&context.ranges) }
    }
    fn get_height_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        _: RangeInclusive<f64>,
        _: f32,
    ) -> Vec<f64> {
        measured_values(&context.ranges)
    }
    fn get_line_values(
        &self,
        context: &CartesianDrawingContext<'_, '_>,
        visible_x_range: RangeInclusive<f64>,
        full_x_range: RangeInclusive<f64>,
        _: f32,
    ) -> Option<Vec<f64>> {
        // (half a step from the x-values, over the ends by half a one)
        let half = context.ranges.x_step / 2.0;
        let mut halves = context.ranges.clone();
        (halves.min_x, halves.max_x) = (halves.min_x - half, halves.max_x + half);
        let (x_spacing, full) = (context.layer_dimensions.x_spacing, &full_x_range);
        let mut lines = values_in(&halves, x_spacing, &visible_x_range, full, (0, 1), true);
        // (where the columns' halves are the paddings, the very ends but for rounding)
        for x in &mut lines {
            for end in [*full.start(), *full.end()] {
                if (*x - end).abs() < 1e-4 * half {
                    *x = end;
                }
            }
        }
        Some(lines)
    }
    fn get_start_layer_margin(
        &self,
        _: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        tick_thickness: f32,
        _: f32,
    ) -> f32 {
        extreme_margin(self.shift_extreme_lines, tick_thickness)
    }
    fn get_end_layer_margin(
        &self,
        _: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        tick_thickness: f32,
        _: f32,
    ) -> f32 {
        extreme_margin(self.shift_extreme_lines, tick_thickness)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Labels at the x-values, ticks and guidelines halfway between them (Vico's `HorizontalAxis.ItemPlacer.segmented`):
/// for columns, with layer padding of half their spacing.
///
/// Kotlin: `HorizontalAxis.ItemPlacer.segmented(shiftExtremeLines: Boolean = true)`
#[named]
pub fn segmented_item_placer(#[default(true)] shift_extreme_lines: bool) -> Rc<dyn HorizontalAxisItemPlacer> {
    Rc::new(SegmentedItemPlacer { shift_extreme_lines })
}

// ---- The ends --------------------------------------------------------------------------------------------------------

#[derive(PartialEq)]
struct ExtremesItemPlacer {
    shift_extreme_lines: bool,
}

/// The values at a range's ends, one where they are the same.
fn ends(r: &RangeInclusive<f64>) -> Vec<f64> {
    if r.start() == r.end() { vec![*r.start()] } else { vec![*r.start(), *r.end()] }
}

impl HorizontalAxisItemPlacer for ExtremesItemPlacer {
    fn get_shift_extreme_lines(&self, _: &CartesianDrawingContext<'_, '_>) -> bool {
        self.shift_extreme_lines
    }
    fn get_shift_extreme_labels(&self, _: &CartesianMeasuringContext) -> bool {
        true
    }
    fn get_label_values(
        &self,
        _: &CartesianDrawingContext<'_, '_>,
        visible_x_range: RangeInclusive<f64>,
        _: RangeInclusive<f64>,
        _: f32,
    ) -> Vec<f64> {
        ends(&visible_x_range)
    }
    fn get_width_measurement_label_values(
        &self,
        _: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        _: RangeInclusive<f64>,
    ) -> Vec<f64> {
        Vec::new()
    }
    fn get_height_measurement_label_values(
        &self,
        context: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        _: RangeInclusive<f64>,
        _: f32,
    ) -> Vec<f64> {
        measured_values(&context.ranges)
    }
    fn get_start_layer_margin(
        &self,
        _: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        tick_thickness: f32,
        _: f32,
    ) -> f32 {
        extreme_margin(self.shift_extreme_lines, tick_thickness)
    }
    fn get_end_layer_margin(
        &self,
        _: &CartesianMeasuringContext,
        _: &CartesianLayerDimensions,
        tick_thickness: f32,
        _: f32,
    ) -> f32 {
        extreme_margin(self.shift_extreme_lines, tick_thickness)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// The x-values at the ends of what is in view (Vico's `HorizontalAxis.ItemPlacer.extremes`), their labels within
/// them.
///
/// Kotlin: `HorizontalAxis.ItemPlacer.extremes(shiftExtremeLines: Boolean = true)`
#[named]
pub fn extremes_item_placer(#[default(true)] shift_extreme_lines: bool) -> Rc<dyn HorizontalAxisItemPlacer> {
    Rc::new(ExtremesItemPlacer { shift_extreme_lines })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ranges(min_x: f64, max_x: f64, x_step: f64) -> CartesianChartRanges {
        CartesianChartRanges { min_x, max_x, x_step, ..Default::default() }
    }

    #[test]
    fn aligned_values() {
        let all = |r: &CartesianChartRanges, full: RangeInclusive<f64>, placed, ends| {
            values_in(r, 20.0, &full.clone(), &full, placed, ends)
        };
        let r = ranges(2.0, 8.0, 1.0);
        assert_eq!(all(&r, 1.5..=8.5, (0, 1), false), [2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
        assert_eq!(all(&r, 1.5..=8.5, (1, 3), false), [3.0, 6.0]);
        // (at the content's very ends no label is whole)
        assert_eq!(all(&r, 2.0..=8.0, (0, 2), false), [4.0, 6.0]);
        assert_eq!(all(&r, 2.0..=8.0, (0, 2), true), [2.0, 4.0, 6.0, 8.0]);
        assert_eq!(all(&ranges(0.0, 0.3, 0.1), -0.1..=0.4, (0, 1), false).last(), Some(&0.3));
    }

    #[test]
    fn values_out_of_view_are_left_out() {
        let r = ranges(0.0, 100.0, 1.0);
        assert_eq!(values_in(&r, 20.0, &(10.5..=13.5), &(0.0..=100.0), (0, 1), false), [10.0, 11.0, 12.0, 13.0, 14.0]);
        // (a million of them in 100 px: no closer than one)
        let many = values_in(&ranges(0.0, 1e6, 1.0), 1e-4, &(0.0..=1e6), &(0.0..=1e6), (0, 1), true);
        assert!((100..=101).contains(&many.len()), "{}", many.len());
    }

    #[test]
    fn measured() {
        assert_eq!(measured_values(&ranges(2.0, 2.0, 1.0)), [2.0]);
        assert_eq!(measured_values(&ranges(0.0, 10.0, 1.0)), [0.0, 10.0, 5.0]);
    }
}
