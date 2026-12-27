//! Material's outlined text field, as Compose's OutlinedTextField.kt: a field in an outline, its label inside it
//! (at the text's place while empty and unfocused) or minimized in a cut of the outline — or above the field —, a
//! placeholder, icons, a prefix and suffix, a supporting text below (laid out by the layouts of
//! [`text_field_impl`](crate::internal::text_field_impl), as Compose's 1.6 moved them); and the outline's cut for
//! the label. The value-based overloads are deprecated, as Compose's 1.6 deprecated them for the state-based one.
//!
//! As the filled field's: [`OutlinedTextField`] (Kotlin's `OutlinedTextField(state: TextFieldState, …)`),
//! [`StringOutlinedTextField`] (`OutlinedTextField(value: String, onValueChange, …)`) and
//! [`ValueOutlinedTextField`] (`OutlinedTextField(value: TextFieldValue, onValueChange, …)`).
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/OutlinedTextField.kt` (Copyright 2022 The Android Open
//! Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

// (the value-based fields, deprecated as Compose's, decorate with the deprecated value-based decoration box)
#![allow(deprecated)]

use crate::internal::strings::{Strings, get_string};
use crate::internal::text_field_impl::{TextFieldImplModifiers, round};
use crate::text::LocalTextStyle;
use crate::text_field::merged_text_style;
use crate::text_field_defaults::{
    OutlinedTextFieldDefaults, TextFieldColors, TextFieldInnerDecorator, TextFieldLabel, TextFieldLabelPosition,
    TextFieldSlot, inner_decorated, inner_decorated_box,
};
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::input::internal::OnTextFieldLayout;
use kompoz_graphics::{Dp, Shape, Size, SolidColor};
use kompoz_runtime::{KompozitionLocalProvider, kompozable, named_args, remember};
use kompoz_text::TextStyle;
use kompoz_text::input::{TextFieldValue, VisualTransformation};
use kompoz_ui::graphics_context::ClipOp;
use kompoz_ui::{Alignment, HorizontalAlignment, Modifier};
use std::rc::Rc;
use std::sync::Arc;

/// The room left at each side of the outline's cut around the label (Compose's private
/// `OutlinedTextFieldInnerPadding`): 4 dp.
const OutlinedTextFieldInnerPadding: Dp = Dp(4.0);

/// An outlined text field editing `state` (Compose's `OutlinedTextField(state: TextFieldState, …)`, on
/// foundation's state-based `BasicTextField`): as [`TextField`](crate::TextField), decorated by
/// [`OutlinedTextFieldDefaults`]`.decorator(…)` on its [`Container`](OutlinedTextFieldDefaults::Container) in
/// `shape`; its label cut into the outline by default (a deprecated attached one so taken) — with such a label,
/// half the minimized label's height above it (where the label sits in the outline) and its semantics merged.
/// `content_padding` `None`: by the label (Compose's default).
///
/// `inner_decorator` (KompozR's own: Compose's fields have none) holds what goes
/// where the text goes — the inner text field and more around it (ChipTextField's chips) — laid out by the field as
/// its text would be.
///
/// Kotlin: `OutlinedTextField(state: TextFieldState, modifier: Modifier = Modifier)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn OutlinedTextField(
    state: TextFieldState,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(TextFieldLabelPosition::cutout(false, Alignment::Start, Alignment::Start))]
    label_position: TextFieldLabelPosition,
    #[default(None)] label: Option<TextFieldLabel>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] trailing_icon: Option<TextFieldSlot>,
    #[default(None)] prefix: Option<TextFieldSlot>,
    #[default(None)] suffix: Option<TextFieldSlot>,
    #[default(None)] supporting_text: Option<TextFieldSlot>,
    #[default(false)] is_error: bool,
    #[default(None)] input_transformation: Option<InputTransformation>,
    #[default(None)] output_transformation: Option<Rc<dyn OutputTransformation>>,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(None)] on_keyboard_action: Option<Rc<dyn KeyboardActionHandler>>,
    #[default(TextFieldLineLimits::Default)] line_limits: TextFieldLineLimits,
    #[default(None)] on_text_layout: Option<OnTextFieldLayout>,
    #[default(None)] scroll_state: Option<ScrollState>,
    #[default(OutlinedTextFieldDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(OutlinedTextFieldDefaults.colors())] colors: TextFieldColors,
    #[default(None)] content_padding: Option<PaddingValues>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(None)] inner_decorator: Option<TextFieldInnerDecorator>,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    let merged_text_style = merged_text_style(&text_style, &interaction_source, &colors, enabled, is_error);
    let error_message = get_string(Strings::DefaultErrorMessage);
    let content_padding = content_padding
        .unwrap_or_else(|| OutlinedTextFieldDefaults.default_content_padding(label.is_some(), &label_position));
    let label_position = OutlinedTextFieldDefaults.normalize(label_position);
    let label_room = Modifier.top_padding_for_label_cutout(label.is_some(), &label_position);
    KompozitionLocalProvider(&[LocalTextSelectionColors.provides(colors.text_selection_colors)], move || {
        let source = interaction_source.as_interaction_source();
        let container_source = source.clone();
        let container: TextFieldSlot = Rc::new(move || {
            OutlinedTextFieldDefaults.Container(
                enabled,
                is_error,
                container_source.clone(),
                colors = colors,
                shape = shape.clone(),
            );
        });
        let decorator = OutlinedTextFieldDefaults.decorator(
            state.clone(),
            enabled,
            line_limits,
            output_transformation.clone(),
            source,
            label_position = label_position.clone(),
            label = label.clone(),
            placeholder = placeholder.clone(),
            leading_icon = leading_icon.clone(),
            trailing_icon = trailing_icon.clone(),
            prefix = prefix.clone(),
            suffix = suffix.clone(),
            supporting_text = supporting_text.clone(),
            is_error = is_error,
            colors = colors,
            content_padding = Some(content_padding.clone()),
            container = Some(container),
        );
        BasicTextField(
            state.clone(),
            modifier = modifier
                .clone()
                .then(label_room.clone())
                .default_error_semantics(is_error, error_message.clone())
                .default_min_size(
                    min_width = OutlinedTextFieldDefaults::MinWidth,
                    min_height = OutlinedTextFieldDefaults::MinHeight,
                ),
            enabled = enabled,
            read_only = read_only,
            text_style = merged_text_style.clone(),
            cursor_brush = SolidColor(colors.cursor_color_of(is_error)),
            keyboard_options = keyboard_options.clone(),
            on_keyboard_action = on_keyboard_action.clone(),
            line_limits = line_limits,
            on_text_layout = on_text_layout.clone(),
            interaction_source = Some(interaction_source.clone()),
            input_transformation = input_transformation.clone(),
            output_transformation = output_transformation.clone(),
            scroll_state = scroll_state.clone(),
            decorator = Some(inner_decorated(decorator.clone(), inner_decorator.clone())),
        );
    });
}

/// An outlined text field of the text `value` (Compose's `OutlinedTextField(value: String, onValueChange, …)`,
/// on foundation's `BasicTextFieldString`): as [`StringTextField`](crate::StringTextField), decorated by
/// [`OutlinedTextFieldDefaults`]`.DecorationBox(…)` on its container in `shape`.
///
/// `inner_decorator` (KompozR's own: Compose's fields have none) holds what goes
/// where the text goes — the inner text field and more around it (ChipTextField's chips) — laid out by the field as
/// its text would be.
///
/// Deprecated as Compose's: the state-based [`OutlinedTextField`] replaces it.
///
/// Kotlin: `OutlinedTextField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier)`
#[deprecated(
    note = "Use the OutlinedTextField(state: TextFieldState, ...) overload instead. To migrate: create a TextFieldState via rememberTextFieldState(initialText) in composition or TextFieldState(initialText) in a state holder; read text from state.text and update it programmatically via state.edit { ... } or state.setTextAndPlaceCursorAtEnd(text); observe text changes for side effects via snapshotFlow { state.text }.collect { ... }; and replace onValueChange input filtering with InputTransformation, visualTransformation with OutputTransformation (or OutlinedSecureTextField for passwords), singleLine/maxLines/minLines with TextFieldLineLimits, and keyboardActions with KeyboardActionHandler. See https://developer.android.com/develop/ui/compose/text/migrate-state-based for full migration guidance."
)]
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn StringOutlinedTextField(
    value: impl Into<String>,
    on_value_change: impl Fn(String) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(None)] label: Option<TextFieldSlot>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] trailing_icon: Option<TextFieldSlot>,
    #[default(None)] prefix: Option<TextFieldSlot>,
    #[default(None)] suffix: Option<TextFieldSlot>,
    #[default(None)] supporting_text: Option<TextFieldSlot>,
    #[default(false)] is_error: bool,
    #[default(VisualTransformation::None)] visual_transformation: VisualTransformation,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(KeyboardActions::Default)] keyboard_actions: KeyboardActions,
    #[default(false)] single_line: bool,
    #[default(i32::MAX)] max_lines: i32,
    #[default(1)] min_lines: i32,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(OutlinedTextFieldDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(OutlinedTextFieldDefaults.colors())] colors: TextFieldColors,
    #[default(None)] inner_decorator: Option<TextFieldInnerDecorator>,
) {
    let value: String = value;
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    let merged_text_style = merged_text_style(&text_style, &interaction_source, &colors, enabled, is_error);
    let error_message = get_string(Strings::DefaultErrorMessage);
    let label_room = Modifier.top_padding_for_label_cutout(
        label.is_some(),
        &TextFieldLabelPosition::cutout(false, Alignment::Start, Alignment::Start),
    );
    let on_value_change = Rc::new(on_value_change);
    KompozitionLocalProvider(&[LocalTextSelectionColors.provides(colors.text_selection_colors)], move || {
        let decoration_box = outlined_value_decoration_box(
            value.clone(),
            enabled,
            single_line,
            visual_transformation.clone(),
            interaction_source.as_interaction_source(),
            is_error,
            [
                label.clone(),
                placeholder.clone(),
                leading_icon.clone(),
                trailing_icon.clone(),
                prefix.clone(),
                suffix.clone(),
                supporting_text.clone(),
            ],
            colors,
            shape.clone(),
        );
        let on_value_change = on_value_change.clone();
        BasicTextFieldString(
            value.clone(),
            move |it: String| on_value_change(it),
            modifier = modifier
                .clone()
                .then(label_room.clone())
                .default_error_semantics(is_error, error_message.clone())
                .default_min_size(
                    min_width = OutlinedTextFieldDefaults::MinWidth,
                    min_height = OutlinedTextFieldDefaults::MinHeight,
                ),
            enabled = enabled,
            read_only = read_only,
            text_style = merged_text_style.clone(),
            cursor_brush = SolidColor(colors.cursor_color_of(is_error)),
            visual_transformation = visual_transformation.clone(),
            keyboard_options = keyboard_options.clone(),
            keyboard_actions = keyboard_actions.clone(),
            interaction_source = Some(interaction_source.clone()),
            single_line = single_line,
            max_lines = max_lines,
            min_lines = min_lines,
            decoration_box = Some(inner_decorated_box(decoration_box.clone(), inner_decorator.clone())),
        );
    });
}

/// An outlined text field of `value` — its text, selection and composition (Compose's `OutlinedTextField(value:
/// TextFieldValue, onValueChange, …)`, on foundation's `BasicTextFieldValue`): as [`StringOutlinedTextField`],
/// each value the user makes given to `on_value_change`.
///
/// `inner_decorator` (KompozR's own: Compose's fields have none) holds what goes
/// where the text goes — the inner text field and more around it (ChipTextField's chips) — laid out by the field as
/// its text would be.
///
/// Deprecated as Compose's: the state-based [`OutlinedTextField`] replaces it.
///
/// Kotlin: `OutlinedTextField(value: TextFieldValue, onValueChange: (TextFieldValue) -> Unit, modifier: Modifier = Modifier)`
#[deprecated(
    note = "Use the OutlinedTextField(state: TextFieldState, ...) overload instead. To migrate: create a TextFieldState via rememberTextFieldState(initialText, initialSelection) in composition or TextFieldState(initialText, initialSelection) in a state holder; read text and selection from state.text and state.selection, and update them programmatically via state.edit { ... } or state.setTextAndPlaceCursorAtEnd(text); observe changes for side effects via snapshotFlow { state.text }.collect { ... }; and replace onValueChange input filtering with InputTransformation, visualTransformation with OutputTransformation (or OutlinedSecureTextField for passwords), singleLine/maxLines/minLines with TextFieldLineLimits, and keyboardActions with KeyboardActionHandler. See https://developer.android.com/develop/ui/compose/text/migrate-state-based for full migration guidance."
)]
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn ValueOutlinedTextField(
    value: TextFieldValue,
    on_value_change: impl Fn(TextFieldValue) + 'static,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(None)] label: Option<TextFieldSlot>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] trailing_icon: Option<TextFieldSlot>,
    #[default(None)] prefix: Option<TextFieldSlot>,
    #[default(None)] suffix: Option<TextFieldSlot>,
    #[default(None)] supporting_text: Option<TextFieldSlot>,
    #[default(false)] is_error: bool,
    #[default(VisualTransformation::None)] visual_transformation: VisualTransformation,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(KeyboardActions::Default)] keyboard_actions: KeyboardActions,
    #[default(false)] single_line: bool,
    #[default(i32::MAX)] max_lines: i32,
    #[default(1)] min_lines: i32,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(OutlinedTextFieldDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(OutlinedTextFieldDefaults.colors())] colors: TextFieldColors,
    #[default(None)] inner_decorator: Option<TextFieldInnerDecorator>,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    let merged_text_style = merged_text_style(&text_style, &interaction_source, &colors, enabled, is_error);
    let error_message = get_string(Strings::DefaultErrorMessage);
    let label_room = Modifier.top_padding_for_label_cutout(
        label.is_some(),
        &TextFieldLabelPosition::cutout(false, Alignment::Start, Alignment::Start),
    );
    let on_value_change = Rc::new(on_value_change);
    KompozitionLocalProvider(&[LocalTextSelectionColors.provides(colors.text_selection_colors)], move || {
        let decoration_box = outlined_value_decoration_box(
            value.text().to_string(),
            enabled,
            single_line,
            visual_transformation.clone(),
            interaction_source.as_interaction_source(),
            is_error,
            [
                label.clone(),
                placeholder.clone(),
                leading_icon.clone(),
                trailing_icon.clone(),
                prefix.clone(),
                suffix.clone(),
                supporting_text.clone(),
            ],
            colors,
            shape.clone(),
        );
        let on_value_change = on_value_change.clone();
        BasicTextFieldValue(
            value.clone(),
            move |it: TextFieldValue| on_value_change(it),
            modifier = modifier
                .clone()
                .then(label_room.clone())
                .default_error_semantics(is_error, error_message.clone())
                .default_min_size(
                    min_width = OutlinedTextFieldDefaults::MinWidth,
                    min_height = OutlinedTextFieldDefaults::MinHeight,
                ),
            enabled = enabled,
            read_only = read_only,
            text_style = merged_text_style.clone(),
            cursor_brush = SolidColor(colors.cursor_color_of(is_error)),
            visual_transformation = visual_transformation.clone(),
            keyboard_options = keyboard_options.clone(),
            keyboard_actions = keyboard_actions.clone(),
            interaction_source = Some(interaction_source.clone()),
            single_line = single_line,
            max_lines = max_lines,
            min_lines = min_lines,
            decoration_box = Some(inner_decorated_box(decoration_box.clone(), inner_decorator.clone())),
        );
    });
}

/// The decoration box both value-based outlined fields give their BasicTextField (Compose's `decorationBox = {
/// innerTextField -> OutlinedTextFieldDefaults.DecorationBox(…) }`): the outlined container in `shape`. The slots:
/// label, placeholder, leading and trailing icons, prefix, suffix, supporting text.
#[allow(clippy::too_many_arguments)]
fn outlined_value_decoration_box(
    text: String,
    enabled: bool,
    single_line: bool,
    visual_transformation: VisualTransformation,
    source: InteractionSource,
    is_error: bool,
    slots: [Option<TextFieldSlot>; 7],
    colors: TextFieldColors,
    shape: Arc<dyn Shape>,
) -> DecorationBox {
    Rc::new(move |inner_text_field: &dyn Fn()| {
        let [label, placeholder, leading_icon, trailing_icon, prefix, suffix, supporting_text] = slots.clone();
        let (container_source, shape) = (source.clone(), shape.clone());
        let container: TextFieldSlot = Rc::new(move || {
            named_args!(OutlinedTextFieldDefaults.Container(
                enabled,
                is_error,
                container_source.clone(),
                colors = colors,
                shape = shape.clone()
            ));
        });
        named_args!(OutlinedTextFieldDefaults.DecorationBox(
            &text,
            inner_text_field,
            enabled,
            single_line,
            visual_transformation.clone(),
            source.clone(),
            placeholder = placeholder,
            label = label,
            leading_icon = leading_icon,
            trailing_icon = trailing_icon,
            prefix = prefix,
            suffix = suffix,
            supporting_text = supporting_text,
            is_error = is_error,
            colors = colors,
            container = Some(container),
        ));
    })
}

/// The outline's cut for the minimized label (Compose's internal `Modifier.outlineCutout`).
pub(crate) trait OutlineCutoutModifiers {
    /// What is drawn below, but where the label of `label_size` (read as it draws; none while its width is 0)
    /// sits across the top edge, `alignment` placing it between `padding_values`' sides, 4 dp more each side.
    fn outline_cutout(
        self,
        label_size: impl Fn() -> Size + 'static,
        alignment: HorizontalAlignment,
        padding_values: PaddingValues,
    ) -> Modifier;
}

impl OutlineCutoutModifiers for Modifier {
    fn outline_cutout(
        self,
        label_size: impl Fn() -> Size + 'static,
        alignment: HorizontalAlignment,
        padding_values: PaddingValues,
    ) -> Modifier {
        self.draw_with_content(move |d| {
            let label_size_value = label_size();
            let label_width = label_size_value.width;
            if label_width > 0.0 {
                let inner_padding = d.to_px(OutlinedTextFieldInnerPadding);
                let layout_direction = d.layout_direction();
                let size = d.size();
                let left_padding = d.to_px(padding_values.calculate_left_padding(layout_direction));
                let right_padding = d.to_px(padding_values.calculate_right_padding(layout_direction));
                let label_center = alignment.align(
                    round(label_width),
                    round(size.width - left_padding - right_padding),
                    layout_direction,
                ) as f32
                    + left_padding
                    + (label_width / 2.0);
                let left = (label_center - (label_width / 2.0) - inner_padding).max(0.0);
                let right = (label_center + (label_width / 2.0) + inner_padding).min(size.width);
                let label_height = label_size_value.height;
                d.clip_rect_with(left, -label_height / 2.0, right, label_height / 2.0, ClipOp::Difference, |d| {
                    d.draw_content()
                });
            } else {
                d.draw_content();
            }
        })
    }
}
