//! What the text fields share, as Compose's internal TextFieldImpl.kt: the decoration box both kinds of field
//! compose around their inner field ([`CommonDecorationBox`]: the label moving between the text's place and its
//! minimized place, the placeholder fading in and out, the prefix and suffix shown, the slots in their colors and
//! styles), the two layouts it lays them out in — the label inside the field ([`InsideTextFieldLayout`]) or cut
//! into its border ([`CutoutTextFieldLayout`]), whichever kind of field —, their measure policies (intrinsics
//! too), the container's node ([`TextFieldContainerModifiers::text_field_container`]), the input phase's transition
//! the animations follow, the layout ids, paddings and sizes the layouts read, and the modifiers the fields take.
//!
//! Translated from Jetpack Compose's `androidx/compose/material3/internal/TextFieldImpl.kt` (Copyright 2022 The Android
//! Open Source Project, Apache License 2.0); changed: translated to Rust and adapted for KompozR (see NOTICE).
use crate::content_color::LocalContentColor;
use crate::interactive_component_size::{InteractiveComponentSizeModifiers, LocalMinimumInteractiveComponentSize};
use crate::internal::float_producer::FloatProducer;
use crate::internal::interaction_tracker::InteractionTracker;
use crate::internal::layout_util::{PlaceableOrZero, SubtractConstraintSafely};
use crate::internal::node_transition::{AnimatedValue, NodeTransition};
use crate::internal::provide_content_color_text_style::ProvideContentColorTextStyle;
use crate::material_theme::MaterialTheme;
use crate::motion_scheme::MotionScheme;
use crate::outlined_text_field::OutlineCutoutModifiers;
use crate::text_field_defaults::{
    TextFieldColors, TextFieldDefaults, TextFieldLabel, TextFieldLabelPosition, TextFieldLabelScope, TextFieldSlot,
};
use crate::tokens::{MotionSchemeKeyTokens, MotionTokens, SmallIconButtonTokens, TypeScaleTokens};
use kompoz_animation::{
    AnimationSpec, AnimationVector1D, AnimationVector4D, Easing, Segment, Transition, snap, update_transition,
};
use kompoz_foundation::BorderRenderer;
use kompoz_foundation::prelude::*;
use kompoz_graphics::{Brush, Color, ColorProducer, Dp, LayoutDirection, Shape, Size, SolidColor, lerp, lerp_dp};
use kompoz_runtime::{
    KompozitionLocalProvider, State, derived_state_of, kompozable, mutable_state_of, named_args, remember,
    remember_keyed,
};
use kompoz_text::input::VisualTransformation;
use kompoz_text::{AnnotatedString, TextStyle, lerp_text_style};
use kompoz_ui::draw::{ContentDrawScope, DrawModifierNode, GraphicsLayer};
use kompoz_ui::layout::{
    IntrinsicMeasurable, IntrinsicMeasureScope, Measurable, MeasurePolicy, MeasureResult, MeasureScope, Placeable,
    PlacementScope, layout_into,
};
use kompoz_ui::platform::{LocalDensity, LocalLayoutDirection, LocalPlatform};
use kompoz_ui::{
    Alignment, Constraints, HorizontalAlignment, Modifier, ModifierNode, ModifierNodeElement, NodeCx, NodeHandle,
    node_capabilities,
};
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// The decoration box of both kinds of field (Compose's internal `CommonDecorationBox`): `inner_text_field` with
/// the label (where `label_position` says, moving as the field is focused and filled), the placeholder (while
/// `visual_text` is empty, fading in and out), the icons, the prefix and suffix (shown while the label is
/// minimized), the supporting text, each in its color of `colors` for the field's state (`enabled`, `is_error`,
/// focused as `interaction_source` says) and in the theme's body styles, laid out in `content_padding` on
/// `container` by the cutout layout for a cutout label (the container cut where its minimized label is), by the
/// inside layout otherwise (`label_position` as the field normalized it: no attached one).
///
/// Inline (Compose's is restartable): the inner field a decorator is given is borrowed for the call.
#[kompozable(inline)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn CommonDecorationBox(
    visual_text: String,
    inner_text_field: &dyn Fn(),
    label_position: TextFieldLabelPosition,
    label: Option<TextFieldLabel>,
    placeholder: Option<TextFieldSlot>,
    leading_icon: Option<TextFieldSlot>,
    trailing_icon: Option<TextFieldSlot>,
    prefix: Option<TextFieldSlot>,
    suffix: Option<TextFieldSlot>,
    supporting_text: Option<TextFieldSlot>,
    single_line: bool,
    enabled: bool,
    is_error: bool,
    interaction_source: InteractionSource,
    content_padding: PaddingValues,
    colors: TextFieldColors,
    container: TextFieldSlot,
) {
    let is_focused = interaction_source.collect_is_focused_as_state().get();
    let input_state = if is_focused {
        InputPhase::Focused
    } else if visual_text.is_empty() {
        InputPhase::UnfocusedEmpty
    } else {
        InputPhase::UnfocusedNotEmpty
    };

    let typography = MaterialTheme::typography();
    let body_large = typography.body_large.clone();
    let body_small = typography.body_small.clone();
    let override_label_text_style_color = (body_large.color == Color::Unspecified
        && body_small.color != Color::Unspecified)
        || (body_large.color != Color::Unspecified && body_small.color == Color::Unspecified);

    let transition = update_transition(input_state, Some("TextFieldInputState".to_string()));

    let show_expanded_label = label.is_some() && label_position.show_expanded_label();
    let label_progress = if label.is_some() { Some(label_progress(&transition, show_expanded_label)) } else { None };
    let placeholder_alpha =
        if placeholder.is_some() { Some(placeholder_opacity(&transition, show_expanded_label)) } else { None };
    let affix_alpha =
        if prefix.is_some() || suffix.is_some() { Some(affix_opacity(&transition, show_expanded_label)) } else { None };

    let decorated_label: Option<TextFieldSlot> = label.map(|label| {
        let (label_progress, transition) = (label_progress.clone(), transition.clone());
        let (body_small, body_large) = (body_small.clone(), body_large.clone());
        Rc::new(move || {
            DecoratedLabel(
                label_progress.clone(),
                colors,
                enabled,
                is_error,
                is_focused,
                override_label_text_style_color,
                transition.clone(),
                body_small.clone(),
                body_large.clone(),
                label.clone(),
            )
        }) as TextFieldSlot
    });

    let placeholder_color = colors.placeholder_color(enabled, is_error, is_focused);
    // (Compose's `remember { derivedStateOf { … } }` reads the alpha of the first composition)
    let alpha = placeholder_alpha.clone();
    let show_placeholder =
        remember(move || derived_state_of(move || alpha.as_ref().map_or(0.0, |alpha| alpha.get()) > 0.0));
    let decorated_placeholder: Option<Rc<dyn Fn(Modifier)>> = match placeholder {
        Some(placeholder) if visual_text.is_empty() && show_placeholder.get() => {
            let style = body_large.clone();
            Some(Rc::new(move |modifier: Modifier| {
                let (style, placeholder) = (style.clone(), placeholder.clone());
                Box(
                    modifier = modifier,
                    content = move || Decoration(placeholder_color, style.clone(), placeholder.clone()),
                );
            }) as Rc<dyn Fn(Modifier)>)
        }
        _ => None,
    };

    let prefix_color = colors.prefix_color(enabled, is_error, is_focused);
    let alpha = affix_alpha.clone();
    let show_affix = remember(move || derived_state_of(move || alpha.as_ref().map_or(0.0, |alpha| alpha.get()) > 0.0));
    let decorated_prefix: Option<TextFieldSlot> = match prefix {
        Some(prefix) if show_affix.get() => {
            let style = body_large.clone();
            Some(Rc::new(move || Decoration(prefix_color, style.clone(), prefix.clone())) as TextFieldSlot)
        }
        _ => None,
    };

    let suffix_color = colors.suffix_color(enabled, is_error, is_focused);
    let decorated_suffix: Option<TextFieldSlot> = match suffix {
        Some(suffix) if show_affix.get() => {
            let style = body_large.clone();
            Some(Rc::new(move || Decoration(suffix_color, style.clone(), suffix.clone())) as TextFieldSlot)
        }
        _ => None,
    };

    let leading_icon_color = colors.leading_icon_color(enabled, is_error, is_focused);
    let decorated_leading: Option<TextFieldSlot> =
        leading_icon.map(|it| Rc::new(move || ContentColorDecoration(leading_icon_color, it.clone())) as TextFieldSlot);

    let trailing_icon_color = colors.trailing_icon_color(enabled, is_error, is_focused);
    let decorated_trailing: Option<TextFieldSlot> = trailing_icon
        .map(|it| Rc::new(move || ContentColorDecoration(trailing_icon_color, it.clone())) as TextFieldSlot);

    let supporting_text_color = colors.supporting_text_color(enabled, is_error, is_focused);
    let decorated_supporting: Option<TextFieldSlot> = supporting_text.map(|it| {
        let style = body_small.clone();
        Rc::new(move || Decoration(supporting_text_color, style.clone(), it.clone())) as TextFieldSlot
    });

    // (Compose's lambdas, kept by the states they read as its compiler keeps them)
    let progress = label_progress.clone();
    let label_progress_producer = remember_keyed(label_progress.clone(), move || {
        FloatProducer::new(move || progress.as_ref().map_or(1.0, |progress| progress.get()))
    });
    let alpha = placeholder_alpha.clone();
    let placeholder_alpha_producer = remember_keyed(placeholder_alpha, move || {
        FloatProducer::new(move || alpha.as_ref().map_or(0.0, |alpha| alpha.get()))
    });
    let alpha = affix_alpha.clone();
    let affix_alpha_producer = remember_keyed(affix_alpha, move || {
        FloatProducer::new(move || alpha.as_ref().map_or(0.0, |alpha| alpha.get()))
    });

    if label_position.is_cutout() {
        let cutout_size = remember(|| mutable_state_of(Size::Zero));
        let (size, alignment, padding) =
            (cutout_size.clone(), label_position.minimized_alignment(), content_padding.clone());
        let border_container_with_id = move || {
            let (size, container) = (size.clone(), container.clone());
            Box(
                modifier = Modifier.layout_id(ContainerId).outline_cutout(
                    move || size.get(),
                    alignment.clone(),
                    padding.clone(),
                ),
                propagate_min_constraints = true,
                content = move || container(),
            );
        };
        // (Compose's lambda, kept by what it reads as its compiler keeps it)
        let producer = label_progress_producer.clone();
        let on_label_measured: Rc<dyn Fn(Size)> = remember_keyed(label_progress_producer.clone(), move || {
            Rc::new(move |it: Size| {
                let progress = producer.invoke();
                let label_width = it.width * progress;
                let label_height = it.height * progress;
                let size = cutout_size.peek();
                if size.width != label_width || size.height != label_height {
                    cutout_size.set(Size::new(label_width, label_height));
                }
            }) as Rc<dyn Fn(Size)>
        });
        CutoutTextFieldLayout(
            Modifier,
            inner_text_field,
            visual_text,
            decorated_placeholder,
            decorated_label,
            decorated_leading,
            decorated_trailing,
            decorated_prefix,
            decorated_suffix,
            single_line,
            label_position,
            label_progress_producer,
            placeholder_alpha_producer,
            affix_alpha_producer,
            on_label_measured,
            &border_container_with_id,
            decorated_supporting,
            content_padding,
        );
    } else {
        let container_with_id = move || {
            let container = container.clone();
            Box(
                modifier = Modifier.layout_id(ContainerId),
                propagate_min_constraints = true,
                content = move || container(),
            );
        };
        InsideTextFieldLayout(
            Modifier,
            inner_text_field,
            visual_text,
            decorated_label,
            decorated_placeholder,
            decorated_leading,
            decorated_trailing,
            decorated_prefix,
            decorated_suffix,
            single_line,
            label_position,
            label_progress_producer,
            placeholder_alpha_producer,
            affix_alpha_producer,
            &container_with_id,
            decorated_supporting,
            content_padding,
        );
    }
}

/// The decoration box of both kinds of value-based field (the bodies of Compose's `DecorationBox`es): `value`
/// through `visual_transformation` (remembered for them) is what tells empty; the label where `label_position`
/// says (the filled field's inside, the outlined field's cut into the outline). The slots in Compose's order:
/// placeholder, leading and trailing icons, prefix, suffix, supporting text.
#[kompozable(inline)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn ValueDecorationBox(
    label_position: TextFieldLabelPosition,
    value: String,
    inner_text_field: &dyn Fn(),
    enabled: bool,
    single_line: bool,
    visual_transformation: VisualTransformation,
    interaction_source: InteractionSource,
    is_error: bool,
    label: Option<TextFieldSlot>,
    slots: [Option<TextFieldSlot>; 6],
    colors: TextFieldColors,
    content_padding: PaddingValues,
    container: TextFieldSlot,
) {
    let (text, transformation) = (value.clone(), visual_transformation.clone());
    let visual_text =
        remember_keyed((value, visual_transformation), move || transformation.filter(&AnnotatedString::new(text)))
            .text
            .text()
            .to_string();
    let [placeholder, leading_icon, trailing_icon, prefix, suffix, supporting_text] = slots;
    let label: Option<TextFieldLabel> =
        label.map(|it| Rc::new(move |_: &dyn TextFieldLabelScope| it()) as TextFieldLabel);
    CommonDecorationBox(
        visual_text,
        inner_text_field,
        label_position,
        label,
        placeholder,
        leading_icon,
        trailing_icon,
        prefix,
        suffix,
        supporting_text,
        single_line,
        enabled,
        is_error,
        interaction_source,
        content_padding,
        colors,
        container,
    );
}

/// The label in its color and style (Compose's private `DecoratedLabel`): the label color of the field's state
/// animated in, the style the body large one going to the body small one as the label minimizes — the style's own
/// color animated between the two's where only one of them has one (the other taking the label color).
#[kompozable]
#[allow(clippy::too_many_arguments)]
fn DecoratedLabel(
    label_progress: Option<State<f32>>,
    colors: TextFieldColors,
    enabled: bool,
    is_error: bool,
    is_focused: bool,
    override_label_text_style_color: bool,
    transition: Transition<InputPhase>,
    body_small: TextStyle,
    body_large: TextStyle,
    content: TextFieldLabel,
) {
    // (Compose's `remember { object : TextFieldLabelScope { … } }` reads the progress of the first composition)
    let progress = label_progress.clone();
    let label_scope = remember(move || Rc::new(LabelScope(progress)));
    let label_color = colors.label_color(enabled, is_error, is_focused);
    let label_text_style_color = if override_label_text_style_color {
        Some(label_text_style_color(
            &transition,
            body_small.color.take_or_else(|| label_color),
            body_large.color.take_or_else(|| label_color),
        ))
    } else {
        None
    };
    let label_content_color = label_content_color(&transition, label_color);
    let progress = label_progress.as_ref().map_or(1.0, |progress| progress.get());
    let text_style = lerp_text_style(&body_large, &body_small, progress);
    let label_text_style = match &label_text_style_color {
        Some(color) => named_args!(text_style.copy(color = color.get())),
        None => text_style,
    };
    Decoration(label_content_color.get(), label_text_style, Rc::new(move || content(&*label_scope)));
}

/// The scope a label is composed in (Compose's `object : TextFieldLabelScope`): the progress read as asked, 1
/// without one.
struct LabelScope(Option<State<f32>>);

impl TextFieldLabelScope for LabelScope {
    fn label_minimized_progress(&self) -> f32 {
        self.0.as_ref().map_or(1.0, |progress| progress.get())
    }
}

#[allow(deprecated)] // (the attached position, still taken as Compose takes it)
impl TextFieldLabelPosition {
    /// Whether the label shows expanded at the text's place while the field is empty and unfocused (Compose's
    /// private `showExpandedLabel`): inside, cut out or attached, not always minimized.
    pub(crate) fn show_expanded_label(&self) -> bool {
        match self {
            TextFieldLabelPosition::Inside { is_always_minimized, .. }
            | TextFieldLabelPosition::Cutout { is_always_minimized, .. } => !is_always_minimized,
            TextFieldLabelPosition::Attached { always_minimize, .. } => !always_minimize,
            TextFieldLabelPosition::Above { .. } => false,
        }
    }

    /// Where the minimized label goes across (Compose's internal `minimizedAlignment`).
    pub(crate) fn minimized_alignment(&self) -> HorizontalAlignment {
        match self {
            TextFieldLabelPosition::Above { alignment } => alignment.clone(),
            TextFieldLabelPosition::Inside { minimized_alignment, .. }
            | TextFieldLabelPosition::Cutout { minimized_alignment, .. }
            | TextFieldLabelPosition::Attached { minimized_alignment, .. } => minimized_alignment.clone(),
        }
    }

    /// Where the expanded label goes across (Compose's internal `expandedAlignment`).
    pub(crate) fn expanded_alignment(&self) -> HorizontalAlignment {
        match self {
            TextFieldLabelPosition::Above { alignment } => alignment.clone(),
            TextFieldLabelPosition::Inside { expanded_alignment, .. }
            | TextFieldLabelPosition::Cutout { expanded_alignment, .. }
            | TextFieldLabelPosition::Attached { expanded_alignment, .. } => expanded_alignment.clone(),
        }
    }
}

/// A slot in a content color and a text style merged into the one around (Compose's private `Decoration(contentColor,
/// textStyle, content)`).
#[kompozable]
fn Decoration(content_color: Color, text_style: TextStyle, content: TextFieldSlot) {
    ProvideContentColorTextStyle(content_color, text_style, move || content());
}

/// A slot in a content color (Compose's private `Decoration(contentColor, content)`).
#[kompozable]
fn ContentColorDecoration(content_color: Color, content: TextFieldSlot) {
    KompozitionLocalProvider(&[LocalContentColor.provides(content_color)], move || content());
}

/// The modifiers the fields take (Compose's internal ones of TextFieldImpl.kt).
pub(crate) trait TextFieldImplModifiers {
    /// An error told to accessibility, `default_error_message`, while `is_error` (Compose's internal
    /// `Modifier.defaultErrorSemantics`).
    fn default_error_semantics(self, is_error: bool, default_error_message: String) -> Modifier;

    /// `color` in `shape` behind (Compose's internal `Modifier.textFieldBackground`).
    fn text_field_background(self, color: ColorProducer, shape: Arc<dyn Shape>) -> Modifier;

    /// At least `min_height` tall (unspecified: no least), within the constraints (Compose's internal
    /// `Modifier.textFieldLabelMinHeight`): read as it measures.
    fn text_field_label_min_height(self, min_height: impl Fn() -> Dp + 'static) -> Modifier;

    /// With a label (`has_label`) cut into the border, half the minimized label's height above (where the label
    /// sits across the top edge) and the field's semantics merged (Compose's internal
    /// `Modifier.topPaddingForLabelCutout(label, labelPosition)`).
    fn top_padding_for_label_cutout(self, has_label: bool, label_position: &TextFieldLabelPosition) -> Modifier;

    /// The text's node told `visual_text` as its semantics' text, where a prefix or suffix (`has_affix`) is laid out
    /// apart from it and it isn't empty (Compose's private `Modifier.visualTextSemantics`).
    fn visual_text_semantics(self, visual_text: &str, has_affix: bool) -> Modifier;
}

impl TextFieldImplModifiers for Modifier {
    fn default_error_semantics(self, is_error: bool, default_error_message: String) -> Modifier {
        if is_error {
            named_args!(self.semantics(properties = move |c| c.error(default_error_message.clone())))
        } else {
            self
        }
    }

    fn text_field_background(self, color: ColorProducer, shape: Arc<dyn Shape>) -> Modifier {
        self.draw_with_cache(move |scope| {
            let outline = shape.create_outline(scope.size(), scope.layout_direction(), &scope.density());
            let color = color.clone();
            scope.on_draw_behind(move |d| d.draw_outline(&outline, color.get()))
        })
    }

    fn text_field_label_min_height(self, min_height: impl Fn() -> Dp + 'static) -> Modifier {
        self.layout(move |scope: &MeasureScope, measurable: &dyn Measurable, constraints: Constraints| {
            let min_height = min_height();
            let resolved_min_height =
                constraints.constrain_height(if min_height.is_specified() { scope.round_to_px(min_height) } else { 0 });
            let placeable = measurable.measure(named_args!(constraints.copy(min_height = resolved_min_height)));
            let (width, height) = (placeable.width(), placeable.height());
            scope.layout(width, height, move |p| p.place(&placeable, 0, 0))
        })
    }

    #[track_caller]
    fn top_padding_for_label_cutout(self, has_label: bool, label_position: &TextFieldLabelPosition) -> Modifier {
        if has_label && label_position.is_cutout() {
            self.then(
                named_args!(Modifier.semantics(merge_descendants = true, properties = |_| {})).padding_sides_with(
                    Dp(0.0),
                    minimized_label_half_height(),
                    Dp(0.0),
                    Dp(0.0),
                ),
            )
        } else {
            self
        }
    }

    fn visual_text_semantics(self, visual_text: &str, has_affix: bool) -> Modifier {
        if has_affix && !visual_text.is_empty() {
            let text = AnnotatedString::new(visual_text.to_string());
            named_args!(self.semantics(properties = move |c| c.set_text(text.clone())))
        } else {
            self
        }
    }
}

/// How far the label is minimized in each phase (Compose's private `Transition<InputPhase>.labelProgress`): 1
/// focused or filled, 0 empty and unfocused where the label shows expanded; by the theme's fast spatial motion.
#[kompozable]
fn label_progress(transition: &Transition<InputPhase>, show_expanded_label: bool) -> State<f32> {
    let label_transition_spec = MotionSchemeKeyTokens::FastSpatial.value::<f32>();
    transition.animate_float(
        transition_spec = move |_: &Segment<InputPhase>| label_transition_spec.clone(),
        label = "LabelProgress".to_string(),
        target_value_by_state = move |it: &InputPhase| match it {
            InputPhase::Focused => 1.0,
            InputPhase::UnfocusedEmpty => {
                if show_expanded_label {
                    0.0
                } else {
                    1.0
                }
            }
            InputPhase::UnfocusedNotEmpty => 1.0,
        },
    )
}

/// The placeholder's opacity in each phase (Compose's private `Transition<InputPhase>.placeholderOpacity`): shown
/// focused, and empty and unfocused where the label doesn't show expanded; by the theme's slow effects motion as it
/// comes in focusing an empty field or emptying an unfocused one, its fast effects motion otherwise.
#[kompozable]
fn placeholder_opacity(transition: &Transition<InputPhase>, show_expanded_label: bool) -> State<f32> {
    let fast_opacity_transition_spec = MotionSchemeKeyTokens::FastEffects.value::<f32>();
    let slow_opacity_transition_spec = MotionSchemeKeyTokens::SlowEffects.value::<f32>();
    transition.animate_float(
        transition_spec = move |segment: &Segment<InputPhase>| {
            if segment.is_transitioning_to(InputPhase::Focused, InputPhase::UnfocusedEmpty) {
                fast_opacity_transition_spec.clone()
            } else if segment.is_transitioning_to(InputPhase::UnfocusedEmpty, InputPhase::Focused)
                || segment.is_transitioning_to(InputPhase::UnfocusedNotEmpty, InputPhase::UnfocusedEmpty)
            {
                slow_opacity_transition_spec.clone()
            } else {
                fast_opacity_transition_spec.clone()
            }
        },
        label = "PlaceholderOpacity".to_string(),
        target_value_by_state = move |it: &InputPhase| match it {
            InputPhase::Focused => 1.0,
            InputPhase::UnfocusedEmpty => {
                if show_expanded_label {
                    0.0
                } else {
                    1.0
                }
            }
            InputPhase::UnfocusedNotEmpty => 0.0,
        },
    )
}

/// The prefix's and suffix's opacity in each phase (Compose's private `Transition<InputPhase>.affixOpacity`):
/// shown but while empty and unfocused where the label shows expanded; by the theme's fast effects motion.
#[kompozable]
fn affix_opacity(transition: &Transition<InputPhase>, show_expanded_label: bool) -> State<f32> {
    let fast_opacity_transition_spec = MotionSchemeKeyTokens::FastEffects.value::<f32>();
    transition.animate_float(
        transition_spec = move |_: &Segment<InputPhase>| fast_opacity_transition_spec.clone(),
        label = "PrefixSuffixOpacity".to_string(),
        target_value_by_state = move |it: &InputPhase| match it {
            InputPhase::Focused => 1.0,
            InputPhase::UnfocusedEmpty => {
                if show_expanded_label {
                    0.0
                } else {
                    1.0
                }
            }
            InputPhase::UnfocusedNotEmpty => 1.0,
        },
    )
}

/// The label style's own color in each phase (Compose's private `Transition<InputPhase>.labelTextStyleColor`): the
/// focused one focused, the unfocused one otherwise; by the theme's fast effects motion.
#[kompozable]
fn label_text_style_color(
    transition: &Transition<InputPhase>,
    focused_label_text_style_color: Color,
    unfocused_label_text_style_color: Color,
) -> State<Color> {
    let color_transition_spec = MotionSchemeKeyTokens::FastEffects.value::<Color>();
    transition.animate_color(
        transition_spec = move |_: &Segment<InputPhase>| color_transition_spec.clone(),
        label = "LabelTextStyleColor".to_string(),
        target_value_by_state = move |it: &InputPhase| match it {
            InputPhase::Focused => focused_label_text_style_color,
            _ => unfocused_label_text_style_color,
        },
    )
}

/// The label's content color (Compose's private `Transition<InputPhase>.labelContentColor`): `label_color` in every
/// phase — a new one animated to as the transition runs again for it —, by the theme's fast effects motion.
#[kompozable]
fn label_content_color(transition: &Transition<InputPhase>, label_color: Color) -> State<Color> {
    let color_transition_spec = MotionSchemeKeyTokens::FastEffects.value::<Color>();
    transition.animate_color(
        transition_spec = move |_: &Segment<InputPhase>| color_transition_spec.clone(),
        label = "LabelContentColor".to_string(),
        target_value_by_state = move |_: &InputPhase| label_color,
    )
}

/// The phases of a field the decoration follows (Compose's private `InputPhase`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InputPhase {
    /// Focused, empty or not.
    Focused,
    /// Unfocused and empty.
    UnfocusedEmpty,
    /// Unfocused, with text.
    UnfocusedNotEmpty,
}

/// The layout ids of a field's parts (Compose's internal `TextFieldId`, …).
pub(crate) const TextFieldId: &str = "TextField";
pub(crate) const PlaceholderId: &str = "Hint";
pub(crate) const LabelId: &str = "Label";
pub(crate) const LeadingId: &str = "Leading";
pub(crate) const TrailingId: &str = "Trailing";
pub(crate) const PrefixId: &str = "Prefix";
pub(crate) const SuffixId: &str = "Suffix";
pub(crate) const SupportingId: &str = "Supporting";
pub(crate) const ContainerId: &str = "Container";

/// What the icons' boxes leave of a field's side padding (Compose's internal `textFieldHorizontalIconPadding`): half
/// of the minimum interactive size's room around a small icon button's icon (none where that size is off).
#[kompozable]
pub(crate) fn text_field_horizontal_icon_padding() -> Dp {
    let interactive_size_or_nan = LocalMinimumInteractiveComponentSize.current();
    let interactive_size = if interactive_size_or_nan.is_specified() { interactive_size_or_nan } else { Dp(0.0) };
    Dp(((interactive_size - SmallIconButtonTokens::IconSize) / 2.0).0.max(0.0))
}

/// Half the minimized label's height (Compose's internal `minimizedLabelHalfHeight`): half the theme's body small
/// line height (the token's where it isn't in sp).
#[kompozable]
pub(crate) fn minimized_label_half_height() -> Dp {
    let composition_local_value = MaterialTheme::typography().body_small.line_height;
    let fallback_value = TypeScaleTokens::BodySmallLineHeight;
    let value = if composition_local_value.is_sp() { composition_local_value } else { fallback_value };
    LocalDensity.current().text_to_dp(value) / 2.0
}

/// Compose's `androidx.compose.ui.util.lerp(Int, Int, Float)`: rounded half up.
pub(crate) fn lerp_int(start: i32, stop: i32, fraction: f32) -> i32 {
    start + ((stop - start) as f64 * fraction as f64 + 0.5).floor() as i32
}

/// The labelled min height of the label's box as the label minimizes (Compose's `lerp(MinTextLineHeight,
/// MinFocusedLabelLineHeight, labelProgress())`).
pub(crate) fn label_min_height(progress: f32) -> Dp {
    lerp_dp(MinTextLineHeight, MinFocusedLabelLineHeight, progress)
}

pub(crate) const TextFieldPadding: Dp = Dp(16.0);
pub(crate) const AboveLabelHorizontalPadding: Dp = Dp(4.0);
pub(crate) const AboveLabelBottomPadding: Dp = Dp(4.0);
pub(crate) const SupportingTopPadding: Dp = Dp(4.0);
pub(crate) const PrefixSuffixTextPadding: Dp = Dp(2.0);
pub(crate) const MinTextLineHeight: Dp = Dp(24.0);
pub(crate) const MinFocusedLabelLineHeight: Dp = Dp(16.0);
pub(crate) const MinSupportingTextLineHeight: Dp = Dp(16.0);

// ---- The layouts ----------------------------------------------------------------------------------------------

/// The layout of a field whose label goes inside it (Compose's internal `InsideTextFieldLayout`, the filled field's
/// before 1.6): `container` behind; the icons in boxes of the minimum interactive size, centred down the field; the
/// prefix, the text (and the placeholder over it) and the suffix between them, padded by `padding_values` (less the
/// icons' room where there are icons), the label above the text — or above the field —, the supporting text below;
/// with a prefix or suffix, the text's node told `visual_text` (as its semantics' text). The measure policy
/// remembered for what it is made of.
///
/// Inline (Compose's is restartable): the inner field and the container are borrowed for the call.
#[kompozable(inline)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn InsideTextFieldLayout(
    modifier: Modifier,
    text_field: &dyn Fn(),
    visual_text: String,
    label: Option<TextFieldSlot>,
    placeholder: Option<Rc<dyn Fn(Modifier)>>,
    leading: Option<TextFieldSlot>,
    trailing: Option<TextFieldSlot>,
    prefix: Option<TextFieldSlot>,
    suffix: Option<TextFieldSlot>,
    single_line: bool,
    label_position: TextFieldLabelPosition,
    label_progress: FloatProducer,
    placeholder_alpha: FloatProducer,
    affix_alpha: FloatProducer,
    container: &dyn Fn(),
    supporting: Option<TextFieldSlot>,
    padding_values: PaddingValues,
) {
    let minimized_label_half_height = minimized_label_half_height();
    let keys = (
        single_line,
        label_position.clone(),
        label_progress.clone(),
        placeholder_alpha.clone(),
        affix_alpha.clone(),
        padding_values.clone(),
        minimized_label_half_height,
    );
    let policy = TextFieldMeasurePolicy {
        single_line,
        label_position: label_position.clone(),
        label_progress: label_progress.clone(),
        placeholder_alpha,
        affix_alpha,
        padding_values: padding_values.clone(),
        minimized_label_half_height,
    };
    let measure_policy = remember_keyed(keys, move || Rc::new(policy) as Rc<dyn MeasurePolicy>);
    let layout_direction = LocalLayoutDirection.current();
    layout_into(modifier, measure_policy, false, || {
        container();
        LeadingTrailingBoxes(leading.clone(), trailing.clone());
        let start_text_field_padding = padding_values.calculate_start_padding(layout_direction);
        let end_text_field_padding = padding_values.calculate_end_padding(layout_direction);
        let horizontal_icon_padding = text_field_horizontal_icon_padding();
        let start_padding = if leading.is_some() {
            coerce_at_least_zero(start_text_field_padding - horizontal_icon_padding)
        } else {
            start_text_field_padding
        };
        let end_padding = if trailing.is_some() {
            coerce_at_least_zero(end_text_field_padding - horizontal_icon_padding)
        } else {
            end_text_field_padding
        };
        AffixBoxes(prefix.clone(), suffix.clone(), start_padding, end_padding);
        let label_padding = if label_position.is_above() {
            Modifier.padding_sides(
                start = AboveLabelHorizontalPadding,
                end = AboveLabelHorizontalPadding,
                bottom = AboveLabelBottomPadding,
            )
        } else {
            Modifier.padding_sides(start = start_padding, end = end_padding)
        };
        if let Some(label) = label.clone() {
            let progress = label_progress.clone();
            Box(
                modifier = Modifier
                    .layout_id(LabelId)
                    .text_field_label_min_height(move || label_min_height(progress.invoke()))
                    .wrap_content_height()
                    .then(label_padding),
                content = move || label(),
            );
        }
        let text_padding = text_padding(prefix.is_none(), suffix.is_none(), start_padding, end_padding);
        if let Some(placeholder) = &placeholder {
            placeholder(Modifier.layout_id(PlaceholderId).then(text_padding.clone()));
        }
        Box(
            modifier = Modifier
                .layout_id(TextFieldId)
                .visual_text_semantics(&visual_text, prefix.is_some() || suffix.is_some())
                .then(text_padding),
            propagate_min_constraints = true,
            content = || text_field(),
        );
        SupportingBox(supporting.clone());
    });
}

/// The icons' boxes of both layouts: the minimum interactive size, the icon centred.
#[kompozable(inline)]
pub(crate) fn LeadingTrailingBoxes(leading: Option<TextFieldSlot>, trailing: Option<TextFieldSlot>) {
    if let Some(leading) = leading {
        Box(
            modifier = Modifier.layout_id(LeadingId).minimum_interactive_component_size(),
            content_alignment = Alignment::Center,
            content = move || leading(),
        );
    }
    if let Some(trailing) = trailing {
        Box(
            modifier = Modifier.layout_id(TrailingId).minimum_interactive_component_size(),
            content_alignment = Alignment::Center,
            content = move || trailing(),
        );
    }
}

/// The prefix's and suffix's boxes of both layouts: at least a text line tall, 2 dp from the text.
#[kompozable(inline)]
pub(crate) fn AffixBoxes(
    prefix: Option<TextFieldSlot>,
    suffix: Option<TextFieldSlot>,
    start_padding: Dp,
    end_padding: Dp,
) {
    if let Some(prefix) = prefix {
        Box(
            modifier = Modifier
                .layout_id(PrefixId)
                .height_in(min = MinTextLineHeight)
                .wrap_content_height()
                .padding_sides(start = start_padding, end = PrefixSuffixTextPadding),
            content = move || prefix(),
        );
    }
    if let Some(suffix) = suffix {
        Box(
            modifier = Modifier
                .layout_id(SuffixId)
                .height_in(min = MinTextLineHeight)
                .wrap_content_height()
                .padding_sides(start = PrefixSuffixTextPadding, end = end_padding),
            content = move || suffix(),
        );
    }
}

/// The supporting text's box of both layouts: at least its line tall, in [`TextFieldDefaults`]' supporting text
/// padding.
#[kompozable(inline)]
pub(crate) fn SupportingBox(supporting: Option<TextFieldSlot>) {
    if let Some(supporting) = supporting {
        Box(
            modifier = Modifier
                .layout_id(SupportingId)
                .height_in(min = MinSupportingTextLineHeight)
                .wrap_content_height()
                .padding_values(TextFieldDefaults.supporting_text_padding()),
            content = move || supporting(),
        );
    }
}

/// The text's and the placeholder's padding of both layouts: at least a text line tall, the side padding where no
/// prefix or suffix takes it.
pub(crate) fn text_padding(no_prefix: bool, no_suffix: bool, start_padding: Dp, end_padding: Dp) -> Modifier {
    named_args!(Modifier.height_in(min = MinTextLineHeight).wrap_content_height().padding_sides(
        start = if no_prefix { start_padding } else { Dp(0.0) },
        end = if no_suffix { end_padding } else { Dp(0.0) }
    ))
}

/// Kotlin's `Dp.coerceAtLeast(0.dp)`.
pub(crate) fn coerce_at_least_zero(dp: Dp) -> Dp {
    Dp(dp.0.max(0.0))
}

/// The child of `id` among `measurables` (Compose's `fastFirstOrNull { it.layoutId == id }`).
pub(crate) fn find<'a, M: IntrinsicMeasurable + ?Sized>(measurables: &[&'a M], id: &'static str) -> Option<&'a M> {
    measurables.iter().copied().find(|m| m.layout_id().is_some_and(|it| it.is(&id)))
}

/// The child of `id`, which is there (Compose's `fastFirst { it.layoutId == id }`).
pub(crate) fn find_first<'a, M: IntrinsicMeasurable + ?Sized>(measurables: &[&'a M], id: &'static str) -> &'a M {
    find(measurables, id).unwrap_or_else(|| panic!("Collection contains no element matching the predicate ({id})"))
}

/// The filled field's measure policy (Compose's private `TextFieldMeasurePolicy`).
struct TextFieldMeasurePolicy {
    single_line: bool,
    label_position: TextFieldLabelPosition,
    label_progress: FloatProducer,
    placeholder_alpha: FloatProducer,
    affix_alpha: FloatProducer,
    padding_values: PaddingValues,
    minimized_label_half_height: Dp,
}

impl MeasurePolicy for TextFieldMeasurePolicy {
    fn measure(
        &self,
        scope: &MeasureScope,
        measurables: &[&dyn Measurable],
        constraints: Constraints,
    ) -> MeasureResult {
        let label_progress = self.label_progress.invoke();
        let top_padding_value = scope.round_to_px(self.padding_values.calculate_top_padding());
        let bottom_padding_value = scope.round_to_px(self.padding_values.calculate_bottom_padding());

        let mut occupied_space_horizontally = 0;
        let mut occupied_space_vertically = 0;

        let loose_constraints = named_args!(constraints.copy(min_width = 0, min_height = 0));

        // measure leading icon
        let leading_placeable = find(measurables, LeadingId).map(|it| it.measure(loose_constraints));
        occupied_space_horizontally += leading_placeable.width_or_zero();
        occupied_space_vertically = occupied_space_vertically.max(leading_placeable.height_or_zero());

        // measure trailing icon
        let trailing_placeable = find(measurables, TrailingId)
            .map(|it| it.measure(loose_constraints.offset(-occupied_space_horizontally, 0)));
        occupied_space_horizontally += trailing_placeable.width_or_zero();
        occupied_space_vertically = occupied_space_vertically.max(trailing_placeable.height_or_zero());

        // measure prefix
        let prefix_placeable =
            find(measurables, PrefixId).map(|it| it.measure(loose_constraints.offset(-occupied_space_horizontally, 0)));
        occupied_space_horizontally += prefix_placeable.width_or_zero();
        occupied_space_vertically = occupied_space_vertically.max(prefix_placeable.height_or_zero());

        // measure suffix
        let suffix_placeable =
            find(measurables, SuffixId).map(|it| it.measure(loose_constraints.offset(-occupied_space_horizontally, 0)));
        occupied_space_horizontally += suffix_placeable.width_or_zero();
        occupied_space_vertically = occupied_space_vertically.max(suffix_placeable.height_or_zero());

        // measure label
        let is_label_above = self.label_position.is_above();
        let label_measurable = find(measurables, LabelId);
        let mut label_placeable: Option<Placeable> = None;
        let label_intrinsic_height = if !is_label_above {
            let label_constraints = loose_constraints.offset(-occupied_space_horizontally, -bottom_padding_value);
            label_placeable = label_measurable.map(|it| it.measure(label_constraints));
            0
        } else {
            // only intrinsic height can be measured here, the label is measured after the width is known
            label_measurable.map_or(0, |it| it.min_intrinsic_height(constraints.min_width))
        };

        // supporting text intrinsic height measurement is required to set the text field's constraints
        let supporting_measurable = find(measurables, SupportingId);
        let supporting_intrinsic_height =
            supporting_measurable.map_or(0, |it| it.min_intrinsic_height(constraints.min_width));

        // measure input field
        let label_height_or_intrinsic = label_placeable.height_or_zero() + label_intrinsic_height;
        let effective_top_offset = top_padding_value + label_height_or_intrinsic;
        let text_field_constraints = named_args!(constraints.copy(min_height = 0)).offset(
            -occupied_space_horizontally,
            -effective_top_offset - bottom_padding_value - supporting_intrinsic_height,
        );
        let text_field_placeable = find_first(measurables, TextFieldId).measure(text_field_constraints);

        // measure placeholder
        let placeholder_constraints = named_args!(text_field_constraints.copy(min_width = 0));
        let placeholder_placeable = find(measurables, PlaceholderId).map(|it| it.measure(placeholder_constraints));

        occupied_space_vertically = occupied_space_vertically.max(
            text_field_placeable.height().max(placeholder_placeable.height_or_zero())
                + effective_top_offset
                + bottom_padding_value,
        );
        let width = calculate_width(
            leading_placeable.width_or_zero(),
            trailing_placeable.width_or_zero(),
            prefix_placeable.width_or_zero(),
            suffix_placeable.width_or_zero(),
            text_field_placeable.width(),
            label_placeable.width_or_zero(),
            placeholder_placeable.width_or_zero(),
            constraints,
        );

        if is_label_above {
            // now that we know the width, measure the label
            let label_constraints =
                named_args!(loose_constraints.copy(max_height = label_intrinsic_height, max_width = width));
            label_placeable = label_measurable.map(|it| it.measure(label_constraints));
        }

        // measure supporting text
        let supporting_constraints = named_args!(
            Constraints::offset(&loose_constraints, 0, -occupied_space_vertically)
                .copy(min_height = 0, max_width = width)
        );
        let supporting_placeable = supporting_measurable.map(|it| it.measure(supporting_constraints));
        let supporting_height = supporting_placeable.height_or_zero();

        let total_height = self.calculate_height(
            scope,
            text_field_placeable.height(),
            label_placeable.height_or_zero(),
            leading_placeable.height_or_zero(),
            trailing_placeable.height_or_zero(),
            prefix_placeable.height_or_zero(),
            suffix_placeable.height_or_zero(),
            placeholder_placeable.height_or_zero(),
            supporting_placeable.height_or_zero(),
            constraints,
            is_label_above,
            label_progress,
        );
        let height =
            total_height - supporting_height - if is_label_above { label_placeable.height_or_zero() } else { 0 };

        let container_placeable = find_first(measurables, ContainerId).measure(Constraints::new(
            if width != Constraints::Infinity { width } else { 0 },
            width,
            if height != Constraints::Infinity { height } else { 0 },
            height,
        ));

        let placed = Placed {
            text_field: text_field_placeable,
            label: label_placeable,
            placeholder: placeholder_placeable,
            leading: leading_placeable,
            trailing: trailing_placeable,
            prefix: prefix_placeable,
            suffix: suffix_placeable,
            container: container_placeable,
            supporting: supporting_placeable,
        };
        let single_line = self.single_line;
        let label_position = self.label_position.clone();
        let (placeholder_alpha, affix_alpha) = (self.placeholder_alpha.clone(), self.affix_alpha.clone());
        let minimized_label_half_height = scope.round_to_px(self.minimized_label_half_height);
        let layout_direction = scope.layout_direction();
        let density = scope.density().density;
        let top_padding = self.padding_values.calculate_top_padding();
        scope.layout(width, total_height, move |p| {
            if let Some(label_placeable) = &placed.label {
                let label_start_y = if is_label_above {
                    0
                } else if single_line {
                    Alignment::CenterVertically.align(label_placeable.height(), height)
                } else {
                    top_padding_value + minimized_label_half_height
                };
                let label_end_y = if is_label_above { 0 } else { top_padding_value };
                place_with_label(
                    p,
                    &placed,
                    label_placeable,
                    &label_position,
                    width,
                    total_height,
                    label_start_y,
                    label_end_y,
                    is_label_above,
                    label_progress,
                    &placeholder_alpha,
                    &affix_alpha,
                    top_padding_value + if is_label_above { 0 } else { label_placeable.height() },
                    layout_direction,
                );
            } else {
                place_without_label(
                    p,
                    &placed,
                    single_line,
                    top_padding,
                    width,
                    total_height,
                    &placeholder_alpha,
                    &affix_alpha,
                    density,
                );
            }
        })
    }

    fn max_intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
    ) -> i32 {
        self.intrinsic_height(scope, measurables, width, |it, w| it.max_intrinsic_height(w))
    }

    fn min_intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
    ) -> i32 {
        self.intrinsic_height(scope, measurables, width, |it, w| it.min_intrinsic_height(w))
    }

    fn max_intrinsic_width(
        &self,
        _: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        height: i32,
    ) -> i32 {
        intrinsic_width(measurables, height, |it, h| it.max_intrinsic_width(h))
    }

    fn min_intrinsic_width(
        &self,
        _: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        height: i32,
    ) -> i32 {
        intrinsic_width(measurables, height, |it, h| it.min_intrinsic_width(h))
    }
}

/// What the filled layout measured, to place.
struct Placed {
    text_field: Placeable,
    label: Option<Placeable>,
    placeholder: Option<Placeable>,
    leading: Option<Placeable>,
    trailing: Option<Placeable>,
    prefix: Option<Placeable>,
    suffix: Option<Placeable>,
    container: Placeable,
    supporting: Option<Placeable>,
}

/// The filled layout's intrinsic width (Compose's private `intrinsicWidth`).
fn intrinsic_width(
    measurables: &[&dyn IntrinsicMeasurable],
    height: i32,
    intrinsic_measurer: impl Fn(&dyn IntrinsicMeasurable, i32) -> i32,
) -> i32 {
    let text_field_width = intrinsic_measurer(find_first(measurables, TextFieldId), height);
    let measure = |id| find(measurables, id).map_or(0, |it| intrinsic_measurer(it, height));
    let label_width = measure(LabelId);
    let trailing_width = measure(TrailingId);
    let prefix_width = measure(PrefixId);
    let suffix_width = measure(SuffixId);
    let leading_width = measure(LeadingId);
    let placeholder_width = measure(PlaceholderId);
    calculate_width(
        leading_width,
        trailing_width,
        prefix_width,
        suffix_width,
        text_field_width,
        label_width,
        placeholder_width,
        Constraints::new(0, Constraints::Infinity, 0, Constraints::Infinity),
    )
}

/// The filled layout's width (Compose's private `calculateWidth`).
#[allow(clippy::too_many_arguments)]
fn calculate_width(
    leading_width: i32,
    trailing_width: i32,
    prefix_width: i32,
    suffix_width: i32,
    text_field_width: i32,
    label_width: i32,
    placeholder_width: i32,
    constraints: Constraints,
) -> i32 {
    let affix_total_width = prefix_width + suffix_width;
    let middle_section =
        (text_field_width + affix_total_width).max(placeholder_width + affix_total_width).max(label_width);
    let wrapped_width = leading_width + middle_section + trailing_width;
    constraints.constrain_width(wrapped_width)
}

impl TextFieldMeasurePolicy {
    /// The filled layout's intrinsic height (Compose's private `intrinsicHeight`).
    fn intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
        intrinsic_measurer: impl Fn(&dyn IntrinsicMeasurable, i32) -> i32,
    ) -> i32 {
        let mut remaining_width = width;
        let leading_height = find(measurables, LeadingId).map_or(0, |it| {
            remaining_width = remaining_width.subtract_constraint_safely(it.max_intrinsic_width(Constraints::Infinity));
            intrinsic_measurer(it, width)
        });
        let trailing_height = find(measurables, TrailingId).map_or(0, |it| {
            remaining_width = remaining_width.subtract_constraint_safely(it.max_intrinsic_width(Constraints::Infinity));
            intrinsic_measurer(it, width)
        });
        let label_height = find(measurables, LabelId).map_or(0, |it| intrinsic_measurer(it, remaining_width));
        let prefix_height = find(measurables, PrefixId).map_or(0, |it| {
            let height = intrinsic_measurer(it, remaining_width);
            remaining_width = remaining_width.subtract_constraint_safely(it.max_intrinsic_width(Constraints::Infinity));
            height
        });
        let suffix_height = find(measurables, SuffixId).map_or(0, |it| {
            let height = intrinsic_measurer(it, remaining_width);
            remaining_width = remaining_width.subtract_constraint_safely(it.max_intrinsic_width(Constraints::Infinity));
            height
        });
        let text_field_height = intrinsic_measurer(find_first(measurables, TextFieldId), remaining_width);
        let placeholder_height =
            find(measurables, PlaceholderId).map_or(0, |it| intrinsic_measurer(it, remaining_width));
        let supporting_height = find(measurables, SupportingId).map_or(0, |it| intrinsic_measurer(it, width));
        self.calculate_height(
            scope,
            text_field_height,
            label_height,
            leading_height,
            trailing_height,
            prefix_height,
            suffix_height,
            placeholder_height,
            supporting_height,
            Constraints::new(0, Constraints::Infinity, 0, Constraints::Infinity),
            self.label_position.is_above(),
            self.label_progress.invoke(),
        )
    }

    /// The filled layout's height (Compose's private `Density.calculateHeight`): the padding, the label's part
    /// not over the text (at least the minimized label's height; the expanded label eased out as it minimizes),
    /// the tallest of the text, placeholder, prefix, suffix and expanded label — at least the icons' —, the label
    /// above and the supporting text.
    #[allow(clippy::too_many_arguments)]
    fn calculate_height(
        &self,
        scope: &MeasureScope,
        text_field_height: i32,
        label_height: i32,
        leading_height: i32,
        trailing_height: i32,
        prefix_height: i32,
        suffix_height: i32,
        placeholder_height: i32,
        supporting_height: i32,
        constraints: Constraints,
        is_label_above: bool,
        label_progress: f32,
    ) -> i32 {
        let vertical_padding = scope
            .round_to_px(self.padding_values.calculate_top_padding() + self.padding_values.calculate_bottom_padding());
        let input_field_height = text_field_height
            .max(placeholder_height)
            .max(prefix_height)
            .max(suffix_height)
            .max(if is_label_above { 0 } else { lerp_int(label_height, 0, label_progress) });
        let has_label = label_height > 0;
        let non_overlapped_label_height = if has_label && !is_label_above {
            // The label's height when it's minimized, or a part of its expanded height eased out as it minimizes
            scope.round_to_px(self.minimized_label_half_height * 2.0).max(lerp_int(
                0,
                label_height,
                MotionTokens::EasingEmphasizedAccelerateCubicBezier.transform(label_progress),
            ))
        } else {
            0
        };
        let middle_section_height = vertical_padding + non_overlapped_label_height + input_field_height;
        constraints.constrain_height(
            if is_label_above { label_height } else { 0 }
                + leading_height.max(trailing_height).max(middle_section_height)
                + supporting_height,
        )
    }
}

/// Places the filled layout's parts with a label (Compose's private `placeWithLabel`): the label lerped from
/// where it starts expanded to where it ends minimized (above: at the top, aligned across the width).
#[allow(clippy::too_many_arguments)]
fn place_with_label(
    p: &PlacementScope,
    placed: &Placed,
    label_placeable: &Placeable,
    label_position: &TextFieldLabelPosition,
    width: i32,
    total_height: i32,
    label_start_y: i32,
    label_end_y: i32,
    is_label_above: bool,
    label_progress: f32,
    placeholder_alpha: &FloatProducer,
    affix_alpha: &FloatProducer,
    text_position: i32,
    layout_direction: LayoutDirection,
) {
    let y_offset = if is_label_above { label_placeable.height() } else { 0 };

    p.place(&placed.container, 0, y_offset);
    let height =
        total_height - placed.supporting.height_or_zero() - if is_label_above { label_placeable.height() } else { 0 };

    if let Some(leading) = &placed.leading {
        p.place_relative(leading, 0, y_offset + Alignment::CenterVertically.align(leading.height(), height));
    }

    let label_y = lerp_int(label_start_y, label_end_y, label_progress);
    if is_label_above {
        let label_x = label_position.minimized_alignment().align(label_placeable.width(), width, layout_direction);
        // Not placeRelative because alignment already handles RTL
        p.place(label_placeable, label_x, label_y);
    } else {
        let left_icon_width = if layout_direction == LayoutDirection::Ltr {
            placed.leading.width_or_zero()
        } else {
            placed.trailing.width_or_zero()
        };
        let space = width - placed.leading.width_or_zero() - placed.trailing.width_or_zero();
        let label_start_x = label_position.expanded_alignment().align(label_placeable.width(), space, layout_direction)
            + left_icon_width;
        let label_end_x = label_position.minimized_alignment().align(label_placeable.width(), space, layout_direction)
            + left_icon_width;
        let label_x = lerp_int(label_start_x, label_end_x, label_progress);
        // Not placeRelative because alignment already handles RTL
        p.place(label_placeable, label_x, label_y);
    }

    if let Some(prefix) = &placed.prefix {
        let alpha = affix_alpha.clone();
        p.place_relative_with_layer(prefix, placed.leading.width_or_zero(), y_offset + text_position, move |l| {
            l.alpha = alpha.invoke()
        });
    }

    let text_horizontal_position = placed.leading.width_or_zero() + placed.prefix.width_or_zero();
    p.place_relative(&placed.text_field, text_horizontal_position, y_offset + text_position);
    if let Some(placeholder) = &placed.placeholder {
        let alpha = placeholder_alpha.clone();
        p.place_relative_with_layer(placeholder, text_horizontal_position, y_offset + text_position, move |l| {
            l.alpha = alpha.invoke()
        });
    }

    if let Some(suffix) = &placed.suffix {
        let alpha = affix_alpha.clone();
        p.place_relative_with_layer(
            suffix,
            width - placed.trailing.width_or_zero() - suffix.width(),
            y_offset + text_position,
            move |l| l.alpha = alpha.invoke(),
        );
    }

    if let Some(trailing) = &placed.trailing {
        p.place_relative(
            trailing,
            width - trailing.width(),
            y_offset + Alignment::CenterVertically.align(trailing.height(), height),
        );
    }

    if let Some(supporting) = &placed.supporting {
        p.place_relative(supporting, 0, y_offset + height);
    }
}

/// Places the filled layout's parts without a label (Compose's private `placeWithoutLabel`): one line centred
/// down the field, several from the top padding.
#[allow(clippy::too_many_arguments)]
fn place_without_label(
    p: &PlacementScope,
    placed: &Placed,
    single_line: bool,
    top_padding: Dp,
    width: i32,
    total_height: i32,
    placeholder_alpha: &FloatProducer,
    affix_alpha: &FloatProducer,
    density: f32,
) {
    p.place(&placed.container, 0, 0);

    let height = total_height - placed.supporting.height_or_zero();
    let top_padding = (top_padding.0 * density + 0.5).floor() as i32;

    if let Some(leading) = &placed.leading {
        p.place_relative(leading, 0, Alignment::CenterVertically.align(leading.height(), height));
    }

    // Single line text field without label places its input center vertically. Multiline text
    // field without label places its input at the top with padding
    let calculate_vertical_position = |placeable: &Placeable| {
        if single_line { Alignment::CenterVertically.align(placeable.height(), height) } else { top_padding }
    };

    if let Some(prefix) = &placed.prefix {
        let alpha = affix_alpha.clone();
        p.place_relative_with_layer(
            prefix,
            placed.leading.width_or_zero(),
            calculate_vertical_position(prefix),
            move |l| l.alpha = alpha.invoke(),
        );
    }

    let text_horizontal_position = placed.leading.width_or_zero() + placed.prefix.width_or_zero();

    p.place_relative(&placed.text_field, text_horizontal_position, calculate_vertical_position(&placed.text_field));

    if let Some(placeholder) = &placed.placeholder {
        let alpha = placeholder_alpha.clone();
        p.place_relative_with_layer(
            placeholder,
            text_horizontal_position,
            calculate_vertical_position(placeholder),
            move |l| l.alpha = alpha.invoke(),
        );
    }

    if let Some(suffix) = &placed.suffix {
        let alpha = affix_alpha.clone();
        p.place_relative_with_layer(
            suffix,
            width - placed.trailing.width_or_zero() - suffix.width(),
            calculate_vertical_position(suffix),
            move |l| l.alpha = alpha.invoke(),
        );
    }

    if let Some(trailing) = &placed.trailing {
        p.place_relative(
            trailing,
            width - trailing.width(),
            Alignment::CenterVertically.align(trailing.height(), height),
        );
    }

    if let Some(supporting) = &placed.supporting {
        p.place_relative(supporting, 0, height);
    }
}

/// The layout of a field whose label is cut into its border (Compose's internal `CutoutTextFieldLayout`, the
/// outlined field's before 1.6): as [`InsideTextFieldLayout`], the label minimizing into the border (its size told
/// to `on_label_measured` as it is measured, for the border's cut), the text kept below half its height.
///
/// Inline (Compose's is restartable): the inner field and the container are borrowed for the call.
#[kompozable(inline)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn CutoutTextFieldLayout(
    modifier: Modifier,
    text_field: &dyn Fn(),
    visual_text: String,
    placeholder: Option<Rc<dyn Fn(Modifier)>>,
    label: Option<TextFieldSlot>,
    leading: Option<TextFieldSlot>,
    trailing: Option<TextFieldSlot>,
    prefix: Option<TextFieldSlot>,
    suffix: Option<TextFieldSlot>,
    single_line: bool,
    label_position: TextFieldLabelPosition,
    label_progress: FloatProducer,
    placeholder_alpha: FloatProducer,
    affix_alpha: FloatProducer,
    on_label_measured: Rc<dyn Fn(Size)>,
    container: &dyn Fn(),
    supporting: Option<TextFieldSlot>,
    padding_values: PaddingValues,
) {
    let horizontal_icon_padding = text_field_horizontal_icon_padding();
    let keys = (
        Rc::as_ptr(&on_label_measured) as *const () as usize,
        single_line,
        label_position.clone(),
        label_progress.clone(),
        placeholder_alpha.clone(),
        affix_alpha.clone(),
        padding_values.clone(),
        horizontal_icon_padding,
    );
    let policy = OutlinedTextFieldMeasurePolicy {
        on_label_measured,
        single_line,
        label_position: label_position.clone(),
        label_progress: label_progress.clone(),
        placeholder_alpha,
        affix_alpha,
        padding_values: padding_values.clone(),
        horizontal_icon_padding,
    };
    let measure_policy = remember_keyed(keys, move || Rc::new(policy) as Rc<dyn MeasurePolicy>);
    let layout_direction = LocalLayoutDirection.current();
    layout_into(modifier, measure_policy, false, || {
        container();
        LeadingTrailingBoxes(leading.clone(), trailing.clone());
        let start_text_field_padding = padding_values.calculate_start_padding(layout_direction);
        let end_text_field_padding = padding_values.calculate_end_padding(layout_direction);
        let start_padding = if leading.is_some() {
            coerce_at_least_zero(start_text_field_padding - horizontal_icon_padding)
        } else {
            start_text_field_padding
        };
        let end_padding = if trailing.is_some() {
            coerce_at_least_zero(end_text_field_padding - horizontal_icon_padding)
        } else {
            end_text_field_padding
        };
        AffixBoxes(prefix.clone(), suffix.clone(), start_padding, end_padding);
        let text_padding = text_padding(prefix.is_none(), suffix.is_none(), start_padding, end_padding);
        if let Some(placeholder) = &placeholder {
            placeholder(Modifier.layout_id(PlaceholderId).then(text_padding.clone()));
        }
        Box(
            modifier = Modifier
                .layout_id(TextFieldId)
                .visual_text_semantics(&visual_text, prefix.is_some() || suffix.is_some())
                .then(text_padding),
            propagate_min_constraints = true,
            content = || text_field(),
        );
        let label_padding = if label_position.is_above() {
            Modifier.padding_sides(
                start = AboveLabelHorizontalPadding,
                end = AboveLabelHorizontalPadding,
                bottom = AboveLabelBottomPadding,
            )
        } else {
            Modifier
        };
        if let Some(label) = label.clone() {
            let progress = label_progress.clone();
            Box(
                modifier = Modifier
                    .text_field_label_min_height(move || label_min_height(progress.invoke()))
                    .wrap_content_height()
                    .layout_id(LabelId)
                    .then(label_padding),
                content = move || label(),
            );
        }
        SupportingBox(supporting.clone());
    });
}

/// The outlined field's measure policy (Compose's private `OutlinedTextFieldMeasurePolicy`).
struct OutlinedTextFieldMeasurePolicy {
    on_label_measured: Rc<dyn Fn(Size)>,
    single_line: bool,
    label_position: TextFieldLabelPosition,
    label_progress: FloatProducer,
    placeholder_alpha: FloatProducer,
    affix_alpha: FloatProducer,
    padding_values: PaddingValues,
    horizontal_icon_padding: Dp,
}

/// What the outlined layout measured, to place.
struct CutoutPlaced {
    text_field: Placeable,
    label: Option<Placeable>,
    placeholder: Option<Placeable>,
    leading: Option<Placeable>,
    trailing: Option<Placeable>,
    prefix: Option<Placeable>,
    suffix: Option<Placeable>,
    container: Placeable,
    supporting: Option<Placeable>,
}

fn size_of(placeable: Option<&Placeable>) -> Size {
    placeable.map_or(Size::Zero, |it| Size::new(it.width() as f32, it.height() as f32))
}

impl MeasurePolicy for OutlinedTextFieldMeasurePolicy {
    fn measure(
        &self,
        scope: &MeasureScope,
        measurables: &[&dyn Measurable],
        constraints: Constraints,
    ) -> MeasureResult {
        let label_progress = self.label_progress.invoke();
        let layout_direction = scope.layout_direction();
        let mut occupied_space_horizontally = 0;
        let mut occupied_space_vertically = 0;
        let bottom_padding = scope.round_to_px(self.padding_values.calculate_bottom_padding());

        let relaxed_constraints = named_args!(constraints.copy(min_width = 0, min_height = 0));

        // measure leading icon
        let leading_placeable = find(measurables, LeadingId).map(|it| it.measure(relaxed_constraints));
        occupied_space_horizontally += leading_placeable.width_or_zero();
        occupied_space_vertically = occupied_space_vertically.max(leading_placeable.height_or_zero());

        // measure trailing icon
        let trailing_placeable = find(measurables, TrailingId)
            .map(|it| it.measure(relaxed_constraints.offset(-occupied_space_horizontally, 0)));
        occupied_space_horizontally += trailing_placeable.width_or_zero();
        occupied_space_vertically = occupied_space_vertically.max(trailing_placeable.height_or_zero());

        // measure prefix
        let prefix_placeable = find(measurables, PrefixId)
            .map(|it| it.measure(relaxed_constraints.offset(-occupied_space_horizontally, 0)));
        occupied_space_horizontally += prefix_placeable.width_or_zero();
        occupied_space_vertically = occupied_space_vertically.max(prefix_placeable.height_or_zero());

        // measure suffix
        let suffix_placeable = find(measurables, SuffixId)
            .map(|it| it.measure(relaxed_constraints.offset(-occupied_space_horizontally, 0)));
        occupied_space_horizontally += suffix_placeable.width_or_zero();
        occupied_space_vertically = occupied_space_vertically.max(suffix_placeable.height_or_zero());

        // measure label
        let is_label_above = self.label_position.is_above();
        let label_measurable = find(measurables, LabelId);
        let mut label_placeable: Option<Placeable> = None;
        let label_intrinsic_height = if !is_label_above {
            let total_horizontal_padding = scope
                .round_to_px(self.padding_values.calculate_left_padding(layout_direction))
                + scope.round_to_px(self.padding_values.calculate_right_padding(layout_direction));
            let label_horizontal_constraint_offset = lerp_int(
                occupied_space_horizontally + total_horizontal_padding, // label in middle
                total_horizontal_padding,                               // label in outline
                label_progress,
            );
            let label_constraints = relaxed_constraints.offset(-label_horizontal_constraint_offset, -bottom_padding);
            label_placeable = label_measurable.map(|it| it.measure(label_constraints));
            (self.on_label_measured)(size_of(label_placeable.as_ref()));
            0
        } else {
            // only intrinsic height can be measured here, the label is measured after the width is known
            label_measurable.map_or(0, |it| it.min_intrinsic_height(constraints.min_width))
        };

        // supporting text intrinsic height measurement is required to set the text field's constraints
        let supporting_measurable = find(measurables, SupportingId);
        let supporting_intrinsic_height =
            supporting_measurable.map_or(0, |it| it.min_intrinsic_height(constraints.min_width));

        // measure text field
        let top_padding = if is_label_above {
            scope.round_to_px(self.padding_values.calculate_top_padding())
        } else {
            (label_placeable.height_or_zero() / 2).max(scope.round_to_px(self.padding_values.calculate_top_padding()))
        };
        let text_constraints = named_args!(
            Constraints::offset(
                &constraints,
                -occupied_space_horizontally,
                -bottom_padding - top_padding - label_intrinsic_height - supporting_intrinsic_height
            )
            .copy(min_height = 0)
        );
        let text_field_placeable = find_first(measurables, TextFieldId).measure(text_constraints);

        // measure placeholder
        let placeholder_constraints = named_args!(text_constraints.copy(min_width = 0));
        let placeholder_placeable = find(measurables, PlaceholderId).map(|it| it.measure(placeholder_constraints));

        occupied_space_vertically = occupied_space_vertically.max(
            text_field_placeable.height().max(placeholder_placeable.height_or_zero()) + top_padding + bottom_padding,
        );

        let width = self.calculate_width(
            scope,
            leading_placeable.width_or_zero(),
            trailing_placeable.width_or_zero(),
            prefix_placeable.width_or_zero(),
            suffix_placeable.width_or_zero(),
            text_field_placeable.width(),
            label_placeable.width_or_zero(),
            placeholder_placeable.width_or_zero(),
            constraints,
            label_progress,
        );

        if is_label_above {
            // now that we know the width, measure the label
            let label_constraints =
                named_args!(relaxed_constraints.copy(max_height = label_intrinsic_height, max_width = width));
            label_placeable = label_measurable.map(|it| it.measure(label_constraints));
            (self.on_label_measured)(size_of(label_placeable.as_ref()));
        }

        // measure supporting text
        let supporting_constraints = named_args!(
            Constraints::offset(&relaxed_constraints, 0, -occupied_space_vertically)
                .copy(min_height = 0, max_width = width)
        );
        let supporting_placeable = supporting_measurable.map(|it| it.measure(supporting_constraints));
        let supporting_height = supporting_placeable.height_or_zero();

        let total_height = self.calculate_height(
            scope,
            leading_placeable.height_or_zero(),
            trailing_placeable.height_or_zero(),
            prefix_placeable.height_or_zero(),
            suffix_placeable.height_or_zero(),
            text_field_placeable.height(),
            label_placeable.height_or_zero(),
            placeholder_placeable.height_or_zero(),
            supporting_placeable.height_or_zero(),
            constraints,
            is_label_above,
            label_progress,
        );
        let height =
            total_height - supporting_height - if is_label_above { label_placeable.height_or_zero() } else { 0 };

        let container_placeable = find_first(measurables, ContainerId).measure(Constraints::new(
            if width != Constraints::Infinity { width } else { 0 },
            width,
            if height != Constraints::Infinity { height } else { 0 },
            height,
        ));

        let placed = CutoutPlaced {
            text_field: text_field_placeable,
            label: label_placeable,
            placeholder: placeholder_placeable,
            leading: leading_placeable,
            trailing: trailing_placeable,
            prefix: prefix_placeable,
            suffix: suffix_placeable,
            container: container_placeable,
            supporting: supporting_placeable,
        };
        let place = Placement {
            single_line: self.single_line,
            label_position: self.label_position.clone(),
            padding_values: self.padding_values.clone(),
            placeholder_alpha: self.placeholder_alpha.clone(),
            affix_alpha: self.affix_alpha.clone(),
            density: scope.density().density,
            layout_direction,
            is_label_above,
            label_progress,
            icon_padding: scope.to_px(self.horizontal_icon_padding),
        };
        scope.layout(width, total_height, move |p| place.place(p, &placed, total_height, width))
    }

    fn max_intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
    ) -> i32 {
        self.intrinsic_height(scope, measurables, width, |it, w| it.max_intrinsic_height(w))
    }

    fn min_intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
    ) -> i32 {
        self.intrinsic_height(scope, measurables, width, |it, w| it.min_intrinsic_height(w))
    }

    fn max_intrinsic_width(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        height: i32,
    ) -> i32 {
        self.intrinsic_width(scope, measurables, height, |it, h| it.max_intrinsic_width(h))
    }

    fn min_intrinsic_width(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        height: i32,
    ) -> i32 {
        self.intrinsic_width(scope, measurables, height, |it, h| it.min_intrinsic_width(h))
    }
}

impl OutlinedTextFieldMeasurePolicy {
    /// The outlined layout's intrinsic width (Compose's private `intrinsicWidth`).
    fn intrinsic_width(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        height: i32,
        intrinsic_measurer: impl Fn(&dyn IntrinsicMeasurable, i32) -> i32,
    ) -> i32 {
        let text_field_width = intrinsic_measurer(find_first(measurables, TextFieldId), height);
        let measure = |id| find(measurables, id).map_or(0, |it| intrinsic_measurer(it, height));
        let label_width = measure(LabelId);
        let trailing_width = measure(TrailingId);
        let leading_width = measure(LeadingId);
        let prefix_width = measure(PrefixId);
        let suffix_width = measure(SuffixId);
        let placeholder_width = measure(PlaceholderId);
        self.calculate_width(
            scope,
            leading_width,
            trailing_width,
            prefix_width,
            suffix_width,
            text_field_width,
            label_width,
            placeholder_width,
            Constraints::new(0, Constraints::Infinity, 0, Constraints::Infinity),
            self.label_progress.invoke(),
        )
    }

    /// The outlined layout's intrinsic height (Compose's private `intrinsicHeight`).
    fn intrinsic_height(
        &self,
        scope: &IntrinsicMeasureScope,
        measurables: &[&dyn IntrinsicMeasurable],
        width: i32,
        intrinsic_measurer: impl Fn(&dyn IntrinsicMeasurable, i32) -> i32,
    ) -> i32 {
        let label_progress = self.label_progress.invoke();
        let mut remaining_width = width;
        let leading_height = find(measurables, LeadingId).map_or(0, |it| {
            remaining_width = remaining_width.subtract_constraint_safely(it.max_intrinsic_width(Constraints::Infinity));
            intrinsic_measurer(it, width)
        });
        let trailing_height = find(measurables, TrailingId).map_or(0, |it| {
            remaining_width = remaining_width.subtract_constraint_safely(it.max_intrinsic_width(Constraints::Infinity));
            intrinsic_measurer(it, width)
        });
        let label_height = find(measurables, LabelId)
            .map_or(0, |it| intrinsic_measurer(it, lerp_int(remaining_width, width, label_progress)));
        let prefix_height = find(measurables, PrefixId).map_or(0, |it| {
            let height = intrinsic_measurer(it, remaining_width);
            remaining_width = remaining_width.subtract_constraint_safely(it.max_intrinsic_width(Constraints::Infinity));
            height
        });
        let suffix_height = find(measurables, SuffixId).map_or(0, |it| {
            let height = intrinsic_measurer(it, remaining_width);
            remaining_width = remaining_width.subtract_constraint_safely(it.max_intrinsic_width(Constraints::Infinity));
            height
        });
        let text_field_height = intrinsic_measurer(find_first(measurables, TextFieldId), remaining_width);
        let placeholder_height =
            find(measurables, PlaceholderId).map_or(0, |it| intrinsic_measurer(it, remaining_width));
        let supporting_height = find(measurables, SupportingId).map_or(0, |it| intrinsic_measurer(it, width));
        self.calculate_height(
            scope,
            leading_height,
            trailing_height,
            prefix_height,
            suffix_height,
            text_field_height,
            label_height,
            placeholder_height,
            supporting_height,
            Constraints::new(0, Constraints::Infinity, 0, Constraints::Infinity),
            self.label_position.is_above(),
            label_progress,
        )
    }

    /// The outlined layout's width (Compose's private `Density.calculateWidth`): at least the minimized label's
    /// with the side padding, as it minimizes.
    #[allow(clippy::too_many_arguments)]
    fn calculate_width(
        &self,
        scope: &MeasureScope,
        leading_placeable_width: i32,
        trailing_placeable_width: i32,
        prefix_placeable_width: i32,
        suffix_placeable_width: i32,
        text_field_placeable_width: i32,
        label_placeable_width: i32,
        placeholder_placeable_width: i32,
        constraints: Constraints,
        label_progress: f32,
    ) -> i32 {
        let affix_total_width = prefix_placeable_width + suffix_placeable_width;
        let middle_section = (text_field_placeable_width + affix_total_width)
            .max(placeholder_placeable_width + affix_total_width)
            .max(lerp_int(label_placeable_width, 0, label_progress));
        let wrapped_width = leading_placeable_width + middle_section + trailing_placeable_width;

        // Actual LayoutDirection doesn't matter; we only need the sum
        let label_horizontal_padding = scope.to_px(
            self.padding_values.calculate_left_padding(LayoutDirection::Ltr)
                + self.padding_values.calculate_right_padding(LayoutDirection::Ltr),
        );
        let focused_label_width =
            ((label_placeable_width as f32 + label_horizontal_padding) * label_progress + 0.5).floor() as i32;
        constraints.constrain_width(wrapped_width.max(focused_label_width))
    }

    /// The outlined layout's height (Compose's private `Density.calculateHeight`): the top padding at least half
    /// the label's height as it minimizes, the tallest of the text, placeholder, prefix, suffix and expanded
    /// label, the bottom padding — at least the icons' —, the label above and the supporting text.
    #[allow(clippy::too_many_arguments)]
    fn calculate_height(
        &self,
        scope: &MeasureScope,
        leading_height: i32,
        trailing_height: i32,
        prefix_height: i32,
        suffix_height: i32,
        text_field_height: i32,
        label_height: i32,
        placeholder_height: i32,
        supporting_height: i32,
        constraints: Constraints,
        is_label_above: bool,
        label_progress: f32,
    ) -> i32 {
        let input_field_height = text_field_height
            .max(placeholder_height)
            .max(prefix_height)
            .max(suffix_height)
            .max(if is_label_above { 0 } else { lerp_int(label_height, 0, label_progress) });
        let top_padding = scope.to_px(self.padding_values.calculate_top_padding());
        let actual_top_padding = if is_label_above {
            top_padding
        } else {
            lerp(top_padding, top_padding.max(label_height as f32 / 2.0), label_progress)
        };
        let bottom_padding = scope.to_px(self.padding_values.calculate_bottom_padding());
        let middle_section_height = actual_top_padding + input_field_height as f32 + bottom_padding;
        constraints.constrain_height(
            if is_label_above { label_height } else { 0 }
                + leading_height.max(trailing_height).max((middle_section_height + 0.5).floor() as i32)
                + supporting_height,
        )
    }
}

/// What the outlined layout's placement reads (the policy's fields and the measure's values Compose's private
/// `place` is given).
struct Placement {
    single_line: bool,
    label_position: TextFieldLabelPosition,
    padding_values: PaddingValues,
    placeholder_alpha: FloatProducer,
    affix_alpha: FloatProducer,
    density: f32,
    layout_direction: LayoutDirection,
    is_label_above: bool,
    label_progress: f32,
    icon_padding: f32,
}

/// Kotlin's `Float.roundToInt()`: half up.
pub(crate) fn round(v: f32) -> i32 {
    (v + 0.5).floor() as i32
}

impl Placement {
    /// Places the outlined layout's parts (Compose's private `Placeable.PlacementScope.place`): the label lerped
    /// from the text's place to the outline (half its height above the top), between the side paddings as it
    /// minimizes; the text at least half the label's height down.
    fn place(&self, p: &PlacementScope, placed: &CutoutPlaced, total_height: i32, width: i32) {
        let (layout_direction, density, label_progress) = (self.layout_direction, self.density, self.label_progress);
        let y_offset = if self.is_label_above { placed.label.height_or_zero() } else { 0 };

        p.place(&placed.container, 0, y_offset);
        let height = total_height
            - placed.supporting.height_or_zero()
            - if self.is_label_above { placed.label.height_or_zero() } else { 0 };

        let top_padding = round(self.padding_values.calculate_top_padding().0 * density);

        if let Some(leading) = &placed.leading {
            p.place_relative(leading, 0, y_offset + Alignment::CenterVertically.align(leading.height(), height));
        }

        if let Some(label) = &placed.label {
            let start_y = if self.is_label_above {
                0
            } else if self.single_line {
                Alignment::CenterVertically.align(label.height(), height)
            } else {
                top_padding
            };
            let end_y = if self.is_label_above { 0 } else { -(label.height() / 2) };
            let position_y = lerp_int(start_y, end_y, label_progress);

            if self.is_label_above {
                let position_x =
                    self.label_position.minimized_alignment().align(label.width(), width, layout_direction);
                // Not placeRelative because alignment already handles RTL
                p.place(label, position_x, position_y);
            } else {
                let start_padding = self.padding_values.calculate_start_padding(layout_direction).0 * density;
                let end_padding = self.padding_values.calculate_end_padding(layout_direction).0 * density;
                let leading_plus_padding = match &placed.leading {
                    None => start_padding,
                    Some(leading) => leading.width() as f32 + (start_padding - self.icon_padding).max(0.0),
                };
                let trailing_plus_padding = match &placed.trailing {
                    None => end_padding,
                    Some(trailing) => trailing.width() as f32 + (end_padding - self.icon_padding).max(0.0),
                };
                let left_padding = if layout_direction == LayoutDirection::Ltr { start_padding } else { end_padding };
                let left_icon_plus_padding =
                    if layout_direction == LayoutDirection::Ltr { leading_plus_padding } else { trailing_plus_padding };
                let start_x = self.label_position.expanded_alignment().align(
                    label.width(),
                    width - round(leading_plus_padding + trailing_plus_padding),
                    layout_direction,
                ) as f32
                    + left_icon_plus_padding;
                let end_x = self.label_position.minimized_alignment().align(
                    label.width(),
                    width - round(start_padding + end_padding),
                    layout_direction,
                ) as f32
                    + left_padding;
                let position_x = round(lerp(start_x, end_x, label_progress));
                // Not placeRelative because alignment already handles RTL
                p.place(label, position_x, position_y);
            }
        }

        let calculate_vertical_position = |placeable: &Placeable| {
            let default_position = y_offset
                + if self.single_line {
                    Alignment::CenterVertically.align(placeable.height(), height)
                } else {
                    top_padding
                };
            if self.label_position.is_above() {
                default_position
            } else {
                // Ensure components are placed below label when it's in the border
                default_position.max(placed.label.height_or_zero() / 2)
            }
        };

        if let Some(prefix) = &placed.prefix {
            let alpha = self.affix_alpha.clone();
            p.place_relative_with_layer(
                prefix,
                placed.leading.width_or_zero(),
                calculate_vertical_position(prefix),
                move |l| l.alpha = alpha.invoke(),
            );
        }

        let text_horizontal_position = placed.leading.width_or_zero() + placed.prefix.width_or_zero();

        p.place_relative(&placed.text_field, text_horizontal_position, calculate_vertical_position(&placed.text_field));

        if let Some(placeholder) = &placed.placeholder {
            let alpha = self.placeholder_alpha.clone();
            p.place_relative_with_layer(
                placeholder,
                text_horizontal_position,
                calculate_vertical_position(placeholder),
                move |l| l.alpha = alpha.invoke(),
            );
        }

        if let Some(suffix) = &placed.suffix {
            let alpha = self.affix_alpha.clone();
            p.place_relative_with_layer(
                suffix,
                width - placed.trailing.width_or_zero() - suffix.width(),
                calculate_vertical_position(suffix),
                move |l| l.alpha = alpha.invoke(),
            );
        }

        if let Some(trailing) = &placed.trailing {
            p.place_relative(
                trailing,
                width - trailing.width(),
                y_offset + Alignment::CenterVertically.align(trailing.height(), height),
            );
        }

        if let Some(supporting) = &placed.supporting {
            p.place_relative(supporting, 0, y_offset + height);
        }
    }
}

// ---- The container ----------------------------------------------------------------------------------------------

/// The container both kinds of field draw (Compose's internal `Modifier.textFieldContainer`).
pub(crate) trait TextFieldContainerModifiers {
    /// `colors`' container color in `shape` behind the content, and over it — where either thickness is specified
    /// — a border of `colors`' indicator color, `focused_border_thickness` thick focused and enabled,
    /// `unfocused_border_thickness` otherwise; the colors and thickness of the field's state (focused as
    /// `interaction_source` says), animated by the theme's fast effects and fast spatial motions (the border
    /// snapped while disabled). A node of its own following the focus: no composition as it changes.
    #[allow(clippy::too_many_arguments)]
    fn text_field_container(
        self,
        enabled: bool,
        is_error: bool,
        interaction_source: InteractionSource,
        colors: TextFieldColors,
        shape: Arc<dyn Shape>,
        focused_border_thickness: Dp,
        unfocused_border_thickness: Dp,
    ) -> Modifier;
}

impl TextFieldContainerModifiers for Modifier {
    fn text_field_container(
        self,
        enabled: bool,
        is_error: bool,
        interaction_source: InteractionSource,
        colors: TextFieldColors,
        shape: Arc<dyn Shape>,
        focused_border_thickness: Dp,
        unfocused_border_thickness: Dp,
    ) -> Modifier {
        self.then_element(TextFieldContainerElement {
            enabled,
            is_error,
            interaction_source,
            colors,
            shape,
            focused_border_thickness,
            unfocused_border_thickness,
        })
    }
}

/// Compose's private `TextFieldContainerElement` (a data class: equal by its values).
#[derive(Clone, PartialEq)]
struct TextFieldContainerElement {
    enabled: bool,
    is_error: bool,
    interaction_source: InteractionSource,
    colors: TextFieldColors,
    shape: Arc<dyn Shape>,
    focused_border_thickness: Dp,
    unfocused_border_thickness: Dp,
}

impl ModifierNodeElement for TextFieldContainerElement {
    type Node = TextFieldContainerNode;

    fn create(&self) -> TextFieldContainerNode {
        TextFieldContainerNode::new(self.clone())
    }

    fn update(&self, node: &mut TextFieldContainerNode) {
        node.update(self.clone());
    }

    fn name(&self) -> &'static str {
        "textFieldContainer"
    }
}

/// What the container's node, its tracker's coroutine and its transition's lambdas share (the state of Compose's
/// private `TextFieldContainerNode`).
struct TextFieldContainer {
    params: RefCell<TextFieldContainerElement>,
    interactions: Rc<InteractionTracker>,
    transition: NodeTransition<TextFieldContainer>,
    container_color: Rc<AnimatedValue<TextFieldContainer, Color, AnimationVector4D>>,
    border_color: Rc<AnimatedValue<TextFieldContainer, Color, AnimationVector4D>>,
    border_width: Rc<AnimatedValue<TextFieldContainer, Dp, AnimationVector1D>>,
    handle: RefCell<Option<NodeHandle>>,
}

impl TextFieldContainer {
    fn focused(&self) -> bool {
        self.interactions.is_focused()
    }

    /// The theme's motion scheme (Compose's `currentValueOf(LocalMaterialTheme).motionScheme`).
    fn motion_scheme(&self) -> MotionScheme {
        let cx = self.handle.borrow().as_ref().and_then(NodeHandle::cx);
        cx.expect("the text field container reads the theme while attached")
            .current_value_of(MaterialTheme::LocalMaterialTheme())
            .motion_scheme
    }

    /// The border doesn't animate while the field is disabled (Compose's private `borderSpec`).
    fn border_spec<T: 'static>(&self, spec: Arc<dyn AnimationSpec<T>>) -> Arc<dyn AnimationSpec<T>> {
        if self.params.borrow().enabled { spec } else { Arc::new(snap::<T>()) }
    }

    fn has_border(&self) -> bool {
        let params = self.params.borrow();
        params.focused_border_thickness.is_specified() || params.unfocused_border_thickness.is_specified()
    }

    /// Animates to the field's state, its draw invalidated where a value snapped or started animating.
    fn on_changed(&self) {
        let cx = self.handle.borrow().as_ref().and_then(NodeHandle::cx);
        if self.transition.update(self, cx.as_ref())
            && let Some(cx) = cx
        {
            cx.invalidate_draw();
        }
    }
}

/// The container's node (Compose's private `TextFieldContainerNode`): it draws the container and its border,
/// following the focus in a coroutine of its own and animating them by its node transition.
struct TextFieldContainerNode {
    container: Rc<TextFieldContainer>,
    border_layer: Rc<RefCell<Option<GraphicsLayer>>>,
    border_renderer: Option<BorderRenderer>,
}

impl TextFieldContainerNode {
    fn new(params: TextFieldContainerElement) -> TextFieldContainerNode {
        let mut transition = NodeTransition::new();
        let container_color = transition.animate_color(
            |c: &TextFieldContainer| c.motion_scheme().fast_effects_spec::<Color>(),
            |c: &TextFieldContainer| {
                let params = c.params.borrow();
                params.colors.container_color(params.enabled, params.is_error, c.focused())
            },
        );
        let border_color = transition.animate_color(
            |c: &TextFieldContainer| c.border_spec(c.motion_scheme().fast_effects_spec::<Color>()),
            |c: &TextFieldContainer| {
                let params = c.params.borrow();
                params.colors.indicator_color(params.enabled, params.is_error, c.focused())
            },
        );
        let border_width = transition.animate_dp(
            |c: &TextFieldContainer| c.border_spec(c.motion_scheme().fast_spatial_spec::<Dp>()),
            |c: &TextFieldContainer| {
                let params = c.params.borrow();
                if c.focused() && params.enabled {
                    params.focused_border_thickness
                } else {
                    params.unfocused_border_thickness
                }
            },
        );
        let container = Rc::new_cyclic(|this: &Weak<TextFieldContainer>| {
            let this = this.clone();
            TextFieldContainer {
                params: RefCell::new(params),
                interactions: InteractionTracker::new(InteractionTracker::Focus, move || {
                    if let Some(container) = this.upgrade() {
                        container.on_changed();
                    }
                }),
                transition,
                container_color,
                border_color,
                border_width,
                handle: RefCell::new(None),
            }
        });
        TextFieldContainerNode { container, border_layer: Rc::new(RefCell::new(None)), border_renderer: None }
    }

    fn update(&mut self, params: TextFieldContainerElement) {
        let container = &self.container;
        *container.params.borrow_mut() = params;
        let cx = container.handle.borrow().as_ref().and_then(NodeHandle::cx);
        let Some(cx) = cx.filter(NodeCx::is_attached) else { return };
        let source = container.params.borrow().interaction_source.clone();
        container.interactions.track(&source, Some(&cx));
        container.transition.update(container, Some(&cx));
        cx.invalidate_draw();
    }
}

impl ModifierNode for TextFieldContainerNode {
    node_capabilities!(draw);

    fn on_attach(&mut self, cx: &NodeCx) {
        *self.container.handle.borrow_mut() = Some(cx.handle());
        let source = self.container.params.borrow().interaction_source.clone();
        self.container.interactions.track(&source, Some(cx));
    }

    fn on_detach(&mut self, _: &NodeCx) {
        self.container.transition.reset();
        *self.border_layer.borrow_mut() = None;
        self.border_renderer = None;
    }

    fn should_auto_invalidate(&self) -> bool {
        false
    }
}

impl DrawModifierNode for TextFieldContainerNode {
    fn draw(&mut self, scope: &mut ContentDrawScope) {
        let container = self.container.clone();
        let shape = container.params.borrow().shape.clone();
        let outline = shape.create_outline(scope.size(), scope.layout_direction(), &scope.density());
        scope.draw_outline(&outline, container.container_color.value(&container));
        scope.draw_content();
        if container.has_border() {
            let width = container.border_width.value(&container);
            let brush: Brush = SolidColor(container.border_color.value(&container));
            let renderer = self.border_renderer.get_or_insert_with(|| {
                // (the layer a generic outline is drawn in, made once in the platform of the node's layout)
                let (layer, handle) = (self.border_layer.clone(), container.handle.borrow().clone());
                BorderRenderer::new(move || {
                    let platform =
                        handle.as_ref().and_then(NodeHandle::cx).map(|cx| cx.current_value_of(&LocalPlatform));
                    layer.borrow_mut().get_or_insert_with(|| GraphicsLayer::new(platform)).clone()
                })
            });
            renderer.draw_border(scope, width, &brush, &outline);
        }
    }
}
