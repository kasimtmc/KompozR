//! Steppers: the steps of a flow (checkout, sign-up, an order's delivery) and how far along it is, as binayshaw7777's
//! KotStep (version 3's API) gives them — Material has none; the C++ Kompoz's port (stage 16 C2):
//!
//! ```text
//! var currentStep by remember { mutableFloatStateOf(1f) }
//! KotStep(currentStep = { currentStep }, style = KotStepStyle(stepLayoutStyle = StepLayoutStyle.Horizontal)) {
//!     step(title = "1", trailingLabel = { Text("Sepet") })
//!     step(icon = Icons.Default.LocalShipping, trailingLabel = { Text("Kargo") })
//!     step(trailingLabel = { Text("Teslim") })
//! }
//! ```
//!
//! The steps before `current_step`'s whole part are done (a check mark), the one at it is the current one and its
//! fraction is how far its line to the next step has filled; the rest are to do. Each state has its own step style
//! (color, size, shape, text, icon, border) and line style (colors, length, thickness, padding, caps, solid, dashed or
//! dotted); a step's labels go before and after it (a vertical stepper's: left and right; a horizontal one's: above
//! and below), lined up with each other's; a collapsible step's labels and line close and open as it is clicked.

#![allow(non_snake_case, non_upper_case_globals, clippy::too_many_arguments)]

use kompoz_animation::{
    AnimatedVisibility, AnimatedVisibilityScope, EnterTransition, ExitTransition, animate_color_as_state,
    animate_dp_as_state, animate_float_as_state, expand_horizontally, expand_vertically, shrink_horizontally,
    shrink_vertically, slide_in_horizontally, slide_in_vertically, slide_out_horizontally, slide_out_vertically, tween,
};
use kompoz_foundation::prelude::*;
use kompoz_graphics::{CircleShape, Color, Dp, ImageVector, Offset, PathEffect, Shape, StrokeCap, UnitExt};
use kompoz_material_icons_core::Icons;
use kompoz_material3::{InteractiveComponentSizeModifiers, Text, VectorIcon};
use kompoz_runtime::{MutableState, key, kompozable, mutable_state_of, named, named_args, remember, remember_saveable};
use kompoz_text::TextStyle;
use kompoz_ui::draw::DrawScope;
use kompoz_ui::layout::GraphicsLayerScope;
use kompoz_ui::platform::LocalLayoutDirection;
use kompoz_ui::strings::LocalStrings;
use kompoz_ui::{Alignment, Modifier};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

fn same_shape(a: &Arc<dyn Shape>, b: &Arc<dyn Shape>) -> bool {
    Arc::ptr_eq(a, b) || a.shape_eq(b.shape_as_any())
}

// ---- Styles --------------------------------------------------------------------------------------------------------

/// Which way the steps go (KotStep's `StepLayoutStyle`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum StepLayoutStyle {
    #[default]
    Vertical,
    Horizontal,
}

/// Where a step is (KotStep's `StepState`): to do, the current one, done.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum StepState {
    Todo,
    Current,
    Done,
}

/// A step's border (KotStep's `BorderStyle`): an unspecified color, none.
#[derive(Clone, Debug)]
pub struct BorderStyle {
    pub width: Dp,
    pub color: Color,
    pub shape: Arc<dyn Shape>,
}

impl PartialEq for BorderStyle {
    fn eq(&self, o: &BorderStyle) -> bool {
        self.width == o.width && self.color == o.color && same_shape(&self.shape, &o.shape)
    }
}

/// KotStep's `BorderStyle(width, color, shape)`.
#[named(type)]
pub fn BorderStyle(
    #[default(Dp(1.0))] width: Dp,
    #[default(Color::Unspecified)] color: Color,
    #[default(Arc::new(CircleShape))] shape: Arc<dyn Shape>,
) -> BorderStyle {
    BorderStyle { width, color, shape }
}

/// A step's icon and the check mark of a done one (KotStep's `IconStyle`): an unspecified tint, the icon's own
/// (black).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct IconStyle {
    pub icon_tint: Color,
    pub icon_size: Dp,
}

/// KotStep's `IconStyle(iconTint, iconSize)`.
#[named(type)]
pub fn IconStyle(#[default(Color::Unspecified)] icon_tint: Color, #[default(Dp(16.0))] icon_size: Dp) -> IconStyle {
    IconStyle { icon_tint, icon_size }
}

/// How a step looks in one state (KotStep's `StepStyle`): its indicator's color, size and shape, its title's text
/// style, its icon's and its border.
#[derive(Clone, Debug)]
pub struct StepStyle {
    pub step_color: Color,
    pub step_size: Dp,
    pub step_shape: Arc<dyn Shape>,
    pub text_style: TextStyle,
    pub icon_style: IconStyle,
    pub border_style: BorderStyle,
}

impl PartialEq for StepStyle {
    fn eq(&self, o: &StepStyle) -> bool {
        self.step_color == o.step_color
            && self.step_size == o.step_size
            && same_shape(&self.step_shape, &o.step_shape)
            && self.text_style == o.text_style
            && self.icon_style == o.icon_style
            && self.border_style == o.border_style
    }
}

fn default_text_style() -> TextStyle {
    named_args!(TextStyle(font_size = 16.0.sp(), color = Color::Black))
}

/// KotStep's `StepStyle(stepColor, stepSize, stepShape, textStyle, iconStyle, borderStyle)`.
#[named(type)]
pub fn StepStyle(
    #[default(Color::Gray)] step_color: Color,
    #[default(Dp(24.0))] step_size: Dp,
    #[default(Arc::new(CircleShape))] step_shape: Arc<dyn Shape>,
    #[default(default_text_style())] text_style: TextStyle,
    #[default(IconStyle { icon_tint: Color::Unspecified, icon_size: Dp(16.0) })] icon_style: IconStyle,
    #[default(BorderStyle { width: Dp(1.0), color: Color::Unspecified, shape: Arc::new(CircleShape) })]
    border_style: BorderStyle,
) -> StepStyle {
    StepStyle { step_color, step_size, step_shape, text_style, icon_style, border_style }
}

impl StepStyle {
    fn of_color(step_color: Color) -> StepStyle {
        StepStyle {
            step_color,
            step_size: Dp(24.0),
            step_shape: Arc::new(CircleShape),
            text_style: default_text_style(),
            icon_style: IconStyle { icon_tint: Color::Unspecified, icon_size: Dp(16.0) },
            border_style: BorderStyle { width: Dp(1.0), color: Color::Unspecified, shape: Arc::new(CircleShape) },
        }
    }

    /// A step to do: gray at 30%.
    pub fn default_todo() -> StepStyle {
        StepStyle::of_color(named_args!(Color::Gray.copy(alpha = 0.3)))
    }

    /// The current step: blue.
    pub fn default_current() -> StepStyle {
        StepStyle::of_color(Color::Blue)
    }

    /// A step done: green.
    pub fn default_done() -> StepStyle {
        StepStyle::of_color(Color::Green)
    }
}

/// A step style for each state (KotStep's `StepStyles`).
#[derive(Clone, PartialEq, Debug)]
pub struct StepStyles {
    pub on_todo: StepStyle,
    pub on_current: StepStyle,
    pub on_done: StepStyle,
}

impl StepStyles {
    /// KotStep's `StepStyles.default(onTodo, onCurrent, onDone)`: the defaults ([`StepStyle::default_todo`] and the others)
    /// where none is given.
    ///
    /// Kotlin: `StepStyles.default(onTodo: StepStyle? = null, onCurrent: StepStyle? = null, onDone: StepStyle? = null)`
    pub fn default(
        on_todo: Option<StepStyle>,
        on_current: Option<StepStyle>,
        on_done: Option<StepStyle>,
    ) -> StepStyles {
        StepStyles {
            on_todo: on_todo.unwrap_or_else(StepStyle::default_todo),
            on_current: on_current.unwrap_or_else(StepStyle::default_current),
            on_done: on_done.unwrap_or_else(StepStyle::default_done),
        }
    }

    fn of(&self, state: StepState) -> &StepStyle {
        match state {
            StepState::Done => &self.on_done,
            StepState::Current => &self.on_current,
            StepState::Todo => &self.on_todo,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum LineKind {
    Solid,
    Dashed { dash_length: Dp, gap_length: Dp },
    Dotted { gap_length: Dp },
}

/// How a line is drawn (KotStep's `LineType`): [`Solid`](Self::Solid), [`Dashed`](Self::Dashed) (dash and gap) or
/// [`Dotted`](Self::Dotted) (the gap between dots).
#[derive(Clone, Copy, PartialEq)]
pub struct LineType {
    kind: LineKind,
}

impl fmt::Debug for LineType {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.kind {
            LineKind::Solid => f.write_str("LineType.Solid"),
            LineKind::Dashed { dash_length, gap_length } => {
                write!(f, "LineType.Dashed({dash_length:?}, {gap_length:?})")
            }
            LineKind::Dotted { gap_length } => write!(f, "LineType.Dotted({gap_length:?})"),
        }
    }
}

impl LineType {
    /// A solid line (KotStep's `LineType.Solid`).
    pub const Solid: LineType = LineType { kind: LineKind::Solid };
}

/// The companion (Kotlin's `LineType` itself, as in `LineType.Dashed()`): a solid line.
pub const LineType: LineType = LineType::Solid;

#[named]
impl LineType {
    /// Dashes of `dash_length` with `gap_length` between them (KotStep's `LineType.Dashed`).
    ///
    /// Kotlin: `LineType.Dashed(dashLength: Dp = 1.dp, gapLength: Dp = 15.dp)`
    pub fn Dashed(&self, #[default(Dp(1.0))] dash_length: Dp, #[default(Dp(15.0))] gap_length: Dp) -> LineType {
        LineType { kind: LineKind::Dashed { dash_length, gap_length } }
    }

    /// Dots as wide as the line, `gap_length` apart (KotStep's `LineType.Dotted`).
    ///
    /// Kotlin: `LineType.Dotted(gapLength: Dp = 8.dp)`
    pub fn Dotted(&self, #[default(Dp(8.0))] gap_length: Dp) -> LineType {
        LineType { kind: LineKind::Dotted { gap_length } }
    }
}

/// The line from a step to the next one in one state (KotStep's `LineStyle`): its track's color and the progress
/// drawn over it, its length (at least: a longer label stretches it), thickness, padding, caps and types.
#[derive(Clone, PartialEq, Debug)]
pub struct LineStyle {
    pub line_color: Color,
    pub progress_color: Color,
    pub line_length: Dp,
    pub line_thickness: Dp,
    pub line_padding: PaddingValues,
    pub line_stroke_cap: StrokeCap,
    pub progress_stroke_cap: StrokeCap,
    pub line_type: LineType,
    pub progress_type: LineType,
}

/// KotStep's `LineStyle(lineColor, progressColor, lineLength, lineThickness, linePadding, lineStrokeCap,
/// progressStrokeCap, lineType, progressType)`.
#[named(type)]
pub fn LineStyle(
    #[default(Color::Gray)] line_color: Color,
    #[default(Color::Green)] progress_color: Color,
    #[default(Dp(16.0))] line_length: Dp,
    #[default(Dp(2.0))] line_thickness: Dp,
    #[default(PaddingValues::Zero)] line_padding: PaddingValues,
    #[default(StrokeCap::Square)] line_stroke_cap: StrokeCap,
    #[default(StrokeCap::Square)] progress_stroke_cap: StrokeCap,
    #[default(LineType::Solid)] line_type: LineType,
    #[default(LineType::Solid)] progress_type: LineType,
) -> LineStyle {
    LineStyle {
        line_color,
        progress_color,
        line_length,
        line_thickness,
        line_padding,
        line_stroke_cap,
        progress_stroke_cap,
        line_type,
        progress_type,
    }
}

impl LineStyle {
    fn of_colors(line_color: Color, progress_color: Color) -> LineStyle {
        LineStyle {
            line_color,
            progress_color,
            line_length: Dp(16.0),
            line_thickness: Dp(2.0),
            line_padding: PaddingValues::Zero,
            line_stroke_cap: StrokeCap::Square,
            progress_stroke_cap: StrokeCap::Square,
            line_type: LineType::Solid,
            progress_type: LineType::Solid,
        }
    }

    /// A step to do's line: a gray track at 30%, its progress the same.
    pub fn default_todo() -> LineStyle {
        let faint = named_args!(Color::Gray.copy(alpha = 0.3));
        LineStyle::of_colors(faint, faint)
    }

    /// The current step's: the progress blue.
    pub fn default_current() -> LineStyle {
        LineStyle::of_colors(named_args!(Color::Gray.copy(alpha = 0.3)), Color::Blue)
    }

    /// A step done's: the progress green.
    pub fn default_done() -> LineStyle {
        LineStyle::of_colors(named_args!(Color::Gray.copy(alpha = 0.3)), Color::Green)
    }
}

/// A line style for each state (KotStep's `LineStyles`).
#[derive(Clone, PartialEq, Debug)]
pub struct LineStyles {
    pub on_todo: LineStyle,
    pub on_current: LineStyle,
    pub on_done: LineStyle,
}

impl LineStyles {
    /// KotStep's `LineStyles.default(onTodo, onCurrent, onDone)`: the defaults ([`LineStyle::default_todo`] and the others)
    /// where none is given.
    ///
    /// Kotlin: `LineStyles.default(onTodo: LineStyle? = null, onCurrent: LineStyle? = null, onDone: LineStyle? = null)`
    pub fn default(
        on_todo: Option<LineStyle>,
        on_current: Option<LineStyle>,
        on_done: Option<LineStyle>,
    ) -> LineStyles {
        LineStyles {
            on_todo: on_todo.unwrap_or_else(LineStyle::default_todo),
            on_current: on_current.unwrap_or_else(LineStyle::default_current),
            on_done: on_done.unwrap_or_else(LineStyle::default_done),
        }
    }

    fn of(&self, state: StepState) -> &LineStyle {
        match state {
            StepState::Done => &self.on_done,
            StepState::Current => &self.on_current,
            StepState::Todo => &self.on_todo,
        }
    }
}

/// A stepper's style (KotStep's `KotStepStyle`). `ignore_current_state`: the steps are done up to and at
/// `current_step`, to do after it (a timeline). `item_padding` is kept, unused (as in KotStep 3).
#[derive(Clone, PartialEq, Debug)]
pub struct KotStepStyle {
    pub step_layout_style: StepLayoutStyle,
    pub item_padding: Dp,
    pub show_check_mark_on_done: bool,
    pub ignore_current_state: bool,
    pub step_style: StepStyles,
    pub line_style: LineStyles,
}

/// KotStep's `KotStepStyle(stepLayoutStyle, itemPadding, showCheckMarkOnDone, ignoreCurrentState, stepStyle,
/// lineStyle)`.
///
/// Kotlin: `KotStepStyle(stepLayoutStyle: StepLayoutStyle = StepLayoutStyle.Vertical, itemPadding: Dp = 8.dp, showCheckMarkOnDone: Boolean = true, ignoreCurrentState: Boolean = false, stepStyle: StepStyles = StepStyles.default(), lineStyle: LineStyles = LineStyles.default())`
#[named(type)]
pub fn KotStepStyle(
    #[default(StepLayoutStyle::Vertical)] step_layout_style: StepLayoutStyle,
    #[default(Dp(8.0))] item_padding: Dp,
    #[default(true)] show_check_mark_on_done: bool,
    #[default(false)] ignore_current_state: bool,
    #[default(StepStyles::default(None, None, None))] step_style: StepStyles,
    #[default(LineStyles::default(None, None, None))] line_style: LineStyles,
) -> KotStepStyle {
    KotStepStyle {
        step_layout_style,
        item_padding,
        show_check_mark_on_done,
        ignore_current_state,
        step_style,
        line_style,
    }
}

impl Default for KotStepStyle {
    fn default() -> KotStepStyle {
        named_args!(KotStepStyle())
    }
}

// ---- The scope -----------------------------------------------------------------------------------------------------

/// One of a stepper's steps, as its content gave it.
#[derive(Clone, Default)]
pub struct Step {
    pub title: Option<String>,
    pub icon: Option<ImageVector>,
    pub content: Option<Rc<dyn Fn()>>,
    pub leading_label: Option<Rc<dyn Fn()>>,
    pub trailing_label: Option<Rc<dyn Fn()>>,
    pub on_click: Option<Rc<dyn Fn()>>,
    pub on_done: Option<Rc<dyn Fn()>>,
    pub is_collapsible: bool,
}

/// KotStep's content's receiver (KotStep's `KotStepScope`): its steps, in order.
#[derive(Default)]
pub struct KotStepScope {
    steps: Vec<Step>,
}

#[named]
impl KotStepScope {
    /// A step showing its `title` (a short text: "1"), its `icon`, `content` of its own, or (none of them) a ring with
    /// a dot (KotStep's four `step` overloads, one of the three given at most); its labels before and after it; a
    /// click (`on_click`) toggling a collapsible one's labels and line. `on_done` is kept, not called (as in KotStep
    /// 3).
    ///
    /// Kotlin: `step(title: String? = null, icon: ImageVector? = null, content: (@Kompozable () -> Unit)? = null, leadingLabel: (@Kompozable () -> Unit)? = null, onClick: (() -> Unit)? = null, onDone: (() -> Unit)? = null, trailingLabel: (@Kompozable () -> Unit)? = null, isCollapsible: Boolean = false)`
    pub fn step(
        &mut self,
        #[default(None)] title: Option<String>,
        #[default(None)] icon: Option<ImageVector>,
        #[default(None)] content: Option<Rc<dyn Fn()>>,
        #[default(None)] leading_label: Option<Rc<dyn Fn()>>,
        #[default(None)] on_click: Option<Rc<dyn Fn()>>,
        #[default(None)] on_done: Option<Rc<dyn Fn()>>,
        #[default(None)] trailing_label: Option<Rc<dyn Fn()>>,
        #[default(false)] is_collapsible: bool,
    ) {
        assert!(
            usize::from(title.is_some()) + usize::from(icon.is_some()) + usize::from(content.is_some()) <= 1,
            "KotStep's step: a title, an icon or content, one of them"
        );
        self.steps.push(Step {
            title,
            icon,
            content,
            leading_label,
            trailing_label,
            on_click,
            on_done,
            is_collapsible,
        });
    }

    /// The steps so far.
    pub fn steps(&self) -> &[Step] {
        &self.steps
    }
}

// ---- The rules -----------------------------------------------------------------------------------------------------

/// The state of step `index` with the current step at `current` (KotStep's step items').
pub fn step_state_of(current: f32, index: i32, ignore_current_state: bool) -> StepState {
    if ignore_current_state {
        return if current >= index as f32 { StepState::Done } else { StepState::Todo };
    }
    if current < 0.0 {
        return StepState::Todo;
    }
    let whole = current as i32;
    if index < whole {
        StepState::Done
    } else if index == whole {
        StepState::Current
    } else {
        StepState::Todo
    }
}

/// How far step `index`'s line to the next one has filled.
pub fn step_progress_of(current: f32, index: i32) -> f32 {
    if current < 0.0 {
        return 0.0;
    }
    let whole = current as i32;
    if index == whole {
        current - whole as f32
    } else if index < whole {
        1.0
    } else {
        0.0
    }
}

// ---- The stepper ---------------------------------------------------------------------------------------------------

const DURATION_MILLIS: i32 = 300; // (KotStep's AnimationConstants)

/// The labels' and the line's way in (KotStep's AnimationConstants): slid from before the start by `fraction` of
/// their size as they expand, in 300 ms.
fn slide_expand_in(vertical: bool, fraction: f32) -> EnterTransition {
    if vertical {
        named_args!(slide_in_vertically(
            animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS))),
            initial_offset_y = move |h: i32| -(h as f32 * fraction) as i32,
        )) + named_args!(expand_vertically(
            animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS)))
        ))
    } else {
        named_args!(slide_in_horizontally(
            animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS))),
            initial_offset_x = move |w: i32| -(w as f32 * fraction) as i32,
        )) + named_args!(expand_horizontally(
            animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS)))
        ))
    }
}

/// Their way out: the same backwards.
fn slide_shrink_out(vertical: bool, fraction: f32) -> ExitTransition {
    if vertical {
        named_args!(slide_out_vertically(
            animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS))),
            target_offset_y = move |h: i32| -(h as f32 * fraction) as i32,
        )) + named_args!(shrink_vertically(
            animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS)))
        ))
    } else {
        named_args!(slide_out_horizontally(
            animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS))),
            target_offset_x = move |w: i32| -(w as f32 * fraction) as i32,
        )) + named_args!(shrink_horizontally(
            animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS)))
        ))
    }
}

/// Clipped to a shape held as a shared one.
fn clip_shape(m: Modifier, shape: Arc<dyn Shape>) -> Modifier {
    let mut layer = GraphicsLayerScope::default();
    layer.shape = shape;
    layer.clip = true;
    m.graphics_layer_with(layer)
}

/// A step's indicator (KotStep's `StepIndicator`): its color in its shape, or (no title, icon or content) a ring of
/// it with a dot; a check mark once done; read out as the step and its state.
#[kompozable]
fn StepIndicator(
    step: Step,
    index: i32,
    state: StepState,
    size: Dp,
    container_color: Color,
    style: StepStyle,
    check: bool,
) {
    let plain = step.title.as_deref().is_none_or(str::is_empty) && step.icon.is_none() && step.content.is_none();
    let strings = LocalStrings.current();
    let description = match step.title.as_deref() {
        Some(t) if !t.is_empty() => format!("{}: {}", strings.step, t),
        _ => strings.step.clone(),
    };
    let state_description = match state {
        StepState::Done => strings.step_completed.clone(),
        StepState::Current => strings.step_current.clone(),
        StepState::Todo => strings.step_not_completed.clone(),
    };
    let mut m = clip_shape(Modifier.size(size), style.step_shape.clone()).z_index(1.0).semantics(move |c| {
        c.set_content_description(description.clone());
        c.set_state_description(state_description.clone());
    });
    if plain {
        m = m.border(size * 0.1, container_color, style.step_shape.clone());
    } else {
        m = m.background(container_color, Arc::new(kompoz_graphics::RectangleShape));
        if style.border_style.color != Color::Unspecified {
            m = m.border(style.border_style.width, style.border_style.color, style.border_style.shape.clone());
        }
    }
    m = m.test_tag(format!("kotstep_indicator_{index}")); // (KotStep's tags, for UI tests)
    Box(
        modifier = m,
        content_alignment = Alignment::Center,
        content = move || {
            // (an unspecified tint: the icon as it is, black)
            let tint = if style.icon_style.icon_tint != Color::Unspecified {
                style.icon_style.icon_tint
            } else {
                Color::Black
            };
            let icon_size = style.icon_style.icon_size;
            if state == StepState::Done && check {
                VectorIcon(Icons::Filled::Done(), None, modifier = Modifier.size(icon_size), tint = tint);
            } else if let Some(title) = step.title.clone().filter(|t| !t.is_empty()) {
                Text(title, style = style.text_style.clone());
            } else if let Some(icon) = step.icon.clone() {
                VectorIcon(icon, None, modifier = Modifier.size(icon_size), tint = Color::Black);
            } else if let Some(content) = step.content.clone() {
                content();
            } else {
                Box(modifier = Modifier.size(size * 0.6).background(container_color, style.step_shape.clone()));
            }
        },
    );
}

/// The line to the next step (KotStep's `KotStepVerticalProgress` and `KotStepHorizontalProgress`): its track, then
/// the progress over it from its start, each solid, dashed or dotted (a dotted track isn't drawn once the step is
/// done; the horizontal one's dots spread over its length).
#[kompozable]
fn ProgressLine(
    vertical: bool,
    modifier: Modifier,
    length: Dp,
    thickness: Dp,
    track_color: Color,
    progress_color: Color,
    style: LineStyle,
    progress: f32,
    state: StepState,
) {
    let animated = animate_float_as_state(
        progress.clamp(0.0, 1.0),
        animation_spec = Arc::new(named_args!(tween(duration_millis = DURATION_MILLIS))),
    );
    let m = if vertical { modifier.width(thickness).height(length) } else { modifier.width(length).height(thickness) };
    Canvas(m, move |d: &mut DrawScope| {
        let size = d.size();
        let px = d.density().density;
        let thickness = thickness.0 * px;
        let across = if vertical { size.width / 2.0 } else { size.height / 2.0 };
        let along = if vertical { size.height } else { size.width };
        let at = |t: f32| if vertical { Offset::new(across, t) } else { Offset::new(t, across) };
        let line = |d: &mut DrawScope, ty: LineType, color: Color, cap: StrokeCap, end: f32, track: bool| {
            match ty.kind {
                LineKind::Dotted { gap_length } => {
                    if track && state == StepState::Done {
                        return;
                    }
                    let radius = thickness / 2.0;
                    let mut space = radius * 2.0 + gap_length.0 * px;
                    let dots = (end / space) as i32;
                    if !vertical && dots > 0 {
                        space = end / dots as f32; // (spread over it)
                    }
                    for i in 0..dots {
                        named_args!(d.draw_circle(color, radius = radius, center = at(i as f32 * space + radius)));
                    }
                }
                LineKind::Dashed { dash_length, gap_length } => {
                    let effect = PathEffect::dash_path_effect(&[dash_length.0 * px, gap_length.0 * px], 0.0);
                    named_args!(d.draw_line(
                        color,
                        at(0.0),
                        at(end),
                        stroke_width = thickness,
                        cap = cap,
                        path_effect = Some(effect)
                    ));
                }
                LineKind::Solid => {
                    named_args!(d.draw_line(color, at(0.0), at(end), stroke_width = thickness, cap = cap));
                }
            }
        };
        line(d, style.line_type, track_color, style.line_stroke_cap, along, true);
        let end = along * animated.value();
        if end > 0.0 {
            line(d, style.progress_type, progress_color, style.progress_stroke_cap, end, false);
        }
    });
}

/// A label slot (KotStep's `VerticalLabelSlot` and `HorizontalLabelSlot`): at least as wide (high) as the widest
/// (highest) label so far, so that they line up; it slides and expands in and out.
#[kompozable]
fn LabelSlot(
    vertical: bool,
    reserved: Dp,
    label: Option<Rc<dyn Fn()>>,
    visible: bool,
    tag: String,
    on_size: Rc<dyn Fn(kompoz_graphics::IntSize)>,
) {
    if let Some(label) = label {
        let m = if vertical {
            named_args!(Modifier.width_in(min = reserved))
        } else {
            named_args!(Modifier.height_in(min = reserved))
        };
        Box(
            modifier = m.test_tag(tag),
            content = move || {
                let (label, on_size) = (label.clone(), on_size.clone());
                AnimatedVisibility(
                    visible,
                    enter = slide_expand_in(vertical, 1.0 / 3.0),
                    exit = slide_shrink_out(vertical, 1.0 / 3.0),
                    content = move |_: &AnimatedVisibilityScope| {
                        let (label, on_size) = (label.clone(), on_size.clone());
                        Box(
                            modifier = Modifier.on_size_changed(move |s| on_size(s)),
                            content_alignment = Alignment::Center,
                            content = move || label(),
                        );
                    },
                );
            },
        );
    } else if reserved > Dp(0.0) {
        let m = if vertical { Modifier.width(reserved) } else { Modifier.height(reserved) };
        Box(modifier = m.test_tag(tag));
    }
}

/// What a stepper's items share: the widest (vertical) or highest (horizontal) labels so far, px.
#[derive(Clone)]
struct Shared {
    leading: MutableState<f32>,
    trailing: MutableState<f32>,
}

#[kompozable]
fn StepItem(
    vertical: bool,
    current_step: Rc<dyn Fn() -> f32>,
    step: Step,
    style: KotStepStyle,
    index: i32,
    is_last: bool,
    shared: Shared,
) {
    let current = current_step();
    let state = step_state_of(current, index, style.ignore_current_state);
    let progress = step_progress_of(current, index);
    let step_style = style.step_style.of(state).clone();
    let line_style = style.line_style.of(state).clone();
    let s = &style.step_style;
    let max_size = s.on_todo.step_size.coerce_at_least(s.on_current.step_size).coerce_at_least(s.on_done.step_size);
    // (the state's colors and sizes, changing with it: Compose's transition, its springs)
    let line_color = animate_color_as_state(line_style.line_color).value();
    let progress_color = animate_color_as_state(line_style.progress_color).value();
    let container_color = animate_color_as_state(step_style.step_color).value();
    let step_size = animate_dp_as_state(step_style.step_size).value();
    let line_length = animate_dp_as_state(line_style.line_length).value();
    let content_visible = remember_saveable(|| mutable_state_of(true));
    let trailing_size = remember(|| mutable_state_of(None::<f32>));
    let density = kompoz_ui::platform::LocalDensity.current().density;
    let dp = |px: f32| Dp(px / density);
    // The line reaches past the step as far as its trailing label (a vertical one's: down; a horizontal one's:
    // across), at least its length.
    let line_span = match trailing_size.get() {
        Some(t) => dp(t) - step_size,
        None => line_length,
    }
    .coerce_at_least(line_length);
    let visible = content_visible.get();
    let on_leading: Rc<dyn Fn(kompoz_graphics::IntSize)> = {
        let shared = shared.clone();
        Rc::new(move |s| {
            let v = if vertical { s.width } else { s.height } as f32;
            if v > shared.leading.peek() {
                shared.leading.set(v);
            }
        })
    };
    let on_trailing: Rc<dyn Fn(kompoz_graphics::IntSize)> = {
        let (shared, trailing_size) = (shared.clone(), trailing_size.clone());
        Rc::new(move |s| {
            let v = if vertical { s.width } else { s.height } as f32;
            trailing_size.set(Some(if vertical { s.height } else { s.width } as f32));
            if v > shared.trailing.peek() {
                shared.trailing.set(v);
            }
        })
    };
    // A click toggles a collapsible step's labels and line, and is the step's.
    let clickable = {
        let (content_visible, on_click, collapsible) =
            (content_visible.clone(), step.on_click.clone(), step.is_collapsible);
        Modifier.test_tag(format!("kotstep_step_{index}")).minimum_interactive_component_size().clickable_indication(
            None,
            None,
            move || {
                if collapsible {
                    content_visible.set(!content_visible.peek());
                }
                if let Some(f) = &on_click {
                    f();
                }
            },
        )
    };
    let (leading, trailing) = (dp(shared.leading.get()), dp(shared.trailing.get()));
    let line = {
        let line_style = line_style.clone();
        let border = step_style.border_style.width;
        move || {
            if is_last {
                return;
            }
            let line_style = line_style.clone();
            AnimatedVisibility(
                visible,
                enter = slide_expand_in(vertical, 0.5),
                exit = slide_shrink_out(vertical, 0.5),
                content = move |_: &AnimatedVisibilityScope| {
                    let p = &line_style.line_padding;
                    let direction = LocalLayoutDirection.current();
                    let padding = if vertical {
                        named_args!(Modifier.padding_sides(
                            top = p.calculate_top_padding() + border,
                            bottom = p.calculate_bottom_padding()
                        ))
                    } else {
                        named_args!(Modifier.padding_sides(
                            start = p.calculate_start_padding(direction) + border,
                            end = p.calculate_end_padding(direction)
                        ))
                    };
                    ProgressLine(
                        vertical,
                        padding,
                        line_span,
                        line_style.line_thickness,
                        line_color,
                        progress_color,
                        line_style.clone(),
                        progress,
                        state,
                    );
                },
            );
        }
    };
    let indicator = {
        let (step, step_style, check) = (step.clone(), step_style.clone(), style.show_check_mark_on_done);
        move || StepIndicator(step.clone(), index, state, step_size, container_color, step_style.clone(), check)
    };
    let number = index.to_string();
    if vertical {
        Row(
            modifier = Modifier.fill_max_width(),
            content = || {
                LabelSlot(
                    true,
                    leading,
                    step.leading_label.clone(),
                    visible,
                    format!("kotstep_leading_label_{number}"),
                    on_leading.clone(),
                );
                Column(
                    modifier = clickable,
                    content = || {
                        Row(content = || {
                            Column(
                                modifier = Modifier.width(max_size),
                                vertical_arrangement = Arrangement::Center,
                                horizontal_alignment = Alignment::CenterHorizontally,
                                content = || {
                                    indicator();
                                    line();
                                },
                            );
                            LabelSlot(
                                true,
                                trailing,
                                step.trailing_label.clone(),
                                visible,
                                format!("kotstep_trailing_label_{number}"),
                                on_trailing.clone(),
                            );
                        });
                    },
                );
            },
        );
    } else {
        Column(
            modifier = Modifier.wrap_content_width(),
            content = || {
                LabelSlot(
                    false,
                    leading,
                    step.leading_label.clone(),
                    visible,
                    format!("kotstep_leading_label_{number}"),
                    on_leading.clone(),
                );
                Row(
                    modifier = clickable,
                    vertical_alignment = Alignment::CenterVertically,
                    content = || {
                        indicator();
                        line();
                    },
                );
                LabelSlot(
                    false,
                    trailing,
                    step.trailing_label.clone(),
                    visible,
                    format!("kotstep_trailing_label_{number}"),
                    on_trailing.clone(),
                );
            },
        );
    }
}

/// A stepper (KotStep's `KotStep`): the steps `content` gives (its receiver's `step`s), one under another
/// ([`StepLayoutStyle::Vertical`]) or one after another, each in the state `current_step` gives it (read as it is
/// composed: a state read there recomposes it).
///
/// Kotlin: `KotStep(modifier: Modifier = Modifier, currentStep: () -> Float, style: KotStepStyle = KotStepStyle(), content: KotStepScope.() -> Unit)`
#[kompozable]
pub fn KotStep(
    #[default(Modifier)] modifier: Modifier,
    current_step: impl Fn() -> f32 + 'static,
    #[default(KotStepStyle::default())] style: KotStepStyle,
    content: impl Fn(&mut KotStepScope) + 'static,
) {
    let mut steps = KotStepScope::default();
    content(&mut steps);
    let shared = remember(|| Shared { leading: mutable_state_of(0.0), trailing: mutable_state_of(0.0) });
    let vertical = style.step_layout_style == StepLayoutStyle::Vertical;
    let list = steps.steps;
    let current_step: Rc<dyn Fn() -> f32> = Rc::new(current_step);
    let items = || {
        let n = list.len();
        for (i, step) in list.iter().enumerate() {
            key(&i, || {
                StepItem(
                    vertical,
                    current_step.clone(),
                    step.clone(),
                    style.clone(),
                    i as i32,
                    i + 1 == n,
                    shared.clone(),
                )
            });
        }
    };
    if vertical {
        Column(modifier = modifier, content = items);
    } else {
        Row(modifier = Modifier.fill_max_width().then(modifier), content = items);
    }
}

/// What an app writes with.
pub mod prelude {
    pub use crate::{
        BorderStyle, IconStyle, KotStep, KotStepScope, KotStepStyle, LineStyle, LineStyles, LineType, StepLayoutStyle,
        StepState, StepStyle, StepStyles,
    };
}

// (stage 17 K10) Kotlin's `toString()` of the crate's enums, generated by `cargo xtask kotlin-index`.
mod kotlin_names;
