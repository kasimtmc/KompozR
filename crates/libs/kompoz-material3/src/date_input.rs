//! The date pickers' input mode, as Compose's DateInput.kt (material3 1.6.0-alpha01): an outlined state-based text
//! field the date is typed in by the locale's short pattern (its digits only, an input transformation refusing the
//! rest, the delimiters shown by an output transformation), checked as typed — the pattern, the year range, the
//! selectable dates, a range's order — the error under it.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/DateInput.kt` (Copyright 2023 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

use std::cell::Cell;
use std::ops::RangeInclusive;
use std::rc::Rc;

use kompoz_coroutines::{LaunchedEffect, delay_ms};
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::KeyboardOptions;
use kompoz_foundation::text::input::{
    InputTransformation, OutputTransformation, TextFieldBuffer, TextFieldLineLimits, TransformInput,
    output_transformation, remember_text_field_state,
};
use kompoz_graphics::Dp;
use kompoz_runtime::{kompozable, named_args, remember_keyed};
use kompoz_ui::Modifier;
use kompoz_ui::focus::FocusRequester;
use kompoz_ui::platform::{ImeAction, KeyboardType};

use crate::calendar_locale::{CalendarLocale, to_local_string_min};
use crate::date_picker::{DatePickerColors, DatePickerFormatter, SelectableDates};
use crate::internal::calendar_model::{CalendarDate, CalendarModel, DateInputFormat};
use crate::internal::strings::{Strings, format_string, get_string};
use crate::outlined_text_field::OutlinedTextField;
use crate::text::Text;
use crate::text_field_defaults::{TextFieldDefaults, TextFieldLabel, TextFieldLabelScope, TextFieldSlot};
use crate::time_picker::{byte_offset, is_kotlin_digit, utf16_index, utf16_len};
use crate::tokens::MotionTokens;

/// The single date's input (Compose's internal `DateInputContent`): the field labelled "Date" (read out with the
/// pattern), the pattern as its placeholder, checked by a [`DateInputValidator`].
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub(crate) fn DateInputContent(
    selected_date_millis: Option<i64>,
    on_date_selection_change: Rc<dyn Fn(Option<i64>)>,
    calendar_model: Rc<dyn CalendarModel>,
    year_range: RangeInclusive<i32>,
    date_formatter: Rc<dyn DatePickerFormatter>,
    selectable_dates: Rc<dyn SelectableDates>,
    colors: DatePickerColors,
    focus_requester: Option<FocusRequester>,
) {
    // Obtain the DateInputFormat for the default Locale.
    let date_input_format = {
        let model = calendar_model.clone();
        remember_keyed(calendar_model.locale().clone(), move || model.get_date_input_format(model.locale()))
    };
    let error_date_pattern = get_string(Strings::DateInputInvalidForPattern);
    let error_date_out_of_year_range = get_string(Strings::DateInputInvalidYearRange);
    let error_invalid_not_allowed = get_string(Strings::DateInputInvalidNotAllowed);
    let date_input_validator = {
        let (format, formatter) = (date_input_format.clone(), date_formatter.clone());
        remember_keyed((date_input_format.clone(), FormatterKey(date_formatter.clone())), move || {
            Rc::new(DateInputValidator::new(
                year_range,
                selectable_dates,
                format,
                formatter,
                error_date_pattern,
                error_date_out_of_year_range,
                error_invalid_not_allowed,
                // Not used for a single date input.
                String::new(),
            ))
        })
    };
    // Only need to apply the start date, as this is for a single date input.
    date_input_validator.current_start_date_millis.set(selected_date_millis);
    let pattern = date_input_format.pattern_with_delimiters.to_uppercase();
    let label_text = get_string(Strings::DateInputLabel);
    let description = format!("{label_text}, {pattern}");
    DateInputTextField(
        named_args!(Modifier.fill_max_width().padding_values(InputTextFieldPadding())),
        selected_date_millis,
        on_date_selection_change,
        calendar_model.clone(),
        Some(Rc::new(move || {
            let description = description.clone();
            Text(
                label_text.clone(),
                modifier = Modifier.semantics(move |c| c.set_content_description(description.clone())),
            )
        })),
        Some(Rc::new(move || Text(pattern.clone(), modifier = Modifier.clear_and_set_semantics(|_| {})))),
        InputIdentifier::SingleDateInput,
        date_input_validator,
        date_input_format,
        calendar_model.locale().clone(),
        colors,
        focus_requester,
    );
}

/// A [`DatePickerFormatter`] as a remember key: the same formatter, or equal default ones.
#[derive(Clone)]
pub(crate) struct FormatterKey(pub(crate) Rc<dyn DatePickerFormatter>);

impl PartialEq for FormatterKey {
    fn eq(&self, other: &Self) -> bool {
        *self.0 == *other.0
    }
}

/// A date's text field (Compose's internal `DateInputTextField`, on 1.6's state-based field): `initial_date_millis`
/// formatted as the state's first text; digits only, at most the pattern's (an
/// [input transformation](DateInputTransformation) refusing the rest, picking a full valid date or none), the
/// delimiters shown by an [output transformation](date_output_transformation); a full date's error, checked as the
/// text changes, shown as its supporting text; the field shows `initial_date_millis` as it changes, takes the focus
/// a moment after it shows if given a requester.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub(crate) fn DateInputTextField(
    modifier: Modifier,
    initial_date_millis: Option<i64>,
    on_date_selection_change: Rc<dyn Fn(Option<i64>)>,
    calendar_model: Rc<dyn CalendarModel>,
    label: Option<TextFieldSlot>,
    placeholder: Option<TextFieldSlot>,
    input_identifier: InputIdentifier,
    date_input_validator: Rc<DateInputValidator>,
    date_input_format: DateInputFormat,
    locale: CalendarLocale,
    colors: DatePickerColors,
    focus_requester: Option<FocusRequester>,
) {
    let initial_text = {
        let (model, format, locale) = (calendar_model.clone(), date_input_format.clone(), locale.clone());
        remember_keyed((initial_date_millis, date_input_format.clone(), locale.clone()), move || {
            initial_date_millis
                .map(|millis| model.format_with_pattern(millis, &format.pattern_without_delimiters, &locale))
                .unwrap_or_default()
        })
    };
    let state = remember_text_field_state(initial_text);
    let state_text = state.text();
    let error_text: String = {
        let (model, validator, format, locale) =
            (calendar_model.clone(), date_input_validator.clone(), date_input_format.clone(), locale.clone());
        let text = state_text.trim().to_string();
        remember_keyed(
            (
                state_text,
                Rc::as_ptr(&date_input_validator) as usize,
                date_input_format.clone(),
                locale.clone(),
                input_identifier,
            ),
            move || {
                // (Kotlin's lengths: UTF-16 units)
                if utf16_len(&text) == utf16_len(&format.pattern_without_delimiters) {
                    let parsed_date = model.parse(&text, &format.pattern_without_delimiters, &locale);
                    validator.validate(parsed_date, input_identifier, &locale)
                } else {
                    String::new()
                }
            },
        )
    };
    let input_transformation = {
        let (model, validator, format, locale, on_change) = (
            calendar_model.clone(),
            date_input_validator.clone(),
            date_input_format.clone(),
            locale.clone(),
            on_date_selection_change.clone(),
        );
        remember_keyed(
            (
                date_input_format.clone(),
                Rc::as_ptr(&calendar_model) as *const () as usize,
                Rc::as_ptr(&date_input_validator) as usize,
                input_identifier,
                locale.clone(),
                Rc::as_ptr(&on_date_selection_change) as *const () as usize,
            ),
            move || {
                InputTransformation::of(DateInputTransformation {
                    date_input_format: format,
                    calendar_model: model,
                    date_input_validator: validator,
                    input_identifier,
                    locale,
                    on_date_selection_change: on_change,
                })
            },
        )
    };
    let output_transformation = {
        let format = date_input_format.clone();
        remember_keyed(date_input_format.clone(), move || date_output_transformation(&format))
    };

    // Calculate how much bottom padding should be added. In case there is an error text, which is added as a
    // supportingText, take into account the default supportingText padding to ensure the padding does not trigger a
    // component height change.
    let is_error = !error_text.trim().is_empty();
    let bottom_padding = if !is_error {
        InputTextNonErroneousBottomPadding
    } else {
        let text_field_padding = TextFieldDefaults.supporting_text_padding();
        InputTextNonErroneousBottomPadding
            - (text_field_padding.calculate_bottom_padding() + text_field_padding.calculate_top_padding())
    };
    let error_for_semantics = error_text.clone();
    let error_for_supporting = error_text;
    OutlinedTextField(
        state.clone(),
        modifier = named_args!(modifier.padding_sides(bottom = bottom_padding))
            .semantics(move |c| {
                if !error_for_semantics.trim().is_empty() {
                    c.error(error_for_semantics.clone());
                }
            })
            .then(match &focus_requester {
                Some(focus_requester) => Modifier.focus_requester(focus_requester),
                None => Modifier,
            }),
        label = label.map(|label| Rc::new(move |_: &dyn TextFieldLabelScope| label()) as TextFieldLabel),
        placeholder = placeholder,
        supporting_text = Some(Rc::new(move || {
            if !error_for_supporting.trim().is_empty() {
                Text(error_for_supporting.clone());
            }
        }) as TextFieldSlot),
        is_error = is_error,
        input_transformation = Some(input_transformation),
        output_transformation = Some(output_transformation),
        keyboard_options = KeyboardOptions {
            auto_correct_enabled: Some(false),
            keyboard_type: KeyboardType::Number,
            ime_action: ImeAction::Done,
            ..KeyboardOptions::Default
        },
        line_limits = TextFieldLineLimits::SingleLine,
        colors = colors.date_text_field_colors,
    );

    {
        let focus_requester = focus_requester.clone();
        LaunchedEffect((), async move {
            // In case a focus is to be requested, delay the request to allow a smooth transition in case the
            // DateInput is in a dialog.
            if let Some(focus_requester) = focus_requester {
                delay_ms(MotionTokens::DurationMedium2 as u64).await;
                focus_requester.request_focus();
            }
        });
    }

    LaunchedEffect(initial_date_millis, async move {
        if let Some(millis) = initial_date_millis {
            let date_text =
                calendar_model.format_with_pattern(millis, &date_input_format.pattern_without_delimiters, &locale);
            if state.text() != date_text {
                state.set_text_and_place_cursor_at_end(&date_text);
            }
        }
    });
}

/// Checks a typed date (Compose's internal `DateInputValidator`): its pattern, its year, whether it may be picked,
/// and for a range's start or end, that the start isn't after the end. Each check's error text, or an empty one.
pub(crate) struct DateInputValidator {
    year_range: RangeInclusive<i32>,
    selectable_dates: Rc<dyn SelectableDates>,
    date_input_format: DateInputFormat,
    date_formatter: Rc<dyn DatePickerFormatter>,
    error_date_pattern: String,
    error_date_out_of_year_range: String,
    error_invalid_not_allowed: String,
    error_invalid_range_input: String,
    /// The current start date in UTC milliseconds (Compose's `currentStartDateMillis`): what the end may not be
    /// before.
    pub(crate) current_start_date_millis: Cell<Option<i64>>,
    /// The current end date in UTC milliseconds (Compose's `currentEndDateMillis`): what the start may not be after.
    pub(crate) current_end_date_millis: Cell<Option<i64>>,
}

impl DateInputValidator {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        year_range: RangeInclusive<i32>,
        selectable_dates: Rc<dyn SelectableDates>,
        date_input_format: DateInputFormat,
        date_formatter: Rc<dyn DatePickerFormatter>,
        error_date_pattern: String,
        error_date_out_of_year_range: String,
        error_invalid_not_allowed: String,
        error_invalid_range_input: String,
    ) -> DateInputValidator {
        DateInputValidator {
            year_range,
            selectable_dates,
            date_input_format,
            date_formatter,
            error_date_pattern,
            error_date_out_of_year_range,
            error_invalid_not_allowed,
            error_invalid_range_input,
            current_start_date_millis: Cell::new(None),
            current_end_date_millis: Cell::new(None),
        }
    }

    /// The error of a parsed date (`None`: it didn't parse), empty if it is valid (Compose's `validate`).
    pub(crate) fn validate(
        &self,
        date_to_validate: Option<CalendarDate>,
        input_identifier: InputIdentifier,
        locale: &CalendarLocale,
    ) -> String {
        let Some(date_to_validate) = date_to_validate else {
            return format_string(
                &self.error_date_pattern,
                &[&self.date_input_format.pattern_with_delimiters.to_uppercase()],
            );
        };
        // Check that the date is within the valid range of years.
        if !self.year_range.contains(&date_to_validate.year) {
            return format_string(
                &self.error_date_out_of_year_range,
                &[
                    &to_local_string_min(*self.year_range.start(), 1, locale),
                    &to_local_string_min(*self.year_range.end(), 1, locale),
                ],
            );
        }
        // Check that the provided SelectableDates allows this date to be selected.
        if !self.selectable_dates.is_selectable_year(date_to_validate.year)
            || !self.selectable_dates.is_selectable_date(date_to_validate.utc_time_millis)
        {
            return format_string(
                &self.error_invalid_not_allowed,
                // Kotlin interpolates a null as "null".
                &[&self
                    .date_formatter
                    .format_date(Some(date_to_validate.utc_time_millis), locale, false)
                    .unwrap_or_else(|| "null".to_string())],
            );
        }

        // Additional validation when the InputIdentifier is for start of end dates in a range input
        if (input_identifier == InputIdentifier::StartDateInput
            && date_to_validate.utc_time_millis > self.current_end_date_millis.get().unwrap_or(i64::MAX))
            || (input_identifier == InputIdentifier::EndDateInput
                && date_to_validate.utc_time_millis < self.current_start_date_millis.get().unwrap_or(i64::MIN))
        {
            // The input start date is after the end date, or the end date is before the start date.
            return self.error_invalid_range_input.clone();
        }

        String::new()
    }
}

/// Which of the inputs a field is (Compose's internal value class `InputIdentifier`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct InputIdentifier(i32);

impl InputIdentifier {
    pub(crate) const SingleDateInput: InputIdentifier = InputIdentifier(0);
    pub(crate) const StartDateInput: InputIdentifier = InputIdentifier(1);
    pub(crate) const EndDateInput: InputIdentifier = InputIdentifier(2);
}

/// Compose's toString: the identifier's name.
impl std::fmt::Display for InputIdentifier {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(match *self {
            InputIdentifier::SingleDateInput => "SingleDateInput",
            InputIdentifier::StartDateInput => "StartDateInput",
            InputIdentifier::EndDateInput => "EndDateInput",
            _ => "Unknown",
        })
    }
}

/// What a date's field takes (Compose's private `DateInputTransformation`, 1.6's input transformation in place of
/// the value callback): what isn't all digits, or is longer than the pattern's digits, is refused; a shorter text
/// picks no date; a full one is parsed and validated, its date picked if valid (none otherwise).
struct DateInputTransformation {
    date_input_format: DateInputFormat,
    calendar_model: Rc<dyn CalendarModel>,
    date_input_validator: Rc<DateInputValidator>,
    input_identifier: InputIdentifier,
    locale: CalendarLocale,
    on_date_selection_change: Rc<dyn Fn(Option<i64>)>,
}

impl TransformInput for DateInputTransformation {
    fn transform_input(&self, buffer: &mut TextFieldBuffer) {
        let pattern = &self.date_input_format.pattern_without_delimiters;
        let text = buffer.as_char_sequence().to_string();
        // (Kotlin's lengths: UTF-16 units)
        if utf16_len(&text) > utf16_len(pattern) || !text.chars().all(is_kotlin_digit) {
            buffer.revert_all_changes();
            return;
        }
        let text = text.trim();
        if utf16_len(text) < utf16_len(pattern) {
            (self.on_date_selection_change)(None);
        } else {
            let parsed_date = self.calendar_model.parse(text, pattern, &self.locale);
            let error = self.date_input_validator.validate(parsed_date, self.input_identifier, &self.locale);
            (self.on_date_selection_change)(if error.is_empty() {
                parsed_date.map(|date| date.utc_time_millis)
            } else {
                None
            });
        }
    }
}

/// The delimiters shown in the typed digits (Compose's private `DateOutputTransformation`): inserted at the
/// pattern's delimiter offsets as far as the text reaches them (the field maps the caret across them).
fn date_output_transformation(date_input_format: &DateInputFormat) -> Rc<dyn OutputTransformation> {
    let pattern = &date_input_format.pattern_with_delimiters;
    let delimiter = date_input_format.delimiter;
    // (Kotlin's `indexOf` and `lastIndexOf`: UTF-16 indices, -1 where there is none)
    let first_delimiter_offset = pattern.find(delimiter).map_or(-1, |i| utf16_index(pattern, i) as i64);
    let second_delimiter_offset = pattern.rfind(delimiter).map_or(-1, |i| utf16_index(pattern, i) as i64);
    let delimiter_string = delimiter.to_string();
    output_transformation(move |buffer: &mut TextFieldBuffer| {
        let length = utf16_len(buffer.as_char_sequence()) as i64;
        if (0..=length).contains(&first_delimiter_offset) {
            let at = byte_offset(buffer.as_char_sequence(), first_delimiter_offset as usize);
            buffer.insert(at, &delimiter_string);
        }
        let length = utf16_len(buffer.as_char_sequence()) as i64;
        if second_delimiter_offset > first_delimiter_offset && (0..=length).contains(&second_delimiter_offset) {
            let at = byte_offset(buffer.as_char_sequence(), second_delimiter_offset as usize);
            buffer.insert(at, &delimiter_string);
        }
    })
}

/// Compose's internal `InputTextFieldPadding`: 24 dp at the sides, 10 dp at the top.
pub(crate) fn InputTextFieldPadding() -> PaddingValues {
    PaddingValues::new(Dp(24.0), Dp(10.0), Dp(24.0), Dp(0.0))
}

// An optional padding that will only be added to the bottom of the date input text field when it's not showing an
// error message.
const InputTextNonErroneousBottomPadding: Dp = Dp(16.0);
