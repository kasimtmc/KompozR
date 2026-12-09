use crate::cartesian::axis::AxisPositionVertical;
use crate::cartesian::context::CartesianMeasuringContext;
use crate::common::{DecimalFormat, SameValue, format_value, interface_eq};
use kompoz_runtime::named;
use kompoz_text::AnnotatedString;
use std::rc::Rc;

/// How values become labels (Vico's `fun interface CartesianValueFormatter`): [`decimal_value_formatter`],
/// [`y_percent_value_formatter`], or any closure `(context, value, vertical_axis_position) -> String` (an x-value's
/// position none).
pub trait CartesianValueFormatter {
    /// `value`'s text. An axis's must not be blank: its item placer says which values are labeled.
    fn format(
        &self,
        context: &CartesianMeasuringContext,
        value: f64,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) -> String;

    /// [`format`](Self::format) with styles, what is drawn (the text plain by default).
    fn format_annotated(
        &self,
        context: &CartesianMeasuringContext,
        value: f64,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) -> AnnotatedString {
        self.format(context, value, vertical_axis_position).into()
    }
    #[doc(hidden)]
    fn __same(&self) -> Option<&dyn SameValue> {
        None
    }
}

interface_eq!(CartesianValueFormatter);

impl<F: Fn(&CartesianMeasuringContext, f64, Option<AxisPositionVertical>) -> String> CartesianValueFormatter for F {
    fn format(
        &self,
        context: &CartesianMeasuringContext,
        value: f64,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) -> String {
        self(context, value, vertical_axis_position)
    }
}

/// An axis's label: never blank, as Vico checks.
#[track_caller]
pub(crate) fn format_for_axis(
    formatter: &dyn CartesianValueFormatter,
    context: &CartesianMeasuringContext,
    value: f64,
    vertical_axis_position: Option<AxisPositionVertical>,
) -> AnnotatedString {
    let text = formatter.format_annotated(context, value, vertical_axis_position);
    assert!(
        !text.text().trim().is_empty(),
        "kompoz: CartesianValueFormatter.format returned a blank string. Use HorizontalAxis.ItemPlacer and \
         VerticalAxis.ItemPlacer, not blank strings, to control which x- and y-values are labeled."
    );
    text
}

#[derive(PartialEq)]
struct DecimalValueFormatter(DecimalFormat);

impl CartesianValueFormatter for DecimalValueFormatter {
    fn format(&self, _: &CartesianMeasuringContext, value: f64, _: Option<AxisPositionVertical>) -> String {
        format_value(value, &self.0)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// Numbers of `decimal_count` decimals at most, trailing zeros dropped (Vico's `CartesianValueFormatter.decimal`).
///
/// Kotlin: `CartesianValueFormatter.decimal(decimalCount: Int = 2, decimalSeparator: String = ".", thousandsSeparator: String = "", prefix: String = "", suffix: String = "")`
#[named]
pub fn decimal_value_formatter(
    #[default(2)] decimal_count: i32,
    #[default(".".to_string())] decimal_separator: String,
    #[default(String::new())] thousands_separator: String,
    #[default(String::new())] prefix: String,
    #[default(String::new())] suffix: String,
) -> Rc<dyn CartesianValueFormatter> {
    Rc::new(DecimalValueFormatter(DecimalFormat {
        decimal_count,
        decimal_separator,
        thousands_separator,
        prefix,
        suffix,
    }))
}

#[derive(PartialEq)]
struct YPercentValueFormatter(DecimalFormat);

impl CartesianValueFormatter for YPercentValueFormatter {
    fn format(
        &self,
        context: &CartesianMeasuringContext,
        value: f64,
        vertical_axis_position: Option<AxisPositionVertical>,
    ) -> String {
        format_value(100.0 * value / context.ranges.get_y_range(vertical_axis_position).max_y, &self.0)
    }
    fn __same(&self) -> Option<&dyn SameValue> {
        Some(self)
    }
}

/// A percentage of the greatest y drawn (Vico's `CartesianValueFormatter.yPercent`).
///
/// Kotlin: `CartesianValueFormatter.yPercent(decimalCount: Int = 2, decimalSeparator: String = ".", thousandsSeparator: String = "", prefix: String = "", suffix: String = "%")`
#[named]
pub fn y_percent_value_formatter(
    #[default(2)] decimal_count: i32,
    #[default(".".to_string())] decimal_separator: String,
    #[default(String::new())] thousands_separator: String,
    #[default(String::new())] prefix: String,
    #[default("%".to_string())] suffix: String,
) -> Rc<dyn CartesianValueFormatter> {
    Rc::new(YPercentValueFormatter(DecimalFormat {
        decimal_count,
        decimal_separator,
        thousands_separator,
        prefix,
        suffix,
    }))
}
