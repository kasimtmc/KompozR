//! Material's filled text field, as Compose's TextField.kt: a field on a filled container with an indicator line
//! along its bottom, its label inside it (at the text's place while empty and unfocused, minimized above the text
//! otherwise) or above it, a placeholder, icons, a prefix and suffix, a supporting text below (laid out by the
//! layouts of [`text_field_impl`](crate::internal::text_field_impl), as Compose's 1.6 moved them) — and the
//! indicator line ([`IndicatorLineModifiers::indicator_line`], Compose's `Modifier.indicatorLine` and its node).
//! The value-based overloads are deprecated, as Compose's 1.6 deprecated them for the state-based one.
//!
//! Compose's overloads by their engine are composables of their own here: [`TextField`] (Kotlin's
//! `TextField(state: TextFieldState, …)`, on foundation's state-based `BasicTextField`), [`StringTextField`]
//! (`TextField(value: String, onValueChange, …)`) and [`ValueTextField`] (`TextField(value: TextFieldValue,
//! onValueChange, …)`), on foundation's `BasicTextFieldString` and `BasicTextFieldValue` — named before the field
//! as Material's other overloads are ([`ClickableSurface`](crate::ClickableSurface)), `TextFieldValue` being the
//! value's own type.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/TextField.kt` (Copyright 2022 The Android Open Source
//! Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).

// (the indicator line's trait, made by `#[named]`, declares its methods with all their parameters)
#![allow(clippy::too_many_arguments)]
// (the value-based fields, deprecated as Compose's, decorate with the deprecated value-based decoration box)
#![allow(deprecated)]

use crate::internal::interaction_tracker::InteractionTracker;
use crate::internal::node_transition::{AnimatedValue, NodeTransition};
use crate::internal::strings::{Strings, get_string};
use crate::internal::text_field_impl::TextFieldImplModifiers;
use crate::material_theme::MaterialTheme;
use crate::motion_scheme::MotionScheme;
use crate::text::LocalTextStyle;
use crate::text_field_defaults::{
    TextFieldColors, TextFieldDefaults, TextFieldInnerDecorator, TextFieldLabel, TextFieldLabelPosition, TextFieldSlot,
    default_text_field_colors, inner_decorated, inner_decorated_box,
};
use crate::tokens::FilledTextFieldTokens;
use kompoz_animation::{AnimationSpec, AnimationVector1D, AnimationVector4D, snap};
use kompoz_foundation::prelude::*;
use kompoz_foundation::text::input::internal::OnTextFieldLayout;
use kompoz_graphics::{Color, Dp, Path, PathDirection, PathOperation, Rect, Shape, SolidColor};
use kompoz_runtime::{KompozitionLocalProvider, kompozable, named, named_args, remember};
use kompoz_text::TextStyle;
use kompoz_text::input::{TextFieldValue, VisualTransformation};
use kompoz_ui::draw::{CacheDrawModifierNode, CacheDrawScope, DrawResult};
use kompoz_ui::modifier::DelegatedNode;
use kompoz_ui::{Alignment, Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle, node_capabilities};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// A filled text field editing `state` (Compose's `TextField(state: TextFieldState, …)`, on foundation's
/// state-based `BasicTextField`): the text in `text_style` (its color, where it has none, `colors`' text color of
/// the field's state), the cursor in `colors`' cursor color, the selection in its selection colors; at least
/// [`TextFieldDefaults::MinWidth`] by [`TextFieldDefaults::MinHeight`]; decorated by
/// [`TextFieldDefaults`]`.decorator(…)` on its [`Container`](TextFieldDefaults::Container) in `shape`. `label`
/// goes where `label_position` says (inside by default; a deprecated attached one inside; cut into the container's
/// top edge, half its height above the field, for a cutout one); `content_padding` `None`: by the label (Compose's
/// default), `scroll_state` `None`: one remembered (Compose's `rememberScrollState()`). In error (`is_error`) it
/// tells accessibility the default error message. The other parameters as `BasicTextField`'s.
///
/// `inner_decorator` (KompozR's own: Compose's fields have none) holds what goes
/// where the text goes — the inner text field and more around it (ChipTextField's chips) — laid out by the field as
/// its text would be.
///
/// Kotlin: `TextField(state: TextFieldState, modifier: Modifier = Modifier)`
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn TextField(
    state: TextFieldState,
    #[default(Modifier)] modifier: Modifier,
    #[default(true)] enabled: bool,
    #[default(false)] read_only: bool,
    #[default(LocalTextStyle.current())] text_style: TextStyle,
    #[default(TextFieldLabelPosition::inside(false, Alignment::Start, Alignment::Start))]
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
    #[default(TextFieldDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(TextFieldDefaults.colors())] colors: TextFieldColors,
    #[default(None)] content_padding: Option<PaddingValues>,
    #[default(None)] interaction_source: Option<MutableInteractionSource>,
    #[default(None)] inner_decorator: Option<TextFieldInnerDecorator>,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    let merged_text_style = merged_text_style(&text_style, &interaction_source, &colors, enabled, is_error);
    let error_message = get_string(Strings::DefaultErrorMessage);
    let content_padding =
        content_padding.unwrap_or_else(|| TextFieldDefaults.default_content_padding(label.is_some(), &label_position));
    let label_position = TextFieldDefaults.normalize(label_position);
    let label_room = Modifier.top_padding_for_label_cutout(label.is_some(), &label_position);
    KompozitionLocalProvider(&[LocalTextSelectionColors.provides(colors.text_selection_colors)], move || {
        let source = interaction_source.as_interaction_source();
        let container_source = source.clone();
        let container: TextFieldSlot = Rc::new(move || {
            TextFieldDefaults.Container(
                enabled,
                is_error,
                container_source.clone(),
                colors = colors,
                shape = shape.clone(),
            );
        });
        let decorator = TextFieldDefaults.decorator(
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
                .default_min_size(min_width = TextFieldDefaults::MinWidth, min_height = TextFieldDefaults::MinHeight),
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

/// A filled text field of the text `value` (Compose's `TextField(value: String, onValueChange, …)`, on
/// foundation's `BasicTextFieldString`): each text the user makes given to `on_value_change`; decorated by
/// [`TextFieldDefaults`]`.DecorationBox(…)` (its label attached), its container in `shape`. `max_lines`: one
/// when `single_line`, whatever it says (Compose's default `if (singleLine) 1 else Int.MAX_VALUE`). The other
/// parameters as [`TextField`]'s and `BasicTextFieldString`'s.
///
/// `inner_decorator` (KompozR's own: Compose's fields have none) holds what goes
/// where the text goes — the inner text field and more around it (ChipTextField's chips) — laid out by the field as
/// its text would be.
///
/// Deprecated as Compose's: the state-based [`TextField`] replaces it.
///
/// Kotlin: `TextField(value: String, onValueChange: (String) -> Unit, modifier: Modifier = Modifier)`
#[deprecated(
    note = "Use the TextField(state: TextFieldState, ...) overload instead. To migrate: create a TextFieldState via rememberTextFieldState(initialText) in composition or TextFieldState(initialText) in a state holder; read text from state.text and update it programmatically via state.edit { ... } or state.setTextAndPlaceCursorAtEnd(text); observe text changes for side effects via snapshotFlow { state.text }.collect { ... }; and replace onValueChange input filtering with InputTransformation, visualTransformation with OutputTransformation (or SecureTextField for passwords), singleLine/maxLines/minLines with TextFieldLineLimits, and keyboardActions with KeyboardActionHandler. See https://developer.android.com/develop/ui/compose/text/migrate-state-based for full migration guidance."
)]
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn StringTextField(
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
    #[default(TextFieldDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(TextFieldDefaults.colors())] colors: TextFieldColors,
    #[default(None)] inner_decorator: Option<TextFieldInnerDecorator>,
) {
    let value: String = value;
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    let merged_text_style = merged_text_style(&text_style, &interaction_source, &colors, enabled, is_error);
    let error_message = get_string(Strings::DefaultErrorMessage);
    let on_value_change = Rc::new(on_value_change);
    KompozitionLocalProvider(&[LocalTextSelectionColors.provides(colors.text_selection_colors)], move || {
        let source = interaction_source.as_interaction_source();
        let (text, transformation) = (value.clone(), visual_transformation.clone());
        let slots = [
            label.clone(),
            placeholder.clone(),
            leading_icon.clone(),
            trailing_icon.clone(),
            prefix.clone(),
            suffix.clone(),
            supporting_text.clone(),
        ];
        let shape = shape.clone();
        let decoration_box: DecorationBox = Rc::new(move |inner_text_field: &dyn Fn()| {
            let [label, placeholder, leading_icon, trailing_icon, prefix, suffix, supporting_text] = slots.clone();
            named_args!(TextFieldDefaults.DecorationBox(
                &text,
                inner_text_field,
                enabled,
                single_line,
                transformation.clone(),
                source.clone(),
                placeholder = placeholder,
                label = label,
                leading_icon = leading_icon,
                trailing_icon = trailing_icon,
                prefix = prefix,
                suffix = suffix,
                supporting_text = supporting_text,
                shape = shape.clone(),
                is_error = is_error,
                colors = colors,
            ));
        });
        let on_value_change = on_value_change.clone();
        BasicTextFieldString(
            value.clone(),
            move |it: String| on_value_change(it),
            modifier = modifier
                .clone()
                .default_error_semantics(is_error, error_message.clone())
                .default_min_size(min_width = TextFieldDefaults::MinWidth, min_height = TextFieldDefaults::MinHeight),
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

/// A filled text field of `value` — its text, selection and composition (Compose's `TextField(value:
/// TextFieldValue, onValueChange, …)`, on foundation's `BasicTextFieldValue`): each value the user makes given to
/// `on_value_change`; as [`StringTextField`] otherwise.
///
/// `inner_decorator` (KompozR's own: Compose's fields have none) holds what goes
/// where the text goes — the inner text field and more around it (ChipTextField's chips) — laid out by the field as
/// its text would be.
///
/// Deprecated as Compose's: the state-based [`TextField`] replaces it.
///
/// Kotlin: `TextField(value: TextFieldValue, onValueChange: (TextFieldValue) -> Unit, modifier: Modifier = Modifier)`
#[deprecated(
    note = "Use the TextField(state: TextFieldState, ...) overload instead. To migrate: create a TextFieldState via rememberTextFieldState(initialText, initialSelection) in composition or TextFieldState(initialText, initialSelection) in a state holder; read text and selection from state.text and state.selection, and update them programmatically via state.edit { ... } or state.setTextAndPlaceCursorAtEnd(text); observe changes for side effects via snapshotFlow { state.text }.collect { ... }; and replace onValueChange input filtering with InputTransformation, visualTransformation with OutputTransformation (or SecureTextField for passwords), singleLine/maxLines/minLines with TextFieldLineLimits, and keyboardActions with KeyboardActionHandler. See https://developer.android.com/develop/ui/compose/text/migrate-state-based for full migration guidance."
)]
#[kompozable]
#[allow(clippy::too_many_arguments)]
pub fn ValueTextField(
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
    #[default(TextFieldDefaults::shape())] shape: Arc<dyn Shape>,
    #[default(TextFieldDefaults.colors())] colors: TextFieldColors,
    #[default(None)] inner_decorator: Option<TextFieldInnerDecorator>,
) {
    let interaction_source = interaction_source.unwrap_or_else(|| remember(MutableInteractionSource::new));
    let merged_text_style = merged_text_style(&text_style, &interaction_source, &colors, enabled, is_error);
    let error_message = get_string(Strings::DefaultErrorMessage);
    let on_value_change = Rc::new(on_value_change);
    KompozitionLocalProvider(&[LocalTextSelectionColors.provides(colors.text_selection_colors)], move || {
        let source = interaction_source.as_interaction_source();
        let (text, transformation) = (value.text().to_string(), visual_transformation.clone());
        let slots = [
            label.clone(),
            placeholder.clone(),
            leading_icon.clone(),
            trailing_icon.clone(),
            prefix.clone(),
            suffix.clone(),
            supporting_text.clone(),
        ];
        let shape = shape.clone();
        let decoration_box: DecorationBox = Rc::new(move |inner_text_field: &dyn Fn()| {
            let [label, placeholder, leading_icon, trailing_icon, prefix, suffix, supporting_text] = slots.clone();
            named_args!(TextFieldDefaults.DecorationBox(
                &text,
                inner_text_field,
                enabled,
                single_line,
                transformation.clone(),
                source.clone(),
                placeholder = placeholder,
                label = label,
                leading_icon = leading_icon,
                trailing_icon = trailing_icon,
                prefix = prefix,
                suffix = suffix,
                supporting_text = supporting_text,
                shape = shape.clone(),
                is_error = is_error,
                colors = colors,
            ));
        });
        let on_value_change = on_value_change.clone();
        BasicTextFieldValue(
            value.clone(),
            move |it: TextFieldValue| on_value_change(it),
            modifier = modifier
                .clone()
                .default_error_semantics(is_error, error_message.clone())
                .default_min_size(min_width = TextFieldDefaults::MinWidth, min_height = TextFieldDefaults::MinHeight),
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

/// A field's text style (each field's `textStyle.merge(TextStyle(color = textColor))`): its own color, else
/// `colors`' text color of the field's state (focused as `interaction_source` says, read only then).
#[track_caller]
pub(crate) fn merged_text_style(
    text_style: &TextStyle,
    interaction_source: &MutableInteractionSource,
    colors: &TextFieldColors,
    enabled: bool,
    is_error: bool,
) -> TextStyle {
    let text_color = text_style.color.take_or_else(|| {
        let focused = interaction_source.collect_is_focused_as_state().get();
        colors.text_color(enabled, is_error, focused)
    });
    text_style.merge(&TextStyle { color: text_color, ..TextStyle::Default })
}

// ---- The indicator line ---------------------------------------------------------------------------------------

/// The filled field's indicator line (Compose's `TextFieldDefaults`' member extension `Modifier.indicatorLine`).
#[named(trait IndicatorLineModifiers)]
impl Modifier {
    /// A line along the bottom of the layout, cut by `text_field_shape` (the filled field's shape where `None`),
    /// in `colors`' indicator color of the field's state (the theme's filled field colors where `None`; focused as
    /// `interaction_source` says), `focused_indicator_line_thickness` thick focused and enabled,
    /// `unfocused_indicator_line_thickness` otherwise; its color and thickness animated by the theme's fast
    /// effects and fast spatial motions (snapped while disabled). Drawn over the content.
    ///
    /// Kotlin: `indicatorLine(enabled: Boolean, isError: Boolean, interactionSource: InteractionSource, colors: TextFieldColors? = null, textFieldShape: Shape? = null, focusedIndicatorLineThickness: Dp = FocusedIndicatorThickness, unfocusedIndicatorLineThickness: Dp = UnfocusedIndicatorThickness)`
    #[allow(clippy::too_many_arguments)]
    fn indicator_line(
        self,
        enabled: bool,
        is_error: bool,
        interaction_source: InteractionSource,
        #[default(None)] colors: Option<TextFieldColors>,
        #[default(None)] text_field_shape: Option<Arc<dyn Shape>>,
        #[default(TextFieldDefaults::FocusedIndicatorThickness)] focused_indicator_line_thickness: Dp,
        #[default(TextFieldDefaults::UnfocusedIndicatorThickness)] unfocused_indicator_line_thickness: Dp,
    ) -> Modifier {
        self.indicator_line_with(
            enabled,
            is_error,
            interaction_source,
            colors,
            text_field_shape,
            focused_indicator_line_thickness,
            unfocused_indicator_line_thickness,
        )
    }

    /// [`indicator_line`](IndicatorLineModifiers::indicator_line) with every parameter, for plain code.
    #[allow(clippy::too_many_arguments)]
    fn indicator_line_with(
        self,
        enabled: bool,
        is_error: bool,
        interaction_source: InteractionSource,
        colors: Option<TextFieldColors>,
        text_field_shape: Option<Arc<dyn Shape>>,
        focused_indicator_line_thickness: Dp,
        unfocused_indicator_line_thickness: Dp,
    ) -> Modifier {
        self.then_element(IndicatorLineElement {
            enabled,
            is_error,
            interaction_source,
            colors,
            text_field_shape,
            focused_indicator_line_thickness,
            unfocused_indicator_line_thickness,
        })
    }
}

/// Compose's internal `IndicatorLineElement` (a data class: equal by its values).
#[derive(Clone, PartialEq)]
struct IndicatorLineElement {
    enabled: bool,
    is_error: bool,
    interaction_source: InteractionSource,
    colors: Option<TextFieldColors>,
    text_field_shape: Option<Arc<dyn Shape>>,
    focused_indicator_line_thickness: Dp,
    unfocused_indicator_line_thickness: Dp,
}

impl ModifierNodeElement for IndicatorLineElement {
    type Node = IndicatorLineNode;

    fn create(&self) -> IndicatorLineNode {
        IndicatorLineNode::new(self.clone())
    }

    fn update(&self, node: &mut IndicatorLineNode) {
        node.update(self.clone());
    }

    fn name(&self) -> &'static str {
        "indicatorLine"
    }
}

/// What the indicator line's node, its tracker's coroutine, its transition's lambdas and its drawing share (the
/// state of Compose's internal `IndicatorLineNode`).
struct IndicatorLine {
    params: RefCell<IndicatorLineElement>,
    interactions: Rc<InteractionTracker>,
    transition: NodeTransition<IndicatorLine>,
    indicator_color: Rc<AnimatedValue<IndicatorLine, Color, AnimationVector4D>>,
    indicator_width: Rc<AnimatedValue<IndicatorLine, Dp, AnimationVector1D>>,
    handle: RefCell<Option<NodeHandle>>,
    draw_with_cache_modifier_node: RefCell<Option<DelegatedNode<CacheDrawModifierNode>>>,
}

impl IndicatorLine {
    fn cx(&self) -> Option<NodeCx> {
        self.handle.borrow().as_ref().and_then(NodeHandle::cx)
    }

    /// The colors given, else the theme's filled field colors (as the node reads its composition locals).
    fn colors(&self) -> TextFieldColors {
        if let Some(colors) = self.params.borrow().colors {
            return colors;
        }
        let cx = self.cx().expect("the indicator line reads the theme while attached");
        let theme = cx.current_value_of(MaterialTheme::LocalMaterialTheme());
        default_text_field_colors(&theme.color_scheme, cx.current_value_of(&LocalTextSelectionColors))
    }

    /// The shape given, else the theme's filled field shape.
    fn shape(&self) -> Arc<dyn Shape> {
        if let Some(shape) = self.params.borrow().text_field_shape.clone() {
            return shape;
        }
        let cx = self.cx().expect("the indicator line reads the theme while attached");
        cx.current_value_of(MaterialTheme::LocalMaterialTheme())
            .shapes
            .from_token(FilledTextFieldTokens::ContainerShape)
    }

    /// The theme's motion scheme (Compose's `currentValueOf(LocalMaterialTheme).motionScheme`).
    fn motion_scheme(&self) -> MotionScheme {
        let cx = self.cx().expect("the indicator line reads the theme while attached");
        cx.current_value_of(MaterialTheme::LocalMaterialTheme()).motion_scheme
    }

    /// The indicator doesn't animate while the text field is disabled (Compose's private `indicatorSpec`).
    fn indicator_spec<T: 'static>(&self, spec: Arc<dyn AnimationSpec<T>>) -> Arc<dyn AnimationSpec<T>> {
        if self.params.borrow().enabled { spec } else { Arc::new(snap::<T>()) }
    }

    /// Animates to the field's state (Compose's private `invalidateIndicator`): the draw cache made again where a
    /// value snapped or started animating (an animating one invalidates it as it moves, read in the cache).
    fn invalidate_indicator(&self) {
        if self.transition.update(self, self.cx().as_ref())
            && let Some(node) = self.draw_with_cache_modifier_node.borrow().as_ref()
        {
            node.borrow_mut().invalidate_draw_cache();
        }
    }

    /// Builds the line's drawing (the body of Compose's delegated `CacheDrawModifierNode`): the bottom
    /// stroke-width tall rect cut by the shape's outline, drawn over the content in the animated color.
    fn build(self: &Rc<IndicatorLine>, scope: &mut CacheDrawScope) -> DrawResult {
        let size = scope.size();
        let stroke_width = scope.density().to_px(self.indicator_width.value(self));
        let mut text_field_shape_path = Path::new();
        text_field_shape_path.add_outline(&self.shape().create_outline(
            size,
            scope.layout_direction(),
            &scope.density(),
        ));
        let mut line_path = Path::new();
        line_path.add_rect(
            Rect::new(0.0, size.height - stroke_width, size.width, size.height),
            PathDirection::CounterClockwise,
        );
        let clipped_line = Path::combine(PathOperation::Intersect, &line_path, &text_field_shape_path);
        let line = self.clone();
        scope.on_draw_with_content(move |d| {
            d.draw_content();
            d.draw_path(&clipped_line, SolidColor(line.indicator_color.value(&line)));
        })
    }
}

/// The indicator line's node (Compose's internal `IndicatorLineNode`): it delegates its drawing to a cache draw
/// node, following the focus in a coroutine of its own and animating the line by its node transition.
struct IndicatorLineNode {
    line: Rc<IndicatorLine>,
}

impl IndicatorLineNode {
    fn new(params: IndicatorLineElement) -> IndicatorLineNode {
        let mut transition = NodeTransition::new();
        let indicator_color = transition.animate_color(
            |l: &IndicatorLine| l.indicator_spec(l.motion_scheme().fast_effects_spec::<Color>()),
            |l: &IndicatorLine| {
                let (enabled, is_error) = {
                    let params = l.params.borrow();
                    (params.enabled, params.is_error)
                };
                l.colors().indicator_color(enabled, is_error, l.interactions.is_focused())
            },
        );
        let indicator_width = transition.animate_dp(
            |l: &IndicatorLine| l.indicator_spec(l.motion_scheme().fast_spatial_spec::<Dp>()),
            |l: &IndicatorLine| {
                let params = l.params.borrow();
                if l.interactions.is_focused() && params.enabled {
                    params.focused_indicator_line_thickness
                } else {
                    params.unfocused_indicator_line_thickness
                }
            },
        );
        let line = Rc::new_cyclic(|this: &Weak<IndicatorLine>| {
            let this = this.clone();
            IndicatorLine {
                params: RefCell::new(params),
                interactions: InteractionTracker::new(InteractionTracker::Focus, move || {
                    if let Some(line) = this.upgrade() {
                        line.invalidate_indicator();
                    }
                }),
                transition,
                indicator_color,
                indicator_width,
                handle: RefCell::new(None),
                draw_with_cache_modifier_node: RefCell::new(None),
            }
        });
        IndicatorLineNode { line }
    }

    fn update(&mut self, params: IndicatorLineElement) {
        let line = &self.line;
        // The draw cache doesn't observe the shape.
        if params.text_field_shape != line.params.borrow().text_field_shape
            && let Some(node) = line.draw_with_cache_modifier_node.borrow().as_ref()
        {
            node.borrow_mut().invalidate_draw_cache();
        }
        let source = params.interaction_source.clone();
        *line.params.borrow_mut() = params;
        // Last, since a new source resets the focus state, which updates the indicator.
        line.interactions.track(&source, line.cx().as_ref());
        line.invalidate_indicator();
    }
}

impl ModifierNode for IndicatorLineNode {
    node_capabilities!();

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.line.handle.borrow_mut() = Some(cx.handle());
        // (Compose delegates to it as it is made; a node has its context once attached)
        if self.line.draw_with_cache_modifier_node.borrow().is_none() {
            let line = Rc::downgrade(&self.line);
            let node = cx.delegate(CacheDrawModifierNode(move |scope: &mut CacheDrawScope| match line.upgrade() {
                Some(line) => line.build(scope),
                None => scope.on_draw_with_content(|d| d.draw_content()),
            }));
            *self.line.draw_with_cache_modifier_node.borrow_mut() = Some(node);
        }
        let source = self.line.params.borrow().interaction_source.clone();
        self.line.interactions.track(&source, Some(cx));
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.line.transition.reset();
    }

    fn should_auto_invalidate(&self) -> bool {
        false
    }
}

/// The vertical padding of a filled field's content with a label (Compose's internal
/// `TextFieldWithLabelVerticalPadding`): 8 dp.
pub(crate) const TextFieldWithLabelVerticalPadding: Dp = Dp(8.0);
