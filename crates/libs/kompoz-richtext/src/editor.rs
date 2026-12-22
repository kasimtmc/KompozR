//! The editors and the text shown (Compose Rich Editor's `RichTextEditor`, `OutlinedRichTextEditor`,
//! `BasicRichTextEditor`, `RichText`, `BasicRichText`, `RichTextEditorDefaults`): Material's value-based text fields
//! (and foundation's) editing a [`RichTextState`]'s value, showing its model through a visual transformation — the
//! list markers before items, its styles and paragraph styles, the offsets mapped around the markers — and taking
//! what the user types into the model (its runs, paragraphs, lists and shortcuts).

use crate::model::ShowEnv;
use crate::state::{RichTextState, show_env};
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::selection::TextSelectionColors;
use kompoz_graphics::{Brush, Color, Shape, SolidColor, TextUnit};
use kompoz_material3::{
    LocalTextStyle, OutlinedTextFieldDefaults, Text, TextFieldColors, TextFieldDefaults, TextFieldSlot,
};
// (the value-based fields Material deprecated for the state-based ones: Compose Rich Editor's editors are built on
// them, editing a `TextFieldValue` through a visual transformation)
#[allow(deprecated)]
use kompoz_material3::{ValueOutlinedTextField, ValueTextField};
use kompoz_runtime::{kompozable, named, named_args};
use kompoz_text::input::{OffsetMapping, TextFieldValue, TransformedText, VisualTransformation};
use kompoz_text::{
    FontFamily, FontStyle, FontWeight, SpanStyle, TextAlign, TextDecoration, TextMeasurer, TextOverflow, TextStyle,
};
use kompoz_ui::Modifier;
use kompoz_ui::input::{Key, KeyEvent, KeyEventType};
use kompoz_ui::platform::LocalDensity;
use kompoz_ui::text::remember_text_measurer;
use std::rc::Rc;
use std::sync::Arc;

/// How the state is shown: the theme's colors and type, its markers measured by `measurer` in `style`.
fn env_with(links: bool, style: &TextStyle, measurer: Rc<TextMeasurer>) -> ShowEnv {
    let size = if style.font_size.is_sp() { style.font_size.value() } else { 16.0 };
    let mut env = show_env(links, size);
    let density = LocalDensity.current();
    let style = style.clone();
    let scale = (density.density * density.font_scale).max(0.01);
    env.measure = Some(Box::new(move |marker: &str| {
        let layout = named_args!(measurer.measure(marker.to_string(), style = style.clone()));
        layout.size().width as f32 / scale
    }));
    env
}

/// The model as the field shows it (markers, styles, paragraph styles; offsets mapped around the markers), and
/// the field's edits taken into the model; the editors' keys (history, styles, list levels) on `modifier`.
fn editor_parts(
    state: &RichTextState,
    style: &TextStyle,
    measurer: Rc<TextMeasurer>,
    modifier: Modifier,
) -> (TextFieldValue, Rc<dyn Fn(TextFieldValue)>, VisualTransformation, Modifier) {
    // (shown again as the model changes: its styles, its lists — the value's text alone may stay the same)
    let shown = Rc::new(state.shown(&env_with(false, style, measurer)));
    let model_text = state.to_text();
    let value = state.text_field_value();
    // (what the model was when composed: a text the field filters that isn't its text — one the field made and
    // the state hasn't taken yet — shown as it is)
    let transformation = VisualTransformation::new(move |text| {
        if text.text() != model_text {
            return TransformedText::new(text.clone(), OffsetMapping::Identity);
        }
        let (a, b) = (shown.clone(), shown.clone());
        TransformedText::new(shown.text.clone(), OffsetMapping::new(move |o| a.to_shown(o), move |o| b.to_value(o)))
    });
    let edited = state.clone();
    let on_value_change: Rc<dyn Fn(TextFieldValue)> = Rc::new(move |v| edited.user_edit(v));
    let keyed = state.clone();
    let modifier = modifier.on_preview_key_event(move |e: &KeyEvent| editor_key(&keyed, e));
    (value, on_value_change, transformation, modifier)
}

/// Ctrl+Z / Ctrl+Shift+Z / Ctrl+Y: the history; Ctrl+B, Ctrl+I, Ctrl+U: bold, italic, underline; Tab and Shift+Tab
/// in a list: its level (Command for Ctrl on macOS).
fn editor_key(state: &RichTextState, e: &KeyEvent) -> bool {
    if e.r#type != KeyEventType::KeyDown {
        return false;
    }
    let ctrl = e.is_ctrl_pressed() || e.is_meta_pressed();
    let span = |s: SpanStyle| state.toggle_span_style(s);
    match e.key {
        Key::Z if ctrl => {
            if e.is_shift_pressed() {
                state.history().redo();
            } else {
                state.history().undo();
            }
            true
        }
        Key::Y if ctrl => {
            state.history().redo();
            true
        }
        Key::B if ctrl => {
            span(SpanStyle { font_weight: Some(FontWeight::Bold), ..SpanStyle::Default });
            true
        }
        Key::I if ctrl => {
            span(SpanStyle { font_style: Some(FontStyle::Italic), ..SpanStyle::Default });
            true
        }
        Key::U if ctrl => {
            span(SpanStyle { text_decoration: Some(TextDecoration::Underline), ..SpanStyle::Default });
            true
        }
        Key::Tab if !ctrl && state.is_list() => {
            if e.is_shift_pressed() {
                if !state.can_decrease_list_level() {
                    return false;
                }
                state.decrease_list_level();
            } else {
                if !state.can_increase_list_level() {
                    return false;
                }
                state.increase_list_level();
            }
            true
        }
        _ => false,
    }
}

/// A filled text field editing `state`'s rich text (Compose Rich Editor's `RichTextEditor`): Material's
/// `TextField(value, onValueChange, …)` with the state's text shown styled, its list markers before items; its
/// keys Ctrl+Z / Ctrl+Shift+Z (Ctrl+Y), Ctrl+B, Ctrl+I, Ctrl+U, Tab and Shift+Tab in a list. The other parameters
/// as the text field's.
#[kompozable]
#[allow(clippy::too_many_arguments, deprecated)] // (the value-based field, above)
pub fn RichTextEditor(
    state: RichTextState,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(None)] label: Option<TextFieldSlot>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] trailing_icon: Option<TextFieldSlot>,
    #[default(None)] supporting_text: Option<TextFieldSlot>,
    #[default(false)] is_error: bool,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(KeyboardActions::Default)] keyboard_actions: KeyboardActions,
    #[default(false)] single_line: bool,
    #[default(i32::MAX)] max_lines: i32,
    #[default(1)] min_lines: i32,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(TextFieldDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(TextFieldDefaults.colors())] colors: TextFieldColors,
) {
    let measurer = remember_text_measurer();
    let (value, on_value_change, transformation, modifier) = editor_parts(&state, &text_style, measurer, modifier);
    ValueTextField(
        value,
        move |v| on_value_change(v),
        modifier = modifier,
        enabled = enabled,
        read_only = read_only,
        text_style = text_style,
        label = label,
        placeholder = placeholder,
        leading_icon = leading_icon,
        trailing_icon = trailing_icon,
        supporting_text = supporting_text,
        is_error = is_error,
        visual_transformation = transformation,
        keyboard_options = keyboard_options,
        keyboard_actions = keyboard_actions,
        single_line = single_line,
        max_lines = if single_line { 1 } else { max_lines },
        min_lines = min_lines,
        interaction_source = interaction_source,
        shape = shape,
        colors = colors,
    );
}

/// An outlined text field editing `state`'s rich text (Compose Rich Editor's `OutlinedRichTextEditor`): as
/// [`RichTextEditor`], on Material's `OutlinedTextField(value, onValueChange, …)`.
#[kompozable]
#[allow(clippy::too_many_arguments, deprecated)] // (the value-based field, above)
pub fn OutlinedRichTextEditor(
    state: RichTextState,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(None)] label: Option<TextFieldSlot>,
    #[default(None)] placeholder: Option<TextFieldSlot>,
    #[default(None)] leading_icon: Option<TextFieldSlot>,
    #[default(None)] trailing_icon: Option<TextFieldSlot>,
    #[default(None)] supporting_text: Option<TextFieldSlot>,
    #[default(false)] is_error: bool,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(KeyboardActions::Default)] keyboard_actions: KeyboardActions,
    #[default(false)] single_line: bool,
    #[default(i32::MAX)] max_lines: i32,
    #[default(1)] min_lines: i32,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(OutlinedTextFieldDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(OutlinedTextFieldDefaults.colors())] colors: TextFieldColors,
) {
    let measurer = remember_text_measurer();
    let (value, on_value_change, transformation, modifier) = editor_parts(&state, &text_style, measurer, modifier);
    ValueOutlinedTextField(
        value,
        move |v| on_value_change(v),
        modifier = modifier,
        enabled = enabled,
        read_only = read_only,
        text_style = text_style,
        label = label,
        placeholder = placeholder,
        leading_icon = leading_icon,
        trailing_icon = trailing_icon,
        supporting_text = supporting_text,
        is_error = is_error,
        visual_transformation = transformation,
        keyboard_options = keyboard_options,
        keyboard_actions = keyboard_actions,
        single_line = single_line,
        max_lines = if single_line { 1 } else { max_lines },
        min_lines = min_lines,
        interaction_source = interaction_source,
        shape = shape,
        colors = colors,
    );
}

/// A field editing `state`'s rich text with no decoration of its own (Compose Rich Editor's
/// `BasicRichTextEditor`): foundation's `BasicTextField(value, onValueChange, …)`, `decoration_box` around it; as
/// [`RichTextEditor`] otherwise.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn BasicRichTextEditor(
    state: RichTextState,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(TextStyle::Default)] text_style: TextStyle,
    #[default(KeyboardOptions::Default)] keyboard_options: KeyboardOptions,
    #[default(KeyboardActions::Default)] keyboard_actions: KeyboardActions,
    #[default(false)] single_line: bool,
    #[default(i32::MAX)] max_lines: i32,
    #[default(1)] min_lines: i32,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(SolidColor(Color::Black))] cursor_brush: Brush,
    #[default(None)] decoration_box: Option<DecorationBox>,
) {
    let measurer = remember_text_measurer();
    let (value, on_value_change, transformation, modifier) = editor_parts(&state, &text_style, measurer, modifier);
    BasicTextFieldValue(
        value,
        move |v| on_value_change(v),
        modifier = modifier,
        enabled = enabled,
        read_only = read_only,
        text_style = text_style,
        keyboard_options = keyboard_options,
        keyboard_actions = keyboard_actions,
        single_line = single_line,
        max_lines = if single_line { 1 } else { max_lines },
        min_lines = min_lines,
        visual_transformation = transformation,
        interaction_source = interaction_source,
        cursor_brush = cursor_brush,
        decoration_box = decoration_box,
    );
}

/// `state`'s rich text shown, not editable (Compose Rich Editor's `RichText`): Material's `Text` of its styled
/// text and list markers, its links opened with `LocalUriHandler`. The other parameters as Text's.
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn RichText(
    state: RichTextState,
    #[default(Modifier)] modifier: Modifier,
    #[default(Color::Unspecified)] color: Color,
    #[default(TextUnit::Unspecified)] font_size: TextUnit,
    #[default(None)] font_style: Option<FontStyle>,
    #[default(None)] font_weight: Option<FontWeight>,
    #[default(None)] font_family: Option<FontFamily>,
    #[default(TextUnit::Unspecified)] letter_spacing: TextUnit,
    #[default(None)] text_decoration: Option<TextDecoration>,
    #[default(None)] text_align: Option<TextAlign>,
    #[default(TextUnit::Unspecified)] line_height: TextUnit,
    #[default(TextOverflow::Clip)] overflow: TextOverflow,
    #[default(true)] soft_wrap: bool,
    #[default(usize::MAX)] max_lines: usize,
    #[default(1)] min_lines: usize,
    #[default(None)] on_text_layout: Option<OnTextLayout>,
    #[default(LocalTextStyle.current())] style: TextStyle,
) {
    let measurer = remember_text_measurer();
    let shown = state.shown(&env_with(true, &style, measurer));
    Text(
        shown.text,
        modifier = modifier,
        color = color,
        font_size = font_size,
        font_style = font_style,
        font_weight = font_weight,
        font_family = font_family,
        letter_spacing = letter_spacing,
        text_decoration = text_decoration,
        text_align = text_align,
        line_height = line_height,
        overflow = overflow,
        soft_wrap = soft_wrap,
        max_lines = max_lines,
        min_lines = min_lines,
        on_text_layout = on_text_layout,
        style = style,
    );
}

/// `state`'s rich text shown as foundation's `BasicText` (Compose Rich Editor's `BasicRichText`).
#[kompozable]
pub fn BasicRichText(
    state: RichTextState,
    #[default(Modifier)] modifier: Modifier,
    #[default(TextStyle::Default)] style: TextStyle,
) {
    let measurer = remember_text_measurer();
    let shown = state.shown(&env_with(true, &style, measurer));
    BasicText(shown.text, modifier = modifier, style = style);
}

/// The editors' colors (Compose Rich Editor's `RichTextEditorDefaults`): a filled and an outlined text field's.
pub struct RichTextEditorDefaults;

#[named]
impl RichTextEditorDefaults {
    /// The filled editor's colors (Compose Rich Editor's `richTextEditorColors(…)`): what isn't given the
    /// theme's, as `TextFieldDefaults.colors(…)`.
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn rich_text_editor_colors(
        &self,
        #[default(Color::Unspecified)] focused_text_color: Color,
        #[default(Color::Unspecified)] unfocused_text_color: Color,
        #[default(Color::Unspecified)] disabled_text_color: Color,
        #[default(Color::Unspecified)] error_text_color: Color,
        #[default(Color::Unspecified)] focused_container_color: Color,
        #[default(Color::Unspecified)] unfocused_container_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] error_container_color: Color,
        #[default(Color::Unspecified)] cursor_color: Color,
        #[default(Color::Unspecified)] error_cursor_color: Color,
        #[default(None)] selection_colors: Option<TextSelectionColors>,
        #[default(Color::Unspecified)] focused_indicator_color: Color,
        #[default(Color::Unspecified)] unfocused_indicator_color: Color,
        #[default(Color::Unspecified)] disabled_indicator_color: Color,
        #[default(Color::Unspecified)] error_indicator_color: Color,
        #[default(Color::Unspecified)] focused_leading_icon_color: Color,
        #[default(Color::Unspecified)] unfocused_leading_icon_color: Color,
        #[default(Color::Unspecified)] disabled_leading_icon_color: Color,
        #[default(Color::Unspecified)] error_leading_icon_color: Color,
        #[default(Color::Unspecified)] focused_trailing_icon_color: Color,
        #[default(Color::Unspecified)] unfocused_trailing_icon_color: Color,
        #[default(Color::Unspecified)] disabled_trailing_icon_color: Color,
        #[default(Color::Unspecified)] error_trailing_icon_color: Color,
        #[default(Color::Unspecified)] focused_label_color: Color,
        #[default(Color::Unspecified)] unfocused_label_color: Color,
        #[default(Color::Unspecified)] disabled_label_color: Color,
        #[default(Color::Unspecified)] error_label_color: Color,
        #[default(Color::Unspecified)] focused_placeholder_color: Color,
        #[default(Color::Unspecified)] unfocused_placeholder_color: Color,
        #[default(Color::Unspecified)] disabled_placeholder_color: Color,
        #[default(Color::Unspecified)] error_placeholder_color: Color,
        #[default(Color::Unspecified)] focused_supporting_text_color: Color,
        #[default(Color::Unspecified)] unfocused_supporting_text_color: Color,
        #[default(Color::Unspecified)] disabled_supporting_text_color: Color,
        #[default(Color::Unspecified)] error_supporting_text_color: Color,
        #[default(Color::Unspecified)] focused_prefix_color: Color,
        #[default(Color::Unspecified)] unfocused_prefix_color: Color,
        #[default(Color::Unspecified)] disabled_prefix_color: Color,
        #[default(Color::Unspecified)] error_prefix_color: Color,
        #[default(Color::Unspecified)] focused_suffix_color: Color,
        #[default(Color::Unspecified)] unfocused_suffix_color: Color,
        #[default(Color::Unspecified)] disabled_suffix_color: Color,
        #[default(Color::Unspecified)] error_suffix_color: Color,
    ) -> TextFieldColors {
        named_args!(TextFieldDefaults.colors(
            focused_text_color = focused_text_color,
            unfocused_text_color = unfocused_text_color,
            disabled_text_color = disabled_text_color,
            error_text_color = error_text_color,
            focused_container_color = focused_container_color,
            unfocused_container_color = unfocused_container_color,
            disabled_container_color = disabled_container_color,
            error_container_color = error_container_color,
            cursor_color = cursor_color,
            error_cursor_color = error_cursor_color,
            selection_colors = selection_colors,
            focused_indicator_color = focused_indicator_color,
            unfocused_indicator_color = unfocused_indicator_color,
            disabled_indicator_color = disabled_indicator_color,
            error_indicator_color = error_indicator_color,
            focused_leading_icon_color = focused_leading_icon_color,
            unfocused_leading_icon_color = unfocused_leading_icon_color,
            disabled_leading_icon_color = disabled_leading_icon_color,
            error_leading_icon_color = error_leading_icon_color,
            focused_trailing_icon_color = focused_trailing_icon_color,
            unfocused_trailing_icon_color = unfocused_trailing_icon_color,
            disabled_trailing_icon_color = disabled_trailing_icon_color,
            error_trailing_icon_color = error_trailing_icon_color,
            focused_label_color = focused_label_color,
            unfocused_label_color = unfocused_label_color,
            disabled_label_color = disabled_label_color,
            error_label_color = error_label_color,
            focused_placeholder_color = focused_placeholder_color,
            unfocused_placeholder_color = unfocused_placeholder_color,
            disabled_placeholder_color = disabled_placeholder_color,
            error_placeholder_color = error_placeholder_color,
            focused_supporting_text_color = focused_supporting_text_color,
            unfocused_supporting_text_color = unfocused_supporting_text_color,
            disabled_supporting_text_color = disabled_supporting_text_color,
            error_supporting_text_color = error_supporting_text_color,
            focused_prefix_color = focused_prefix_color,
            unfocused_prefix_color = unfocused_prefix_color,
            disabled_prefix_color = disabled_prefix_color,
            error_prefix_color = error_prefix_color,
            focused_suffix_color = focused_suffix_color,
            unfocused_suffix_color = unfocused_suffix_color,
            disabled_suffix_color = disabled_suffix_color,
            error_suffix_color = error_suffix_color,
        ))
    }

    /// The outlined editor's colors (Compose Rich Editor's `outlinedRichTextEditorColors(…)`): what isn't
    /// given the theme's, as `OutlinedTextFieldDefaults.colors(…)`.
    #[track_caller]
    #[allow(clippy::too_many_arguments)]
    pub fn outlined_rich_text_editor_colors(
        &self,
        #[default(Color::Unspecified)] focused_text_color: Color,
        #[default(Color::Unspecified)] unfocused_text_color: Color,
        #[default(Color::Unspecified)] disabled_text_color: Color,
        #[default(Color::Unspecified)] error_text_color: Color,
        #[default(Color::Unspecified)] focused_container_color: Color,
        #[default(Color::Unspecified)] unfocused_container_color: Color,
        #[default(Color::Unspecified)] disabled_container_color: Color,
        #[default(Color::Unspecified)] error_container_color: Color,
        #[default(Color::Unspecified)] cursor_color: Color,
        #[default(Color::Unspecified)] error_cursor_color: Color,
        #[default(None)] selection_colors: Option<TextSelectionColors>,
        #[default(Color::Unspecified)] focused_border_color: Color,
        #[default(Color::Unspecified)] unfocused_border_color: Color,
        #[default(Color::Unspecified)] disabled_border_color: Color,
        #[default(Color::Unspecified)] error_border_color: Color,
        #[default(Color::Unspecified)] focused_leading_icon_color: Color,
        #[default(Color::Unspecified)] unfocused_leading_icon_color: Color,
        #[default(Color::Unspecified)] disabled_leading_icon_color: Color,
        #[default(Color::Unspecified)] error_leading_icon_color: Color,
        #[default(Color::Unspecified)] focused_trailing_icon_color: Color,
        #[default(Color::Unspecified)] unfocused_trailing_icon_color: Color,
        #[default(Color::Unspecified)] disabled_trailing_icon_color: Color,
        #[default(Color::Unspecified)] error_trailing_icon_color: Color,
        #[default(Color::Unspecified)] focused_label_color: Color,
        #[default(Color::Unspecified)] unfocused_label_color: Color,
        #[default(Color::Unspecified)] disabled_label_color: Color,
        #[default(Color::Unspecified)] error_label_color: Color,
        #[default(Color::Unspecified)] focused_placeholder_color: Color,
        #[default(Color::Unspecified)] unfocused_placeholder_color: Color,
        #[default(Color::Unspecified)] disabled_placeholder_color: Color,
        #[default(Color::Unspecified)] error_placeholder_color: Color,
        #[default(Color::Unspecified)] focused_supporting_text_color: Color,
        #[default(Color::Unspecified)] unfocused_supporting_text_color: Color,
        #[default(Color::Unspecified)] disabled_supporting_text_color: Color,
        #[default(Color::Unspecified)] error_supporting_text_color: Color,
        #[default(Color::Unspecified)] focused_prefix_color: Color,
        #[default(Color::Unspecified)] unfocused_prefix_color: Color,
        #[default(Color::Unspecified)] disabled_prefix_color: Color,
        #[default(Color::Unspecified)] error_prefix_color: Color,
        #[default(Color::Unspecified)] focused_suffix_color: Color,
        #[default(Color::Unspecified)] unfocused_suffix_color: Color,
        #[default(Color::Unspecified)] disabled_suffix_color: Color,
        #[default(Color::Unspecified)] error_suffix_color: Color,
    ) -> TextFieldColors {
        named_args!(OutlinedTextFieldDefaults.colors(
            focused_text_color = focused_text_color,
            unfocused_text_color = unfocused_text_color,
            disabled_text_color = disabled_text_color,
            error_text_color = error_text_color,
            focused_container_color = focused_container_color,
            unfocused_container_color = unfocused_container_color,
            disabled_container_color = disabled_container_color,
            error_container_color = error_container_color,
            cursor_color = cursor_color,
            error_cursor_color = error_cursor_color,
            selection_colors = selection_colors,
            focused_border_color = focused_border_color,
            unfocused_border_color = unfocused_border_color,
            disabled_border_color = disabled_border_color,
            error_border_color = error_border_color,
            focused_leading_icon_color = focused_leading_icon_color,
            unfocused_leading_icon_color = unfocused_leading_icon_color,
            disabled_leading_icon_color = disabled_leading_icon_color,
            error_leading_icon_color = error_leading_icon_color,
            focused_trailing_icon_color = focused_trailing_icon_color,
            unfocused_trailing_icon_color = unfocused_trailing_icon_color,
            disabled_trailing_icon_color = disabled_trailing_icon_color,
            error_trailing_icon_color = error_trailing_icon_color,
            focused_label_color = focused_label_color,
            unfocused_label_color = unfocused_label_color,
            disabled_label_color = disabled_label_color,
            error_label_color = error_label_color,
            focused_placeholder_color = focused_placeholder_color,
            unfocused_placeholder_color = unfocused_placeholder_color,
            disabled_placeholder_color = disabled_placeholder_color,
            error_placeholder_color = error_placeholder_color,
            focused_supporting_text_color = focused_supporting_text_color,
            unfocused_supporting_text_color = unfocused_supporting_text_color,
            disabled_supporting_text_color = disabled_supporting_text_color,
            error_supporting_text_color = error_supporting_text_color,
            focused_prefix_color = focused_prefix_color,
            unfocused_prefix_color = unfocused_prefix_color,
            disabled_prefix_color = disabled_prefix_color,
            error_prefix_color = error_prefix_color,
            focused_suffix_color = focused_suffix_color,
            unfocused_suffix_color = unfocused_suffix_color,
            disabled_suffix_color = disabled_suffix_color,
            error_suffix_color = error_suffix_color,
        ))
    }
}
